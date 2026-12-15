use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Emitter};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HardwareEventPayload {
    pub kind: String,        // "charger", "usb", "audio", "display", "printer"
    pub status: String,      // "connected", "disconnected"
    pub title: String,
    pub subtitle: String,
    pub icon: String,
    pub percentage: Option<u8>,
}

fn play_sound(sound_name: &str) {
    let sound_path = format!("/usr/share/sounds/freedesktop/stereo/{}.oga", sound_name);
    let sound_name_owned = sound_name.to_string();
    if Path::new(&sound_path).exists() {
        thread::spawn(move || {
            let ok = Command::new("pw-play")
                .arg(&sound_path)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            if !ok {
                let ok2 = Command::new("paplay")
                    .arg(&sound_path)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()
                    .map(|s| s.success())
                    .unwrap_or(false);
                if !ok2 {
                    let _ = Command::new("canberra-gtk-play")
                        .args(["-i", &sound_name_owned])
                        .stdin(Stdio::null())
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .status();
                }
            }
        });
    }
}

fn read_ac_online() -> bool {
    let possible_paths = [
        "/sys/class/power_supply/AC0/online",
        "/sys/class/power_supply/AC/online",
        "/sys/class/power_supply/ADP1/online",
    ];

    for path in &possible_paths {
        if let Ok(content) = fs::read_to_string(path) {
            return content.trim() == "1";
        }
    }

    if let Ok(status) = fs::read_to_string("/sys/class/power_supply/BAT0/status") {
        let st = status.trim().to_lowercase();
        return st == "charging" || st == "full";
    }

    false
}

fn read_bat_percentage() -> u8 {
    fs::read_to_string("/sys/class/power_supply/BAT0/capacity")
        .ok()
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(70)
}

/// Fast single-pass scan of USB device IDs from sysfs (no nested O(N^2) directory reads)
fn get_usb_device_ids() -> HashSet<String> {
    let mut ids = HashSet::new();
    if let Ok(entries) = fs::read_dir("/sys/bus/usb/devices") {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if !name.contains(':') && !name.starts_with("usb") {
                ids.insert(name);
            }
        }
    }
    ids
}

fn is_usb_printer(dev: &str) -> bool {
    let prefix = format!("{}:", dev);
    if let Ok(entries) = fs::read_dir("/sys/bus/usb/devices") {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with(&prefix) {
                let class_path = entry.path().join("bInterfaceClass");
                if let Ok(class_val) = fs::read_to_string(class_path) {
                    if class_val.trim().eq_ignore_ascii_case("07") {
                        return true;
                    }
                }
            }
        }
    }
    false
}

fn get_usb_product_name(dev: &str) -> String {
    let path = format!("/sys/bus/usb/devices/{}/product", dev);
    fs::read_to_string(path)
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|_| "USB Device".to_string())
}

fn get_audio_port() -> String {
    if let Ok(output) = Command::new("pactl").args(["list", "sinks"]).output() {
        let stdout = String::from_utf8_lossy(&output.stdout);
        for line in stdout.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with("Active Port:") {
                return trimmed.replace("Active Port:", "").trim().to_string();
            }
        }
    }
    String::new()
}

fn get_active_external_displays() -> HashSet<String> {
    let mut connected = HashSet::new();
    if let Ok(entries) = fs::read_dir("/sys/class/drm") {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.contains("eDP") {
                continue;
            }
            if name.starts_with("card") && (name.contains("HDMI") || name.contains("DP") || name.contains("VGA")) {
                let status_path = entry.path().join("status");
                if let Ok(status) = fs::read_to_string(status_path) {
                    if status.trim() == "connected" {
                        let clean_name = name.split('-').skip(1).collect::<Vec<_>>().join("-");
                        connected.insert(clean_name);
                    }
                }
            }
        }
    }
    connected
}

/// Event-driven headphone jack monitor using `pactl subscribe` (0% idle CPU, replaces 800ms polling!)
fn start_audio_port_monitor(app_handle: AppHandle) {
    thread::spawn(move || {
        let mut last_audio_port = get_audio_port();

        let child = match Command::new("pactl")
            .arg("subscribe")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(c) => c,
            Err(_) => return,
        };

        if let Some(stdout) = child.stdout {
            let reader = BufReader::new(stdout);
            for line_res in reader.lines() {
                let line = match line_res {
                    Ok(l) => l,
                    Err(_) => break,
                };
                // Only re-check active port when a sink or card changes
                if !line.contains("on sink") && !line.contains("on card") {
                    continue;
                }
                let current_audio_port = get_audio_port();
                if !current_audio_port.is_empty() && current_audio_port != last_audio_port {
                    if current_audio_port.contains("headphones") {
                        play_sound("device-added");
                        let payload = HardwareEventPayload {
                            kind: "audio".to_string(),
                            status: "connected".to_string(),
                            title: "Headphones Connected".to_string(),
                            subtitle: "Audio output switched".to_string(),
                            icon: "headphones".to_string(),
                            percentage: None,
                        };
                        let _ = app_handle.emit("hardware_event", payload);
                    } else if last_audio_port.contains("headphones") {
                        play_sound("device-removed");
                        let payload = HardwareEventPayload {
                            kind: "audio".to_string(),
                            status: "disconnected".to_string(),
                            title: "Headphones Disconnected".to_string(),
                            subtitle: "Speaker audio restored".to_string(),
                            icon: "headphones".to_string(),
                            percentage: None,
                        };
                        let _ = app_handle.emit("hardware_event", payload);
                    }
                    last_audio_port = current_audio_port;
                }
            }
        }
    });
}

pub fn start_hardware_monitor(app_handle: AppHandle) {
    // Event-driven audio port monitor (no polling!)
    start_audio_port_monitor(app_handle.clone());

    // Lightweight pure-sysfs loop (0 subprocesses per tick!)
    thread::spawn(move || {
        let mut last_ac = read_ac_online();
        let mut known_usb: HashMap<String, (String, bool)> = get_usb_device_ids()
            .into_iter()
            .map(|id| {
                let prod = get_usb_product_name(&id);
                let prn = is_usb_printer(&id);
                (id, (prod, prn))
            })
            .collect();
        let mut last_displays = get_active_external_displays();

        thread::sleep(Duration::from_millis(1500));

        loop {
            thread::sleep(Duration::from_millis(2000));

            // 1. Check AC / Charger (pure sysfs)
            let current_ac = read_ac_online();
            if current_ac != last_ac {
                last_ac = current_ac;
                let bat_pct = read_bat_percentage();

                if current_ac {
                    play_sound("device-added");
                    let payload = HardwareEventPayload {
                        kind: "charger".to_string(),
                        status: "connected".to_string(),
                        title: "Charging".to_string(),
                        subtitle: "Charger connected".to_string(),
                        icon: "charging".to_string(),
                        percentage: Some(bat_pct),
                    };
                    let _ = app_handle.emit("hardware_event", payload);
                } else {
                    play_sound("device-removed");
                    let payload = HardwareEventPayload {
                        kind: "charger".to_string(),
                        status: "disconnected".to_string(),
                        title: "Charger Disconnected".to_string(),
                        subtitle: "Running on battery".to_string(),
                        icon: "battery".to_string(),
                        percentage: Some(bat_pct),
                    };
                    let _ = app_handle.emit("hardware_event", payload);
                }
            }

            // 2. Check USB Devices (fast O(N) ID diff; only query product/printer on actual plug/unplug)
            let current_ids = get_usb_device_ids();
            let added_ids: Vec<String> = current_ids
                .iter()
                .filter(|id| !known_usb.contains_key(*id))
                .cloned()
                .collect();

            if !added_ids.is_empty() {
                thread::sleep(Duration::from_millis(180));
                for dev_id in added_ids {
                    let product = get_usb_product_name(&dev_id);
                    let is_printer = is_usb_printer(&dev_id);
                    known_usb.insert(dev_id, (product.clone(), is_printer));

                    play_sound("device-added");
                    let payload = if is_printer {
                        HardwareEventPayload {
                            kind: "printer".to_string(),
                            status: "connected".to_string(),
                            title: "Printer Terhubung".to_string(),
                            subtitle: product,
                            icon: "printer".to_string(),
                            percentage: None,
                        }
                    } else {
                        HardwareEventPayload {
                            kind: "usb".to_string(),
                            status: "connected".to_string(),
                            title: "USB Connected".to_string(),
                            subtitle: product,
                            icon: "usb".to_string(),
                            percentage: None,
                        }
                    };
                    let _ = app_handle.emit("hardware_event", payload);
                }
            }

            let removed_ids: Vec<String> = known_usb
                .keys()
                .filter(|id| !current_ids.contains(*id))
                .cloned()
                .collect();

            for dev_id in removed_ids {
                if let Some((product, is_printer)) = known_usb.remove(&dev_id) {
                    play_sound("device-removed");
                    let payload = if is_printer {
                        HardwareEventPayload {
                            kind: "printer".to_string(),
                            status: "disconnected".to_string(),
                            title: "Printer Dicabut".to_string(),
                            subtitle: product,
                            icon: "printer".to_string(),
                            percentage: None,
                        }
                    } else {
                        HardwareEventPayload {
                            kind: "usb".to_string(),
                            status: "disconnected".to_string(),
                            title: "USB Disconnected".to_string(),
                            subtitle: product,
                            icon: "usb".to_string(),
                            percentage: None,
                        }
                    };
                    let _ = app_handle.emit("hardware_event", payload);
                }
            }

            // 3. Check External Displays (pure sysfs)
            let current_displays = get_active_external_displays();
            for added in current_displays.difference(&last_displays) {
                play_sound("device-added");
                let payload = HardwareEventPayload {
                    kind: "display".to_string(),
                    status: "connected".to_string(),
                    title: "Proyektor Terhubung".to_string(),
                    subtitle: format!("{} • Tekan Mod+P untuk atur", added),
                    icon: "monitor".to_string(),
                    percentage: None,
                };
                let _ = app_handle.emit("hardware_event", payload);
            }
            for removed in last_displays.difference(&current_displays) {
                play_sound("device-removed");
                let payload = HardwareEventPayload {
                    kind: "display".to_string(),
                    status: "disconnected".to_string(),
                    title: "Proyektor Dicabut".to_string(),
                    subtitle: format!("{} terputus", removed),
                    icon: "monitor".to_string(),
                    percentage: None,
                };
                let _ = app_handle.emit("hardware_event", payload);
            }
            last_displays = current_displays;
        }
    });
}
