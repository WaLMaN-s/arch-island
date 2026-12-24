use crate::services::{
    audio, battery, brightness, display, hardware, mpris, network,
    notifications::{self, NotificationPayload},
    quick_extras, screen_recorder, storage, system_stats, system_toggles, window_ops, x11, AppEvent,
};
use crate::ui::{
    clipboard::ClipboardView,
    compact::{CompactCallbacks, CompactWidgets},
    control_center::{ControlCallbacks, ControlCenterView},
    music::MusicView,
    schedule::ScheduleView,
    tasks::TasksView,
    AppData, ClipboardItem, ExpandedTab, IslandMode,
};
use gtk4::gdk::Display;
use gtk4::glib::{self, SourceId};
use gtk4::prelude::*;
use gtk4::{
    Align, Application, ApplicationWindow, Box as GtkBox, Button, CssProvider, EventControllerKey,
    EventControllerMotion, GestureClick, Label, Orientation, Popover, Revealer,
    RevealerTransitionType, ScrolledWindow, Stack, StackTransitionType,
    STYLE_PROVIDER_PRIORITY_APPLICATION,
};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::mpsc;
use std::time::{Duration, Instant};

enum RefreshResult {
    Light {
        media: Option<mpris::MediaState>,
        battery: Option<battery::BatteryState>,
        network: network::NetworkState,
    },
    Heavy {
        volume: audio::VolumeState,
        audio_sinks: Vec<audio::AudioSink>,
        mic: audio::VolumeState,
        brightness: brightness::BrightnessState,
        system: system_stats::SystemState,
        bluetooth: system_toggles::BluetoothState,
        display: display::DisplayState,
        recorder: screen_recorder::RecorderStatus,
        airplane: bool,
        power_profile: String,
        usb: Vec<system_toggles::UsbDriveInfo>,
        printers: Vec<system_toggles::PrinterInfo>,
    },
}

fn is_external_app_notif(p: &NotificationPayload) -> bool {
    let app = p.app_name.trim().to_lowercase();
    let entry = p.desktop_entry.as_deref().unwrap_or("").trim().to_lowercase();
    if app.is_empty() && entry.is_empty() {
        return false;
    }
    if app == "notify-send" || app == "arch-island" {
        return false;
    }
    p.has_action || !entry.is_empty() || !app.is_empty()
}

fn classify_notification(p: &NotificationPayload) -> &'static str {
    let combined = format!("{} {} {}", p.app_name, p.summary, p.body).to_lowercase();
    if p.icon == "appointment-soon"
        || combined.contains("jadwal kuliah")
        || combined.contains("mata kuliah")
    {
        "kuliah"
    } else if combined.contains("pengingat tugas")
        || combined.contains("(task)")
        || combined.contains("tab tasks")
    {
        "tasks"
    } else if combined.contains("spotify") || combined.contains("now playing") {
        "music"
    } else if is_external_app_notif(p) {
        "external"
    } else {
        "detail"
    }
}

fn half_screen_lyrics_size(data: &AppData) -> (i32, i32) {
    let w = ((data.screen_width as f64) * 0.56).round() as i32;
    let h = ((data.screen_height as f64) * 0.50).round() as i32;
    (w.clamp(680, 1120), h.clamp(420, 620))
}

/// Target card size (inner visible glass card) per tab (Controls subpages, Tasks, Kuliah & Clip dynamically fit content!)
fn card_dimensions_for(data: &AppData) -> (i32, i32) {
    match data.tab {
        ExpandedTab::Controls => (
            data.controls_target_size.0.clamp(424, 480),
            data.controls_target_size.1.clamp(165, 424),
        ),
        ExpandedTab::Tasks => (428, data.tasks_target_h.clamp(182, 396)),
        ExpandedTab::Kuliah => (462, data.kuliah_target_h.clamp(210, 412)),
        ExpandedTab::Clipboard => {
            let cnt = data.clipboard_history.len();
            let list_h = if cnt == 0 { 44 } else { (cnt as i32) * 46 + 10 };
            (436, (68 + 30 + 20 + list_h).clamp(178, 396))
        }
        ExpandedTab::Notification => (444, 296),
        ExpandedTab::Music => {
            if data.is_lyrics_open && data.is_lyrics_maximized {
                half_screen_lyrics_size(data)
            } else if data.is_lyrics_open {
                (480, 412)
            } else {
                (424, 210)
            }
        }
    }
}

/// Outer transparent X11 window dimensions (includes margin for real unclipped drop shadows!)
fn window_dimensions_for(data: &AppData) -> (i32, i32, bool) {
    match data.mode {
        IslandMode::Tucked => (180, 2, false),
        IslandMode::Compact => {
            if data.active_notification.is_some() {
                (508, 108, false)
            } else {
                let mut extra = 0;
                if data.recorder.is_recording {
                    extra += 56;
                }
                if data.is_dnd_active() {
                    extra += 24;
                }
                if data.caffeine {
                    extra += 24;
                }
                if data.power_profile == "power-saver" || data.power_profile == "performance" {
                    extra += 24;
                }
                if !data.printers.is_empty() {
                    extra += 24;
                }
                if data.bluetooth.connected_device.is_some() && data.bluetooth.battery_percent.is_some() {
                    extra += 48;
                }
                ((312 + extra).clamp(312, 472), 54, false)
            }
        }
        IslandMode::Expanded => {
            if data.tab == ExpandedTab::Music && data.is_lyrics_open && data.is_lyrics_maximized {
                let (cw, ch) = half_screen_lyrics_size(data);
                // Room for both 18px NotchNook concave ears + bottom drop shadow
                (cw + 68, ch + 56, true)
            } else {
                // Stable transparent canvas while expanded so 60fps card morphing has zero X11 jitter
                // and concave NotchNook ears + deep box-shadow are never clipped!
                (548, 468, true)
            }
        }
    }
}

struct MorphAnim {
    start_w: f64,
    start_h: f64,
    target_w: f64,
    target_h: f64,
    cur_w: f64,
    cur_h: f64,
    started_at: Instant,
    dur_secs: f64,
    is_shrinking: bool,
    active: bool,
}

pub fn build_ui(app: &Application) {
    let provider = CssProvider::new();
    provider.load_from_string(include_str!("style.css"));
    if let Some(display) = Display::default() {
        gtk4::style_context_add_provider_for_display(
            &display,
            &provider,
            STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }

    // Clean up any lingering Caffeine sleep inhibitor left over from an earlier killed instance
    quick_extras::cleanup_orphan_inhibitors();

    let initial_mac_theme = quick_extras::load_mac_theme_pref();
    let ear_mac_flag = Rc::new(RefCell::new(initial_mac_theme));
    let (screen_w, screen_h) = window_ops::get_primary_screen_size();
    let state = Rc::new(RefCell::new(AppData {
        screen_width: screen_w,
        screen_height: screen_h,
        mac_theme: initial_mac_theme,
        ..Default::default()
    }));

    let window = ApplicationWindow::builder()
        .application(app)
        .title("arch-island")
        .decorated(false)
        .resizable(true)
        .default_width(180)
        .default_height(2)
        .build();

    let root = GtkBox::new(Orientation::Vertical, 0);
    root.add_css_class("island-root");
    if initial_mac_theme {
        root.add_css_class("mac-theme");
    }
    window.set_child(Some(&root));

    let mode_stack = Stack::new();
    mode_stack.set_transition_type(StackTransitionType::Crossfade);
    mode_stack.set_transition_duration(120);
    mode_stack.set_vhomogeneous(false);
    mode_stack.set_hhomogeneous(false);
    root.append(&mode_stack);

    // Tucked 2px top trigger strip
    let tuck_box = GtkBox::new(Orientation::Horizontal, 0);
    tuck_box.add_css_class("tuck-strip");
    tuck_box.set_halign(Align::Center);

    // Refresh channels
    let (refresh_tx, refresh_rx) = mpsc::channel::<RefreshResult>();
    let light_busy = Rc::new(RefCell::new(false));
    let heavy_busy = Rc::new(RefCell::new(false));

    let trigger_light_refresh: Rc<dyn Fn()> = {
        let tx = refresh_tx.clone();
        let busy = light_busy.clone();
        Rc::new(move || {
            if *busy.borrow() {
                return;
            }
            *busy.borrow_mut() = true;
            let tx_c = tx.clone();
            std::thread::spawn(move || {
                let media = mpris::get_media_state();
                let bat = battery::get_battery_state();
                let net = network::get_network_state();
                let _ = tx_c.send(RefreshResult::Light {
                    media,
                    battery: bat,
                    network: net,
                });
            });
        })
    };

    let trigger_heavy_refresh: Rc<dyn Fn()> = {
        let tx = refresh_tx.clone();
        let busy = heavy_busy.clone();
        Rc::new(move || {
            if *busy.borrow() {
                return;
            }
            *busy.borrow_mut() = true;
            let tx_c = tx.clone();
            std::thread::spawn(move || {
                let volume = audio::get_volume_state();
                let audio_sinks = audio::get_audio_sinks();
                let mic = audio::get_mic_state();
                let bright = brightness::get_brightness_state();
                let sys = system_stats::get_system_state();
                let bt = system_toggles::get_bluetooth_state();
                let disp = display::get_display_state();
                let rec = screen_recorder::get_status();
                let air = system_toggles::get_airplane_mode();
                let power_profile = quick_extras::get_power_profile();
                let usb = system_toggles::get_usb_drives();
                let printers = system_toggles::get_printers();
                let _ = tx_c.send(RefreshResult::Heavy {
                    volume,
                    audio_sinks,
                    mic,
                    brightness: bright,
                    system: sys,
                    bluetooth: bt,
                    display: disp,
                    recorder: rec,
                    airplane: air,
                    power_profile,
                    usb,
                    printers,
                });
            });
        })
    };

    let sync_ui_holder: Rc<RefCell<Option<Rc<dyn Fn()>>>> = Rc::new(RefCell::new(None));
    let call_sync = {
        let h = sync_ui_holder.clone();
        Rc::new(move || {
            if let Some(ref f) = *h.borrow() {
                f();
            }
        })
    };

    let leave_timer: Rc<RefCell<Option<SourceId>>> = Rc::new(RefCell::new(None));
    let retract_timer: Rc<RefCell<Option<SourceId>>> = Rc::new(RefCell::new(None));
    let notif_ticks_left: Rc<RefCell<u32>> = Rc::new(RefCell::new(0));
    let hw_timer: Rc<RefCell<Option<SourceId>>> = Rc::new(RefCell::new(None));

    let cancel_timers = {
        let lt = leave_timer.clone();
        let rt = retract_timer.clone();
        Rc::new(move || {
            if let Some(id) = lt.borrow_mut().take() {
                id.remove();
            }
            if let Some(id) = rt.borrow_mut().take() {
                id.remove();
            }
        })
    };

    let set_modal_lock: Rc<dyn Fn(bool)> = {
        let st = state.clone();
        Rc::new(move |locked| {
            st.borrow_mut().has_modal_open = locked;
        })
    };

    // Smooth slide-up retract helper before tucking X11 window to 180x2!
    let compact_revealer = Revealer::new();
    compact_revealer.set_transition_type(RevealerTransitionType::SlideDown);
    compact_revealer.set_transition_duration(210);
    compact_revealer.set_reveal_child(false);

    let expanded_revealer = Revealer::new();
    expanded_revealer.set_transition_type(RevealerTransitionType::SlideDown);
    expanded_revealer.set_transition_duration(0);
    expanded_revealer.set_reveal_child(false);

    // Late-bound shrink-to-notch helper (enabled for BOTH Arch Glass & Mac Black themes!)
    let shrink_holder: Rc<RefCell<Option<Rc<dyn Fn(IslandMode)>>>> = Rc::new(RefCell::new(None));

    let smooth_tuck_fn: Rc<dyn Fn()> = {
        let st = state.clone();
        let sync = call_sync.clone();
        let crev = compact_revealer.clone();
        let erev = expanded_revealer.clone();
        let rt = retract_timer.clone();
        let sh = shrink_holder.clone();
        Rc::new(move || {
            if let Some(old) = rt.borrow_mut().take() {
                old.remove();
            }
            let is_exp = st.borrow().mode == IslandMode::Expanded;
            if is_exp {
                if let Some(ref f) = *sh.borrow() {
                    f(IslandMode::Tucked);
                    return;
                }
            }
            crev.set_reveal_child(false);
            erev.set_reveal_child(false);
            let st2 = st.clone();
            let sync2 = sync.clone();
            let rt2 = rt.clone();
            let id = glib::timeout_add_local_once(Duration::from_millis(215), move || {
                rt2.borrow_mut().take();
                let should = {
                    let mut d = st2.borrow_mut();
                    if !d.is_hovered && !d.has_modal_open && !d.is_lyrics_open {
                        d.mode = IslandMode::Tucked;
                        d.active_notification = None;
                        d.active_hardware = None;
                        d.selected_notification = None;
                        true
                    } else {
                        false
                    }
                };
                if should {
                    sync2();
                }
            });
            *rt.borrow_mut() = Some(id);
        })
    };

    let stop_scanners_holder: Rc<RefCell<Option<Rc<dyn Fn()>>>> = Rc::new(RefCell::new(None));
    let call_stop_scanners = {
        let h = stop_scanners_holder.clone();
        Rc::new(move || {
            if let Some(ref f) = *h.borrow() {
                f();
            }
        })
    };

    let collapse_fn: Rc<dyn Fn()> = {
        let st = state.clone();
        let sync = call_sync.clone();
        let ct = cancel_timers.clone();
        let tuck = smooth_tuck_fn.clone();
        let stop_sc = call_stop_scanners.clone();
        let sh = shrink_holder.clone();
        Rc::new(move || {
            ct();
            stop_sc();
            let (hovered, was_exp) = {
                let mut d = st.borrow_mut();
                d.is_lyrics_open = false;
                d.is_lyrics_maximized = false;
                d.has_modal_open = false;
                d.selected_notification = None;
                (d.is_hovered, d.mode == IslandMode::Expanded)
            };
            if was_exp {
                if let Some(ref f) = *sh.borrow() {
                    f(if hovered {
                        IslandMode::Compact
                    } else {
                        IslandMode::Tucked
                    });
                    return;
                }
            }
            if hovered {
                st.borrow_mut().mode = IslandMode::Compact;
                sync();
            } else {
                tuck();
            }
        })
    };

    let open_notification_fn: Rc<dyn Fn(NotificationPayload)> = {
        let st = state.clone();
        let sync = call_sync.clone();
        let nticks = notif_ticks_left.clone();
        let tr_heavy = trigger_heavy_refresh.clone();
        let tuck = smooth_tuck_fn.clone();
        Rc::new(move |payload| {
            *nticks.borrow_mut() = 0;
            let target = classify_notification(&payload);
            match target {
                "kuliah" => {
                    {
                        let mut d = st.borrow_mut();
                        d.active_notification = None;
                        d.selected_notification = None;
                        d.mode = IslandMode::Expanded;
                        d.tab = ExpandedTab::Kuliah;
                    }
                    sync();
                }
                "tasks" => {
                    {
                        let mut d = st.borrow_mut();
                        d.active_notification = None;
                        d.selected_notification = None;
                        d.mode = IslandMode::Expanded;
                        d.tab = ExpandedTab::Tasks;
                    }
                    sync();
                }
                "music" => {
                    {
                        let mut d = st.borrow_mut();
                        d.active_notification = None;
                        d.selected_notification = None;
                        d.mode = IslandMode::Expanded;
                        d.tab = ExpandedTab::Music;
                    }
                    sync();
                }
                "external" => {
                    {
                        let mut d = st.borrow_mut();
                        d.active_notification = None;
                        d.selected_notification = None;
                        d.is_hovered = false;
                        d.is_lyrics_open = false;
                        d.is_lyrics_maximized = false;
                        d.has_modal_open = false;
                    }
                    tuck();
                    window_ops::activate_notification(payload);
                }
                _ => {
                    {
                        let mut d = st.borrow_mut();
                        d.active_notification = None;
                        d.selected_notification = Some(payload);
                        d.mode = IslandMode::Expanded;
                        d.tab = ExpandedTab::Notification;
                    }
                    tr_heavy();
                    sync();
                }
            }
        })
    };

    let open_notif_detail_fn: Rc<dyn Fn(NotificationPayload)> = {
        let st = state.clone();
        let sync = call_sync.clone();
        let nticks = notif_ticks_left.clone();
        Rc::new(move |payload| {
            *nticks.borrow_mut() = 0;
            {
                let mut d = st.borrow_mut();
                d.active_notification = None;
                d.selected_notification = Some(payload);
                d.mode = IslandMode::Expanded;
                d.tab = ExpandedTab::Notification;
            }
            sync();
        })
    };

    let dismiss_notif_fn: Rc<dyn Fn()> = {
        let st = state.clone();
        let sync = call_sync.clone();
        let nticks = notif_ticks_left.clone();
        let tuck = smooth_tuck_fn.clone();
        Rc::new(move || {
            *nticks.borrow_mut() = 0;
            let (did, hovered) = {
                let mut d = st.borrow_mut();
                let id = d.active_notification.as_ref().and_then(|n| n.dbus_id);
                d.active_notification = None;
                d.active_hardware = None;
                (id, d.is_hovered)
            };
            if let Some(id) = did {
                notifications::close_dunst_notification(id);
            }
            if hovered {
                sync();
            } else {
                tuck();
            }
        })
    };

    let toggle_expand_fn: Rc<dyn Fn()> = {
        let st = state.clone();
        let sync = call_sync.clone();
        let tr_heavy = trigger_heavy_refresh.clone();
        let tr_light = trigger_light_refresh.clone();
        Rc::new(move || {
            let mut need_heavy = false;
            {
                let mut d = st.borrow_mut();
                if d.mode == IslandMode::Expanded {
                    d.mode = IslandMode::Compact;
                    d.is_lyrics_open = false;
                    d.is_lyrics_maximized = false;
                    d.has_modal_open = false;
                } else {
                    d.mode = IslandMode::Expanded;
                    if d.recorder.is_recording {
                        d.tab = ExpandedTab::Controls;
                        need_heavy = true;
                    } else if d.media.as_ref().map(|m| m.status == "Playing").unwrap_or(false) {
                        d.tab = ExpandedTab::Music;
                    } else {
                        d.tab = ExpandedTab::Controls;
                        need_heavy = true;
                    }
                }
            }
            tr_light();
            if need_heavy {
                tr_heavy();
            }
            sync();
        })
    };

    // === COMPACT WIDGET (with optional Mac NotchNook concave ears, inside SlideDown Revealer) ===
    let compact_widgets = Rc::new(CompactWidgets::new(CompactCallbacks {
        on_toggle_expand: toggle_expand_fn.clone(),
        on_open_notif: open_notification_fn.clone(),
        on_detail_notif: open_notif_detail_fn.clone(),
        on_dismiss_notif: dismiss_notif_fn.clone(),
    }));
    let compact_ear_l = crate::ui::make_notch_ear(true, 14, ear_mac_flag.clone(), false);
    let compact_ear_r = crate::ui::make_notch_ear(false, 14, ear_mac_flag.clone(), false);
    let compact_notch_wrap = GtkBox::new(Orientation::Horizontal, 0);
    compact_notch_wrap.set_halign(Align::Center);
    compact_notch_wrap.set_valign(Align::Start);
    compact_notch_wrap.append(&compact_ear_l);
    compact_notch_wrap.append(&compact_widgets.root);
    compact_notch_wrap.append(&compact_ear_r);
    compact_revealer.set_child(Some(&compact_notch_wrap));

    // === EXPANDED CANVAS + SMOOTHLY MORPHING CARD (with clip viewport & Mac concave ears!) ===
    let expanded_backdrop = GtkBox::new(Orientation::Vertical, 0);
    expanded_backdrop.set_hexpand(true);
    expanded_backdrop.set_vexpand(true);
    expanded_backdrop.set_halign(Align::Fill);
    expanded_backdrop.set_valign(Align::Fill);

    let expanded_card = GtkBox::new(Orientation::Vertical, 0);
    expanded_card.add_css_class("expanded-card");
    expanded_card.set_halign(Align::Center);
    expanded_card.set_valign(Align::Start);

    // Clip viewport allows GTK4 to shrink expanded_card smoothly down to compact notch size (254x30)!
    let card_clip = ScrolledWindow::new();
    card_clip.set_policy(gtk4::PolicyType::External, gtk4::PolicyType::External);
    card_clip.set_min_content_width(0);
    card_clip.set_min_content_height(0);
    card_clip.set_propagate_natural_width(false);
    card_clip.set_propagate_natural_height(false);
    card_clip.set_hexpand(true);
    card_clip.set_vexpand(true);
    expanded_card.append(&card_clip);

    let card_content = GtkBox::new(Orientation::Vertical, 0);
    card_content.set_hexpand(true);
    card_content.set_vexpand(true);
    card_clip.set_child(Some(&card_content));

    let exp_ear_l = crate::ui::make_notch_ear(true, 18, ear_mac_flag.clone(), true);
    let exp_ear_r = crate::ui::make_notch_ear(false, 18, ear_mac_flag.clone(), true);
    let expanded_notch_wrap = GtkBox::new(Orientation::Horizontal, 0);
    expanded_notch_wrap.set_halign(Align::Center);
    expanded_notch_wrap.set_valign(Align::Start);
    expanded_notch_wrap.append(&exp_ear_l);
    expanded_notch_wrap.append(&expanded_card);
    expanded_notch_wrap.append(&exp_ear_r);

    // Click on transparent backdrop around card collapses immediately!
    let backdrop_click = GestureClick::new();
    {
        let st = state.clone();
        let col = collapse_fn.clone();
        let ecard = expanded_card.clone();
        let bdrop = expanded_backdrop.clone();
        backdrop_click.connect_released(move |_, _, x, y| {
            let d = st.borrow();
            if d.mode == IslandMode::Expanded && !d.is_lyrics_open && !d.has_modal_open {
                let inside = ecard
                    .compute_bounds(&bdrop)
                    .map(|b| {
                        let px = x as f32;
                        let py = y as f32;
                        px >= b.x() && px <= b.x() + b.width() && py >= b.y() && py <= b.y() + b.height()
                    })
                    .unwrap_or(true);
                drop(d);
                if !inside {
                    col();
                }
            }
        });
    }
    expanded_backdrop.add_controller(backdrop_click);

    // Header bar
    let hdr_bar = GtkBox::new(Orientation::Horizontal, 6);
    hdr_bar.add_css_class("header-bar");

    let tab_pill_box = GtkBox::new(Orientation::Horizontal, 2);
    tab_pill_box.add_css_class("tab-pill-box");

    let btn_tab_ctrl = Button::with_label("⚙ Controls");
    btn_tab_ctrl.add_css_class("tab-btn");
    let btn_tab_music = Button::with_label("♫ Music");
    btn_tab_music.add_css_class("tab-btn");
    let btn_tab_tasks = Button::with_label("☑ Tasks");
    btn_tab_tasks.add_css_class("tab-btn");
    let btn_tab_kuliah = Button::with_label("🎓 Kuliah");
    btn_tab_kuliah.add_css_class("tab-btn");
    let btn_tab_clip = Button::with_label("📋 Clip");
    btn_tab_clip.add_css_class("tab-btn");

    tab_pill_box.append(&btn_tab_ctrl);
    tab_pill_box.append(&btn_tab_music);
    tab_pill_box.append(&btn_tab_tasks);
    tab_pill_box.append(&btn_tab_kuliah);
    tab_pill_box.append(&btn_tab_clip);

    let hdr_spacer = GtkBox::new(Orientation::Horizontal, 0);
    hdr_spacer.set_hexpand(true);

    // Power Menu (with full keyboard loop: Clip -> Right -> Power -> Right -> Controls, plus Up/Down/Enter/P)
    let power_btn = Button::with_label("⏻");
    power_btn.add_css_class("header-circle-btn");
    power_btn.set_cursor_from_name(Some("pointer"));
    power_btn.set_tooltip_text(Some("Menu Daya (Panah → dari Clip / ← dari Controls / tombol P)"));

    let power_pop = Popover::new();
    if initial_mac_theme {
        power_pop.add_css_class("mac-theme");
    }
    power_pop.set_parent(&power_btn);
    let power_col = GtkBox::new(Orientation::Vertical, 4);
    let pending_power: Rc<RefCell<Option<&'static str>>> = Rc::new(RefCell::new(None));
    let power_focus_idx: Rc<RefCell<usize>> = Rc::new(RefCell::new(0));
    let mut power_items_vec: Vec<(&'static str, &'static str, &'static str, Button)> = Vec::new();

    for (key, default_lbl, confirm_lbl, danger) in [
        ("lock", "🔒 Lock Screen", "Yakin Lock?", false),
        ("suspend", "🌙 Sleep", "Yakin Sleep?", false),
        ("reboot", "↻ Restart", "Yakin Restart?", true),
        ("shutdown", "⏻ Power Off", "Yakin Matikan?", true),
    ] {
        let b = Button::with_label(default_lbl);
        b.add_css_class("pill-btn");
        b.set_cursor_from_name(Some("pointer"));
        if danger {
            b.add_css_class("danger");
        }
        power_col.append(&b);
        power_items_vec.push((key, default_lbl, confirm_lbl, b));
    }
    let power_items = Rc::new(power_items_vec);

    let reset_power_labels: Rc<dyn Fn()> = {
        let pp = pending_power.clone();
        let items = power_items.clone();
        Rc::new(move || {
            *pp.borrow_mut() = None;
            for (_, def_lbl, _, btn) in items.iter() {
                btn.set_label(def_lbl);
            }
        })
    };

    let sync_power_focus: Rc<dyn Fn()> = {
        let idx = power_focus_idx.clone();
        let items = power_items.clone();
        Rc::new(move || {
            let cur = *idx.borrow();
            for (i, (_, _, _, btn)) in items.iter().enumerate() {
                if i == cur {
                    btn.add_css_class("pow-focused");
                } else {
                    btn.remove_css_class("pow-focused");
                }
            }
        })
    };

    for (i, &(key, default_lbl, confirm_lbl, ref b)) in power_items.iter().enumerate() {
        let pp = pending_power.clone();
        let pfi = power_focus_idx.clone();
        let reset = reset_power_labels.clone();
        let sync_pf = sync_power_focus.clone();
        let pop = power_pop.clone();
        let col_fn = collapse_fn.clone();
        let st_pow = state.clone();
        b.connect_clicked(move |btn| {
            *pfi.borrow_mut() = i;
            sync_pf();
            let confirmed = *pp.borrow() == Some(key);
            if !confirmed {
                reset();
                *pp.borrow_mut() = Some(key);
                btn.set_label(confirm_lbl);
                return;
            }
            if key == "suspend" {
                st_pow.borrow_mut().caffeine = false;
            }
            reset();
            pop.popdown();
            col_fn();
            window_ops::execute_power_action(key);
            let _ = default_lbl;
        });
    }
    power_pop.set_child(Some(&power_col));

    let open_power_menu_fn: Rc<dyn Fn()> = {
        let pop = power_pop.clone();
        let pbtn = power_btn.clone();
        let pfi = power_focus_idx.clone();
        let reset = reset_power_labels.clone();
        let sync_pf = sync_power_focus.clone();
        let lock = set_modal_lock.clone();
        Rc::new(move || {
            reset();
            *pfi.borrow_mut() = 0;
            sync_pf();
            pbtn.add_css_class("active");
            lock(true);
            pop.popup();
        })
    };

    {
        let open_pm = open_power_menu_fn.clone();
        power_btn.connect_clicked(move |_| open_pm());
    }
    {
        let lock = set_modal_lock.clone();
        let pbtn = power_btn.clone();
        let reset = reset_power_labels.clone();
        let win = window.clone();
        power_pop.connect_closed(move |_| {
            reset();
            pbtn.remove_css_class("active");
            lock(false);
            gtk4::prelude::GtkWindowExt::set_focus(&win, gtk4::Widget::NONE);
        });
    }

    let close_btn = Button::with_label("✕");
    close_btn.add_css_class("header-circle-btn");
    close_btn.add_css_class("danger");
    close_btn.set_cursor_from_name(Some("pointer"));
    let col_btn_cb = collapse_fn.clone();
    close_btn.connect_clicked(move |_| col_btn_cb());

    hdr_bar.append(&tab_pill_box);
    hdr_bar.append(&hdr_spacer);
    hdr_bar.append(&power_btn);
    hdr_bar.append(&close_btn);
    card_content.append(&hdr_bar);

    let tab_stack = Stack::new();
    tab_stack.set_hhomogeneous(false);
    tab_stack.set_vhomogeneous(false);
    tab_stack.set_vexpand(true);
    tab_stack.set_transition_type(StackTransitionType::Crossfade);
    tab_stack.set_transition_duration(120);
    card_content.append(&tab_stack);

    let clear_notifs_fn: Rc<dyn Fn()> = {
        let st = state.clone();
        let sync = call_sync.clone();
        Rc::new(move || {
            st.borrow_mut().notifications.clear();
            sync();
        })
    };

    let on_display_changed: Rc<dyn Fn()> = {
        let st = state.clone();
        let tr_h = trigger_heavy_refresh.clone();
        let sync = call_sync.clone();
        Rc::new(move || {
            quick_extras::reapply_night_light_if_needed();
            let (sw, sh) = window_ops::get_primary_screen_size();
            {
                let mut d = st.borrow_mut();
                d.screen_width = sw;
                d.screen_height = sh;
            }
            let (w, h, focus) = window_dimensions_for(&st.borrow());
            window_ops::i3_configure_window(w, h, focus, sw);
            tr_h();
            sync();
        })
    };

    let on_set_window_visible: Rc<dyn Fn(bool)> = {
        let win = window.clone();
        let st = state.clone();
        Rc::new(move |vis| {
            win.set_visible(vis);
            if vis {
                let d = st.borrow();
                let (w, h, focus) = window_dimensions_for(&d);
                let sw = d.screen_width;
                glib::idle_add_local_once(move || {
                    window_ops::i3_configure_window(w, h, focus, sw);
                });
            }
        })
    };

    let on_recorder_changed: Rc<dyn Fn()> = {
        let st = state.clone();
        let sync = call_sync.clone();
        Rc::new(move || {
            st.borrow_mut().recorder = screen_recorder::get_status();
            sync();
        })
    };

    // Native GTK4 X11 Clipboard History watcher (zero polling, RAM-only, max 15 items)
    let push_clipboard_text: Rc<dyn Fn(String)> = {
        let st = state.clone();
        let sync = call_sync.clone();
        Rc::new(move |raw: String| {
            if raw.trim().is_empty() || raw.len() > 16_384 {
                return;
            }
            let changed = {
                let mut d = st.borrow_mut();
                if d.clipboard_history.first().map(|c| c.text == raw).unwrap_or(false) {
                    false
                } else {
                    let ts = chrono::Local::now().format("%H:%M").to_string();
                    d.clipboard_history.retain(|c| c.text != raw);
                    d.clipboard_history.insert(0, ClipboardItem { text: raw, time_str: ts });
                    d.clipboard_history.truncate(15);
                    true
                }
            };
            if changed {
                sync();
            }
        })
    };

    let read_system_clipboard: Rc<dyn Fn()> = {
        let push = push_clipboard_text.clone();
        Rc::new(move || {
            if let Some(dpy) = Display::default() {
                let cb = dpy.clipboard();
                let p = push.clone();
                cb.read_text_async(gtk4::gio::Cancellable::NONE, move |res| {
                    if let Ok(Some(txt)) = res {
                        p(txt.to_string());
                    }
                });
            }
        })
    };

    if let Some(dpy) = Display::default() {
        let cb = dpy.clipboard();
        let rd = read_system_clipboard.clone();
        cb.connect_changed(move |_| {
            rd();
        });
    }
    read_system_clipboard();

    let control_view = Rc::new(ControlCenterView::new(ControlCallbacks {
        set_modal_lock: set_modal_lock.clone(),
        on_request_refresh: {
            let l = trigger_light_refresh.clone();
            let h = trigger_heavy_refresh.clone();
            Rc::new(move || {
                l();
                h();
            })
        },
        on_open_notif: open_notification_fn.clone(),
        on_clear_notifs: clear_notifs_fn,
        on_collapse: collapse_fn.clone(),
        on_display_changed: on_display_changed.clone(),
        on_recorder_changed,
        on_set_window_visible,
        on_toggle_night_light: {
            let st = state.clone();
            let sync = call_sync.clone();
            Rc::new(move || {
                let next = {
                    let mut d = st.borrow_mut();
                    d.night_light = !d.night_light;
                    d.night_light
                };
                quick_extras::set_night_light(next);
                sync();
            })
        },
        on_toggle_caffeine: {
            let st = state.clone();
            let sync = call_sync.clone();
            Rc::new(move || {
                let next = {
                    let mut d = st.borrow_mut();
                    d.caffeine = !d.caffeine;
                    d.caffeine
                };
                quick_extras::set_caffeine(next);
                sync();
            })
        },
        on_toggle_dnd: {
            let st = state.clone();
            let sync = call_sync.clone();
            Rc::new(move || {
                {
                    let mut d = st.borrow_mut();
                    d.dnd_manual = !d.dnd_manual;
                }
                sync();
            })
        },
        on_toggle_auto_dnd: {
            let st = state.clone();
            let sync = call_sync.clone();
            Rc::new(move || {
                {
                    let mut d = st.borrow_mut();
                    d.auto_dnd = !d.auto_dnd;
                }
                sync();
            })
        },
        on_toggle_mac_theme: {
            let st = state.clone();
            let sync = call_sync.clone();
            let r = root.clone();
            let pop = power_pop.clone();
            let emf = ear_mac_flag.clone();
            let cel = compact_ear_l.clone();
            let cer = compact_ear_r.clone();
            let eel = exp_ear_l.clone();
            let eer = exp_ear_r.clone();
            Rc::new(move || {
                let next = {
                    let mut d = st.borrow_mut();
                    d.mac_theme = !d.mac_theme;
                    d.mac_theme
                };
                *emf.borrow_mut() = next;
                if next {
                    r.add_css_class("mac-theme");
                    pop.add_css_class("mac-theme");
                } else {
                    r.remove_css_class("mac-theme");
                    pop.remove_css_class("mac-theme");
                }
                cel.queue_draw();
                cer.queue_draw();
                eel.queue_draw();
                eer.queue_draw();
                quick_extras::save_mac_theme_pref(next);
                sync();
            })
        },
        on_set_power_profile: {
            let st = state.clone();
            let sync = call_sync.clone();
            let tr_h = trigger_heavy_refresh.clone();
            Rc::new(move |profile: String| {
                st.borrow_mut().power_profile = profile.clone();
                sync();
                std::thread::spawn(move || {
                    let _ = quick_extras::set_power_profile(&profile);
                });
                let tr2 = tr_h.clone();
                glib::timeout_add_local_once(Duration::from_millis(350), move || tr2());
            })
        },
        on_size_change: {
            let st = state.clone();
            let sync = call_sync.clone();
            Rc::new(move |w, h| {
                let changed = {
                    let mut d = st.borrow_mut();
                    if d.controls_target_size != (w, h) {
                        d.controls_target_size = (w, h);
                        d.mode == IslandMode::Expanded && d.tab == ExpandedTab::Controls
                    } else {
                        false
                    }
                };
                if changed {
                    let s2 = sync.clone();
                    glib::idle_add_local_once(move || s2());
                }
            })
        },
    }));
    {
        let cv = control_view.clone();
        *stop_scanners_holder.borrow_mut() = Some(Rc::new(move || {
            cv.stop_active_scanners();
        }));
    }

    let music_view = Rc::new(MusicView::new(
        {
            let st = state.clone();
            let sync = call_sync.clone();
            Rc::new(move |lyrics_open| {
                {
                    let mut d = st.borrow_mut();
                    d.is_lyrics_open = lyrics_open;
                    if !lyrics_open {
                        d.is_lyrics_maximized = false;
                    }
                }
                sync();
            })
        },
        {
            let st = state.clone();
            let sync = call_sync.clone();
            Rc::new(move |maximized| {
                {
                    let mut d = st.borrow_mut();
                    d.is_lyrics_maximized = maximized;
                    if maximized {
                        d.is_lyrics_open = true;
                    }
                }
                sync();
            })
        },
        collapse_fn.clone(),
        trigger_light_refresh.clone(),
    ));

    let tasks_view = Rc::new(TasksView::new(set_modal_lock.clone(), {
        let st = state.clone();
        let sync = call_sync.clone();
        Rc::new(move |h| {
            let changed = {
                let mut d = st.borrow_mut();
                if d.tasks_target_h != h {
                    d.tasks_target_h = h;
                    d.mode == IslandMode::Expanded && d.tab == ExpandedTab::Tasks
                } else {
                    false
                }
            };
            if changed {
                sync();
            }
        })
    }));
    let schedule_view = Rc::new(ScheduleView::new(None, set_modal_lock.clone(), {
        let st = state.clone();
        let sync = call_sync.clone();
        Rc::new(move |h| {
            let changed = {
                let mut d = st.borrow_mut();
                if d.kuliah_target_h != h {
                    d.kuliah_target_h = h;
                    d.mode == IslandMode::Expanded && d.tab == ExpandedTab::Kuliah
                } else {
                    false
                }
            };
            if changed {
                sync();
            }
        })
    }));

    let clipboard_view = Rc::new(ClipboardView::new(
        {
            let push = push_clipboard_text.clone();
            Rc::new(move |text: String| {
                if let Some(dpy) = Display::default() {
                    dpy.clipboard().set_text(&text);
                }
                push(text);
            })
        },
        {
            let st = state.clone();
            let sync = call_sync.clone();
            Rc::new(move |idx: usize| {
                {
                    let mut d = st.borrow_mut();
                    if idx < d.clipboard_history.len() {
                        d.clipboard_history.remove(idx);
                    }
                }
                sync();
            })
        },
        {
            let st = state.clone();
            let sync = call_sync.clone();
            Rc::new(move || {
                st.borrow_mut().clipboard_history.clear();
                sync();
            })
        },
    ));

    // Notification Detail Pane
    let notif_detail_page = GtkBox::new(Orientation::Vertical, 7);
    let nd_top = GtkBox::new(Orientation::Horizontal, 6);
    let nd_back = Button::with_label("← Kembali");
    nd_back.add_css_class("pill-btn");
    let nd_app_lbl = Label::new(Some(""));
    nd_app_lbl.add_css_class("sub-label");
    nd_app_lbl.set_hexpand(true);
    nd_app_lbl.set_xalign(1.0);
    nd_top.append(&nd_back);
    nd_top.append(&nd_app_lbl);

    let nd_card = GtkBox::new(Orientation::Vertical, 6);
    nd_card.add_css_class("soft-panel");
    nd_card.set_vexpand(true);
    let nd_title = Label::new(Some(""));
    nd_title.add_css_class("notif-title");
    nd_title.set_xalign(0.0);
    nd_title.set_wrap(true);
    let nd_scroll = ScrolledWindow::new();
    nd_scroll.set_vexpand(true);
    let nd_body = Label::new(Some(""));
    nd_body.add_css_class("notif-body");
    nd_body.set_xalign(0.0);
    nd_body.set_yalign(0.0);
    nd_body.set_wrap(true);
    nd_scroll.set_child(Some(&nd_body));
    nd_card.append(&nd_title);
    nd_card.append(&nd_scroll);

    let nd_actions = GtkBox::new(Orientation::Horizontal, 6);
    let nd_open_app = Button::with_label("↗ Buka Aplikasi / Tab");
    nd_open_app.add_css_class("pill-btn");
    nd_open_app.add_css_class("primary");
    nd_open_app.set_hexpand(true);
    let nd_del = Button::with_label("🗑 Hapus");
    nd_del.add_css_class("pill-btn");
    nd_del.add_css_class("danger");
    nd_actions.append(&nd_open_app);
    nd_actions.append(&nd_del);

    notif_detail_page.append(&nd_top);
    notif_detail_page.append(&nd_card);
    notif_detail_page.append(&nd_actions);

    {
        let st = state.clone();
        let sync = call_sync.clone();
        nd_back.connect_clicked(move |_| {
            {
                let mut d = st.borrow_mut();
                d.selected_notification = None;
                d.tab = ExpandedTab::Controls;
            }
            sync();
        });
    }
    {
        let st = state.clone();
        let col = collapse_fn.clone();
        nd_open_app.connect_clicked(move |_| {
            let sel = st.borrow().selected_notification.clone();
            col();
            if let Some(p) = sel {
                window_ops::activate_notification(p);
            }
        });
    }
    {
        let st = state.clone();
        let sync = call_sync.clone();
        nd_del.connect_clicked(move |_| {
            {
                let mut d = st.borrow_mut();
                if let Some(sel) = d.selected_notification.take() {
                    d.notifications.retain(|n| n.id != sel.id);
                    if let Some(did) = sel.dbus_id {
                        notifications::close_dunst_notification(did);
                    }
                }
                d.tab = ExpandedTab::Controls;
            }
            sync();
        });
    }

    tab_stack.add_named(&control_view.root, Some("controls"));
    tab_stack.add_named(&music_view.root, Some("music"));
    tab_stack.add_named(&tasks_view.root, Some("tasks"));
    tab_stack.add_named(&schedule_view.root, Some("kuliah"));
    tab_stack.add_named(&clipboard_view.root, Some("clipboard"));
    tab_stack.add_named(&notif_detail_page, Some("notification"));

    for (btn, tab) in [
        (&btn_tab_ctrl, ExpandedTab::Controls),
        (&btn_tab_music, ExpandedTab::Music),
        (&btn_tab_tasks, ExpandedTab::Tasks),
        (&btn_tab_kuliah, ExpandedTab::Kuliah),
        (&btn_tab_clip, ExpandedTab::Clipboard),
    ] {
        let st = state.clone();
        let sync = call_sync.clone();
        let mv = music_view.clone();
        let cv = control_view.clone();
        let clv = clipboard_view.clone();
        let tr_h = trigger_heavy_refresh.clone();
        let rd_cb = read_system_clipboard.clone();
        btn.connect_clicked(move |_| {
            {
                let mut d = st.borrow_mut();
                d.tab = tab;
                d.selected_notification = None;
                if tab != ExpandedTab::Music {
                    d.is_lyrics_open = false;
                    d.is_lyrics_maximized = false;
                    mv.close_lyrics();
                }
                if tab != ExpandedTab::Controls {
                    cv.stop_active_scanners();
                }
            }
            if tab == ExpandedTab::Controls {
                tr_h();
            } else if tab == ExpandedTab::Clipboard {
                clv.reset_hint();
                rd_cb();
            }
            sync();
        });
    }

    expanded_revealer.set_child(Some(&expanded_notch_wrap));
    expanded_backdrop.append(&expanded_revealer);

    mode_stack.add_named(&tuck_box, Some("tucked"));
    mode_stack.add_named(&compact_revealer, Some("compact"));
    mode_stack.add_named(&expanded_backdrop, Some("expanded"));
    mode_stack.set_visible_child_name("tucked");

    let last_win_geom: Rc<RefCell<(i32, i32, bool)>> = Rc::new(RefCell::new((0, 0, false)));
    let pending_shrink_geom: Rc<RefCell<Option<(i32, i32, bool, i32)>>> =
        Rc::new(RefCell::new(None));

    // === 60 FPS TWO-WAY MORPH ANIMATOR (Grows out of top notch & shrinks smoothly back!) ===
    let morph = Rc::new(RefCell::new(MorphAnim {
        start_w: 400.0,
        start_h: 210.0,
        target_w: 400.0,
        target_h: 210.0,
        cur_w: 400.0,
        cur_h: 210.0,
        started_at: Instant::now(),
        dur_secs: 0.24,
        is_shrinking: false,
        active: false,
    }));

    {
        let m = morph.clone();
        let ecard = expanded_card.clone();
        let ccontent = card_content.clone();
        let psg = pending_shrink_geom.clone();
        let lg = last_win_geom.clone();
        let st = state.clone();
        let win = window.clone();
        expanded_card.add_tick_callback(move |_, _| {
            let mut anim = m.borrow_mut();
            if !anim.active {
                return glib::ControlFlow::Continue;
            }
            let elapsed = anim.started_at.elapsed().as_secs_f64();
            let t = (elapsed / anim.dur_secs).clamp(0.0, 1.0);
            let ease = if anim.is_shrinking {
                // Crisp ease-in-out shrink back into top notch
                if t < 0.5 {
                    4.0 * t * t * t
                } else {
                    1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
                }
            } else {
                // Snappy cubic ease-out expand from top notch
                1.0 - (1.0 - t).powi(3)
            };
            anim.cur_w = anim.start_w + (anim.target_w - anim.start_w) * ease;
            anim.cur_h = anim.start_h + (anim.target_h - anim.start_h) * ease;
            ecard.set_size_request(anim.cur_w.round() as i32, anim.cur_h.round() as i32);
            let alpha = if anim.is_shrinking {
                (1.0 - t * 1.5).clamp(0.0, 1.0)
            } else {
                ((t - 0.12) / 0.65).clamp(0.0, 1.0)
            };
            ccontent.set_opacity(alpha);
            if t >= 1.0 {
                anim.active = false;
                let was_shrinking = anim.is_shrinking;
                if !was_shrinking {
                    ccontent.set_opacity(1.0);
                }
                drop(anim);
                // Now that expanded_card has reached its final smaller size, shrink & re-center
                // the outer X11 window cleanly so i3wm never applies stale width/position hints.
                if !was_shrinking {
                    if let Some((pw, ph, pf, psw)) = psg.borrow_mut().take() {
                        let cur_want = window_dimensions_for(&st.borrow());
                        if cur_want == (pw, ph, pf) {
                            *lg.borrow_mut() = (pw, ph, pf);
                            win.set_default_size(pw, ph);
                            win.queue_resize();
                            let lg_guard = lg.clone();
                            glib::idle_add_local_once(move || {
                                window_ops::i3_configure_window(pw, ph, pf, psw);
                                glib::timeout_add_local_once(
                                    std::time::Duration::from_millis(60),
                                    move || {
                                        if *lg_guard.borrow() == (pw, ph, pf) {
                                            window_ops::i3_configure_window(pw, ph, pf, psw);
                                        }
                                    },
                                );
                            });
                        }
                    }
                }
            }
            glib::ControlFlow::Continue
        });
    }

    // Bind smooth shrink-to-notch helper for Mac Dynamic Island theme
    {
        let st = state.clone();
        let sync = call_sync.clone();
        let m_anim = morph.clone();
        let rt = retract_timer.clone();
        let ccontent = card_content.clone();
        *shrink_holder.borrow_mut() = Some(Rc::new(move |dest: IslandMode| {
            if let Some(old) = rt.borrow_mut().take() {
                old.remove();
            }
            {
                let mut anim = m_anim.borrow_mut();
                anim.start_w = anim.cur_w.max(248.0);
                anim.start_h = anim.cur_h.max(30.0);
                anim.target_w = if dest == IslandMode::Tucked {
                    208.0
                } else {
                    254.0
                };
                anim.target_h = if dest == IslandMode::Tucked {
                    10.0
                } else {
                    30.0
                };
                anim.started_at = Instant::now();
                anim.dur_secs = 0.21;
                anim.is_shrinking = true;
                anim.active = true;
            }
            let st2 = st.clone();
            let sync2 = sync.clone();
            let rt2 = rt.clone();
            let m2 = m_anim.clone();
            let cc2 = ccontent.clone();
            let id = glib::timeout_add_local_once(Duration::from_millis(220), move || {
                rt2.borrow_mut().take();
                {
                    let mut anim = m2.borrow_mut();
                    anim.active = false;
                    anim.is_shrinking = false;
                }
                cc2.set_opacity(1.0);
                let proceed = {
                    let mut d = st2.borrow_mut();
                    if dest == IslandMode::Compact {
                        d.mode = IslandMode::Compact;
                        true
                    } else if !d.is_hovered && !d.has_modal_open && !d.is_lyrics_open {
                        d.mode = IslandMode::Tucked;
                        d.active_notification = None;
                        d.active_hardware = None;
                        d.selected_notification = None;
                        true
                    } else {
                        false
                    }
                };
                if proceed {
                    sync2();
                }
            });
            *rt.borrow_mut() = Some(id);
        }));
    }

    // === MASTER UI SYNC ===
    let last_mode: Rc<RefCell<IslandMode>> = Rc::new(RefCell::new(IslandMode::Tucked));
    {
        let st = state.clone();
        let win = window.clone();
        let mstack = mode_stack.clone();
        let tstack = tab_stack.clone();
        let ecard = expanded_card.clone();
        let hdr = hdr_bar.clone();
        let crev = compact_revealer.clone();
        let erev = expanded_revealer.clone();
        let cw = compact_widgets.clone();
        let cv = control_view.clone();
        let mv = music_view.clone();
        let clv = clipboard_view.clone();
        let lg = last_win_geom.clone();
        let psg = pending_shrink_geom.clone();
        let lm = last_mode.clone();
        let rt_check = retract_timer.clone();
        let m_anim = morph.clone();
        let b_ctrl = btn_tab_ctrl.clone();
        let b_mus = btn_tab_music.clone();
        let b_tsk = btn_tab_tasks.clone();
        let b_kul = btn_tab_kuliah.clone();
        let b_clp = btn_tab_clip.clone();
        let nd_app = nd_app_lbl.clone();
        let nd_t = nd_title.clone();
        let nd_b = nd_body.clone();
        let nd_oa = nd_open_app.clone();
        let tr_h = trigger_heavy_refresh.clone();
        let tr_l = trigger_light_refresh.clone();
        let on_disp_chg = on_display_changed.clone();

        let refresh_both: Rc<dyn Fn()> = Rc::new(move || {
            tr_l();
            tr_h();
        });

        let sync: Rc<dyn Fn()> = Rc::new(move || {
            let data = st.borrow().clone();
            let (w, h, focus) = window_dimensions_for(&data);
            let prev_mode = *lm.borrow();
            *lm.borrow_mut() = data.mode;

            let (prev_w, prev_h, _) = *lg.borrow();
            let defer_shrink = data.mode == IslandMode::Expanded
                && prev_mode == IslandMode::Expanded
                && (w < prev_w || h < prev_h);

            if *lg.borrow() != (w, h, focus) {
                if defer_shrink {
                    // Keep the outer window large while expanded_card smoothly morphs down,
                    // then shrink & re-center once at t >= 1.0 to avoid i3wm off-center drift!
                    *psg.borrow_mut() = Some((w, h, focus, data.screen_width));
                } else {
                    *psg.borrow_mut() = None;
                    *lg.borrow_mut() = (w, h, focus);
                    win.set_default_size(w, h);
                    win.queue_resize();
                    let sw = data.screen_width;
                    let lg_guard = lg.clone();
                    glib::idle_add_local_once(move || {
                        window_ops::i3_configure_window(w, h, focus, sw);
                        glib::timeout_add_local_once(
                            std::time::Duration::from_millis(60),
                            move || {
                                if *lg_guard.borrow() == (w, h, focus) {
                                    window_ops::i3_configure_window(w, h, focus, sw);
                                }
                            },
                        );
                    });
                }
            } else {
                *psg.borrow_mut() = None;
            }

            match data.mode {
                IslandMode::Tucked => {
                    hdr.set_visible(true);
                    ecard.remove_css_class("lyrics-fullscreen");
                    mv.exit_lyrics_maximize();
                    crev.set_reveal_child(false);
                    erev.set_reveal_child(false);
                    mstack.set_visible_child_name("tucked");
                }
                IslandMode::Compact => {
                    hdr.set_visible(true);
                    ecard.remove_css_class("lyrics-fullscreen");
                    mv.exit_lyrics_maximize();
                    erev.set_reveal_child(false);
                    cw.update(&data);
                    mstack.set_visible_child_name("compact");
                    // Trigger smooth slide-down reveal (unless retract animation is underway!)
                    if rt_check.borrow().is_none() {
                        let crev2 = crev.clone();
                        let rt2 = rt_check.clone();
                        glib::idle_add_local_once(move || {
                            if rt2.borrow().is_none() {
                                crev2.set_reveal_child(true);
                            }
                        });
                    }
                }
                IslandMode::Expanded => {
                    crev.set_reveal_child(false);
                    let (tw, th) = card_dimensions_for(&data);
                    {
                        let mut anim = m_anim.borrow_mut();
                        if prev_mode != IslandMode::Expanded || anim.is_shrinking {
                            // Fresh expand: grow right out of the top compact notch (BOTH themes!)
                            if anim.is_shrinking {
                                // Smoothly reverse direction from current mid-shrink size!
                                anim.start_w = anim.cur_w;
                                anim.start_h = anim.cur_h;
                                anim.dur_secs = 0.22;
                            } else {
                                anim.start_w = 254.0;
                                anim.start_h = 30.0;
                                anim.dur_secs = 0.25;
                            }
                            anim.cur_w = anim.start_w;
                            anim.cur_h = anim.start_h;
                            anim.target_w = tw as f64;
                            anim.target_h = th as f64;
                            anim.started_at = Instant::now();
                            anim.is_shrinking = false;
                            anim.active = true;
                            ecard.set_size_request(anim.cur_w as i32, anim.cur_h as i32);
                        } else if (anim.target_w - tw as f64).abs() > 0.5
                            || (anim.target_h - th as f64).abs() > 0.5
                        {
                            // Smooth 60fps morph between tabs!
                            anim.start_w = anim.cur_w;
                            anim.start_h = anim.cur_h;
                            anim.target_w = tw as f64;
                            anim.target_h = th as f64;
                            anim.started_at = Instant::now();
                            anim.dur_secs = 0.22;
                            anim.is_shrinking = false;
                            anim.active = true;
                        }
                    }

                    mstack.set_visible_child_name("expanded");
                    erev.set_reveal_child(true);

                    // Hide top Island menu bar when lyrics are maximized to half-screen
                    let hide_hdr = data.tab == ExpandedTab::Music
                        && data.is_lyrics_open
                        && data.is_lyrics_maximized;
                    hdr.set_visible(!hide_hdr);
                    if hide_hdr {
                        ecard.add_css_class("lyrics-fullscreen");
                    } else {
                        ecard.remove_css_class("lyrics-fullscreen");
                        if !data.is_lyrics_open {
                            mv.exit_lyrics_maximize();
                        }
                    }

                    for (btn, tab) in [
                        (&b_ctrl, ExpandedTab::Controls),
                        (&b_mus, ExpandedTab::Music),
                        (&b_tsk, ExpandedTab::Tasks),
                        (&b_kul, ExpandedTab::Kuliah),
                        (&b_clp, ExpandedTab::Clipboard),
                    ] {
                        if data.tab == tab {
                            btn.add_css_class("active");
                        } else {
                            btn.remove_css_class("active");
                        }
                    }

                    match data.tab {
                        ExpandedTab::Controls => {
                            cv.update(&data, &refresh_both, &on_disp_chg);
                            tstack.set_visible_child_name("controls");
                        }
                        ExpandedTab::Music => {
                            mv.update(&data);
                            tstack.set_visible_child_name("music");
                        }
                        ExpandedTab::Tasks => {
                            tstack.set_visible_child_name("tasks");
                        }
                        ExpandedTab::Kuliah => {
                            tstack.set_visible_child_name("kuliah");
                        }
                        ExpandedTab::Clipboard => {
                            clv.update(&data);
                            tstack.set_visible_child_name("clipboard");
                        }
                        ExpandedTab::Notification => {
                            if let Some(ref sel) = data.selected_notification {
                                nd_app.set_text(&format!("{} • {}", sel.app_name, sel.time_str));
                                nd_t.set_text(&sel.summary);
                                nd_b.set_text(if sel.body.is_empty() {
                                    "Tidak ada detail tambahan."
                                } else {
                                    &sel.body
                                });
                                nd_oa.set_visible(is_external_app_notif(sel));
                            }
                            tstack.set_visible_child_name("notification");
                        }
                    }
                }
            }
        });
        *sync_ui_holder.borrow_mut() = Some(sync);
    }

    // === PRECISE HOVER CONTROLLERS ON VISIBLE SURFACES (Not transparent shadow backdrop!) ===
    let on_hover_enter = {
        let st = state.clone();
        let sync = call_sync.clone();
        let ct = cancel_timers.clone();
        let crev = compact_revealer.clone();
        let erev = expanded_revealer.clone();
        let m_anim = morph.clone();
        Rc::new(move || {
            ct();
            let was_shrinking = m_anim.borrow().is_shrinking;
            let mut changed = was_shrinking;
            let mode_now;
            {
                let mut d = st.borrow_mut();
                d.is_hovered = true;
                if d.mode == IslandMode::Tucked {
                    d.mode = IslandMode::Compact;
                    changed = true;
                }
                mode_now = d.mode;
            }
            if mode_now == IslandMode::Compact {
                crev.set_reveal_child(true);
            } else if mode_now == IslandMode::Expanded {
                erev.set_reveal_child(true);
            }
            if changed {
                sync();
            }
        })
    };

    let on_hover_leave = {
        let st = state.clone();
        let lt = leave_timer.clone();
        let ct = cancel_timers.clone();
        let tuck = smooth_tuck_fn.clone();
        let nticks = notif_ticks_left.clone();
        Rc::new(move || {
            ct();
            let (mode_now, has_notif, skip_close) = {
                let mut d = st.borrow_mut();
                d.is_hovered = false;
                (
                    d.mode,
                    d.active_notification.is_some(),
                    d.is_lyrics_open || d.has_modal_open,
                )
            };

            if mode_now == IslandMode::Expanded {
                if skip_close {
                    return;
                }
                let st2 = st.clone();
                let tuck2 = tuck.clone();
                let lt2 = lt.clone();
                let id = glib::timeout_add_local_once(Duration::from_millis(300), move || {
                    lt2.borrow_mut().take();
                    let d = st2.borrow();
                    if !d.is_hovered && d.mode == IslandMode::Expanded && !d.is_lyrics_open && !d.has_modal_open {
                        drop(d);
                        tuck2();
                    }
                });
                *lt.borrow_mut() = Some(id);
                return;
            }

            if mode_now == IslandMode::Compact && has_notif {
                if *nticks.borrow() > 18 || *nticks.borrow() == 0 {
                    *nticks.borrow_mut() = 18;
                }
                return;
            }

            if mode_now == IslandMode::Compact {
                let st2 = st.clone();
                let tuck2 = tuck.clone();
                let lt2 = lt.clone();
                let id = glib::timeout_add_local_once(Duration::from_millis(360), move || {
                    lt2.borrow_mut().take();
                    let d = st2.borrow();
                    if !d.is_hovered
                        && d.mode == IslandMode::Compact
                        && d.active_notification.is_none()
                        && d.active_hardware.is_none()
                    {
                        drop(d);
                        tuck2();
                    }
                });
                *lt.borrow_mut() = Some(id);
            }
        })
    };

    for widget in [
        tuck_box.upcast_ref::<gtk4::Widget>(),
        compact_widgets.root.upcast_ref::<gtk4::Widget>(),
        expanded_card.upcast_ref::<gtk4::Widget>(),
    ] {
        let m = EventControllerMotion::new();
        let ent = on_hover_enter.clone();
        m.connect_enter(move |_, _, _| ent());
        let lv = on_hover_leave.clone();
        m.connect_leave(move |_| lv());
        widget.add_controller(m);
    }

    // Shared direct tab switcher (used by both window and power popover keyboard navigation)
    let switch_to_tab: Rc<dyn Fn(ExpandedTab)> = {
        let st = state.clone();
        let sync = call_sync.clone();
        let mv = music_view.clone();
        let cv = control_view.clone();
        let clv = clipboard_view.clone();
        let tr_h = trigger_heavy_refresh.clone();
        let rd_cb = read_system_clipboard.clone();
        let win = window.clone();
        Rc::new(move |target| {
            {
                let mut d = st.borrow_mut();
                d.tab = target;
                d.selected_notification = None;
                if target != ExpandedTab::Music {
                    d.is_lyrics_open = false;
                    mv.close_lyrics();
                }
                if target != ExpandedTab::Controls {
                    cv.stop_active_scanners();
                }
            }
            gtk4::prelude::GtkWindowExt::set_focus(&win, gtk4::Widget::NONE);
            if target == ExpandedTab::Controls {
                tr_h();
            } else if target == ExpandedTab::Clipboard {
                clv.reset_hint();
                rd_cb();
            }
            sync();
        })
    };

    // Power Popover keyboard handler (Up/Down/Enter to pick action, Left -> Kuliah, Right -> Controls, Esc -> close)
    let pop_key_ctrl = EventControllerKey::new();
    pop_key_ctrl.set_propagation_phase(gtk4::PropagationPhase::Capture);
    {
        let pop = power_pop.clone();
        let pfi = power_focus_idx.clone();
        let items = power_items.clone();
        let reset = reset_power_labels.clone();
        let sync_pf = sync_power_focus.clone();
        let sw = switch_to_tab.clone();
        pop_key_ctrl.connect_key_pressed(move |_, key, _, _| {
            if !pop.is_visible() {
                return glib::Propagation::Proceed;
            }
            match key {
                gtk4::gdk::Key::Down => {
                    reset();
                    let len = items.len();
                    let next = (*pfi.borrow() + 1) % len;
                    *pfi.borrow_mut() = next;
                    sync_pf();
                    glib::Propagation::Stop
                }
                gtk4::gdk::Key::Up => {
                    reset();
                    let len = items.len();
                    let next = (*pfi.borrow() + len - 1) % len;
                    *pfi.borrow_mut() = next;
                    sync_pf();
                    glib::Propagation::Stop
                }
                gtk4::gdk::Key::Return | gtk4::gdk::Key::KP_Enter => {
                    let idx = *pfi.borrow();
                    if let Some((_, _, _, btn)) = items.get(idx) {
                        btn.emit_clicked();
                    }
                    glib::Propagation::Stop
                }
                gtk4::gdk::Key::Right => {
                    pop.popdown();
                    sw(ExpandedTab::Controls);
                    glib::Propagation::Stop
                }
                gtk4::gdk::Key::Left => {
                    pop.popdown();
                    sw(ExpandedTab::Clipboard);
                    glib::Propagation::Stop
                }
                gtk4::gdk::Key::Escape => {
                    pop.popdown();
                    glib::Propagation::Stop
                }
                _ => glib::Propagation::Proceed,
            }
        });
    }
    power_pop.add_controller(pop_key_ctrl);

    // Keyboard shortcuts (Capture phase: Controls <-> Music <-> Tasks <-> Kuliah <-> Power, plus 'P' & Esc)
    let key_ctrl = EventControllerKey::new();
    key_ctrl.set_propagation_phase(gtk4::PropagationPhase::Capture);
    {
        let st = state.clone();
        let col = collapse_fn.clone();
        let win = window.clone();
        let pop = power_pop.clone();
        let open_pm = open_power_menu_fn.clone();
        let sw = switch_to_tab.clone();
        let mv_key = music_view.clone();
        let sync_key = call_sync.clone();
        const CYCLE_TABS: [ExpandedTab; 5] = [
            ExpandedTab::Controls,
            ExpandedTab::Music,
            ExpandedTab::Tasks,
            ExpandedTab::Kuliah,
            ExpandedTab::Clipboard,
        ];
        key_ctrl.connect_key_pressed(move |_, key, _, _| {
            if st.borrow().mode != IslandMode::Expanded {
                return glib::Propagation::Proceed;
            }

            if key == gtk4::gdk::Key::Escape {
                if pop.is_visible() {
                    pop.popdown();
                } else if st.borrow().is_lyrics_maximized {
                    st.borrow_mut().is_lyrics_maximized = false;
                    mv_key.exit_lyrics_maximize();
                    sync_key();
                } else {
                    col();
                }
                return glib::Propagation::Stop;
            }

            // Keep normal keyboard behavior ONLY when typing inside a text input
            let in_text_input = gtk4::prelude::GtkWindowExt::focus(&win)
                .map(|fw| {
                    fw.is::<gtk4::Text>()
                        || fw.is::<gtk4::Entry>()
                        || fw.is::<gtk4::PasswordEntry>()
                })
                .unwrap_or(false);
            if in_text_input || st.borrow().is_lyrics_maximized {
                return glib::Propagation::Proceed;
            }

            if (key == gtk4::gdk::Key::p || key == gtk4::gdk::Key::P) && !pop.is_visible() {
                open_pm();
                return glib::Propagation::Stop;
            }

            if key == gtk4::gdk::Key::Right || key == gtk4::gdk::Key::Left {
                if pop.is_visible() {
                    pop.popdown();
                    sw(if key == gtk4::gdk::Key::Right {
                        ExpandedTab::Controls
                    } else {
                        ExpandedTab::Clipboard
                    });
                    return glib::Propagation::Stop;
                }

                let cur_tab = st.borrow().tab;
                if cur_tab == ExpandedTab::Notification {
                    sw(ExpandedTab::Controls);
                    return glib::Propagation::Stop;
                }

                let cur_idx = CYCLE_TABS
                    .iter()
                    .position(|&t| t == cur_tab)
                    .unwrap_or(0);

                if key == gtk4::gdk::Key::Right {
                    if cur_idx == CYCLE_TABS.len() - 1 {
                        // From Kuliah -> Right opens Power Menu!
                        open_pm();
                    } else {
                        sw(CYCLE_TABS[cur_idx + 1]);
                    }
                } else if cur_idx == 0 {
                    // From Controls -> Left opens Power Menu!
                    open_pm();
                } else {
                    sw(CYCLE_TABS[cur_idx - 1]);
                }

                return glib::Propagation::Stop;
            }

            glib::Propagation::Proceed
        });
    }
    window.add_controller(key_ctrl);

    {
        let col = collapse_fn.clone();
        window.connect_close_request(move |_| {
            col();
            glib::Propagation::Stop
        });
    }

    // === START BACKGROUND SERVICES ===
    system_toggles::enforce_bluetooth_startup_pref();
    let (evt_tx, evt_rx) = mpsc::channel::<AppEvent>();
    notifications::start_notification_monitor(evt_tx.clone());
    hardware::start_hardware_monitor(evt_tx);
    storage::start_reminder_monitor();
    x11::start_x11_enforcer();

    trigger_light_refresh();
    trigger_heavy_refresh();

    // === EVENT + COUNTDOWN PUMP ===
    {
        let st = state.clone();
        let sync = call_sync.clone();
        let tuck = smooth_tuck_fn.clone();
        let cw = compact_widgets.clone();
        let nticks = notif_ticks_left.clone();
        let hwt = hw_timer.clone();
        let tr_h = trigger_heavy_refresh.clone();
        let lbusy = light_busy.clone();
        let hbusy = heavy_busy.clone();

        glib::timeout_add_local(Duration::from_millis(100), move || {
            let mut need_sync = false;

            while let Ok(res) = refresh_rx.try_recv() {
                match res {
                    RefreshResult::Light { media, battery, network } => {
                        *lbusy.borrow_mut() = false;
                        let mut d = st.borrow_mut();
                        d.media = media;
                        d.battery = battery;
                        d.network = network;
                        need_sync = true;
                    }
                    RefreshResult::Heavy {
                        volume,
                        audio_sinks,
                        mic,
                        brightness,
                        system,
                        bluetooth,
                        display,
                        recorder,
                        airplane,
                        power_profile,
                        usb,
                        printers,
                    } => {
                        *hbusy.borrow_mut() = false;
                        let mut d = st.borrow_mut();
                        d.volume = volume;
                        d.audio_sinks = audio_sinks;
                        d.mic = mic;
                        d.brightness = brightness;
                        d.system = system;
                        d.bluetooth = bluetooth;
                        d.display = display;
                        d.recorder = recorder;
                        d.airplane_mode = airplane;
                        d.power_profile = power_profile;
                        d.usb_drives = usb;
                        d.printers = printers;
                        need_sync = true;
                    }
                }
            }

            while let Ok(evt) = evt_rx.try_recv() {
                match evt {
                    AppEvent::Notification(payload) => {
                        let suppressed = {
                            let mut d = st.borrow_mut();
                            d.notifications.retain(|n| n.id != payload.id);
                            d.notifications.insert(0, payload.clone());
                            d.notifications.truncate(20);
                            if d.is_dnd_active() {
                                true
                            } else {
                                d.active_hardware = None;
                                d.active_notification = Some(payload);
                                if d.mode == IslandMode::Tucked {
                                    d.mode = IslandMode::Compact;
                                }
                                false
                            }
                        };
                        if !suppressed {
                            *nticks.borrow_mut() = 60;
                            cw.notif_progress.set_fraction(1.0);
                        }
                        need_sync = true;
                    }
                    AppEvent::Hardware(hw) => {
                        if hw.kind == "printer" || hw.kind == "usb" || hw.kind == "audio" || hw.kind == "display" {
                            tr_h();
                        }
                        {
                            let mut d = st.borrow_mut();
                            d.active_notification = None;
                            d.active_hardware = Some(hw);
                            if d.mode == IslandMode::Tucked {
                                d.mode = IslandMode::Compact;
                            }
                        }
                        if let Some(old) = hwt.borrow_mut().take() {
                            old.remove();
                        }
                        let st2 = st.clone();
                        let tuck2 = tuck.clone();
                        let sync2 = sync.clone();
                        let hwt2 = hwt.clone();
                        let id = glib::timeout_add_local_once(Duration::from_millis(2800), move || {
                            hwt2.borrow_mut().take();
                            let should_tuck = {
                                let mut d = st2.borrow_mut();
                                d.active_hardware = None;
                                !d.is_hovered && d.mode == IslandMode::Compact && d.active_notification.is_none()
                            };
                            if should_tuck {
                                tuck2();
                            } else {
                                sync2();
                            }
                        });
                        *hwt.borrow_mut() = Some(id);
                        need_sync = true;
                    }
                }
            }

            let ticks_now = *nticks.borrow();
            if ticks_now > 0 {
                let hovered = st.borrow().is_hovered;
                if !hovered {
                    let next = ticks_now - 1;
                    *nticks.borrow_mut() = next;
                    cw.notif_progress.set_fraction((next as f64 / 60.0).clamp(0.0, 1.0));
                    if next == 0 {
                        let should_tuck = {
                            let d = st.borrow();
                            d.mode == IslandMode::Compact && !d.is_hovered
                        };
                        if should_tuck {
                            tuck();
                        } else {
                            st.borrow_mut().active_notification = None;
                            need_sync = true;
                        }
                    }
                }
            }

            if need_sync {
                sync();
            }
            glib::ControlFlow::Continue
        });
    }

    // === LOW-POWER PERIODIC POLLING ===
    {
        let st = state.clone();
        let tr_l = trigger_light_refresh.clone();
        let sync = call_sync.clone();
        let tick_counter = Rc::new(RefCell::new(0u32));
        glib::timeout_add_local(Duration::from_secs(1), move || {
            let rec_now = screen_recorder::get_status();
            let rec_changed = {
                let mut d = st.borrow_mut();
                let was = d.recorder.is_recording;
                d.recorder = rec_now.clone();
                rec_now.is_recording || was
            };
            if rec_changed {
                sync();
            }

            let (mode, lyrics_open, is_music) = {
                let d = st.borrow();
                (d.mode, d.is_lyrics_open, d.tab == ExpandedTab::Music)
            };
            let mut c = tick_counter.borrow_mut();
            *c += 1;
            if mode == IslandMode::Expanded && is_music && lyrics_open {
                tr_l();
            } else if mode != IslandMode::Tucked && (*c % 3 == 0) {
                tr_l();
            } else if *c % 9 == 0 {
                tr_l();
            }
            glib::ControlFlow::Continue
        });
    }

    window.present();
    call_sync();
    window_ops::i3_configure_window(180, 2, false, screen_w);
}
