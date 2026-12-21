use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskItem {
    pub id: u64,
    pub text: String,
    pub done: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClassItem {
    pub title: String,
    pub time: String,
    pub room: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AppPrefs {
    pub mac_theme: bool,
    pub lyrics_offset: f64,
    pub tasks: Vec<TaskItem>,
    pub schedule: HashMap<String, Vec<ClassItem>>,
}

pub fn config_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Ok(appdata) = std::env::var("APPDATA") {
            return PathBuf::from(appdata).join("arch-island");
        }
    }
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .unwrap_or_else(|_| ".".to_string());
    PathBuf::from(home).join(".config").join("arch-island")
}

fn prefs_path() -> PathBuf {
    config_dir().join("windows_state.json")
}

pub fn load_prefs() -> AppPrefs {
    let p = prefs_path();
    std::fs::read_to_string(p)
        .ok()
        .and_then(|s| serde_json::from_str::<AppPrefs>(&s).ok())
        .unwrap_or_default()
}

pub fn save_prefs(prefs: &AppPrefs) -> Result<(), String> {
    let p = prefs_path();
    if let Some(parent) = p.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(prefs).map_err(|e| e.to_string())?;
    std::fs::write(p, json).map_err(|e| e.to_string())
}
