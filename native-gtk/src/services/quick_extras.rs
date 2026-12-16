use crate::services::{display, window_ops, x11};
use std::fs;
use std::io::Write;
use std::path::PathBuf;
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

pub fn set_caffeine(enabled: bool) {
    let Ok(mut guard) = caffeine_lock().lock() else {
        return;
    };

    if enabled {
        if guard.is_some() {
            return;
        }
        let child = Command::new("systemd-inhibit")
            .args([
                "--what=idle:sleep",
                "--who=arch-island",
                "--why=Caffeine mode active",
                "sleep",
                "infinity",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .ok();

        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = stop.clone();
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
    } else if let Some(mut handle) = guard.take() {
        handle.stop_flag.store(true, Ordering::Relaxed);
        if let Some(ref mut c) = handle.inhibit_child {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

// === QUICK SCREENSHOT (maim + xclip PNG clipboard + save to ~/Pictures/Screenshots) ===
pub fn screenshots_dir() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
    let dir = PathBuf::from(home).join("Pictures").join("Screenshots");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn copy_png_to_clipboard(png: &[u8]) {
    if let Ok(mut child) = Command::new("xclip")
        .args(["-selection", "clipboard", "-t", "image/png"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(png);
        }
        // Keep xclip alive in background to serve X11 clipboard requests
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }
}

/// Capture either dragged area (`maim -s`) or full screen (`maim`), save PNG & copy to clipboard!
pub fn take_screenshot(area: bool, delay_secs: u64) -> Result<String, String> {
    if delay_secs > 0 {
        std::thread::sleep(std::time::Duration::from_secs(delay_secs));
    }

    let mut args: Vec<&str> = vec!["--hidecursor", "--format=png"];
    if area {
        args.push("-s");
    }

    let out = Command::new("maim")
        .args(&args)
        .output()
        .map_err(|e| format!("maim tidak tersedia: {}", e))?;

    if !out.status.success() || out.stdout.is_empty() {
        return Err("Screenshot dibatalkan".into());
    }

    let dir = screenshots_dir();
    let ts = chrono::Local::now().format("%Y%m%d-%H%M%S");
    let fname = format!("arch-ss-{}.png", ts);
    let path = dir.join(&fname);
    fs::write(&path, &out.stdout).map_err(|e| format!("Gagal menyimpan PNG: {}", e))?;

    copy_png_to_clipboard(&out.stdout);

    window_ops::send_desktop_notification(
        "Screenshot Disalin & Tersimpan",
        &format!("Tinggal Ctrl+V • ~/Pictures/Screenshots/{}", fname),
        Some("camera-photo"),
    );

    Ok(path.to_string_lossy().to_string())
}

pub fn open_screenshots_folder() {
    let dir = screenshots_dir();
    std::thread::spawn(move || {
        if Command::new("thunar")
            .arg(&dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .is_err()
        {
            let _ = Command::new("xdg-open")
                .arg(&dir)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
        }
    });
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
