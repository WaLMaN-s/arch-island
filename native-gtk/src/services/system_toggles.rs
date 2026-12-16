use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct BluetoothPref {
    desired_enabled: bool,
}

fn bt_pref_path() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
    PathBuf::from(home)
        .join(".config")
        .join("arch-island")
        .join("bluetooth.json")
}

/// Default is FALSE so Bluetooth stays OFF unless the user explicitly turns it ON!
pub fn load_bluetooth_pref() -> bool {
    if let Ok(raw) = fs::read_to_string(bt_pref_path()) {
        if let Ok(p) = serde_json::from_str::<BluetoothPref>(&raw) {
            return p.desired_enabled;
        }
    }
    false
}

fn save_bluetooth_pref(enabled: bool) {
    let path = bt_pref_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(&BluetoothPref {
        desired_enabled: enabled,
    }) {
        let _ = fs::write(path, json);
    }
}

/// Enforced once at arch-island startup: if user has NOT enabled Bluetooth (default: OFF),
/// cleanly power off & rfkill-block Bluetooth so BlueZ AutoEnable / blueman won't leave it on!
pub fn enforce_bluetooth_startup_pref() {
    std::thread::spawn(|| {
        if !load_bluetooth_pref() {
            let _ = Command::new("bluetoothctl").args(["power", "off"]).output();
            let _ = Command::new("rfkill").args(["block", "bluetooth"]).output();
        }
    });
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BluetoothDevice {
    pub mac: String,
    pub name: String,
    pub connected: bool,
    pub paired: bool,
    pub icon: Option<String>,
    pub battery_percent: Option<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BluetoothState {
    pub enabled: bool,
    pub connected_device: Option<String>,
    pub connected_mac: Option<String>,
    pub battery_percent: Option<u8>,
    pub devices: Vec<BluetoothDevice>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UsbDriveInfo {
    pub name: String,
    pub size: String,
    pub label: Option<String>,
    pub model: Option<String>,
    pub mountpoint: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrinterInfo {
    pub name: String,
    pub queue_name: Option<String>,
    pub status: String,
    pub connected: bool,
    pub is_default: bool,
    pub active_jobs: u32,
}

pub fn get_bluetooth_state() -> BluetoothState {
    let mut enabled = false;
    let mut connected_device = None;
    let mut connected_mac = None;
    let mut battery_percent = None;
    let mut devices = Vec::new();

    if let Ok(output) = Command::new("bluetoothctl").arg("show").output() {
        let stdout = String::from_utf8_lossy(&output.stdout);
        for line in stdout.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with("Powered:") && trimmed.contains("yes") {
                enabled = true;
                break;
            }
        }
    }

    if enabled {
        if let Ok(output) = Command::new("bluetoothctl").arg("devices").output() {
            let stdout = String::from_utf8_lossy(&output.stdout);
            for line in stdout.lines() {
                let trimmed = line.trim();
                let parts: Vec<&str> = trimmed.split_whitespace().collect();
                if parts.len() >= 3 && parts[0] == "Device" {
                    let mac = parts[1].to_string();
                    let name = parts[2..].join(" ");

                    let mut dev_connected = false;
                    let mut dev_paired = false;
                    let mut dev_icon = None;
                    let mut dev_battery = None;

                    if let Ok(info_out) = Command::new("bluetoothctl").args(["info", &mac]).output() {
                        let info_str = String::from_utf8_lossy(&info_out.stdout);
                        for l in info_str.lines() {
                            let t = l.trim();
                            if t.starts_with("Connected:") && t.contains("yes") {
                                dev_connected = true;
                            }
                            if t.starts_with("Paired:") && t.contains("yes") {
                                dev_paired = true;
                            }
                            if t.starts_with("Icon:") {
                                dev_icon = Some(t.replace("Icon:", "").trim().to_string());
                            }
                            if t.starts_with("Battery Percentage:") {
                                if let Some(start) = t.rfind('(') {
                                    if let Some(end) = t.rfind(')') {
                                        if let Ok(pct) = t[start + 1..end].trim().parse::<u8>() {
                                            dev_battery = Some(pct);
                                        }
                                    }
                                }
                            }
                        }
                    }

                    if dev_connected {
                        connected_device = Some(name.clone());
                        connected_mac = Some(mac.clone());
                        if dev_battery.is_some() {
                            battery_percent = dev_battery;
                        }
                    }

                    devices.push(BluetoothDevice {
                        mac,
                        name,
                        connected: dev_connected,
                        paired: dev_paired,
                        icon: dev_icon,
                        battery_percent: dev_battery,
                    });
                }
            }
        }
    }

    BluetoothState {
        enabled,
        connected_device,
        connected_mac,
        battery_percent,
        devices,
    }
}

pub fn toggle_bluetooth(enabled: bool) -> Result<(), String> {
    save_bluetooth_pref(enabled);
    if enabled {
        let _ = Command::new("rfkill").args(["unblock", "bluetooth"]).output();
        std::thread::sleep(std::time::Duration::from_millis(200));
        let output = Command::new("bluetoothctl")
            .args(["power", "on"])
            .output()
            .map_err(|e| e.to_string())?;
        if output.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&output.stderr).to_string())
        }
    } else {
        let _ = Command::new("bluetoothctl").args(["power", "off"]).output();
        let output = Command::new("rfkill")
            .args(["block", "bluetooth"])
            .output()
            .map_err(|e| e.to_string())?;
        if output.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&output.stderr).to_string())
        }
    }
}

pub fn connect_bluetooth(mac: String) -> Result<(), String> {
    let _ = toggle_bluetooth(true);
    let _ = Command::new("bluetoothctl").args(["trust", &mac]).output();
    let output = Command::new("bluetoothctl")
        .args(["connect", &mac])
        .output()
        .map_err(|e| e.to_string())?;

    let stdout = String::from_utf8_lossy(&output.stdout);
    if output.status.success() || stdout.contains("successful") {
        Ok(())
    } else {
        Err(stdout.to_string())
    }
}

pub fn disconnect_bluetooth(mac: String) -> Result<(), String> {
    let output = Command::new("bluetoothctl")
        .args(["disconnect", &mac])
        .output()
        .map_err(|e| e.to_string())?;

    let stdout = String::from_utf8_lossy(&output.stdout);
    if output.status.success() || stdout.contains("successful") {
        Ok(())
    } else {
        Err(stdout.to_string())
    }
}

/// Airplane mode is true only when ALL wireless radios (Wi-Fi + Bluetooth) are soft-blocked,
/// so blocking Bluetooth alone does NOT falsely trigger Airplane Mode!
pub fn get_airplane_mode() -> bool {
    if let Ok(output) = Command::new("rfkill").arg("list").output() {
        let stdout = String::from_utf8_lossy(&output.stdout);
        let mut blocked = 0usize;
        let mut total = 0usize;
        for line in stdout.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with("Soft blocked:") {
                total += 1;
                if trimmed.contains("yes") {
                    blocked += 1;
                }
            }
        }
        return total > 0 && blocked == total;
    }
    false
}

pub fn toggle_airplane_mode(enabled: bool) -> Result<(), String> {
    if enabled {
        let output = Command::new("rfkill")
            .args(["block", "all"])
            .output()
            .map_err(|e| e.to_string())?;
        if output.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&output.stderr).to_string())
        }
    } else {
        // Unblock Wi-Fi; keep Bluetooth OFF unless the user explicitly turned it ON!
        let output = Command::new("rfkill")
            .args(["unblock", "wifi"])
            .output()
            .map_err(|e| e.to_string())?;
        if load_bluetooth_pref() {
            let _ = Command::new("rfkill").args(["unblock", "bluetooth"]).output();
            let _ = Command::new("bluetoothctl").args(["power", "on"]).output();
        }
        if output.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&output.stderr).to_string())
        }
    }
}

pub fn get_usb_drives() -> Vec<UsbDriveInfo> {
    let mut drives = Vec::new();

    if let Ok(output) = Command::new("lsblk")
        .args(["-J", "-o", "NAME,SIZE,TYPE,MOUNTPOINTS,HOTPLUG,LABEL,MODEL,TRAN"])
        .output()
    {
        let stdout = String::from_utf8_lossy(&output.stdout);
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&stdout) {
            if let Some(blocks) = val.get("blockdevices").and_then(|b| b.as_array()) {
                for dev in blocks {
                    let tran = dev.get("tran").and_then(|t| t.as_str()).unwrap_or("");
                    let hotplug = dev.get("hotplug").and_then(|h| h.as_bool()).unwrap_or(false);
                    let name = dev.get("name").and_then(|n| n.as_str()).unwrap_or("").to_string();

                    // If disk is USB or hotpluggable (and not loop or zram)
                    if (tran == "usb" || hotplug) && !name.starts_with("loop") && !name.starts_with("zram") {
                        let size = dev.get("size").and_then(|s| s.as_str()).unwrap_or("").to_string();
                        let model = dev.get("model").and_then(|m| m.as_str()).map(|s| s.trim().to_string());
                        let label = dev.get("label").and_then(|l| l.as_str()).map(|s| s.trim().to_string());
                        
                        // Find mountpoint from parent or children
                        let mut mountpoint: Option<String> = None;
                        if let Some(mps) = dev.get("mountpoints").and_then(|m| m.as_array()) {
                            for mp in mps {
                                if let Some(p) = mp.as_str() {
                                    if !p.is_empty() && p != "[SWAP]" {
                                        mountpoint = Some(p.to_string());
                                        break;
                                    }
                                }
                            }
                        }

                        if mountpoint.is_none() {
                            if let Some(children) = dev.get("children").and_then(|c| c.as_array()) {
                                for child in children {
                                    if let Some(mps) = child.get("mountpoints").and_then(|m| m.as_array()) {
                                        for mp in mps {
                                            if let Some(p) = mp.as_str() {
                                                if !p.is_empty() && p != "[SWAP]" {
                                                    mountpoint = Some(p.to_string());
                                                    break;
                                                }
                                            }
                                        }
                                    }
                                    if mountpoint.is_some() {
                                        break;
                                    }
                                }
                            }
                        }

                        drives.push(UsbDriveInfo {
                            name,
                            size,
                            label,
                            model,
                            mountpoint,
                        });
                    }
                }
            }
        }
    }

    drives
}

pub fn open_file_manager(target_path: Option<String>) -> Result<(), String> {
    let mut cmd = Command::new("thunar");
    if let Some(path) = target_path {
        cmd.arg(path);
    }

    let _ = cmd.spawn().or_else(|_| Command::new("xdg-open").arg(std::env::var("HOME").unwrap_or_else(|_| "/home/man".to_string())).spawn());
    Ok(())
}

fn detect_connected_usb_printers() -> Vec<(String, String)> {
    // Returns Vec<(sysfs_dev_id, display_name)> for physically connected USB Printer Class (07) devices
    let mut found = Vec::new();
    let mut seen_devs = HashSet::new();
    let usb_dir = Path::new("/sys/bus/usb/devices");

    if let Ok(entries) = fs::read_dir(usb_dir) {
        for entry in entries.flatten() {
            let iface_name = entry.file_name().to_string_lossy().to_string();
            if !iface_name.contains(':') {
                continue;
            }
            let class_path = entry.path().join("bInterfaceClass");
            if let Ok(class_val) = fs::read_to_string(&class_path) {
                if class_val.trim().eq_ignore_ascii_case("07") {
                    if let Some(dev_id) = iface_name.split(':').next() {
                        if seen_devs.insert(dev_id.to_string()) {
                            let dev_path = usb_dir.join(dev_id);
                            let product = fs::read_to_string(dev_path.join("product"))
                                .map(|s| s.trim().to_string())
                                .unwrap_or_default();
                            let manufacturer = fs::read_to_string(dev_path.join("manufacturer"))
                                .map(|s| s.trim().to_string())
                                .unwrap_or_default();
                            let display_name = if !product.is_empty() {
                                product
                            } else if !manufacturer.is_empty() {
                                format!("{} Printer", manufacturer)
                            } else {
                                "USB Printer".to_string()
                            };
                            found.push((dev_id.to_string(), display_name));
                        }
                    }
                }
            }
        }
    }

    found
}

pub fn get_printers() -> Vec<PrinterInfo> {
    let usb_printers = detect_connected_usb_printers();

    // Query CUPS default destination
    let default_queue = Command::new("lpstat")
        .arg("-d")
        .output()
        .ok()
        .and_then(|o| {
            let s = String::from_utf8_lossy(&o.stdout);
            s.lines()
                .find_map(|l| l.split(':').nth(1).map(|v| v.trim().to_string()))
                .filter(|v| !v.is_empty())
        });

    // Query CUPS active print jobs per queue
    let mut jobs_per_queue: HashMap<String, u32> = HashMap::new();
    if let Ok(output) = Command::new("lpstat").arg("-o").output() {
        let stdout = String::from_utf8_lossy(&output.stdout);
        for line in stdout.lines() {
            if let Some(job_id) = line.split_whitespace().next() {
                if let Some((queue, _)) = job_id.rsplit_once('-') {
                    *jobs_per_queue.entry(queue.to_string()).or_insert(0) += 1;
                }
            }
        }
    }

    // Query CUPS device URIs (queue -> uri)
    let mut queue_uris: HashMap<String, String> = HashMap::new();
    if let Ok(output) = Command::new("lpstat").arg("-v").output() {
        let stdout = String::from_utf8_lossy(&output.stdout);
        for line in stdout.lines() {
            // e.g. "device for HP_Laser_107a: usb://HP/Laser%20103%20107%20108?serial=..."
            if let Some(rest) = line.strip_prefix("device for ") {
                if let Some((queue, uri)) = rest.split_once(':') {
                    queue_uris.insert(queue.trim().to_string(), uri.trim().to_string());
                }
            }
        }
    }

    // Query CUPS printer states (queue -> status)
    let mut queue_states: HashMap<String, String> = HashMap::new();
    if let Ok(output) = Command::new("lpstat").arg("-p").output() {
        let stdout = String::from_utf8_lossy(&output.stdout);
        for line in stdout.lines() {
            if let Some(rest) = line.strip_prefix("printer ") {
                let mut parts = rest.split_whitespace();
                if let Some(queue) = parts.next() {
                    let lower = rest.to_lowercase();
                    let status = if lower.contains("now printing") {
                        "Mencetak".to_string()
                    } else if lower.contains("disabled") || lower.contains("paused") {
                        "Dijeda".to_string()
                    } else if lower.contains("idle") {
                        "Siap".to_string()
                    } else {
                        "Terhubung".to_string()
                    };
                    queue_states.insert(queue.to_string(), status);
                }
            }
        }
    }

    let mut printers = Vec::new();
    let mut matched_queues = HashSet::new();

    // 1. Add all physically connected USB printers, pairing with matching CUPS USB queue if registered
    for (_dev_id, usb_name) in &usb_printers {
        let usb_lower = usb_name.to_lowercase();
        let matched_queue = queue_uris
            .iter()
            .find(|(q, uri)| {
                !matched_queues.contains(*q)
                    && uri.starts_with("usb://")
                    && (q.to_lowercase().replace('_', " ").contains(&usb_lower)
                        || usb_lower.contains(&q.to_lowercase().replace('_', " "))
                        || uri
                            .to_lowercase()
                            .replace("%20", " ")
                            .contains(usb_lower.split_whitespace().next().unwrap_or("")))
            })
            .or_else(|| {
                // Fallback: first unmatched CUPS usb:// queue when a USB printer is connected
                queue_uris
                    .iter()
                    .find(|(q, uri)| !matched_queues.contains(*q) && uri.starts_with("usb://"))
            })
            .map(|(q, _)| q.clone());

        if let Some(queue) = matched_queue {
            matched_queues.insert(queue.clone());
            let active_jobs = *jobs_per_queue.get(&queue).unwrap_or(&0);
            let base_status = queue_states
                .get(&queue)
                .cloned()
                .unwrap_or_else(|| "Siap".to_string());
            let status = if active_jobs > 0 {
                format!("Mencetak ({})", active_jobs)
            } else {
                base_status
            };
            let is_default = default_queue.as_deref() == Some(queue.as_str());
            printers.push(PrinterInfo {
                name: usb_name.clone(),
                queue_name: Some(queue),
                status,
                connected: true,
                is_default,
                active_jobs,
            });
        } else {
            printers.push(PrinterInfo {
                name: usb_name.clone(),
                queue_name: None,
                status: "Terhubung (USB)".to_string(),
                connected: true,
                is_default: false,
                active_jobs: 0,
            });
        }
    }

    // 2. Also include any enabled network CUPS printers (non-usb://) that are not disabled
    for (queue, uri) in &queue_uris {
        if matched_queues.contains(queue) || uri.starts_with("usb://") {
            continue;
        }
        let active_jobs = *jobs_per_queue.get(queue).unwrap_or(&0);
        let base_status = queue_states
            .get(queue)
            .cloned()
            .unwrap_or_else(|| "Siap".to_string());
        if base_status == "Dijeda" && active_jobs == 0 {
            continue;
        }
        let status = if active_jobs > 0 {
            format!("Mencetak ({})", active_jobs)
        } else {
            base_status
        };
        let is_default = default_queue.as_deref() == Some(queue.as_str());
        printers.push(PrinterInfo {
            name: queue.replace('_', " "),
            queue_name: Some(queue.clone()),
            status,
            connected: true,
            is_default,
            active_jobs,
        });
    }

    printers
}

pub fn open_printer_settings() -> Result<(), String> {
    let _ = Command::new("system-config-printer")
        .spawn()
        .or_else(|_| Command::new("xdg-open").arg("http://localhost:631/printers").spawn());
    Ok(())
}
