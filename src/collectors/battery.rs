use chrono::{Local, NaiveDate};

use crate::model::{BatteryDevice, BatteryGenTier, BatteryHealthLevel, BatteryStats};
#[cfg(target_os = "linux")]
use crate::util::read_trimmed;
#[cfg(target_os = "macos")]
use crate::util::run_cmd;

pub fn collect_battery_stats() -> BatteryStats {
    #[cfg(target_os = "macos")]
    {
        collect_macos_battery()
    }
    #[cfg(target_os = "linux")]
    {
        collect_linux_battery()
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        BatteryStats {
            has_battery: false,
            power_source: "Unknown".to_string(),
            note: "Battery inspection is supported on Linux and macOS.".to_string(),
            ..Default::default()
        }
    }
}

pub fn classify_health(health_pct: Option<f64>, raw_condition: &str) -> BatteryHealthLevel {
    let lower = raw_condition.to_ascii_lowercase();
    if lower.contains("replace now") || lower.contains("dead") || lower.contains("critical") {
        return BatteryHealthLevel::Critical;
    }
    if lower.contains("service") || lower.contains("replace soon") || lower.contains("poor") {
        return BatteryHealthLevel::Poor;
    }
    match health_pct {
        Some(pct) if pct >= 90.0 => BatteryHealthLevel::Excellent,
        Some(pct) if pct >= 80.0 => BatteryHealthLevel::Good,
        Some(pct) if pct >= 65.0 => BatteryHealthLevel::Fair,
        Some(pct) if pct >= 50.0 => BatteryHealthLevel::Poor,
        Some(_) => BatteryHealthLevel::Critical,
        None => {
            if lower.contains("normal") || lower.contains("good") {
                BatteryHealthLevel::Good
            } else {
                BatteryHealthLevel::Unknown
            }
        }
    }
}

pub fn classify_generation(
    mfg_date: Option<NaiveDate>,
    chemistry: &str,
    design_cycles: Option<u32>,
    fw_rev: Option<&str>,
) -> (String, BatteryGenTier, String) {
    let today = Local::now().date_naive();
    if let Some(d) = mfg_date {
        let days = (today - d).num_days().max(0);
        let years = days as f64 / 365.25;
        let tier = if years < 1.5 {
            BatteryGenTier::CurrentGen
        } else if years < 3.0 {
            BatteryGenTier::RecentGen
        } else if years < 5.0 {
            BatteryGenTier::AgingGen
        } else {
            BatteryGenTier::LegacyGen
        };
        let age_desc = if years >= 1.0 {
            format!("{:.1} yrs old", years)
        } else {
            let months = (days as f64 / 30.4375).round() as i64;
            format!("{} mo old", months.max(0))
        };
        let chem = if chemistry.is_empty() {
            "Li-Ion".to_string()
        } else {
            chemistry.to_string()
        };
        let gen_label = format!("{} · {} ({})", chem, d.format("%Y-%m-%d"), age_desc);
        return (age_desc, tier, gen_label);
    }

    // Fallback generation description based on chemistry + cycle design + firmware
    let mut parts = Vec::new();
    if !chemistry.is_empty() {
        parts.push(chemistry.to_string());
    }
    if let Some(dc) = design_cycles {
        parts.push(format!("{}-cycle cell design", dc));
    }
    if let Some(fw) = fw_rev {
        if !fw.is_empty() {
            parts.push(format!("FW {}", fw));
        }
    }
    let gen_label = if parts.is_empty() {
        "Unknown Generation".to_string()
    } else {
        parts.join(" · ")
    };

    (
        "Manufacture date unavailable".to_string(),
        BatteryGenTier::Unknown,
        gen_label,
    )
}

/// Decodes Smart Battery System (SBS) 16-bit packed ManufactureDate:
/// `(year - 1980) << 9 | (month << 5) | day`
pub fn decode_sbs_manufacture_date(raw: u32) -> Option<NaiveDate> {
    if raw == 0 {
        return None;
    }
    let year = ((raw >> 9) & 0x7f) as i32 + 1980;
    let month = (raw >> 5) & 0x0f;
    let day = raw & 0x1f;
    if !(1990..=2050).contains(&year) || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    NaiveDate::from_ymd_opt(year, month, day)
}

#[cfg(target_os = "macos")]
fn collect_macos_battery() -> BatteryStats {
    let mut stats = BatteryStats::default();
    let sp_power = run_cmd("system_profiler", &["SPPowerDataType"]).unwrap_or_default();
    let ioreg_bat = run_cmd("ioreg", &["-rn", "AppleSmartBattery"]).unwrap_or_default();
    let pmset_bat = run_cmd("pmset", &["-g", "batt"]).unwrap_or_default();

    // Determine power source & adapter details from system_profiler + pmset
    if pmset_bat.contains("AC Power") || sp_power.contains("Current Power Source: Yes") {
        stats.power_source = "AC Power".to_string();
    } else if pmset_bat.contains("Battery Power") {
        stats.power_source = "Battery Power".to_string();
    } else {
        stats.power_source = "AC Power".to_string();
    }

    for line in sp_power.lines() {
        let trimmed = line.trim();
        if let Some((k, v)) = trimmed.split_once(':') {
            let val = v.trim();
            match k.trim() {
                "Wattage (W)" => {
                    if let Ok(w) = val.parse::<u32>() {
                        stats.adapter_watts = Some(w);
                    }
                }
                "Name" if stats.adapter_info.is_none() && !val.is_empty() => {
                    stats.adapter_info = Some(val.to_string());
                }
                "Low Power Mode" => {
                    stats.low_power_mode = Some(val.eq_ignore_ascii_case("Yes"));
                }
                _ => {}
            }
        }
    }

    if ioreg_bat.trim().is_empty() && !sp_power.contains("Charge Information:") {
        stats.has_battery = false;
        stats.note =
            "No internal battery detected (Desktop Mac / AC-powered system).".to_string();
        return stats;
    }

    let device = parse_macos_battery_info(&ioreg_bat, &sp_power);
    if let Some(dev) = device {
        stats.has_battery = true;
        stats.batteries.push(dev);
    } else {
        stats.has_battery = false;
        stats.note = "No internal battery detected.".to_string();
    }
    stats
}

pub fn parse_macos_battery_info(ioreg: &str, sp_power: &str) -> Option<BatteryDevice> {
    if ioreg.trim().is_empty() && !sp_power.contains("Charge Information:") {
        return None;
    }

    let mut installed = true;
    let mut is_charging = false;
    let mut fully_charged = false;
    let mut external_connected = false;
    let mut current_cap: Option<f64> = None;
    let mut max_cap: Option<f64> = None;
    let mut raw_max_cap: Option<f64> = None;
    let mut design_cap: Option<f64> = None;
    let mut cycle_count: Option<u32> = None;
    let mut design_cycle_count: Option<u32> = None;
    let mut voltage_mv: Option<f64> = None;
    let mut amperage_ma: Option<f64> = None;
    let mut temp_raw: Option<f64> = None;
    let mut time_rem: Option<u32> = None;
    let mut mfg_date_raw: Option<u32> = None;
    let mut manufacturer = String::new();
    let mut model = String::new();
    let mut serial = String::new();
    let mut fw_rev: Option<String> = None;
    let mut hw_rev: Option<String> = None;
    let mut sp_condition = String::new();
    let mut sp_max_cap_pct: Option<f64> = None;

    for line in ioreg.lines() {
        let trimmed = line.trim();
        let Some((k_raw, v_raw)) = trimmed.split_once('=') else {
            continue;
        };
        let key = k_raw.trim().trim_matches('"');
        let val = v_raw.trim();

        match key {
            "BatteryInstalled" => installed = val == "Yes",
            "IsCharging" => is_charging = val == "Yes",
            "FullyCharged" => fully_charged = val == "Yes",
            "ExternalConnected" => external_connected = val == "Yes",
            "CurrentCapacity" => current_cap = val.parse::<f64>().ok(),
            "MaxCapacity" => max_cap = val.parse::<f64>().ok(),
            "AppleRawMaxCapacity" => raw_max_cap = val.parse::<f64>().ok(),
            "DesignCapacity" => design_cap = val.parse::<f64>().ok(),
            "CycleCount" => cycle_count = val.parse::<u32>().ok(),
            "DesignCycleCount9C" => design_cycle_count = val.parse::<u32>().ok(),
            "Voltage" => voltage_mv = val.parse::<f64>().ok(),
            "Amperage" | "InstantAmperage" => {
                if amperage_ma.is_none() {
                    amperage_ma = val.parse::<i64>().ok().map(|v| v as f64);
                }
            }
            "Temperature" => temp_raw = val.parse::<f64>().ok(),
            "TimeRemaining" | "AvgTimeToEmpty" => {
                if let Ok(t) = val.parse::<u32>() {
                    if t < 60_000 {
                        time_rem = Some(t);
                    }
                }
            }
            "ManufactureDate" => mfg_date_raw = val.parse::<u32>().ok(),
            "Manufacturer" => manufacturer = val.trim_matches('"').to_string(),
            "DeviceName" => model = val.trim_matches('"').to_string(),
            "Serial" | "BatterySerialNumber" => {
                if serial.is_empty() {
                    serial = val.trim_matches('"').to_string();
                }
            }
            "FirmwareSerialNumber" => fw_rev = Some(val.trim_matches('"').to_string()),
            "HardwareSerialNumber" => hw_rev = Some(val.trim_matches('"').to_string()),
            _ => {}
        }
    }

    if !installed {
        return None;
    }

    for line in sp_power.lines() {
        let trimmed = line.trim();
        let Some((k, v)) = trimmed.split_once(':') else {
            continue;
        };
        let val = v.trim();
        match k.trim() {
            "Condition" => sp_condition = val.to_string(),
            "Cycle Count" if cycle_count.is_none() => cycle_count = val.parse::<u32>().ok(),
            "Maximum Capacity" => {
                sp_max_cap_pct = val.trim_end_matches('%').trim().parse::<f64>().ok();
            }
            "Full Charge Capacity (mAh)" if raw_max_cap.is_none() => {
                raw_max_cap = val.parse::<f64>().ok();
            }
            "Manufacturer" if manufacturer.is_empty() => manufacturer = val.to_string(),
            "Device Name" if model.is_empty() => model = val.to_string(),
            "Serial Number" if serial.is_empty() => serial = val.to_string(),
            "Firmware Version" if fw_rev.is_none() => fw_rev = Some(val.to_string()),
            "Hardware Revision" if hw_rev.is_none() => hw_rev = Some(val.to_string()),
            _ => {}
        }
    }

    let full_cap = raw_max_cap.or(max_cap);
    let health_percent = sp_max_cap_pct.or_else(|| match (full_cap, design_cap) {
        (Some(full), Some(design)) if design > 0.0 => Some((full / design) * 100.0),
        _ => None,
    });

    // On Apple Silicon, CurrentCapacity & MaxCapacity in ioreg are often % (0..100), while AppleRawCurrentCapacity / AppleRawMaxCapacity are mAh
    let charge_percent = match (current_cap, max_cap) {
        (Some(c), Some(m)) if m > 0.0 && m <= 100.0 && c <= 100.0 => Some(c),
        (Some(c), Some(m)) if m > 0.0 => Some((c / m) * 100.0),
        _ => None,
    };

    let temperature_c = temp_raw.map(|t| if t > 1500.0 { t / 10.0 - 273.15 } else { t / 10.0 });
    let power_watts = match (voltage_mv, amperage_ma) {
        (Some(v), Some(a)) => Some((v / 1000.0) * (a.abs() / 1000.0)),
        _ => None,
    };

    let state = if is_charging {
        "Charging".to_string()
    } else if fully_charged && external_connected {
        "Fully Charged (AC)".to_string()
    } else if external_connected {
        "AC Connected (Not Charging)".to_string()
    } else {
        "Discharging".to_string()
    };

    let condition_raw = if !sp_condition.is_empty() {
        sp_condition
    } else {
        match health_percent {
            Some(p) if p >= 80.0 => "Normal".to_string(),
            Some(_) => "Service Recommended".to_string(),
            None => "Unknown".to_string(),
        }
    };

    let health_level = classify_health(health_percent, &condition_raw);
    let mfg_date = mfg_date_raw.and_then(decode_sbs_manufacture_date);
    let chemistry = "Li-Poly (Smart Battery)".to_string();
    let (age_description, generation_tier, generation_label) = classify_generation(
        mfg_date,
        &chemistry,
        design_cycle_count.or(Some(1000)),
        fw_rev.as_deref(),
    );

    Some(BatteryDevice {
        name: "Internal Battery".to_string(),
        manufacturer: if manufacturer.is_empty() {
            "Apple / OEM".to_string()
        } else {
            manufacturer
        },
        model: if model.is_empty() {
            "AppleSmartBattery".to_string()
        } else {
            model
        },
        serial: if serial.is_empty() {
            "N/A".to_string()
        } else {
            serial
        },
        chemistry,
        state,
        charge_percent,
        health_percent,
        health_level,
        condition_raw,
        cycle_count,
        design_cycle_count: design_cycle_count.or(Some(1000)),
        design_capacity: design_cap,
        full_charge_capacity: full_cap,
        current_capacity: current_cap,
        capacity_unit: "mAh".to_string(),
        voltage_mv,
        amperage_ma,
        power_watts,
        temperature_c,
        time_remaining_mins: time_rem,
        manufacture_date: mfg_date.map(|d| d.format("%Y-%m-%d").to_string()),
        age_description,
        generation_label,
        generation_tier,
        firmware_revision: fw_rev,
        hardware_revision: hw_rev,
    })
}

#[cfg(target_os = "linux")]
fn collect_linux_battery() -> BatteryStats {
    let mut stats = BatteryStats::default();
    let base = std::path::Path::new("/sys/class/power_supply");
    let Ok(entries) = std::fs::read_dir(base) else {
        stats.power_source = "Unknown".to_string();
        stats.note = "/sys/class/power_supply not available.".to_string();
        return stats;
    };

    let mut ac_online = false;
    let mut batteries = Vec::new();

    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        let ptype = read_trimmed(&path.join("type").to_string_lossy()).unwrap_or_default();

        if ptype == "Mains" || ptype == "USB" || ptype == "USB_PD" {
            if read_trimmed(&path.join("online").to_string_lossy()).as_deref() == Some("1") {
                ac_online = true;
                if let Some(w_uw) = read_trimmed(&path.join("power_now").to_string_lossy())
                    .and_then(|s| s.parse::<u64>().ok())
                {
                    stats.adapter_watts = Some((w_uw / 1_000_000) as u32);
                }
                stats.adapter_info =
                    read_trimmed(&path.join("model_name").to_string_lossy()).or(Some(name));
            }
            continue;
        }

        if ptype != "Battery" {
            continue;
        }
        // Only inspect system/internal batteries (skip peripheral HID batteries if scope == "Device")
        if let Some(scope) = read_trimmed(&path.join("scope").to_string_lossy()) {
            if scope.eq_ignore_ascii_case("Device") {
                continue;
            }
        }
        if read_trimmed(&path.join("present").to_string_lossy()).as_deref() == Some("0") {
            continue;
        }

        let read_f64 = |f: &str| -> Option<f64> {
            read_trimmed(&path.join(f).to_string_lossy()).and_then(|s| s.parse::<f64>().ok())
        };
        let read_str =
            |f: &str| -> Option<String> { read_trimmed(&path.join(f).to_string_lossy()) };

        let (design_cap, full_cap, current_cap, unit) =
            if let (Some(ed), Some(ef)) = (read_f64("energy_full_design"), read_f64("energy_full"))
            {
                (
                    Some(ed / 1000.0),
                    Some(ef / 1000.0),
                    read_f64("energy_now").map(|v| v / 1000.0),
                    "mWh".to_string(),
                )
            } else {
                (
                    read_f64("charge_full_design").map(|v| v / 1000.0),
                    read_f64("charge_full").map(|v| v / 1000.0),
                    read_f64("charge_now").map(|v| v / 1000.0),
                    "mAh".to_string(),
                )
            };

        let health_percent = match (full_cap, design_cap) {
            (Some(f), Some(d)) if d > 0.0 => Some((f / d) * 100.0),
            _ => None,
        };

        let charge_percent = read_f64("capacity").or_else(|| match (current_cap, full_cap) {
            (Some(c), Some(f)) if f > 0.0 => Some((c / f) * 100.0),
            _ => None,
        });

        let state = read_str("status").unwrap_or_else(|| "Unknown".to_string());
        let condition_raw = read_str("health").unwrap_or_else(|| match health_percent {
            Some(p) if p >= 80.0 => "Good".to_string(),
            Some(p) if p >= 60.0 => "Fair".to_string(),
            Some(_) => "Poor".to_string(),
            None => "Unknown".to_string(),
        });

        let health_level = classify_health(health_percent, &condition_raw);
        let cycle_count = read_f64("cycle_count").map(|c| c.round() as u32);
        let voltage_mv = read_f64("voltage_now").map(|uv| uv / 1000.0);
        let amperage_ma = read_f64("current_now").map(|ua| ua / 1000.0);
        let power_watts = read_f64("power_now")
            .map(|uw| uw / 1_000_000.0)
            .or_else(|| match (voltage_mv, amperage_ma) {
                (Some(v), Some(a)) => Some((v / 1000.0) * (a.abs() / 1000.0)),
                _ => None,
            });
        let temperature_c = read_f64("temp").map(|t| t / 10.0);

        let mfg_date = match (
            read_f64("manufacture_year").map(|y| y as i32),
            read_f64("manufacture_month").map(|m| m as u32),
            read_f64("manufacture_day").map(|d| d as u32),
        ) {
            (Some(y), Some(m), Some(d)) => NaiveDate::from_ymd_opt(y, m, d),
            (Some(y), Some(m), None) => NaiveDate::from_ymd_opt(y, m, 1),
            (Some(y), None, None) => NaiveDate::from_ymd_opt(y, 1, 1),
            _ => None,
        };

        let chemistry = read_str("technology").unwrap_or_else(|| "Li-Ion".to_string());
        let (age_description, generation_tier, generation_label) =
            classify_generation(mfg_date, &chemistry, None, None);

        let time_remaining_mins = match (current_cap, full_cap, power_watts, voltage_mv) {
            (Some(curr), _, Some(w), _) if w > 0.5 && state == "Discharging" => {
                let wh = if unit == "mWh" {
                    curr / 1000.0
                } else {
                    (curr / 1000.0) * (voltage_mv.unwrap_or(11400.0) / 1000.0)
                };
                Some(((wh / w) * 60.0).round() as u32)
            }
            (Some(curr), Some(full), Some(w), _) if w > 0.5 && state == "Charging" && full > curr => {
                let wh = if unit == "mWh" {
                    (full - curr) / 1000.0
                } else {
                    ((full - curr) / 1000.0) * (voltage_mv.unwrap_or(11400.0) / 1000.0)
                };
                Some(((wh / w) * 60.0).round() as u32)
            }
            _ => None,
        };

        batteries.push(BatteryDevice {
            name,
            manufacturer: read_str("manufacturer").unwrap_or_else(|| "Unknown".to_string()),
            model: read_str("model_name").unwrap_or_else(|| "Battery".to_string()),
            serial: read_str("serial_number").unwrap_or_else(|| "N/A".to_string()),
            chemistry,
            state,
            charge_percent,
            health_percent,
            health_level,
            condition_raw,
            cycle_count,
            design_cycle_count: None,
            design_capacity: design_cap,
            full_charge_capacity: full_cap,
            current_capacity: current_cap,
            capacity_unit: unit,
            voltage_mv,
            amperage_ma,
            power_watts,
            temperature_c,
            time_remaining_mins,
            manufacture_date: mfg_date.map(|d| d.format("%Y-%m-%d").to_string()),
            age_description,
            generation_label,
            generation_tier,
            firmware_revision: None,
            hardware_revision: None,
        });
    }

    stats.has_battery = !batteries.is_empty();
    stats.power_source = if ac_online {
        "AC Power".to_string()
    } else if stats.has_battery {
        "Battery Power".to_string()
    } else {
        "AC Power".to_string()
    };
    if !stats.has_battery {
        stats.note =
            "No internal battery detected in /sys/class/power_supply (Desktop / VM / AC system)."
                .to_string();
    }
    stats.batteries = batteries;
    stats
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Datelike;

    #[test]
    fn test_decode_sbs_manufacture_date() {
        // 2023-08-14 => (43 << 9) | (8 << 5) | 14 = 22016 + 256 + 14 = 22286
        let d = decode_sbs_manufacture_date(22286).unwrap();
        assert_eq!(d.year(), 2023);
        assert_eq!(d.month(), 8);
        assert_eq!(d.day(), 14);
    }

    #[test]
    fn test_parse_macos_battery_info() {
        let ioreg = r#"
+-o AppleSmartBattery  <class AppleSmartBattery>
    {
      "BatteryInstalled" = Yes
      "IsCharging" = No
      "FullyCharged" = Yes
      "ExternalConnected" = Yes
      "CurrentCapacity" = 100
      "MaxCapacity" = 100
      "AppleRawMaxCapacity" = 4500
      "DesignCapacity" = 5000
      "CycleCount" = 142
      "DesignCycleCount9C" = 1000
      "Voltage" = 12450
      "Amperage" = 0
      "Temperature" = 3015
      "ManufactureDate" = 22286
      "DeviceName" = "bq40z651"
      "Manufacturer" = "SMP"
    }
"#;
        let sp = "\
      Charge Information:
          Condition: Normal
          Maximum Capacity: 90%
";
        let dev = parse_macos_battery_info(ioreg, sp).unwrap();
        assert_eq!(dev.health_percent, Some(90.0));
        assert_eq!(dev.health_level, BatteryHealthLevel::Excellent);
        assert_eq!(dev.cycle_count, Some(142));
        assert_eq!(dev.manufacture_date.as_deref(), Some("2023-08-14"));
        assert!((dev.temperature_c.unwrap() - 28.35).abs() < 0.1);
    }
}
