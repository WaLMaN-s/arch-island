use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use sysinfo::{CpuRefreshKind, MemoryRefreshKind, RefreshKind, System};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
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
static POLLER_STARTED: AtomicBool = AtomicBool::new(false);
static SYS: OnceLock<Mutex<System>> = OnceLock::new();
static CACHED_SYS: OnceLock<Mutex<SysSnapshot>> = OnceLock::new();
static CACHED_MEDIA: OnceLock<Mutex<Option<MediaSnapshot>>> = OnceLock::new();

fn sys_mutex() -> &'static Mutex<System> {
    SYS.get_or_init(|| {
        let mut s = System::new_with_specifics(
            RefreshKind::new()
                .with_cpu(CpuRefreshKind::everything())
                .with_memory(MemoryRefreshKind::everything()),
        );
        s.refresh_cpu_usage();
        s.refresh_memory();
        Mutex::new(s)
    })
}

fn cached_sys() -> &'static Mutex<SysSnapshot> {
    CACHED_SYS.get_or_init(|| Mutex::new(SysSnapshot::default()))
}

fn cached_media() -> &'static Mutex<Option<MediaSnapshot>> {
    CACHED_MEDIA.get_or_init(|| Mutex::new(None))
}

#[cfg(target_os = "windows")]
mod win {
    use super::MediaSnapshot;
    use std::ffi::c_void;
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    use std::ptr;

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

    // Clipboard constants
    const CF_UNICODETEXT: u32 = 13;
    const GMEM_MOVEABLE: u32 = 0x0002;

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
        fn GlobalAlloc(u_flags: u32, dw_bytes: usize) -> *mut c_void;
        fn GlobalLock(h_mem: *mut c_void) -> *mut c_void;
        fn GlobalUnlock(h_mem: *mut c_void) -> i32;
        fn GlobalFree(h_mem: *mut c_void) -> *mut c_void;
    }

    #[link(name = "user32")]
    extern "system" {
        fn keybd_event(b_vk: u8, b_scan: u8, dw_flags: u32, dw_extra_info: usize);
        fn OpenClipboard(h_wnd_new_owner: *mut c_void) -> i32;
        fn CloseClipboard() -> i32;
        fn EmptyClipboard() -> i32;
        fn GetClipboardData(u_format: u32) -> *mut c_void;
        fn SetClipboardData(u_format: u32, h_mem: *mut c_void) -> *mut c_void;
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

    /// Runs only inside a dedicated background worker thread — NEVER on the UI thread!
    pub fn get_media_smtc() -> Option<MediaSnapshot> {
        let ps = r#"
$ErrorActionPreference = 'SilentlyContinue'
try {
  Add-Type -AssemblyName System.Runtime.WindowsRuntime | Out-Null
  $asTaskGeneric = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {
    $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1'
  })[0]
  function Await($WinRtTask, $ResultType) {
    $asTask = $asTaskGeneric.MakeGenericMethod($ResultType)
    $netTask = $asTask.Invoke($null, @($WinRtTask))
    $netTask.Wait(2500) | Out-Null
    $netTask.Result
  }
  $null = [Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager,Windows.Media.Control,ContentType=WindowsRuntime]
  $null = [Windows.Media.Control.GlobalSystemMediaTransportControlsSessionMediaProperties,Windows.Media.Control,ContentType=WindowsRuntime]
  $mgr = Await ([Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager]::RequestAsync()) ([Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager])
  if (-not $mgr) { exit 0 }
  $s = $mgr.GetCurrentSession()
  if (-not $s) { exit 0 }
  $props = Await ($s.TryGetMediaPropertiesAsync()) ([Windows.Media.Control.GlobalSystemMediaTransportControlsSessionMediaProperties])
  if (-not $props -or [string]::IsNullOrWhiteSpace($props.Title)) { exit 0 }
  $pb = $s.GetPlaybackInfo()
  $tl = $s.GetTimelineProperties()
  $status = if ($pb.PlaybackStatus -eq 'Playing') { 'Playing' } else { 'Paused' }
  @{
    player = [string]$s.SourceAppUserModelId
    status = $status
    title = [string]$props.Title
    artist = [string]$props.Artist
    position_sec = [double]$tl.Position.TotalSeconds
    duration_sec = [double]$tl.EndTime.TotalSeconds
  } | ConvertTo-Json -Compress
} catch {
  exit 0
}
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

    /// Native Win32 clipboard read (0.01ms, zero PowerShell subprocess!)
    pub fn get_clipboard_text() -> Option<String> {
        unsafe {
            if OpenClipboard(ptr::null_mut()) == 0 {
                return None;
            }
            let mut result = None;
            let handle = GetClipboardData(CF_UNICODETEXT);
            if !handle.is_null() {
                let locked = GlobalLock(handle) as *const u16;
                if !locked.is_null() {
                    let mut len = 0usize;
                    let max_len = 16_384usize;
                    while len < max_len && *locked.add(len) != 0 {
                        len += 1;
                    }
                    if len > 0 {
                        let slice = std::slice::from_raw_parts(locked, len);
                        let s = String::from_utf16_lossy(slice).trim().to_string();
                        if !s.is_empty() {
                            result = Some(s);
                        }
                    }
                    GlobalUnlock(handle);
                }
            }
            CloseClipboard();
            result
        }
    }

    /// Native Win32 clipboard write (0.01ms, zero PowerShell subprocess!)
    pub fn set_clipboard_text(text: &str) -> Result<(), String> {
        let mut wide: Vec<u16> = text.encode_utf16().collect();
        wide.push(0);
        let byte_len = wide.len() * std::mem::size_of::<u16>();
        unsafe {
            if OpenClipboard(ptr::null_mut()) == 0 {
                return Err("Clipboard sedang sibuk".into());
            }
            EmptyClipboard();
            let h_mem = GlobalAlloc(GMEM_MOVEABLE, byte_len);
            if h_mem.is_null() {
                CloseClipboard();
                return Err("GlobalAlloc gagal".into());
            }
            let dst = GlobalLock(h_mem) as *mut u16;
            if dst.is_null() {
                GlobalFree(h_mem);
                CloseClipboard();
                return Err("GlobalLock gagal".into());
            }
            ptr::copy_nonoverlapping(wide.as_ptr(), dst, wide.len());
            GlobalUnlock(h_mem);
            if SetClipboardData(CF_UNICODETEXT, h_mem).is_null() {
                GlobalFree(h_mem);
                CloseClipboard();
                return Err("SetClipboardData gagal".into());
            }
            CloseClipboard();
        }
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

fn collect_sys_snapshot() -> SysSnapshot {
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

/// Start single background threads for system stats & media polling so the Windows UI
/// thread ALWAYS stays 100% free and never freezes / shows "Not Responding"!
pub fn start_background_pollers() {
    if POLLER_STARTED.swap(true, Ordering::SeqCst) {
        return;
    }

    // System stats + battery + Wi-Fi poller (every 3.5s)
    std::thread::spawn(|| {
        loop {
            let snap = collect_sys_snapshot();
            if let Ok(mut guard) = cached_sys().lock() {
                *guard = snap;
            }
            std::thread::sleep(std::time::Duration::from_millis(3500));
        }
    });

    // Windows SMTC media poller (single thread — NEVER stacks PowerShell processes!)
    #[cfg(target_os = "windows")]
    std::thread::spawn(|| {
        // Brief delay on boot so WebView2 renders instantaneously first
        std::thread::sleep(std::time::Duration::from_millis(1200));
        loop {
            let media = win::get_media_smtc();
            if let Ok(mut guard) = cached_media().lock() {
                *guard = media;
            }
            std::thread::sleep(std::time::Duration::from_millis(3000));
        }
    });
}

pub fn set_caffeine(enabled: bool) {
    CAFFEINE_ON.store(enabled, Ordering::Relaxed);
    if let Ok(mut guard) = cached_sys().lock() {
        guard.caffeine = enabled;
    }
    #[cfg(target_os = "windows")]
    win::set_caffeine(enabled);
}

pub fn is_caffeine() -> bool {
    CAFFEINE_ON.load(Ordering::Relaxed)
}

/// Instant RAM read (< 0.01 ms)
pub fn get_sys_snapshot() -> SysSnapshot {
    let mut snap = cached_sys()
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();
    snap.caffeine = is_caffeine();
    snap
}

/// Instant RAM read (< 0.01 ms)
pub fn get_media() -> Option<MediaSnapshot> {
    cached_media().lock().ok().and_then(|g| g.clone())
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
