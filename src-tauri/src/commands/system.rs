use crate::services::battery::{self, BatteryState};
use crate::services::network::{self, NetworkState, WifiNetworkInfo};
use crate::services::notifications;
use crate::services::system_stats::{self, SystemState};
use crate::services::system_toggles::{self, BluetoothState, PrinterInfo, UsbDriveInfo};
use std::process::Command;

#[tauri::command]
pub async fn get_battery_state() -> Option<BatteryState> {
    tokio::task::spawn_blocking(battery::get_battery_state)
        .await
        .ok()
        .flatten()
}

#[tauri::command]
pub async fn get_network_state() -> NetworkState {
    tokio::task::spawn_blocking(network::get_network_state)
        .await
        .unwrap_or(NetworkState {
            connected: false,
            network_type: "disconnected".to_string(),
            ssid: None,
            signal_percent: 0,
            ethernet_connected: false,
            wifi_enabled: true,
        })
}

#[tauri::command]
pub async fn get_system_state() -> SystemState {
    tokio::task::spawn_blocking(system_stats::get_system_state)
        .await
        .unwrap_or(SystemState {
            cpu_percent: 0,
            ram_used_mb: 0,
            ram_total_mb: 0,
            ram_percent: 0,
            uptime_secs: 0,
        })
}

#[tauri::command]
pub async fn toggle_wifi(enabled: bool) -> Result<(), String> {
    tokio::task::spawn_blocking(move || network::toggle_wifi(enabled))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn scan_wifi_networks() -> Result<Vec<WifiNetworkInfo>, String> {
    tokio::task::spawn_blocking(network::scan_wifi_networks)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn connect_wifi(ssid: String, password: Option<String>) -> Result<(), String> {
    tokio::task::spawn_blocking(move || network::connect_wifi(&ssid, password.as_deref()))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn disconnect_wifi() -> Result<(), String> {
    tokio::task::spawn_blocking(network::disconnect_wifi)
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn dismiss_system_notifications(dbus_id: Option<u32>) -> Result<(), String> {
    if let Some(id) = dbus_id {
        notifications::close_dunst_notification(id);
    } else {
        notifications::close_all_dunst_notifications();
    }
    Ok(())
}

#[tauri::command]
pub async fn activate_notification(
    dbus_id: Option<u32>,
    app_name: String,
    desktop_entry: Option<String>,
    summary: Option<String>,
    body: Option<String>,
    has_action: Option<bool>,
) -> Result<(), String> {
    // 1. Trigger native D-Bus default action via dunst so browsers (Firefox/Chromium)
    //    switch directly to the exact tab that sent the notification (e.g. WhatsApp Web).
    if has_action.unwrap_or(false) {
        if let Some(did) = dbus_id {
            let _ = tokio::task::spawn_blocking(move || notifications::invoke_dunst_action(did)).await;
        }
    } else if let Some(did) = dbus_id {
        notifications::close_dunst_notification(did);
    }

    // 2. Focus the app/browser window in i3wm so we jump directly to its workspace
    let target_name = desktop_entry
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&app_name)
        .to_string();

    let combined_hint = format!(
        "{} {} {}",
        app_name,
        summary.unwrap_or_default(),
        body.unwrap_or_default()
    )
    .to_lowercase();

    let _ = tokio::task::spawn_blocking(move || {
        focus_window_smart(&target_name, &combined_hint);
    })
    .await;

    Ok(())
}

#[tauri::command]
pub async fn get_bluetooth_state() -> BluetoothState {
    tokio::task::spawn_blocking(system_toggles::get_bluetooth_state)
        .await
        .unwrap_or(BluetoothState {
            enabled: false,
            connected_device: None,
            connected_mac: None,
            battery_percent: None,
            devices: Vec::new(),
        })
}

#[tauri::command]
pub async fn toggle_bluetooth(enabled: bool) -> Result<(), String> {
    tokio::task::spawn_blocking(move || system_toggles::toggle_bluetooth(enabled))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn connect_bluetooth(mac: String) -> Result<(), String> {
    tokio::task::spawn_blocking(move || system_toggles::connect_bluetooth(mac))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn disconnect_bluetooth(mac: String) -> Result<(), String> {
    tokio::task::spawn_blocking(move || system_toggles::disconnect_bluetooth(mac))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn get_airplane_mode() -> bool {
    tokio::task::spawn_blocking(system_toggles::get_airplane_mode)
        .await
        .unwrap_or(false)
}

#[tauri::command]
pub async fn toggle_airplane_mode(enabled: bool) -> Result<(), String> {
    tokio::task::spawn_blocking(move || system_toggles::toggle_airplane_mode(enabled))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn get_usb_drives() -> Vec<UsbDriveInfo> {
    tokio::task::spawn_blocking(system_toggles::get_usb_drives)
        .await
        .unwrap_or_default()
}

#[tauri::command]
pub fn open_file_manager(target_path: Option<String>) -> Result<(), String> {
    system_toggles::open_file_manager(target_path)
}

#[tauri::command]
pub async fn get_printers() -> Vec<PrinterInfo> {
    tokio::task::spawn_blocking(system_toggles::get_printers)
        .await
        .unwrap_or_default()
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
    notifications::run_detached(cmd);
    Ok(())
}

fn try_i3_focus(criteria: &str) -> bool {
    Command::new("i3-msg")
        .arg(format!("{} focus", criteria))
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).contains("\"success\":true"))
        .unwrap_or(false)
}

fn focus_window_smart(app_name: &str, combined_hint: &str) {
    let lower = app_name.trim().to_lowercase();

    // Known browser / web-app class mappings
    let known_class: Option<&str> = if lower.contains("firefox") || lower.contains("mozilla") {
        Some("(?i)firefox|navigator")
    } else if lower.contains("chromium") || lower.contains("chrome") {
        Some("(?i)chromium|google-chrome|chrome")
    } else if lower.contains("brave") {
        Some("(?i)brave")
    } else if lower.contains("zen") {
        Some("(?i)zen")
    } else if lower.contains("discord") {
        Some("(?i)discord|vesktop")
    } else if lower.contains("telegram") {
        Some("(?i)telegram")
    } else if lower.contains("whatsapp") {
        Some("(?i)whatsapp|wasistlos")
    } else if lower.contains("spotify") {
        Some("(?i)spotify")
    } else if lower.contains("code") || lower.contains("vscode") {
        Some("(?i)code|vscodium")
    } else {
        None
    };

    // If notification looks like a WhatsApp/web tab notification, try focusing matching title first
    if combined_hint.contains("whatsapp") {
        if try_i3_focus("[title=\"(?i)whatsapp\"]") {
            return;
        }
    }

    if let Some(cls) = known_class {
        if try_i3_focus(&format!("[class=\"{}\"]", cls)) {
            return;
        }
    }

    let safe_pattern: String = app_name
        .trim()
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '-' || *c == '_' || *c == ' ')
        .collect();

    if !safe_pattern.is_empty() {
        if try_i3_focus(&format!("[class=\"(?i){}\"]", safe_pattern)) {
            return;
        }
        if try_i3_focus(&format!("[title=\"(?i){}\"]", safe_pattern)) {
            return;
        }
    }

    // Final fallback: if it came from a web domain (e.g. web.whatsapp.com), focus Firefox/browser
    if combined_hint.contains("whatsapp")
        || combined_hint.contains("http")
        || combined_hint.contains(".com")
        || combined_hint.contains(".id")
    {
        let _ = try_i3_focus("[class=\"(?i)firefox|navigator|chromium|google-chrome|brave\"]");
    }
}

#[tauri::command]
pub async fn focus_app_window(app_name: String) -> Result<(), String> {
    let trimmed = app_name.trim().to_string();
    if trimmed.is_empty() {
        return Ok(());
    }
    let hint = trimmed.to_lowercase();
    let _ = tokio::task::spawn_blocking(move || {
        focus_window_smart(&trimmed, &hint);
    })
    .await;
    Ok(())
}
