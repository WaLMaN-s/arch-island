use crate::services::{display, x11};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

// === NIGHT LIGHT (xrandr --gamma warm color filter, 0 extra dependencies) ===
static NIGHT_LIGHT_ON: AtomicBool = AtomicBool::new(false);

pub fn is_night_light_enabled() -> bool {
    NIGHT_LIGHT_ON.load(Ordering::Relaxed)
}

pub fn set_night_light(enabled: bool) {
    NIGHT_LIGHT_ON.store(enabled, Ordering::Relaxed);
    let gamma = if enabled { "1.0:0.82:0.64" } else { "1.0:1.0:1.0" };
    std::thread::spawn(move || {
        let ds = display::get_display_state();
        let mut applied = false;
        for out in ds.outputs.iter().filter(|o| o.active) {
            let _ = Command::new("xrandr")
                .args(["--output", &out.name, "--gamma", gamma])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            applied = true;
        }
        if !applied {
            let _ = Command::new("xrandr")
                .args(["--output", &ds.internal_name, "--gamma", gamma])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
    });
}

/// Re-apply Night Light gamma after display mode switches (e.g., plugging in projector)
pub fn reapply_night_light_if_needed() {
    if is_night_light_enabled() {
        set_night_light(true);
    }
}

// === CAFFEINE (Keep Awake via systemd-inhibit + XCB screensaver reset — zero xset needed!) ===
struct CaffeineHandle {
    inhibit_child: Option<Child>,
    stop_flag: Arc<AtomicBool>,
}

static CAFFEINE: OnceLock<Mutex<Option<CaffeineHandle>>> = OnceLock::new();

fn caffeine_lock() -> &'static Mutex<Option<CaffeineHandle>> {
    CAFFEINE.get_or_init(|| Mutex::new(None))
}

/// Kill any lingering Caffeine `systemd-inhibit` processes left over from previous
/// `arch-island` runs (e.g. after `killall -9` or crash) so Sleep is never blocked.
pub fn cleanup_orphan_inhibitors() {
    let _ = Command::new("pkill")
        .args(["-f", "systemd-inhibit --what=idle:sleep --who=arch-island"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

pub fn set_caffeine(enabled: bool) {
    let Ok(mut guard) = caffeine_lock().lock() else {
        return;
    };

    if enabled {
        if guard.is_some() {
            return;
        }
        cleanup_orphan_inhibitors();
        let my_pid = std::process::id();
        // Watch our own PID so even if arch-island is killed with SIGKILL (-9),
        // systemd-inhibit exits within ~2s and releases the sleep:idle lock!
        let watchdog = format!("while kill -0 {} 2>/dev/null; do sleep 2; done", my_pid);
        let child = Command::new("systemd-inhibit")
            .args([
                "--what=idle:sleep",
                "--who=arch-island",
                "--why=Caffeine mode active",
                "sh",
                "-c",
                &watchdog,
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .ok();

        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = stop.clone();
        x11::set_keep_awake(true);
        std::thread::spawn(move || {
            x11::reset_screensaver();
            while !stop_bg.load(Ordering::Relaxed) {
                for _ in 0..30 {
                    if stop_bg.load(Ordering::Relaxed) {
                        return;
                    }
                    std::thread::sleep(std::time::Duration::from_secs(1));
                }
                if !stop_bg.load(Ordering::Relaxed) {
                    x11::reset_screensaver();
                }
            }
        });

        *guard = Some(CaffeineHandle {
            inhibit_child: child,
            stop_flag: stop,
        });
    } else {
        if let Some(mut handle) = guard.take() {
            handle.stop_flag.store(true, Ordering::Relaxed);
            if let Some(ref mut c) = handle.inhibit_child {
                let _ = c.kill();
                let _ = c.wait();
            }
        }
        cleanup_orphan_inhibitors();
        x11::set_keep_awake(false);
    }
}

// === POWER MODE (power-profiles-daemon via powerprofilesctl, zero sudo) ===
pub fn get_power_profile() -> String {
    Command::new("powerprofilesctl")
        .arg("get")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| matches!(s.as_str(), "power-saver" | "balanced" | "performance"))
        .unwrap_or_else(|| "balanced".to_string())
}

pub fn set_power_profile(profile: &str) -> Result<(), String> {
    if !matches!(profile, "power-saver" | "balanced" | "performance") {
        return Err("Profil daya tidak valid".into());
    }
    let out = Command::new("powerprofilesctl")
        .args(["set", profile])
        .output()
        .map_err(|e| format!("powerprofilesctl error: {}", e))?;
    if out.status.success() {
        Ok(())
    } else {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(if err.is_empty() {
            "Gagal mengubah profil daya".into()
        } else {
            err
        })
    }
}

// === THEME PREFERENCE (Arch Glass vs macOS Dynamic Island Black) ===
fn theme_pref_path() -> std::path::PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
    std::path::PathBuf::from(home)
        .join(".config")
        .join("arch-island")
        .join("theme.json")
}

pub fn load_mac_theme_pref() -> bool {
    if let Ok(raw) = std::fs::read_to_string(theme_pref_path()) {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
            return val
                .get("mac_theme")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
        }
    }
    false
}

pub fn save_mac_theme_pref(enabled: bool) {
    let path = theme_pref_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let json = serde_json::json!({ "mac_theme": enabled }).to_string();
    let _ = std::fs::write(path, json);
}
