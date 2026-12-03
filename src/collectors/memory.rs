use sysinfo::System;

use crate::model::{MemoryModule, MemoryStats};
#[cfg(target_os = "linux")]
use crate::util::read_trimmed;
use crate::util::run_cmd;

pub struct MemoryCollector {
    history: Vec<u64>,
    cached_modules: Option<Vec<MemoryModule>>,
}

impl MemoryCollector {
    pub fn new() -> Self {
        Self {
            history: vec![0; 60],
            cached_modules: None,
        }
    }

    pub fn collect(&mut self, sys: &System) -> MemoryStats {
        let total = sys.total_memory();
        let used = sys.used_memory();
        let free = sys.free_memory();
        let available = sys.available_memory();
        let swap_total = sys.total_swap();
        let swap_used = sys.used_swap();
        let swap_free = sys.free_swap();

        let used_pct = if total > 0 {
            ((used as f64 / total as f64) * 100.0).round().clamp(0.0, 100.0) as u64
        } else {
            0
        };
        self.history.push(used_pct);
        if self.history.len() > 60 {
            self.history.remove(0);
        }

        if self.cached_modules.is_none() {
            self.cached_modules = Some(collect_memory_modules());
        }

        let mut stats = MemoryStats {
            total_bytes: total,
            used_bytes: used,
            free_bytes: free,
            available_bytes: available,
            swap_total_bytes: swap_total,
            swap_used_bytes: swap_used,
            swap_free_bytes: swap_free,
            page_size_bytes: 4096,
            active_bytes: None,
            inactive_bytes: None,
            wired_or_kernel_bytes: None,
            compressed_bytes: None,
            cached_or_buffers_bytes: None,
            purgeable_or_reclaimable_bytes: None,
            shared_bytes: None,
            page_ins: None,
            page_outs: None,
            pressure_label: compute_pressure_label(total, available, swap_total, swap_used),
            architecture_note: String::new(),
            memory_history: self.history.clone(),
            modules: self.cached_modules.clone().unwrap_or_default(),
        };

        #[cfg(target_os = "macos")]
        enrich_macos_memory(&mut stats);

        #[cfg(target_os = "linux")]
        enrich_linux_memory(&mut stats);

        stats
    }
}

fn compute_pressure_label(total: u64, available: u64, swap_total: u64, swap_used: u64) -> String {
    if total == 0 {
        return "Unknown".to_string();
    }
    let avail_ratio = available as f64 / total as f64;
    let swap_ratio = if swap_total > 0 {
        swap_used as f64 / swap_total as f64
    } else {
        0.0
    };
    if avail_ratio < 0.08 || swap_ratio > 0.85 {
        "High (Critical)".to_string()
    } else if avail_ratio < 0.20 || swap_ratio > 0.50 {
        "Elevated (Warning)".to_string()
    } else {
        "Nominal (Healthy)".to_string()
    }
}

#[cfg(target_os = "macos")]
fn enrich_macos_memory(stats: &mut MemoryStats) {
    if let Some(vm_out) = run_cmd("vm_stat", &[]) {
        let parsed = parse_macos_vm_stat(&vm_out);
        stats.page_size_bytes = parsed.page_size;
        stats.active_bytes = parsed.active_pages.map(|p| p * parsed.page_size);
        stats.inactive_bytes = parsed.inactive_pages.map(|p| p * parsed.page_size);
        stats.wired_or_kernel_bytes = parsed.wired_pages.map(|p| p * parsed.page_size);
        stats.compressed_bytes = parsed.compressor_pages.map(|p| p * parsed.page_size);
        stats.cached_or_buffers_bytes = parsed.file_backed_pages.map(|p| p * parsed.page_size);
        stats.purgeable_or_reclaimable_bytes = parsed.purgeable_pages.map(|p| p * parsed.page_size);
        stats.page_ins = parsed.pageins;
        stats.page_outs = parsed.pageouts;

        // Recompute free/available cleanly when vm_stat is present
        if let Some(free_pages) = parsed.free_pages {
            stats.free_bytes = free_pages * parsed.page_size;
        }
        if stats.available_bytes == 0 {
            let reclaimable = stats.free_bytes
                + stats.inactive_bytes.unwrap_or(0)
                + stats.purgeable_or_reclaimable_bytes.unwrap_or(0);
            stats.available_bytes = if reclaimable > 0 {
                reclaimable.min(stats.total_bytes)
            } else {
                stats.total_bytes.saturating_sub(stats.used_bytes)
            };
        }
    }

    if let Some(level) = run_cmd("sysctl", &["-n", "kern.memorystatus_vm_pressure_level"]) {
        stats.pressure_label = match level.trim() {
            "1" => "Nominal (Normal)".to_string(),
            "2" => "Warning (Elevated)".to_string(),
            "4" => "Critical (High)".to_string(),
            _ => stats.pressure_label.clone(),
        };
    }

    if let Some(brand) = run_cmd("sysctl", &["-n", "machdep.cpu.brand_string"]) {
        if brand.contains("Apple") {
            stats.architecture_note = "Unified Memory Architecture (CPU + GPU shared)".to_string();
        } else {
            stats.architecture_note = "x86_64 System DRAM".to_string();
        }
    }
}

#[cfg(target_os = "linux")]
fn enrich_linux_memory(stats: &mut MemoryStats) {
    if let Some(meminfo) = read_trimmed("/proc/meminfo") {
        let parsed = parse_linux_meminfo(&meminfo);
        stats.active_bytes = parsed.active;
        stats.inactive_bytes = parsed.inactive;
        stats.wired_or_kernel_bytes = parsed.kernel_total();
        stats.cached_or_buffers_bytes = parsed.cached_and_buffers();
        stats.purgeable_or_reclaimable_bytes = parsed.sreclaimable;
        stats.shared_bytes = parsed.shmem;
        if let Some(avail) = parsed.mem_available {
            stats.available_bytes = avail;
        }
        if let Some(free) = parsed.mem_free {
            stats.free_bytes = free;
        }
    }
    stats.page_size_bytes = read_trimmed("/sys/kernel/mm/transparent_hugepage/hpage_pmd_size")
        .and_then(|_| None)
        .unwrap_or(4096);
    stats.architecture_note = "Linux Virtual Memory (/proc/meminfo)".to_string();
}

fn collect_memory_modules() -> Vec<MemoryModule> {
    #[cfg(target_os = "macos")]
    {
        if let Some(out) = run_cmd("system_profiler", &["SPMemoryDataType"]) {
            return parse_macos_spmemory(&out);
        }
        return Vec::new();
    }

    #[cfg(target_os = "linux")]
    {
        // Try dmidecode if available without prompting for password (e.g. root or readable /sys/firmware/dmi)
        if let Some(out) = run_cmd("dmidecode", &["-t", "memory"]) {
            let mods = parse_linux_dmidecode_memory(&out);
            if !mods.is_empty() {
                return mods;
            }
        }
        return Vec::new();
    }

    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        Vec::new()
    }
}

#[derive(Debug, Default)]
pub struct VmStatParsed {
    pub page_size: u64,
    pub free_pages: Option<u64>,
    pub active_pages: Option<u64>,
    pub inactive_pages: Option<u64>,
    pub wired_pages: Option<u64>,
    pub purgeable_pages: Option<u64>,
    pub file_backed_pages: Option<u64>,
    pub compressor_pages: Option<u64>,
    pub pageins: Option<u64>,
    pub pageouts: Option<u64>,
}

pub fn parse_macos_vm_stat(text: &str) -> VmStatParsed {
    let mut res = VmStatParsed {
        page_size: 4096,
        ..Default::default()
    };

    for line in text.lines() {
        let line = line.trim();
        if line.contains("page size of") {
            if let Some(num) = line
                .split("page size of")
                .nth(1)
                .and_then(|s| s.split_whitespace().next())
                .and_then(|n| n.parse::<u64>().ok())
            {
                res.page_size = num;
            }
            continue;
        }
        if let Some((key, val)) = line.split_once(':') {
            let clean_val = val.trim().trim_end_matches('.').replace(',', "");
            let Ok(num) = clean_val.parse::<u64>() else {
                continue;
            };
            match key.trim().trim_matches('"') {
                "Pages free" => res.free_pages = Some(num),
                "Pages active" => res.active_pages = Some(num),
                "Pages inactive" => res.inactive_pages = Some(num),
                "Pages wired down" => res.wired_pages = Some(num),
                "Pages purgeable" => res.purgeable_pages = Some(num),
                "File-backed pages" => res.file_backed_pages = Some(num),
                "Pages occupied by compressor" => res.compressor_pages = Some(num),
                "Pageins" => res.pageins = Some(num),
                "Pageouts" => res.pageouts = Some(num),
                _ => {}
            }
        }
    }
    res
}

pub fn parse_macos_spmemory(text: &str) -> Vec<MemoryModule> {
    let mut modules = Vec::new();
    let mut current = MemoryModule::default();
    let mut has_fields = false;

    for raw in text.lines() {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed == "Memory:" || trimmed == "Memory Slots:" {
            continue;
        }
        // Individual DIMM headers look like "DIMM0/BANK 0:" or "BANK 0/ChannelA-DIMM0:"
        if trimmed.ends_with(':') && !trimmed.contains(": ") {
            if has_fields {
                modules.push(current);
                current = MemoryModule::default();
                has_fields = false;
            }
            current.slot = trimmed.trim_end_matches(':').to_string();
            continue;
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            let key = k.trim();
            let val = v.trim().to_string();
            has_fields = true;
            match key {
                "Memory" | "Size" => current.size = val,
                "Type" => current.mem_type = val,
                "Speed" => current.speed = val,
                "Manufacturer" => current.manufacturer = val,
                "Part Number" => current.part_number = val,
                "Status" => current.status = val,
                _ => {}
            }
        }
    }
    if has_fields {
        if current.slot.is_empty() {
            current.slot = "Unified / On-Package".to_string();
        }
        if current.status.is_empty() {
            current.status = "OK".to_string();
        }
        modules.push(current);
    }
    modules
}

#[derive(Debug, Default)]
#[allow(dead_code)]
pub struct LinuxMeminfoParsed {
    pub mem_free: Option<u64>,
    pub mem_available: Option<u64>,
    pub buffers: Option<u64>,
    pub cached: Option<u64>,
    pub active: Option<u64>,
    pub inactive: Option<u64>,
    pub slab: Option<u64>,
    pub sreclaimable: Option<u64>,
    pub kernel_stack: Option<u64>,
    pub page_tables: Option<u64>,
    pub shmem: Option<u64>,
}

#[allow(dead_code)]
impl LinuxMeminfoParsed {
    pub fn cached_and_buffers(&self) -> Option<u64> {
        match (self.buffers, self.cached) {
            (Some(b), Some(c)) => Some(b + c),
            (Some(b), None) => Some(b),
            (None, Some(c)) => Some(c),
            (None, None) => None,
        }
    }

    #[allow(dead_code)]
    pub fn kernel_total(&self) -> Option<u64> {
        let sum = self.slab.unwrap_or(0)
            + self.kernel_stack.unwrap_or(0)
            + self.page_tables.unwrap_or(0);
        if sum > 0 {
            Some(sum)
        } else {
            None
        }
    }
}

#[allow(dead_code)]
pub fn parse_linux_meminfo(text: &str) -> LinuxMeminfoParsed {
    let mut parsed = LinuxMeminfoParsed::default();
    for line in text.lines() {
        let Some((k, rest)) = line.split_once(':') else {
            continue;
        };
        let parts: Vec<&str> = rest.split_whitespace().collect();
        let Some(val_kb) = parts.first().and_then(|s| s.parse::<u64>().ok()) else {
            continue;
        };
        let bytes = if parts.get(1) == Some(&"kB") {
            val_kb * 1024
        } else {
            val_kb
        };
        match k.trim() {
            "MemFree" => parsed.mem_free = Some(bytes),
            "MemAvailable" => parsed.mem_available = Some(bytes),
            "Buffers" => parsed.buffers = Some(bytes),
            "Cached" => parsed.cached = Some(bytes),
            "Active" => parsed.active = Some(bytes),
            "Inactive" => parsed.inactive = Some(bytes),
            "Slab" => parsed.slab = Some(bytes),
            "SReclaimable" => parsed.sreclaimable = Some(bytes),
            "KernelStack" => parsed.kernel_stack = Some(bytes),
            "PageTables" => parsed.page_tables = Some(bytes),
            "Shmem" => parsed.shmem = Some(bytes),
            _ => {}
        }
    }
    parsed
}

#[allow(dead_code)]
pub fn parse_linux_dmidecode_memory(text: &str) -> Vec<MemoryModule> {
    let mut modules = Vec::new();
    for block in text.split("Memory Device") {
        let mut m = MemoryModule::default();
        let mut has_size = false;
        for line in block.lines() {
            let trimmed = line.trim();
            let Some((k, v)) = trimmed.split_once(':') else {
                continue;
            };
            let val = v.trim();
            match k.trim() {
                "Size" => {
                    if val != "No Module Installed" && !val.is_empty() {
                        has_size = true;
                        m.size = val.to_string();
                    }
                }
                "Locator" => m.slot = val.to_string(),
                "Type" => m.mem_type = val.to_string(),
                "Speed" => m.speed = val.to_string(),
                "Manufacturer" => m.manufacturer = val.to_string(),
                "Part Number" => m.part_number = val.to_string(),
                _ => {}
            }
        }
        if has_size {
            m.status = "Installed".to_string();
            modules.push(m);
        }
    }
    modules
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_macos_vm_stat() {
        let sample = "\
Mach Virtual Memory Statistics: (page size of 16384 bytes)
Pages free:                                     9176.
Pages active:                                 416412.
Pages inactive:                               414176.
Pages wired down:                             171515.
Pages purgeable:                               11280.
File-backed pages:                            276276.
Pages occupied by compressor:                 525324.
Pageins:                                   161033660.
Pageouts:                                    3303091.
";
        let parsed = parse_macos_vm_stat(sample);
        assert_eq!(parsed.page_size, 16384);
        assert_eq!(parsed.free_pages, Some(9176));
        assert_eq!(parsed.active_pages, Some(416412));
        assert_eq!(parsed.wired_pages, Some(171515));
        assert_eq!(parsed.compressor_pages, Some(525324));
    }

    #[test]
    fn test_parse_macos_spmemory() {
        let sample = "\
Memory:

      Memory: 24 GB
      Type: LPDDR5
      Manufacturer: Micron
";
        let mods = parse_macos_spmemory(sample);
        assert_eq!(mods.len(), 1);
        assert_eq!(mods[0].size, "24 GB");
        assert_eq!(mods[0].mem_type, "LPDDR5");
        assert_eq!(mods[0].manufacturer, "Micron");
    }

    #[test]
    fn test_parse_linux_meminfo() {
        let sample = "\
MemTotal:       16384000 kB
MemFree:         2048000 kB
MemAvailable:    8192000 kB
Buffers:          512000 kB
Cached:          4096000 kB
Active:          6000000 kB
Inactive:        3000000 kB
Slab:             600000 kB
SReclaimable:     400000 kB
";
        let parsed = parse_linux_meminfo(sample);
        assert_eq!(parsed.mem_available, Some(8192000 * 1024));
        assert_eq!(parsed.cached_and_buffers(), Some((512000 + 4096000) * 1024));
    }
}
