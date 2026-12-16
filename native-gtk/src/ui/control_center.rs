use crate::services::{
    audio, brightness,
    display::{self, DisplayMode},
    network,
    notifications::NotificationPayload,
    qr_wifi::{self, QrScanResult, WebcamMsg, WifiCredentials},
    quick_extras,
    screen_recorder::{self, RecordAudioMode},
    system_toggles,
};
use crate::ui::AppData;
use gtk4::cairo;
use gtk4::gdk::Texture;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    gio, Align, Box as GtkBox, Button, DrawingArea, FileDialog, Image, Label, Orientation,
    Overflow, PasswordEntry, Scale, ScrolledWindow, Stack,
};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

pub struct ControlCallbacks {
    pub set_modal_lock: Rc<dyn Fn(bool)>,
    pub on_request_refresh: Rc<dyn Fn()>,
    pub on_open_notif: Rc<dyn Fn(NotificationPayload)>,
    pub on_clear_notifs: Rc<dyn Fn()>,
    pub on_collapse: Rc<dyn Fn()>,
    pub on_display_changed: Rc<dyn Fn()>,
    pub on_recorder_changed: Rc<dyn Fn()>,
    pub on_set_window_visible: Rc<dyn Fn(bool)>,
    pub on_toggle_night_light: Rc<dyn Fn()>,
    pub on_toggle_caffeine: Rc<dyn Fn()>,
    pub on_toggle_dnd: Rc<dyn Fn()>,
    pub on_toggle_auto_dnd: Rc<dyn Fn()>,
    pub on_set_power_profile: Rc<dyn Fn(String)>,
    pub on_copy_clipboard_item: Rc<dyn Fn(String)>,
    pub on_remove_clipboard_item: Rc<dyn Fn(usize)>,
    pub on_clear_clipboard: Rc<dyn Fn()>,
    pub on_refresh_clipboard: Rc<dyn Fn()>,
    pub on_size_change: Rc<dyn Fn(i32, i32)>,
}

pub struct ControlCenterView {
    pub root: GtkBox,
    stack: Stack,
    clock_lbl: Label,
    date_lbl: Label,
    cpu_lbl: Label,
    ram_lbl: Label,
    bat_lbl: Label,
    // Fedora-style 2x2 Quick Toggle Tiles (Wi-Fi/QR, Bluetooth, Capture, Pesawat)
    wifi_tile: GtkBox,
    wifi_btn: Button,
    wifi_arch_img: Image,
    wifi_off_ico: Label,
    wifi_title_lbl: Label,
    wifi_sub_lbl: Label,
    bt_tile: GtkBox,
    bt_btn: Button,
    bt_sub_lbl: Label,
    rec_tile: GtkBox,
    rec_icon_lbl: Label,
    rec_title_lbl: Label,
    rec_sub_lbl: Label,
    air_tile: GtkBox,
    air_btn: Button,
    air_sub_lbl: Label,
    // Fedora-style 4-chip mini strip (Night Light, Caffeine, DND, Clipboard)
    nl_chip_btn: Button,
    caf_chip_btn: Button,
    dnd_chip_btn: Button,
    clip_chip_btn: Button,
    // 1-line Power Mode segmented selector (Hemat | Seimbang | Performa)
    pwr_saver_btn: Button,
    pwr_bal_btn: Button,
    pwr_perf_btn: Button,
    // Conditional Display / Proyektor banner (ONLY shown when external monitor/projector is connected!)
    disp_tile: GtkBox,
    disp_title_lbl: Label,
    disp_sub_lbl: Label,
    // Sliders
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
    audio_list_box: GtkBox,
    clip_list_box: GtkBox,
    clip_status_lbl: Label,
    // Display subpage widgets
    disp_outputs_box: GtkBox,
    disp_profiles_box: GtkBox,
    disp_arandr_btn: Button,
    disp_mode_btns: Vec<(String, Button)>,
    disp_status_lbl: Label,
    // Capture (Screenshot + Screen Recorder) subpage widgets
    rec_page_status: Label,
    rec_dir_lbl: Label,
    rec_start_box: GtkBox,
    rec_stop_btn: Button,
    rec_play_last_btn: Button,
    auto_dnd_btn: Button,
    // QR webcam stop handle
    cam_stop: Rc<RefCell<Option<Arc<AtomicBool>>>>,
    cam_running: Rc<RefCell<bool>>,
    cam_toggle_btn: Button,
    // Dynamic size tracking across all Control Center subpages
    bt_count: Rc<RefCell<usize>>,
    audio_count: Rc<RefCell<usize>>,
    clip_count: Rc<RefCell<usize>>,
    main_extra_h: Rc<RefCell<i32>>,
    disp_has_profiles: Rc<RefCell<bool>>,
    recalc_size: Rc<dyn Fn()>,
    updating_sliders: Rc<RefCell<bool>>,
    on_open_notif: Rc<dyn Fn(NotificationPayload)>,
    on_copy_clipboard_item: Rc<dyn Fn(String)>,
    on_remove_clipboard_item: Rc<dyn Fn(usize)>,
}

fn rgb24_to_cairo_surface(w: usize, h: usize, rgb: &[u8]) -> Option<cairo::ImageSurface> {
    if w == 0 || h == 0 || rgb.len() < w * h * 3 {
        return None;
    }
    let stride = cairo::Format::ARgb32.stride_for_width(w as u32).ok()? as usize;
    let mut argb = vec![0u8; stride * h];
    for y in 0..h {
        let dst_row = &mut argb[y * stride..y * stride + w * 4];
        let src_row = &rgb[y * w * 3..(y + 1) * w * 3];
        for x in 0..w {
            dst_row[x * 4] = src_row[x * 3 + 2]; // B
            dst_row[x * 4 + 1] = src_row[x * 3 + 1]; // G
            dst_row[x * 4 + 2] = src_row[x * 3]; // R
            dst_row[x * 4 + 3] = 255; // A
        }
    }
    cairo::ImageSurface::create_for_data(argb, cairo::Format::ARgb32, w as i32, h as i32, stride as i32).ok()
}

fn decode_qr_from_png_bytes(png: &[u8]) -> Option<String> {
    let gbytes = glib::Bytes::from(png);
    let tex = Texture::from_bytes(&gbytes).ok()?;
    let w = tex.width();
    let h = tex.height();
    if w <= 0 || h <= 0 {
        return None;
    }
    let stride = cairo::Format::ARgb32.stride_for_width(w as u32).ok()? as usize;
    let mut buf = vec![0u8; stride * (h as usize)];
    tex.download(&mut buf, stride);
    qr_wifi::decode_qr_from_argb32(w as usize, h as usize, &buf, stride)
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
        let cam_stop: Rc<RefCell<Option<Arc<AtomicBool>>>> = Rc::new(RefCell::new(None));
        let cam_running: Rc<RefCell<bool>> = Rc::new(RefCell::new(false));
        let wf_count: Rc<RefCell<usize>> = Rc::new(RefCell::new(0));
        let wf_pw_open: Rc<RefCell<bool>> = Rc::new(RefCell::new(false));
        let bt_count: Rc<RefCell<usize>> = Rc::new(RefCell::new(0));
        let audio_count: Rc<RefCell<usize>> = Rc::new(RefCell::new(0));
        let clip_count: Rc<RefCell<usize>> = Rc::new(RefCell::new(0));
        let capture_mode_is_ss: Rc<RefCell<bool>> = Rc::new(RefCell::new(true));
        let main_extra_h: Rc<RefCell<i32>> = Rc::new(RefCell::new(0));
        let disp_has_profiles: Rc<RefCell<bool>> = Rc::new(RefCell::new(false));

        let recalc_size: Rc<dyn Fn()> = {
            let st = stack.clone();
            let wfc = wf_count.clone();
            let wfp = wf_pw_open.clone();
            let btc = bt_count.clone();
            let ac = audio_count.clone();
            let cc = clip_count.clone();
            let cap_ss = capture_mode_is_ss.clone();
            let meh = main_extra_h.clone();
            let dhp = disp_has_profiles.clone();
            let cb_sz = cb.on_size_change.clone();
            Rc::new(move || {
                let page = st
                    .visible_child_name()
                    .map(|g| g.to_string())
                    .unwrap_or_else(|| "main".to_string());
                let (w, h) = match page.as_str() {
                    "wifi" => {
                        let cnt = *wfc.borrow();
                        let pw_h = if *wfp.borrow() { 36 } else { 0 };
                        let list_h = if cnt == 0 { 44 } else { (cnt as i32) * 38 + 10 };
                        (436, (68 + 34 + 22 + pw_h + list_h).clamp(186, 396))
                    }
                    "wifi_qr_share" => (420, 276),
                    "wifi_qr_scan" => (426, 326),
                    "bluetooth" => {
                        let cnt = *btc.borrow();
                        let list_h = if cnt == 0 { 44 } else { (cnt as i32) * 40 + 10 };
                        (412, (68 + 34 + list_h).clamp(168, 380))
                    }
                    "audio_out" => {
                        let cnt = *ac.borrow();
                        let list_h = if cnt == 0 { 44 } else { (cnt as i32) * 40 + 10 };
                        (416, (68 + 34 + list_h).clamp(168, 360))
                    }
                    "clipboard" => {
                        let cnt = *cc.borrow();
                        let list_h = if cnt == 0 { 44 } else { (cnt as i32) * 46 + 10 };
                        (436, (68 + 34 + 20 + list_h).clamp(182, 396))
                    }
                    "display" => {
                        let extra = if *dhp.borrow() { 34 } else { 0 };
                        (434, 294 + extra)
                    }
                    "recorder" => {
                        if *cap_ss.borrow() {
                            (432, 258)
                        } else {
                            (438, 376)
                        }
                    }
                    _ => {
                        // Main controls page: tight fit when idle, expands cleanly for projector/USB/notifs
                        let base = 68 + 40 + 106 + 32 + 30 + 82 + 28;
                        (450, (base + *meh.borrow()).clamp(392, 424))
                    }
                };
                cb_sz(w, h);
            })
        };

        {
            let rs = recalc_size.clone();
            stack.connect_visible_child_name_notify(move |_| rs());
        }

        // === PAGE 1: MAIN SCROLLABLE CONTROL PAGE ===
        let scroll = ScrolledWindow::new();
        scroll.set_vexpand(true);
        scroll.set_min_content_height(0);
        scroll.set_propagate_natural_height(false);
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

        // 2. Fedora GNOME-style Unified 2x2 Quick Settings Pills (ZERO box-in-box!)
        let toggles_row1 = GtkBox::new(Orientation::Horizontal, 8);
        toggles_row1.set_homogeneous(true);

        // Pill 1: Wi-Fi / Arch Network + QR
        let wifi_tile = GtkBox::new(Orientation::Horizontal, 0);
        wifi_tile.add_css_class("qs-pill");
        let wifi_btn = Button::new();
        wifi_btn.add_css_class("qs-main");
        wifi_btn.set_hexpand(true);
        wifi_btn.set_cursor_from_name(Some("pointer"));
        let wifi_inner = GtkBox::new(Orientation::Horizontal, 8);
        wifi_inner.set_valign(Align::Center);
        let wifi_arch_img = crate::ui::arch_logo_image(16);
        wifi_arch_img.set_visible(false);
        let wifi_off_ico = Label::new(Some("📶"));
        wifi_off_ico.add_css_class("qs-icon");
        let wifi_txt_col = GtkBox::new(Orientation::Vertical, 0);
        wifi_txt_col.set_hexpand(true);
        let wifi_title_lbl = Label::new(Some("Wi-Fi"));
        wifi_title_lbl.add_css_class("qs-title");
        wifi_title_lbl.set_xalign(0.0);
        wifi_title_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        let wifi_sub_lbl = Label::new(Some("Terputus"));
        wifi_sub_lbl.add_css_class("qs-sub");
        wifi_sub_lbl.set_xalign(0.0);
        wifi_sub_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        wifi_txt_col.append(&wifi_title_lbl);
        wifi_txt_col.append(&wifi_sub_lbl);
        wifi_inner.append(&wifi_arch_img);
        wifi_inner.append(&wifi_off_ico);
        wifi_inner.append(&wifi_txt_col);
        wifi_btn.set_child(Some(&wifi_inner));
        let wifi_list_btn = Button::with_label("›");
        wifi_list_btn.add_css_class("qs-chevron");
        wifi_list_btn.set_cursor_from_name(Some("pointer"));
        wifi_list_btn.set_tooltip_text(Some("Pilih Wi-Fi / Share & Scan QR"));
        wifi_tile.append(&wifi_btn);
        wifi_tile.append(&wifi_list_btn);

        // Pill 2: Bluetooth
        let bt_tile = GtkBox::new(Orientation::Horizontal, 0);
        bt_tile.add_css_class("qs-pill");
        let bt_btn = Button::new();
        bt_btn.add_css_class("qs-main");
        bt_btn.set_hexpand(true);
        bt_btn.set_cursor_from_name(Some("pointer"));
        let bt_inner = GtkBox::new(Orientation::Horizontal, 8);
        bt_inner.set_valign(Align::Center);
        let bt_ico = Label::new(Some("🎧"));
        bt_ico.add_css_class("qs-icon");
        let bt_txt_col = GtkBox::new(Orientation::Vertical, 0);
        bt_txt_col.set_hexpand(true);
        let bt_title_lbl = Label::new(Some("Bluetooth"));
        bt_title_lbl.add_css_class("qs-title");
        bt_title_lbl.set_xalign(0.0);
        let bt_sub_lbl = Label::new(Some("Mati"));
        bt_sub_lbl.add_css_class("qs-sub");
        bt_sub_lbl.set_xalign(0.0);
        bt_sub_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        bt_txt_col.append(&bt_title_lbl);
        bt_txt_col.append(&bt_sub_lbl);
        bt_inner.append(&bt_ico);
        bt_inner.append(&bt_txt_col);
        bt_btn.set_child(Some(&bt_inner));
        let bt_list_btn = Button::with_label("›");
        bt_list_btn.add_css_class("qs-chevron");
        bt_list_btn.set_cursor_from_name(Some("pointer"));
        bt_list_btn.set_tooltip_text(Some("Perangkat Bluetooth"));
        bt_tile.append(&bt_btn);
        bt_tile.append(&bt_list_btn);

        toggles_row1.append(&wifi_tile);
        toggles_row1.append(&bt_tile);
        main_col.append(&toggles_row1);

        let toggles_row2 = GtkBox::new(Orientation::Horizontal, 8);
        toggles_row2.set_homogeneous(true);

        // Pill 3: Capture (Screenshot + Rekam Layar)
        let rec_tile = GtkBox::new(Orientation::Horizontal, 0);
        rec_tile.add_css_class("qs-pill");
        let rec_main_btn = Button::new();
        rec_main_btn.add_css_class("qs-main");
        rec_main_btn.set_hexpand(true);
        rec_main_btn.set_cursor_from_name(Some("pointer"));
        rec_main_btn.set_tooltip_text(Some("Buka Capture (Screenshot & Rekam Layar, atau klik langsung untuk Stop)"));
        let rec_inner = GtkBox::new(Orientation::Horizontal, 8);
        rec_inner.set_valign(Align::Center);
        let rec_icon_lbl = Label::new(Some("📷"));
        rec_icon_lbl.add_css_class("qs-icon");
        let rec_txt_col = GtkBox::new(Orientation::Vertical, 0);
        rec_txt_col.set_hexpand(true);
        let rec_title_lbl = Label::new(Some("Capture"));
        rec_title_lbl.add_css_class("qs-title");
        rec_title_lbl.set_xalign(0.0);
        rec_title_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        let rec_sub_lbl = Label::new(Some("Screenshot & Rekam"));
        rec_sub_lbl.add_css_class("qs-sub");
        rec_sub_lbl.set_xalign(0.0);
        rec_sub_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        rec_txt_col.append(&rec_title_lbl);
        rec_txt_col.append(&rec_sub_lbl);
        rec_inner.append(&rec_icon_lbl);
        rec_inner.append(&rec_txt_col);
        rec_main_btn.set_child(Some(&rec_inner));
        let rec_arrow = Button::with_label("›");
        rec_arrow.add_css_class("qs-chevron");
        rec_arrow.set_cursor_from_name(Some("pointer"));
        rec_tile.append(&rec_main_btn);
        rec_tile.append(&rec_arrow);

        // Pill 4: Airplane Mode
        let air_tile = GtkBox::new(Orientation::Horizontal, 0);
        air_tile.add_css_class("qs-pill");
        let air_btn = Button::new();
        air_btn.add_css_class("qs-main");
        air_btn.add_css_class("full-pill");
        air_btn.set_hexpand(true);
        air_btn.set_cursor_from_name(Some("pointer"));
        air_btn.set_tooltip_text(Some("Nyalakan / matikan Mode Pesawat"));
        let air_inner = GtkBox::new(Orientation::Horizontal, 8);
        air_inner.set_valign(Align::Center);
        let air_ico = Label::new(Some("✈"));
        air_ico.add_css_class("qs-icon");
        let air_txt_col = GtkBox::new(Orientation::Vertical, 0);
        air_txt_col.set_hexpand(true);
        let air_title_lbl = Label::new(Some("Mode Pesawat"));
        air_title_lbl.add_css_class("qs-title");
        air_title_lbl.set_xalign(0.0);
        let air_sub_lbl = Label::new(Some("Mati"));
        air_sub_lbl.add_css_class("qs-sub");
        air_sub_lbl.set_xalign(0.0);
        air_txt_col.append(&air_title_lbl);
        air_txt_col.append(&air_sub_lbl);
        air_inner.append(&air_ico);
        air_inner.append(&air_txt_col);
        air_btn.set_child(Some(&air_inner));
        air_tile.append(&air_btn);

        toggles_row2.append(&rec_tile);
        toggles_row2.append(&air_tile);
        main_col.append(&toggles_row2);

        // 2B. Sleek 4-Chip Mini Strip: Night Light | Caffeine | DND | Clipboard
        let mini_chips_row = GtkBox::new(Orientation::Horizontal, 5);
        mini_chips_row.set_homogeneous(true);
        let nl_chip_btn = Button::with_label("🌙 Night");
        nl_chip_btn.add_css_class("mini-toggle-chip");
        nl_chip_btn.set_cursor_from_name(Some("pointer"));
        nl_chip_btn.set_tooltip_text(Some("Night Light — filter layar hangat agar mata tidak lelah di malam hari"));
        let caf_chip_btn = Button::with_label("☕ Caffeine");
        caf_chip_btn.add_css_class("mini-toggle-chip");
        caf_chip_btn.set_cursor_from_name(Some("pointer"));
        caf_chip_btn.set_tooltip_text(Some("Tahan layar agar tidak sleep/mati otomatis saat baca atau presentasi"));
        let dnd_chip_btn = Button::with_label("🔕 DND");
        dnd_chip_btn.add_css_class("mini-toggle-chip");
        dnd_chip_btn.set_cursor_from_name(Some("pointer"));
        dnd_chip_btn.set_tooltip_text(Some("Senyapkan popup notifikasi (riwayat tetap tersimpan)"));
        let clip_chip_btn = Button::with_label("📋 Klip");
        clip_chip_btn.add_css_class("mini-toggle-chip");
        clip_chip_btn.set_cursor_from_name(Some("pointer"));
        clip_chip_btn.set_tooltip_text(Some("Riwayat Clipboard Mini — 15 teks terakhir yang di-Ctrl+C"));
        mini_chips_row.append(&nl_chip_btn);
        mini_chips_row.append(&caf_chip_btn);
        mini_chips_row.append(&dnd_chip_btn);
        mini_chips_row.append(&clip_chip_btn);
        main_col.append(&mini_chips_row);

        // 2C. Ultra-slim 1-click Power Mode bar (Hemat | Seimbang | Performa)
        let pwr_bar = GtkBox::new(Orientation::Horizontal, 3);
        pwr_bar.add_css_class("seg-bar");
        pwr_bar.set_homogeneous(true);
        let pwr_saver_btn = Button::with_label("🌿 Hemat");
        pwr_saver_btn.add_css_class("day-btn");
        pwr_saver_btn.set_cursor_from_name(Some("pointer"));
        pwr_saver_btn.set_tooltip_text(Some("Power Saver — hemat baterai maksimal saat kuliah tanpa charger"));
        let pwr_bal_btn = Button::with_label("⚖ Seimbang");
        pwr_bal_btn.add_css_class("day-btn");
        pwr_bal_btn.add_css_class("power-balanced");
        pwr_bal_btn.set_cursor_from_name(Some("pointer"));
        pwr_bal_btn.set_tooltip_text(Some("Balanced — seimbang antara performa dan daya baterai"));
        let pwr_perf_btn = Button::with_label("🚀 Performa");
        pwr_perf_btn.add_css_class("day-btn");
        pwr_perf_btn.set_cursor_from_name(Some("pointer"));
        pwr_perf_btn.set_tooltip_text(Some("Performance — kecepatan CPU maksimal untuk compile & beban berat"));
        pwr_bar.append(&pwr_saver_btn);
        pwr_bar.append(&pwr_bal_btn);
        pwr_bar.append(&pwr_perf_btn);
        main_col.append(&pwr_bar);

        // Conditional Unified Banner: Display / Proyektor (ONLY visible when external monitor/projector is connected!)
        let disp_tile = GtkBox::new(Orientation::Horizontal, 0);
        disp_tile.add_css_class("qs-pill");
        disp_tile.add_css_class("active-green");
        let disp_open_btn = Button::new();
        disp_open_btn.add_css_class("qs-main");
        disp_open_btn.add_css_class("full-pill");
        disp_open_btn.set_hexpand(true);
        disp_open_btn.set_cursor_from_name(Some("pointer"));
        let disp_inner = GtkBox::new(Orientation::Horizontal, 8);
        disp_inner.set_valign(Align::Center);
        let disp_ico = Label::new(Some("🖥"));
        disp_ico.add_css_class("qs-icon");
        let disp_info_col = GtkBox::new(Orientation::Vertical, 0);
        disp_info_col.set_hexpand(true);
        let disp_title_lbl = Label::new(Some("Proyektor / Monitor Terhubung"));
        disp_title_lbl.add_css_class("qs-title");
        disp_title_lbl.set_xalign(0.0);
        disp_title_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        let disp_sub_lbl = Label::new(Some("Klik untuk atur Mirror / Extend"));
        disp_sub_lbl.add_css_class("qs-sub");
        disp_sub_lbl.set_xalign(0.0);
        disp_sub_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        disp_info_col.append(&disp_title_lbl);
        disp_info_col.append(&disp_sub_lbl);
        let disp_chev = Label::new(Some("Atur ›"));
        disp_chev.add_css_class("qs-sub");
        disp_inner.append(&disp_ico);
        disp_inner.append(&disp_info_col);
        disp_inner.append(&disp_chev);
        disp_open_btn.set_child(Some(&disp_inner));
        disp_tile.append(&disp_open_btn);
        disp_tile.set_visible(false);
        main_col.append(&disp_tile);

        // 3. Sliders (Volume, Mic, Brightness — ultra-slim compact pills, scroll disabled)
        let sliders_card = GtkBox::new(Orientation::Vertical, 4);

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
        let vol_out_btn = Button::with_label("▾");
        vol_out_btn.add_css_class("slider-icon-btn");
        vol_out_btn.set_cursor_from_name(Some("pointer"));
        vol_out_btn.set_tooltip_text(Some("Pilih Perangkat Output Audio (Speaker / Headset / HDMI)"));
        vol_row.append(&vol_mute_btn);
        vol_row.append(&vol_scale);
        vol_row.append(&vol_val);
        vol_row.append(&vol_out_btn);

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
        clear_notifs_btn.set_cursor_from_name(Some("pointer"));
        let clr_cb = cb.on_clear_notifs.clone();
        clear_notifs_btn.connect_clicked(move |_| clr_cb());
        notif_hdr.append(&notif_sec);
        notif_hdr.append(&clear_notifs_btn);
        main_col.append(&notif_hdr);

        let notif_hist_box = GtkBox::new(Orientation::Vertical, 4);
        main_col.append(&notif_hist_box);

        // === PAGE 2: WI-FI SCANNER + SHARE QR + SCAN QR ===
        let wifi_page = GtkBox::new(Orientation::Vertical, 6);
        let wf_hdr = GtkBox::new(Orientation::Horizontal, 5);
        let wf_back = Button::with_label("← Kembali");
        wf_back.add_css_class("pill-btn");
        wf_back.set_cursor_from_name(Some("pointer"));
        let wf_title = Label::new(Some("Wi-Fi"));
        wf_title.add_css_class("notif-title");
        wf_title.set_hexpand(true);
        wf_title.set_xalign(0.0);

        let wf_share_qr_btn = Button::with_label("📱 Share QR");
        wf_share_qr_btn.add_css_class("pill-btn");
        wf_share_qr_btn.add_css_class("active");
        wf_share_qr_btn.set_cursor_from_name(Some("pointer"));
        wf_share_qr_btn.set_tooltip_text(Some("Tampilkan QR Wi-Fi yang sedang terhubung"));

        let wf_scan_qr_btn = Button::with_label("📷 Scan QR");
        wf_scan_qr_btn.add_css_class("pill-btn");
        wf_scan_qr_btn.add_css_class("success");
        wf_scan_qr_btn.set_cursor_from_name(Some("pointer"));
        wf_scan_qr_btn.set_tooltip_text(Some("Scan QR Wi-Fi lewat kamera atau layar"));

        let wf_rescan = Button::with_label("↻");
        wf_rescan.add_css_class("icon-btn");
        wf_rescan.set_cursor_from_name(Some("pointer"));
        wf_rescan.set_tooltip_text(Some("Pindai ulang jaringan Wi-Fi"));

        wf_hdr.append(&wf_back);
        wf_hdr.append(&wf_title);
        wf_hdr.append(&wf_share_qr_btn);
        wf_hdr.append(&wf_scan_qr_btn);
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
        wf_scroll.set_min_content_height(0);
        wf_scroll.set_propagate_natural_height(false);
        wf_scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
        let wf_list = GtkBox::new(Orientation::Vertical, 4);
        wf_scroll.set_child(Some(&wf_list));
        wifi_page.append(&wf_scroll);

        // === PAGE 2B: SHARE WI-FI QR ===
        let qr_share_page = GtkBox::new(Orientation::Vertical, 8);
        let qrs_hdr = GtkBox::new(Orientation::Horizontal, 6);
        let qrs_back = Button::with_label("← Wi-Fi");
        qrs_back.add_css_class("pill-btn");
        qrs_back.set_cursor_from_name(Some("pointer"));
        let qrs_title = Label::new(Some("Bagikan QR Wi-Fi"));
        qrs_title.add_css_class("notif-title");
        qrs_title.set_hexpand(true);
        qrs_title.set_xalign(0.0);
        qrs_hdr.append(&qrs_back);
        qrs_hdr.append(&qrs_title);
        qr_share_page.append(&qrs_hdr);

        let qrs_status = Label::new(Some("Memuat QR Wi-Fi aktif..."));
        qrs_status.add_css_class("sub-label");
        qrs_status.set_halign(Align::Center);
        qr_share_page.append(&qrs_status);

        let qrs_body = GtkBox::new(Orientation::Horizontal, 14);
        qrs_body.set_halign(Align::Center);
        qrs_body.set_valign(Align::Center);
        qrs_body.set_vexpand(true);

        let qr_white_card = GtkBox::new(Orientation::Vertical, 0);
        qr_white_card.add_css_class("qr-white-card");
        qr_white_card.set_halign(Align::Center);
        qr_white_card.set_valign(Align::Center);
        let qr_share_img = Image::new();
        qr_share_img.set_pixel_size(154);
        qr_white_card.append(&qr_share_img);

        let qrs_info_col = GtkBox::new(Orientation::Vertical, 6);
        qrs_info_col.set_valign(Align::Center);
        let qrs_ssid_lbl = Label::new(Some(""));
        qrs_ssid_lbl.add_css_class("music-title");
        qrs_ssid_lbl.set_xalign(0.0);
        qrs_ssid_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        qrs_ssid_lbl.set_max_width_chars(20);

        let qrs_sec_lbl = Label::new(Some("WPA"));
        qrs_sec_lbl.add_css_class("time-chip");
        qrs_sec_lbl.set_halign(Align::Start);

        let qrs_pw_lbl = Label::new(Some("••••••••"));
        qrs_pw_lbl.add_css_class("notif-body");
        qrs_pw_lbl.set_xalign(0.0);
        qrs_pw_lbl.set_selectable(true);

        let qrs_btns = GtkBox::new(Orientation::Horizontal, 5);
        let qrs_toggle_pw = Button::with_label("👁 Lihat");
        qrs_toggle_pw.add_css_class("pill-btn");
        qrs_toggle_pw.set_cursor_from_name(Some("pointer"));
        let qrs_copy_pw = Button::with_label("📋 Salin");
        qrs_copy_pw.add_css_class("pill-btn");
        qrs_copy_pw.add_css_class("primary");
        qrs_copy_pw.set_cursor_from_name(Some("pointer"));
        qrs_btns.append(&qrs_toggle_pw);
        qrs_btns.append(&qrs_copy_pw);

        let qrs_hint = Label::new(Some("Scan dari kamera HP untuk\nlangsung terhubung ke Wi-Fi."));
        qrs_hint.add_css_class("sub-label");
        qrs_hint.set_xalign(0.0);

        qrs_info_col.append(&qrs_ssid_lbl);
        qrs_info_col.append(&qrs_sec_lbl);
        qrs_info_col.append(&qrs_pw_lbl);
        qrs_info_col.append(&qrs_btns);
        qrs_info_col.append(&qrs_hint);

        qrs_body.append(&qr_white_card);
        qrs_body.append(&qrs_info_col);
        qrs_body.set_visible(false);
        qr_share_page.append(&qrs_body);

        let current_creds: Rc<RefCell<Option<WifiCredentials>>> = Rc::new(RefCell::new(None));
        let pw_revealed: Rc<RefCell<bool>> = Rc::new(RefCell::new(false));

        // === PAGE 2C: SCAN WI-FI QR (LIVE WEBCAM + SCREEN AREA) ===
        let qr_scan_page = GtkBox::new(Orientation::Vertical, 6);
        let qrsc_hdr = GtkBox::new(Orientation::Horizontal, 5);
        let qrsc_back = Button::with_label("← Wi-Fi");
        qrsc_back.add_css_class("pill-btn");
        qrsc_back.set_cursor_from_name(Some("pointer"));
        let qrsc_title = Label::new(Some("Scan QR Wi-Fi"));
        qrsc_title.add_css_class("notif-title");
        qrsc_title.set_hexpand(true);
        qrsc_title.set_xalign(0.0);
        let qrsc_screen_btn = Button::with_label("✂ Scan Layar");
        qrsc_screen_btn.add_css_class("pill-btn");
        qrsc_screen_btn.add_css_class("active");
        qrsc_screen_btn.set_cursor_from_name(Some("pointer"));
        qrsc_screen_btn.set_tooltip_text(Some("Pilih area QR code di layar dengan mouse"));
        qrsc_hdr.append(&qrsc_back);
        qrsc_hdr.append(&qrsc_title);
        qrsc_hdr.append(&qrsc_screen_btn);
        qr_scan_page.append(&qrsc_hdr);

        let cam_surface: Rc<RefCell<Option<cairo::ImageSurface>>> = Rc::new(RefCell::new(None));
        let cam_frame = GtkBox::new(Orientation::Vertical, 0);
        cam_frame.add_css_class("qr-cam-frame");
        cam_frame.set_halign(Align::Center);
        cam_frame.set_valign(Align::Center);
        cam_frame.set_overflow(Overflow::Hidden);

        let cam_canvas = DrawingArea::new();
        cam_canvas.set_content_width(248);
        cam_canvas.set_content_height(174);
        cam_canvas.set_size_request(248, 174);
        cam_canvas.set_hexpand(false);
        cam_canvas.set_vexpand(false);
        {
            let surf_rc = cam_surface.clone();
            cam_canvas.set_draw_func(move |_, cr, w, h| {
                let wf = w as f64;
                let hf = h as f64;
                if let Some(ref surf) = *surf_rc.borrow() {
                    let sw = surf.width() as f64;
                    let sh = surf.height() as f64;
                    if sw > 0.0 && sh > 0.0 {
                        let scale = (wf / sw).max(hf / sh);
                        let dx = (wf - sw * scale) / 2.0;
                        let dy = (hf - sh * scale) / 2.0;
                        let _ = cr.save();
                        cr.translate(dx, dy);
                        cr.scale(scale, scale);
                        let _ = cr.set_source_surface(surf, 0.0, 0.0);
                        let _ = cr.paint();
                        let _ = cr.restore();
                    }
                } else {
                    cr.set_source_rgb(0.06, 0.08, 0.13);
                    let _ = cr.paint();
                }

                // Glowing cyan corner scanner reticle
                let box_sz = hf.min(wf) * 0.64;
                let x0 = (wf - box_sz) / 2.0;
                let y0 = (hf - box_sz) / 2.0;
                let x1 = x0 + box_sz;
                let y1 = y0 + box_sz;
                let arm = 18.0;

                cr.set_source_rgba(0.22, 0.74, 0.97, 0.92);
                cr.set_line_width(2.5);
                cr.set_line_cap(cairo::LineCap::Round);

                // Top-left
                cr.move_to(x0, y0 + arm);
                cr.line_to(x0, y0);
                cr.line_to(x0 + arm, y0);
                // Top-right
                cr.move_to(x1 - arm, y0);
                cr.line_to(x1, y0);
                cr.line_to(x1, y0 + arm);
                // Bottom-left
                cr.move_to(x0, y1 - arm);
                cr.line_to(x0, y1);
                cr.line_to(x0 + arm, y1);
                // Bottom-right
                cr.move_to(x1 - arm, y1);
                cr.line_to(x1, y1);
                cr.line_to(x1, y1 - arm);
                let _ = cr.stroke();
            });
        }
        cam_frame.append(&cam_canvas);
        qr_scan_page.append(&cam_frame);

        let qrsc_status = Label::new(Some("Arahkan QR Wi-Fi ke kamera atau klik Scan Layar"));
        qrsc_status.add_css_class("sub-label");
        qrsc_status.set_halign(Align::Center);
        qrsc_status.set_wrap(true);
        qrsc_status.set_max_width_chars(46);
        qr_scan_page.append(&qrsc_status);

        let qrsc_actions = GtkBox::new(Orientation::Horizontal, 6);
        qrsc_actions.set_halign(Align::Center);
        let cam_toggle_btn = Button::with_label("📷 Mulai Kamera");
        cam_toggle_btn.add_css_class("pill-btn");
        cam_toggle_btn.add_css_class("primary");
        cam_toggle_btn.set_cursor_from_name(Some("pointer"));
        let qrsc_copy_btn = Button::with_label("📋 Salin Hasil");
        qrsc_copy_btn.add_css_class("pill-btn");
        qrsc_copy_btn.set_cursor_from_name(Some("pointer"));
        qrsc_copy_btn.set_visible(false);
        qrsc_actions.append(&cam_toggle_btn);
        qrsc_actions.append(&qrsc_copy_btn);
        qr_scan_page.append(&qrsc_actions);

        let last_scanned_text: Rc<RefCell<String>> = Rc::new(RefCell::new(String::new()));

        // === PAGE 3: BLUETOOTH DEVICES ===
        let bt_page = GtkBox::new(Orientation::Vertical, 6);
        let bt_p_hdr = GtkBox::new(Orientation::Horizontal, 6);
        let bt_back = Button::with_label("← Kembali");
        bt_back.add_css_class("pill-btn");
        bt_back.set_cursor_from_name(Some("pointer"));
        let bt_p_title = Label::new(Some("Perangkat Bluetooth"));
        bt_p_title.add_css_class("notif-title");
        bt_p_title.set_hexpand(true);
        bt_p_title.set_xalign(0.0);
        let bt_refresh_btn = Button::with_label("↻");
        bt_refresh_btn.add_css_class("icon-btn");
        bt_refresh_btn.set_cursor_from_name(Some("pointer"));
        bt_p_hdr.append(&bt_back);
        bt_p_hdr.append(&bt_p_title);
        bt_p_hdr.append(&bt_refresh_btn);
        bt_page.append(&bt_p_hdr);

        let bt_scroll = ScrolledWindow::new();
        bt_scroll.set_vexpand(true);
        bt_scroll.set_min_content_height(0);
        bt_scroll.set_propagate_natural_height(false);
        bt_scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
        let bt_list_box = GtkBox::new(Orientation::Vertical, 5);
        bt_scroll.set_child(Some(&bt_list_box));
        bt_page.append(&bt_scroll);

        // === PAGE 4: DISPLAY & PROYEKTOR ===
        let disp_page = GtkBox::new(Orientation::Vertical, 7);
        let dp_hdr = GtkBox::new(Orientation::Horizontal, 6);
        let dp_back = Button::with_label("← Kembali");
        dp_back.add_css_class("pill-btn");
        dp_back.set_cursor_from_name(Some("pointer"));
        let dp_title = Label::new(Some("Display & Proyektor"));
        dp_title.add_css_class("notif-title");
        dp_title.set_hexpand(true);
        dp_title.set_xalign(0.0);
        let dp_refresh_btn = Button::with_label("↻");
        dp_refresh_btn.add_css_class("icon-btn");
        dp_refresh_btn.set_cursor_from_name(Some("pointer"));
        dp_hdr.append(&dp_back);
        dp_hdr.append(&dp_title);
        dp_hdr.append(&dp_refresh_btn);
        disp_page.append(&dp_hdr);

        let disp_outputs_box = GtkBox::new(Orientation::Horizontal, 5);
        disp_page.append(&disp_outputs_box);

        let disp_status_lbl = Label::new(Some("Pilih mode layar / proyektor:"));
        disp_status_lbl.add_css_class("sub-label");
        disp_status_lbl.set_xalign(0.0);
        disp_page.append(&disp_status_lbl);

        // Mode cards 2x2 + Projector Only
        let dm_row1 = GtkBox::new(Orientation::Horizontal, 6);
        dm_row1.set_homogeneous(true);
        let btn_dm_laptop = Button::with_label("💻 Laptop Saja");
        let btn_dm_mirror = Button::with_label("🔄 Mirror / Duplikat");
        dm_row1.append(&btn_dm_laptop);
        dm_row1.append(&btn_dm_mirror);

        let dm_row2 = GtkBox::new(Orientation::Horizontal, 6);
        dm_row2.set_homogeneous(true);
        let btn_dm_ext_r = Button::with_label("➡ Extend Kanan");
        let btn_dm_ext_l = Button::with_label("⬅ Extend Kiri");
        dm_row2.append(&btn_dm_ext_r);
        dm_row2.append(&btn_dm_ext_l);

        let btn_dm_proj = Button::with_label("📽 Proyektor / Eksternal Saja");

        for b in [
            &btn_dm_laptop,
            &btn_dm_mirror,
            &btn_dm_ext_r,
            &btn_dm_ext_l,
            &btn_dm_proj,
        ] {
            b.add_css_class("display-mode-btn");
            b.set_cursor_from_name(Some("pointer"));
        }

        disp_page.append(&dm_row1);
        disp_page.append(&dm_row2);
        disp_page.append(&btn_dm_proj);

        let disp_profiles_box = GtkBox::new(Orientation::Horizontal, 5);
        disp_page.append(&disp_profiles_box);

        let dp_footer = GtkBox::new(Orientation::Horizontal, 6);
        let dp_auto_btn = Button::with_label("⚡ Auto (autorandr)");
        dp_auto_btn.add_css_class("pill-btn");
        dp_auto_btn.set_hexpand(true);
        dp_auto_btn.set_cursor_from_name(Some("pointer"));
        let disp_arandr_btn = Button::with_label("⚙ Buka ARandR");
        disp_arandr_btn.add_css_class("pill-btn");
        disp_arandr_btn.add_css_class("active");
        disp_arandr_btn.set_cursor_from_name(Some("pointer"));
        dp_footer.append(&dp_auto_btn);
        dp_footer.append(&disp_arandr_btn);
        disp_page.append(&dp_footer);

        let disp_mode_btns = vec![
            ("laptop".to_string(), btn_dm_laptop.clone()),
            ("mirror".to_string(), btn_dm_mirror.clone()),
            ("extend".to_string(), btn_dm_ext_r.clone()),
            ("external".to_string(), btn_dm_proj.clone()),
        ];

        // === PAGE 5A: AUDIO OUTPUT SWITCHER ===
        let audio_page = GtkBox::new(Orientation::Vertical, 6);
        let ao_hdr = GtkBox::new(Orientation::Horizontal, 6);
        let ao_back = Button::with_label("← Kembali");
        ao_back.add_css_class("pill-btn");
        ao_back.set_cursor_from_name(Some("pointer"));
        let ao_title = Label::new(Some("Output Audio"));
        ao_title.add_css_class("notif-title");
        ao_title.set_hexpand(true);
        ao_title.set_xalign(0.0);
        let ao_refresh_btn = Button::with_label("↻");
        ao_refresh_btn.add_css_class("icon-btn");
        ao_refresh_btn.set_cursor_from_name(Some("pointer"));
        ao_hdr.append(&ao_back);
        ao_hdr.append(&ao_title);
        ao_hdr.append(&ao_refresh_btn);
        audio_page.append(&ao_hdr);

        let ao_scroll = ScrolledWindow::new();
        ao_scroll.set_vexpand(true);
        ao_scroll.set_min_content_height(0);
        ao_scroll.set_propagate_natural_height(false);
        ao_scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
        let audio_list_box = GtkBox::new(Orientation::Vertical, 5);
        ao_scroll.set_child(Some(&audio_list_box));
        audio_page.append(&ao_scroll);

        // === PAGE 5B: UNIFIED CAPTURE (SCREENSHOT + REKAM LAYAR) ===
        let rec_page = GtkBox::new(Orientation::Vertical, 7);
        let rp_hdr = GtkBox::new(Orientation::Horizontal, 6);
        let rp_back = Button::with_label("← Kembali");
        rp_back.add_css_class("pill-btn");
        rp_back.set_cursor_from_name(Some("pointer"));

        let cap_tabs = GtkBox::new(Orientation::Horizontal, 3);
        cap_tabs.add_css_class("seg-bar");
        cap_tabs.set_hexpand(true);
        cap_tabs.set_homogeneous(true);
        let cap_tab_ss_btn = Button::with_label("📷 Screenshot");
        cap_tab_ss_btn.add_css_class("day-btn");
        cap_tab_ss_btn.add_css_class("active");
        cap_tab_ss_btn.set_cursor_from_name(Some("pointer"));
        let cap_tab_rec_btn = Button::with_label("⏺ Rekam");
        cap_tab_rec_btn.add_css_class("day-btn");
        cap_tab_rec_btn.set_cursor_from_name(Some("pointer"));
        cap_tabs.append(&cap_tab_ss_btn);
        cap_tabs.append(&cap_tab_rec_btn);

        let rp_folder_btn = Button::with_label("📂");
        rp_folder_btn.add_css_class("icon-btn");
        rp_folder_btn.set_cursor_from_name(Some("pointer"));
        rp_folder_btn.set_tooltip_text(Some("Buka Folder Hasil Capture"));
        rp_hdr.append(&rp_back);
        rp_hdr.append(&cap_tabs);
        rp_hdr.append(&rp_folder_btn);
        rec_page.append(&rp_hdr);

        let cap_stack = Stack::new();
        cap_stack.set_hhomogeneous(false);
        cap_stack.set_vhomogeneous(false);
        cap_stack.set_vexpand(true);
        rec_page.append(&cap_stack);

        // --- TAB 1: QUICK SCREENSHOT ---
        let ss_tab = GtkBox::new(Orientation::Vertical, 7);
        let ss_status_lbl = Label::new(Some("Otomatis disalin ke clipboard (Ctrl+V) & disimpan PNG"));
        ss_status_lbl.add_css_class("sub-label");
        ss_status_lbl.set_xalign(0.0);
        ss_status_lbl.set_wrap(true);
        ss_tab.append(&ss_status_lbl);

        let ss_delay_secs: Rc<RefCell<u64>> = Rc::new(RefCell::new(0));
        let ss_delay_row = GtkBox::new(Orientation::Horizontal, 6);
        let ss_delay_lbl = Label::new(Some("JEDA TIMER:"));
        ss_delay_lbl.add_css_class("section-title");
        ss_delay_lbl.set_hexpand(true);
        ss_delay_lbl.set_xalign(0.0);
        let btn_ss_d0 = Button::with_label("⚡ Langsung");
        btn_ss_d0.add_css_class("day-btn");
        btn_ss_d0.add_css_class("active");
        btn_ss_d0.set_cursor_from_name(Some("pointer"));
        let btn_ss_d3 = Button::with_label("⏱ 3 Detik");
        btn_ss_d3.add_css_class("day-btn");
        btn_ss_d3.set_cursor_from_name(Some("pointer"));
        ss_delay_row.append(&ss_delay_lbl);
        ss_delay_row.append(&btn_ss_d0);
        ss_delay_row.append(&btn_ss_d3);
        ss_tab.append(&ss_delay_row);

        let ss_btns_row = GtkBox::new(Orientation::Horizontal, 8);
        ss_btns_row.set_homogeneous(true);
        let btn_ss_area = Button::with_label("✂ Screenshot Area");
        btn_ss_area.add_css_class("display-mode-btn");
        btn_ss_area.add_css_class("active");
        btn_ss_area.set_cursor_from_name(Some("pointer"));
        let btn_ss_full = Button::with_label("🖥 Layar Penuh");
        btn_ss_full.add_css_class("display-mode-btn");
        btn_ss_full.set_cursor_from_name(Some("pointer"));
        ss_btns_row.append(&btn_ss_area);
        ss_btns_row.append(&btn_ss_full);
        ss_tab.append(&ss_btns_row);

        let ss_open_dir_btn = Button::with_label("📂 Buka ~/Pictures/Screenshots");
        ss_open_dir_btn.add_css_class("pill-btn");
        ss_open_dir_btn.set_cursor_from_name(Some("pointer"));
        ss_tab.append(&ss_open_dir_btn);

        // --- TAB 2: REKAM LAYAR ---
        let rec_tab = GtkBox::new(Orientation::Vertical, 7);

        let init_rec_dir = screen_recorder::short_display_path(
            &screen_recorder::recordings_dir().to_string_lossy(),
        );
        let rec_page_status = Label::new(Some("Siap merekam layar (MP4 H.264)"));
        rec_page_status.add_css_class("sub-label");
        rec_page_status.set_xalign(0.0);
        rec_page_status.set_wrap(true);
        rec_tab.append(&rec_page_status);

        // Save location picker row (choose folder directly before recording!)
        let rec_dir_row = GtkBox::new(Orientation::Horizontal, 6);
        rec_dir_row.add_css_class("flat-row");
        rec_dir_row.set_valign(Align::Center);
        let rec_dir_col = GtkBox::new(Orientation::Vertical, 0);
        rec_dir_col.set_hexpand(true);
        let rec_dir_cap = Label::new(Some("FOLDER SIMPAN"));
        rec_dir_cap.add_css_class("section-title");
        rec_dir_cap.set_xalign(0.0);
        let rec_dir_lbl = Label::new(Some(&init_rec_dir));
        rec_dir_lbl.add_css_class("notif-body");
        rec_dir_lbl.set_xalign(0.0);
        rec_dir_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::Start);
        rec_dir_col.append(&rec_dir_cap);
        rec_dir_col.append(&rec_dir_lbl);
        let btn_pick_dir = Button::with_label("📁 Pilih Folder");
        btn_pick_dir.add_css_class("pill-btn");
        btn_pick_dir.add_css_class("active");
        btn_pick_dir.set_cursor_from_name(Some("pointer"));
        btn_pick_dir.set_tooltip_text(Some("Pilih folder tujuan penyimpanan video sebelum merekam"));
        rec_dir_row.append(&rec_dir_col);
        rec_dir_row.append(&btn_pick_dir);
        rec_tab.append(&rec_dir_row);

        // Audio source selector pills
        let rec_audio_mode: Rc<RefCell<RecordAudioMode>> =
            Rc::new(RefCell::new(RecordAudioMode::System));
        let rec_fps: Rc<RefCell<u32>> = Rc::new(RefCell::new(30));

        let aud_lbl = Label::new(Some("SUMBER AUDIO"));
        aud_lbl.add_css_class("section-title");
        aud_lbl.set_xalign(0.0);
        rec_tab.append(&aud_lbl);

        let aud_row = GtkBox::new(Orientation::Horizontal, 3);
        aud_row.add_css_class("seg-bar");
        aud_row.set_homogeneous(true);
        let btn_aud_none = Button::with_label("🔇 Tanpa");
        let btn_aud_sys = Button::with_label("🔊 Sistem");
        let btn_aud_mic = Button::with_label("🎤 Mic");
        let btn_aud_both = Button::with_label("🔊+🎤 Semua");
        let aud_btns = Rc::new(vec![
            (RecordAudioMode::None, btn_aud_none.clone()),
            (RecordAudioMode::System, btn_aud_sys.clone()),
            (RecordAudioMode::Mic, btn_aud_mic.clone()),
            (RecordAudioMode::Both, btn_aud_both.clone()),
        ]);
        for (mode, b) in aud_btns.iter() {
            b.add_css_class("day-btn");
            if *mode == RecordAudioMode::System {
                b.add_css_class("active");
            }
            b.set_cursor_from_name(Some("pointer"));
            aud_row.append(b);
        }
        rec_tab.append(&aud_row);

        // FPS + Auto-DND compact row
        let fps_row = GtkBox::new(Orientation::Horizontal, 5);
        let fps_lbl = Label::new(Some("FPS:"));
        fps_lbl.add_css_class("section-title");
        fps_lbl.set_xalign(0.0);
        let btn_fps_30 = Button::with_label("30");
        btn_fps_30.add_css_class("day-btn");
        btn_fps_30.add_css_class("active");
        btn_fps_30.set_cursor_from_name(Some("pointer"));
        let btn_fps_60 = Button::with_label("60");
        btn_fps_60.add_css_class("day-btn");
        btn_fps_60.set_cursor_from_name(Some("pointer"));
        let fps_sp = GtkBox::new(Orientation::Horizontal, 0);
        fps_sp.set_hexpand(true);
        let auto_dnd_btn = Button::with_label("🔕 Auto-DND: Aktif");
        auto_dnd_btn.add_css_class("day-btn");
        auto_dnd_btn.add_css_class("active");
        auto_dnd_btn.set_cursor_from_name(Some("pointer"));
        auto_dnd_btn.set_tooltip_text(Some(
            "Otomatis aktifkan Do Not Disturb saat merekam layar atau presentasi proyektor",
        ));
        fps_row.append(&fps_lbl);
        fps_row.append(&btn_fps_30);
        fps_row.append(&btn_fps_60);
        fps_row.append(&fps_sp);
        fps_row.append(&auto_dnd_btn);
        rec_tab.append(&fps_row);

        // Start Recording buttons (Full screen vs Area selection)
        let rec_start_box = GtkBox::new(Orientation::Horizontal, 8);
        rec_start_box.set_homogeneous(true);
        let btn_rec_full = Button::with_label("🖥 Rekam Layar Penuh");
        btn_rec_full.add_css_class("display-mode-btn");
        btn_rec_full.add_css_class("active");
        btn_rec_full.set_cursor_from_name(Some("pointer"));
        let btn_rec_area = Button::with_label("✂ Rekam Area Pilihan");
        btn_rec_area.add_css_class("display-mode-btn");
        btn_rec_area.set_cursor_from_name(Some("pointer"));
        rec_start_box.append(&btn_rec_full);
        rec_start_box.append(&btn_rec_area);
        rec_tab.append(&rec_start_box);

        // Stop Recording button (shown when recording is active!)
        let rec_stop_btn = Button::with_label("⏹ Stop & Simpan Rekaman (00:00)");
        rec_stop_btn.add_css_class("rec-stop-btn");
        rec_stop_btn.set_cursor_from_name(Some("pointer"));
        rec_stop_btn.set_visible(false);
        rec_tab.append(&rec_stop_btn);

        // Bottom row: Play last video + Open recordings folder
        let rp_footer = GtkBox::new(Orientation::Horizontal, 6);
        let rec_play_last_btn = Button::with_label("▶ Putar Rekaman Terakhir");
        rec_play_last_btn.add_css_class("pill-btn");
        rec_play_last_btn.add_css_class("success");
        rec_play_last_btn.set_hexpand(true);
        rec_play_last_btn.set_cursor_from_name(Some("pointer"));
        rec_play_last_btn.set_visible(false);
        let rp_open_dir_btn = Button::with_label("📂 Buka Folder Simpan");
        rp_open_dir_btn.add_css_class("pill-btn");
        rp_open_dir_btn.set_hexpand(true);
        rp_open_dir_btn.set_cursor_from_name(Some("pointer"));
        rp_footer.append(&rec_play_last_btn);
        rp_footer.append(&rp_open_dir_btn);
        rec_tab.append(&rp_footer);

        // === PAGE 5C: MINI CLIPBOARD HISTORY ===
        let clip_page = GtkBox::new(Orientation::Vertical, 6);
        let cl_hdr = GtkBox::new(Orientation::Horizontal, 6);
        let cl_back = Button::with_label("← Kembali");
        cl_back.add_css_class("pill-btn");
        cl_back.set_cursor_from_name(Some("pointer"));
        let cl_title = Label::new(Some("Riwayat Clipboard"));
        cl_title.add_css_class("notif-title");
        cl_title.set_hexpand(true);
        cl_title.set_xalign(0.0);
        let cl_clear_btn = Button::with_label("🗑 Bersihkan");
        cl_clear_btn.add_css_class("pill-btn");
        cl_clear_btn.add_css_class("danger");
        cl_clear_btn.set_cursor_from_name(Some("pointer"));
        cl_hdr.append(&cl_back);
        cl_hdr.append(&cl_title);
        cl_hdr.append(&cl_clear_btn);
        clip_page.append(&cl_hdr);

        let clip_status_lbl = Label::new(Some("Klik item untuk salin ulang (maks 15 • tersimpan di RAM)"));
        clip_status_lbl.add_css_class("sub-label");
        clip_status_lbl.set_xalign(0.0);
        clip_page.append(&clip_status_lbl);

        let cl_scroll = ScrolledWindow::new();
        cl_scroll.set_vexpand(true);
        cl_scroll.set_min_content_height(0);
        cl_scroll.set_propagate_natural_height(false);
        cl_scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
        let clip_list_box = GtkBox::new(Orientation::Vertical, 4);
        cl_scroll.set_child(Some(&clip_list_box));
        clip_page.append(&cl_scroll);

        cap_stack.add_named(&ss_tab, Some("ss"));
        cap_stack.add_named(&rec_tab, Some("rec"));
        cap_stack.set_visible_child_name("ss");

        stack.add_named(&scroll, Some("main"));
        stack.add_named(&wifi_page, Some("wifi"));
        stack.add_named(&qr_share_page, Some("wifi_qr_share"));
        stack.add_named(&qr_scan_page, Some("wifi_qr_scan"));
        stack.add_named(&bt_page, Some("bluetooth"));
        stack.add_named(&audio_page, Some("audio_out"));
        stack.add_named(&clip_page, Some("clipboard"));
        stack.add_named(&disp_page, Some("display"));
        stack.add_named(&rec_page, Some("recorder"));
        stack.set_visible_child_name("main");

        // --- Helper: Stop Webcam Cleanly (LED off immediately!) ---
        let stop_webcam: Rc<dyn Fn()> = {
            let cs = cam_stop.clone();
            let cr = cam_running.clone();
            let btn = cam_toggle_btn.clone();
            Rc::new(move || {
                if let Some(flag) = cs.borrow_mut().take() {
                    flag.store(true, Ordering::Relaxed);
                }
                *cr.borrow_mut() = false;
                btn.set_label("📷 Mulai Kamera");
            })
        };

        // --- Unified handler for decoded QR result (Webcam or Screen Area) ---
        let handle_qr_result: Rc<dyn Fn(QrScanResult)> = {
            let st_lbl = qrsc_status.clone();
            let copy_b = qrsc_copy_btn.clone();
            let last_txt = last_scanned_text.clone();
            let req_ref = cb.on_request_refresh.clone();
            let st_stack = stack.clone();
            Rc::new(move |res| match res {
                QrScanResult::Wifi(w) => {
                    copy_b.set_visible(false);
                    st_lbl.set_text(&format!(
                        "✓ Wi-Fi terdeteksi: {} — Menyambungkan...",
                        w.ssid
                    ));
                    let ssid = w.ssid.clone();
                    let pass = w.password.clone();
                    let (tx, rx) = std::sync::mpsc::channel();
                    std::thread::spawn(move || {
                        let _ = tx.send(network::connect_wifi(&ssid, pass.as_deref()));
                    });
                    let st2 = st_lbl.clone();
                    let req2 = req_ref.clone();
                    let s2 = w.ssid.clone();
                    let stack2 = st_stack.clone();
                    glib::timeout_add_local(std::time::Duration::from_millis(120), move || {
                        if let Ok(r) = rx.try_recv() {
                            match r {
                                Ok(()) => {
                                    st2.set_text(&format!("✓ Berhasil terhubung ke {}!", s2));
                                    req2();
                                    let stack3 = stack2.clone();
                                    glib::timeout_add_local_once(
                                        std::time::Duration::from_millis(1100),
                                        move || {
                                            if stack3.visible_child_name().as_deref()
                                                == Some("wifi_qr_scan")
                                            {
                                                stack3.set_visible_child_name("wifi");
                                            }
                                        },
                                    );
                                }
                                Err(e) => {
                                    st2.set_text(&format!("Gagal konek ke {}: {}", s2, e));
                                }
                            }
                            return glib::ControlFlow::Break;
                        }
                        glib::ControlFlow::Continue
                    });
                }
                QrScanResult::Text(txt) => {
                    *last_txt.borrow_mut() = txt.clone();
                    let preview = if txt.chars().count() > 72 {
                        format!("{}...", txt.chars().take(72).collect::<String>())
                    } else {
                        txt
                    };
                    st_lbl.set_text(&format!("QR Teks: {}", preview));
                    copy_b.set_visible(true);
                }
            })
        };

        // --- Helper: Start Live Webcam Scanner ---
        let start_webcam: Rc<dyn Fn()> = {
            let stop_prev = stop_webcam.clone();
            let cs = cam_stop.clone();
            let cr = cam_running.clone();
            let surf_rc = cam_surface.clone();
            let canvas = cam_canvas.clone();
            let st_lbl = qrsc_status.clone();
            let btn = cam_toggle_btn.clone();
            let copy_b = qrsc_copy_btn.clone();
            let on_res = handle_qr_result.clone();
            Rc::new(move || {
                stop_prev();
                copy_b.set_visible(false);
                let flag = Arc::new(AtomicBool::new(false));
                *cs.borrow_mut() = Some(flag.clone());
                *cr.borrow_mut() = true;
                btn.set_label("⏹ Stop Kamera");
                st_lbl.set_text("Kamera aktif — Arahkan QR Wi-Fi ke lensa...");

                let rx = qr_wifi::start_webcam_scanner(flag.clone());
                let surf2 = surf_rc.clone();
                let canvas2 = canvas.clone();
                let st2 = st_lbl.clone();
                let stop2 = stop_prev.clone();
                let on_res2 = on_res.clone();

                glib::timeout_add_local(std::time::Duration::from_millis(65), move || {
                    if flag.load(Ordering::Relaxed) {
                        return glib::ControlFlow::Break;
                    }
                    let mut latest_frame: Option<(usize, usize, Vec<u8>)> = None;
                    while let Ok(msg) = rx.try_recv() {
                        match msg {
                            WebcamMsg::Frame { width, height, rgb } => {
                                latest_frame = Some((width, height, rgb));
                            }
                            WebcamMsg::Decoded(res) => {
                                if let Some((w, h, rgb)) = latest_frame.take() {
                                    if let Some(s) = rgb24_to_cairo_surface(w, h, &rgb) {
                                        *surf2.borrow_mut() = Some(s);
                                        canvas2.queue_draw();
                                    }
                                }
                                stop2();
                                on_res2(res);
                                return glib::ControlFlow::Break;
                            }
                            WebcamMsg::Error(err) => {
                                stop2();
                                st2.set_text(&err);
                                return glib::ControlFlow::Break;
                            }
                        }
                    }
                    if let Some((w, h, rgb)) = latest_frame {
                        if let Some(s) = rgb24_to_cairo_surface(w, h, &rgb) {
                            *surf2.borrow_mut() = Some(s);
                            canvas2.queue_draw();
                        }
                    }
                    glib::ControlFlow::Continue
                });
            })
        };

        // Wire QR Share actions
        {
            let st_stack = stack.clone();
            let qrs_st = qrs_status.clone();
            let qrs_bd = qrs_body.clone();
            let qrs_img = qr_share_img.clone();
            let qrs_ssid = qrs_ssid_lbl.clone();
            let qrs_sec = qrs_sec_lbl.clone();
            let qrs_pw = qrs_pw_lbl.clone();
            let qrs_tog = qrs_toggle_pw.clone();
            let creds_rc = current_creds.clone();
            let rev_rc = pw_revealed.clone();
            wf_share_qr_btn.connect_clicked(move |_| {
                st_stack.set_visible_child_name("wifi_qr_share");
                qrs_bd.set_visible(false);
                qrs_st.set_visible(true);
                qrs_st.set_text("Membuat QR Wi-Fi yang terhubung...");
                *rev_rc.borrow_mut() = false;
                qrs_tog.set_label("👁 Lihat");

                let (tx, rx) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    let res = qr_wifi::get_active_wifi_credentials().and_then(|c| {
                        let png = qr_wifi::generate_qr_png(&c.qr_payload)?;
                        Ok((c, png))
                    });
                    let _ = tx.send(res);
                });

                let st2 = qrs_st.clone();
                let bd2 = qrs_bd.clone();
                let img2 = qrs_img.clone();
                let ssid2 = qrs_ssid.clone();
                let sec2 = qrs_sec.clone();
                let pw2 = qrs_pw.clone();
                let creds2 = creds_rc.clone();
                glib::timeout_add_local(std::time::Duration::from_millis(70), move || {
                    if let Ok(res) = rx.try_recv() {
                        match res {
                            Ok((creds, png)) => {
                                let gbytes = glib::Bytes::from(&png);
                                if let Ok(tex) = Texture::from_bytes(&gbytes) {
                                    img2.set_paintable(Some(&tex));
                                    img2.set_pixel_size(154);
                                }
                                ssid2.set_text(&creds.ssid);
                                sec2.set_text(&creds.security);
                                if creds.password.is_empty() {
                                    pw2.set_text("(Tanpa Password)");
                                } else {
                                    pw2.set_text("••••••••••••");
                                }
                                *creds2.borrow_mut() = Some(creds);
                                st2.set_visible(false);
                                bd2.set_visible(true);
                            }
                            Err(e) => {
                                st2.set_text(&e);
                                bd2.set_visible(false);
                            }
                        }
                        return glib::ControlFlow::Break;
                    }
                    glib::ControlFlow::Continue
                });
            });
        }
        {
            let creds_rc = current_creds.clone();
            let rev_rc = pw_revealed.clone();
            let pw_lbl = qrs_pw_lbl.clone();
            qrs_toggle_pw.connect_clicked(move |btn| {
                if let Some(ref c) = *creds_rc.borrow() {
                    if c.password.is_empty() {
                        return;
                    }
                    let mut rev = rev_rc.borrow_mut();
                    *rev = !*rev;
                    if *rev {
                        pw_lbl.set_text(&c.password);
                        btn.set_label("🙈 Sembunyi");
                    } else {
                        pw_lbl.set_text("••••••••••••");
                        btn.set_label("👁 Lihat");
                    }
                }
            });
        }
        {
            let creds_rc = current_creds.clone();
            qrs_copy_pw.connect_clicked(move |btn| {
                if let Some(ref c) = *creds_rc.borrow() {
                    let val = if c.password.is_empty() {
                        c.ssid.clone()
                    } else {
                        c.password.clone()
                    };
                    qr_wifi::copy_to_clipboard(&val);
                    btn.set_label("✓ Disalin!");
                    let b2 = btn.clone();
                    glib::timeout_add_local_once(std::time::Duration::from_millis(1200), move || {
                        b2.set_label("📋 Salin");
                    });
                }
            });
        }
        {
            let st_stack = stack.clone();
            qrs_back.connect_clicked(move |_| {
                st_stack.set_visible_child_name("wifi");
            });
        }

        // Wire QR Scan actions
        {
            let st_stack = stack.clone();
            let start_cam = start_webcam.clone();
            wf_scan_qr_btn.connect_clicked(move |_| {
                st_stack.set_visible_child_name("wifi_qr_scan");
                start_cam();
            });
        }
        {
            let st_stack = stack.clone();
            let stop_cam = stop_webcam.clone();
            qrsc_back.connect_clicked(move |_| {
                stop_cam();
                st_stack.set_visible_child_name("wifi");
            });
        }
        {
            let running = cam_running.clone();
            let start_cam = start_webcam.clone();
            let stop_cam = stop_webcam.clone();
            cam_toggle_btn.connect_clicked(move |_| {
                if *running.borrow() {
                    stop_cam();
                } else {
                    start_cam();
                }
            });
        }
        {
            let last_txt = last_scanned_text.clone();
            qrsc_copy_btn.connect_clicked(move |btn| {
                let txt = last_txt.borrow().clone();
                if !txt.is_empty() {
                    qr_wifi::copy_to_clipboard(&txt);
                    btn.set_label("✓ Disalin!");
                    let b2 = btn.clone();
                    glib::timeout_add_local_once(std::time::Duration::from_millis(1200), move || {
                        b2.set_label("📋 Salin Hasil");
                    });
                }
            });
        }
        {
            let stop_cam = stop_webcam.clone();
            let set_vis = cb.on_set_window_visible.clone();
            let st_lbl = qrsc_status.clone();
            let on_res = handle_qr_result.clone();
            qrsc_screen_btn.connect_clicked(move |_| {
                stop_cam();
                st_lbl.set_text("Drag area QR di layar dengan mouse (Esc untuk batal)...");
                set_vis(false);

                let (tx, rx) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(150));
                    let _ = tx.send(qr_wifi::capture_screen_region_png());
                });

                let set_vis2 = set_vis.clone();
                let st2 = st_lbl.clone();
                let on_res2 = on_res.clone();
                glib::timeout_add_local(std::time::Duration::from_millis(80), move || {
                    if let Ok(res) = rx.try_recv() {
                        set_vis2(true);
                        match res {
                            Ok(png) => {
                                if let Some(raw) = decode_qr_from_png_bytes(&png) {
                                    on_res2(qr_wifi::parse_qr_payload(&raw));
                                } else {
                                    st2.set_text("QR code tidak terdeteksi di area yang dipilih");
                                }
                            }
                            Err(e) => st2.set_text(&e),
                        }
                        return glib::ControlFlow::Break;
                    }
                    glib::ControlFlow::Continue
                });
            });
        }

        // --- Wire Wi-Fi scan logic ---
        let selected_ssid: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
        let do_wifi_scan = {
            let list = wf_list.clone();
            let status = wf_status.clone();
            let pw_row = wf_pw_row.clone();
            let sel = selected_ssid.clone();
            let req_ref = cb.on_request_refresh.clone();
            let wfc = wf_count.clone();
            let wfp = wf_pw_open.clone();
            let rs = recalc_size.clone();
            Rc::new(move || {
                status.set_text("Memindai Wi-Fi...");
                *wfc.borrow_mut() = 0;
                rs();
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
                let wfc2 = wfc.clone();
                let wfp2 = wfp.clone();
                let rs2 = rs.clone();
                glib::timeout_add_local(std::time::Duration::from_millis(80), move || {
                    if let Ok(nets) = rx.try_recv() {
                        *wfc2.borrow_mut() = nets.len();
                        status_c.set_text(&format!("Ditemukan {} jaringan", nets.len()));
                        for net in nets {
                            let row = GtkBox::new(Orientation::Horizontal, 6);
                            row.add_css_class("flat-row");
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
                                disc.set_cursor_from_name(Some("pointer"));
                                let r2 = ref_c.clone();
                                let st2 = status_c.clone();
                                disc.connect_clicked(move |_| {
                                    st2.set_text("Memutus koneksi...");
                                    std::thread::spawn(|| {
                                        let _ = network::disconnect_wifi();
                                    });
                                    let r3 = r2.clone();
                                    glib::timeout_add_local_once(
                                        std::time::Duration::from_millis(700),
                                        move || r3(),
                                    );
                                });
                                row.append(&disc);
                            } else {
                                let pick = Button::with_label("Pilih");
                                pick.add_css_class("pill-btn");
                                pick.set_cursor_from_name(Some("pointer"));
                                let ssid_v = net.ssid.clone();
                                let sel2 = sel_c.clone();
                                let pw2 = pw_c.clone();
                                let st2 = status_c.clone();
                                let wfp3 = wfp2.clone();
                                let rs3 = rs2.clone();
                                pick.connect_clicked(move |_| {
                                    *sel2.borrow_mut() = Some(ssid_v.clone());
                                    st2.set_text(&format!("Terpilih: {}", ssid_v));
                                    pw2.set_visible(true);
                                    *wfp3.borrow_mut() = true;
                                    rs3();
                                });
                                row.append(&pick);
                            }
                            list_c.append(&row);
                        }
                        rs2();
                        return glib::ControlFlow::Break;
                    }
                    glib::ControlFlow::Continue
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
            let wfp = wf_pw_open.clone();
            let stop_cam = stop_webcam.clone();
            wf_back.connect_clicked(move |_| {
                stop_cam();
                pw.set_visible(false);
                *wfp.borrow_mut() = false;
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
                glib::timeout_add_local(std::time::Duration::from_millis(120), move || {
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
                        return glib::ControlFlow::Break;
                    }
                    glib::ControlFlow::Continue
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

        // --- Wire Display / Proyektor subpage (conditional banner button) ---
        {
            let st = stack.clone();
            let lock = cb.set_modal_lock.clone();
            let req = cb.on_request_refresh.clone();
            disp_open_btn.connect_clicked(move |_| {
                lock(true);
                st.set_visible_child_name("display");
                req();
            });
        }
        {
            let st = stack.clone();
            let lock = cb.set_modal_lock.clone();
            dp_back.connect_clicked(move |_| {
                lock(false);
                st.set_visible_child_name("main");
            });
        }
        {
            let req = cb.on_request_refresh.clone();
            dp_refresh_btn.connect_clicked(move |_| req());
        }

        for (btn, mode) in [
            (&btn_dm_laptop, DisplayMode::LaptopOnly),
            (&btn_dm_mirror, DisplayMode::Mirror),
            (&btn_dm_ext_r, DisplayMode::ExtendRight),
            (&btn_dm_ext_l, DisplayMode::ExtendLeft),
            (&btn_dm_proj, DisplayMode::ExternalOnly),
        ] {
            let st_lbl = disp_status_lbl.clone();
            let on_chg = cb.on_display_changed.clone();
            btn.connect_clicked(move |_| {
                st_lbl.set_text("Menerapkan mode layar...");
                let (tx, rx) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    let _ = tx.send(display::apply_display_mode(mode));
                });
                let st2 = st_lbl.clone();
                let chg2 = on_chg.clone();
                glib::timeout_add_local(std::time::Duration::from_millis(100), move || {
                    if let Ok(res) = rx.try_recv() {
                        match res {
                            Ok(msg) => {
                                st2.set_text(&format!("✓ {}", msg));
                                chg2();
                            }
                            Err(e) => st2.set_text(&format!("⚠ {}", e)),
                        }
                        return glib::ControlFlow::Break;
                    }
                    glib::ControlFlow::Continue
                });
            });
        }
        {
            let st_lbl = disp_status_lbl.clone();
            let on_chg = cb.on_display_changed.clone();
            dp_auto_btn.connect_clicked(move |_| {
                st_lbl.set_text("Mendeteksi profil autorandr...");
                let (tx, rx) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    let _ = tx.send(display::apply_autorandr_auto());
                });
                let st2 = st_lbl.clone();
                let chg2 = on_chg.clone();
                glib::timeout_add_local(std::time::Duration::from_millis(100), move || {
                    if let Ok(res) = rx.try_recv() {
                        match res {
                            Ok(msg) => {
                                st2.set_text(&format!("✓ {}", msg));
                                chg2();
                            }
                            Err(e) => st2.set_text(&format!("⚠ {}", e)),
                        }
                        return glib::ControlFlow::Break;
                    }
                    glib::ControlFlow::Continue
                });
            });
        }
        {
            let col = cb.on_collapse.clone();
            disp_arandr_btn.connect_clicked(move |_| {
                col();
                display::open_arandr();
            });
        }

        // --- Wire Mini Quick Chips (Night Light, Caffeine, DND, Clipboard), Power Mode & Auto-DND ---
        {
            let f = cb.on_toggle_night_light.clone();
            nl_chip_btn.connect_clicked(move |_| f());
        }
        {
            let f = cb.on_toggle_caffeine.clone();
            caf_chip_btn.connect_clicked(move |_| f());
        }
        {
            let f = cb.on_toggle_dnd.clone();
            dnd_chip_btn.connect_clicked(move |_| f());
        }
        {
            let st = stack.clone();
            let lock = cb.set_modal_lock.clone();
            let ref_cb = cb.on_refresh_clipboard.clone();
            let st_lbl = clip_status_lbl.clone();
            clip_chip_btn.connect_clicked(move |_| {
                st_lbl.set_text("Klik item untuk salin ulang (maks 15 • tersimpan di RAM)");
                lock(true);
                st.set_visible_child_name("clipboard");
                ref_cb();
            });
        }
        {
            let st = stack.clone();
            let lock = cb.set_modal_lock.clone();
            cl_back.connect_clicked(move |_| {
                lock(false);
                st.set_visible_child_name("main");
            });
        }
        {
            let clr = cb.on_clear_clipboard.clone();
            let st_lbl = clip_status_lbl.clone();
            cl_clear_btn.connect_clicked(move |_| {
                clr();
                st_lbl.set_text("Riwayat clipboard dibersihkan");
            });
        }
        for (btn, prof) in [
            (&pwr_saver_btn, "power-saver"),
            (&pwr_bal_btn, "balanced"),
            (&pwr_perf_btn, "performance"),
        ] {
            let f = cb.on_set_power_profile.clone();
            let p = prof.to_string();
            btn.connect_clicked(move |_| f(p.clone()));
        }
        {
            let f = cb.on_toggle_auto_dnd.clone();
            auto_dnd_btn.connect_clicked(move |_| f());
        }

        // --- Wire Audio Output Switcher subpage ---
        {
            let st = stack.clone();
            let lock = cb.set_modal_lock.clone();
            let req = cb.on_request_refresh.clone();
            vol_out_btn.connect_clicked(move |_| {
                lock(true);
                st.set_visible_child_name("audio_out");
                req();
            });
        }
        {
            let st = stack.clone();
            let lock = cb.set_modal_lock.clone();
            ao_back.connect_clicked(move |_| {
                lock(false);
                st.set_visible_child_name("main");
            });
        }
        {
            let req = cb.on_request_refresh.clone();
            ao_refresh_btn.connect_clicked(move |_| req());
        }

        // --- Wire Unified Capture (Screenshot + Rekam Layar) subpage & quick stop ---
        let switch_capture_tab: Rc<dyn Fn(bool)> = {
            let cs = cap_stack.clone();
            let b_ss = cap_tab_ss_btn.clone();
            let b_rec = cap_tab_rec_btn.clone();
            let is_ss = capture_mode_is_ss.clone();
            let rs = recalc_size.clone();
            Rc::new(move |to_ss| {
                *is_ss.borrow_mut() = to_ss;
                if to_ss {
                    cs.set_visible_child_name("ss");
                    b_ss.add_css_class("active");
                    b_rec.remove_css_class("active");
                } else {
                    cs.set_visible_child_name("rec");
                    b_rec.add_css_class("active");
                    b_ss.remove_css_class("active");
                }
                rs();
            })
        };
        {
            let sw = switch_capture_tab.clone();
            cap_tab_ss_btn.connect_clicked(move |_| sw(true));
        }
        {
            let sw = switch_capture_tab.clone();
            cap_tab_rec_btn.connect_clicked(move |_| sw(false));
        }

        // Screenshot delay pills
        {
            let dl = ss_delay_secs.clone();
            let b0 = btn_ss_d0.clone();
            let b3 = btn_ss_d3.clone();
            btn_ss_d0.connect_clicked(move |_| {
                *dl.borrow_mut() = 0;
                b0.add_css_class("active");
                b3.remove_css_class("active");
            });
        }
        {
            let dl = ss_delay_secs.clone();
            let b0 = btn_ss_d0.clone();
            let b3 = btn_ss_d3.clone();
            btn_ss_d3.connect_clicked(move |_| {
                *dl.borrow_mut() = 3;
                b3.add_css_class("active");
                b0.remove_css_class("active");
            });
        }

        // Screenshot Area & Fullscreen triggers
        for (btn, is_area) in [(&btn_ss_area, true), (&btn_ss_full, false)] {
            let dl = ss_delay_secs.clone();
            let st_lbl = ss_status_lbl.clone();
            let set_vis = cb.on_set_window_visible.clone();
            btn.connect_clicked(move |_| {
                let delay = *dl.borrow();
                if is_area {
                    st_lbl.set_text("Drag area layar untuk screenshot (Esc untuk batal)...");
                } else if delay > 0 {
                    st_lbl.set_text(&format!("Mengambil screenshot dalam {} detik...", delay));
                } else {
                    st_lbl.set_text("Mengambil screenshot layar penuh...");
                }
                set_vis(false);

                let (tx, rx) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(160));
                    let _ = tx.send(quick_extras::take_screenshot(is_area, delay));
                });

                let vis2 = set_vis.clone();
                let st2 = st_lbl.clone();
                glib::timeout_add_local(std::time::Duration::from_millis(80), move || {
                    if let Ok(res) = rx.try_recv() {
                        vis2(true);
                        match res {
                            Ok(path) => {
                                let name = std::path::Path::new(&path)
                                    .file_name()
                                    .map(|n| n.to_string_lossy().to_string())
                                    .unwrap_or(path);
                                st2.set_text(&format!("✓ Disalin (Ctrl+V) & disimpan: {}", name));
                            }
                            Err(e) => st2.set_text(&format!("⚠ {}", e)),
                        }
                        return glib::ControlFlow::Break;
                    }
                    glib::ControlFlow::Continue
                });
            });
        }
        {
            let col = cb.on_collapse.clone();
            ss_open_dir_btn.connect_clicked(move |_| {
                col();
                quick_extras::open_screenshots_folder();
            });
        }

        let do_stop_recording: Rc<dyn Fn()> = {
            let st_lbl = rec_page_status.clone();
            let on_rec = cb.on_recorder_changed.clone();
            Rc::new(move || {
                st_lbl.set_text("Menyimpan video MP4...");
                let (tx, rx) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    let _ = tx.send(screen_recorder::stop_recording());
                });
                let st2 = st_lbl.clone();
                let on_r2 = on_rec.clone();
                glib::timeout_add_local(std::time::Duration::from_millis(90), move || {
                    if let Ok(res) = rx.try_recv() {
                        match res {
                            Ok(path) => {
                                let name = std::path::Path::new(&path)
                                    .file_name()
                                    .map(|n| n.to_string_lossy().to_string())
                                    .unwrap_or(path);
                                st2.set_text(&format!("✓ Tersimpan: {}", name));
                            }
                            Err(e) => st2.set_text(&format!("⚠ {}", e)),
                        }
                        on_r2();
                        return glib::ControlFlow::Break;
                    }
                    glib::ControlFlow::Continue
                });
            })
        };

        {
            let st = stack.clone();
            let lock = cb.set_modal_lock.clone();
            let stop_rec = do_stop_recording.clone();
            rec_main_btn.connect_clicked(move |_| {
                if screen_recorder::get_status().is_recording {
                    stop_rec();
                } else {
                    lock(true);
                    st.set_visible_child_name("recorder");
                }
            });
        }
        {
            let st = stack.clone();
            let lock = cb.set_modal_lock.clone();
            let sw = switch_capture_tab.clone();
            rec_arrow.connect_clicked(move |_| {
                lock(true);
                if screen_recorder::get_status().is_recording {
                    sw(false);
                }
                st.set_visible_child_name("recorder");
            });
        }
        {
            let st = stack.clone();
            let lock = cb.set_modal_lock.clone();
            rp_back.connect_clicked(move |_| {
                lock(false);
                st.set_visible_child_name("main");
            });
        }

        // Audio mode selector pills
        for (mode, btn) in aud_btns.iter() {
            let m = *mode;
            let cur = rec_audio_mode.clone();
            let all = aud_btns.clone();
            btn.connect_clicked(move |_| {
                *cur.borrow_mut() = m;
                for (am, ab) in all.iter() {
                    if *am == m {
                        ab.add_css_class("active");
                    } else {
                        ab.remove_css_class("active");
                    }
                }
            });
        }

        // FPS selector pills
        {
            let fps_c = rec_fps.clone();
            let b30 = btn_fps_30.clone();
            let b60 = btn_fps_60.clone();
            btn_fps_30.connect_clicked(move |_| {
                *fps_c.borrow_mut() = 30;
                b30.add_css_class("active");
                b60.remove_css_class("active");
            });
        }
        {
            let fps_c = rec_fps.clone();
            let b30 = btn_fps_30.clone();
            let b60 = btn_fps_60.clone();
            btn_fps_60.connect_clicked(move |_| {
                *fps_c.borrow_mut() = 60;
                b60.add_css_class("active");
                b30.remove_css_class("active");
            });
        }

        // Start Fullscreen recording
        {
            let aud = rec_audio_mode.clone();
            let fps = rec_fps.clone();
            let st_lbl = rec_page_status.clone();
            let on_rec = cb.on_recorder_changed.clone();
            let col = cb.on_collapse.clone();
            let st_stack = stack.clone();
            let lock = cb.set_modal_lock.clone();
            btn_rec_full.connect_clicked(move |_| {
                let a = *aud.borrow();
                let f = *fps.borrow();
                st_lbl.set_text("Memulai rekaman layar penuh...");
                let (tx, rx) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    let _ = tx.send(screen_recorder::start_recording(None, a, f));
                });
                let st2 = st_lbl.clone();
                let on_r2 = on_rec.clone();
                let col2 = col.clone();
                let ss2 = st_stack.clone();
                let lk2 = lock.clone();
                glib::timeout_add_local(std::time::Duration::from_millis(80), move || {
                    if let Ok(res) = rx.try_recv() {
                        match res {
                            Ok(_) => {
                                st2.set_text("🔴 Sedang merekam layar penuh...");
                                on_r2();
                                lk2(false);
                                ss2.set_visible_child_name("main");
                                col2();
                            }
                            Err(e) => st2.set_text(&format!("⚠ {}", e)),
                        }
                        return glib::ControlFlow::Break;
                    }
                    glib::ControlFlow::Continue
                });
            });
        }

        // Start Area Selection recording (hides Island -> slop drag -> starts ffmpeg!)
        {
            let aud = rec_audio_mode.clone();
            let fps = rec_fps.clone();
            let st_lbl = rec_page_status.clone();
            let on_rec = cb.on_recorder_changed.clone();
            let set_vis = cb.on_set_window_visible.clone();
            let col = cb.on_collapse.clone();
            let st_stack = stack.clone();
            let lock = cb.set_modal_lock.clone();
            btn_rec_area.connect_clicked(move |_| {
                let a = *aud.borrow();
                let f = *fps.borrow();
                st_lbl.set_text("Drag area layar yang ingin direkam (Esc untuk batal)...");
                set_vis(false);
                let (tx, rx) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(160));
                    let res = screen_recorder::select_region_with_slop()
                        .and_then(|reg| screen_recorder::start_recording(Some(reg), a, f));
                    let _ = tx.send(res);
                });
                let vis2 = set_vis.clone();
                let st2 = st_lbl.clone();
                let on_r2 = on_rec.clone();
                let col2 = col.clone();
                let ss2 = st_stack.clone();
                let lk2 = lock.clone();
                glib::timeout_add_local(std::time::Duration::from_millis(80), move || {
                    if let Ok(res) = rx.try_recv() {
                        vis2(true);
                        match res {
                            Ok(_) => {
                                st2.set_text("🔴 Sedang merekam area pilihan...");
                                on_r2();
                                lk2(false);
                                ss2.set_visible_child_name("main");
                                col2();
                            }
                            Err(e) => st2.set_text(&format!("⚠ {}", e)),
                        }
                        return glib::ControlFlow::Break;
                    }
                    glib::ControlFlow::Continue
                });
            });
        }

        {
            let dir_lbl = rec_dir_lbl.clone();
            let st_lbl = rec_page_status.clone();
            let on_rec = cb.on_recorder_changed.clone();
            let lock = cb.set_modal_lock.clone();
            btn_pick_dir.connect_clicked(move |_| {
                lock(true);
                let cur_dir = screen_recorder::recordings_dir();
                let dialog = FileDialog::builder()
                    .title("Pilih Folder Simpan Rekaman")
                    .modal(false)
                    .initial_folder(&gio::File::for_path(&cur_dir))
                    .build();
                let dir_lbl2 = dir_lbl.clone();
                let st2 = st_lbl.clone();
                let on_r2 = on_rec.clone();
                dialog.select_folder(None::<&gtk4::Window>, gio::Cancellable::NONE, move |res| {
                    if let Ok(file) = res {
                        if let Some(path) = file.path() {
                            match screen_recorder::set_recordings_dir(path) {
                                Ok(saved) => {
                                    let short = screen_recorder::short_display_path(&saved);
                                    dir_lbl2.set_text(&short);
                                    st2.set_text(&format!("✓ Folder simpan diubah ke {}", short));
                                    on_r2();
                                }
                                Err(e) => st2.set_text(&format!("⚠ {}", e)),
                            }
                        }
                    }
                });
            });
        }
        {
            let stop_rec = do_stop_recording.clone();
            rec_stop_btn.connect_clicked(move |_| stop_rec());
        }
        {
            let col = cb.on_collapse.clone();
            let is_ss = capture_mode_is_ss.clone();
            rp_folder_btn.connect_clicked(move |_| {
                col();
                if *is_ss.borrow() {
                    quick_extras::open_screenshots_folder();
                } else {
                    screen_recorder::open_recordings_folder();
                }
            });
        }
        {
            let col = cb.on_collapse.clone();
            rp_open_dir_btn.connect_clicked(move |_| {
                col();
                screen_recorder::open_recordings_folder();
            });
        }
        {
            let col = cb.on_collapse.clone();
            rec_play_last_btn.connect_clicked(move |_| {
                col();
                screen_recorder::open_last_recording();
            });
        }

        // --- Wire Quick Toggles ---
        {
            let req = cb.on_request_refresh.clone();
            wifi_btn.connect_clicked(move |b| {
                let next = !b.has_css_class("active");
                std::thread::spawn(move || {
                    let _ = network::toggle_wifi(next);
                });
                let r2 = req.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(450), move || r2());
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
                glib::timeout_add_local_once(std::time::Duration::from_millis(550), move || r2());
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
                glib::timeout_add_local_once(std::time::Duration::from_millis(550), move || r2());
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
                glib::timeout_add_local_once(std::time::Duration::from_millis(120), move || r2());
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
                glib::timeout_add_local_once(std::time::Duration::from_millis(120), move || r2());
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
            stack,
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
            bt_tile,
            bt_btn,
            bt_sub_lbl,
            rec_tile,
            rec_icon_lbl,
            rec_title_lbl,
            rec_sub_lbl,
            air_tile,
            air_btn,
            air_sub_lbl,
            nl_chip_btn,
            caf_chip_btn,
            dnd_chip_btn,
            clip_chip_btn,
            pwr_saver_btn,
            pwr_bal_btn,
            pwr_perf_btn,
            disp_tile,
            disp_title_lbl,
            disp_sub_lbl,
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
            audio_list_box,
            clip_list_box,
            clip_status_lbl,
            disp_outputs_box,
            disp_profiles_box,
            disp_arandr_btn,
            disp_mode_btns,
            disp_status_lbl,
            rec_page_status,
            rec_dir_lbl,
            rec_start_box,
            rec_stop_btn,
            rec_play_last_btn,
            auto_dnd_btn,
            cam_stop,
            cam_running,
            cam_toggle_btn,
            bt_count,
            audio_count,
            clip_count,
            main_extra_h,
            disp_has_profiles,
            recalc_size,
            updating_sliders,
            on_open_notif: cb.on_open_notif,
            on_copy_clipboard_item: cb.on_copy_clipboard_item,
            on_remove_clipboard_item: cb.on_remove_clipboard_item,
        }
    }

    /// Always stop live webcam scanner cleanly when collapsing or leaving Controls tab
    pub fn stop_active_scanners(&self) {
        if let Some(flag) = self.cam_stop.borrow_mut().take() {
            flag.store(true, Ordering::Relaxed);
        }
        *self.cam_running.borrow_mut() = false;
        self.cam_toggle_btn.set_label("📷 Mulai Kamera");
        if self.stack.visible_child_name().as_deref() == Some("wifi_qr_scan") {
            self.stack.set_visible_child_name("main");
        }
    }

    pub fn update(
        &self,
        data: &AppData,
        on_request_refresh: &Rc<dyn Fn()>,
        on_display_changed: &Rc<dyn Fn()>,
    ) {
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
            self.bt_tile.add_css_class("active-blue");
            self.bt_sub_lbl.set_text(
                data.bluetooth
                    .connected_device
                    .as_deref()
                    .unwrap_or("Aktif"),
            );
        } else {
            self.bt_btn.remove_css_class("active");
            self.bt_tile.remove_css_class("active-blue");
            self.bt_sub_lbl.set_text("Mati");
        }

        // Rekam Layar (Screen Recorder) tile & subpage
        if !data.recorder.output_dir.is_empty() {
            self.rec_dir_lbl
                .set_text(&screen_recorder::short_display_path(&data.recorder.output_dir));
        }
        if data.recorder.is_recording {
            let dur = screen_recorder::fmt_duration(data.recorder.elapsed_secs);
            self.rec_tile.add_css_class("active-red");
            self.rec_icon_lbl.set_text("⏹");
            self.rec_title_lbl.set_text(&format!("Stop ({})", dur));
            self.rec_sub_lbl.set_text("Sedang merekam...");
            self.rec_start_box.set_visible(false);
            self.rec_stop_btn.set_visible(true);
            self.rec_stop_btn
                .set_label(&format!("⏹ Stop & Simpan Rekaman ({})", dur));
            self.rec_page_status
                .set_text(&format!("🔴 Merekam aktif • Durasi {}", dur));
        } else {
            self.rec_tile.remove_css_class("active-red");
            self.rec_icon_lbl.set_text("📷");
            self.rec_title_lbl.set_text("Capture");
            self.rec_sub_lbl.set_text("Screenshot & Rekam");
            self.rec_start_box.set_visible(true);
            self.rec_stop_btn.set_visible(false);
        }
        self.rec_play_last_btn
            .set_visible(!data.recorder.is_recording && data.recorder.last_file.is_some());

        // Conditional Display / Proyektor banner: ONLY visible when external display/projector is connected!
        if let Some(ref ext) = data.display.external_name {
            self.disp_tile.set_visible(true);
            self.disp_title_lbl
                .set_text(&format!("Proyektor / Monitor ({})", ext));
            let disp_lbl = if data.display.mode_label.is_empty() {
                "Terhubung • Klik Atur"
            } else {
                &data.display.mode_label
            };
            self.disp_sub_lbl.set_text(disp_lbl);
        } else {
            self.disp_tile.set_visible(false);
            if self.stack.visible_child_name().as_deref() == Some("display") {
                self.stack.set_visible_child_name("main");
            }
        }
        self.disp_arandr_btn.set_visible(data.display.has_arandr);

        for (key, btn) in &self.disp_mode_btns {
            if *key == data.display.active_mode_key {
                btn.add_css_class("active");
            } else {
                btn.remove_css_class("active");
            }
        }

        while let Some(c) = self.disp_outputs_box.first_child() {
            self.disp_outputs_box.remove(&c);
        }
        if data.display.outputs.is_empty() {
            let chip = Label::new(Some("🖥 Mendeteksi layar..."));
            chip.add_css_class("stat-chip");
            self.disp_outputs_box.append(&chip);
        } else {
            for out in &data.display.outputs {
                let res = out.resolution.as_deref().unwrap_or("siap");
                let tag = if out.primary {
                    format!("● {} ({} • Utama)", out.name, res)
                } else if out.active {
                    format!("● {} ({})", out.name, res)
                } else {
                    format!("○ {} ({})", out.name, res)
                };
                let chip = Label::new(Some(&tag));
                chip.add_css_class("stat-chip");
                if out.active {
                    chip.add_css_class("bat");
                }
                self.disp_outputs_box.append(&chip);
            }
        }

        while let Some(c) = self.disp_profiles_box.first_child() {
            self.disp_profiles_box.remove(&c);
        }
        if !data.display.autorandr_profiles.is_empty() {
            let lbl = Label::new(Some("Profil:"));
            lbl.add_css_class("sub-label");
            self.disp_profiles_box.append(&lbl);
            for prof in data.display.autorandr_profiles.iter().take(4) {
                let b = Button::with_label(prof);
                b.add_css_class("pill-btn");
                b.set_cursor_from_name(Some("pointer"));
                let p_name = prof.clone();
                let st_l = self.disp_status_lbl.clone();
                let chg = on_display_changed.clone();
                b.connect_clicked(move |_| {
                    let p2 = p_name.clone();
                    st_l.set_text(&format!("Memuat profil {}...", p2));
                    let (tx, rx) = std::sync::mpsc::channel();
                    std::thread::spawn(move || {
                        let _ = tx.send(display::apply_autorandr_profile(&p2));
                    });
                    let st2 = st_l.clone();
                    let chg2 = chg.clone();
                    glib::timeout_add_local(std::time::Duration::from_millis(100), move || {
                        if let Ok(res) = rx.try_recv() {
                            match res {
                                Ok(msg) => {
                                    st2.set_text(&format!("✓ {}", msg));
                                    chg2();
                                }
                                Err(e) => st2.set_text(&format!("⚠ {}", e)),
                            }
                            return glib::ControlFlow::Break;
                        }
                        glib::ControlFlow::Continue
                    });
                });
                self.disp_profiles_box.append(&b);
            }
            self.disp_profiles_box.set_visible(true);
        } else {
            self.disp_profiles_box.set_visible(false);
        }

        // Airplane
        if data.airplane_mode {
            self.air_btn.add_css_class("active");
            self.air_tile.add_css_class("active-amber");
            self.air_sub_lbl.set_text("Aktif");
        } else {
            self.air_btn.remove_css_class("active");
            self.air_tile.remove_css_class("active-amber");
            self.air_sub_lbl.set_text("Mati");
        }

        // Mini Quick Chips: Night Light | Caffeine | DND + Auto-DND
        if data.night_light {
            self.nl_chip_btn.add_css_class("active-amber");
        } else {
            self.nl_chip_btn.remove_css_class("active-amber");
        }
        if data.caffeine {
            self.caf_chip_btn.add_css_class("active-amber");
        } else {
            self.caf_chip_btn.remove_css_class("active-amber");
        }
        let dnd_active = data.is_dnd_active();
        if dnd_active {
            self.dnd_chip_btn.add_css_class("active-purple");
            if data.dnd_manual {
                self.dnd_chip_btn.set_label("🔕 DND Aktif");
            } else {
                self.dnd_chip_btn.set_label("🔕 Auto-DND");
            }
        } else {
            self.dnd_chip_btn.remove_css_class("active-purple");
            self.dnd_chip_btn.set_label("🔕 DND");
        }
        if data.auto_dnd {
            self.auto_dnd_btn.add_css_class("active");
            self.auto_dnd_btn.set_label("🔕 Auto-DND: Aktif");
        } else {
            self.auto_dnd_btn.remove_css_class("active");
            self.auto_dnd_btn.set_label("🔔 Auto-DND: Mati");
        }

        // Clipboard chip badge
        let clip_len = data.clipboard_history.len();
        if clip_len > 0 {
            self.clip_chip_btn.add_css_class("active-blue");
            self.clip_chip_btn.set_label(&format!("📋 Klip ({})", clip_len));
        } else {
            self.clip_chip_btn.remove_css_class("active-blue");
            self.clip_chip_btn.set_label("📋 Klip");
        }

        // Power Mode segmented bar (Hemat | Seimbang | Performa)
        self.pwr_saver_btn.remove_css_class("power-saver");
        self.pwr_bal_btn.remove_css_class("power-balanced");
        self.pwr_perf_btn.remove_css_class("power-perf");
        match data.power_profile.as_str() {
            "power-saver" => self.pwr_saver_btn.add_css_class("power-saver"),
            "performance" => self.pwr_perf_btn.add_css_class("power-perf"),
            _ => self.pwr_bal_btn.add_css_class("power-balanced"),
        }

        // Mini Clipboard History subpage list
        *self.clip_count.borrow_mut() = clip_len;
        while let Some(c) = self.clip_list_box.first_child() {
            self.clip_list_box.remove(&c);
        }
        if data.clipboard_history.is_empty() {
            let empty = Label::new(Some("Belum ada teks disalin (Ctrl+C)"));
            empty.add_css_class("sub-label");
            empty.set_margin_top(10);
            empty.set_margin_bottom(6);
            self.clip_list_box.append(&empty);
        } else {
            for (idx, item) in data.clipboard_history.iter().enumerate() {
                let row = GtkBox::new(Orientation::Horizontal, 4);
                row.add_css_class("flat-row");
                if idx == 0 {
                    row.add_css_class("active-blue");
                }

                let preview = item
                    .text
                    .trim()
                    .replace('\r', "")
                    .replace('\n', " ↵ ");
                let chars = item.text.chars().count();
                let meta = if idx == 0 {
                    format!("✓ Aktif • {} • {} kar", item.time_str, chars)
                } else {
                    format!("{} • {} kar", item.time_str, chars)
                };

                let copy_btn = Button::new();
                copy_btn.add_css_class("clip-item-btn");
                copy_btn.set_hexpand(true);
                copy_btn.set_cursor_from_name(Some("pointer"));
                let tip: String = item.text.chars().take(260).collect();
                copy_btn.set_tooltip_text(Some(&tip));

                let col = GtkBox::new(Orientation::Vertical, 1);
                let txt_lbl = Label::new(Some(&preview));
                txt_lbl.add_css_class("notif-title");
                txt_lbl.set_xalign(0.0);
                txt_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                let meta_lbl = Label::new(Some(&meta));
                meta_lbl.add_css_class("sub-label");
                meta_lbl.set_xalign(0.0);
                col.append(&txt_lbl);
                col.append(&meta_lbl);
                copy_btn.set_child(Some(&col));

                let text_c = item.text.clone();
                let on_copy = self.on_copy_clipboard_item.clone();
                let st_lbl = self.clip_status_lbl.clone();
                copy_btn.connect_clicked(move |_| {
                    on_copy(text_c.clone());
                    st_lbl.set_text("✓ Disalin ke clipboard — tinggal Ctrl+V!");
                });

                let del_btn = Button::with_label("✕");
                del_btn.add_css_class("icon-btn");
                del_btn.add_css_class("danger");
                del_btn.set_cursor_from_name(Some("pointer"));
                del_btn.set_tooltip_text(Some("Hapus item ini"));
                let on_rem = self.on_remove_clipboard_item.clone();
                del_btn.connect_clicked(move |_| on_rem(idx));

                row.append(&copy_btn);
                row.append(&del_btn);
                self.clip_list_box.append(&row);
            }
        }

        // Sliders (guarded against feedback loop)
        *self.updating_sliders.borrow_mut() = true;
        self.vol_mute_btn
            .set_label(if data.volume.muted { "🔇" } else { "🔊" });
        self.vol_scale.set_value(data.volume.volume as f64);
        if data.volume.muted {
            self.vol_val.set_text("MUTE");
        } else {
            self.vol_val.set_text(&format!("{}%", data.volume.volume));
        }

        self.mic_mute_btn
            .set_label(if data.mic.muted { "🎙✕" } else { "🎤" });
        self.mic_scale.set_value(data.mic.volume as f64);
        self.mic_val.set_text(&format!("{}%", data.mic.volume));

        self.bright_scale
            .set_value(data.brightness.brightness as f64);
        self.bright_val
            .set_text(&format!("{}%", data.brightness.brightness));
        *self.updating_sliders.borrow_mut() = false;

        // Connected USB & Printers
        while let Some(c) = self.hw_box.first_child() {
            self.hw_box.remove(&c);
        }
        for drive in &data.usb_drives {
            let row = GtkBox::new(Orientation::Horizontal, 6);
            row.add_css_class("flat-row");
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
            row.add_css_class("flat-row");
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

        // Audio Output Sinks subpage list
        *self.audio_count.borrow_mut() = data.audio_sinks.len();
        while let Some(c) = self.audio_list_box.first_child() {
            self.audio_list_box.remove(&c);
        }
        if data.audio_sinks.is_empty() {
            let empty = Label::new(Some("Tidak ada perangkat output audio terdeteksi"));
            empty.add_css_class("sub-label");
            empty.set_margin_top(10);
            empty.set_margin_bottom(6);
            self.audio_list_box.append(&empty);
        } else {
            for sink in &data.audio_sinks {
                let row = GtkBox::new(Orientation::Horizontal, 6);
                row.add_css_class("flat-row");
                if sink.is_default {
                    row.add_css_class("active-blue");
                }
                let lower = sink.description.to_lowercase();
                let ico = if lower.contains("bluetooth") || lower.contains("head") {
                    "🎧"
                } else if lower.contains("hdmi") || lower.contains("display") {
                    "🖥"
                } else {
                    "🔊"
                };
                let lbl = Label::new(Some(&format!(
                    "{} {}",
                    if sink.is_default { "✓" } else { ico },
                    sink.description
                )));
                lbl.set_hexpand(true);
                lbl.set_xalign(0.0);
                lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);

                let btn = Button::with_label(if sink.is_default { "Aktif" } else { "Pilih" });
                btn.add_css_class("pill-btn");
                if sink.is_default {
                    btn.add_css_class("active");
                } else {
                    btn.add_css_class("primary");
                }
                btn.set_cursor_from_name(Some("pointer"));
                let sink_name = sink.name.clone();
                let req = on_request_refresh.clone();
                btn.connect_clicked(move |_| {
                    let s = sink_name.clone();
                    std::thread::spawn(move || {
                        let _ = audio::set_default_sink(&s);
                    });
                    let r2 = req.clone();
                    glib::timeout_add_local_once(std::time::Duration::from_millis(160), move || {
                        r2()
                    });
                });

                row.append(&lbl);
                row.append(&btn);
                self.audio_list_box.append(&row);
            }
        }

        // Bluetooth devices subpage list
        *self.bt_count.borrow_mut() = data.bluetooth.devices.len();
        *self.disp_has_profiles.borrow_mut() = !data.display.autorandr_profiles.is_empty();
        while let Some(c) = self.bt_list_box.first_child() {
            self.bt_list_box.remove(&c);
        }
        if data.bluetooth.devices.is_empty() {
            let empty = Label::new(Some("Tidak ada perangkat Bluetooth tersimpan"));
            empty.add_css_class("sub-label");
            empty.set_margin_top(10);
            empty.set_margin_bottom(6);
            self.bt_list_box.append(&empty);
        } else {
            for dev in &data.bluetooth.devices {
                let row = GtkBox::new(Orientation::Horizontal, 6);
                row.add_css_class("flat-row");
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
                    glib::timeout_add_local_once(std::time::Duration::from_millis(800), move || {
                        r2()
                    });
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
                row.add_css_class("flat-row");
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

        // Update dynamic main page height based on projector banner, USB/printers, and notifications
        let mut extra_h: i32 = 0;
        if data.display.external_name.is_some() {
            extra_h += 50;
        }
        extra_h += ((data.usb_drives.len() + data.printers.len()) as i32) * 38;
        if data.notifications.is_empty() {
            extra_h += 24;
        } else {
            extra_h += (data.notifications.len().min(3) as i32) * 40;
        }
        *self.main_extra_h.borrow_mut() = extra_h;
        (self.recalc_size)();
    }
}
