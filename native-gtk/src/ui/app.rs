use crate::services::{
    audio, battery, brightness, hardware, mpris, network,
    notifications::{self, NotificationPayload},
    storage, system_stats, system_toggles, window_ops, x11, AppEvent,
};
use crate::ui::{
    compact::{CompactCallbacks, CompactWidgets},
    control_center::{ControlCallbacks, ControlCenterView},
    music::MusicView,
    schedule::ScheduleView,
    tasks::TasksView,
    AppData, ExpandedTab, IslandMode,
};
use gtk4::gdk::Display;
use gtk4::glib::{self, SourceId};
use gtk4::prelude::*;
use gtk4::{
    Align, Application, ApplicationWindow, Box as GtkBox, Button, CssProvider, EventControllerKey,
    EventControllerMotion, Label, Orientation, Popover, ScrolledWindow, Stack,
    StackTransitionType, STYLE_PROVIDER_PRIORITY_APPLICATION,
};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::mpsc;
use std::time::Duration;

enum RefreshResult {
    Light {
        media: Option<mpris::MediaState>,
        battery: Option<battery::BatteryState>,
        network: network::NetworkState,
    },
    Heavy {
        volume: audio::VolumeState,
        mic: audio::VolumeState,
        brightness: brightness::BrightnessState,
        system: system_stats::SystemState,
        bluetooth: system_toggles::BluetoothState,
        airplane: bool,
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

fn dimensions_for(data: &AppData) -> (i32, i32, bool) {
    match data.mode {
        IslandMode::Tucked => (180, 2, false),
        IslandMode::Compact => {
            if data.active_notification.is_some() {
                (444, 76, false)
            } else {
                (332, 34, false)
            }
        }
        IslandMode::Expanded => {
            let (w, h) = match data.tab {
                ExpandedTab::Controls => (446, 360),
                ExpandedTab::Tasks => (412, 345),
                ExpandedTab::Kuliah => (456, 365),
                ExpandedTab::Notification => (440, 280),
                ExpandedTab::Music => {
                    if data.is_lyrics_open {
                        (480, 440)
                    } else {
                        (396, 206)
                    }
                }
            };
            (w, h, true)
        }
    }
}

pub fn build_ui(app: &Application) {
    // Load GTK4 dark glass CSS
    let provider = CssProvider::new();
    provider.load_from_string(include_str!("style.css"));
    if let Some(display) = Display::default() {
        gtk4::style_context_add_provider_for_display(
            &display,
            &provider,
            STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }

    let screen_w = window_ops::get_primary_screen_width();
    let state = Rc::new(RefCell::new(AppData {
        screen_width: screen_w,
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
                let mic = audio::get_mic_state();
                let bright = brightness::get_brightness_state();
                let sys = system_stats::get_system_state();
                let bt = system_toggles::get_bluetooth_state();
                let air = system_toggles::get_airplane_mode();
                let usb = system_toggles::get_usb_drives();
                let printers = system_toggles::get_printers();
                let _ = tx_c.send(RefreshResult::Heavy {
                    volume,
                    mic,
                    brightness: bright,
                    system: sys,
                    bluetooth: bt,
                    airplane: air,
                    usb,
                    printers,
                });
            });
        })
    };

    // Forward-declared sync closure so every action can re-layout window + widgets cleanly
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
    let notif_ticks_left: Rc<RefCell<u32>> = Rc::new(RefCell::new(0)); // 60 ticks * 100ms = 6.0s
    let hw_timer: Rc<RefCell<Option<SourceId>>> = Rc::new(RefCell::new(None));

    let cancel_leave_timer = {
        let lt = leave_timer.clone();
        Rc::new(move || {
            if let Some(id) = lt.borrow_mut().take() {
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

    let collapse_fn: Rc<dyn Fn()> = {
        let st = state.clone();
        let sync = call_sync.clone();
        let clt = cancel_leave_timer.clone();
        Rc::new(move || {
            clt();
            {
                let mut d = st.borrow_mut();
                d.is_lyrics_open = false;
                d.has_modal_open = false;
                d.selected_notification = None;
                d.mode = if d.is_hovered {
                    IslandMode::Compact
                } else {
                    IslandMode::Tucked
                };
            }
            sync();
        })
    };

    // Open notification action (jumps straight to WhatsApp/Browser tab for external apps!)
    let open_notification_fn: Rc<dyn Fn(NotificationPayload)> = {
        let st = state.clone();
        let sync = call_sync.clone();
        let nticks = notif_ticks_left.clone();
        let tr_heavy = trigger_heavy_refresh.clone();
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
                        d.is_lyrics_open = false;
                        d.has_modal_open = false;
                        d.mode = IslandMode::Tucked;
                    }
                    sync();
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
        Rc::new(move || {
            *nticks.borrow_mut() = 0;
            let did = {
                let mut d = st.borrow_mut();
                let id = d.active_notification.as_ref().and_then(|n| n.dbus_id);
                d.active_notification = None;
                d.active_hardware = None;
                if !d.is_hovered && d.mode == IslandMode::Compact {
                    d.mode = IslandMode::Tucked;
                }
                id
            };
            if let Some(id) = did {
                notifications::close_dunst_notification(id);
            }
            sync();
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
                    d.has_modal_open = false;
                } else {
                    d.mode = IslandMode::Expanded;
                    if d.media.as_ref().map(|m| m.status == "Playing").unwrap_or(false) {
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

    // === COMPACT WIDGET ===
    let compact_widgets = Rc::new(CompactWidgets::new(CompactCallbacks {
        on_toggle_expand: toggle_expand_fn.clone(),
        on_open_notif: open_notification_fn.clone(),
        on_detail_notif: open_notif_detail_fn.clone(),
        on_dismiss_notif: dismiss_notif_fn.clone(),
    }));

    // === EXPANDED CONTAINER ===
    let expanded_card = GtkBox::new(Orientation::Vertical, 0);
    expanded_card.add_css_class("expanded-card");
    expanded_card.set_halign(Align::Center);
    expanded_card.set_valign(Align::Start);

    // Header bar (Tabs + Power Menu + Close)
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

    tab_pill_box.append(&btn_tab_ctrl);
    tab_pill_box.append(&btn_tab_music);
    tab_pill_box.append(&btn_tab_tasks);
    tab_pill_box.append(&btn_tab_kuliah);

    let hdr_spacer = GtkBox::new(Orientation::Horizontal, 0);
    hdr_spacer.set_hexpand(true);

    // Power Menu Button + Popover (2-click confirm)
    let power_btn = Button::with_label("⏻");
    power_btn.add_css_class("icon-btn");
    power_btn.set_tooltip_text(Some("Menu Daya"));

    let power_pop = Popover::new();
    power_pop.set_parent(&power_btn);
    let power_col = GtkBox::new(Orientation::Vertical, 4);
    let pending_power: Rc<RefCell<Option<&'static str>>> = Rc::new(RefCell::new(None));

    for (key, default_lbl, confirm_lbl, danger) in [
        ("lock", "🔒 Lock Screen", "Yakin Lock?", false),
        ("suspend", "🌙 Sleep", "Yakin Sleep?", false),
        ("reboot", "↻ Restart", "Yakin Restart?", true),
        ("shutdown", "⏻ Power Off", "Yakin Matikan?", true),
    ] {
        let b = Button::with_label(default_lbl);
        b.add_css_class("pill-btn");
        if danger {
            b.add_css_class("danger");
        }
        let pp = pending_power.clone();
        let pop = power_pop.clone();
        let col_fn = collapse_fn.clone();
        b.connect_clicked(move |btn| {
            let confirmed = *pp.borrow() == Some(key);
            if !confirmed {
                *pp.borrow_mut() = Some(key);
                btn.set_label(confirm_lbl);
                return;
            }
            *pp.borrow_mut() = None;
            btn.set_label(default_lbl);
            pop.popdown();
            col_fn();
            window_ops::execute_power_action(key);
        });
        power_col.append(&b);
    }
    power_pop.set_child(Some(&power_col));

    {
        let pop = power_pop.clone();
        let pp = pending_power.clone();
        let lock = set_modal_lock.clone();
        power_btn.connect_clicked(move |_| {
            *pp.borrow_mut() = None;
            lock(true);
            pop.popup();
        });
    }
    {
        let lock = set_modal_lock.clone();
        power_pop.connect_closed(move |_| {
            lock(false);
        });
    }

    let close_btn = Button::with_label("✕");
    close_btn.add_css_class("icon-btn");
    close_btn.add_css_class("danger");
    let col_btn_cb = collapse_fn.clone();
    close_btn.connect_clicked(move |_| col_btn_cb());

    hdr_bar.append(&tab_pill_box);
    hdr_bar.append(&hdr_spacer);
    hdr_bar.append(&power_btn);
    hdr_bar.append(&close_btn);
    expanded_card.append(&hdr_bar);

    // Tab content stack (non-homogeneous so window dynamically resizes width & height per tab!)
    let tab_stack = Stack::new();
    tab_stack.set_hhomogeneous(false);
    tab_stack.set_vhomogeneous(false);
    tab_stack.set_vexpand(true);
    tab_stack.set_transition_type(StackTransitionType::Crossfade);
    tab_stack.set_transition_duration(110);
    expanded_card.append(&tab_stack);

    let clear_notifs_fn: Rc<dyn Fn()> = {
        let st = state.clone();
        let sync = call_sync.clone();
        Rc::new(move || {
            st.borrow_mut().notifications.clear();
            sync();
        })
    };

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
    }));

    let music_view = Rc::new(MusicView::new(
        {
            let st = state.clone();
            let sync = call_sync.clone();
            Rc::new(move |lyrics_open| {
                st.borrow_mut().is_lyrics_open = lyrics_open;
                sync();
            })
        },
        collapse_fn.clone(),
        trigger_light_refresh.clone(),
    ));

    let tasks_view = Rc::new(TasksView::new(set_modal_lock.clone()));
    let schedule_view = Rc::new(ScheduleView::new(None, set_modal_lock.clone()));

    // Notification Detail Pane
    let notif_detail_page = GtkBox::new(Orientation::Vertical, 8);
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
    nd_card.add_css_class("glass-tile");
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
    tab_stack.add_named(&notif_detail_page, Some("notification"));

    // Wire tab buttons
    for (btn, tab) in [
        (&btn_tab_ctrl, ExpandedTab::Controls),
        (&btn_tab_music, ExpandedTab::Music),
        (&btn_tab_tasks, ExpandedTab::Tasks),
        (&btn_tab_kuliah, ExpandedTab::Kuliah),
    ] {
        let st = state.clone();
        let sync = call_sync.clone();
        let mv = music_view.clone();
        let tr_h = trigger_heavy_refresh.clone();
        btn.connect_clicked(move |_| {
            {
                let mut d = st.borrow_mut();
                d.tab = tab;
                d.selected_notification = None;
                if tab != ExpandedTab::Music {
                    d.is_lyrics_open = false;
                    mv.close_lyrics();
                }
            }
            if tab == ExpandedTab::Controls {
                tr_h();
            }
            sync();
        });
    }

    mode_stack.add_named(&tuck_box, Some("tucked"));
    mode_stack.add_named(&compact_widgets.root, Some("compact"));
    mode_stack.add_named(&expanded_card, Some("expanded"));
    mode_stack.set_visible_child_name("tucked");

    // === MASTER UI SYNC FUNCTION ===
    let last_geom: Rc<RefCell<(i32, i32, bool)>> = Rc::new(RefCell::new((0, 0, false)));
    {
        let st = state.clone();
        let win = window.clone();
        let mstack = mode_stack.clone();
        let tstack = tab_stack.clone();
        let ecard = expanded_card.clone();
        let cw = compact_widgets.clone();
        let cv = control_view.clone();
        let mv = music_view.clone();
        let lg = last_geom.clone();
        let b_ctrl = btn_tab_ctrl.clone();
        let b_mus = btn_tab_music.clone();
        let b_tsk = btn_tab_tasks.clone();
        let b_kul = btn_tab_kuliah.clone();
        let nd_app = nd_app_lbl.clone();
        let nd_t = nd_title.clone();
        let nd_b = nd_body.clone();
        let nd_oa = nd_open_app.clone();
        let tr_h = trigger_heavy_refresh.clone();
        let tr_l = trigger_light_refresh.clone();

        let refresh_both: Rc<dyn Fn()> = Rc::new(move || {
            tr_l();
            tr_h();
        });

        let sync: Rc<dyn Fn()> = Rc::new(move || {
            let data = st.borrow().clone();
            let (w, h, focus) = dimensions_for(&data);

            // Switch visible views FIRST so GTK4 computes accurate minimum size for the target tab
            match data.mode {
                IslandMode::Tucked => {
                    ecard.set_size_request(-1, -1);
                    mstack.set_visible_child_name("tucked");
                }
                IslandMode::Compact => {
                    ecard.set_size_request(-1, -1);
                    cw.update(&data);
                    mstack.set_visible_child_name("compact");
                }
                IslandMode::Expanded => {
                    ecard.set_size_request(w - 10, h - 8);
                    mstack.set_visible_child_name("expanded");
                    for (btn, tab) in [
                        (&b_ctrl, ExpandedTab::Controls),
                        (&b_mus, ExpandedTab::Music),
                        (&b_tsk, ExpandedTab::Tasks),
                        (&b_kul, ExpandedTab::Kuliah),
                    ] {
                        if data.tab == tab {
                            btn.add_css_class("active");
                        } else {
                            btn.remove_css_class("active");
                        }
                    }

                    match data.tab {
                        ExpandedTab::Controls => {
                            cv.update(&data, &refresh_both);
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

            if *lg.borrow() != (w, h, focus) {
                *lg.borrow_mut() = (w, h, focus);
                win.set_default_size(w, h);
                win.queue_resize();
                let sw = data.screen_width;
                glib::idle_add_local_once(move || {
                    window_ops::i3_configure_window(w, h, focus, sw);
                });
            }
        });
        *sync_ui_holder.borrow_mut() = Some(sync);
    }

    // === HOVER ENTER / LEAVE CONTROLLER ===
    let motion = EventControllerMotion::new();
    {
        let st = state.clone();
        let sync = call_sync.clone();
        let clt = cancel_leave_timer.clone();
        motion.connect_enter(move |_, _, _| {
            clt();
            let mut changed = false;
            {
                let mut d = st.borrow_mut();
                d.is_hovered = true;
                if d.mode == IslandMode::Tucked {
                    d.mode = IslandMode::Compact;
                    changed = true;
                }
            }
            if changed {
                sync();
            }
        });
    }
    {
        let st = state.clone();
        let sync = call_sync.clone();
        let lt = leave_timer.clone();
        let clt = cancel_leave_timer.clone();
        let nticks = notif_ticks_left.clone();
        motion.connect_leave(move |_| {
            clt();
            let mode_now;
            let has_notif;
            let skip_close;
            {
                let mut d = st.borrow_mut();
                d.is_hovered = false;
                mode_now = d.mode;
                has_notif = d.active_notification.is_some();
                skip_close = d.is_lyrics_open || d.has_modal_open;
            }

            if mode_now == IslandMode::Expanded {
                if skip_close {
                    return;
                }
                let st2 = st.clone();
                let sync2 = sync.clone();
                let lt2 = lt.clone();
                let id = glib::timeout_add_local_once(Duration::from_millis(320), move || {
                    lt2.borrow_mut().take();
                    let should = {
                        let mut d = st2.borrow_mut();
                        if !d.is_hovered && d.mode == IslandMode::Expanded && !d.is_lyrics_open && !d.has_modal_open {
                            d.mode = IslandMode::Tucked;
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
                *lt.borrow_mut() = Some(id);
                return;
            }

            if mode_now == IslandMode::Compact && has_notif {
                // Resume short 1.8s countdown after hover leaves notification
                if *nticks.borrow() > 18 || *nticks.borrow() == 0 {
                    *nticks.borrow_mut() = 18;
                }
                return;
            }

            if mode_now == IslandMode::Compact {
                let st2 = st.clone();
                let sync2 = sync.clone();
                let lt2 = lt.clone();
                let id = glib::timeout_add_local_once(Duration::from_millis(420), move || {
                    lt2.borrow_mut().take();
                    let should = {
                        let mut d = st2.borrow_mut();
                        if !d.is_hovered
                            && d.mode == IslandMode::Compact
                            && d.active_notification.is_none()
                            && d.active_hardware.is_none()
                        {
                            d.mode = IslandMode::Tucked;
                            true
                        } else {
                            false
                        }
                    };
                    if should {
                        sync2();
                    }
                });
                *lt.borrow_mut() = Some(id);
            }
        });
    }
    window.add_controller(motion);

    // === KEYBOARD SHORTCUTS (Esc to collapse) ===
    let key_ctrl = EventControllerKey::new();
    {
        let st = state.clone();
        let col = collapse_fn.clone();
        key_ctrl.connect_key_pressed(move |_, key, _, _| {
            if key == gtk4::gdk::Key::Escape && st.borrow().mode == IslandMode::Expanded {
                col();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
    }
    window.add_controller(key_ctrl);

    // Prevent window destroy on close request (collapse instead)
    {
        let col = collapse_fn.clone();
        window.connect_close_request(move |_| {
            col();
            glib::Propagation::Stop
        });
    }

    // === START BACKGROUND SERVICES ===
    let (evt_tx, evt_rx) = mpsc::channel::<AppEvent>();
    notifications::start_notification_monitor(evt_tx.clone());
    hardware::start_hardware_monitor(evt_tx);
    storage::start_reminder_monitor();
    x11::start_x11_enforcer();

    // Initial data load
    trigger_light_refresh();
    trigger_heavy_refresh();

    // === EVENT + COUNTDOWN PUMP (100ms, ~0.0% CPU) ===
    {
        let st = state.clone();
        let sync = call_sync.clone();
        let cw = compact_widgets.clone();
        let nticks = notif_ticks_left.clone();
        let hwt = hw_timer.clone();
        let tr_h = trigger_heavy_refresh.clone();
        let lbusy = light_busy.clone();
        let hbusy = heavy_busy.clone();

        glib::timeout_add_local(Duration::from_millis(100), move || {
            let mut need_sync = false;

            // 1. Drain refresh results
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
                        mic,
                        brightness,
                        system,
                        bluetooth,
                        airplane,
                        usb,
                        printers,
                    } => {
                        *hbusy.borrow_mut() = false;
                        let mut d = st.borrow_mut();
                        d.volume = volume;
                        d.mic = mic;
                        d.brightness = brightness;
                        d.system = system;
                        d.bluetooth = bluetooth;
                        d.airplane_mode = airplane;
                        d.usb_drives = usb;
                        d.printers = printers;
                        need_sync = true;
                    }
                }
            }

            // 2. Drain D-Bus notification & hardware events
            while let Ok(evt) = evt_rx.try_recv() {
                match evt {
                    AppEvent::Notification(payload) => {
                        {
                            let mut d = st.borrow_mut();
                            d.notifications.retain(|n| n.id != payload.id);
                            d.notifications.insert(0, payload.clone());
                            d.notifications.truncate(20);
                            d.active_hardware = None;
                            d.active_notification = Some(payload);
                            if d.mode == IslandMode::Tucked {
                                d.mode = IslandMode::Compact;
                            }
                        }
                        *nticks.borrow_mut() = 60; // 6.0s
                        cw.notif_progress.set_fraction(1.0);
                        need_sync = true;
                    }
                    AppEvent::Hardware(hw) => {
                        if hw.kind == "printer" || hw.kind == "usb" || hw.kind == "audio" {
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
                        let sync2 = sync.clone();
                        let hwt2 = hwt.clone();
                        let id = glib::timeout_add_local_once(Duration::from_millis(2800), move || {
                            hwt2.borrow_mut().take();
                            {
                                let mut d = st2.borrow_mut();
                                d.active_hardware = None;
                                if !d.is_hovered && d.mode == IslandMode::Compact && d.active_notification.is_none() {
                                    d.mode = IslandMode::Tucked;
                                }
                            }
                            sync2();
                        });
                        *hwt.borrow_mut() = Some(id);
                        need_sync = true;
                    }
                }
            }

            // 3. Smooth notification countdown (pauses while hovered)
            let ticks_now = *nticks.borrow();
            if ticks_now > 0 {
                let hovered = st.borrow().is_hovered;
                if !hovered {
                    let next = ticks_now - 1;
                    *nticks.borrow_mut() = next;
                    cw.notif_progress.set_fraction((next as f64 / 60.0).clamp(0.0, 1.0));
                    if next == 0 {
                        let mut d = st.borrow_mut();
                        d.active_notification = None;
                        if d.mode == IslandMode::Compact && !d.is_hovered {
                            d.mode = IslandMode::Tucked;
                        }
                        need_sync = true;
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
    // When Music lyrics are open, poll every 1s so synced lyric highlighting tracks smoothly!
    // Otherwise 3s when visible, 9s when tucked
    {
        let st = state.clone();
        let tr_l = trigger_light_refresh.clone();
        let tick_counter = Rc::new(RefCell::new(0u32));
        glib::timeout_add_local(Duration::from_secs(1), move || {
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

    // Initial present & i3wm positioning
    window.present();
    call_sync();
    window_ops::i3_configure_window(180, 2, false, screen_w);
}
