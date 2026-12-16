use crate::ui::AppData;
use gtk4::prelude::*;
use gtk4::{Align, Box as GtkBox, Button, Label, Orientation, ScrolledWindow};
use std::rc::Rc;

pub struct ClipboardView {
    pub root: GtkBox,
    list_box: GtkBox,
    status_lbl: Label,
    count_lbl: Label,
    on_copy: Rc<dyn Fn(String)>,
    on_remove: Rc<dyn Fn(usize)>,
}

impl ClipboardView {
    pub fn new(
        on_copy: Rc<dyn Fn(String)>,
        on_remove: Rc<dyn Fn(usize)>,
        on_clear: Rc<dyn Fn()>,
    ) -> Self {
        let root = GtkBox::new(Orientation::Vertical, 6);
        root.set_vexpand(true);

        let hdr = GtkBox::new(Orientation::Horizontal, 6);
        let title = Label::new(Some("📋 RIWAYAT CLIPBOARD"));
        title.add_css_class("section-title");
        title.set_xalign(0.0);

        let count_lbl = Label::new(Some("0/15"));
        count_lbl.add_css_class("stat-chip");

        let spacer = GtkBox::new(Orientation::Horizontal, 0);
        spacer.set_hexpand(true);

        let clear_btn = Button::with_label("🗑 Bersihkan");
        clear_btn.add_css_class("pill-btn");
        clear_btn.add_css_class("danger");
        clear_btn.set_cursor_from_name(Some("pointer"));
        clear_btn.set_tooltip_text(Some("Hapus seluruh riwayat clipboard dari RAM"));

        hdr.append(&title);
        hdr.append(&count_lbl);
        hdr.append(&spacer);
        hdr.append(&clear_btn);
        root.append(&hdr);

        let status_lbl = Label::new(Some("Klik item untuk salin ulang (Ctrl+V) • tersimpan di RAM"));
        status_lbl.add_css_class("sub-label");
        status_lbl.set_xalign(0.0);
        root.append(&status_lbl);

        {
            let st_lbl = status_lbl.clone();
            clear_btn.connect_clicked(move |_| {
                on_clear();
                st_lbl.set_text("Riwayat clipboard dibersihkan");
            });
        }

        let scroll = ScrolledWindow::new();
        scroll.set_vexpand(true);
        scroll.set_min_content_height(0);
        scroll.set_propagate_natural_height(false);
        scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);

        let list_box = GtkBox::new(Orientation::Vertical, 4);
        scroll.set_child(Some(&list_box));
        root.append(&scroll);

        Self {
            root,
            list_box,
            status_lbl,
            count_lbl,
            on_copy,
            on_remove,
        }
    }

    pub fn reset_hint(&self) {
        self.status_lbl
            .set_text("Klik item untuk salin ulang (Ctrl+V) • tersimpan di RAM");
    }

    pub fn update(&self, data: &AppData) {
        let len = data.clipboard_history.len();
        self.count_lbl.set_text(&format!("{}/15", len));

        while let Some(c) = self.list_box.first_child() {
            self.list_box.remove(&c);
        }

        if data.clipboard_history.is_empty() {
            let empty = Label::new(Some("Belum ada teks disalin (tekan Ctrl+C di aplikasi mana saja)"));
            empty.add_css_class("sub-label");
            empty.set_halign(Align::Center);
            empty.set_margin_top(12);
            empty.set_margin_bottom(8);
            self.list_box.append(&empty);
            return;
        }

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
            let on_copy = self.on_copy.clone();
            let st_lbl = self.status_lbl.clone();
            copy_btn.connect_clicked(move |_| {
                on_copy(text_c.clone());
                st_lbl.set_text("✓ Disalin ke clipboard — tinggal Ctrl+V!");
            });

            let del_btn = Button::with_label("✕");
            del_btn.add_css_class("icon-btn");
            del_btn.add_css_class("danger");
            del_btn.set_cursor_from_name(Some("pointer"));
            del_btn.set_tooltip_text(Some("Hapus item ini"));
            let on_rem = self.on_remove.clone();
            del_btn.connect_clicked(move |_| on_rem(idx));

            row.append(&copy_btn);
            row.append(&del_btn);
            self.list_box.append(&row);
        }
    }
}
