use crate::model::BiosStats;
#[cfg(target_os = "linux")]
use crate::util::read_trimmed;
#[cfg(target_os = "macos")]
use crate::util::run_cmd;

pub fn collect_bios_stats() -> BiosStats {
    #[cfg(target_os = "macos")]
    {
        collect_macos_bios()
    }
    #[cfg(target_os = "linux")]
    {
        collect_linux_bios()
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        BiosStats {
            platform: std::env::consts::OS.to_string(),
            ..Default::default()
        }
    }
}

#[cfg(target_os = "macos")]
fn collect_macos_bios() -> BiosStats {
    let mut stats = BiosStats {
        platform: "macOS".to_string(),
        manufacturer: "Apple Inc.".to_string(),
        bios_vendor: "Apple Boot ROM / iBoot".to_string(),
        ..Default::default()
    };

    if let Some(hw) = run_cmd("system_profiler", &["SPHardwareDataType"]) {
        for line in hw.lines() {
            let trimmed = line.trim();
            let Some((k, v)) = trimmed.split_once(':') else {
                continue;
            };
            let val = v.trim().to_string();
            match k.trim() {
                "Model Name" => stats.product_name = val,
                "Model Identifier" => stats.model_identifier = val,
                "Model Number" => stats.extra_fields.push(("Model Number".to_string(), val)),
                "Chip" | "Processor Name" => stats.cpu_model = val,
                "Total Number of Cores" => {
                    stats.extra_fields.push(("Core Topology".to_string(), val))
                }
                "System Firmware Version" | "Boot ROM Version" => stats.bios_version = val,
                "OS Loader Version" => stats.os_loader_version = val,
                "SMC Version (system)" => {
                    stats.extra_fields.push(("SMC Version".to_string(), val))
                }
                "Serial Number (system)" => stats.serial_number = val,
                "Hardware UUID" => stats.hardware_uuid = val,
                "Activation Lock Status" => stats.activation_lock = val,
                _ => {}
            }
        }
    }

    if let Some(ioreg) = run_cmd("ioreg", &["-rd1", "-c", "IOPlatformExpertDevice"]) {
        for line in ioreg.lines() {
            let trimmed = line.trim();
            if let Some(val) = extract_ioreg_string(trimmed, "time-stamp") {
                stats.bios_date = val;
            } else if let Some(val) = extract_ioreg_string(trimmed, "device-tree-tag") {
                stats
                    .extra_fields
                    .push(("Device Tree Tag".to_string(), val));
            } else if let Some(val) = extract_ioreg_string(trimmed, "target-type") {
                stats.board_name = val;
            } else if let Some(val) = extract_ioreg_string(trimmed, "manufacturer") {
                if !val.is_empty() {
                    stats.manufacturer = val;
                }
            } else if let Some(val) = extract_ioreg_string(trimmed, "IOPlatformSerialNumber") {
                if stats.serial_number.is_empty() {
                    stats.serial_number = val;
                }
            } else if let Some(val) = extract_ioreg_string(trimmed, "IOPlatformUUID") {
                if stats.hardware_uuid.is_empty() {
                    stats.hardware_uuid = val;
                }
            }
        }
    }

    let arch = std::env::consts::ARCH;
    if arch == "aarch64" {
        stats.boot_mode = "Apple Silicon iBoot (Secure Boot)".to_string();
        stats.board_vendor = "Apple Silicon SoC".to_string();
        stats.chassis_type = if stats.product_name.to_lowercase().contains("book") {
            "Laptop / Notebook".to_string()
        } else {
            "Desktop / Workstation".to_string()
        };
    } else {
        stats.boot_mode = "Apple EFI (x86_64)".to_string();
        stats.board_vendor = "Apple Logic Board".to_string();
        stats.chassis_type = "Mac x86_64".to_string();
    }

    if let Some(sip) = run_cmd("csrutil", &["status"]) {
        stats.security_status = sip
            .trim_start_matches("System Integrity Protection status:")
            .trim()
            .trim_end_matches('.')
            .to_string();
    }

    if stats.cpu_model.is_empty() {
        stats.cpu_model = run_cmd("sysctl", &["-n", "machdep.cpu.brand_string"])
            .unwrap_or_else(|| "Unknown".to_string());
    }
    stats.cpu_family_or_stepping = run_cmd("sysctl", &["-n", "hw.cpufamily"])
        .unwrap_or_else(|| std::env::consts::ARCH.to_string());
    stats.microcode_or_isa = format!("Arch: {}", std::env::consts::ARCH);
    stats.virtualization = run_cmd("sysctl", &["-n", "kern.hv_support"])
        .map(|v| {
            if v.trim() == "1" {
                "Hypervisor.framework Supported".to_string()
            } else {
                "Not Available".to_string()
            }
        })
        .unwrap_or_else(|| "Unknown".to_string());

    stats
}

#[cfg(target_os = "macos")]
fn extract_ioreg_string(line: &str, key: &str) -> Option<String> {
    let needle = format!("\"{}\" =", key);
    if !line.starts_with(&needle) {
        return None;
    }
    let (_, rhs) = line.split_once('=')?;
    let rhs = rhs.trim();
    // Handles both `"value"` and `<"value">`
    if rhs.starts_with("<\"") && rhs.ends_with("\">") {
        Some(rhs[2..rhs.len() - 2].to_string())
    } else if rhs.starts_with('"') && rhs.ends_with('"') && rhs.len() >= 2 {
        Some(rhs[1..rhs.len() - 1].to_string())
    } else {
        None
    }
}

#[cfg(target_os = "linux")]
fn collect_linux_bios() -> BiosStats {
    let mut stats = BiosStats {
        platform: "Linux".to_string(),
        manufacturer: read_dmi("sys_vendor").unwrap_or_else(|| "Unknown".to_string()),
        product_name: read_dmi("product_name").unwrap_or_else(|| "Unknown".to_string()),
        model_identifier: read_dmi("product_version").unwrap_or_else(|| "N/A".to_string()),
        bios_vendor: read_dmi("bios_vendor").unwrap_or_else(|| "Unknown".to_string()),
        bios_version: read_dmi("bios_version").unwrap_or_else(|| "Unknown".to_string()),
        bios_date: read_dmi("bios_date").unwrap_or_else(|| "Unknown".to_string()),
        os_loader_version: read_dmi("bios_release").unwrap_or_else(|| "N/A".to_string()),
        board_vendor: read_dmi("board_vendor").unwrap_or_else(|| "Unknown".to_string()),
        board_name: read_dmi("board_name").unwrap_or_else(|| "Unknown".to_string()),
        chassis_type: decode_chassis_type(read_dmi("chassis_type").as_deref()),
        serial_number: read_dmi("product_serial")
            .or_else(|| read_dmi("board_serial"))
            .unwrap_or_else(|| "Restricted (root required)".to_string()),
        hardware_uuid: read_dmi("product_uuid")
            .or_else(|| read_trimmed("/etc/machine-id"))
            .unwrap_or_else(|| "Restricted (root required)".to_string()),
        ..Default::default()
    };

    let is_uefi = std::path::Path::new("/sys/firmware/efi").exists();
    stats.boot_mode = if is_uefi {
        let bits = read_trimmed("/sys/firmware/efi/fw_platform_size")
            .map(|b| format!("{}-bit ", b))
            .unwrap_or_default();
        format!("{}UEFI", bits)
    } else {
        "Legacy BIOS (MBR / CSM)".to_string()
    };

    // Secure Boot status via efivars if readable
    stats.security_status = detect_linux_secure_boot(is_uefi);
    stats.activation_lock = "N/A (Linux)".to_string();

    if let Some(cpuinfo) = read_trimmed("/proc/cpuinfo") {
        let parsed = parse_linux_cpuinfo(&cpuinfo);
        stats.cpu_model = parsed.model_name;
        stats.cpu_family_or_stepping = parsed.family_stepping;
        stats.microcode_or_isa = parsed.microcode;
        stats.virtualization = parsed.virtualization;
    }

    if let Some(sku) = read_dmi("product_sku") {
        stats.extra_fields.push(("Product SKU".to_string(), sku));
    }
    if let Some(family) = read_dmi("product_family") {
        stats
            .extra_fields
            .push(("Product Family".to_string(), family));
    }
    if let Some(board_ver) = read_dmi("board_version") {
        stats
            .extra_fields
            .push(("Board Version".to_string(), board_ver));
    }

    stats
}

#[cfg(target_os = "linux")]
fn read_dmi(field: &str) -> Option<String> {
    let path = format!("/sys/class/dmi/id/{}", field);
    read_trimmed(&path)
}

#[cfg(target_os = "linux")]
fn detect_linux_secure_boot(is_uefi: bool) -> String {
    if !is_uefi {
        return "Disabled (Legacy BIOS)".to_string();
    }
    if let Ok(entries) = std::fs::read_dir("/sys/firmware/efi/efivars") {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with("SecureBoot-") {
                if let Ok(bytes) = std::fs::read(entry.path()) {
                    if let Some(&last) = bytes.last() {
                        return if last == 1 {
                            "UEFI Secure Boot: Enabled".to_string()
                        } else {
                            "UEFI Secure Boot: Disabled".to_string()
                        };
                    }
                }
            }
        }
    }
    "UEFI Secure Boot: Unknown".to_string()
}

#[allow(dead_code)]
pub fn decode_chassis_type(raw: Option<&str>) -> String {
    match raw.map(str::trim) {
        Some("1") => "Other".to_string(),
        Some("3") => "Desktop".to_string(),
        Some("4") => "Low Profile Desktop".to_string(),
        Some("6") => "Mini Tower".to_string(),
        Some("7") => "Tower".to_string(),
        Some("8") => "Portable".to_string(),
        Some("9") => "Laptop".to_string(),
        Some("10") => "Notebook".to_string(),
        Some("11") => "Hand Held".to_string(),
        Some("13") => "All in One".to_string(),
        Some("14") => "Sub Notebook".to_string(),
        Some("17") => "Main Server Chassis".to_string(),
        Some("23") => "Rack Mount Chassis".to_string(),
        Some("30") => "Tablet".to_string(),
        Some("31") => "Convertible".to_string(),
        Some("32") => "Detachable".to_string(),
        Some("35") => "Mini PC".to_string(),
        Some(other) => format!("Type {}", other),
        None => "Unknown".to_string(),
    }
}

#[derive(Debug, Default)]
#[allow(dead_code)]
pub struct CpuInfoParsed {
    pub model_name: String,
    pub family_stepping: String,
    pub microcode: String,
    pub virtualization: String,
}

#[allow(dead_code)]
pub fn parse_linux_cpuinfo(text: &str) -> CpuInfoParsed {
    let mut model_name = String::new();
    let mut family = String::new();
    let mut model = String::new();
    let mut stepping = String::new();
    let mut microcode = String::new();
    let mut flags = String::new();

    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() && !model_name.is_empty() {
            break;
        }
        let Some((k, v)) = line.split_once(':') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim();
        match key {
            "model name" | "Model" | "Hardware" => {
                if model_name.is_empty() {
                    model_name = val.to_string();
                }
            }
            "cpu family" => family = val.to_string(),
            "model" => model = val.to_string(),
            "stepping" => stepping = val.to_string(),
            "microcode" => microcode = val.to_string(),
            "flags" | "Features" => flags = val.to_string(),
            _ => {}
        }
    }

    let virt = if flags.split_whitespace().any(|f| f == "vmx") {
        "Intel VT-x Enabled".to_string()
    } else if flags.split_whitespace().any(|f| f == "svm") {
        "AMD-V Enabled".to_string()
    } else {
        "Unknown / Not Advertised".to_string()
    };

    let family_stepping = if !family.is_empty() {
        format!("Family {}, Model {}, Stepping {}", family, model, stepping)
    } else {
        std::env::consts::ARCH.to_string()
    };

    CpuInfoParsed {
        model_name: if model_name.is_empty() {
            "Unknown CPU".to_string()
        } else {
            model_name
        },
        family_stepping,
        microcode: if microcode.is_empty() {
            format!("Arch: {}", std::env::consts::ARCH)
        } else {
            format!("Microcode {}", microcode)
        },
        virtualization: virt,
    }
}
