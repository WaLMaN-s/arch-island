mod services;
mod ui;

use gtk4::prelude::*;
use gtk4::Application;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::process;

fn check_single_instance() -> bool {
    let lock_path = "/tmp/arch-island.lock";
    if Path::new(lock_path).exists() {
        if let Ok(content) = fs::read_to_string(lock_path) {
            if let Ok(pid) = content.trim().parse::<i32>() {
                let proc_comm = format!("/proc/{}/comm", pid);
                if let Ok(comm) = fs::read_to_string(proc_comm) {
                    if comm.trim() == "arch-island" {
                        eprintln!("arch-island is already running (PID: {}). Exiting.", pid);
                        return false;
                    }
                }
            }
        }
    }

    let my_pid = process::id();
    if let Ok(mut file) = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(lock_path)
    {
        let _ = writeln!(file, "{}", my_pid);
    }
    true
}

fn main() {
    if !check_single_instance() {
        return;
    }

    // Use lightweight Cairo 2D renderer by default on X11 to avoid 80-120MB Mesa/Vulkan GPU overhead
    if std::env::var_os("GSK_RENDERER").is_none() {
        unsafe {
            std::env::set_var("GSK_RENDERER", "cairo");
        }
    }
    if std::env::var_os("GDK_DISABLE").is_none() {
        unsafe {
            std::env::set_var("GDK_DISABLE", "vulkan,gl");
        }
    }
    if std::env::var_os("GDK_BACKEND").is_none() {
        unsafe {
            std::env::set_var("GDK_BACKEND", "x11");
        }
    }

    let app = Application::builder()
        .application_id("com.arch.island")
        .build();

    app.connect_activate(|app| {
        ui::app::build_ui(app);
    });

    app.run();
}
