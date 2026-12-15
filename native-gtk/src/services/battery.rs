use serde::{Deserialize, Serialize};
use std::fs;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatteryState {
    pub percentage: u8,
    pub state: String,
    pub is_charging: bool,
    pub time_remaining: Option<String>,
    pub power_watts: f64,
    pub warning_level: String,
}

fn read_sysfs_u64(path: &str) -> Option<u64> {
    fs::read_to_string(path).ok()?.trim().parse::<u64>().ok()
}

fn format_hours(hours: f64) -> Option<String> {
    if !hours.is_finite() || hours <= 0.0 || hours > 99.0 {
        return None;
    }
    let total_mins = (hours * 60.0).round() as u64;
    if total_mins == 0 {
        return None;
    }
    let h = total_mins / 60;
    let m = total_mins % 60;
    if h > 0 {
        Some(format!("{}h {}m", h, m))
    } else {
        Some(format!("{}m", m))
    }
}

pub fn get_battery_state() -> Option<BatteryState> {
    let bat_path = "/sys/class/power_supply/BAT0";
    if !std::path::Path::new(bat_path).exists() {
        return None;
    }

    let capacity_str = fs::read_to_string(format!("{}/capacity", bat_path)).ok()?;
    let percentage: u8 = capacity_str.trim().parse().unwrap_or(0);

    let status_str = fs::read_to_string(format!("{}/status", bat_path))
        .unwrap_or_else(|_| "Discharging".to_string())
        .trim()
        .to_lowercase();

    let is_charging = status_str == "charging" || status_str == "not charging";

    let warning_level = if percentage <= 10 && !is_charging {
        "critical".to_string()
    } else if percentage <= 20 && !is_charging {
        "low".to_string()
    } else {
        "none".to_string()
    };

    // Pure sysfs calculation (0 subprocesses — replaces spawning `upower` every poll)
    let power_now_uw = read_sysfs_u64(&format!("{}/power_now", bat_path)).unwrap_or(0);
    let energy_now_uwh = read_sysfs_u64(&format!("{}/energy_now", bat_path)).unwrap_or(0);
    let energy_full_uwh = read_sysfs_u64(&format!("{}/energy_full", bat_path)).unwrap_or(0);

    let power_watts = ((power_now_uw as f64) / 1_000_000.0 * 10.0).round() / 10.0;
    let time_remaining = if power_now_uw > 100_000 {
        if status_str == "discharging" && energy_now_uwh > 0 {
            format_hours(energy_now_uwh as f64 / power_now_uw as f64)
        } else if status_str == "charging" && energy_full_uwh > energy_now_uwh {
            format_hours((energy_full_uwh - energy_now_uwh) as f64 / power_now_uw as f64)
        } else {
            None
        }
    } else {
        None
    };

    Some(BatteryState {
        percentage,
        state: status_str,
        is_charging,
        time_remaining,
        power_watts,
        warning_level,
    })
}
