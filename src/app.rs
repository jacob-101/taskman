use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use ratatui::widgets::TableState;

use crate::collectors::battery::collect_battery_stats;
use crate::collectors::bios::collect_bios_stats;
use crate::collectors::files::{
    default_scan_root, home_dir, sort_file_entries, spawn_file_scan, FileScanMsg,
};
use crate::collectors::memory::MemoryCollector;
use crate::collectors::system::SystemCollector;
use crate::model::{
    BatteryStats, BiosStats, FileEntry, FileScanResult, FileSort, MemoryStats, ProcessSort,
    ScanStatus, SystemSnapshot, Tab,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputMode {
    Normal,
    ProcessFilter,
    FileFilter,
    PathPrompt,
}

pub struct App {
    pub active_tab: Tab,
    pub should_quit: bool,
    pub paused: bool,
    pub show_help: bool,
    pub mask_sensitive: bool,
    pub refresh_interval: Duration,

    pub system_collector: SystemCollector,
    pub memory_collector: MemoryCollector,

    pub snapshot: SystemSnapshot,
    pub memory: MemoryStats,
    pub bios: BiosStats,
    pub battery: BatteryStats,

    pub process_sort: ProcessSort,
    pub process_filter: String,
    pub proc_table_state: TableState,
    pub confirm_kill: Option<(u32, String)>,

    pub files: FileScanResult,
    pub file_sort: FileSort,
    pub file_filter: String,
    pub include_hidden: bool,
    pub file_table_state: TableState,
    pub scan_root: PathBuf,
    pub scan_id: u64,
    pub scan_cancel: Arc<AtomicBool>,
    pub scan_tx: Sender<FileScanMsg>,
    pub scan_rx: Receiver<FileScanMsg>,

    pub input_mode: InputMode,
    pub path_input: String,
    pub status_banner: Option<(String, bool, Instant)>,

    last_slow_refresh: Instant,
}

impl App {
    pub fn new(initial_tab: Tab, scan_root: Option<PathBuf>, refresh_ms: u64) -> Self {
        let mut system_collector = SystemCollector::new();
        let mut memory_collector = MemoryCollector::new();
        let snapshot = system_collector.refresh(ProcessSort::CpuDesc, "");
        let memory = memory_collector.collect(system_collector.sys());
        let bios = collect_bios_stats();
        let battery = collect_battery_stats();

        let root = scan_root.unwrap_or_else(default_scan_root);
        let (scan_tx, scan_rx) = mpsc::channel();
        let scan_cancel = Arc::new(AtomicBool::new(false));

        let mut app = Self {
            active_tab: initial_tab,
            should_quit: false,
            paused: false,
            show_help: false,
            mask_sensitive: false,
            refresh_interval: Duration::from_millis(refresh_ms.max(250)),
            system_collector,
            memory_collector,
            snapshot,
            memory,
            bios,
            battery,
            process_sort: ProcessSort::CpuDesc,
            process_filter: String::new(),
            proc_table_state: TableState::default().with_selected(0),
            confirm_kill: None,
            files: FileScanResult {
                root: root.clone(),
                ..Default::default()
            },
            file_sort: FileSort::SizeDesc,
            file_filter: String::new(),
            include_hidden: false,
            file_table_state: TableState::default().with_selected(0),
            scan_root: root.clone(),
            scan_id: 0,
            scan_cancel,
            scan_tx,
            scan_rx,
            input_mode: InputMode::Normal,
            path_input: root.to_string_lossy().to_string(),
            status_banner: None,
            last_slow_refresh: Instant::now(),
        };

        app.start_file_scan(root);
        app
    }

    pub fn set_status(&mut self, msg: impl Into<String>, is_error: bool) {
        self.status_banner = Some((msg.into(), is_error, Instant::now()));
    }

    pub fn tick(&mut self) {
        self.poll_file_scan();

        if let Some((_, _, when)) = &self.status_banner {
            if when.elapsed() > Duration::from_secs(4) {
                self.status_banner = None;
            }
        }

        if self.paused {
            return;
        }

        self.snapshot = self
            .system_collector
            .refresh(self.process_sort, &self.process_filter);
        self.memory = self.memory_collector.collect(self.system_collector.sys());

        // Clamp process table selection
        let proc_len = self.snapshot.processes.len();
        if proc_len == 0 {
            self.proc_table_state.select(None);
        } else {
            let sel = self.proc_table_state.selected().unwrap_or(0);
            self.proc_table_state.select(Some(sel.min(proc_len - 1)));
        }

        // Refresh battery every 10 seconds
        if self.last_slow_refresh.elapsed() >= Duration::from_secs(10) {
            self.battery = collect_battery_stats();
            self.last_slow_refresh = Instant::now();
        }
    }

    pub fn force_refresh(&mut self) {
        let was_paused = self.paused;
        self.paused = false;
        self.tick();
        self.battery = collect_battery_stats();
        self.paused = was_paused;
        self.set_status("Refreshed system, memory, and battery telemetry", false);
    }

    pub fn start_file_scan(&mut self, root: PathBuf) {
        if !root.exists() {
            self.files.status = ScanStatus::Failed(format!("Path does not exist: {}", root.display()));
            self.set_status(format!("Path not found: {}", root.display()), true);
            return;
        }
        self.scan_cancel.store(true, Ordering::Relaxed);
        self.scan_id = self.scan_id.wrapping_add(1);
        let cancel = Arc::new(AtomicBool::new(false));
        self.scan_cancel = cancel.clone();
        self.scan_root = root.clone();
        self.path_input = root.to_string_lossy().to_string();
        self.files = FileScanResult {
            root: root.clone(),
            entries: Vec::new(),
            total_bytes: 0,
            total_files: 0,
            total_dirs: 0,
            status: ScanStatus::Scanning {
                files_seen: 0,
                dirs_seen: 0,
                bytes_seen: 0,
            },
        };
        self.file_table_state.select(Some(0));

        spawn_file_scan(
            self.scan_id,
            root,
            self.include_hidden,
            5000,
            cancel,
            self.scan_tx.clone(),
        );
    }

    fn poll_file_scan(&mut self) {
        while let Ok(msg) = self.scan_rx.try_recv() {
            match msg {
                FileScanMsg::Progress {
                    scan_id,
                    files_seen,
                    dirs_seen,
                    bytes_seen,
                } if scan_id == self.scan_id => {
                    self.files.status = ScanStatus::Scanning {
                        files_seen,
                        dirs_seen,
                        bytes_seen,
                    };
                    self.files.total_files = files_seen;
                    self.files.total_dirs = dirs_seen;
                    self.files.total_bytes = bytes_seen;
                }
                FileScanMsg::Finished {
                    scan_id,
                    mut result,
                } if scan_id == self.scan_id => {
                    sort_file_entries(&mut result.entries, self.file_sort);
                    self.files = result;
                    if self.files.entries.is_empty() {
                        self.file_table_state.select(None);
                    } else {
                        self.file_table_state.select(Some(0));
                    }
                }
                _ => {}
            }
        }
    }

    pub fn filtered_files(&self) -> Vec<&FileEntry> {
        if self.file_filter.trim().is_empty() {
            return self.files.entries.iter().collect();
        }
        let q = self.file_filter.trim().to_ascii_lowercase();
        self.files
            .entries
            .iter()
            .filter(|e| {
                e.name.to_ascii_lowercase().contains(&q)
                    || e.path.to_string_lossy().to_ascii_lowercase().contains(&q)
            })
            .collect()
    }

    pub fn cycle_process_sort(&mut self) {
        self.process_sort = self.process_sort.next();
        self.snapshot = self
            .system_collector
            .refresh(self.process_sort, &self.process_filter);
        self.set_status(
            format!("Processes sorted by {}", self.process_sort.label()),
            false,
        );
    }

    pub fn cycle_file_sort(&mut self) {
        self.file_sort = self.file_sort.next();
        sort_file_entries(&mut self.files.entries, self.file_sort);
        self.set_status(format!("Files sorted by {}", self.file_sort.label()), false);
    }

    pub fn move_selection(&mut self, delta: isize) {
        match self.active_tab {
            Tab::Processes => {
                let len = self.snapshot.processes.len();
                move_table_sel(&mut self.proc_table_state, len, delta);
            }
            Tab::Files => {
                let len = self.filtered_files().len();
                move_table_sel(&mut self.file_table_state, len, delta);
            }
            _ => {}
        }
    }

    pub fn selected_process(&self) -> Option<&crate::model::ProcessInfo> {
        let idx = self.proc_table_state.selected()?;
        self.snapshot.processes.get(idx)
    }

    pub fn selected_file(&self) -> Option<FileEntry> {
        let idx = self.file_table_state.selected()?;
        self.filtered_files().get(idx).copied().cloned()
    }

    pub fn jump_home(&mut self) {
        self.start_file_scan(home_dir());
    }

    pub fn jump_parent(&mut self) {
        if let Some(parent) = self.scan_root.parent() {
            self.start_file_scan(parent.to_path_buf());
        }
    }

    pub fn open_selected_file_dir(&mut self) {
        if let Some(f) = self.selected_file() {
            if let Some(parent) = f.path.parent() {
                if parent != self.scan_root {
                    self.start_file_scan(parent.to_path_buf());
                }
            }
        }
    }

    pub fn request_kill_selected(&mut self) {
        if let Some(proc_) = self.selected_process() {
            self.confirm_kill = Some((proc_.pid, proc_.name.clone()));
        }
    }

    pub fn execute_kill(&mut self, force: bool) {
        if let Some((pid, name)) = self.confirm_kill.take() {
            match self.system_collector.kill_process(pid, force) {
                Ok(()) => {
                    let kind = if force { "SIGKILL" } else { "SIGTERM" };
                    self.set_status(format!("Sent {} to {} (PID {})", kind, name, pid), false);
                    self.snapshot = self
                        .system_collector
                        .refresh(self.process_sort, &self.process_filter);
                }
                Err(e) => {
                    self.set_status(e, true);
                }
            }
        }
    }
}

fn move_table_sel(state: &mut TableState, len: usize, delta: isize) {
    if len == 0 {
        state.select(None);
        return;
    }
    let current = state.selected().unwrap_or(0) as isize;
    let next = (current + delta).clamp(0, (len - 1) as isize) as usize;
    state.select(Some(next));
}
