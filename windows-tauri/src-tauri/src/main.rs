#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod services;

use services::{lyrics, storage, win_sys};
use tauri::{AppHandle, LogicalSize, Manager, PhysicalPosition};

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
    win_sys::get_sys_snapshot()
}

#[tauri::command]
fn get_media() -> Option<win_sys::MediaSnapshot> {
    win_sys::get_media()
}

#[tauri::command]
fn media_action(action: String) {
    win_sys::media_action(&action);
}

#[tauri::command]
fn set_caffeine(enabled: bool) {
    win_sys::set_caffeine(enabled);
}

#[tauri::command]
fn power_action(action: String) -> Result<(), String> {
    win_sys::power_action(&action)
}

#[tauri::command]
fn open_settings(page: String) {
    win_sys::open_settings(&page);
}

#[tauri::command]
fn get_autostart() -> bool {
    win_sys::get_autostart()
}

#[tauri::command]
fn set_autostart(enabled: bool) -> Result<(), String> {
    win_sys::set_autostart(enabled)
}

#[tauri::command]
fn fetch_lyrics(title: String, artist: String, duration_sec: f64) -> Option<lyrics::LyricsResult> {
    lyrics::fetch_lyrics(&title, &artist, duration_sec)
}

#[tauri::command]
fn get_clipboard_text() -> Option<String> {
    win_sys::get_clipboard_text()
}

#[tauri::command]
fn set_clipboard_text(text: String) -> Result<(), String> {
    win_sys::set_clipboard_text(&text)
}

#[tauri::command]
fn load_prefs() -> storage::AppPrefs {
    storage::load_prefs()
}

#[tauri::command]
fn save_prefs(prefs: storage::AppPrefs) -> Result<(), String> {
    storage::save_prefs(&prefs)
}

fn main() {
    tauri::Builder::default()
        .setup(|app| {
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
