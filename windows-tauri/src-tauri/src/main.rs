#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod services;

use services::{lyrics, storage, win_sys};
use tauri::{AppHandle, LogicalSize, Manager, PhysicalPosition};

fn install_panic_logger() {
    std::panic::set_hook(Box::new(|info| {
        let dir = storage::config_dir();
        let _ = std::fs::create_dir_all(&dir);
        let msg = format!("{}\n", info);
        let _ = std::fs::write(dir.join("crash.log"), msg);
    }));
}

fn center_top(app: &AppHandle, logical_w: f64, logical_h: f64) {
    let Some(win) = app.get_webview_window("main") else {
        return;
    };
    let _ = win.set_size(LogicalSize::new(logical_w, logical_h));
    if let Ok(Some(mon)) = win.current_monitor() {
        let scale = mon.scale_factor();
        let mon_pos = mon.position();
        let mon_size = mon.size();
        let phys_w = (logical_w * scale).round() as i32;
        let x = mon_pos.x + ((mon_size.width as i32 - phys_w) / 2).max(0);
        let _ = win.set_position(PhysicalPosition::new(x, mon_pos.y));
    }
    if logical_h > 100.0 {
        let _ = win.set_focus();
    }
}

#[tauri::command]
fn set_window_mode(app: AppHandle, width: f64, height: f64) {
    center_top(&app, width, height);
}

#[tauri::command]
fn get_screen_size(app: AppHandle) -> (f64, f64) {
    if let Some(win) = app.get_webview_window("main") {
        if let Ok(Some(mon)) = win.current_monitor() {
            let scale = mon.scale_factor();
            let sz = mon.size();
            return (sz.width as f64 / scale, sz.height as f64 / scale);
        }
    }
    (1920.0, 1080.0)
}

#[tauri::command]
fn get_sys_snapshot() -> win_sys::SysSnapshot {
    // Instant cached read — updated on background thread every 3.5s
    win_sys::get_sys_snapshot()
}

#[tauri::command]
fn get_media() -> Option<win_sys::MediaSnapshot> {
    // Instant cached read — updated on background thread every 3s
    win_sys::get_media()
}

#[tauri::command]
async fn media_action(action: String) {
    let _ = tauri::async_runtime::spawn_blocking(move || {
        win_sys::media_action(&action);
    })
    .await;
}

#[tauri::command]
async fn set_caffeine(enabled: bool) {
    let _ = tauri::async_runtime::spawn_blocking(move || {
        win_sys::set_caffeine(enabled);
    })
    .await;
}

#[tauri::command]
async fn power_action(action: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || win_sys::power_action(&action))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn open_settings(page: String) {
    let _ = tauri::async_runtime::spawn_blocking(move || {
        win_sys::open_settings(&page);
    })
    .await;
}

#[tauri::command]
async fn get_autostart() -> bool {
    tauri::async_runtime::spawn_blocking(win_sys::get_autostart)
        .await
        .unwrap_or(false)
}

#[tauri::command]
async fn set_autostart(enabled: bool) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || win_sys::set_autostart(enabled))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn fetch_lyrics(
    title: String,
    artist: String,
    duration_sec: f64,
) -> Option<lyrics::LyricsResult> {
    tauri::async_runtime::spawn_blocking(move || {
        lyrics::fetch_lyrics(&title, &artist, duration_sec)
    })
    .await
    .ok()
    .flatten()
}

#[tauri::command]
async fn get_clipboard_text() -> Option<String> {
    tauri::async_runtime::spawn_blocking(win_sys::get_clipboard_text)
        .await
        .ok()
        .flatten()
}

#[tauri::command]
async fn set_clipboard_text(text: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || win_sys::set_clipboard_text(&text))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn load_prefs() -> storage::AppPrefs {
    tauri::async_runtime::spawn_blocking(storage::load_prefs)
        .await
        .unwrap_or_default()
}

#[tauri::command]
async fn save_prefs(prefs: storage::AppPrefs) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || storage::save_prefs(&prefs))
        .await
        .map_err(|e| e.to_string())?
}

fn main() {
    install_panic_logger();
    tauri::Builder::default()
        .setup(|app| {
            win_sys::start_background_pollers();
            center_top(app.handle(), 320.0, 58.0);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            set_window_mode,
            get_screen_size,
            get_sys_snapshot,
            get_media,
            media_action,
            set_caffeine,
            power_action,
            open_settings,
            get_autostart,
            set_autostart,
            fetch_lyrics,
            get_clipboard_text,
            set_clipboard_text,
            load_prefs,
            save_prefs
        ])
        .run(tauri::generate_context!())
        .expect("error while running Arch Island for Windows");
}
