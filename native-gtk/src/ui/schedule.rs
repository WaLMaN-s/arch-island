use crate::services::storage::{self, CollegeClass, DAYS};
use gtk4::prelude::*;
use gtk4::{Align, Box as GtkBox, Button, Entry, Label, Orientation, ScrolledWindow, Stack};
use std::cell::RefCell;
use std::rc::Rc;

pub struct ScheduleView {
    pub root: GtkBox,
}

impl ScheduleView {
    pub fn new(
        initial_day: Option<String>,
        set_modal_lock: Rc<dyn Fn(bool)>,
        on_height_change: Rc<dyn Fn(i32)>,
    ) -> Self {
        let root = GtkBox::new(Orientation::Vertical, 8);
        root.set_vexpand(true);

        let schedule = Rc::new(RefCell::new(storage::load_schedule()));
        let today = storage::today_indo_day().to_string();
        let selected_day = Rc::new(RefCell::new(
            initial_day
                .filter(|d| DAYS.iter().any(|x| x.eq_ignore_ascii_case(d)))
                .unwrap_or_else(|| today.clone()),
        ));

        let view_stack = Stack::new();
        view_stack.set_hhomogeneous(false);
        view_stack.set_vhomogeneous(false);
        view_stack.set_vexpand(true);
        root.append(&view_stack);

        // === PAGE 1: MAIN SCHEDULE LIST ===
        let main_page = GtkBox::new(Orientation::Vertical, 7);

        let top_bar = GtkBox::new(Orientation::Horizontal, 6);
        let today_badge = Label::new(Some(""));
        today_badge.add_css_class("time-chip");
        today_badge.set_halign(Align::Start);

        let spacer = GtkBox::new(Orientation::Horizontal, 0);
        spacer.set_hexpand(true);

        let add_btn = Button::with_label("+ Tambah");
        add_btn.add_css_class("pill-btn");
        add_btn.add_css_class("active");

        let test_btn = Button::with_label("🔔 Test Notif");
        test_btn.add_css_class("pill-btn");

        top_bar.append(&today_badge);
        top_bar.append(&spacer);
        top_bar.append(&add_btn);
        top_bar.append(&test_btn);
        main_page.append(&top_bar);

        // Day selector tabs
        let day_tabs = GtkBox::new(Orientation::Horizontal, 2);
        day_tabs.add_css_class("glass-tile");
        let mut day_buttons: Vec<(String, Button)> = Vec::new();
        for d in DAYS {
            let b = Button::with_label(d);
            b.add_css_class("day-btn");
            b.set_hexpand(true);
            day_tabs.append(&b);
            day_buttons.push((d.to_string(), b));
        }
        main_page.append(&day_tabs);

        let scroll = ScrolledWindow::new();
        scroll.set_vexpand(true);
        scroll.set_min_content_height(0);
        scroll.set_propagate_natural_height(false);
        scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
        let list_box = GtkBox::new(Orientation::Vertical, 6);
        scroll.set_child(Some(&list_box));
        main_page.append(&scroll);

        // === PAGE 2: ADD / EDIT FORM (Native Dark Day Pill Selector — zero white popup!) ===
        let form_page = GtkBox::new(Orientation::Vertical, 7);
        form_page.add_css_class("glass-tile");

        let form_hdr = GtkBox::new(Orientation::Horizontal, 6);
        let form_title_lbl = Label::new(Some("➕ Tambah Jadwal Baru"));
        form_title_lbl.add_css_class("notif-title");
        form_title_lbl.set_hexpand(true);
        form_title_lbl.set_xalign(0.0);
        let form_close = Button::with_label("✕");
        form_close.add_css_class("icon-btn");
        form_hdr.append(&form_title_lbl);
        form_hdr.append(&form_close);
        form_page.append(&form_hdr);

        let day_lbl = Label::new(Some("Pilih Hari:"));
        day_lbl.add_css_class("sub-label");
        day_lbl.set_xalign(0.0);
        form_page.append(&day_lbl);

        let form_day = Rc::new(RefCell::new(selected_day.borrow().clone()));
        let form_day_row = GtkBox::new(Orientation::Horizontal, 3);
        let mut form_day_btns: Vec<(String, Button)> = Vec::new();
        for d in DAYS {
            let b = Button::with_label(&d[..3]);
            b.add_css_class("day-btn");
            b.set_hexpand(true);
            form_day_row.append(&b);
            form_day_btns.push((d.to_string(), b));
        }
        form_page.append(&form_day_row);
        let form_day_btns = Rc::new(form_day_btns);

        let sync_form_day_btns = {
            let fd = form_day.clone();
            let btns = form_day_btns.clone();
            Rc::new(move || {
                let cur = fd.borrow().clone();
                for (name, b) in btns.iter() {
                    if *name == cur {
                        b.add_css_class("active");
                    } else {
                        b.remove_css_class("active");
                    }
                }
            })
        };

        for (name, b) in form_day_btns.iter() {
            let n = name.clone();
            let fd = form_day.clone();
            let sync = sync_form_day_btns.clone();
            b.connect_clicked(move |_| {
                *fd.borrow_mut() = n.clone();
                sync();
            });
        }

        let entry_title = Entry::new();
        entry_title.set_placeholder_text(Some("Nama Mata Kuliah (wajib)"));
        form_page.append(&entry_title);

        let row_time_room = GtkBox::new(Orientation::Horizontal, 6);
        let entry_time = Entry::new();
        entry_time.set_placeholder_text(Some("Jam (08:30 - 10:30)"));
        entry_time.set_hexpand(true);
        let entry_room = Entry::new();
        entry_room.set_placeholder_text(Some("Ruang / link"));
        entry_room.set_hexpand(true);
        row_time_room.append(&entry_time);
        row_time_room.append(&entry_room);
        form_page.append(&row_time_room);

        let row_jam_dosen = GtkBox::new(Orientation::Horizontal, 6);
        let entry_jamke = Entry::new();
        entry_jamke.set_placeholder_text(Some("Jam Ke (1\\2)"));
        entry_jamke.set_hexpand(true);
        let entry_lecturer = Entry::new();
        entry_lecturer.set_placeholder_text(Some("Dosen Pengampu"));
        entry_lecturer.set_hexpand(true);
        row_jam_dosen.append(&entry_jamke);
        row_jam_dosen.append(&entry_lecturer);
        form_page.append(&row_jam_dosen);

        let form_footer = GtkBox::new(Orientation::Horizontal, 6);
        let f_spacer = GtkBox::new(Orientation::Horizontal, 0);
        f_spacer.set_hexpand(true);
        let cancel_btn = Button::with_label("Batal");
        cancel_btn.add_css_class("pill-btn");
        let save_btn = Button::with_label("✓ Simpan");
        save_btn.add_css_class("pill-btn");
        save_btn.add_css_class("primary");
        form_footer.append(&f_spacer);
        form_footer.append(&cancel_btn);
        form_footer.append(&save_btn);
        form_page.append(&form_footer);

        view_stack.add_named(&main_page, Some("list"));
        view_stack.add_named(&form_page, Some("form"));
        view_stack.set_visible_child_name("list");

        let editing_id: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));

        let open_form_fn = {
            let st = view_stack.clone();
            let eid = editing_id.clone();
            let fd = form_day.clone();
            let sd = selected_day.clone();
            let sync = sync_form_day_btns.clone();
            let ft = form_title_lbl.clone();
            let et = entry_title.clone();
            let etm = entry_time.clone();
            let er = entry_room.clone();
            let ej = entry_jamke.clone();
            let el = entry_lecturer.clone();
            let lock = set_modal_lock.clone();
            let on_h = on_height_change.clone();
            Rc::new(move |cls: Option<CollegeClass>| {
                if let Some(c) = cls {
                    *eid.borrow_mut() = Some(c.id);
                    *fd.borrow_mut() = c.day;
                    ft.set_text("✏️ Ubah Jadwal Kuliah");
                    et.set_text(&c.title);
                    etm.set_text(&c.time);
                    er.set_text(&c.room);
                    ej.set_text(&c.jam_ke);
                    el.set_text(&c.lecturer);
                } else {
                    *eid.borrow_mut() = None;
                    *fd.borrow_mut() = sd.borrow().clone();
                    ft.set_text("➕ Tambah Jadwal Baru");
                    et.set_text("");
                    etm.set_text("");
                    er.set_text("");
                    ej.set_text("");
                    el.set_text("");
                }
                sync();
                lock(true);
                st.set_visible_child_name("form");
                on_h(324);
            })
        };

        let render_fn: Rc<RefCell<Option<Rc<dyn Fn()>>>> = Rc::new(RefCell::new(None));

        let close_form_fn = {
            let st = view_stack.clone();
            let lock = set_modal_lock.clone();
            let rf = render_fn.clone();
            Rc::new(move || {
                lock(false);
                st.set_visible_child_name("list");
                if let Some(ref f) = *rf.borrow() {
                    f();
                }
            })
        };

        let cf1 = close_form_fn.clone();
        form_close.connect_clicked(move |_| cf1());
        let cf2 = close_form_fn.clone();
        cancel_btn.connect_clicked(move |_| cf2());

        let of_add = open_form_fn.clone();
        add_btn.connect_clicked(move |_| of_add(None));

        // Render list function
        let day_buttons = Rc::new(day_buttons);
        {
            let sched_r = schedule.clone();
            let sday_r = selected_day.clone();
            let today_r = today.clone();
            let tbadge_r = today_badge.clone();
            let dbtns_r = day_buttons.clone();
            let list_r = list_box.clone();
            let of_r = open_form_fn.clone();
            let self_ref = render_fn.clone();
            let on_h = on_height_change.clone();
            let st_v = view_stack.clone();

            let f: Rc<dyn Fn()> = Rc::new(move || {
                while let Some(child) = list_r.first_child() {
                    list_r.remove(&child);
                }
                let items = sched_r.borrow().clone();
                let cur_day = sday_r.borrow().clone();

                let today_cnt = items.iter().filter(|c| c.day == today_r).count();
                tbadge_r.set_text(&format!("📅 Hari ini: {} ({})", today_r, today_cnt));

                for (name, b) in dbtns_r.iter() {
                    if *name == cur_day {
                        b.add_css_class("active");
                    } else {
                        b.remove_css_class("active");
                    }
                }

                let day_items: Vec<CollegeClass> = items.into_iter().filter(|c| c.day == cur_day).collect();

                // Compute dynamic height matching exact number of classes on this day!
                if st_v.visible_child_name().as_deref() != Some("form") {
                    let mut target_h: i32 = 68 + 35 + 41; // card chrome + top bar + day tabs
                    if day_items.is_empty() {
                        target_h += 72;
                    } else {
                        for cls in &day_items {
                            let extra_wrap = if cls.title.chars().count() > 28 { 16 } else { 0 };
                            target_h += 60 + extra_wrap + 6;
                        }
                        target_h += 34; // Reset button + bottom breathing room
                    }
                    on_h(target_h.clamp(210, 412));
                }

                if day_items.is_empty() {
                    let empty_box = GtkBox::new(Orientation::Vertical, 8);
                    empty_box.set_margin_top(10);
                    empty_box.set_margin_bottom(6);
                    empty_box.set_halign(Align::Center);
                    let lbl = Label::new(Some(&format!("Tidak ada jadwal kuliah hari {}! 🎉", cur_day)));
                    lbl.add_css_class("sub-label");
                    let btn = Button::with_label(&format!("+ Tambah Jadwal untuk {}", cur_day));
                    btn.add_css_class("pill-btn");
                    btn.add_css_class("active");
                    let of_e = of_r.clone();
                    btn.connect_clicked(move |_| of_e(None));
                    empty_box.append(&lbl);
                    empty_box.append(&btn);
                    list_r.append(&empty_box);
                    return;
                }

                for cls in day_items {
                    let card = GtkBox::new(Orientation::Vertical, 4);
                    card.add_css_class("class-card");

                    let top_r = GtkBox::new(Orientation::Horizontal, 6);
                    let t_lbl = Label::new(Some(&cls.title));
                    t_lbl.add_css_class("notif-title");
                    t_lbl.set_hexpand(true);
                    t_lbl.set_xalign(0.0);
                    t_lbl.set_wrap(true);

                    let time_chip = Label::new(Some(&format!("🕒 {}", cls.time)));
                    time_chip.add_css_class("time-chip");

                    let edit_b = Button::with_label("✎");
                    edit_b.add_css_class("icon-btn");
                    let cls_e = cls.clone();
                    let of_e = of_r.clone();
                    edit_b.connect_clicked(move |_| of_e(Some(cls_e.clone())));

                    let del_b = Button::with_label("🗑");
                    del_b.add_css_class("icon-btn");
                    del_b.add_css_class("danger");
                    let id_d = cls.id.clone();
                    let sc_d = sched_r.clone();
                    let rf_d = self_ref.clone();
                    del_b.connect_clicked(move |_| {
                        {
                            let mut list = sc_d.borrow_mut();
                            list.retain(|x| x.id != id_d);
                            storage::save_schedule(&list);
                        }
                        if let Some(ref rf) = *rf_d.borrow() {
                            rf();
                        }
                    });

                    top_r.append(&t_lbl);
                    top_r.append(&time_chip);
                    top_r.append(&edit_b);
                    top_r.append(&del_b);

                    let meta_r = GtkBox::new(Orientation::Horizontal, 6);
                    let room_lbl = Label::new(Some(&format!("📍 {}", cls.room)));
                    room_lbl.add_css_class("room-chip");
                    let lec_lbl = Label::new(Some(&format!("👤 {}", cls.lecturer)));
                    lec_lbl.add_css_class("sub-label");
                    lec_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                    meta_r.append(&room_lbl);
                    meta_r.append(&lec_lbl);
                    if !cls.jam_ke.is_empty() && cls.jam_ke != "-" {
                        let jk = Label::new(Some(&format!("Jam: {}", cls.jam_ke)));
                        jk.add_css_class("sub-label");
                        meta_r.append(&jk);
                    }

                    card.append(&top_r);
                    card.append(&meta_r);
                    list_r.append(&card);
                }

                let reset_b = Button::with_label("↺ Reset ke Jadwal Default");
                reset_b.add_css_class("day-btn");
                reset_b.set_halign(Align::Center);
                let sc_res = sched_r.clone();
                let rf_res = self_ref.clone();
                reset_b.connect_clicked(move |_| {
                    {
                        let mut list = sc_res.borrow_mut();
                        *list = storage::default_schedule();
                        storage::save_schedule(&list);
                    }
                    if let Some(ref rf) = *rf_res.borrow() {
                        rf();
                    }
                });
                list_r.append(&reset_b);
            });
            *render_fn.borrow_mut() = Some(f);
        }

        // Wire day tabs
        for (name, b) in day_buttons.iter() {
            let n = name.clone();
            let sd = selected_day.clone();
            let rf = render_fn.clone();
            b.connect_clicked(move |_| {
                *sd.borrow_mut() = n.clone();
                if let Some(ref f) = *rf.borrow() {
                    f();
                }
            });
        }

        // Wire save button
        {
            let sc = schedule.clone();
            let eid = editing_id.clone();
            let fd = form_day.clone();
            let sd = selected_day.clone();
            let et = entry_title.clone();
            let etm = entry_time.clone();
            let er = entry_room.clone();
            let ej = entry_jamke.clone();
            let el = entry_lecturer.clone();
            let cf = close_form_fn.clone();
            let rf = render_fn.clone();
            save_btn.connect_clicked(move |_| {
                let title = et.text().trim().to_string();
                if title.is_empty() {
                    return;
                }
                let day = fd.borrow().clone();
                let time = {
                    let v = etm.text().trim().to_string();
                    if v.is_empty() { "08:00 - 10:00".into() } else { v }
                };
                let room = {
                    let v = er.text().trim().to_string();
                    if v.is_empty() { "-".into() } else { v }
                };
                let jam_ke = {
                    let v = ej.text().trim().to_string();
                    if v.is_empty() { "-".into() } else { v }
                };
                let lecturer = {
                    let v = el.text().trim().to_string();
                    if v.is_empty() { "-".into() } else { v }
                };

                {
                    let mut list = sc.borrow_mut();
                    if let Some(ref id_edit) = *eid.borrow() {
                        if let Some(item) = list.iter_mut().find(|x| &x.id == id_edit) {
                            item.day = day.clone();
                            item.title = title;
                            item.time = time;
                            item.room = room;
                            item.jam_ke = jam_ke;
                            item.lecturer = lecturer;
                        }
                    } else {
                        list.push(CollegeClass {
                            id: format!("cls-{}", storage::now_millis()),
                            day: day.clone(),
                            title,
                            time,
                            jam_ke,
                            room,
                            lecturer,
                        });
                    }
                    storage::save_schedule(&list);
                }
                *sd.borrow_mut() = day;
                cf();
                if let Some(ref f) = *rf.borrow() {
                    f();
                }
            });
        }

        // Test notification button
        {
            let sc = schedule.clone();
            let tb = test_btn.clone();
            test_btn.connect_clicked(move |_| {
                storage::send_tomorrow_schedule_test_notification(&sc.borrow());
                tb.set_label("✓ Terkirim!");
                tb.add_css_class("success");
                let tb2 = tb.clone();
                gtk4::glib::timeout_add_local_once(std::time::Duration::from_secs(3), move || {
                    tb2.set_label("🔔 Test Notif");
                    tb2.remove_css_class("success");
                });
            });
        }

        if let Some(ref f) = *render_fn.borrow() {
            f();
        }
        Self { root }
    }
}
