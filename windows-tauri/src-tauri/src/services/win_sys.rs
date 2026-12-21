use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use sysinfo::System;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SysSnapshot {
    pub cpu_percent: u8,
    pub ram_percent: u8,
    pub ram_used_gb: f32,
    pub ram_total_gb: f32,
    pub battery_percent: Option<u8>,
    pub charging: bool,
    pub wifi_ssid: Option<String>,
    pub wifi_signal: Option<u8>,
    pub caffeine: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaSnapshot {
    pub player: String,
    pub status: String,
    pub title: String,
    pub artist: String,
    pub position_sec: f64,
    pub duration_sec: f64,
}

static CAFFEINE_ON: AtomicBool = AtomicBool::new(false);
static SYS: OnceLock<Mutex<System>> = OnceLock::new();

fn sys_mutex() -> &'static Mutex<System> {
    SYS.get_or_init(|| {
        let mut s = System::new_all();
        s.refresh_cpu_usage();
        s.refresh_memory();
        Mutex::new(s)
    })
}

#[cfg(target_os = "windows")]
mod win {
    use super::MediaSnapshot;
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    // Win32 ExecutionState flags (keep system + display awake)
    const ES_CONTINUOUS: u32 = 0x8000_0000;
    const ES_SYSTEM_REQUIRED: u32 = 0x0000_0001;
    const ES_DISPLAY_REQUIRED: u32 = 0x0000_0002;

    // Virtual key codes for media & volume
    const VK_VOLUME_MUTE: u8 = 0xAD;
    const VK_VOLUME_DOWN: u8 = 0xAE;
    const VK_VOLUME_UP: u8 = 0xAF;
    const VK_MEDIA_NEXT_TRACK: u8 = 0xB0;
    const VK_MEDIA_PREV_TRACK: u8 = 0xB1;
    const VK_MEDIA_PLAY_PAUSE: u8 = 0xB3;
    const KEYEVENTF_KEYUP: u32 = 0x0002;

    #[repr(C)]
    struct SystemPowerStatus {
        ac_line_status: u8,
        battery_flag: u8,
        battery_life_percent: u8,
        system_status_flag: u8,
        battery_life_time: u32,
        battery_full_life_time: u32,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn SetThreadExecutionState(es_flags: u32) -> u32;
        fn GetSystemPowerStatus(lp_system_power_status: *mut SystemPowerStatus) -> i32;
    }

    #[link(name = "user32")]
    extern "system" {
        fn keybd_event(b_vk: u8, b_scan: u8, dw_flags: u32, dw_extra_info: usize);
    }

    pub fn set_caffeine(enabled: bool) {
        unsafe {
            if enabled {
                SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED);
            } else {
                SetThreadExecutionState(ES_CONTINUOUS);
            }
        }
    }

    pub fn get_battery() -> (Option<u8>, bool) {
        unsafe {
            let mut st = SystemPowerStatus {
                ac_line_status: 255,
                battery_flag: 255,
                battery_life_percent: 255,
                system_status_flag: 0,
                battery_life_time: 0,
                battery_full_life_time: 0,
            };
            if GetSystemPowerStatus(&mut st) != 0 {
                let pct = if st.battery_life_percent <= 100 {
                    Some(st.battery_life_percent)
                } else {
                    None
                };
                let charging = st.ac_line_status == 1;
                return (pct, charging);
            }
        }
        (None, false)
    }

    fn tap_vk(vk: u8) {
        unsafe {
            keybd_event(vk, 0, 0, 0);
            keybd_event(vk, 0, KEYEVENTF_KEYUP, 0);
        }
    }

    pub fn media_action(action: &str) {
        match action {
            "play_pause" => tap_vk(VK_MEDIA_PLAY_PAUSE),
            "next" => tap_vk(VK_MEDIA_NEXT_TRACK),
            "previous" => tap_vk(VK_MEDIA_PREV_TRACK),
            "vol_mute" => tap_vk(VK_VOLUME_MUTE),
            "vol_up" => tap_vk(VK_VOLUME_UP),
            "vol_down" => tap_vk(VK_VOLUME_DOWN),
            _ => {}
        }
    }

    pub fn power_action(action: &str) -> Result<(), String> {
        let mut cmd = match action {
            "lock" => {
                let mut c = Command::new("rundll32.exe");
                c.args(["user32.dll,LockWorkStation"]);
                c
            }
            "suspend" => {
                set_caffeine(false);
                let mut c = Command::new("rundll32.exe");
                c.args(["powrprof.dll,SetSuspendState", "0,1,0"]);
                c
            }
            "reboot" => {
                let mut c = Command::new("shutdown.exe");
                c.args(["/r", "/t", "0"]);
                c
            }
            "shutdown" => {
                let mut c = Command::new("shutdown.exe");
                c.args(["/s", "/t", "0"]);
                c
            }
            _ => return Err("Unknown power action".into()),
        };
        cmd.creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn get_wifi() -> (Option<String>, Option<u8>) {
        let out = Command::new("netsh")
            .args(["wlan", "show", "interfaces"])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        let Ok(out) = out else {
            return (None, None);
        };
        let text = String::from_utf8_lossy(&out.stdout);
        let mut ssid = None;
        let mut signal = None;
        for line in text.lines() {
            let t = line.trim();
            if t.starts_with("SSID") && !t.starts_with("BSSID") {
                if let Some((_, v)) = t.split_once(':') {
                    let s = v.trim();
                    if !s.is_empty() {
                        ssid = Some(s.to_string());
                    }
                }
            } else if t.starts_with("Signal") {
                if let Some((_, v)) = t.split_once(':') {
                    if let Ok(n) = v.trim().trim_end_matches('%').parse::<u8>() {
                        signal = Some(n);
                    }
                }
            }
        }
        (ssid, signal)
    }

    pub fn get_media_smtc() -> Option<MediaSnapshot> {
        let ps = r#"
Add-Type -AssemblyName System.Runtime.WindowsRuntime | Out-Null
$null = [Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager,Windows.Media.Control,ContentType=WindowsRuntime]
$asyncOp = [Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager]::RequestAsync()
$mgr = [System.WindowsRuntimeSystemExtensions]::AsTask($asyncOp).GetAwaiter().GetResult()
$s = $mgr.GetCurrentSession()
if (-not $s) { exit 0 }
$pAsync = $s.TryGetMediaPropertiesAsync()
$props = [System.WindowsRuntimeSystemExtensions]::AsTask($pAsync).GetAwaiter().GetResult()
$pb = $s.GetPlaybackInfo()
$tl = $s.GetTimelineProperties()
$status = if ($pb.PlaybackStatus -eq 'Playing') { 'Playing' } else { 'Paused' }
$obj = @{
  player = $s.SourceAppUserModelId
  status = $status
  title = $props.Title
  artist = $props.Artist
  position_sec = $tl.Position.TotalSeconds
  duration_sec = $tl.EndTime.TotalSeconds
}
$obj | ConvertTo-Json -Compress
"#;
        let out = Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", ps])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .ok()?;
        let s = String::from_utf8_lossy(&out.stdout);
        let trimmed = s.trim();
        if trimmed.is_empty() {
            return None;
        }
        let mut snap: MediaSnapshot = serde_json::from_str(trimmed).ok()?;
        if snap.title.trim().is_empty() {
            return None;
        }
        // Make app ID human readable (e.g. SpotifyAB.SpotifyMusic_... -> Spotify)
        let lower = snap.player.to_lowercase();
        snap.player = if lower.contains("spotify") {
            "Spotify".into()
        } else if lower.contains("chrome") {
            "Chrome".into()
        } else if lower.contains("edge") || lower.contains("msedge") {
            "Edge".into()
        } else if lower.contains("firefox") {
            "Firefox".into()
        } else if lower.contains("vlc") {
            "VLC".into()
        } else {
            "Media".into()
        };
        Some(snap)
    }

    pub fn get_clipboard_text() -> Option<String> {
        let out = Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", "Get-Clipboard -Raw"])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .ok()?;
        let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if s.is_empty() { None } else { Some(s) }
    }

    pub fn set_clipboard_text(text: &str) -> Result<(), String> {
        let escaped = text.replace('\'', "''");
        let cmd = format!("Set-Clipboard -Value '{}'", escaped);
        Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", &cmd])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn open_settings(page: &str) {
        let uri = match page {
            "wifi" => "ms-settings:network-wifi",
            "bluetooth" => "ms-settings:bluetooth",
            "display" => "ms-settings:display",
            "sound" => "ms-settings:sound",
            _ => "ms-settings:home",
        };
        let _ = Command::new("cmd")
            .args(["/C", "start", "", uri])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }

    const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
    const APP_VAL: &str = "ArchIsland";

    pub fn get_autostart() -> bool {
        Command::new("reg")
            .args(["query", RUN_KEY, "/v", APP_VAL])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }

    pub fn set_autostart(enabled: bool) -> Result<(), String> {
        if enabled {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let val = format!("\"{}\"", exe.to_string_lossy());
            let out = Command::new("reg")
                .args(["add", RUN_KEY, "/v", APP_VAL, "/t", "REG_SZ", "/d", &val, "/f"])
                .creation_flags(CREATE_NO_WINDOW)
                .output()
                .map_err(|e| e.to_string())?;
            if !out.status.success() {
                return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
            }
        } else {
            let _ = Command::new("reg")
                .args(["delete", RUN_KEY, "/v", APP_VAL, "/f"])
                .creation_flags(CREATE_NO_WINDOW)
                .output();
        }
        Ok(())
    }
}

pub fn set_caffeine(enabled: bool) {
    CAFFEINE_ON.store(enabled, Ordering::Relaxed);
    #[cfg(target_os = "windows")]
    win::set_caffeine(enabled);
}

pub fn is_caffeine() -> bool {
    CAFFEINE_ON.load(Ordering::Relaxed)
}

pub fn get_sys_snapshot() -> SysSnapshot {
    let (cpu_percent, ram_percent, ram_used_gb, ram_total_gb) = {
        let mut s = sys_mutex().lock().unwrap_or_else(|e| e.into_inner());
        s.refresh_cpu_usage();
        s.refresh_memory();
        let cpu = s.global_cpu_usage().round().clamp(0.0, 100.0) as u8;
        let total = s.total_memory() as f64;
        let used = s.used_memory() as f64;
        let pct = if total > 0.0 {
            ((used / total) * 100.0).round().clamp(0.0, 100.0) as u8
        } else {
            0
        };
        (
            cpu,
            pct,
            (used / 1_073_741_824.0) as f32,
            (total / 1_073_741_824.0) as f32,
        )
    };

    #[cfg(target_os = "windows")]
    let ((battery_percent, charging), (wifi_ssid, wifi_signal)) =
        (win::get_battery(), win::get_wifi());

    #[cfg(not(target_os = "windows"))]
    let ((battery_percent, charging), (wifi_ssid, wifi_signal)) =
        ((Some(96), true), (Some("Preview-WiFi".to_string()), Some(90)));

    SysSnapshot {
        cpu_percent,
        ram_percent,
        ram_used_gb,
        ram_total_gb,
        battery_percent,
        charging,
        wifi_ssid,
        wifi_signal,
        caffeine: is_caffeine(),
    }
}

pub fn get_media() -> Option<MediaSnapshot> {
    #[cfg(target_os = "windows")]
    {
        return win::get_media_smtc();
    }
    #[cfg(not(target_os = "windows"))]
    None
}

pub fn media_action(action: &str) {
    #[cfg(target_os = "windows")]
    win::media_action(action);
    #[cfg(not(target_os = "windows"))]
    let _ = action;
}

pub fn power_action(action: &str) -> Result<(), String> {
    if action == "suspend" {
        set_caffeine(false);
    }
    #[cfg(target_os = "windows")]
    {
        return win::power_action(action);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = action;
        Ok(())
    }
}

pub fn get_clipboard_text() -> Option<String> {
    #[cfg(target_os = "windows")]
    {
        return win::get_clipboard_text();
    }
    #[cfg(not(target_os = "windows"))]
    None
}

pub fn set_clipboard_text(text: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        return win::set_clipboard_text(text);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = text;
        Ok(())
    }
}

pub fn open_settings(page: &str) {
    #[cfg(target_os = "windows")]
    win::open_settings(page);
    #[cfg(not(target_os = "windows"))]
    let _ = page;
}

pub fn get_autostart() -> bool {
    #[cfg(target_os = "windows")]
    {
        return win::get_autostart();
    }
    #[cfg(not(target_os = "windows"))]
    false
}

pub fn set_autostart(enabled: bool) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        return win::set_autostart(enabled);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = enabled;
        Ok(())
    }
}
