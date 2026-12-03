use std::time::Instant;
use sysinfo::{Disks, Networks, Pid, ProcessRefreshKind, RefreshKind, Signal, System, UpdateKind};

use crate::model::{DiskMountInfo, ProcessInfo, ProcessSort, SystemSnapshot};

pub struct SystemCollector {
    sys: System,
    disks: Disks,
    networks: Networks,
    cpu_history: Vec<u64>,
    last_net_sample: Instant,
    prev_rx_total: u64,
    prev_tx_total: u64,
}

impl SystemCollector {
    pub fn new() -> Self {
        let mut sys = System::new_with_specifics(
            RefreshKind::new()
                .with_cpu(sysinfo::CpuRefreshKind::everything())
                .with_memory(sysinfo::MemoryRefreshKind::everything())
                .with_processes(
                    ProcessRefreshKind::new()
                        .with_cpu()
                        .with_memory()
                        .with_disk_usage()
                        .with_cmd(UpdateKind::OnlyIfNotSet),
                ),
        );
        sys.refresh_all();
        let disks = Disks::new_with_refreshed_list();
        let networks = Networks::new_with_refreshed_list();

        let (rx_total, tx_total) = sum_network_totals(&networks);

        Self {
            sys,
            disks,
            networks,
            cpu_history: vec![0; 60],
            last_net_sample: Instant::now(),
            prev_rx_total: rx_total,
            prev_tx_total: tx_total,
        }
    }

    pub fn sys(&self) -> &System {
        &self.sys
    }

    pub fn refresh(&mut self, sort: ProcessSort, filter: &str) -> SystemSnapshot {
        self.sys.refresh_cpu_all();
        self.sys.refresh_memory();
        self.sys.refresh_processes_specifics(
            sysinfo::ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::new()
                .with_cpu()
                .with_memory()
                .with_disk_usage()
                .with_cmd(UpdateKind::OnlyIfNotSet),
        );
        self.disks.refresh_list();
        self.disks.refresh();
        self.networks.refresh();

        let now = Instant::now();
        let elapsed_secs = now
            .duration_since(self.last_net_sample)
            .as_secs_f64()
            .max(0.2);
        let (rx_total, tx_total) = sum_network_totals(&self.networks);
        let rx_rate = ((rx_total.saturating_sub(self.prev_rx_total)) as f64 / elapsed_secs) as u64;
        let tx_rate = ((tx_total.saturating_sub(self.prev_tx_total)) as f64 / elapsed_secs) as u64;
        self.prev_rx_total = rx_total;
        self.prev_tx_total = tx_total;
        self.last_net_sample = now;

        let global_cpu = self.sys.global_cpu_usage();
        self.cpu_history.push(global_cpu.round().clamp(0.0, 100.0) as u64);
        if self.cpu_history.len() > 60 {
            self.cpu_history.remove(0);
        }

        let per_core_cpu: Vec<f32> = self.sys.cpus().iter().map(|c| c.cpu_usage()).collect();
        let cpu_brand = self
            .sys
            .cpus()
            .first()
            .map(|c| c.brand().trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Unknown CPU".to_string());

        let load = System::load_average();

        let filter_lower = filter.trim().to_ascii_lowercase();
        let mut total_processes = 0usize;
        let mut running_processes = 0usize;
        let mut processes: Vec<ProcessInfo> = Vec::new();

        for (pid, proc_) in self.sys.processes() {
            total_processes += 1;
            let status_str = format!("{:?}", proc_.status());
            if status_str == "Run" {
                running_processes += 1;
            }
            let name = proc_.name().to_string_lossy().to_string();
            let cmd = proc_
                .cmd()
                .iter()
                .map(|s| s.to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join(" ");
            let pid_u32 = pid.as_u32();

            if !filter_lower.is_empty() {
                let matches_name = name.to_ascii_lowercase().contains(&filter_lower);
                let matches_cmd = cmd.to_ascii_lowercase().contains(&filter_lower);
                let matches_pid = pid_u32.to_string().contains(&filter_lower);
                if !matches_name && !matches_cmd && !matches_pid {
                    continue;
                }
            }

            let disk = proc_.disk_usage();
            processes.push(ProcessInfo {
                pid: pid_u32,
                ppid: proc_.parent().map(|p| p.as_u32()),
                name,
                cmd,
                cpu_percent: proc_.cpu_usage(),
                memory_bytes: proc_.memory(),
                virtual_bytes: proc_.virtual_memory(),
                disk_read_bytes: disk.read_bytes,
                disk_written_bytes: disk.written_bytes,
                status: status_str,
                run_time_secs: proc_.run_time(),
            });
        }

        match sort {
            ProcessSort::CpuDesc => processes.sort_by(|a, b| {
                b.cpu_percent
                    .partial_cmp(&a.cpu_percent)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| b.memory_bytes.cmp(&a.memory_bytes))
            }),
            ProcessSort::MemDesc => processes.sort_by(|a, b| {
                b.memory_bytes
                    .cmp(&a.memory_bytes)
                    .then_with(|| {
                        b.cpu_percent
                            .partial_cmp(&a.cpu_percent)
                            .unwrap_or(std::cmp::Ordering::Equal)
                    })
            }),
            ProcessSort::PidAsc => processes.sort_by_key(|p| p.pid),
            ProcessSort::NameAsc => processes.sort_by(|a, b| {
                a.name
                    .to_ascii_lowercase()
                    .cmp(&b.name.to_ascii_lowercase())
            }),
        }

        let mut seen_mounts = std::collections::HashSet::new();
        let disks: Vec<DiskMountInfo> = self
            .disks
            .iter()
            .filter_map(|d| {
                let mount = d.mount_point().to_string_lossy().to_string();
                if d.total_space() == 0 || !seen_mounts.insert(mount.clone()) {
                    return None;
                }
                // Skip noisy virtual/read-only macOS system snapshots other than / and /System/Volumes/Data
                #[cfg(target_os = "macos")]
                if mount.starts_with("/System/Volumes/") && mount != "/System/Volumes/Data" {
                    return None;
                }
                Some(DiskMountInfo {
                    name: d.name().to_string_lossy().to_string(),
                    mount_point: mount,
                    fs_type: d.file_system().to_string_lossy().to_string(),
                    total_bytes: d.total_space(),
                    available_bytes: d.available_space(),
                    is_removable: d.is_removable(),
                })
            })
            .collect();

        SystemSnapshot {
            hostname: System::host_name().unwrap_or_else(|| "unknown".to_string()),
            os_name: System::name().unwrap_or_else(|| std::env::consts::OS.to_string()),
            os_version: System::os_version().unwrap_or_else(|| "Unknown".to_string()),
            kernel_version: System::kernel_version().unwrap_or_else(|| "Unknown".to_string()),
            arch: std::env::consts::ARCH.to_string(),
            uptime_secs: System::uptime(),
            load_avg: (load.one, load.five, load.fifteen),
            cpu_brand,
            physical_cores: self.sys.physical_core_count().unwrap_or(per_core_cpu.len()),
            logical_cores: per_core_cpu.len(),
            global_cpu_percent: global_cpu,
            per_core_cpu,
            cpu_history: self.cpu_history.clone(),
            total_processes,
            running_processes,
            net_rx_bytes_per_sec: rx_rate,
            net_tx_bytes_per_sec: tx_rate,
            net_rx_total: rx_total,
            net_tx_total: tx_total,
            disks,
            processes,
        }
    }

    pub fn kill_process(&self, pid: u32, force: bool) -> Result<(), String> {
        let Some(process) = self.sys.process(Pid::from_u32(pid)) else {
            return Err(format!("Process PID {} no longer exists", pid));
        };
        let sig = if force { Signal::Kill } else { Signal::Term };
        if process.kill_with(sig).unwrap_or(false) {
            Ok(())
        } else if process.kill() {
            Ok(())
        } else {
            Err(format!(
                "Failed to signal PID {} (permission denied or protected process)",
                pid
            ))
        }
    }
}

fn sum_network_totals(networks: &Networks) -> (u64, u64) {
    let mut rx = 0u64;
    let mut tx = 0u64;
    for (_iface, data) in networks {
        rx = rx.saturating_add(data.total_received());
        tx = tx.saturating_add(data.total_transmitted());
    }
    (rx, tx)
}
