use crate::services::notifications::{self, NotificationPayload};
use std::process::Command;

pub fn get_primary_screen_size() -> (i32, i32) {
    if let Ok(out) = Command::new("i3-msg").args(["-t", "get_outputs"]).output() {
        let s = String::from_utf8_lossy(&out.stdout);
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&s) {
            if let Some(arr) = val.as_array() {
                for o in arr {
                    if o.get("active").and_then(|v| v.as_bool()) == Some(true) {
                        let w = o.pointer("/rect/width").and_then(|v| v.as_i64());
                        let h = o.pointer("/rect/height").and_then(|v| v.as_i64());
                        if let (Some(w), Some(h)) = (w, h) {
                            return (w as i32, h as i32);
                        }
                    }
                }
            }
        }
    }
    (1920, 1080)
}

pub fn get_primary_screen_width() -> i32 {
    get_primary_screen_size().0
}

pub fn i3_configure_window(width: i32, height: i32, focus: bool, screen_w: i32) {
    let x = ((screen_w - width) / 2).max(0);
    let y = 0;
    let focus_cmd = if focus { ", focus" } else { "" };
    let i3_cmd = format!(
        "[class=\"(?i)arch-island|com\\.arch\\.island\"] floating enable, border pixel 0, sticky enable, resize set {} {}, move position {} {}{}",
        width, height, x, y, focus_cmd
    );
    let mut cmd = Command::new("i3-msg");
    cmd.arg(&i3_cmd);
    notifications::run_detached(cmd);
}

pub fn send_desktop_notification(title: &str, body: &str, icon: Option<&str>) {
    let mut cmd = Command::new("notify-send");
    cmd.arg(title).arg(body);
    if let Some(ic) = icon {
        cmd.arg("-i").arg(ic);
    }
    notifications::run_detached(cmd);
}

fn run_power_cmd(label: &str, prog: &str, args: &[&str]) {
    match Command::new(prog).args(args).output() {
        Ok(out) if out.status.success() => {}
        Ok(out) => {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            let body = if err.is_empty() {
                format!("Gagal menjalankan {} (exit {:?})", label, out.status.code())
            } else {
                err
            };
            send_desktop_notification(&format!("{} gagal", label), &body, Some("dialog-warning"));
        }
        Err(e) => {
            send_desktop_notification(&format!("{} gagal", label), &e.to_string(), Some("dialog-warning"));
        }
    }
}

pub fn execute_power_action(action: &str) {
    let action_owned = action.to_string();
    std::thread::spawn(move || match action_owned.as_str() {
        "lock" => {
            let ok = Command::new("loginctl")
                .arg("lock-session")
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            if !ok {
                run_power_cmd("Lock Screen", "i3lock", &["-c", "1a1b26"]);
            }
        }
        "suspend" => {
            // Release Caffeine / any orphaned arch-island inhibitors so suspend is never blocked
            crate::services::quick_extras::set_caffeine(false);
            std::thread::sleep(std::time::Duration::from_millis(120));
            run_power_cmd("Sleep", "systemctl", &["suspend"]);
        }
        "reboot" => {
            run_power_cmd("Restart", "systemctl", &["reboot"]);
        }
        "shutdown" => {
            run_power_cmd("Power Off", "systemctl", &["poweroff"]);
        }
        _ => {}
    });
}

fn try_i3_focus(criteria: &str) -> bool {
    Command::new("i3-msg")
        .arg(format!("{} focus", criteria))
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).contains("\"success\":true"))
        .unwrap_or(false)
}

pub fn focus_window_smart(app_name: &str, combined_hint: &str) {
    let lower = app_name.trim().to_lowercase();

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

    if combined_hint.contains("whatsapp") && try_i3_focus("[title=\"(?i)whatsapp\"]") {
        return;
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

    if combined_hint.contains("whatsapp")
        || combined_hint.contains("http")
        || combined_hint.contains(".com")
        || combined_hint.contains(".id")
    {
        let _ = try_i3_focus("[class=\"(?i)firefox|navigator|chromium|google-chrome|brave\"]");
    }
}

pub fn activate_notification(payload: NotificationPayload) {
    std::thread::spawn(move || {
        if payload.has_action {
            if let Some(did) = payload.dbus_id {
                notifications::invoke_dunst_action(did);
            }
        } else if let Some(did) = payload.dbus_id {
            notifications::close_dunst_notification(did);
        }

        let target_name = payload
            .desktop_entry
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&payload.app_name)
            .to_string();

        let hint = format!("{} {} {}", payload.app_name, payload.summary, payload.body).to_lowercase();
        focus_window_smart(&target_name, &hint);
    });
}

pub fn open_media_player(player: Option<String>) {
    std::thread::spawn(move || {
        let target = player
            .filter(|p| !p.trim().is_empty())
            .unwrap_or_else(|| "spotify".to_string());
        let p_lower = target.to_lowercase();
        focus_window_smart(&target, &p_lower);
    });
}
