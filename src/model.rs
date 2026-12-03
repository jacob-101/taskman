use std::path::PathBuf;
use std::time::{Duration, SystemTime};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Overview,
    Processes,
    Memory,
    Files,
    Bios,
    Battery,
}

impl Tab {
    pub const ALL: [Tab; 6] = [
        Tab::Overview,
        Tab::Processes,
        Tab::Memory,
        Tab::Files,
        Tab::Bios,
        Tab::Battery,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Tab::Overview => "1:Overview",
            Tab::Processes => "2:Processes",
            Tab::Memory => "3:Memory",
            Tab::Files => "4:Files by Size",
            Tab::Bios => "5:BIOS & System",
            Tab::Battery => "6:Battery",
        }
    }

    pub fn next(self) -> Self {
        let idx = Self::ALL.iter().position(|&t| t == self).unwrap_or(0);
        Self::ALL[(idx + 1) % Self::ALL.len()]
    }

    pub fn prev(self) -> Self {
        let idx = Self::ALL.iter().position(|&t| t == self).unwrap_or(0);
        Self::ALL[(idx + Self::ALL.len() - 1) % Self::ALL.len()]
    }

    pub fn from_index(idx: usize) -> Option<Self> {
        Self::ALL.get(idx).copied()
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "1" | "overview" | "summary" | "sys" | "system" => Some(Tab::Overview),
            "2" | "proc" | "procs" | "processes" => Some(Tab::Processes),
            "3" | "mem" | "memory" | "ram" => Some(Tab::Memory),
            "4" | "file" | "files" | "disk" | "storage" => Some(Tab::Files),
            "5" | "bios" | "firmware" | "hw" | "hardware" => Some(Tab::Bios),
            "6" | "bat" | "battery" | "power" => Some(Tab::Battery),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProcessSort {
    CpuDesc,
    MemDesc,
    PidAsc,
    NameAsc,
}

impl ProcessSort {
    pub fn next(self) -> Self {
        match self {
            ProcessSort::CpuDesc => ProcessSort::MemDesc,
            ProcessSort::MemDesc => ProcessSort::PidAsc,
            ProcessSort::PidAsc => ProcessSort::NameAsc,
            ProcessSort::NameAsc => ProcessSort::CpuDesc,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ProcessSort::CpuDesc => "CPU %",
            ProcessSort::MemDesc => "Memory",
            ProcessSort::PidAsc => "PID",
            ProcessSort::NameAsc => "Name",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ProcessInfo {
    pub pid: u32,
    pub ppid: Option<u32>,
    pub name: String,
    pub cmd: String,
    pub cpu_percent: f32,
    pub memory_bytes: u64,
    pub virtual_bytes: u64,
    pub disk_read_bytes: u64,
    pub disk_written_bytes: u64,
    pub status: String,
    pub run_time_secs: u64,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct DiskMountInfo {
    pub name: String,
    pub mount_point: String,
    pub fs_type: String,
    pub total_bytes: u64,
    pub available_bytes: u64,
    pub is_removable: bool,
}

#[derive(Debug, Clone, Default)]
#[allow(dead_code)]
pub struct SystemSnapshot {
    pub hostname: String,
    pub os_name: String,
    pub os_version: String,
    pub kernel_version: String,
    pub arch: String,
    pub uptime_secs: u64,
    pub load_avg: (f64, f64, f64),
    pub cpu_brand: String,
    pub physical_cores: usize,
    pub logical_cores: usize,
    pub global_cpu_percent: f32,
    pub per_core_cpu: Vec<f32>,
    pub cpu_history: Vec<u64>,
    pub total_processes: usize,
    pub running_processes: usize,
    pub net_rx_bytes_per_sec: u64,
    pub net_tx_bytes_per_sec: u64,
    pub net_rx_total: u64,
    pub net_tx_total: u64,
    pub disks: Vec<DiskMountInfo>,
    pub processes: Vec<ProcessInfo>,
}

#[derive(Debug, Clone, Default)]
pub struct MemoryModule {
    pub slot: String,
    pub size: String,
    pub mem_type: String,
    pub speed: String,
    pub manufacturer: String,
    pub part_number: String,
    pub status: String,
}

#[derive(Debug, Clone, Default)]
#[allow(dead_code)]
pub struct MemoryStats {
    pub total_bytes: u64,
    pub used_bytes: u64,
    pub free_bytes: u64,
    pub available_bytes: u64,
    pub swap_total_bytes: u64,
    pub swap_used_bytes: u64,
    pub swap_free_bytes: u64,
    pub page_size_bytes: u64,
    // Detailed internal segments (bytes)
    pub active_bytes: Option<u64>,
    pub inactive_bytes: Option<u64>,
    pub wired_or_kernel_bytes: Option<u64>,
    pub compressed_bytes: Option<u64>,
    pub cached_or_buffers_bytes: Option<u64>,
    pub purgeable_or_reclaimable_bytes: Option<u64>,
    pub shared_bytes: Option<u64>,
    pub page_ins: Option<u64>,
    pub page_outs: Option<u64>,
    pub pressure_label: String,
    pub architecture_note: String,
    pub memory_history: Vec<u64>,
    pub modules: Vec<MemoryModule>,
}

#[derive(Debug, Clone, Default)]
pub struct BiosStats {
    pub platform: String,
    pub manufacturer: String,
    pub product_name: String,
    pub model_identifier: String,
    pub bios_vendor: String,
    pub bios_version: String,
    pub bios_date: String,
    pub os_loader_version: String,
    pub boot_mode: String,
    pub board_vendor: String,
    pub board_name: String,
    pub chassis_type: String,
    pub serial_number: String,
    pub hardware_uuid: String,
    pub security_status: String,
    pub activation_lock: String,
    pub cpu_model: String,
    pub cpu_family_or_stepping: String,
    pub microcode_or_isa: String,
    pub virtualization: String,
    pub extra_fields: Vec<(String, String)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum BatteryHealthLevel {
    Excellent,
    Good,
    Fair,
    Poor,
    Critical,
    NoBattery,
    Unknown,
}

impl BatteryHealthLevel {
    pub fn label(self) -> &'static str {
        match self {
            BatteryHealthLevel::Excellent => "Excellent",
            BatteryHealthLevel::Good => "Normal / Good",
            BatteryHealthLevel::Fair => "Fair / Aging",
            BatteryHealthLevel::Poor => "Poor / Service Soon",
            BatteryHealthLevel::Critical => "Critical / Replace",
            BatteryHealthLevel::NoBattery => "AC / No Battery",
            BatteryHealthLevel::Unknown => "Unknown",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatteryGenTier {
    CurrentGen,
    RecentGen,
    AgingGen,
    LegacyGen,
    Unknown,
}

impl BatteryGenTier {
    pub fn label(self) -> &'static str {
        match self {
            BatteryGenTier::CurrentGen => "Current Gen (< 1.5 yrs)",
            BatteryGenTier::RecentGen => "Recent Gen (1.5 - 3 yrs)",
            BatteryGenTier::AgingGen => "Aging Gen (3 - 5 yrs)",
            BatteryGenTier::LegacyGen => "Legacy Gen (5+ yrs)",
            BatteryGenTier::Unknown => "Generation Unknown",
        }
    }
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct BatteryDevice {
    pub name: String,
    pub manufacturer: String,
    pub model: String,
    pub serial: String,
    pub chemistry: String,
    pub state: String,
    pub charge_percent: Option<f64>,
    pub health_percent: Option<f64>,
    pub health_level: BatteryHealthLevel,
    pub condition_raw: String,
    pub cycle_count: Option<u32>,
    pub design_cycle_count: Option<u32>,
    pub design_capacity: Option<f64>,
    pub full_charge_capacity: Option<f64>,
    pub current_capacity: Option<f64>,
    pub capacity_unit: String,
    pub voltage_mv: Option<f64>,
    pub amperage_ma: Option<f64>,
    pub power_watts: Option<f64>,
    pub temperature_c: Option<f64>,
    pub time_remaining_mins: Option<u32>,
    pub manufacture_date: Option<String>,
    pub age_description: String,
    pub generation_label: String,
    pub generation_tier: BatteryGenTier,
    pub firmware_revision: Option<String>,
    pub hardware_revision: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct BatteryStats {
    pub has_battery: bool,
    pub power_source: String,
    pub adapter_info: Option<String>,
    pub adapter_watts: Option<u32>,
    pub low_power_mode: Option<bool>,
    pub batteries: Vec<BatteryDevice>,
    pub note: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileSort {
    SizeDesc,
    SizeAsc,
    NameAsc,
    ModifiedDesc,
}

impl FileSort {
    pub fn next(self) -> Self {
        match self {
            FileSort::SizeDesc => FileSort::SizeAsc,
            FileSort::SizeAsc => FileSort::NameAsc,
            FileSort::NameAsc => FileSort::ModifiedDesc,
            FileSort::ModifiedDesc => FileSort::SizeDesc,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            FileSort::SizeDesc => "Size (Largest First)",
            FileSort::SizeAsc => "Size (Smallest First)",
            FileSort::NameAsc => "Name (A-Z)",
            FileSort::ModifiedDesc => "Modified (Newest)",
        }
    }
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct FileEntry {
    pub name: String,
    pub path: PathBuf,
    pub size_bytes: u64,
    pub is_dir: bool,
    pub modified: Option<SystemTime>,
    pub extension: String,
}

#[derive(Debug, Clone)]
pub enum ScanStatus {
    Idle,
    Scanning {
        files_seen: usize,
        dirs_seen: usize,
        bytes_seen: u64,
    },
    Complete {
        elapsed: Duration,
        skipped_errors: usize,
    },
    Failed(String),
}

#[derive(Debug, Clone)]
pub struct FileScanResult {
    pub root: PathBuf,
    pub entries: Vec<FileEntry>,
    pub total_bytes: u64,
    pub total_files: usize,
    pub total_dirs: usize,
    pub status: ScanStatus,
}

impl Default for FileScanResult {
    fn default() -> Self {
        Self {
            root: PathBuf::from("."),
            entries: Vec::new(),
            total_bytes: 0,
            total_files: 0,
            total_dirs: 0,
            status: ScanStatus::Idle,
        }
    }
}
