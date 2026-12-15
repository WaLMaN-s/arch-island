use crate::services::{
    lyrics::{self, LyricsResult},
    mpris, window_ops,
};
use crate::ui::AppData;
use gtk4::prelude::*;
use gtk4::{Align, Box as GtkBox, Button, Label, Orientation, Scale, ScrolledWindow, Stack};
use std::cell::RefCell;
use std::rc::Rc;

pub struct MusicView {
    pub root: GtkBox,
    stack: Stack,
    title_lbl: Label,
    artist_lbl: Label,
    player_lbl: Label,
    play_btn: Button,
    seek_scale: Scale,
    time_cur_lbl: Label,
    time_tot_lbl: Label,
    lyrics_box: GtkBox,
    lyrics_status: Label,
    updating_seek: Rc<RefCell<bool>>,
    last_track_key: Rc<RefCell<String>>,
    current_lyrics: Rc<RefCell<Option<LyricsResult>>>,
    lyric_labels: Rc<RefCell<Vec<Label>>>,
    current_player: Rc<RefCell<Option<String>>>,
    current_duration: Rc<RefCell<f64>>,
}

fn fmt_time(sec: f64) -> String {
    if !sec.is_finite() || sec < 0.0 {
        return "0:00".into();
    }
    let total = sec as u64;
    format!("{}:{:02}", total / 60, total % 60)
}

impl MusicView {
    pub fn new(
        on_lyrics_toggle: Rc<dyn Fn(bool)>,
        on_collapse: Rc<dyn Fn()>,
        on_refresh: Rc<dyn Fn()>,
    ) -> Self {
        let root = GtkBox::new(Orientation::Vertical, 0);
        root.set_vexpand(true);

        let stack = Stack::new();
        stack.set_vexpand(true);
        root.append(&stack);

        let updating_seek = Rc::new(RefCell::new(false));
        let last_track_key = Rc::new(RefCell::new(String::new()));
        let current_lyrics: Rc<RefCell<Option<LyricsResult>>> = Rc::new(RefCell::new(None));
        let lyric_labels: Rc<RefCell<Vec<Label>>> = Rc::new(RefCell::new(Vec::new()));
        let current_player: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
        let current_duration: Rc<RefCell<f64>> = Rc::new(RefCell::new(0.0));

        // === PAGE 1: PLAYER ===
        let player_page = GtkBox::new(Orientation::Vertical, 10);
        player_page.set_valign(Align::Center);
        player_page.set_vexpand(true);

        let info_card = GtkBox::new(Orientation::Horizontal, 10);
        info_card.add_css_class("glass-tile");

        let disc_badge = Label::new(Some("♫"));
        disc_badge.add_css_class("notif-badge");
        disc_badge.add_css_class("music");

        let text_col = GtkBox::new(Orientation::Vertical, 2);
        text_col.set_hexpand(true);
        let title_lbl = Label::new(Some("Tidak ada musik diputar"));
        title_lbl.add_css_class("notif-title");
        title_lbl.set_xalign(0.0);
        title_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);

        let artist_lbl = Label::new(Some("Putar Spotify, YouTube, atau player lain"));
        artist_lbl.add_css_class("sub-label");
        artist_lbl.set_xalign(0.0);
        artist_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);

        let player_lbl = Label::new(Some("MPRIS"));
        player_lbl.add_css_class("time-chip");
        player_lbl.set_halign(Align::Start);

        text_col.append(&title_lbl);
        text_col.append(&artist_lbl);
        text_col.append(&player_lbl);

        info_card.append(&disc_badge);
        info_card.append(&text_col);
        player_page.append(&info_card);

        // Seek bar
        let seek_row = GtkBox::new(Orientation::Horizontal, 6);
        let time_cur_lbl = Label::new(Some("0:00"));
        time_cur_lbl.add_css_class("sub-label");
        let seek_scale = Scale::with_range(Orientation::Horizontal, 0.0, 100.0, 1.0);
        seek_scale.set_draw_value(false);
        seek_scale.set_hexpand(true);
        let time_tot_lbl = Label::new(Some("0:00"));
        time_tot_lbl.add_css_class("sub-label");
        seek_row.append(&time_cur_lbl);
        seek_row.append(&seek_scale);
        seek_row.append(&time_tot_lbl);
        player_page.append(&seek_row);

        // Controls row
        let ctrl_row = GtkBox::new(Orientation::Horizontal, 8);
        ctrl_row.set_halign(Align::Center);

        let prev_btn = Button::with_label("⏮");
        prev_btn.add_css_class("pill-btn");
        let play_btn = Button::with_label("▶");
        play_btn.add_css_class("pill-btn");
        play_btn.add_css_class("primary");
        let next_btn = Button::with_label("⏭");
        next_btn.add_css_class("pill-btn");

        let lyrics_btn = Button::with_label("🎤 Lirik");
        lyrics_btn.add_css_class("pill-btn");
        lyrics_btn.add_css_class("active");

        let open_player_btn = Button::with_label("↗ Buka");
        open_player_btn.add_css_class("pill-btn");

        ctrl_row.append(&prev_btn);
        ctrl_row.append(&play_btn);
        ctrl_row.append(&next_btn);
        ctrl_row.append(&lyrics_btn);
        ctrl_row.append(&open_player_btn);
        player_page.append(&ctrl_row);

        // === PAGE 2: SYNCED LYRICS ===
        let lyrics_page = GtkBox::new(Orientation::Vertical, 6);
        let lyr_hdr = GtkBox::new(Orientation::Horizontal, 6);
        let back_btn = Button::with_label("← Player");
        back_btn.add_css_class("pill-btn");
        let lyrics_status = Label::new(Some("🎤 Synced Lyrics"));
        lyrics_status.add_css_class("notif-title");
        lyrics_status.set_hexpand(true);
        lyrics_status.set_xalign(0.0);
        lyr_hdr.append(&back_btn);
        lyr_hdr.append(&lyrics_status);
        lyrics_page.append(&lyr_hdr);

        let lyr_scroll = ScrolledWindow::new();
        lyr_scroll.set_vexpand(true);
        lyr_scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
        let lyrics_box = GtkBox::new(Orientation::Vertical, 4);
        lyr_scroll.set_child(Some(&lyrics_box));
        lyrics_page.append(&lyr_scroll);

        stack.add_named(&player_page, Some("player"));
        stack.add_named(&lyrics_page, Some("lyrics"));
        stack.set_visible_child_name("player");

        // Wire controls
        {
            let r = on_refresh.clone();
            play_btn.connect_clicked(move |_| {
                std::thread::spawn(|| {
                    let _ = mpris::play_pause();
                });
                let r2 = r.clone();
                gtk4::glib::timeout_add_local_once(std::time::Duration::from_millis(180), move || r2());
            });
        }
        {
            let r = on_refresh.clone();
            next_btn.connect_clicked(move |_| {
                std::thread::spawn(|| {
                    let _ = mpris::next();
                });
                let r2 = r.clone();
                gtk4::glib::timeout_add_local_once(std::time::Duration::from_millis(250), move || r2());
            });
        }
        {
            let r = on_refresh.clone();
            prev_btn.connect_clicked(move |_| {
                std::thread::spawn(|| {
                    let _ = mpris::previous();
                });
                let r2 = r.clone();
                gtk4::glib::timeout_add_local_once(std::time::Duration::from_millis(250), move || r2());
            });
        }
        {
            let guard = updating_seek.clone();
            let dur = current_duration.clone();
            seek_scale.connect_value_changed(move |sc| {
                if *guard.borrow() {
                    return;
                }
                let d = *dur.borrow();
                if d > 0.0 {
                    let target = (sc.value() / 100.0) * d;
                    std::thread::spawn(move || {
                        let _ = mpris::seek(target);
                    });
                }
            });
        }
        {
            let st = stack.clone();
            let cb = on_lyrics_toggle.clone();
            lyrics_btn.connect_clicked(move |_| {
                st.set_visible_child_name("lyrics");
                cb(true);
            });
        }
        {
            let st = stack.clone();
            let cb = on_lyrics_toggle.clone();
            back_btn.connect_clicked(move |_| {
                st.set_visible_child_name("player");
                cb(false);
            });
        }
        {
            let cp = current_player.clone();
            let col = on_collapse.clone();
            open_player_btn.connect_clicked(move |_| {
                let p = cp.borrow().clone();
                col();
                window_ops::open_media_player(p);
            });
        }

        Self {
            root,
            stack,
            title_lbl,
            artist_lbl,
            player_lbl,
            play_btn,
            seek_scale,
            time_cur_lbl,
            time_tot_lbl,
            lyrics_box,
            lyrics_status,
            updating_seek,
            last_track_key,
            current_lyrics,
            lyric_labels,
            current_player,
            current_duration,
        }
    }

    pub fn close_lyrics(&self) {
        self.stack.set_visible_child_name("player");
    }

    pub fn update(&self, data: &AppData) {
        let Some(ref m) = data.media else {
            self.title_lbl.set_text("Tidak ada musik diputar");
            self.artist_lbl.set_text("Putar Spotify, YouTube, atau player lain");
            self.player_lbl.set_text("MPRIS");
            self.play_btn.set_label("▶");
            return;
        };

        *self.current_player.borrow_mut() = Some(m.player.clone());
        *self.current_duration.borrow_mut() = m.duration_sec;

        self.title_lbl.set_text(&m.title);
        self.artist_lbl.set_text(&m.artist);
        self.player_lbl.set_text(&m.player);
        self.play_btn.set_label(if m.status == "Playing" { "⏸" } else { "▶" });

        self.time_cur_lbl.set_text(&fmt_time(m.position_sec));
        self.time_tot_lbl.set_text(&fmt_time(m.duration_sec));
        *self.updating_seek.borrow_mut() = true;
        if m.duration_sec > 0.0 {
            self.seek_scale
                .set_value(((m.position_sec / m.duration_sec) * 100.0).clamp(0.0, 100.0));
        } else {
            self.seek_scale.set_value(0.0);
        }
        *self.updating_seek.borrow_mut() = false;

        // Fetch lyrics once per unique track
        let track_key = format!("{}-{}", m.title, m.artist);
        if *self.last_track_key.borrow() != track_key && !m.title.is_empty() {
            *self.last_track_key.borrow_mut() = track_key;
            self.lyrics_status.set_text("Mencari lirik...");
            while let Some(c) = self.lyrics_box.first_child() {
                self.lyrics_box.remove(&c);
            }
            self.lyric_labels.borrow_mut().clear();
            *self.current_lyrics.borrow_mut() = None;

            let title = m.title.clone();
            let artist = m.artist.clone();
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let _ = tx.send(lyrics::fetch_lyrics(&title, &artist));
            });

            let lbox = self.lyrics_box.clone();
            let lstat = self.lyrics_status.clone();
            let clyr = self.current_lyrics.clone();
            let llbls = self.lyric_labels.clone();
            gtk4::glib::timeout_add_local(std::time::Duration::from_millis(120), move || {
                if let Ok(res_opt) = rx.try_recv() {
                    while let Some(c) = lbox.first_child() {
                        lbox.remove(&c);
                    }
                    llbls.borrow_mut().clear();
                    if let Some(res) = res_opt {
                        if !res.synced.is_empty() {
                            lstat.set_text("🎤 Synced Lyrics");
                            for line in &res.synced {
                                let lbl = Label::new(Some(&line.text));
                                lbl.add_css_class("lyric-line");
                                lbl.set_wrap(true);
                                lbl.set_xalign(0.0);
                                lbox.append(&lbl);
                                llbls.borrow_mut().push(lbl);
                            }
                        } else if let Some(ref plain) = res.plain {
                            lstat.set_text("📝 Plain Lyrics");
                            let lbl = Label::new(Some(plain));
                            lbl.add_css_class("lyric-line");
                            lbl.set_wrap(true);
                            lbl.set_xalign(0.0);
                            lbox.append(&lbl);
                        }
                        *clyr.borrow_mut() = Some(res);
                    } else {
                        lstat.set_text("Lirik tidak ditemukan");
                    }
                    return gtk4::glib::ControlFlow::Break;
                }
                gtk4::glib::ControlFlow::Continue
            });
        }

        // Highlight active synced lyric line
        if let Some(ref lyr) = *self.current_lyrics.borrow() {
            if !lyr.synced.is_empty() {
                let mut active_idx: Option<usize> = None;
                for (i, line) in lyr.synced.iter().enumerate() {
                    if line.time <= m.position_sec {
                        active_idx = Some(i);
                    } else {
                        break;
                    }
                }
                let labels = self.lyric_labels.borrow();
                for (i, lbl) in labels.iter().enumerate() {
                    if Some(i) == active_idx {
                        lbl.add_css_class("active");
                    } else {
                        lbl.remove_css_class("active");
                    }
                }
            }
        }
    }
}
