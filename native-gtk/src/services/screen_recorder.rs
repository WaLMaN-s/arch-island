use crate::services::window_ops;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordAudioMode {
    None,
    System,
    Mic,
    Both,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecordRegion {
    pub width: i32,
    pub height: i32,
    pub x: i32,
    pub y: i32,
}

#[derive(Debug, Clone, Default)]
pub struct RecorderStatus {
    pub is_recording: bool,
    pub elapsed_secs: u64,
    pub last_file: Option<String>,
    pub output_dir: String,
}

struct ActiveRecorder {
    child: Child,
    started_at: Instant,
    output_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct RecorderConfig {
    output_dir: String,
}

struct RecorderState {
    active: Option<ActiveRecorder>,
    last_file: Option<String>,
    output_dir: PathBuf,
}

static RECORDER: OnceLock<Mutex<RecorderState>> = OnceLock::new();

fn config_path() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
    PathBuf::from(home)
        .join(".config")
        .join("arch-island")
        .join("recorder.json")
}

fn default_recordings_dir() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
    PathBuf::from(home).join("Videos").join("Recordings")
}

fn load_saved_dir() -> PathBuf {
    if let Ok(raw) = fs::read_to_string(config_path()) {
        if let Ok(cfg) = serde_json::from_str::<RecorderConfig>(&raw) {
            let trimmed = cfg.output_dir.trim();
            if !trimmed.is_empty() {
                return PathBuf::from(trimmed);
            }
        }
    }
    default_recordings_dir()
}

fn state_lock() -> &'static Mutex<RecorderState> {
    RECORDER.get_or_init(|| {
        Mutex::new(RecorderState {
            active: None,
            last_file: None,
            output_dir: load_saved_dir(),
        })
    })
}

pub fn recordings_dir() -> PathBuf {
    let dir = state_lock()
        .lock()
        .map(|g| g.output_dir.clone())
        .unwrap_or_else(|_| default_recordings_dir());
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn set_recordings_dir(dir: PathBuf) -> Result<String, String> {
    fs::create_dir_all(&dir).map_err(|e| format!("Gagal memakai folder: {}", e))?;
    let dir_str = dir.to_string_lossy().to_string();
    if let Ok(mut guard) = state_lock().lock() {
        guard.output_dir = dir;
    }
    let cfg_path = config_path();
    if let Some(parent) = cfg_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(&RecorderConfig {
        output_dir: dir_str.clone(),
    }) {
        let _ = fs::write(cfg_path, json);
    }
    Ok(dir_str)
}

pub fn short_display_path(path: &str) -> String {
    if let Ok(home) = std::env::var("HOME") {
        if let Some(rest) = path.strip_prefix(&home) {
            if rest.is_empty() {
                return "~".to_string();
            }
            return format!("~{}", rest);
        }
    }
    path.to_string()
}

pub fn get_status() -> RecorderStatus {
    let dir_str = recordings_dir().to_string_lossy().to_string();
    let Ok(mut guard) = state_lock().lock() else {
        return RecorderStatus {
            output_dir: dir_str,
            ..Default::default()
        };
    };

    // Detect if ffmpeg exited on its own
    let mut finished_file: Option<String> = None;
    if let Some(ref mut act) = guard.active {
        if let Ok(Some(_)) = act.child.try_wait() {
            finished_file = Some(act.output_path.clone());
        }
    }
    if let Some(path) = finished_file {
        guard.active = None;
        guard.last_file = Some(path);
    }

    if let Some(ref act) = guard.active {
        RecorderStatus {
            is_recording: true,
            elapsed_secs: act.started_at.elapsed().as_secs(),
            last_file: Some(act.output_path.clone()),
            output_dir: dir_str,
        }
    } else {
        RecorderStatus {
            is_recording: false,
            elapsed_secs: 0,
            last_file: guard.last_file.clone(),
            output_dir: dir_str,
        }
    }
}

pub fn fmt_duration(secs: u64) -> String {
    format!("{:02}:{:02}", secs / 60, secs % 60)
}

fn get_primary_monitor_region() -> RecordRegion {
    if let Ok(out) = Command::new("xrandr").arg("--query").output() {
        let text = String::from_utf8_lossy(&out.stdout);
        let mut fallback: Option<RecordRegion> = None;
        for line in text.lines() {
            if !line.contains(" connected") {
                continue;
            }
            let is_primary = line.contains(" primary ");
            for tok in line.split_whitespace() {
                if let Some(plus1) = tok.find('+') {
                    let res = &tok[..plus1];
                    if let Some(xi) = res.find('x') {
                        let w = res[..xi].parse::<i32>().ok();
                        let h = res[xi + 1..].parse::<i32>().ok();
                        let rest = &tok[plus1 + 1..];
                        if let Some(plus2) = rest.find('+') {
                            let x = rest[..plus2].parse::<i32>().ok();
                            let y = rest[plus2 + 1..].parse::<i32>().ok();
                            if let (Some(w), Some(h), Some(x), Some(y)) = (w, h, x, y) {
                                let reg = RecordRegion { width: w, height: h, x, y };
                                if is_primary {
                                    return reg;
                                }
                                if fallback.is_none() {
                                    fallback = Some(reg);
                                }
                            }
                        }
                    }
                }
            }
        }
        if let Some(reg) = fallback {
            return reg;
        }
    }
    RecordRegion {
        width: 1920,
        height: 1080,
        x: 0,
        y: 0,
    }
}

/// Let user drag-select a screen rectangle with `slop`
pub fn select_region_with_slop() -> Result<RecordRegion, String> {
    let out = Command::new("slop")
        .args(["-f", "%w %h %x %y", "-b", "2", "-c", "0.22,0.74,0.97,0.85"])
        .output()
        .map_err(|e| format!("slop tidak tersedia: {}", e))?;

    if !out.status.success() {
        return Err("Pemilihan area rekam dibatalkan".into());
    }
    let s = String::from_utf8_lossy(&out.stdout);
    let parts: Vec<i32> = s
        .split_whitespace()
        .filter_map(|p| p.parse::<i32>().ok())
        .collect();
    if parts.len() != 4 || parts[0] < 32 || parts[1] < 32 {
        return Err("Area terlalu kecil atau dibatalkan".into());
    }
    Ok(RecordRegion {
        width: parts[0],
        height: parts[1],
        x: parts[2],
        y: parts[3],
    })
}

fn get_default_pulse_monitor() -> Option<String> {
    let out = Command::new("pactl").arg("get-default-sink").output().ok()?;
    if !out.status.success() {
        return None;
    }
    let sink = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if sink.is_empty() {
        None
    } else {
        Some(format!("{}.monitor", sink))
    }
}

fn get_default_pulse_mic() -> Option<String> {
    let out = Command::new("pactl").arg("get-default-source").output().ok()?;
    if !out.status.success() {
        return None;
    }
    let src = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if src.is_empty() {
        None
    } else {
        Some(src)
    }
}

pub fn start_recording(
    region_opt: Option<RecordRegion>,
    audio: RecordAudioMode,
    fps: u32,
) -> Result<String, String> {
    {
        let mut guard = state_lock()
            .lock()
            .map_err(|_| "Gagal mengakses status perekam".to_string())?;
        if let Some(ref mut act) = guard.active {
            if act.child.try_wait().ok().flatten().is_none() {
                return Err("Rekaman layar sedang berjalan!".into());
            }
            guard.active = None;
        }
    }

    let mut reg = region_opt.unwrap_or_else(get_primary_monitor_region);
    // H.264 yuv420p requires even width & height
    reg.width = (reg.width & !1).max(64);
    reg.height = (reg.height & !1).max(64);

    let dir = recordings_dir();
    let ts = chrono::Local::now().format("%Y%m%d-%H%M%S");
    let out_path = dir.join(format!("arch-rec-{}.mp4", ts));
    let out_str = out_path.to_string_lossy().to_string();

    let display = std::env::var("DISPLAY").unwrap_or_else(|_| ":0".into());
    let video_size = format!("{}x{}", reg.width, reg.height);
    let grab_input = format!("{}+{},{}", display, reg.x, reg.y);

    let mut args: Vec<String> = vec![
        "-y".into(),
        "-hide_banner".into(),
        "-loglevel".into(),
        "error".into(),
        "-f".into(),
        "x11grab".into(),
        "-framerate".into(),
        fps.to_string(),
        "-video_size".into(),
        video_size,
        "-i".into(),
        grab_input,
    ];

    let mut audio_inputs = 0u8;
    match audio {
        RecordAudioMode::None => {}
        RecordAudioMode::System => {
            if let Some(mon) = get_default_pulse_monitor() {
                args.extend(["-f".into(), "pulse".into(), "-i".into(), mon]);
                audio_inputs = 1;
            }
        }
        RecordAudioMode::Mic => {
            if let Some(mic) = get_default_pulse_mic() {
                args.extend(["-f".into(), "pulse".into(), "-i".into(), mic]);
                audio_inputs = 1;
            }
        }
        RecordAudioMode::Both => {
            if let Some(mon) = get_default_pulse_monitor() {
                args.extend(["-f".into(), "pulse".into(), "-i".into(), mon]);
                audio_inputs += 1;
            }
            if let Some(mic) = get_default_pulse_mic() {
                args.extend(["-f".into(), "pulse".into(), "-i".into(), mic]);
                audio_inputs += 1;
            }
        }
    }

    if audio_inputs == 2 {
        args.extend([
            "-filter_complex".into(),
            "[1:a][2:a]amix=inputs=2:duration=longest[aout]".into(),
            "-map".into(),
            "0:v".into(),
            "-map".into(),
            "[aout]".into(),
        ]);
    }

    args.extend([
        "-c:v".into(),
        "libx264".into(),
        "-preset".into(),
        "ultrafast".into(),
        "-crf".into(),
        "23".into(),
        "-pix_fmt".into(),
        "yuv420p".into(),
    ]);

    if audio_inputs > 0 {
        args.extend(["-c:a".into(), "aac".into(), "-b:a".into(), "128k".into()]);
    }

    args.extend(["-movflags".into(), "+faststart".into(), out_str.clone()]);

    let mut child = Command::new("ffmpeg")
        .args(&args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Gagal menjalankan ffmpeg: {}", e))?;

    // Verify ffmpeg stays alive (catches any immediate input/audio/display errors cleanly)
    std::thread::sleep(std::time::Duration::from_millis(280));
    if let Ok(Some(status)) = child.try_wait() {
        let mut err_msg = String::new();
        if let Some(mut se) = child.stderr.take() {
            use std::io::Read;
            let _ = se.read_to_string(&mut err_msg);
        }
        let first_line = err_msg
            .lines()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("ffmpeg berhenti tiba-tiba")
            .trim()
            .to_string();
        return Err(format!("Gagal rekam ({}): {}", status, first_line));
    }

    {
        let mut guard = state_lock()
            .lock()
            .map_err(|_| "Gagal menyimpan proses perekam".to_string())?;
        guard.active = Some(ActiveRecorder {
            child,
            started_at: Instant::now(),
            output_path: out_str.clone(),
        });
    }

    Ok(out_str)
}

/// Gracefully finalize MP4 recording by sending 'q' to ffmpeg stdin so moov atom is written cleanly
pub fn stop_recording() -> Result<String, String> {
    let mut act = {
        let mut guard = state_lock()
            .lock()
            .map_err(|_| "Gagal mengakses status perekam".to_string())?;
        match guard.active.take() {
            Some(a) => a,
            None => return Err("Tidak ada rekaman yang sedang berjalan".into()),
        }
    };

    if let Some(mut stdin) = act.child.stdin.take() {
        let _ = stdin.write_all(b"q\n");
        let _ = stdin.flush();
    }

    // Wait up to 4 seconds for clean MP4 finalization
    let wait_start = Instant::now();
    loop {
        if let Ok(Some(_)) = act.child.try_wait() {
            break;
        }
        if wait_start.elapsed().as_secs() >= 4 {
            let _ = act.child.kill();
            let _ = act.child.wait();
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(80));
    }

    if let Ok(mut guard) = state_lock().lock() {
        guard.last_file = Some(act.output_path.clone());
    }

    let short_full = short_display_path(&act.output_path);

    window_ops::send_desktop_notification(
        "Rekaman Layar Tersimpan",
        &format!("Disimpan di {}", short_full),
        Some("video-x-generic"),
    );

    Ok(act.output_path)
}

pub fn open_recordings_folder() {
    let dir = recordings_dir();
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

pub fn open_last_recording() {
    let path_opt = get_status().last_file;
    if let Some(p) = path_opt {
        std::thread::spawn(move || {
            let _ = Command::new("xdg-open")
                .arg(&p)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
        });
    }
}
