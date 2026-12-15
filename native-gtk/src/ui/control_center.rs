use crate::services::{
    audio, brightness, network, notifications::NotificationPayload, system_toggles,
};
use crate::ui::AppData;
use gtk4::prelude::*;
use gtk4::{
    Align, Box as GtkBox, Button, Label, Orientation, PasswordEntry, Scale, ScrolledWindow, Stack,
};
use std::cell::RefCell;
use std::rc::Rc;

pub struct ControlCallbacks {
    pub set_modal_lock: Rc<dyn Fn(bool)>,
    pub on_request_refresh: Rc<dyn Fn()>,
    pub on_open_notif: Rc<dyn Fn(NotificationPayload)>,
    pub on_clear_notifs: Rc<dyn Fn()>,
}

pub struct ControlCenterView {
    pub root: GtkBox,
    clock_lbl: Label,
    date_lbl: Label,
    cpu_lbl: Label,
    ram_lbl: Label,
    bat_lbl: Label,
    wifi_tile: GtkBox,
    wifi_btn: Button,
    wifi_arch_img: gtk4::Image,
    wifi_off_ico: Label,
    wifi_title_lbl: Label,
    wifi_sub_lbl: Label,
    bt_btn: Button,
    bt_sub_lbl: Label,
    air_btn: Button,
    vol_mute_btn: Button,
    vol_scale: Scale,
    vol_val: Label,
    mic_mute_btn: Button,
    mic_scale: Scale,
    mic_val: Label,
    bright_scale: Scale,
    bright_val: Label,
    hw_box: GtkBox,
    notif_hist_box: GtkBox,
    bt_list_box: GtkBox,
    updating_sliders: Rc<RefCell<bool>>,
    on_open_notif: Rc<dyn Fn(NotificationPayload)>,
}

impl ControlCenterView {
    pub fn new(cb: ControlCallbacks) -> Self {
        let root = GtkBox::new(Orientation::Vertical, 0);
        root.set_vexpand(true);

        let stack = Stack::new();
        stack.set_hhomogeneous(false);
        stack.set_vhomogeneous(false);
        stack.set_vexpand(true);
        root.append(&stack);

        let updating_sliders = Rc::new(RefCell::new(false));

        // === MAIN SCROLLABLE CONTROL PAGE ===
        let scroll = ScrolledWindow::new();
        scroll.set_vexpand(true);
        scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);

        let main_col = GtkBox::new(Orientation::Vertical, 6);
        scroll.set_child(Some(&main_col));

        // 1. Clock & System Stats
        let top_row = GtkBox::new(Orientation::Horizontal, 8);
        let time_col = GtkBox::new(Orientation::Vertical, 0);
        time_col.set_hexpand(true);
        let clock_lbl = Label::new(Some("--:--"));
        clock_lbl.add_css_class("big-clock");
        clock_lbl.set_xalign(0.0);
        let date_lbl = Label::new(Some(""));
        date_lbl.add_css_class("sub-label");
        date_lbl.set_xalign(0.0);
        time_col.append(&clock_lbl);
        time_col.append(&date_lbl);

        let stats_box = GtkBox::new(Orientation::Horizontal, 5);
        stats_box.set_valign(Align::Center);
        let cpu_lbl = Label::new(Some("CPU 0%"));
        cpu_lbl.add_css_class("stat-chip");
        cpu_lbl.add_css_class("cpu");
        let ram_lbl = Label::new(Some("RAM 0%"));
        ram_lbl.add_css_class("stat-chip");
        ram_lbl.add_css_class("ram");
        let bat_lbl = Label::new(Some("🔋 --%"));
        bat_lbl.add_css_class("stat-chip");
        bat_lbl.add_css_class("bat");
        stats_box.append(&cpu_lbl);
        stats_box.append(&ram_lbl);
        stats_box.append(&bat_lbl);

        top_row.append(&time_col);
        top_row.append(&stats_box);
        main_col.append(&top_row);

        // 2. Quick Toggles (Wi-Fi, Bluetooth, Airplane)
        let toggles_row = GtkBox::new(Orientation::Horizontal, 6);

        // Wi-Fi tile (shows official Arch Linux logo when connected!)
        let wifi_tile = GtkBox::new(Orientation::Vertical, 3);
        wifi_tile.add_css_class("glass-tile");
        wifi_tile.set_hexpand(true);
        let wifi_hdr = GtkBox::new(Orientation::Horizontal, 4);
        let wifi_btn = Button::new();
        wifi_btn.add_css_class("pill-btn");
        wifi_btn.set_hexpand(true);
        wifi_btn.set_cursor_from_name(Some("pointer"));
        let wifi_btn_content = GtkBox::new(Orientation::Horizontal, 5);
        wifi_btn_content.set_halign(Align::Center);
        let wifi_arch_img = crate::ui::arch_logo_image(14);
        wifi_arch_img.set_visible(false);
        let wifi_off_ico = Label::new(Some("📶"));
        let wifi_title_lbl = Label::new(Some("Wi-Fi"));
        wifi_btn_content.append(&wifi_arch_img);
        wifi_btn_content.append(&wifi_off_ico);
        wifi_btn_content.append(&wifi_title_lbl);
        wifi_btn.set_child(Some(&wifi_btn_content));
        let wifi_list_btn = Button::with_label("▾");
        wifi_list_btn.add_css_class("icon-btn");
        wifi_list_btn.set_cursor_from_name(Some("pointer"));
        wifi_list_btn.set_tooltip_text(Some("Pilih jaringan Wi-Fi"));
        wifi_hdr.append(&wifi_btn);
        wifi_hdr.append(&wifi_list_btn);
        let wifi_sub_lbl = Label::new(Some("Terputus"));
        wifi_sub_lbl.add_css_class("sub-label");
        wifi_sub_lbl.set_xalign(0.0);
        wifi_sub_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        wifi_tile.append(&wifi_hdr);
        wifi_tile.append(&wifi_sub_lbl);

        // Bluetooth tile
        let bt_tile = GtkBox::new(Orientation::Vertical, 3);
        bt_tile.add_css_class("glass-tile");
        bt_tile.set_hexpand(true);
        let bt_hdr = GtkBox::new(Orientation::Horizontal, 4);
        let bt_btn = Button::with_label("🎧 BT");
        bt_btn.add_css_class("pill-btn");
        bt_btn.set_hexpand(true);
        let bt_list_btn = Button::with_label("▾");
        bt_list_btn.add_css_class("icon-btn");
        bt_list_btn.set_tooltip_text(Some("Perangkat Bluetooth"));
        bt_hdr.append(&bt_btn);
        bt_hdr.append(&bt_list_btn);
        let bt_sub_lbl = Label::new(Some("Mati"));
        bt_sub_lbl.add_css_class("sub-label");
        bt_sub_lbl.set_xalign(0.0);
        bt_sub_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        bt_tile.append(&bt_hdr);
        bt_tile.append(&bt_sub_lbl);

        // Airplane tile
        let air_tile = GtkBox::new(Orientation::Vertical, 3);
        air_tile.add_css_class("glass-tile");
        let air_btn = Button::with_label("✈");
        air_btn.add_css_class("pill-btn");
        air_btn.set_tooltip_text(Some("Mode Pesawat"));
        let air_lbl = Label::new(Some("Pesawat"));
        air_lbl.add_css_class("sub-label");
        air_tile.append(&air_btn);
        air_tile.append(&air_lbl);

        toggles_row.append(&wifi_tile);
        toggles_row.append(&bt_tile);
        toggles_row.append(&air_tile);
        main_col.append(&toggles_row);

        // 3. Sliders (Volume, Mic, Brightness — ultra-slim compact pills)
        let sliders_card = GtkBox::new(Orientation::Vertical, 4);

        // Volume row
        let vol_row = GtkBox::new(Orientation::Horizontal, 6);
        vol_row.add_css_class("slider-row");
        vol_row.set_valign(Align::Center);
        let vol_mute_btn = Button::with_label("🔊");
        vol_mute_btn.add_css_class("slider-icon-btn");
        vol_mute_btn.set_cursor_from_name(Some("pointer"));
        let vol_scale = Scale::with_range(Orientation::Horizontal, 0.0, 100.0, 1.0);
        vol_scale.set_draw_value(false);
        vol_scale.set_hexpand(true);
        vol_scale.set_cursor_from_name(Some("pointer"));
        crate::ui::disable_scale_scroll(&vol_scale);
        let vol_val = Label::new(Some("50%"));
        vol_val.add_css_class("sub-label");
        vol_val.set_width_chars(4);
        vol_val.set_xalign(1.0);
        vol_row.append(&vol_mute_btn);
        vol_row.append(&vol_scale);
        vol_row.append(&vol_val);

        // Mic row
        let mic_row = GtkBox::new(Orientation::Horizontal, 6);
        mic_row.add_css_class("slider-row");
        mic_row.set_valign(Align::Center);
        let mic_mute_btn = Button::with_label("🎤");
        mic_mute_btn.add_css_class("slider-icon-btn");
        mic_mute_btn.set_cursor_from_name(Some("pointer"));
        let mic_scale = Scale::with_range(Orientation::Horizontal, 0.0, 100.0, 1.0);
        mic_scale.add_css_class("mic");
        mic_scale.set_draw_value(false);
        mic_scale.set_hexpand(true);
        mic_scale.set_cursor_from_name(Some("pointer"));
        crate::ui::disable_scale_scroll(&mic_scale);
        let mic_val = Label::new(Some("50%"));
        mic_val.add_css_class("sub-label");
        mic_val.set_width_chars(4);
        mic_val.set_xalign(1.0);
        mic_row.append(&mic_mute_btn);
        mic_row.append(&mic_scale);
        mic_row.append(&mic_val);

        // Brightness row
        let bright_row = GtkBox::new(Orientation::Horizontal, 6);
        bright_row.add_css_class("slider-row");
        bright_row.set_valign(Align::Center);
        let bright_ico = Label::new(Some("☀"));
        bright_ico.add_css_class("slider-icon-static");
        bright_ico.set_halign(Align::Center);
        let bright_scale = Scale::with_range(Orientation::Horizontal, 5.0, 100.0, 1.0);
        bright_scale.add_css_class("bright");
        bright_scale.set_draw_value(false);
        bright_scale.set_hexpand(true);
        bright_scale.set_cursor_from_name(Some("pointer"));
        crate::ui::disable_scale_scroll(&bright_scale);
        let bright_val = Label::new(Some("50%"));
        bright_val.add_css_class("sub-label");
        bright_val.set_width_chars(4);
        bright_val.set_xalign(1.0);
        bright_row.append(&bright_ico);
        bright_row.append(&bright_scale);
        bright_row.append(&bright_val);

        sliders_card.append(&vol_row);
        sliders_card.append(&mic_row);
        sliders_card.append(&bright_row);
        main_col.append(&sliders_card);

        // 4. Connected USB & Printers
        let hw_box = GtkBox::new(Orientation::Vertical, 5);
        main_col.append(&hw_box);

        // 5. Notification History
        let notif_hdr = GtkBox::new(Orientation::Horizontal, 6);
        notif_hdr.add_css_class("section-divider");
        let notif_sec = Label::new(Some("🔔 RIWAYAT NOTIFIKASI"));
        notif_sec.add_css_class("section-title");
        notif_sec.set_hexpand(true);
        notif_sec.set_xalign(0.0);
        let clear_notifs_btn = Button::with_label("Bersihkan");
        clear_notifs_btn.add_css_class("day-btn");
        let clr_cb = cb.on_clear_notifs.clone();
        clear_notifs_btn.connect_clicked(move |_| clr_cb());
        notif_hdr.append(&notif_sec);
        notif_hdr.append(&clear_notifs_btn);
        main_col.append(&notif_hdr);

        let notif_hist_box = GtkBox::new(Orientation::Vertical, 4);
        main_col.append(&notif_hist_box);

        // === SUBPAGE 2: WI-FI SCANNER & PASSWORD ===
        let wifi_page = GtkBox::new(Orientation::Vertical, 6);
        let wf_hdr = GtkBox::new(Orientation::Horizontal, 6);
        let wf_back = Button::with_label("← Kembali");
        wf_back.add_css_class("pill-btn");
        let wf_title = Label::new(Some("Jaringan Wi-Fi"));
        wf_title.add_css_class("notif-title");
        wf_title.set_hexpand(true);
        wf_title.set_xalign(0.0);
        let wf_rescan = Button::with_label("↻ Scan");
        wf_rescan.add_css_class("pill-btn");
        wf_hdr.append(&wf_back);
        wf_hdr.append(&wf_title);
        wf_hdr.append(&wf_rescan);
        wifi_page.append(&wf_hdr);

        let wf_status = Label::new(Some(""));
        wf_status.add_css_class("sub-label");
        wf_status.set_xalign(0.0);
        wifi_page.append(&wf_status);

        let wf_pw_row = GtkBox::new(Orientation::Horizontal, 6);
        let wf_pw_entry = PasswordEntry::new();
        wf_pw_entry.set_placeholder_text(Some("Password Wi-Fi (kosongkan jika tersimpan)"));
        wf_pw_entry.set_hexpand(true);
        let wf_conn_btn = Button::with_label("Hubungkan");
        wf_conn_btn.add_css_class("pill-btn");
        wf_conn_btn.add_css_class("primary");
        wf_pw_row.append(&wf_pw_entry);
        wf_pw_row.append(&wf_conn_btn);
        wf_pw_row.set_visible(false);
        wifi_page.append(&wf_pw_row);

        let wf_scroll = ScrolledWindow::new();
        wf_scroll.set_vexpand(true);
        wf_scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
        let wf_list = GtkBox::new(Orientation::Vertical, 4);
        wf_scroll.set_child(Some(&wf_list));
        wifi_page.append(&wf_scroll);

        // === SUBPAGE 3: BLUETOOTH DEVICES ===
        let bt_page = GtkBox::new(Orientation::Vertical, 6);
        let bt_p_hdr = GtkBox::new(Orientation::Horizontal, 6);
        let bt_back = Button::with_label("← Kembali");
        bt_back.add_css_class("pill-btn");
        let bt_p_title = Label::new(Some("Perangkat Bluetooth"));
        bt_p_title.add_css_class("notif-title");
        bt_p_title.set_hexpand(true);
        bt_p_title.set_xalign(0.0);
        let bt_refresh_btn = Button::with_label("↻");
        bt_refresh_btn.add_css_class("icon-btn");
        bt_p_hdr.append(&bt_back);
        bt_p_hdr.append(&bt_p_title);
        bt_p_hdr.append(&bt_refresh_btn);
        bt_page.append(&bt_p_hdr);

        let bt_scroll = ScrolledWindow::new();
        bt_scroll.set_vexpand(true);
        bt_scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
        let bt_list_box = GtkBox::new(Orientation::Vertical, 5);
        bt_scroll.set_child(Some(&bt_list_box));
        bt_page.append(&bt_scroll);

        stack.add_named(&scroll, Some("main"));
        stack.add_named(&wifi_page, Some("wifi"));
        stack.add_named(&bt_page, Some("bluetooth"));
        stack.set_visible_child_name("main");

        // --- Wire Wi-Fi scan logic ---
        let selected_ssid: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
        let do_wifi_scan = {
            let list = wf_list.clone();
            let status = wf_status.clone();
            let pw_row = wf_pw_row.clone();
            let sel = selected_ssid.clone();
            let req_ref = cb.on_request_refresh.clone();
            Rc::new(move || {
                status.set_text("Memindai Wi-Fi...");
                while let Some(c) = list.first_child() {
                    list.remove(&c);
                }
                let (tx, rx) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    let _ = tx.send(network::scan_wifi_networks());
                });
                let list_c = list.clone();
                let status_c = status.clone();
                let pw_c = pw_row.clone();
                let sel_c = sel.clone();
                let ref_c = req_ref.clone();
                gtk4::glib::timeout_add_local(std::time::Duration::from_millis(80), move || {
                    if let Ok(nets) = rx.try_recv() {
                        status_c.set_text(&format!("Ditemukan {} jaringan", nets.len()));
                        for net in nets {
                            let row = GtkBox::new(Orientation::Horizontal, 6);
                            row.add_css_class("glass-tile");
                            if net.in_use {
                                row.add_css_class("active-green");
                            }
                            let lbl = Label::new(Some(&format!(
                                "{} {} ({}% • {})",
                                if net.in_use { "✓" } else { "📶" },
                                net.ssid,
                                net.signal_percent,
                                net.security
                            )));
                            lbl.set_hexpand(true);
                            lbl.set_xalign(0.0);
                            lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                            row.append(&lbl);

                            if net.in_use {
                                let disc = Button::with_label("Putus");
                                disc.add_css_class("pill-btn");
                                disc.add_css_class("danger");
                                let r2 = ref_c.clone();
                                let st2 = status_c.clone();
                                disc.connect_clicked(move |_| {
                                    st2.set_text("Memutus koneksi...");
                                    std::thread::spawn(|| {
                                        let _ = network::disconnect_wifi();
                                    });
                                    let r3 = r2.clone();
                                    gtk4::glib::timeout_add_local_once(
                                        std::time::Duration::from_millis(700),
                                        move || r3(),
                                    );
                                });
                                row.append(&disc);
                            } else {
                                let pick = Button::with_label("Pilih");
                                pick.add_css_class("pill-btn");
                                let ssid_v = net.ssid.clone();
                                let sel2 = sel_c.clone();
                                let pw2 = pw_c.clone();
                                let st2 = status_c.clone();
                                pick.connect_clicked(move |_| {
                                    *sel2.borrow_mut() = Some(ssid_v.clone());
                                    st2.set_text(&format!("Terpilih: {}", ssid_v));
                                    pw2.set_visible(true);
                                });
                                row.append(&pick);
                            }
                            list_c.append(&row);
                        }
                        return gtk4::glib::ControlFlow::Break;
                    }
                    gtk4::glib::ControlFlow::Continue
                });
            })
        };

        {
            let st = stack.clone();
            let lock = cb.set_modal_lock.clone();
            let scan = do_wifi_scan.clone();
            wifi_list_btn.connect_clicked(move |_| {
                lock(true);
                st.set_visible_child_name("wifi");
                scan();
            });
        }
        {
            let scan = do_wifi_scan.clone();
            wf_rescan.connect_clicked(move |_| scan());
        }
        {
            let st = stack.clone();
            let lock = cb.set_modal_lock.clone();
            let pw = wf_pw_row.clone();
            wf_back.connect_clicked(move |_| {
                pw.set_visible(false);
                lock(false);
                st.set_visible_child_name("main");
            });
        }
        {
            let sel = selected_ssid.clone();
            let pwe = wf_pw_entry.clone();
            let pwr = wf_pw_row.clone();
            let status = wf_status.clone();
            let req = cb.on_request_refresh.clone();
            let scan = do_wifi_scan.clone();
            wf_conn_btn.connect_clicked(move |_| {
                let Some(ssid) = sel.borrow().clone() else {
                    return;
                };
                let pass = pwe.text().to_string();
                status.set_text(&format!("Menyambungkan ke {}...", ssid));
                let (tx, rx) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    let p_opt = if pass.is_empty() { None } else { Some(pass.as_str()) };
                    let _ = tx.send(network::connect_wifi(&ssid, p_opt));
                });
                let st2 = status.clone();
                let pwe2 = pwe.clone();
                let pwr2 = pwr.clone();
                let req2 = req.clone();
                let scan2 = scan.clone();
                gtk4::glib::timeout_add_local(std::time::Duration::from_millis(120), move || {
                    if let Ok(res) = rx.try_recv() {
                        match res {
                            Ok(()) => {
                                st2.set_text("Berhasil terhubung!");
                                pwe2.set_text("");
                                pwr2.set_visible(false);
                                req2();
                                scan2();
                            }
                            Err(e) => st2.set_text(&format!("Gagal: {}", e)),
                        }
                        return gtk4::glib::ControlFlow::Break;
                    }
                    gtk4::glib::ControlFlow::Continue
                });
            });
        }

        // --- Wire Bluetooth subpage ---
        {
            let st = stack.clone();
            let lock = cb.set_modal_lock.clone();
            let req = cb.on_request_refresh.clone();
            bt_list_btn.connect_clicked(move |_| {
                lock(true);
                st.set_visible_child_name("bluetooth");
                req();
            });
        }
        {
            let st = stack.clone();
            let lock = cb.set_modal_lock.clone();
            bt_back.connect_clicked(move |_| {
                lock(false);
                st.set_visible_child_name("main");
            });
        }
        {
            let req = cb.on_request_refresh.clone();
            bt_refresh_btn.connect_clicked(move |_| req());
        }

        // --- Wire Toggles (read current state from CSS active class) ---
        {
            let req = cb.on_request_refresh.clone();
            wifi_btn.connect_clicked(move |b| {
                let next = !b.has_css_class("active");
                std::thread::spawn(move || {
                    let _ = network::toggle_wifi(next);
                });
                let r2 = req.clone();
                gtk4::glib::timeout_add_local_once(std::time::Duration::from_millis(450), move || r2());
            });
        }
        {
            let req = cb.on_request_refresh.clone();
            bt_btn.connect_clicked(move |b| {
                let next = !b.has_css_class("active");
                std::thread::spawn(move || {
                    let _ = system_toggles::toggle_bluetooth(next);
                });
                let r2 = req.clone();
                gtk4::glib::timeout_add_local_once(std::time::Duration::from_millis(550), move || r2());
            });
        }
        {
            let req = cb.on_request_refresh.clone();
            air_btn.connect_clicked(move |b| {
                let next = !b.has_css_class("active");
                std::thread::spawn(move || {
                    let _ = system_toggles::toggle_airplane_mode(next);
                });
                let r2 = req.clone();
                gtk4::glib::timeout_add_local_once(std::time::Duration::from_millis(550), move || r2());
            });
        }

        // --- Wire Sliders & Mute Buttons ---
        {
            let req = cb.on_request_refresh.clone();
            vol_mute_btn.connect_clicked(move |_| {
                std::thread::spawn(|| {
                    let _ = audio::toggle_mute();
                });
                let r2 = req.clone();
                gtk4::glib::timeout_add_local_once(std::time::Duration::from_millis(120), move || r2());
            });
        }
        {
            let guard = updating_sliders.clone();
            let lbl = vol_val.clone();
            vol_scale.connect_value_changed(move |sc| {
                if *guard.borrow() {
                    return;
                }
                let v = sc.value().round() as u8;
                lbl.set_text(&format!("{}%", v));
                std::thread::spawn(move || {
                    let _ = audio::set_volume(v);
                });
            });
        }
        {
            let req = cb.on_request_refresh.clone();
            mic_mute_btn.connect_clicked(move |_| {
                std::thread::spawn(|| {
                    let _ = audio::toggle_mic_mute();
                });
                let r2 = req.clone();
                gtk4::glib::timeout_add_local_once(std::time::Duration::from_millis(120), move || r2());
            });
        }
        {
            let guard = updating_sliders.clone();
            let lbl = mic_val.clone();
            mic_scale.connect_value_changed(move |sc| {
                if *guard.borrow() {
                    return;
                }
                let v = sc.value().round() as u8;
                lbl.set_text(&format!("{}%", v));
                std::thread::spawn(move || {
                    let _ = audio::set_mic_volume(v);
                });
            });
        }
        {
            let guard = updating_sliders.clone();
            let lbl = bright_val.clone();
            bright_scale.connect_value_changed(move |sc| {
                if *guard.borrow() {
                    return;
                }
                let v = sc.value().round() as u8;
                lbl.set_text(&format!("{}%", v));
                std::thread::spawn(move || {
                    let _ = brightness::set_brightness(v);
                });
            });
        }

        Self {
            root,
            clock_lbl,
            date_lbl,
            cpu_lbl,
            ram_lbl,
            bat_lbl,
            wifi_tile,
            wifi_btn,
            wifi_arch_img,
            wifi_off_ico,
            wifi_title_lbl,
            wifi_sub_lbl,
            bt_btn,
            bt_sub_lbl,
            air_btn,
            vol_mute_btn,
            vol_scale,
            vol_val,
            mic_mute_btn,
            mic_scale,
            mic_val,
            bright_scale,
            bright_val,
            hw_box,
            notif_hist_box,
            bt_list_box,
            updating_sliders,
            on_open_notif: cb.on_open_notif,
        }
    }

    pub fn update(&self, data: &AppData, on_request_refresh: &Rc<dyn Fn()>) {
        let now = chrono::Local::now();
        self.clock_lbl.set_text(&now.format("%H:%M").to_string());
        self.date_lbl.set_text(&now.format("%A, %d %b").to_string());

        self.cpu_lbl.set_text(&format!("CPU {}%", data.system.cpu_percent));
        self.ram_lbl.set_text(&format!("RAM {}%", data.system.ram_percent));
        if let Some(ref b) = data.battery {
            let ico = if b.is_charging { "⚡" } else { "🔋" };
            let extra = b.time_remaining.as_deref().unwrap_or("");
            if extra.is_empty() {
                self.bat_lbl.set_text(&format!("{} {}%", ico, b.percentage));
            } else {
                self.bat_lbl.set_text(&format!("{} {}% ({})", ico, b.percentage, extra));
            }
        }

        // Wi-Fi / Arch Network (official Arch Linux logo when connected!)
        if data.network.connected {
            self.wifi_tile.add_css_class("active-blue");
            self.wifi_arch_img.set_visible(true);
            self.wifi_off_ico.set_visible(false);
            self.wifi_title_lbl.set_text("Arch Network");
        } else {
            self.wifi_tile.remove_css_class("active-blue");
            self.wifi_arch_img.set_visible(false);
            self.wifi_off_ico.set_visible(true);
            self.wifi_title_lbl.set_text("Wi-Fi");
        }

        if data.network.wifi_enabled {
            self.wifi_btn.add_css_class("active");
            self.wifi_sub_lbl.set_text(
                data.network
                    .ssid
                    .as_deref()
                    .unwrap_or(if data.network.ethernet_connected { "Ethernet" } else { "Aktif" }),
            );
        } else {
            self.wifi_btn.remove_css_class("active");
            self.wifi_sub_lbl.set_text("Mati");
        }

        // Bluetooth
        if data.bluetooth.enabled {
            self.bt_btn.add_css_class("active");
            self.bt_sub_lbl.set_text(
                data.bluetooth
                    .connected_device
                    .as_deref()
                    .unwrap_or("Aktif"),
            );
        } else {
            self.bt_btn.remove_css_class("active");
            self.bt_sub_lbl.set_text("Mati");
        }

        // Airplane
        if data.airplane_mode {
            self.air_btn.add_css_class("active");
        } else {
            self.air_btn.remove_css_class("active");
        }

        // Sliders (guarded against feedback loop)
        *self.updating_sliders.borrow_mut() = true;
        self.vol_mute_btn.set_label(if data.volume.muted { "🔇" } else { "🔊" });
        self.vol_scale.set_value(data.volume.volume as f64);
        self.vol_val.set_text(if data.volume.muted {
            "MUTE"
        } else {
            ""
        });
        if !data.volume.muted {
            self.vol_val.set_text(&format!("{}%", data.volume.volume));
        }

        self.mic_mute_btn.set_label(if data.mic.muted { "🎙✕" } else { "🎤" });
        self.mic_scale.set_value(data.mic.volume as f64);
        self.mic_val.set_text(&format!("{}%", data.mic.volume));

        self.bright_scale.set_value(data.brightness.brightness as f64);
        self.bright_val.set_text(&format!("{}%", data.brightness.brightness));
        *self.updating_sliders.borrow_mut() = false;

        // Connected USB & Printers
        while let Some(c) = self.hw_box.first_child() {
            self.hw_box.remove(&c);
        }
        for drive in &data.usb_drives {
            let row = GtkBox::new(Orientation::Horizontal, 6);
            row.add_css_class("glass-tile");
            row.add_css_class("active-blue");
            let lbl = Label::new(Some(&format!(
                "🔌 {} ({})",
                drive.label.as_deref().unwrap_or(&drive.name),
                drive.size
            )));
            lbl.set_hexpand(true);
            lbl.set_xalign(0.0);
            lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            let open_b = Button::with_label("📂 Buka");
            open_b.add_css_class("pill-btn");
            let mp = drive.mountpoint.clone();
            open_b.connect_clicked(move |_| {
                let mp2 = mp.clone();
                std::thread::spawn(move || {
                    let _ = system_toggles::open_file_manager(mp2);
                });
            });
            row.append(&lbl);
            row.append(&open_b);
            self.hw_box.append(&row);
        }
        for prn in &data.printers {
            let row = GtkBox::new(Orientation::Horizontal, 6);
            row.add_css_class("glass-tile");
            row.add_css_class("active-green");
            let lbl = Label::new(Some(&format!("🖨 {} • {}", prn.name, prn.status)));
            lbl.set_hexpand(true);
            lbl.set_xalign(0.0);
            lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            let open_b = Button::with_label("⚙ Atur");
            open_b.add_css_class("pill-btn");
            open_b.connect_clicked(|_| {
                std::thread::spawn(|| {
                    let _ = system_toggles::open_printer_settings();
                });
            });
            row.append(&lbl);
            row.append(&open_b);
            self.hw_box.append(&row);
        }

        // Bluetooth devices subpage list
        while let Some(c) = self.bt_list_box.first_child() {
            self.bt_list_box.remove(&c);
        }
        if data.bluetooth.devices.is_empty() {
            let empty = Label::new(Some("Tidak ada perangkat Bluetooth tersimpan"));
            empty.add_css_class("sub-label");
            empty.set_margin_top(16);
            self.bt_list_box.append(&empty);
        } else {
            for dev in &data.bluetooth.devices {
                let row = GtkBox::new(Orientation::Horizontal, 6);
                row.add_css_class("glass-tile");
                if dev.connected {
                    row.add_css_class("active-blue");
                }
                let bat_s = dev
                    .battery_percent
                    .map(|p| format!(" ({}%)", p))
                    .unwrap_or_default();
                let lbl = Label::new(Some(&format!("🎧 {}{}", dev.name, bat_s)));
                lbl.set_hexpand(true);
                lbl.set_xalign(0.0);
                lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                let btn = Button::with_label(if dev.connected { "Putus" } else { "Sambung" });
                btn.add_css_class("pill-btn");
                if dev.connected {
                    btn.add_css_class("danger");
                } else {
                    btn.add_css_class("primary");
                }
                let mac = dev.mac.clone();
                let is_conn = dev.connected;
                let req = on_request_refresh.clone();
                btn.connect_clicked(move |_| {
                    let m = mac.clone();
                    std::thread::spawn(move || {
                        if is_conn {
                            let _ = system_toggles::disconnect_bluetooth(m);
                        } else {
                            let _ = system_toggles::connect_bluetooth(m);
                        }
                    });
                    let r2 = req.clone();
                    gtk4::glib::timeout_add_local_once(
                        std::time::Duration::from_millis(800),
                        move || r2(),
                    );
                });
                row.append(&lbl);
                row.append(&btn);
                self.bt_list_box.append(&row);
            }
        }

        // Notification History
        while let Some(c) = self.notif_hist_box.first_child() {
            self.notif_hist_box.remove(&c);
        }
        if data.notifications.is_empty() {
            let empty = Label::new(Some("Belum ada notifikasi masuk"));
            empty.add_css_class("sub-label");
            self.notif_hist_box.append(&empty);
        } else {
            for n in data.notifications.iter().take(6) {
                let row = GtkBox::new(Orientation::Horizontal, 6);
                row.add_css_class("soft-row");
                let col = GtkBox::new(Orientation::Vertical, 1);
                col.set_hexpand(true);
                let title = Label::new(Some(&format!("{} • {}", n.summary, n.time_str)));
                title.add_css_class("notif-title");
                title.set_xalign(0.0);
                title.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                let body = Label::new(Some(&n.body));
                body.add_css_class("sub-label");
                body.set_xalign(0.0);
                body.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                col.append(&title);
                if !n.body.is_empty() {
                    col.append(&body);
                }
                let open_b = Button::with_label("↗");
                open_b.add_css_class("icon-btn");
                let payload = n.clone();
                let cb_open = self.on_open_notif.clone();
                open_b.connect_clicked(move |_| cb_open(payload.clone()));
                row.append(&col);
                row.append(&open_b);
                self.notif_hist_box.append(&row);
            }
        }
    }
}
