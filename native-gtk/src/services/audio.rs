use serde::{Deserialize, Serialize};
use std::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VolumeState {
    pub volume: u8,
    pub muted: bool,
}

pub fn get_volume_state() -> VolumeState {
    let mut volume: u8 = 50;
    let mut muted = false;

    // Get volume
    if let Ok(output) = Command::new("pactl")
        .args(["get-sink-volume", "@DEFAULT_SINK@"])
        .output()
    {
        let stdout = String::from_utf8_lossy(&output.stdout);
        // Look for percentage, e.g. "60%"
        if let Some(pos) = stdout.find('%') {
            let before = &stdout[..pos];
            if let Some(space_pos) = before.rfind(|c: char| !c.is_numeric()) {
                let num_str = &before[space_pos + 1..];
                if let Ok(val) = num_str.trim().parse::<u8>() {
                    volume = val;
                }
            }
        }
    }

    // Get mute
    if let Ok(output) = Command::new("pactl")
        .args(["get-sink-mute", "@DEFAULT_SINK@"])
        .output()
    {
        let stdout = String::from_utf8_lossy(&output.stdout).to_lowercase();
        if stdout.contains("yes") {
            muted = true;
        }
    }

    VolumeState { volume, muted }
}

pub fn set_volume(percent: u8) -> Result<(), String> {
    let clamped = percent.min(100);
    Command::new("pactl")
        .args(["set-sink-volume", "@DEFAULT_SINK@", &format!("{}%", clamped)])
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn change_volume(delta: i8) -> Result<(), String> {
    let arg = if delta >= 0 {
        format!("+{}%", delta)
    } else {
        format!("-{}%", delta.abs())
    };
    Command::new("pactl")
        .args(["set-sink-volume", "@DEFAULT_SINK@", &arg])
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn toggle_mute() -> Result<(), String> {
    Command::new("pactl")
        .args(["set-sink-mute", "@DEFAULT_SINK@", "toggle"])
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn get_mic_state() -> VolumeState {
    let mut volume: u8 = 50;
    let mut muted = false;

    if let Ok(output) = Command::new("pactl")
        .args(["get-source-volume", "@DEFAULT_SOURCE@"])
        .output()
    {
        let stdout = String::from_utf8_lossy(&output.stdout);
        if let Some(pos) = stdout.find('%') {
            let before = &stdout[..pos];
            if let Some(space_pos) = before.rfind(|c: char| !c.is_numeric()) {
                let num_str = &before[space_pos + 1..];
                if let Ok(val) = num_str.trim().parse::<u8>() {
                    volume = val;
                }
            }
        }
    }

    if let Ok(output) = Command::new("pactl")
        .args(["get-source-mute", "@DEFAULT_SOURCE@"])
        .output()
    {
        let stdout = String::from_utf8_lossy(&output.stdout).to_lowercase();
        if stdout.contains("yes") {
            muted = true;
        }
    }

    VolumeState { volume, muted }
}

pub fn set_mic_volume(percent: u8) -> Result<(), String> {
    let clamped = percent.min(100);
    Command::new("pactl")
        .args(["set-source-volume", "@DEFAULT_SOURCE@", &format!("{}%", clamped)])
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn toggle_mic_mute() -> Result<(), String> {
    Command::new("pactl")
        .args(["set-source-mute", "@DEFAULT_SOURCE@", "toggle"])
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[derive(Debug, Clone)]
pub struct AudioSink {
    pub name: String,
    pub description: String,
    pub is_default: bool,
}

/// List available PulseAudio/PipeWire audio output sinks with human-friendly descriptions
pub fn get_audio_sinks() -> Vec<AudioSink> {
    let default_sink = Command::new("pactl")
        .arg("get-default-sink")
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();

    let Ok(out) = Command::new("pactl").args(["list", "sinks"]).output() else {
        return Vec::new();
    };
    let text = String::from_utf8_lossy(&out.stdout);
    let mut sinks = Vec::new();
    let mut cur_name: Option<String> = None;
    let mut cur_desc: Option<String> = None;

    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("Sink #") {
            if let Some(name) = cur_name.take() {
                let desc = cur_desc.take().unwrap_or_else(|| name.clone());
                let is_default = name == default_sink;
                sinks.push(AudioSink {
                    name,
                    description: desc,
                    is_default,
                });
            }
            cur_desc = None;
        } else if let Some(rest) = trimmed.strip_prefix("Name:") {
            cur_name = Some(rest.trim().to_string());
        } else if let Some(rest) = trimmed.strip_prefix("Description:") {
            cur_desc = Some(rest.trim().to_string());
        }
    }
    if let Some(name) = cur_name {
        let desc = cur_desc.unwrap_or_else(|| name.clone());
        let is_default = name == default_sink;
        sinks.push(AudioSink {
            name,
            description: desc,
            is_default,
        });
    }
    sinks
}

/// Switch default audio output sink AND move currently playing audio streams to it immediately
pub fn set_default_sink(sink_name: &str) -> Result<(), String> {
    let out = Command::new("pactl")
        .args(["set-default-sink", sink_name])
        .output()
        .map_err(|e| format!("Gagal ganti output audio: {}", e))?;

    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }

    // Move all currently playing sink-inputs immediately so Spotify/Firefox switches right away
    if let Ok(inputs) = Command::new("pactl")
        .args(["list", "short", "sink-inputs"])
        .output()
    {
        let s = String::from_utf8_lossy(&inputs.stdout);
        for line in s.lines() {
            if let Some(idx) = line.split_whitespace().next() {
                let _ = Command::new("pactl")
                    .args(["move-sink-input", idx, sink_name])
                    .output();
            }
        }
    }

    Ok(())
}
