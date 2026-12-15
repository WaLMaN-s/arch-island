use crate::services::{
    lyrics::{self, LyricsResult},
    mpris, window_ops,
};
use crate::ui::AppData;
use gtk4::gdk::Texture;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Box as GtkBox, Button, ContentFit, Label, Orientation, Overflow, Picture, Scale,
    ScrolledWindow, Stack,
};
use std::cell::RefCell;
use std::rc::Rc;

pub struct MusicView {
    pub root: GtkBox,
    stack: Stack,
    album_stack: Stack,
    album_pic: Picture,
    title_lbl: Label,
    artist_lbl: Label,
    player_lbl: Label,
    play_btn: Button,
    lyr_play_btn: Button,
    lyr_song_lbl: Label,
    seek_scale: Scale,
    time_cur_lbl: Label,
    time_tot_lbl: Label,
    lyr_scroll: ScrolledWindow,
    lyrics_box: GtkBox,
    lyrics_status: Label,
    updating_seek: Rc<RefCell<bool>>,
    last_track_key: Rc<RefCell<String>>,
    last_art_url: Rc<RefCell<String>>,
    current_lyrics: Rc<RefCell<Option<LyricsResult>>>,
    lyric_labels: Rc<RefCell<Vec<Label>>>,
    last_active_idx: Rc<RefCell<Option<usize>>>,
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

fn load_art_bytes(art_url: &str) -> Option<Vec<u8>> {
    let url = art_url.trim();
    if url.is_empty() {
        return None;
    }
    if let Some(path) = url.strip_prefix("file://") {
        let decoded = path.replace("%20", " ");
        return std::fs::read(decoded).ok();
    }
    if url.starts_with("http://") || url.starts_with("https://") {
        let agent = ureq::AgentBuilder::new()
            .timeout(std::time::Duration::from_secs(6))
            .build();
        if let Ok(resp) = agent.get(url).call() {
            let mut buf = Vec::new();
            use std::io::Read;
            if resp.into_reader().take(4 * 1024 * 1024).read_to_end(&mut buf).is_ok() && !buf.is_empty() {
                return Some(buf);
            }
        }
    }
    None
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
        stack.set_hhomogeneous(false);
        stack.set_vhomogeneous(false);
        stack.set_vexpand(true);
        root.append(&stack);

        let updating_seek = Rc::new(RefCell::new(false));
        let last_track_key = Rc::new(RefCell::new(String::new()));
        let last_art_url = Rc::new(RefCell::new(String::new()));
        let current_lyrics: Rc<RefCell<Option<LyricsResult>>> = Rc::new(RefCell::new(None));
        let lyric_labels: Rc<RefCell<Vec<Label>>> = Rc::new(RefCell::new(Vec::new()));
        let last_active_idx: Rc<RefCell<Option<usize>>> = Rc::new(RefCell::new(None));
        let current_player: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
        let current_duration: Rc<RefCell<f64>> = Rc::new(RefCell::new(0.0));

        // === PAGE 1: COMPACT SLEEK PLAYER (Zero wasted vertical space!) ===
        let player_page = GtkBox::new(Orientation::Vertical, 10);
        player_page.set_valign(Align::Start);

        // Top row: Rounded 66x66 Album Cover + Track Metadata + Open Player
        let top_row = GtkBox::new(Orientation::Horizontal, 12);
        top_row.set_valign(Align::Center);

        let album_frame = GtkBox::new(Orientation::Vertical, 0);
        album_frame.add_css_class("album-frame");
        album_frame.set_size_request(66, 66);
        album_frame.set_overflow(Overflow::Hidden);
        album_frame.set_halign(Align::Center);
        album_frame.set_valign(Align::Center);

        let album_stack = Stack::new();
        album_stack.set_size_request(66, 66);

        let fallback_disc = Label::new(Some("♫"));
        fallback_disc.add_css_class("album-fallback");
        fallback_disc.set_halign(Align::Center);
        fallback_disc.set_valign(Align::Center);

        let album_pic = Picture::new();
        album_pic.set_size_request(66, 66);
        album_pic.set_content_fit(ContentFit::Cover);
        album_pic.set_can_shrink(true);

        album_stack.add_named(&fallback_disc, Some("fallback"));
        album_stack.add_named(&album_pic, Some("image"));
        album_stack.set_visible_child_name("fallback");
        album_frame.append(&album_stack);

        let meta_col = GtkBox::new(Orientation::Vertical, 3);
        meta_col.set_hexpand(true);
        meta_col.set_valign(Align::Center);

        let title_lbl = Label::new(Some("Tidak ada musik diputar"));
        title_lbl.add_css_class("music-title");
        title_lbl.set_xalign(0.0);
        title_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        title_lbl.set_max_width_chars(24);

        let artist_lbl = Label::new(Some("Putar Spotify, YouTube, atau player lain"));
        artist_lbl.add_css_class("music-artist");
        artist_lbl.set_xalign(0.0);
        artist_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        artist_lbl.set_max_width_chars(28);

        let badge_row = GtkBox::new(Orientation::Horizontal, 6);
        let player_lbl = Label::new(Some("MPRIS"));
        player_lbl.add_css_class("time-chip");
        let open_player_btn = Button::with_label("↗ Buka");
        open_player_btn.add_css_class("day-btn");
        badge_row.append(&player_lbl);
        badge_row.append(&open_player_btn);

        meta_col.append(&title_lbl);
        meta_col.append(&artist_lbl);
        meta_col.append(&badge_row);

        top_row.append(&album_frame);
        top_row.append(&meta_col);
        player_page.append(&top_row);

        // Seek bar + timestamps
        let seek_col = GtkBox::new(Orientation::Vertical, 2);
        let seek_scale = Scale::with_range(Orientation::Horizontal, 0.0, 100.0, 0.5);
        seek_scale.add_css_class("music-seek");
        seek_scale.set_draw_value(false);
        seek_scale.set_hexpand(true);

        let times_row = GtkBox::new(Orientation::Horizontal, 0);
        let time_cur_lbl = Label::new(Some("0:00"));
        time_cur_lbl.add_css_class("sub-label");
        let t_sp = GtkBox::new(Orientation::Horizontal, 0);
        t_sp.set_hexpand(true);
        let time_tot_lbl = Label::new(Some("0:00"));
        time_tot_lbl.add_css_class("sub-label");
        times_row.append(&time_cur_lbl);
        times_row.append(&t_sp);
        times_row.append(&time_tot_lbl);

        seek_col.append(&seek_scale);
        seek_col.append(&times_row);
        player_page.append(&seek_col);

        // Transport controls + prominent Lyrics toggle
        let ctrl_row = GtkBox::new(Orientation::Horizontal, 10);
        ctrl_row.set_valign(Align::Center);

        let left_sp = GtkBox::new(Orientation::Horizontal, 0);
        left_sp.set_hexpand(true);

        let prev_btn = Button::with_label("⏮");
        prev_btn.add_css_class("transport-btn");
        let play_btn = Button::with_label("▶");
        play_btn.add_css_class("transport-play");
        let next_btn = Button::with_label("⏭");
        next_btn.add_css_class("transport-btn");

        let right_sp = GtkBox::new(Orientation::Horizontal, 0);
        right_sp.set_hexpand(true);

        let lyrics_btn = Button::with_label("🎤 Lirik");
        lyrics_btn.add_css_class("pill-btn");
        lyrics_btn.add_css_class("active");

        ctrl_row.append(&left_sp);
        ctrl_row.append(&prev_btn);
        ctrl_row.append(&play_btn);
        ctrl_row.append(&next_btn);
        ctrl_row.append(&right_sp);
        ctrl_row.append(&lyrics_btn);
        player_page.append(&ctrl_row);

        // === PAGE 2: BIG AUTO-SCROLLING SYNCED LYRICS ===
        let lyrics_page = GtkBox::new(Orientation::Vertical, 8);
        lyrics_page.set_vexpand(true);

        let lyr_hdr = GtkBox::new(Orientation::Horizontal, 8);
        lyr_hdr.set_valign(Align::Center);

        let back_btn = Button::with_label("← Player");
        back_btn.add_css_class("pill-btn");

        let lyr_meta = GtkBox::new(Orientation::Vertical, 0);
        lyr_meta.set_hexpand(true);
        let lyr_song_lbl = Label::new(Some("Synced Lyrics"));
        lyr_song_lbl.add_css_class("lyrics-header-title");
        lyr_song_lbl.set_xalign(0.0);
        lyr_song_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        let lyrics_status = Label::new(Some("🎤 Synced Lyrics"));
        lyrics_status.add_css_class("sub-label");
        lyrics_status.set_xalign(0.0);
        lyr_meta.append(&lyr_song_lbl);
        lyr_meta.append(&lyrics_status);

        // Mini playback controls inside Lyrics header
        let lyr_prev = Button::with_label("⏮");
        lyr_prev.add_css_class("icon-btn");
        let lyr_play_btn = Button::with_label("▶");
        lyr_play_btn.add_css_class("icon-btn");
        let lyr_next = Button::with_label("⏭");
        lyr_next.add_css_class("icon-btn");

        lyr_hdr.append(&back_btn);
        lyr_hdr.append(&lyr_meta);
        lyr_hdr.append(&lyr_prev);
        lyr_hdr.append(&lyr_play_btn);
        lyr_hdr.append(&lyr_next);
        lyrics_page.append(&lyr_hdr);

        let lyr_scroll = ScrolledWindow::new();
        lyr_scroll.set_vexpand(true);
        lyr_scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);

        let lyrics_box = GtkBox::new(Orientation::Vertical, 6);
        lyrics_box.set_margin_top(12);
        lyrics_box.set_margin_bottom(24);
        lyr_scroll.set_child(Some(&lyrics_box));
        lyrics_page.append(&lyr_scroll);

        stack.add_named(&player_page, Some("player"));
        stack.add_named(&lyrics_page, Some("lyrics"));
        stack.set_visible_child_name("player");

        // Wire transport buttons (both player & lyrics header)
        for btn in [&play_btn, &lyr_play_btn] {
            let r = on_refresh.clone();
            btn.connect_clicked(move |_| {
                std::thread::spawn(|| {
                    let _ = mpris::play_pause();
                });
                let r2 = r.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(160), move || r2());
            });
        }
        for btn in [&next_btn, &lyr_next] {
            let r = on_refresh.clone();
            btn.connect_clicked(move |_| {
                std::thread::spawn(|| {
                    let _ = mpris::next();
                });
                let r2 = r.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(250), move || r2());
            });
        }
        for btn in [&prev_btn, &lyr_prev] {
            let r = on_refresh.clone();
            btn.connect_clicked(move |_| {
                std::thread::spawn(|| {
                    let _ = mpris::previous();
                });
                let r2 = r.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(250), move || r2());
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
            album_stack,
            album_pic,
            title_lbl,
            artist_lbl,
            player_lbl,
            play_btn,
            lyr_play_btn,
            lyr_song_lbl,
            seek_scale,
            time_cur_lbl,
            time_tot_lbl,
            lyr_scroll,
            lyrics_box,
            lyrics_status,
            updating_seek,
            last_track_key,
            last_art_url,
            current_lyrics,
            lyric_labels,
            last_active_idx,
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
            self.lyr_play_btn.set_label("▶");
            self.album_stack.set_visible_child_name("fallback");
            return;
        };

        *self.current_player.borrow_mut() = Some(m.player.clone());
        *self.current_duration.borrow_mut() = m.duration_sec;

        self.title_lbl.set_text(&m.title);
        self.artist_lbl.set_text(&m.artist);
        self.player_lbl.set_text(&m.player);
        self.lyr_song_lbl.set_text(&format!("{} — {}", m.title, m.artist));

        let play_icon = if m.status == "Playing" { "⏸" } else { "▶" };
        self.play_btn.set_label(play_icon);
        self.lyr_play_btn.set_label(play_icon);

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

        // Async album art loader (supports both file:// and https:// Spotify/YouTube cover!)
        if *self.last_art_url.borrow() != m.art_url {
            *self.last_art_url.borrow_mut() = m.art_url.clone();
            if m.art_url.trim().is_empty() {
                self.album_stack.set_visible_child_name("fallback");
            } else {
                let art_url = m.art_url.clone();
                let (tx, rx) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    let _ = tx.send(load_art_bytes(&art_url));
                });
                let pic = self.album_pic.clone();
                let astack = self.album_stack.clone();
                glib::timeout_add_local(std::time::Duration::from_millis(80), move || {
                    if let Ok(bytes_opt) = rx.try_recv() {
                        if let Some(bytes) = bytes_opt {
                            let gbytes = glib::Bytes::from(&bytes);
                            if let Ok(tex) = Texture::from_bytes(&gbytes) {
                                pic.set_paintable(Some(&tex));
                                astack.set_visible_child_name("image");
                                return glib::ControlFlow::Break;
                            }
                        }
                        astack.set_visible_child_name("fallback");
                        return glib::ControlFlow::Break;
                    }
                    glib::ControlFlow::Continue
                });
            }
        }

        // Fetch lyrics once per unique track
        let track_key = format!("{}-{}", m.title, m.artist);
        if *self.last_track_key.borrow() != track_key && !m.title.is_empty() {
            *self.last_track_key.borrow_mut() = track_key;
            *self.last_active_idx.borrow_mut() = None;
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
            glib::timeout_add_local(std::time::Duration::from_millis(120), move || {
                if let Ok(res_opt) = rx.try_recv() {
                    while let Some(c) = lbox.first_child() {
                        lbox.remove(&c);
                    }
                    llbls.borrow_mut().clear();
                    if let Some(res) = res_opt {
                        if !res.synced.is_empty() {
                            lstat.set_text("🎤 Synced Lyrics • LrcLib");
                            for line in &res.synced {
                                let lbl = Label::new(Some(&line.text));
                                lbl.add_css_class("lyric-line");
                                lbl.set_wrap(true);
                                lbl.set_xalign(0.0);
                                lbox.append(&lbl);
                                llbls.borrow_mut().push(lbl);
                            }
                        } else if let Some(ref plain) = res.plain {
                            lstat.set_text("📝 Plain Lyrics • LrcLib");
                            let lbl = Label::new(Some(plain));
                            lbl.add_css_class("lyric-plain");
                            lbl.set_wrap(true);
                            lbl.set_xalign(0.0);
                            lbox.append(&lbl);
                        }
                        *clyr.borrow_mut() = Some(res);
                    } else {
                        lstat.set_text("Lirik tidak ditemukan untuk lagu ini");
                    }
                    return glib::ControlFlow::Break;
                }
                glib::ControlFlow::Continue
            });
        }

        // Highlight active synced lyric line & auto-scroll smoothly to center!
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
                if *self.last_active_idx.borrow() != active_idx {
                    *self.last_active_idx.borrow_mut() = active_idx;
                    let labels = self.lyric_labels.borrow();
                    for (i, lbl) in labels.iter().enumerate() {
                        lbl.remove_css_class("active");
                        lbl.remove_css_class("past");
                        if Some(i) == active_idx {
                            lbl.add_css_class("active");
                        } else if let Some(ai) = active_idx {
                            if i < ai {
                                lbl.add_css_class("past");
                            }
                        }
                    }

                    // Smoothly keep active lyric line centered in ScrolledWindow
                    if let Some(ai) = active_idx {
                        if let Some(active_lbl) = labels.get(ai) {
                            let adj = self.lyr_scroll.vadjustment();
                            let alloc = active_lbl.allocation();
                            let page = adj.page_size();
                            if alloc.height() > 0 && page > 0.0 {
                                let target_y = (alloc.y() as f64) - (page * 0.36);
                                let clamped = target_y.clamp(0.0, (adj.upper() - page).max(0.0));
                                adj.set_value(clamped);
                            }
                        }
                    }
                }
            }
        }
    }
}
