use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};

#[derive(Debug, Clone)]
pub struct WifiCredentials {
    pub ssid: String,
    pub security: String,
    pub password: String,
    pub qr_payload: String,
}

#[derive(Debug, Clone)]
pub struct ParsedQrWifi {
    pub ssid: String,
    pub password: Option<String>,
    pub security: String,
    pub hidden: bool,
}

#[derive(Debug, Clone)]
pub enum QrScanResult {
    Wifi(ParsedQrWifi),
    Text(String),
}

pub enum WebcamMsg {
    Frame { width: usize, height: usize, rgb: Vec<u8> },
    Decoded(QrScanResult),
    Error(String),
}

fn escape_wifi_qr(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' | ';' | ',' | ':' | '"' => {
                out.push('\\');
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    out
}

/// Fetch active Wi-Fi credentials via `nmcli device wifi show-password` (no root needed on NetworkManager!)
pub fn get_active_wifi_credentials() -> Result<WifiCredentials, String> {
    let out = Command::new("nmcli")
        .args(["device", "wifi", "show-password"])
        .output()
        .map_err(|e| format!("Gagal menjalankan nmcli: {}", e))?;

    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if err.is_empty() {
            "Tidak ada Wi-Fi yang sedang terhubung".into()
        } else {
            err
        });
    }

    let text = String::from_utf8_lossy(&out.stdout);
    let mut ssid = String::new();
    let mut security = String::new();
    let mut password = String::new();

    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("SSID:") {
            ssid = rest.trim().to_string();
        } else if let Some(rest) = trimmed.strip_prefix("Security:") {
            security = rest.trim().to_string();
        } else if let Some(rest) = trimmed.strip_prefix("Password:") {
            password = rest.trim().to_string();
        }
    }

    if ssid.is_empty() {
        return Err("SSID Wi-Fi aktif tidak ditemukan".into());
    }

    let qr_sec = if security.is_empty()
        || security.eq_ignore_ascii_case("none")
        || security == "--"
        || password.is_empty()
    {
        "nopass"
    } else if security.to_uppercase().contains("WEP") {
        "WEP"
    } else {
        "WPA"
    };

    let qr_payload = if qr_sec == "nopass" {
        format!("WIFI:T:nopass;S:{};;", escape_wifi_qr(&ssid))
    } else {
        format!(
            "WIFI:T:{};S:{};P:{};;",
            qr_sec,
            escape_wifi_qr(&ssid),
            escape_wifi_qr(&password)
        )
    };

    Ok(WifiCredentials {
        ssid,
        security: if security.is_empty() {
            qr_sec.to_string()
        } else {
            security
        },
        password,
        qr_payload,
    })
}

/// Render crisp QR code PNG bytes via `qrencode`
pub fn generate_qr_png(payload: &str) -> Result<Vec<u8>, String> {
    let mut child = Command::new("qrencode")
        .args(["-t", "PNG", "-s", "8", "-m", "2", "-l", "M", "-o", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("qrencode tidak tersedia: {}", e))?;

    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(payload.as_bytes())
            .map_err(|e| format!("Gagal mengirim data ke qrencode: {}", e))?;
    }

    let out = child
        .wait_with_output()
        .map_err(|e| format!("qrencode error: {}", e))?;

    if !out.status.success() || out.stdout.is_empty() {
        return Err(format!(
            "Gagal membuat gambar QR: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }

    Ok(out.stdout)
}

/// Parse ZXing-style `WIFI:T:WPA;S:MyNet;P:MyPass;H:false;;` QR payload
pub fn parse_qr_payload(raw: &str) -> QrScanResult {
    let trimmed = raw.trim();
    let upper_prefix = trimmed.get(0..5).map(|s| s.to_ascii_uppercase());
    if upper_prefix.as_deref() != Some("WIFI:") {
        return QrScanResult::Text(trimmed.to_string());
    }

    let body = &trimmed[5..];
    let mut fields: Vec<(String, String)> = Vec::new();
    let mut cur_key = String::new();
    let mut cur_val = String::new();
    let mut in_val = false;
    let mut escaped = false;

    for ch in body.chars() {
        if escaped {
            if in_val {
                cur_val.push(ch);
            } else {
                cur_key.push(ch);
            }
            escaped = false;
            continue;
        }
        match ch {
            '\\' => escaped = true,
            ':' if !in_val => in_val = true,
            ';' => {
                if !cur_key.is_empty() {
                    fields.push((cur_key.to_ascii_uppercase(), cur_val.clone()));
                }
                cur_key.clear();
                cur_val.clear();
                in_val = false;
            }
            _ => {
                if in_val {
                    cur_val.push(ch);
                } else {
                    cur_key.push(ch);
                }
            }
        }
    }
    if !cur_key.is_empty() {
        fields.push((cur_key.to_ascii_uppercase(), cur_val));
    }

    let mut ssid = String::new();
    let mut password: Option<String> = None;
    let mut security = "WPA".to_string();
    let mut hidden = false;

    for (k, v) in fields {
        match k.as_str() {
            "S" => ssid = v,
            "P" => {
                if !v.is_empty() {
                    password = Some(v);
                }
            }
            "T" => {
                if !v.is_empty() {
                    security = v;
                }
            }
            "H" => {
                hidden = v.eq_ignore_ascii_case("true") || v == "1";
            }
            _ => {}
        }
    }

    if ssid.is_empty() {
        QrScanResult::Text(trimmed.to_string())
    } else {
        QrScanResult::Wifi(ParsedQrWifi {
            ssid,
            password,
            security,
            hidden,
        })
    }
}

/// Decode first QR code found in an 8-bit grayscale buffer
pub fn decode_qr_from_gray(width: usize, height: usize, gray: &[u8]) -> Option<String> {
    if width == 0 || height == 0 || gray.len() < width * height {
        return None;
    }
    let mut img = rqrr::PreparedImage::prepare_from_greyscale(width, height, |x, y| {
        gray[y * width + x]
    });
    let grids = img.detect_grids();
    for grid in grids {
        if let Ok((_meta, content)) = grid.decode() {
            let trimmed = content.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

pub fn decode_qr_from_rgb24(width: usize, height: usize, rgb: &[u8]) -> Option<String> {
    if rgb.len() < width * height * 3 {
        return None;
    }
    let mut gray = vec![0u8; width * height];
    for i in 0..(width * height) {
        let r = rgb[i * 3] as u32;
        let g = rgb[i * 3 + 1] as u32;
        let b = rgb[i * 3 + 2] as u32;
        gray[i] = ((77 * r + 150 * g + 29 * b) >> 8) as u8;
    }
    decode_qr_from_gray(width, height, &gray)
}

/// Decode QR from Cairo ARGB32 (little-endian BGRA) bytes
pub fn decode_qr_from_argb32(
    width: usize,
    height: usize,
    argb: &[u8],
    stride: usize,
) -> Option<String> {
    if width == 0 || height == 0 || argb.len() < stride * height {
        return None;
    }
    let mut gray = vec![0u8; width * height];
    for y in 0..height {
        let row = &argb[y * stride..y * stride + width * 4];
        for x in 0..width {
            let b = row[x * 4] as u32;
            let g = row[x * 4 + 1] as u32;
            let r = row[x * 4 + 2] as u32;
            gray[y * width + x] = ((77 * r + 150 * g + 29 * b) >> 8) as u8;
        }
    }
    decode_qr_from_gray(width, height, &gray)
}

pub fn copy_to_clipboard(text: &str) {
    let text_owned = text.to_string();
    std::thread::spawn(move || {
        if let Ok(mut child) = Command::new("xclip")
            .args(["-selection", "clipboard"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(text_owned.as_bytes());
            }
            let _ = child.wait();
        }
    });
}

/// Capture user-selected screen region as PNG bytes using `maim -s`
pub fn capture_screen_region_png() -> Result<Vec<u8>, String> {
    let out = Command::new("maim")
        .args(["-s", "--hidecursor", "--format=png"])
        .output()
        .map_err(|e| format!("maim tidak tersedia: {}", e))?;

    if !out.status.success() || out.stdout.is_empty() {
        return Err("Pemilihan area layar dibatalkan".into());
    }
    Ok(out.stdout)
}

fn find_webcam_device() -> Option<String> {
    for idx in 0..=4 {
        let dev = format!("/dev/video{}", idx);
        if Path::new(&dev).exists() {
            return Some(dev);
        }
    }
    None
}

/// Start live webcam QR scanner using `ffmpeg` (v4l2 -> 320x240 rgb24) + `rqrr`.
/// Dropping or setting `stop_flag = true` immediately terminates ffmpeg and shuts off webcam LED.
pub fn start_webcam_scanner(stop_flag: Arc<AtomicBool>) -> mpsc::Receiver<WebcamMsg> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let Some(dev) = find_webcam_device() else {
            let _ = tx.send(WebcamMsg::Error("Kamera (/dev/video*) tidak ditemukan".into()));
            return;
        };

        const W: usize = 320;
        const H: usize = 240;
        const FRAME_BYTES: usize = W * H * 3;

        let mut child = match Command::new("ffmpeg")
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-f",
                "v4l2",
                "-video_size",
                "320x240",
                "-framerate",
                "12",
                "-i",
                &dev,
                "-f",
                "rawvideo",
                "-pix_fmt",
                "rgb24",
                "pipe:1",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
        {
            Ok(c) => c,
            Err(e) => {
                let _ = tx.send(WebcamMsg::Error(format!(
                    "Gagal membuka kamera via ffmpeg: {}",
                    e
                )));
                return;
            }
        };

        let Some(mut stdout) = child.stdout.take() else {
            let _ = child.kill();
            let _ = child.wait();
            let _ = tx.send(WebcamMsg::Error("Gagal membaca stream kamera".into()));
            return;
        };

        let mut frame = vec![0u8; FRAME_BYTES];
        let mut frame_idx: u64 = 0;

        while !stop_flag.load(Ordering::Relaxed) {
            if stdout.read_exact(&mut frame).is_err() {
                if !stop_flag.load(Ordering::Relaxed) {
                    let _ = tx.send(WebcamMsg::Error(format!(
                        "Kamera {} terputus atau sedang dipakai aplikasi lain",
                        dev
                    )));
                }
                break;
            }

            frame_idx += 1;
            // Decode QR every 2 frames (~6 Hz) right on background thread
            if frame_idx % 2 == 0 {
                if let Some(raw) = decode_qr_from_rgb24(W, H, &frame) {
                    let parsed = parse_qr_payload(&raw);
                    let _ = tx.send(WebcamMsg::Frame {
                        width: W,
                        height: H,
                        rgb: frame.clone(),
                    });
                    let _ = tx.send(WebcamMsg::Decoded(parsed));
                    break;
                }
            }

            if tx
                .send(WebcamMsg::Frame {
                    width: W,
                    height: H,
                    rgb: frame.clone(),
                })
                .is_err()
            {
                break;
            }
        }

        let _ = child.kill();
        let _ = child.wait();
    });

    rx
}
