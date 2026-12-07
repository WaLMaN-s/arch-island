use crate::services::battery::{self, BatteryState};
use crate::services::network::{self, NetworkState, WifiNetworkInfo};
use crate::services::system_stats::{self, SystemState};
use crate::services::system_toggles::{self, BluetoothState, PrinterInfo, UsbDriveInfo};
use std::process::Command;

#[tauri::command]
pub async fn get_battery_state() -> Option<BatteryState> {
    battery::get_battery_state()
}

#[tauri::command]
pub async fn get_network_state() -> NetworkState {
    network::get_network_state()
}

#[tauri::command]
pub async fn get_system_state() -> SystemState {
    system_stats::get_system_state()
}

#[tauri::command]
pub async fn toggle_wifi(enabled: bool) -> Result<(), String> {
    network::toggle_wifi(enabled)
}

#[tauri::command]
pub async fn scan_wifi_networks() -> Result<Vec<WifiNetworkInfo>, String> {
    Ok(network::scan_wifi_networks())
}

#[tauri::command]
pub async fn connect_wifi(ssid: String, password: Option<String>) -> Result<(), String> {
    network::connect_wifi(&ssid, password.as_deref())
}

#[tauri::command]
pub async fn disconnect_wifi() -> Result<(), String> {
    network::disconnect_wifi()
}

#[tauri::command]
pub async fn dismiss_system_notifications() -> Result<(), String> {
    let _ = Command::new("dunstctl").arg("close-all").spawn();
    Ok(())
}

#[tauri::command]
pub async fn get_bluetooth_state() -> BluetoothState {
    system_toggles::get_bluetooth_state()
}

#[tauri::command]
pub async fn toggle_bluetooth(enabled: bool) -> Result<(), String> {
    system_toggles::toggle_bluetooth(enabled)
}

#[tauri::command]
pub async fn connect_bluetooth(mac: String) -> Result<(), String> {
    system_toggles::connect_bluetooth(mac)
}

#[tauri::command]
pub async fn disconnect_bluetooth(mac: String) -> Result<(), String> {
    system_toggles::disconnect_bluetooth(mac)
}

#[tauri::command]
pub async fn get_airplane_mode() -> bool {
    system_toggles::get_airplane_mode()
}

#[tauri::command]
pub async fn toggle_airplane_mode(enabled: bool) -> Result<(), String> {
    system_toggles::toggle_airplane_mode(enabled)
}

#[tauri::command]
pub async fn get_usb_drives() -> Vec<UsbDriveInfo> {
    system_toggles::get_usb_drives()
}

#[tauri::command]
pub fn open_file_manager(target_path: Option<String>) -> Result<(), String> {
    system_toggles::open_file_manager(target_path)
}

#[tauri::command]
pub async fn get_printers() -> Vec<PrinterInfo> {
    system_toggles::get_printers()
}

#[tauri::command]
pub fn open_printer_settings() -> Result<(), String> {
    system_toggles::open_printer_settings()
}

#[tauri::command]
pub fn execute_power_action(action: String) -> Result<(), String> {
    match action.as_str() {
        "lock" => {
            if Command::new("loginctl").args(["lock-session"]).spawn().is_err() {
                let _ = Command::new("i3lock").spawn();
            }
        }
        "suspend" => {
            Command::new("systemctl")
                .arg("suspend")
                .spawn()
                .map_err(|e| e.to_string())?;
        }
        "reboot" => {
            Command::new("systemctl")
                .arg("reboot")
                .spawn()
                .map_err(|e| e.to_string())?;
        }
        "shutdown" => {
            Command::new("systemctl")
                .arg("poweroff")
                .spawn()
                .map_err(|e| e.to_string())?;
        }
        _ => return Err("Invalid power action".into()),
    }
    Ok(())
}

#[tauri::command]
pub fn send_desktop_notification(title: String, body: String, icon: Option<String>) -> Result<(), String> {
    let mut cmd = Command::new("notify-send");
    cmd.arg(&title).arg(&body);
    if let Some(i) = icon {
        cmd.arg("-i").arg(i);
    }
    let _ = cmd.spawn();
    Ok(())
}

#[tauri::command]
pub async fn focus_app_window(app_name: String) -> Result<(), String> {
    let trimmed = app_name.trim();
    if trimmed.is_empty() {
        return Ok(());
    }

    let safe_pattern: String = trimmed
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '-' || *c == '_' || *c == ' ')
        .collect();

    if safe_pattern.is_empty() {
        return Ok(());
    }

    // Try focusing by window class or title in i3wm
    let class_cmd = format!("[class=\"(?i){}\"] focus", safe_pattern);
    let res = Command::new("i3-msg").arg(&class_cmd).output();
    let focused_by_class = res
        .map(|o| String::from_utf8_lossy(&o.stdout).contains("\"success\":true"))
        .unwrap_or(false);

    if !focused_by_class {
        let title_cmd = format!("[title=\"(?i){}\"] focus", safe_pattern);
        let _ = Command::new("i3-msg").arg(&title_cmd).spawn();
    }

    Ok(())
}
