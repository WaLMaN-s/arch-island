use crate::services::mpris::{self, MediaState};

#[tauri::command]
pub async fn get_media_state() -> Option<MediaState> {
    tokio::task::spawn_blocking(mpris::get_media_state)
        .await
        .ok()
        .flatten()
}

#[tauri::command]
pub fn media_play_pause() -> Result<(), String> {
    mpris::play_pause()
}

#[tauri::command]
pub fn media_next() -> Result<(), String> {
    mpris::next()
}

#[tauri::command]
pub fn media_previous() -> Result<(), String> {
    mpris::previous()
}

#[tauri::command]
pub fn media_seek(offset_sec: f64) -> Result<(), String> {
    mpris::seek(offset_sec)
}

#[tauri::command]
pub async fn open_spotify_lyrics(player: Option<String>) -> Result<(), String> {
    let target_player = player
        .filter(|p| !p.trim().is_empty())
        .or_else(|| {
            std::process::Command::new("playerctl")
                .args(["metadata", "--format", "{{playerName}}"])
                .output()
                .ok()
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                .filter(|s| !s.is_empty())
        })
        .unwrap_or_else(|| "spotify".to_string());

    let p_lower = target_player.to_lowercase();

    let class_regex = if p_lower.contains("firefox") {
        "(?i)firefox|navigator".to_string()
    } else if p_lower.contains("chrom") {
        "(?i)chromium|google-chrome|chrome".to_string()
    } else if p_lower.contains("brave") {
        "(?i)brave".to_string()
    } else if p_lower.contains("zen") {
        "(?i)zen".to_string()
    } else if p_lower.contains("mpv") {
        "(?i)mpv".to_string()
    } else if p_lower.contains("vlc") {
        "(?i)vlc".to_string()
    } else if p_lower.contains("spotify") {
        "(?i)spotify".to_string()
    } else {
        format!("(?i){}", target_player)
    };

    // 1. Focus matching player window in i3wm
    let res = std::process::Command::new("i3-msg")
        .arg(format!("[class=\"{}\"] focus", class_regex))
        .output();

    let focused = match res {
        Ok(out) => String::from_utf8_lossy(&out.stdout).contains("\"success\":true"),
        Err(_) => false,
    };

    if !focused {
        // Fallback: try xdotool by class name
        let _ = std::process::Command::new("xdotool")
            .args(["search", "--class", &target_player, "windowactivate"])
            .spawn();

        // Only launch Spotify flatpak if the target player is actually Spotify and not running
        if p_lower.contains("spotify") {
            let check_running = std::process::Command::new("pgrep")
                .arg("-i")
                .arg("spotify")
                .output();

            let is_running = check_running.map(|o| o.status.success()).unwrap_or(false);
            if !is_running {
                let _ = std::process::Command::new("flatpak")
                    .args(["run", "com.spotify.Client"])
                    .spawn();
            }
        }
    }

    Ok(())
}
