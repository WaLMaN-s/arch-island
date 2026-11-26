use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use tauri::{AppHandle, Emitter};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotificationPayload {
    pub id: u32,
    pub app_name: String,
    pub summary: String,
    pub body: String,
    pub icon: String,
}

static NOTIF_COUNTER: AtomicU32 = AtomicU32::new(1);

pub fn start_notification_monitor(app_handle: AppHandle) {
    std::thread::spawn(move || {
        let child = match Command::new("dbus-monitor")
            .args(["--session", "interface='org.freedesktop.Notifications',member='Notify'"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(c) => c,
            Err(e) => {
                eprintln!("[arch-island] Failed to start dbus-monitor for notifications: {}", e);
                return;
            }
        };

        if let Some(stdout) = child.stdout {
            let reader = BufReader::new(stdout);
            let mut in_notify = false;
            let mut in_multiline_string = false;
            let mut multiline_buf = String::new();
            let mut string_count: u8 = 0;
            let mut app_name = String::new();
            let mut icon = String::new();
            let mut summary = String::new();
            let mut body = String::new();

            for line_res in reader.lines() {
                let line = match line_res {
                    Ok(l) => l,
                    Err(_) => break,
                };
                let trimmed = line.trim();

                if trimmed.contains("interface=org.freedesktop.Notifications; member=Notify") {
                    in_notify = true;
                    in_multiline_string = false;
                    multiline_buf.clear();
                    string_count = 0;
                    app_name.clear();
                    icon.clear();
                    summary.clear();
                    body.clear();
                    continue;
                }

                if !in_notify {
                    continue;
                }

                let mut completed_val: Option<String> = None;

                if in_multiline_string {
                    if line.ends_with('"') {
                        multiline_buf.push('\n');
                        multiline_buf.push_str(&line[..line.len() - 1]);
                        in_multiline_string = false;
                        completed_val = Some(std::mem::take(&mut multiline_buf));
                    } else {
                        multiline_buf.push('\n');
                        multiline_buf.push_str(&line);
                    }
                } else if let Some(rest) = trimmed.strip_prefix("string \"") {
                    if rest.ends_with('"') {
                        completed_val = Some(rest[..rest.len() - 1].to_string());
                    } else {
                        multiline_buf = rest.to_string();
                        in_multiline_string = true;
                    }
                } else if trimmed.starts_with("method call") || trimmed.starts_with("signal") {
                    in_notify = false;
                    in_multiline_string = false;
                    multiline_buf.clear();
                }

                if let Some(val) = completed_val {
                    string_count += 1;
                    match string_count {
                        1 => app_name = val,
                        2 => icon = val,
                        3 => summary = val,
                        4 => {
                            body = val;
                            in_notify = false;

                            let id = NOTIF_COUNTER.fetch_add(1, Ordering::SeqCst);
                            let payload = NotificationPayload {
                                id,
                                app_name: app_name.clone(),
                                summary: summary.clone(),
                                body: body.clone(),
                                icon: icon.clone(),
                            };

                            let _ = app_handle.emit("notification_received", payload);
                        }
                        _ => {}
                    }
                }
            }
        }
    });
}
