use crate::services::storage::{self, TodoItem};
use gtk4::prelude::*;
use gtk4::{Align, Box as GtkBox, Button, Entry, EventControllerFocus, Label, Orientation, ScrolledWindow};
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq)]
enum FilterMode {
    All,
    Active,
    Done,
}

pub struct TasksView {
    pub root: GtkBox,
}

impl TasksView {
    pub fn new(set_modal_lock: Rc<dyn Fn(bool)>, on_height_change: Rc<dyn Fn(i32)>) -> Self {
        let root = GtkBox::new(Orientation::Vertical, 8);
        root.set_vexpand(true);

        let todos = Rc::new(RefCell::new(storage::load_todos()));
        let filter = Rc::new(RefCell::new(FilterMode::All));

        // Reminder banner
        let reminder_box = GtkBox::new(Orientation::Horizontal, 6);
        reminder_box.add_css_class("glass-tile");
        reminder_box.add_css_class("active-amber");
        let reminder_lbl = Label::new(Some(""));
        reminder_lbl.set_xalign(0.0);
        reminder_box.append(&reminder_lbl);
        root.append(&reminder_box);

        // Input row
        let input_row = GtkBox::new(Orientation::Horizontal, 6);
        let entry = Entry::new();
        entry.set_placeholder_text(Some("Ketik tugas baru lalu tekan Enter..."));
        entry.set_hexpand(true);

        let focus_ctrl = EventControllerFocus::new();
        let lock_in = set_modal_lock.clone();
        focus_ctrl.connect_enter(move |_| lock_in(true));
        let lock_out = set_modal_lock.clone();
        focus_ctrl.connect_leave(move |_| lock_out(false));
        entry.add_controller(focus_ctrl);

        let add_btn = Button::with_label("+");
        add_btn.add_css_class("pill-btn");
        add_btn.add_css_class("primary");

        input_row.append(&entry);
        input_row.append(&add_btn);
        root.append(&input_row);

        // Filter row
        let filter_row = GtkBox::new(Orientation::Horizontal, 4);
        let btn_all = Button::with_label("Semua (0)");
        btn_all.add_css_class("day-btn");
        btn_all.add_css_class("active");
        let btn_active = Button::with_label("Aktif (0)");
        btn_active.add_css_class("day-btn");
        let btn_done = Button::with_label("Selesai (0)");
        btn_done.add_css_class("day-btn");

        let spacer = GtkBox::new(Orientation::Horizontal, 0);
        spacer.set_hexpand(true);

        let clear_btn = Button::with_label("Hapus Selesai");
        clear_btn.add_css_class("icon-btn");
        clear_btn.add_css_class("danger");

        filter_row.append(&btn_all);
        filter_row.append(&btn_active);
        filter_row.append(&btn_done);
        filter_row.append(&spacer);
        filter_row.append(&clear_btn);
        root.append(&filter_row);

        // Scrollable list
        let scroll = ScrolledWindow::new();
        scroll.set_vexpand(true);
        scroll.set_min_content_height(0);
        scroll.set_propagate_natural_height(false);
        scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);

        let list_box = GtkBox::new(Orientation::Vertical, 6);
        scroll.set_child(Some(&list_box));
        root.append(&scroll);

        // Render helper
        let render_fn: Rc<RefCell<Option<Rc<dyn Fn()>>>> = Rc::new(RefCell::new(None));
        {
            let todos_r = todos.clone();
            let filter_r = filter.clone();
            let list_r = list_box.clone();
            let rem_box_r = reminder_box.clone();
            let rem_lbl_r = reminder_lbl.clone();
            let b_all = btn_all.clone();
            let b_act = btn_active.clone();
            let b_don = btn_done.clone();
            let b_clr = clear_btn.clone();
            let self_ref = render_fn.clone();
            let on_h = on_height_change.clone();

            let f: Rc<dyn Fn()> = Rc::new(move || {
                while let Some(child) = list_r.first_child() {
                    list_r.remove(&child);
                }
                let items = todos_r.borrow().clone();
                let cur_filter = *filter_r.borrow();
                let active_count = items.iter().filter(|t| !t.completed).count();
                let done_count = items.len().saturating_sub(active_count);

                b_all.set_label(&format!("Semua ({})", items.len()));
                b_act.set_label(&format!("Aktif ({})", active_count));
                b_don.set_label(&format!("Selesai ({})", done_count));
                b_clr.set_visible(done_count > 0);

                for (btn, mode) in [(&b_all, FilterMode::All), (&b_act, FilterMode::Active), (&b_don, FilterMode::Done)] {
                    if cur_filter == mode {
                        btn.add_css_class("active");
                    } else {
                        btn.remove_css_class("active");
                    }
                }

                if active_count > 0 {
                    rem_lbl_r.set_text(&format!("⚠ Pengingat: Ada {} tugas yang belum selesai!", active_count));
                    rem_box_r.set_visible(true);
                } else {
                    rem_box_r.set_visible(false);
                }

                let filtered: Vec<TodoItem> = items
                    .into_iter()
                    .filter(|t| match cur_filter {
                        FilterMode::All => true,
                        FilterMode::Active => !t.completed,
                        FilterMode::Done => t.completed,
                    })
                    .collect();

                // Compute tight auto-fit height (no wasted empty space at bottom!)
                let mut target_h: i32 = 68 + 38 + 34; // card chrome + input row + filter row
                if active_count > 0 {
                    target_h += 42; // reminder banner
                }
                if filtered.is_empty() {
                    target_h += 44;
                } else {
                    for it in &filtered {
                        let extra_wrap = if it.text.chars().count() > 36 { 16 } else { 0 };
                        target_h += if it.completed { 38 } else { 52 } + extra_wrap + 6;
                    }
                    target_h += 6;
                }
                on_h(target_h.clamp(182, 396));

                if filtered.is_empty() {
                    let empty = Label::new(Some(match cur_filter {
                        FilterMode::Done => "Belum ada tugas yang selesai",
                        FilterMode::Active => "Semua tugas sudah beres! 🎉",
                        FilterMode::All => "Belum ada tugas. Tulis sesuatu di atas!",
                    }));
                    empty.add_css_class("sub-label");
                    empty.set_margin_top(10);
                    empty.set_margin_bottom(6);
                    list_r.append(&empty);
                    return;
                }

                for item in filtered {
                    let row = GtkBox::new(Orientation::Horizontal, 8);
                    row.add_css_class("soft-row");
                    row.set_valign(Align::Center);

                    let check_btn = Button::with_label(if item.completed { "✓" } else { " " });
                    check_btn.add_css_class("icon-btn");
                    if item.completed {
                        check_btn.add_css_class("success");
                    }
                    let id_t = item.id.clone();
                    let todos_t = todos_r.clone();
                    let rf_t = self_ref.clone();
                    check_btn.connect_clicked(move |_| {
                        {
                            let mut list = todos_t.borrow_mut();
                            if let Some(found) = list.iter_mut().find(|x| x.id == id_t) {
                                found.completed = !found.completed;
                            }
                            storage::save_todos(&list);
                        }
                        if let Some(ref rf) = *rf_t.borrow() {
                            rf();
                        }
                    });

                    let col = GtkBox::new(Orientation::Vertical, 2);
                    col.set_hexpand(true);

                    let text_lbl = Label::new(None);
                    text_lbl.set_xalign(0.0);
                    text_lbl.set_wrap(true);
                    if item.completed {
                        text_lbl.set_markup(&format!("<s>{}</s>", gtk4::glib::markup_escape_text(&item.text)));
                        text_lbl.add_css_class("todo-done");
                    } else {
                        text_lbl.set_text(&item.text);
                    }
                    col.append(&text_lbl);

                    if !item.completed {
                        let badge = Label::new(Some("• Belum Selesai"));
                        badge.add_css_class("todo-pending-badge");
                        badge.set_halign(Align::Start);
                        col.append(&badge);
                    }

                    let del_btn = Button::with_label("🗑");
                    del_btn.add_css_class("icon-btn");
                    del_btn.add_css_class("danger");
                    let id_d = item.id.clone();
                    let todos_d = todos_r.clone();
                    let rf_d = self_ref.clone();
                    del_btn.connect_clicked(move |_| {
                        {
                            let mut list = todos_d.borrow_mut();
                            list.retain(|x| x.id != id_d);
                            storage::save_todos(&list);
                        }
                        if let Some(ref rf) = *rf_d.borrow() {
                            rf();
                        }
                    });

                    row.append(&check_btn);
                    row.append(&col);
                    row.append(&del_btn);
                    list_r.append(&row);
                }
            });
            *render_fn.borrow_mut() = Some(f);
        }

        let trigger_render = {
            let rf = render_fn.clone();
            move || {
                if let Some(ref f) = *rf.borrow() {
                    f();
                }
            }
        };

        // Add todo handler
        let do_add = {
            let e = entry.clone();
            let t = todos.clone();
            let rf = render_fn.clone();
            Rc::new(move || {
                let txt = e.text().trim().to_string();
                if txt.is_empty() {
                    return;
                }
                let now = storage::now_millis();
                {
                    let mut list = t.borrow_mut();
                    list.insert(
                        0,
                        TodoItem {
                            id: format!("todo-{}", now),
                            text: txt,
                            completed: false,
                            created_at: now,
                        },
                    );
                    storage::save_todos(&list);
                }
                e.set_text("");
                if let Some(ref f) = *rf.borrow() {
                    f();
                }
            })
        };

        let do_add_btn = do_add.clone();
        add_btn.connect_clicked(move |_| do_add_btn());
        let do_add_ent = do_add.clone();
        entry.connect_activate(move |_| do_add_ent());

        for (btn, mode) in [(&btn_all, FilterMode::All), (&btn_active, FilterMode::Active), (&btn_done, FilterMode::Done)] {
            let fl = filter.clone();
            let rf = render_fn.clone();
            btn.connect_clicked(move |_| {
                *fl.borrow_mut() = mode;
                if let Some(ref f) = *rf.borrow() {
                    f();
                }
            });
        }

        let todos_clr = todos.clone();
        let rf_clr = render_fn.clone();
        clear_btn.connect_clicked(move |_| {
            {
                let mut list = todos_clr.borrow_mut();
                list.retain(|x| !x.completed);
                storage::save_todos(&list);
            }
            if let Some(ref f) = *rf_clr.borrow() {
                f();
            }
        });

        trigger_render();
        Self { root }
    }
}
