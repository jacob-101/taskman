use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 6] = ["B", "KB", "MB", "GB", "TB", "PB"];
    if bytes < 1024 {
        return format!("{} B", bytes);
    }
    let mut val = bytes as f64;
    let mut idx = 0;
    while val >= 1024.0 && idx < UNITS.len() - 1 {
        val /= 1024.0;
        idx += 1;
    }
    if val >= 100.0 {
        format!("{:.0} {}", val, UNITS[idx])
    } else if val >= 10.0 {
        format!("{:.1} {}", val, UNITS[idx])
    } else {
        format!("{:.2} {}", val, UNITS[idx])
    }
}

pub fn format_bytes_rate(bytes_per_sec: u64) -> String {
    format!("{}/s", format_bytes(bytes_per_sec))
}

pub fn format_duration(secs: u64) -> String {
    let days = secs / 86_400;
    let hours = (secs % 86_400) / 3_600;
    let mins = (secs % 3_600) / 60;
    let s = secs % 60;
    if days > 0 {
        format!("{}d {:02}h {:02}m", days, hours, mins)
    } else if hours > 0 {
        format!("{}h {:02}m {:02}s", hours, mins, s)
    } else if mins > 0 {
        format!("{}m {:02}s", mins, s)
    } else {
        format!("{}s", s)
    }
}

pub fn format_minutes(mins: u32) -> String {
    let h = mins / 60;
    let m = mins % 60;
    if h > 0 {
        format!("{}h {:02}m", h, m)
    } else {
        format!("{}m", m)
    }
}

pub fn format_system_time(st: Option<SystemTime>) -> String {
    match st {
        Some(t) => {
            let dur = t.duration_since(UNIX_EPOCH).unwrap_or(Duration::ZERO);
            if let Some(dt) = chrono::DateTime::from_timestamp(dur.as_secs() as i64, 0) {
                let local: chrono::DateTime<chrono::Local> = dt.into();
                local.format("%Y-%m-%d %H:%M").to_string()
            } else {
                "-".to_string()
            }
        }
        None => "-".to_string(),
    }
}

pub fn mask_sensitive(val: &str, masked: bool) -> String {
    if !masked || val.is_empty() || val == "N/A" || val == "Unknown" {
        return val.to_string();
    }
    let chars: Vec<char> = val.chars().collect();
    if chars.len() <= 4 {
        return "****".to_string();
    }
    let keep = 4.min(chars.len() / 3).max(2);
    let prefix: String = chars[..keep].iter().collect();
    let suffix: String = chars[chars.len() - keep..].iter().collect();
    format!("{}••••{}", prefix, suffix)
}

pub fn run_cmd(program: &str, args: &[&str]) -> Option<String> {
    let output = Command::new(program).args(args).output().ok()?;
    if !output.status.success() && output.stdout.is_empty() {
        return None;
    }
    let s = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

#[allow(dead_code)]
pub fn read_trimmed(path: &str) -> Option<String> {
    let content = std::fs::read_to_string(path).ok()?;
    let trimmed = content.trim().to_string();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

pub fn truncate_middle(s: &str, max_len: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max_len {
        return s.to_string();
    }
    if max_len <= 3 {
        return chars[..max_len].iter().collect();
    }
    let head = (max_len - 1) / 2;
    let tail = max_len - 1 - head;
    let left: String = chars[..head].iter().collect();
    let right: String = chars[chars.len() - tail..].iter().collect();
    format!("{}…{}", left, right)
}
