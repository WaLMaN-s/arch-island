use crate::services::hardware::HardwareEventPayload;
use crate::services::notifications::NotificationPayload;
use crate::ui::AppData;
use gtk4::prelude::*;
use gtk4::{Align, Box as GtkBox, Button, GestureClick, Label, Orientation, ProgressBar, Stack, StackTransitionType};
use std::rc::Rc;

pub struct CompactCallbacks {
    pub on_toggle_expand: Rc<dyn Fn()>,
    pub on_open_notif: Rc<dyn Fn(NotificationPayload)>,
    pub on_detail_notif: Rc<dyn Fn(NotificationPayload)>,
    pub on_dismiss_notif: Rc<dyn Fn()>,
}

pub struct CompactWidgets {
    pub root: GtkBox,
    stack: Stack,
    // Default view
    left_stack: Stack,
    date_label: Label,
    clock_label: Label,
    rec_pill: Label,
    dnd_pill: Label,
    caffeine_pill: Label,
    power_pill: Label,
    printer_pill: Label,
    bt_pill: Label,
    bat_label: Label,
    // Notification view
    notif_badge: Label,
    notif_title: Label,
    notif_tag: Label,
    notif_body: Label,
    pub notif_progress: ProgressBar,
    current_notif: Rc<std::cell::RefCell<Option<NotificationPayload>>>,
    // Hardware view
    hw_icon: Label,
    hw_title: Label,
    hw_sub: Label,
    hw_pct: Label,
    // HUD view
    hud_icon: Label,
    hud_bar: ProgressBar,
    hud_val: Label,
}

impl CompactWidgets {
    pub fn new(cb: CompactCallbacks) -> Self {
        let root = GtkBox::new(Orientation::Vertical, 0);
        root.add_css_class("compact-notch");
        root.set_halign(Align::Center);
        root.set_valign(Align::Start);

        let stack = Stack::new();
        stack.set_transition_type(StackTransitionType::Crossfade);
        stack.set_transition_duration(140);
        stack.set_vhomogeneous(false);
        stack.set_hhomogeneous(false);

        // === 1. DEFAULT COMPACT BAR (sleek compact notch width) ===
        let default_row = GtkBox::new(Orientation::Horizontal, 6);
        default_row.set_size_request(238, 30);
        default_row.set_valign(Align::Center);
        default_row.set_cursor_from_name(Some("pointer"));

        let left_stack = Stack::new();
        left_stack.set_hhomogeneous(false);
        left_stack.set_vhomogeneous(false);
        left_stack.set_halign(Align::Start);
        left_stack.set_valign(Align::Center);

        let arch_img = crate::ui::arch_logo_image(14);
        arch_img.set_tooltip_text(Some("Arch Linux • Terhubung"));

        let playing_lbl = Label::new(Some("♫"));
        playing_lbl.add_css_class("compact-playing");

        let offline_lbl = Label::new(Some("✕"));
        offline_lbl.add_css_class("compact-offline");

        left_stack.add_named(&arch_img, Some("arch"));
        left_stack.add_named(&playing_lbl, Some("playing"));
        left_stack.add_named(&offline_lbl, Some("offline"));
        left_stack.set_visible_child_name("arch");

        let center_box = GtkBox::new(Orientation::Horizontal, 5);
        center_box.set_hexpand(true);
        center_box.set_halign(Align::Center);

        let date_label = Label::new(Some(""));
        date_label.add_css_class("compact-date");
        let dot_label = Label::new(Some("•"));
        dot_label.add_css_class("compact-dot");
        let clock_label = Label::new(Some("--:--"));
        clock_label.add_css_class("compact-clock");

        center_box.append(&date_label);
        center_box.append(&dot_label);
        center_box.append(&clock_label);

        let right_box = GtkBox::new(Orientation::Horizontal, 5);
        right_box.set_halign(Align::End);

        let rec_pill = Label::new(Some("⏺ 00:00"));
        rec_pill.add_css_class("compact-pill-red");
        rec_pill.set_visible(false);

        let dnd_pill = Label::new(Some("🔕"));
        dnd_pill.add_css_class("compact-pill-purple");
        dnd_pill.set_visible(false);

        let caffeine_pill = Label::new(Some("☕"));
        caffeine_pill.add_css_class("compact-pill-amber");
        caffeine_pill.set_visible(false);

        let power_pill = Label::new(Some("🌿"));
        power_pill.add_css_class("compact-pill-green");
        power_pill.set_visible(false);

        let printer_pill = Label::new(Some("🖨"));
        printer_pill.add_css_class("compact-pill-green");
        printer_pill.set_visible(false);

        let bt_pill = Label::new(Some(""));
        bt_pill.add_css_class("compact-pill-blue");
        bt_pill.set_visible(false);

        let bat_label = Label::new(Some("🔋 --%"));
        bat_label.add_css_class("compact-bat");

        right_box.append(&rec_pill);
        right_box.append(&dnd_pill);
        right_box.append(&caffeine_pill);
        right_box.append(&power_pill);
        right_box.append(&printer_pill);
        right_box.append(&bt_pill);
        right_box.append(&bat_label);

        default_row.append(&left_stack);
        default_row.append(&center_box);
        default_row.append(&right_box);

        let click_default = GestureClick::new();
        let toggle_cb = cb.on_toggle_expand.clone();
        click_default.connect_released(move |_, _, _, _| {
            toggle_cb();
        });
        default_row.add_controller(click_default);

        // === 2. NOTIFICATION POPUP VIEW ===
        let notif_outer = GtkBox::new(Orientation::Vertical, 5);
        notif_outer.set_size_request(404, 50);

        let notif_row = GtkBox::new(Orientation::Horizontal, 10);
        notif_row.set_valign(Align::Center);

        let notif_badge = Label::new(Some("🔔"));
        notif_badge.add_css_class("notif-badge");
        notif_badge.set_halign(Align::Center);
        notif_badge.set_valign(Align::Center);
        notif_badge.set_cursor_from_name(Some("pointer"));

        let notif_text_col = GtkBox::new(Orientation::Vertical, 2);
        notif_text_col.set_hexpand(true);
        notif_text_col.set_valign(Align::Center);
        notif_text_col.set_cursor_from_name(Some("pointer"));

        let notif_header = GtkBox::new(Orientation::Horizontal, 6);
        let notif_title = Label::new(Some("Notifikasi"));
        notif_title.add_css_class("notif-title");
        notif_title.set_xalign(0.0);
        notif_title.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        notif_title.set_max_width_chars(24);

        let notif_tag = Label::new(Some("APP"));
        notif_tag.add_css_class("notif-app-tag");

        notif_header.append(&notif_title);
        notif_header.append(&notif_tag);

        let notif_body = Label::new(Some(""));
        notif_body.add_css_class("notif-body");
        notif_body.set_xalign(0.0);
        notif_body.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        notif_body.set_max_width_chars(38);

        notif_text_col.append(&notif_header);
        notif_text_col.append(&notif_body);

        let current_notif: Rc<std::cell::RefCell<Option<NotificationPayload>>> =
            Rc::new(std::cell::RefCell::new(None));

        // Click on badge/text opens app/browser tab directly
        let click_notif = GestureClick::new();
        let cn_open = current_notif.clone();
        let open_cb = cb.on_open_notif.clone();
        click_notif.connect_released(move |_, _, _, _| {
            if let Some(p) = cn_open.borrow().clone() {
                open_cb(p);
            }
        });
        notif_text_col.add_controller(click_notif);

        let click_badge = GestureClick::new();
        let cn_open2 = current_notif.clone();
        let open_cb2 = cb.on_open_notif.clone();
        click_badge.connect_released(move |_, _, _, _| {
            if let Some(p) = cn_open2.borrow().clone() {
                open_cb2(p);
            }
        });
        notif_badge.add_controller(click_badge);

        let actions_box = GtkBox::new(Orientation::Horizontal, 4);
        actions_box.set_valign(Align::Center);

        let detail_btn = Button::with_label("⤢");
        detail_btn.add_css_class("icon-btn");
        detail_btn.set_tooltip_text(Some("Lihat detail di Island"));
        let cn_det = current_notif.clone();
        let det_cb = cb.on_detail_notif.clone();
        detail_btn.connect_clicked(move |_| {
            if let Some(p) = cn_det.borrow().clone() {
                det_cb(p);
            }
        });

        let dismiss_btn = Button::with_label("✕");
        dismiss_btn.add_css_class("icon-btn");
        dismiss_btn.add_css_class("danger");
        dismiss_btn.set_tooltip_text(Some("Tutup"));
        let dis_cb = cb.on_dismiss_notif.clone();
        dismiss_btn.connect_clicked(move |_| {
            dis_cb();
        });

        actions_box.append(&detail_btn);
        actions_box.append(&dismiss_btn);

        notif_row.append(&notif_badge);
        notif_row.append(&notif_text_col);
        notif_row.append(&actions_box);

        let notif_progress = ProgressBar::new();
        notif_progress.add_css_class("notif-progress");
        notif_progress.set_fraction(1.0);

        notif_outer.append(&notif_row);
        notif_outer.append(&notif_progress);

        // === 3. HARDWARE BANNER VIEW ===
        let hw_row = GtkBox::new(Orientation::Horizontal, 8);
        hw_row.set_size_request(302, 32);
        hw_row.set_valign(Align::Center);

        let hw_icon = Label::new(Some("⚡"));
        let hw_col = GtkBox::new(Orientation::Vertical, 0);
        hw_col.set_hexpand(true);
        let hw_title = Label::new(Some(""));
        hw_title.add_css_class("notif-title");
        hw_title.set_xalign(0.0);
        let hw_sub = Label::new(Some(""));
        hw_sub.add_css_class("sub-label");
        hw_sub.set_xalign(0.0);
        hw_sub.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        hw_col.append(&hw_title);
        hw_col.append(&hw_sub);
        let hw_pct = Label::new(Some(""));
        hw_pct.add_css_class("compact-bat");

        hw_row.append(&hw_icon);
        hw_row.append(&hw_col);
        hw_row.append(&hw_pct);

        // === 4. HUD VIEW ===
        let hud_row = GtkBox::new(Orientation::Horizontal, 8);
        hud_row.set_size_request(302, 32);
        hud_row.set_valign(Align::Center);

        let hud_icon = Label::new(Some("🔊"));
        let hud_bar = ProgressBar::new();
        hud_bar.add_css_class("notif-progress");
        hud_bar.set_hexpand(true);
        hud_bar.set_valign(Align::Center);
        let hud_val = Label::new(Some("50%"));
        hud_val.add_css_class("compact-bat");

        hud_row.append(&hud_icon);
        hud_row.append(&hud_bar);
        hud_row.append(&hud_val);

        stack.add_named(&default_row, Some("default"));
        stack.add_named(&notif_outer, Some("notif"));
        stack.add_named(&hw_row, Some("hw"));
        stack.add_named(&hud_row, Some("hud"));
        stack.set_visible_child_name("default");

        root.append(&stack);

        Self {
            root,
            stack,
            left_stack,
            date_label,
            clock_label,
            rec_pill,
            dnd_pill,
            caffeine_pill,
            power_pill,
            printer_pill,
            bt_pill,
            bat_label,
            notif_badge,
            notif_title,
            notif_tag,
            notif_body,
            notif_progress,
            current_notif,
            hw_icon,
            hw_title,
            hw_sub,
            hw_pct,
            hud_icon,
            hud_bar,
            hud_val,
        }
    }

    pub fn update(&self, data: &AppData) {
        let now = chrono::Local::now();
        self.clock_label.set_text(&now.format("%H:%M").to_string());
        self.date_label.set_text(&now.format("%a, %b %d").to_string());

        // Left status icon: Music Playing -> Arch Linux logo when connected -> Offline
        if data.media.as_ref().map(|m| m.status == "Playing").unwrap_or(false) {
            self.left_stack.set_visible_child_name("playing");
        } else if data.network.connected {
            self.left_stack.set_visible_child_name("arch");
        } else {
            self.left_stack.set_visible_child_name("offline");
        }

        // Right cluster pills
        if data.recorder.is_recording {
            self.rec_pill.set_text(&format!(
                "⏺ {}",
                crate::services::screen_recorder::fmt_duration(data.recorder.elapsed_secs)
            ));
            self.rec_pill.set_visible(true);
        } else {
            self.rec_pill.set_visible(false);
        }
        self.dnd_pill.set_visible(data.is_dnd_active());
        self.caffeine_pill.set_visible(data.caffeine);
        match data.power_profile.as_str() {
            "power-saver" => {
                self.power_pill.set_text("🌿");
                self.power_pill.add_css_class("compact-pill-green");
                self.power_pill.remove_css_class("compact-pill-amber");
                self.power_pill.set_visible(true);
            }
            "performance" => {
                self.power_pill.set_text("🚀");
                self.power_pill.add_css_class("compact-pill-amber");
                self.power_pill.remove_css_class("compact-pill-green");
                self.power_pill.set_visible(true);
            }
            _ => {
                self.power_pill.set_visible(false);
            }
        }
        self.printer_pill.set_visible(!data.printers.is_empty());
        if let (Some(_dev), Some(bt_bat)) = (&data.bluetooth.connected_device, data.bluetooth.battery_percent) {
            self.bt_pill.set_text(&format!("🎧 {}%", bt_bat));
            self.bt_pill.set_visible(true);
        } else {
            self.bt_pill.set_visible(false);
        }

        let pct = data.battery.as_ref().map(|b| b.percentage).unwrap_or(70);
        let charging = data.battery.as_ref().map(|b| b.is_charging).unwrap_or(false);
        self.bat_label.remove_css_class("charging");
        self.bat_label.remove_css_class("low");
        if charging {
            self.bat_label.set_text(&format!("⚡ {}%", pct));
            self.bat_label.add_css_class("charging");
        } else {
            self.bat_label.set_text(&format!("🔋 {}%", pct));
            if pct <= 20 {
                self.bat_label.add_css_class("low");
            }
        }

        // Priority view switching
        if let Some(ref hw) = data.active_hardware {
            self.root.remove_css_class("notif-mode");
            self.apply_hw(hw);
            self.stack.set_visible_child_name("hw");
        } else if let Some(ref notif) = data.active_notification {
            self.root.add_css_class("notif-mode");
            self.apply_notif(notif);
            self.stack.set_visible_child_name("notif");
        } else if let Some((ref kind, val)) = data.hud_label {
            self.root.remove_css_class("notif-mode");
            self.hud_icon.set_text(if kind == "brightness" { "☀" } else { "🔊" });
            self.hud_bar.set_fraction((val as f64 / 100.0).clamp(0.0, 1.0));
            self.hud_val.set_text(&format!("{}%", val));
            self.stack.set_visible_child_name("hud");
        } else {
            self.root.remove_css_class("notif-mode");
            self.stack.set_visible_child_name("default");
        }
    }

    fn apply_hw(&self, hw: &HardwareEventPayload) {
        let icon = match hw.kind.as_str() {
            "charger" => "⚡",
            "printer" => "🖨",
            "usb" => "🔌",
            "display" => "🖥",
            _ => "🎧",
        };
        self.hw_icon.set_text(icon);
        self.hw_title.set_text(&hw.title);
        self.hw_sub.set_text(&hw.subtitle);
        if let Some(p) = hw.percentage {
            self.hw_pct.set_text(&format!("{}%", p));
            self.hw_pct.set_visible(true);
        } else {
            self.hw_pct.set_visible(false);
        }
    }

    fn apply_notif(&self, n: &NotificationPayload) {
        *self.current_notif.borrow_mut() = Some(n.clone());
        let combined = format!(
            "{} {} {} {} {}",
            n.app_name,
            n.desktop_entry.as_deref().unwrap_or(""),
            n.summary,
            n.body,
            n.icon
        )
        .to_lowercase();

        for cls in ["whatsapp", "browser", "schedule", "music"] {
            self.notif_badge.remove_css_class(cls);
            self.notif_tag.remove_css_class(cls);
        }

        let (badge_txt, tag_txt, cls_opt) = if combined.contains("whatsapp") || combined.contains("wa.me") {
            ("💬", "WhatsApp".to_string(), Some("whatsapp"))
        } else if combined.contains("jadwal kuliah") || combined.contains("mata kuliah") || n.icon == "appointment-soon" {
            ("📅", "Kuliah".to_string(), Some("schedule"))
        } else if combined.contains("spotify") || combined.contains("now playing") {
            ("🎵", "Spotify".to_string(), Some("music"))
        } else if combined.contains("firefox") || combined.contains("chrom") || combined.contains("brave") {
            ("🌐", n.app_name.clone(), Some("browser"))
        } else {
            let lbl = if n.app_name.is_empty() || n.app_name.eq_ignore_ascii_case("notify-send") {
                "Notif".to_string()
            } else {
                n.app_name.clone()
            };
            ("🔔", lbl, None)
        };

        if let Some(c) = cls_opt {
            self.notif_badge.add_css_class(c);
            self.notif_tag.add_css_class(c);
        }
        self.notif_badge.set_text(badge_txt);
        self.notif_tag.set_text(&format!("{} ↗", tag_txt));
        self.notif_title.set_text(if n.summary.is_empty() { &tag_txt } else { &n.summary });
        self.notif_body.set_text(if n.body.is_empty() {
            "Klik untuk langsung membuka tab/aplikasi"
        } else {
            &n.body
        });
    }
}
