use crate::services::window_ops;
use chrono::{Datelike, Local, Timelike};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TodoItem {
    pub id: String,
    pub text: String,
    pub completed: bool,
    pub created_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CollegeClass {
    pub id: String,
    pub day: String, // Senin..Sabtu
    pub title: String,
    pub time: String,
    pub jam_ke: String,
    pub room: String,
    pub lecturer: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct ReminderMeta {
    last_task_notif_epoch: u64,
    last_schedule_notif_date: String,
}

pub const DAYS: [&str; 6] = ["Senin", "Selasa", "Rabu", "Kamis", "Jumat", "Sabtu"];

pub fn default_schedule() -> Vec<CollegeClass> {
    vec![
        CollegeClass {
            id: "1".into(),
            day: "Senin".into(),
            title: "Praktikum Robotika Cerdas".into(),
            time: "07:30 - 09:30".into(),
            jam_ke: "1\\2".into(),
            room: "link".into(),
            lecturer: "TIM DOSEN".into(),
        },
        CollegeClass {
            id: "2".into(),
            day: "Selasa".into(),
            title: "Pengelolaan Proyek Sistem Informasi".into(),
            time: "08:30 - 12:30".into(),
            jam_ke: "2/3/4/5".into(),
            room: "G421".into(),
            lecturer: "WIDYA SILFIANTI".into(),
        },
        CollegeClass {
            id: "3".into(),
            day: "Selasa".into(),
            title: "Sistem Penunjang Keputusan *".into(),
            time: "13:30 - 15:30".into(),
            jam_ke: "7\\8".into(),
            room: "G342".into(),
            lecturer: "JALINAS/IRFAN".into(),
        },
        CollegeClass {
            id: "4".into(),
            day: "Rabu".into(),
            title: "Business Intelligence".into(),
            time: "09:30 - 11:30".into(),
            jam_ke: "3\\4".into(),
            room: "G143".into(),
            lecturer: "HAMUNGKASI".into(),
        },
        CollegeClass {
            id: "5".into(),
            day: "Rabu".into(),
            title: "Sistem Multimedia".into(),
            time: "11:30 - 13:30".into(),
            jam_ke: "5\\6".into(),
            room: "G143".into(),
            lecturer: "ROBBY CANDRA".into(),
        },
        CollegeClass {
            id: "6".into(),
            day: "Kamis".into(),
            title: "Robotika Cerdas".into(),
            time: "Fleksibel / Async".into(),
            jam_ke: "-".into(),
            room: "UGTV".into(),
            lecturer: "TEAM TEACHING".into(),
        },
        CollegeClass {
            id: "7".into(),
            day: "Sabtu".into(),
            title: "Sistem Terdistribusi".into(),
            time: "07:30 - 09:30".into(),
            jam_ke: "1\\2".into(),
            room: "E246".into(),
            lecturer: "DELTA AGUS WARDIANTO".into(),
        },
        CollegeClass {
            id: "8".into(),
            day: "Sabtu".into(),
            title: "Testing dan Implementasi Sistem *".into(),
            time: "09:30 - 12:30".into(),
            jam_ke: "3\\4\\5".into(),
            room: "E246".into(),
            lecturer: "SYAHRIZAL ANDHIKA".into(),
        },
    ]
}

fn config_dir() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
    let dir = PathBuf::from(home).join(".config").join("arch-island");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn load_todos() -> Vec<TodoItem> {
    let path = config_dir().join("todos.json");
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_todos(todos: &[TodoItem]) {
    let path = config_dir().join("todos.json");
    if let Ok(json) = serde_json::to_string_pretty(todos) {
        let _ = fs::write(path, json);
    }
}

pub fn load_schedule() -> Vec<CollegeClass> {
    let path = config_dir().join("schedule.json");
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(default_schedule)
}

pub fn save_schedule(schedule: &[CollegeClass]) {
    let path = config_dir().join("schedule.json");
    if let Ok(json) = serde_json::to_string_pretty(schedule) {
        let _ = fs::write(path, json);
    }
}

fn load_meta() -> ReminderMeta {
    let path = config_dir().join("reminders_meta.json");
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_meta(meta: &ReminderMeta) {
    let path = config_dir().join("reminders_meta.json");
    if let Ok(json) = serde_json::to_string_pretty(meta) {
        let _ = fs::write(path, json);
    }
}

pub fn today_indo_day() -> &'static str {
    match Local::now().weekday() {
        chrono::Weekday::Mon => "Senin",
        chrono::Weekday::Tue => "Selasa",
        chrono::Weekday::Wed => "Rabu",
        chrono::Weekday::Thu => "Kamis",
        chrono::Weekday::Fri => "Jumat",
        chrono::Weekday::Sat => "Sabtu",
        chrono::Weekday::Sun => "Senin",
    }
}

pub fn tomorrow_indo_day() -> &'static str {
    match Local::now().weekday().succ() {
        chrono::Weekday::Mon => "Senin",
        chrono::Weekday::Tue => "Selasa",
        chrono::Weekday::Wed => "Rabu",
        chrono::Weekday::Thu => "Kamis",
        chrono::Weekday::Fri => "Jumat",
        chrono::Weekday::Sat => "Sabtu",
        chrono::Weekday::Sun => "Minggu",
    }
}

pub fn send_tomorrow_schedule_test_notification(schedule: &[CollegeClass]) {
    let tomorrow = tomorrow_indo_day();
    let list: Vec<&CollegeClass> = schedule.iter().filter(|c| c.day == tomorrow).collect();
    if !list.is_empty() {
        let lines: Vec<String> = list
            .iter()
            .map(|c| format!("• {} ({} @ {})", c.title, c.time, c.room))
            .collect();
        window_ops::send_desktop_notification(
            &format!("🎓 Jadwal Kuliah Besok ({})", tomorrow),
            &format!("Ada {} mata kuliah:\n{}", list.len(), lines.join("\n")),
            Some("appointment-soon"),
        );
    } else {
        window_ops::send_desktop_notification(
            &format!("🎓 Jadwal Kuliah Besok ({})", tomorrow),
            &format!("Besok ({}) tidak ada jadwal kuliah (Libur)! 🎉", tomorrow),
            Some("appointment-soon"),
        );
    }
}

/// Background reminder daemon (runs every 60s): hourly pending tasks + 20:00 H-1 schedule reminder
pub fn start_reminder_monitor() {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(6));
        loop {
            let mut meta = load_meta();
            let now_secs = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);

            // 1. Hourly task reminder
            if now_secs.saturating_sub(meta.last_task_notif_epoch) >= 3600 {
                let todos = load_todos();
                let pending = todos.iter().filter(|t| !t.completed).count();
                if pending > 0 {
                    window_ops::send_desktop_notification(
                        "📌 Pengingat Tugas (Task)",
                        &format!("Ada {} tugas yang belum selesai! Cek tab Tasks di notch.", pending),
                        Some("dialog-information"),
                    );
                    meta.last_task_notif_epoch = now_secs;
                    save_meta(&meta);
                }
            }

            // 2. 20:00 H-1 college schedule reminder
            let now = Local::now();
            let today_str = format!("{}-{}-{}", now.year(), now.month(), now.day());
            if now.hour() >= 20 && meta.last_schedule_notif_date != today_str {
                let schedule = load_schedule();
                let tomorrow = tomorrow_indo_day();
                let tomorrow_classes: Vec<&CollegeClass> =
                    schedule.iter().filter(|c| c.day == tomorrow).collect();
                if !tomorrow_classes.is_empty() {
                    let lines: Vec<String> = tomorrow_classes
                        .iter()
                        .map(|c| format!("• {} ({} @ {})", c.title, c.time, c.room))
                        .collect();
                    window_ops::send_desktop_notification(
                        &format!("🎓 Jadwal Kuliah Besok ({})", tomorrow),
                        &format!("Ada {} mata kuliah:\n{}", tomorrow_classes.len(), lines.join("\n")),
                        Some("appointment-soon"),
                    );
                }
                meta.last_schedule_notif_date = today_str;
                save_meta(&meta);
            }

            std::thread::sleep(Duration::from_secs(60));
        }
    });
}
