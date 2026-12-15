use crate::services::AppEvent;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Mutex, OnceLock};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotificationPayload {
    pub id: u32,
    pub dbus_id: Option<u32>,
    pub app_name: String,
    pub summary: String,
    pub body: String,
    pub icon: String,
    pub desktop_entry: Option<String>,
    pub has_action: bool,
    pub time_str: String,
}

static NOTIF_COUNTER: AtomicU32 = AtomicU32::new(1);
static WAITING_DBUS_IDS: OnceLock<Mutex<Vec<u32>>> = OnceLock::new();

fn waiting_ids() -> &'static Mutex<Vec<u32>> {
    WAITING_DBUS_IDS.get_or_init(|| Mutex::new(Vec::new()))
}

pub fn run_detached(mut cmd: Command) {
    std::thread::spawn(move || {
        let _ = cmd
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    });
}

fn dunst_set_paused(paused: bool) {
    let val = if paused { "true" } else { "false" };
    let _ = Command::new("dunstctl")
        .args(["set-paused", val])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

pub fn close_dunst_notification(dbus_id: u32) {
    if let Ok(mut ids) = waiting_ids().lock() {
        ids.retain(|&x| x != dbus_id);
    }
    let mut cmd = Command::new("dunstctl");
    cmd.args(["close", &dbus_id.to_string()]);
    run_detached(cmd);
}

pub fn invoke_dunst_action(target_dbus_id: u32) -> bool {
    let other_ids: Vec<u32> = if let Ok(mut ids) = waiting_ids().lock() {
        let others: Vec<u32> = ids.iter().copied().filter(|&x| x != target_dbus_id).collect();
        ids.clear();
        others
    } else {
        Vec::new()
    };

    for other in other_ids {
        let _ = Command::new("dunstctl")
            .args(["close", &other.to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }

    dunst_set_paused(false);
    std::thread::sleep(std::time::Duration::from_millis(45));

    let action_ok = Command::new("dunstctl")
        .args(["action", "0"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);

    std::thread::sleep(std::time::Duration::from_millis(35));

    let _ = Command::new("dunstctl")
        .args(["close", &target_dbus_id.to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let _ = Command::new("dunstctl")
        .arg("close-all")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();

    dunst_set_paused(true);
    action_ok
}

fn get_notifications_bus_owner() -> Option<String> {
    let out = Command::new("dbus-send")
        .args([
            "--session",
            "--dest=org.freedesktop.DBus",
            "--print-reply=literal",
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus.GetNameOwner",
            "string:org.freedesktop.Notifications",
        ])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let owner = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if owner.is_empty() {
        None
    } else {
        Some(owner)
    }
}

fn extract_u64_field(line: &str, key: &str) -> Option<u64> {
    let idx = line.find(key)?;
    let rest = &line[idx + key.len()..];
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse::<u64>().ok()
}

fn extract_quoted_string(s: &str) -> Option<String> {
    let first = s.find('"')?;
    let rest = &s[first + 1..];
    rest.rfind('"').map(|last| rest[..last].to_string())
}

struct PendingNotify {
    app_name: String,
    icon: String,
    summary: String,
    body: String,
    desktop_entry: Option<String>,
    has_action: bool,
}

fn emit_notification(tx: &Sender<AppEvent>, pending: PendingNotify, dbus_id: Option<u32>) {
    if let Some(did) = dbus_id {
        if pending.has_action {
            if let Ok(mut ids) = waiting_ids().lock() {
                ids.retain(|&x| x != did);
                ids.push(did);
                while ids.len() > 8 {
                    let oldest = ids.remove(0);
                    let mut cmd = Command::new("dunstctl");
                    cmd.args(["close", &oldest.to_string()]);
                    run_detached(cmd);
                }
            }
        } else {
            let mut cmd = Command::new("dunstctl");
            cmd.args(["close", &did.to_string()]);
            run_detached(cmd);
        }
    }

    let id = NOTIF_COUNTER.fetch_add(1, Ordering::SeqCst);
    let time_str = chrono::Local::now().format("%H:%M").to_string();
    let payload = NotificationPayload {
        id,
        dbus_id,
        app_name: pending.app_name,
        summary: pending.summary,
        body: pending.body,
        icon: pending.icon,
        desktop_entry: pending.desktop_entry,
        has_action: pending.has_action,
        time_str,
    };

    let _ = tx.send(AppEvent::Notification(payload));
}

pub fn start_notification_monitor(tx: Sender<AppEvent>) {
    std::thread::spawn(move || {
        dunst_set_paused(true);

        let owner = get_notifications_bus_owner();
        let mut args = vec![
            "--session".to_string(),
            "type='method_call',interface='org.freedesktop.Notifications',member='Notify'".to_string(),
        ];
        if let Some(ref own) = owner {
            args.push(format!("type='method_return',sender='{}'", own));
        }

        let child = match Command::new("dbus-monitor")
            .args(&args)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(c) => c,
            Err(e) => {
                eprintln!("[arch-island] Failed to start dbus-monitor: {}", e);
                return;
            }
        };

        if let Some(stdout) = child.stdout {
            let reader = BufReader::new(stdout);
            let mut in_notify = false;
            let mut in_return_for_serial: Option<u64> = None;
            let mut current_serial: Option<u64> = None;
            let mut in_multiline_string = false;
            let mut multiline_buf = String::new();
            let mut array_depth: i32 = 0;
            let mut array_index: u8 = 0;
            let mut in_dict_entry = false;
            let mut dict_key: Option<String> = None;

            let mut string_count: u8 = 0;
            let mut app_name = String::new();
            let mut icon = String::new();
            let mut summary = String::new();
            let mut body = String::new();
            let mut desktop_entry: Option<String> = None;
            let mut has_action = false;

            let mut pending_by_serial: HashMap<u64, PendingNotify> = HashMap::new();

            for line_res in reader.lines() {
                let line = match line_res {
                    Ok(l) => l,
                    Err(_) => break,
                };
                let trimmed = line.trim();

                if trimmed.starts_with("method call ")
                    && trimmed.contains("interface=org.freedesktop.Notifications; member=Notify")
                {
                    in_notify = true;
                    in_return_for_serial = None;
                    current_serial = extract_u64_field(trimmed, "serial=");
                    in_multiline_string = false;
                    multiline_buf.clear();
                    array_depth = 0;
                    array_index = 0;
                    in_dict_entry = false;
                    dict_key = None;
                    string_count = 0;
                    app_name.clear();
                    icon.clear();
                    summary.clear();
                    body.clear();
                    desktop_entry = None;
                    has_action = false;
                    continue;
                }

                if trimmed.starts_with("method return ") {
                    if in_notify && string_count >= 4 {
                        let p = PendingNotify {
                            app_name: app_name.clone(),
                            icon: icon.clone(),
                            summary: summary.clone(),
                            body: body.clone(),
                            desktop_entry: desktop_entry.clone(),
                            has_action,
                        };
                        if let Some(ser) = current_serial {
                            pending_by_serial.insert(ser, p);
                        } else {
                            emit_notification(&tx, p, None);
                        }
                        in_notify = false;
                    }
                    in_return_for_serial = extract_u64_field(trimmed, "reply_serial=");
                    continue;
                }

                if let Some(reply_serial) = in_return_for_serial {
                    if let Some(rest) = trimmed.strip_prefix("uint32 ") {
                        if let Ok(dbus_id) = rest.trim().parse::<u32>() {
                            if let Some(pending) = pending_by_serial.remove(&reply_serial) {
                                emit_notification(&tx, pending, Some(dbus_id));
                            }
                        }
                        in_return_for_serial = None;
                    }
                    continue;
                }

                if !in_notify {
                    continue;
                }

                if in_multiline_string {
                    if line.ends_with('"') {
                        multiline_buf.push('\n');
                        multiline_buf.push_str(&line[..line.len() - 1]);
                        in_multiline_string = false;
                        let completed = std::mem::take(&mut multiline_buf);
                        if array_depth == 0 {
                            string_count += 1;
                            match string_count {
                                1 => app_name = completed,
                                2 => icon = completed,
                                3 => summary = completed,
                                4 => body = completed,
                                _ => {}
                            }
                        }
                    } else {
                        multiline_buf.push('\n');
                        multiline_buf.push_str(&line);
                    }
                    continue;
                }

                if trimmed == "array [" {
                    if array_depth == 0 {
                        array_index += 1;
                    }
                    array_depth += 1;
                    continue;
                }
                if trimmed == "]" {
                    array_depth = (array_depth - 1).max(0);
                    continue;
                }

                if array_depth == 0 {
                    if let Some(rest) = trimmed.strip_prefix("string \"") {
                        if rest.ends_with('"') {
                            let val = rest[..rest.len() - 1].to_string();
                            string_count += 1;
                            match string_count {
                                1 => app_name = val,
                                2 => icon = val,
                                3 => summary = val,
                                4 => body = val,
                                _ => {}
                            }
                        } else {
                            multiline_buf = rest.to_string();
                            in_multiline_string = true;
                        }
                    } else if trimmed.starts_with("int32 ") && string_count >= 4 {
                        let p = PendingNotify {
                            app_name: app_name.clone(),
                            icon: icon.clone(),
                            summary: summary.clone(),
                            body: body.clone(),
                            desktop_entry: desktop_entry.clone(),
                            has_action,
                        };
                        in_notify = false;
                        if owner.is_some() {
                            if let Some(ser) = current_serial {
                                if pending_by_serial.len() > 16 {
                                    pending_by_serial.clear();
                                }
                                pending_by_serial.insert(ser, p);
                            } else {
                                emit_notification(&tx, p, None);
                            }
                        } else {
                            emit_notification(&tx, p, None);
                        }
                    }
                    continue;
                }

                if array_index == 1 && array_depth == 1 {
                    if let Some(val) = trimmed.strip_prefix("string ").and_then(extract_quoted_string) {
                        if val == "default" || !val.is_empty() {
                            has_action = true;
                        }
                    }
                    continue;
                }

                if array_index == 2 {
                    if trimmed == "dict entry(" {
                        in_dict_entry = true;
                        dict_key = None;
                    } else if trimmed == ")" {
                        in_dict_entry = false;
                        dict_key = None;
                    } else if in_dict_entry {
                        if dict_key.is_none() {
                            if let Some(k) = trimmed.strip_prefix("string ").and_then(extract_quoted_string) {
                                dict_key = Some(k);
                            }
                        } else if dict_key.as_deref() == Some("desktop-entry") {
                            if let Some(v) = extract_quoted_string(trimmed) {
                                if !v.is_empty() {
                                    desktop_entry = Some(v);
                                }
                            }
                        }
                    }
                }
            }
        }
    });
}
