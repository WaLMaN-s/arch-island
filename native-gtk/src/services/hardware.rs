use crate::services::AppEvent;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc::Sender;
use std::thread;
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HardwareEventPayload {
    pub kind: String,
    pub status: String,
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
    for path in [
        "/sys/class/power_supply/AC0/online",
        "/sys/class/power_supply/AC/online",
        "/sys/class/power_supply/ADP1/online",
    ] {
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
                if let Ok(class_val) = fs::read_to_string(entry.path().join("bInterfaceClass")) {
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
    fs::read_to_string(format!("/sys/bus/usb/devices/{}/product", dev))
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
                if let Ok(status) = fs::read_to_string(entry.path().join("status")) {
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

fn start_audio_port_monitor(tx: Sender<AppEvent>) {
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
            for line_res in BufReader::new(stdout).lines() {
                let line = match line_res {
                    Ok(l) => l,
                    Err(_) => break,
                };
                if !line.contains("on sink") && !line.contains("on card") {
                    continue;
                }
                let current = get_audio_port();
                if !current.is_empty() && current != last_audio_port {
                    if current.contains("headphones") {
                        play_sound("device-added");
                        let _ = tx.send(AppEvent::Hardware(HardwareEventPayload {
                            kind: "audio".into(),
                            status: "connected".into(),
                            title: "Headphones Connected".into(),
                            subtitle: "Audio output switched".into(),
                            icon: "headphones".into(),
                            percentage: None,
                        }));
                    } else if last_audio_port.contains("headphones") {
                        play_sound("device-removed");
                        let _ = tx.send(AppEvent::Hardware(HardwareEventPayload {
                            kind: "audio".into(),
                            status: "disconnected".into(),
                            title: "Headphones Disconnected".into(),
                            subtitle: "Speaker audio restored".into(),
                            icon: "headphones".into(),
                            percentage: None,
                        }));
                    }
                    last_audio_port = current;
                }
            }
        }
    });
}

pub fn start_hardware_monitor(tx: Sender<AppEvent>) {
    start_audio_port_monitor(tx.clone());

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

            let current_ac = read_ac_online();
            if current_ac != last_ac {
                last_ac = current_ac;
                let bat_pct = read_bat_percentage();
                let payload = if current_ac {
                    play_sound("device-added");
                    HardwareEventPayload {
                        kind: "charger".into(),
                        status: "connected".into(),
                        title: "Charging".into(),
                        subtitle: "Charger connected".into(),
                        icon: "charging".into(),
                        percentage: Some(bat_pct),
                    }
                } else {
                    play_sound("device-removed");
                    HardwareEventPayload {
                        kind: "charger".into(),
                        status: "disconnected".into(),
                        title: "Charger Disconnected".into(),
                        subtitle: "Running on battery".into(),
                        icon: "battery".into(),
                        percentage: Some(bat_pct),
                    }
                };
                let _ = tx.send(AppEvent::Hardware(payload));
            }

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
                            kind: "printer".into(),
                            status: "connected".into(),
                            title: "Printer Terhubung".into(),
                            subtitle: product,
                            icon: "printer".into(),
                            percentage: None,
                        }
                    } else {
                        HardwareEventPayload {
                            kind: "usb".into(),
                            status: "connected".into(),
                            title: "USB Connected".into(),
                            subtitle: product,
                            icon: "usb".into(),
                            percentage: None,
                        }
                    };
                    let _ = tx.send(AppEvent::Hardware(payload));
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
                            kind: "printer".into(),
                            status: "disconnected".into(),
                            title: "Printer Dicabut".into(),
                            subtitle: product,
                            icon: "printer".into(),
                            percentage: None,
                        }
                    } else {
                        HardwareEventPayload {
                            kind: "usb".into(),
                            status: "disconnected".into(),
                            title: "USB Disconnected".into(),
                            subtitle: product,
                            icon: "usb".into(),
                            percentage: None,
                        }
                    };
                    let _ = tx.send(AppEvent::Hardware(payload));
                }
            }

            let current_displays = get_active_external_displays();
            for added in current_displays.difference(&last_displays) {
                play_sound("device-added");
                let _ = tx.send(AppEvent::Hardware(HardwareEventPayload {
                    kind: "display".into(),
                    status: "connected".into(),
                    title: "Proyektor Terhubung".into(),
                    subtitle: format!("{} • Tekan Mod+P untuk atur", added),
                    icon: "monitor".into(),
                    percentage: None,
                }));
            }
            for removed in last_displays.difference(&current_displays) {
                play_sound("device-removed");
                let _ = tx.send(AppEvent::Hardware(HardwareEventPayload {
                    kind: "display".into(),
                    status: "disconnected".into(),
                    title: "Proyektor Dicabut".into(),
                    subtitle: format!("{} terputus", removed),
                    icon: "monitor".into(),
                    percentage: None,
                }));
            }
            last_displays = current_displays;
        }
    });
}
