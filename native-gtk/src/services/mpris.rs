use serde::{Deserialize, Serialize};
use std::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaState {
    pub player: String,
    pub status: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub art_url: String,
    pub url: String,
    pub position_sec: f64,
    pub duration_sec: f64,
}

pub fn get_media_state() -> Option<MediaState> {
    // Query all MPRIS metadata in a single playerctl invocation to avoid spawning 8 processes
    let output = Command::new("playerctl")
        .args([
            "metadata",
            "--format",
            "{{status}}|||{{playerName}}|||{{title}}|||{{artist}}|||{{album}}|||{{mpris:artUrl}}|||{{position}}|||{{mpris:length}}|||{{xesam:url}}",
        ])
        .output()
        .ok()?;

    if !output.status.success() {
        return None;
    }

    let raw = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if raw.is_empty() {
        return None;
    }

    let parts: Vec<&str> = raw.splitn(9, "|||").collect();
    if parts.len() < 9 {
        return None;
    }

    let status_str = parts[0].trim().to_string();
    if status_str.is_empty() {
        return None;
    }

    let player = if parts[1].trim().is_empty() {
        "Unknown".to_string()
    } else {
        parts[1].trim().to_string()
    };

    let mut title = clean_meta(parts[2]);
    let mut artist = clean_meta(parts[3]);
    let album = clean_meta(parts[4]);
    let raw_art_url = parts[5].trim().to_string();
    let position_sec: f64 = parts[6]
        .trim()
        .parse::<f64>()
        .map(|micro| micro / 1_000_000.0)
        .unwrap_or(0.0);
    let duration_sec: f64 = parts[7]
        .trim()
        .parse::<f64>()
        .map(|micro| micro / 1_000_000.0)
        .unwrap_or(0.0);
    let url = parts[8].trim().to_string();

    if title.is_empty() && !url.is_empty() {
        if let Some(filename) = url.split('/').last() {
            let decoded = percent_decode(filename);
            title = clean_meta(&decoded);
        }
    }

    let extensions = [".mp3", ".flac", ".wav", ".m4a", ".aac", ".ogg", ".opus", ".wma"];
    for ext in extensions {
        if title.to_lowercase().ends_with(ext) {
            title = title[..title.len() - ext.len()].trim().to_string();
        }
    }

    if title.is_empty() {
        return None;
    }

    // Clean YouTube channel suffixes like " - Topic"
    if artist.ends_with(" - Topic") {
        artist = artist.trim_end_matches(" - Topic").trim().to_string();
    }

    // If title has "Artist - Song", split them when artist is empty or from YouTube/browser
    if title.contains(" - ") {
        let split_parts: Vec<&str> = title.splitn(2, " - ").collect();
        if split_parts.len() == 2 && !split_parts[0].trim().is_empty() && !split_parts[1].trim().is_empty() {
            let left = split_parts[0].trim();
            let right = split_parts[1].trim();
            let is_youtube = url.contains("youtube.com") || url.contains("youtu.be");
            let artist_matches_left = !artist.is_empty()
                && (left.eq_ignore_ascii_case(&artist)
                    || left.to_lowercase().contains(&artist.to_lowercase())
                    || artist.to_lowercase().contains(&left.to_lowercase()));

            if artist.is_empty() || is_youtube || artist_matches_left {
                artist = left.to_string();
                title = right.to_string();
            }
        }
    }

    if artist.is_empty() {
        artist = "USB / Local Audio".to_string();
    }

    let art_url = resolve_art_url(&raw_art_url);

    Some(MediaState {
        player,
        status: status_str,
        title,
        artist,
        album,
        art_url,
        url,
        position_sec,
        duration_sec,
    })
}

fn resolve_art_url(raw_url: &str) -> String {
    if let Some(file_path) = raw_url.strip_prefix("file://") {
        let decoded_path = percent_decode(file_path);
        if let Ok(bytes) = std::fs::read(&decoded_path) {
            let mime = if decoded_path.ends_with(".png") {
                "image/png"
            } else if decoded_path.ends_with(".webp") {
                "image/webp"
            } else {
                "image/jpeg"
            };
            return format!("data:{};base64,{}", mime, base64_encode(&bytes));
        }
    }
    raw_url.to_string()
}

fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((input.len() + 2) / 3 * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;

        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

pub fn play_pause() -> Result<(), String> {
    Command::new("playerctl")
        .arg("play-pause")
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn next() -> Result<(), String> {
    Command::new("playerctl")
        .arg("next")
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn previous() -> Result<(), String> {
    Command::new("playerctl")
        .arg("previous")
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn get_position_sec() -> Option<f64> {
    let output = Command::new("playerctl")
        .arg("position")
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let raw = String::from_utf8_lossy(&output.stdout);
    raw.trim().parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.0)
}

pub fn seek(target_sec: f64) -> Result<(), String> {
    let arg = format!("{:.2}", target_sec.max(0.0));
    Command::new("playerctl")
        .args(["position", &arg])
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn percent_decode(input: &str) -> String {
    let mut result = String::new();
    let bytes = input.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(byte) = u8::from_str_radix(&input[i + 1..i + 3], 16) {
                result.push(byte as char);
                i += 3;
                continue;
            }
        } else if bytes[i] == b'+' {
            result.push(' ');
            i += 1;
            continue;
        }
        result.push(bytes[i] as char);
        i += 1;
    }
    result
}

fn clean_meta(s: &str) -> String {
    s.replace("&apos;", "'")
        .replace("&#39;", "'")
        .replace("&quot;", "\"")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .trim()
        .to_string()
}
