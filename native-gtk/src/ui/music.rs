use crate::services::{
    lyrics::{self, LyricsResult},
    mpris, window_ops,
};
use crate::ui::AppData;
use gtk4::cairo;
use gtk4::gdk::Texture;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Box as GtkBox, Button, DrawingArea, EventControllerMotion, GestureClick, Label,
    Orientation, Overflow, Overlay, Scale, ScrolledWindow, Stack,
};
use std::cell::RefCell;
use std::rc::Rc;

pub struct MusicView {
    pub root: GtkBox,
    stack: Stack,
    album_stack: Stack,
    album_canvas: DrawingArea,
    album_surface: Rc<RefCell<Option<cairo::ImageSurface>>>,
    lyrics_bg_canvas: DrawingArea,
    lyrics_blur_surface: Rc<RefCell<Option<cairo::ImageSurface>>>,
    lyrics_frame: GtkBox,
    title_lbl: Label,
    artist_lbl: Label,
    player_lbl: Label,
    status_lbl: Label,
    play_btn: Button,
    seek_scale: Scale,
    time_cur_lbl: Label,
    time_tot_lbl: Label,
    // Lyrics page
    lyr_song_lbl: Label,
    lyrics_status: Label,
    lyr_max_btn: Button,
    lyr_open_btn: Button,
    lyr_scroll: ScrolledWindow,
    lyrics_box: GtkBox,
    lyr_seek_scale: Scale,
    lyr_time_lbl: Label,
    lyr_play_btn: Button,
    // Internal state
    is_lyrics_maximized: Rc<RefCell<bool>>,
    is_lyrics_open: Rc<RefCell<bool>>,
    is_playing: Rc<RefCell<bool>>,
    last_pos_sec: Rc<RefCell<f64>>,
    sync_offset_sec: Rc<RefCell<f64>>,
    updating_seek: Rc<RefCell<bool>>,
    last_track_key: Rc<RefCell<String>>,
    last_art_url: Rc<RefCell<String>>,
    current_lyrics: Rc<RefCell<Option<LyricsResult>>>,
    lyric_buttons: Rc<RefCell<Vec<Button>>>,
    last_active_idx: Rc<RefCell<Option<usize>>>,
    current_player: Rc<RefCell<Option<String>>>,
    current_duration: Rc<RefCell<f64>>,
}

fn lyrics_offset_path() -> std::path::PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    std::path::PathBuf::from(home)
        .join(".config")
        .join("arch-island")
        .join("lyrics_offset.json")
}

fn load_lyrics_offset() -> f64 {
    let p = lyrics_offset_path();
    std::fs::read_to_string(p)
        .ok()
        .and_then(|s| serde_json::from_str::<f64>(s.trim()).ok())
        .filter(|v| v.is_finite())
        .map(|v| v.clamp(-10.0, 10.0))
        .unwrap_or(0.0)
}

fn save_lyrics_offset(offset: f64) {
    let p = lyrics_offset_path();
    if let Some(parent) = p.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(p, format!("{:.2}", offset.clamp(-10.0, 10.0)));
}

fn fmt_offset(sec: f64) -> String {
    if sec.abs() < 0.01 {
        "0.0s".into()
    } else {
        format!("{:+.1}s", sec)
    }
}

fn sync_active_lyric(
    pos_sec: f64,
    offset_sec: f64,
    lyrics_opt: &Option<LyricsResult>,
    lyric_buttons: &[Button],
    last_active_idx: &Rc<RefCell<Option<usize>>>,
    lyr_scroll: &ScrolledWindow,
    lyrics_box: &GtkBox,
) {
    let Some(ref lyr) = *lyrics_opt else {
        return;
    };
    if lyr.synced.is_empty() {
        return;
    }
    let effective_pos = (pos_sec + offset_sec).max(0.0);
    let mut active_idx: Option<usize> = None;
    for (i, line) in lyr.synced.iter().enumerate() {
        if line.time <= effective_pos {
            active_idx = Some(i);
        } else {
            break;
        }
    }
    if *last_active_idx.borrow() != active_idx {
        *last_active_idx.borrow_mut() = active_idx;
        for (i, b) in lyric_buttons.iter().enumerate() {
            b.remove_css_class("active");
            b.remove_css_class("past");
            if Some(i) == active_idx {
                b.add_css_class("active");
            } else if let Some(ai) = active_idx {
                if i < ai {
                    b.add_css_class("past");
                }
            }
        }
        if let Some(ai) = active_idx {
            if let Some(active_btn) = lyric_buttons.get(ai) {
                let adj = lyr_scroll.vadjustment();
                let page = adj.page_size();
                if let Some(bounds) = active_btn.compute_bounds(lyrics_box) {
                    if page > 0.0 {
                        let target_y = (bounds.y() as f64) - (page * 0.36);
                        let clamped = target_y.clamp(0.0, (adj.upper() - page).max(0.0));
                        adj.set_value(clamped);
                    }
                }
            }
        }
    }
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

/// Decode any GTK-supported image (JPEG/PNG/WebP) via GdkTexture, center-crop to square,
/// and prescale ONCE into a crisp exact target_px x target_px Cairo ImageSurface (43 KB RAM).
fn decode_square_surface(bytes: &[u8], target_px: i32) -> Option<cairo::ImageSurface> {
    let gbytes = glib::Bytes::from(bytes);
    let tex = Texture::from_bytes(&gbytes).ok()?;
    let w = tex.width();
    let h = tex.height();
    if w <= 0 || h <= 0 {
        return None;
    }
    let stride = cairo::Format::ARgb32.stride_for_width(w as u32).ok()? as usize;
    let mut buf = vec![0u8; stride * (h as usize)];
    tex.download(&mut buf, stride);
    let src = cairo::ImageSurface::create_for_data(
        buf,
        cairo::Format::ARgb32,
        w,
        h,
        stride as i32,
    )
    .ok()?;

    let dst = cairo::ImageSurface::create(cairo::Format::ARgb32, target_px, target_px).ok()?;
    {
        let cr = cairo::Context::new(&dst).ok()?;
        let scale = (target_px as f64 / w as f64).max(target_px as f64 / h as f64);
        let dx = (target_px as f64 - (w as f64) * scale) / 2.0;
        let dy = (target_px as f64 - (h as f64) * scale) / 2.0;
        cr.translate(dx, dy);
        cr.scale(scale, scale);
        cr.set_source_surface(&src, 0.0, 0.0).ok()?;
        cr.source().set_filter(cairo::Filter::Good);
        cr.paint().ok()?;
    }
    Some(dst)
}

/// Build a silky-smooth, color-enriched blurred album-art backdrop (ytm-rs / Apple Music style)
/// from the already-decoded square album cover using 3 separable box-blur passes (~4 KB RAM).
fn make_blurred_backdrop(src: &cairo::ImageSurface) -> Option<cairo::ImageSurface> {
    let size = 32usize;
    let s = size as i32;
    let mut small = cairo::ImageSurface::create(cairo::Format::ARgb32, s, s).ok()?;
    {
        let cr = cairo::Context::new(&small).ok()?;
        let sw = src.width() as f64;
        let sh = src.height() as f64;
        if sw <= 0.0 || sh <= 0.0 {
            return None;
        }
        cr.scale((size as f64) / sw, (size as f64) / sh);
        cr.set_source_surface(src, 0.0, 0.0).ok()?;
        cr.source().set_filter(cairo::Filter::Bilinear);
        cr.paint().ok()?;
    }

    let stride = small.stride() as usize;
    let mut pixels = vec![[0.0f32; 3]; size * size];
    {
        let data = small.data().ok()?;
        for y in 0..size {
            for x in 0..size {
                let off = y * stride + x * 4;
                // Little-endian ARgb32: [B, G, R, A]
                pixels[y * size + x] = [data[off] as f32, data[off + 1] as f32, data[off + 2] as f32];
            }
        }
    }

    // 3-pass separable box blur approximates a lush Gaussian blur without edge darkening.
    let radius: isize = 3;
    let inv = 1.0f32 / ((radius * 2 + 1) as f32);
    let mut tmp = vec![[0.0f32; 3]; size * size];
    for _ in 0..3 {
        // Horizontal pass
        for y in 0..size {
            for x in 0..size {
                let mut acc = [0.0f32; 3];
                for k in -radius..=radius {
                    let sx = (x as isize + k).clamp(0, size as isize - 1) as usize;
                    let p = pixels[y * size + sx];
                    acc[0] += p[0];
                    acc[1] += p[1];
                    acc[2] += p[2];
                }
                tmp[y * size + x] = [acc[0] * inv, acc[1] * inv, acc[2] * inv];
            }
        }
        // Vertical pass
        for y in 0..size {
            for x in 0..size {
                let mut acc = [0.0f32; 3];
                for k in -radius..=radius {
                    let sy = (y as isize + k).clamp(0, size as isize - 1) as usize;
                    let p = tmp[sy * size + x];
                    acc[0] += p[0];
                    acc[1] += p[1];
                    acc[2] += p[2];
                }
                pixels[y * size + x] = [acc[0] * inv, acc[1] * inv, acc[2] * inv];
            }
        }
    }

    // Slightly boost saturation & tame brightness so white lyrics stay razor-sharp over any cover.
    {
        let mut data = small.data().ok()?;
        let sat = 1.42f32;
        let dim = 0.62f32;
        for y in 0..size {
            for x in 0..size {
                let p = pixels[y * size + x];
                let luma = 0.114 * p[0] + 0.587 * p[1] + 0.299 * p[2];
                let b = ((luma + (p[0] - luma) * sat) * dim).clamp(0.0, 255.0) as u8;
                let g = ((luma + (p[1] - luma) * sat) * dim).clamp(0.0, 255.0) as u8;
                let r = ((luma + (p[2] - luma) * sat) * dim).clamp(0.0, 255.0) as u8;
                let off = y * stride + x * 4;
                data[off] = b;
                data[off + 1] = g;
                data[off + 2] = r;
                data[off + 3] = 255;
            }
        }
    }

    Some(small)
}

fn rounded_rect_path(cr: &cairo::Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    let deg = std::f64::consts::PI / 180.0;
    cr.new_sub_path();
    cr.arc(x + w - r, y + r, r, -90.0 * deg, 0.0);
    cr.arc(x + w - r, y + h - r, r, 0.0, 90.0 * deg);
    cr.arc(x + r, y + h - r, r, 90.0 * deg, 180.0 * deg);
    cr.arc(x + r, y + r, r, 180.0 * deg, 270.0 * deg);
    cr.close_path();
}

impl MusicView {
    pub fn new(
        on_lyrics_toggle: Rc<dyn Fn(bool)>,
        on_lyrics_maximize: Rc<dyn Fn(bool)>,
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
        let is_lyrics_maximized = Rc::new(RefCell::new(false));
        let is_lyrics_open = Rc::new(RefCell::new(false));
        let is_playing = Rc::new(RefCell::new(false));
        let last_pos_sec = Rc::new(RefCell::new(0.0f64));
        let sync_offset_sec = Rc::new(RefCell::new(load_lyrics_offset()));
        let last_track_key = Rc::new(RefCell::new(String::new()));
        let last_art_url = Rc::new(RefCell::new(String::new()));
        let current_lyrics: Rc<RefCell<Option<LyricsResult>>> = Rc::new(RefCell::new(None));
        let lyric_buttons: Rc<RefCell<Vec<Button>>> = Rc::new(RefCell::new(Vec::new()));
        let last_active_idx: Rc<RefCell<Option<usize>>> = Rc::new(RefCell::new(None));
        let current_player: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
        let current_duration: Rc<RefCell<f64>> = Rc::new(RefCell::new(0.0));

        // === PAGE 1: COMPACT HORIZONTAL CARD (matches WebKit MusicCard.svelte!) ===
        let player_page = GtkBox::new(Orientation::Horizontal, 12);
        player_page.set_valign(Align::Center);
        player_page.set_vexpand(true);

        // Left: Strictly locked 104x104 Clickable Album Art with Hover "🎤 Lirik" Overlay!
        let album_frame = GtkBox::new(Orientation::Vertical, 0);
        album_frame.add_css_class("album-frame");
        album_frame.set_size_request(104, 104);
        album_frame.set_hexpand(false);
        album_frame.set_vexpand(false);
        album_frame.set_overflow(Overflow::Hidden);
        album_frame.set_halign(Align::Center);
        album_frame.set_valign(Align::Center);
        album_frame.set_cursor_from_name(Some("pointer"));
        album_frame.set_tooltip_text(Some("Klik gambar album untuk lihat Lirik"));

        let album_overlay = Overlay::new();
        album_overlay.set_size_request(104, 104);
        album_overlay.set_hexpand(false);
        album_overlay.set_vexpand(false);

        let album_stack = Stack::new();
        album_stack.set_size_request(104, 104);
        album_stack.set_hexpand(false);
        album_stack.set_vexpand(false);

        let fallback_disc = Label::new(Some("♫"));
        fallback_disc.add_css_class("album-fallback");
        fallback_disc.set_halign(Align::Center);
        fallback_disc.set_valign(Align::Center);

        let album_surface: Rc<RefCell<Option<cairo::ImageSurface>>> = Rc::new(RefCell::new(None));
        let album_canvas = DrawingArea::new();
        album_canvas.set_content_width(104);
        album_canvas.set_content_height(104);
        album_canvas.set_size_request(104, 104);
        album_canvas.set_hexpand(false);
        album_canvas.set_vexpand(false);
        {
            let surf_ref = album_surface.clone();
            album_canvas.set_draw_func(move |_, cr, _, _| {
                if let Some(ref surf) = *surf_ref.borrow() {
                    let _ = cr.set_source_surface(surf, 0.0, 0.0);
                    let _ = cr.paint();
                }
            });
        }

        album_stack.add_named(&fallback_disc, Some("fallback"));
        album_stack.add_named(&album_canvas, Some("image"));
        album_stack.set_visible_child_name("fallback");
        album_overlay.set_child(Some(&album_stack));

        // Bottom-right subtle lyrics/wave hint badge on album art
        let mini_badge = Label::new(Some("🎤"));
        mini_badge.add_css_class("album-mini-badge");
        mini_badge.set_halign(Align::End);
        mini_badge.set_valign(Align::End);
        album_overlay.add_overlay(&mini_badge);

        // Hover overlay: "🎤 Lirik"
        let hover_overlay = GtkBox::new(Orientation::Vertical, 2);
        hover_overlay.add_css_class("album-hover-overlay");
        hover_overlay.set_halign(Align::Fill);
        hover_overlay.set_valign(Align::Fill);
        let hov_lbl = Label::new(Some("🎤\nLirik"));
        hov_lbl.set_justify(gtk4::Justification::Center);
        hov_lbl.set_vexpand(true);
        hov_lbl.set_valign(Align::Center);
        hover_overlay.append(&hov_lbl);
        album_overlay.add_overlay(&hover_overlay);

        // Hover controller on album art
        let art_motion = EventControllerMotion::new();
        {
            let ho = hover_overlay.clone();
            art_motion.connect_enter(move |_, _, _| ho.add_css_class("visible"));
        }
        {
            let ho = hover_overlay.clone();
            art_motion.connect_leave(move |_| ho.remove_css_class("visible"));
        }
        album_frame.add_controller(art_motion);

        // Click on album art opens Lyrics!
        let art_click = GestureClick::new();
        {
            let st = stack.clone();
            let cb = on_lyrics_toggle.clone();
            let lo = is_lyrics_open.clone();
            art_click.connect_released(move |_, _, _, _| {
                *lo.borrow_mut() = true;
                st.set_visible_child_name("lyrics");
                cb(true);
            });
        }
        album_frame.add_controller(art_click);
        album_frame.append(&album_overlay);

        // Right: Track info + slim seek + compact transport controls (Lyrics triggered cleanly on Album Art!)
        let details_col = GtkBox::new(Orientation::Vertical, 2);
        details_col.set_hexpand(true);
        details_col.set_valign(Align::Center);

        let meta_row = GtkBox::new(Orientation::Horizontal, 5);
        let player_lbl = Label::new(Some("MPRIS"));
        player_lbl.add_css_class("time-chip");
        let meta_sp = GtkBox::new(Orientation::Horizontal, 0);
        meta_sp.set_hexpand(true);
        let status_lbl = Label::new(Some("Idle"));
        status_lbl.add_css_class("music-status-paused");

        meta_row.append(&player_lbl);
        meta_row.append(&meta_sp);
        meta_row.append(&status_lbl);

        let title_lbl = Label::new(Some("Tidak ada musik diputar"));
        title_lbl.add_css_class("music-title");
        title_lbl.set_xalign(0.0);
        title_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        title_lbl.set_max_width_chars(24);

        let artist_lbl = Label::new(Some("Buka Spotify, Firefox, atau VLC"));
        artist_lbl.add_css_class("music-artist");
        artist_lbl.set_xalign(0.0);
        artist_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        artist_lbl.set_max_width_chars(28);

        // Slim progress bar + time row
        let seek_scale = Scale::with_range(Orientation::Horizontal, 0.0, 100.0, 0.5);
        seek_scale.add_css_class("music-seek");
        seek_scale.set_draw_value(false);
        seek_scale.set_hexpand(true);
        seek_scale.set_cursor_from_name(Some("pointer"));
        crate::ui::disable_scale_scroll(&seek_scale);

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

        // Compact transport controls row
        let ctrl_row = GtkBox::new(Orientation::Horizontal, 10);
        ctrl_row.set_halign(Align::Center);
        let prev_btn = Button::with_label("⏮");
        prev_btn.add_css_class("transport-btn");
        prev_btn.set_cursor_from_name(Some("pointer"));
        let play_btn = Button::with_label("▶");
        play_btn.add_css_class("transport-play");
        play_btn.set_cursor_from_name(Some("pointer"));
        let next_btn = Button::with_label("⏭");
        next_btn.add_css_class("transport-btn");
        next_btn.set_cursor_from_name(Some("pointer"));
        ctrl_row.append(&prev_btn);
        ctrl_row.append(&play_btn);
        ctrl_row.append(&next_btn);

        details_col.append(&meta_row);
        details_col.append(&title_lbl);
        details_col.append(&artist_lbl);
        details_col.append(&seek_scale);
        details_col.append(&times_row);
        details_col.append(&ctrl_row);

        player_page.append(&album_frame);
        player_page.append(&details_col);

        // === PAGE 2: LARGE CLICKABLE AUTO-SCROLL SYNCED LYRICS (with ytm-rs Blurred Album Backdrop) ===
        let lyrics_blur_surface: Rc<RefCell<Option<cairo::ImageSurface>>> =
            Rc::new(RefCell::new(None));

        let lyrics_frame = GtkBox::new(Orientation::Vertical, 0);
        lyrics_frame.add_css_class("lyrics-backdrop-frame");
        lyrics_frame.set_vexpand(true);
        lyrics_frame.set_hexpand(true);
        lyrics_frame.set_overflow(Overflow::Hidden);

        let lyrics_overlay = Overlay::new();
        lyrics_overlay.set_vexpand(true);
        lyrics_overlay.set_hexpand(true);

        let lyrics_bg_canvas = DrawingArea::new();
        lyrics_bg_canvas.set_hexpand(true);
        lyrics_bg_canvas.set_vexpand(true);
        {
            let blur_ref = lyrics_blur_surface.clone();
            lyrics_bg_canvas.set_draw_func(move |_, cr, w, h| {
                let Some(ref surf) = *blur_ref.borrow() else {
                    return;
                };
                let sw = surf.width() as f64;
                let sh = surf.height() as f64;
                let fw = w as f64;
                let fh = h as f64;
                if sw <= 0.0 || sh <= 0.0 || fw <= 0.0 || fh <= 0.0 {
                    return;
                }
                let _ = cr.save();
                rounded_rect_path(cr, 0.0, 0.0, fw, fh, 16.0);
                cr.clip();

                // Cover-fit scaled blurred album art
                let scale = (fw / sw).max(fh / sh);
                let dx = (fw - sw * scale) / 2.0;
                let dy = (fh - sh * scale) / 2.0;
                let _ = cr.save();
                cr.translate(dx, dy);
                cr.scale(scale, scale);
                let _ = cr.set_source_surface(surf, 0.0, 0.0);
                cr.source().set_filter(cairo::Filter::Bilinear);
                let _ = cr.paint();
                let _ = cr.restore();

                // Subtle ytm-rs vertical vignette scrim for razor-sharp lyric contrast
                let grad = cairo::LinearGradient::new(0.0, 0.0, 0.0, fh);
                grad.add_color_stop_rgba(0.0, 0.03, 0.04, 0.07, 0.50);
                grad.add_color_stop_rgba(0.45, 0.03, 0.04, 0.07, 0.24);
                grad.add_color_stop_rgba(1.0, 0.02, 0.02, 0.04, 0.62);
                let _ = cr.set_source(&grad);
                let _ = cr.paint();

                // Crisp faint inner border highlight
                rounded_rect_path(cr, 0.5, 0.5, fw - 1.0, fh - 1.0, 15.5);
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.09);
                cr.set_line_width(1.0);
                let _ = cr.stroke();
                let _ = cr.restore();
            });
        }
        lyrics_overlay.set_child(Some(&lyrics_bg_canvas));

        let lyrics_page = GtkBox::new(Orientation::Vertical, 6);
        lyrics_page.set_vexpand(true);
        lyrics_page.set_hexpand(true);
        lyrics_page.set_margin_top(9);
        lyrics_page.set_margin_bottom(8);
        lyrics_page.set_margin_start(10);
        lyrics_page.set_margin_end(10);

        let lyr_hdr = GtkBox::new(Orientation::Horizontal, 6);
        lyr_hdr.set_valign(Align::Center);

        let back_btn = Button::with_label("← Kembali");
        back_btn.add_css_class("pill-btn");

        let lyr_meta = GtkBox::new(Orientation::Vertical, 0);
        lyr_meta.set_hexpand(true);
        let lyr_song_lbl = Label::new(Some("Synced Lyrics"));
        lyr_song_lbl.add_css_class("lyrics-header-title");
        lyr_song_lbl.set_xalign(0.0);
        lyr_song_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        let lyrics_status = Label::new(Some("🎤 Real-time"));
        lyrics_status.add_css_class("sub-label");
        lyrics_status.set_xalign(0.0);
        lyr_meta.append(&lyr_song_lbl);
        lyr_meta.append(&lyrics_status);

        let lyr_max_btn = Button::with_label("⛶");
        lyr_max_btn.add_css_class("pill-btn");
        lyr_max_btn.add_css_class("lyr-max-btn");
        lyr_max_btn.set_cursor_from_name(Some("pointer"));
        lyr_max_btn.set_tooltip_text(Some("Perbesar lirik setengah layar"));

        let lyr_open_btn = Button::with_label("↗ Buka Player");
        lyr_open_btn.add_css_class("pill-btn");
        lyr_open_btn.add_css_class("active");

        lyr_hdr.append(&back_btn);
        lyr_hdr.append(&lyr_meta);
        lyr_hdr.append(&lyr_max_btn);
        lyr_hdr.append(&lyr_open_btn);
        lyrics_page.append(&lyr_hdr);

        let lyr_scroll = ScrolledWindow::new();
        lyr_scroll.set_vexpand(true);
        lyr_scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);

        let lyrics_box = GtkBox::new(Orientation::Vertical, 4);
        lyrics_box.set_margin_top(10);
        lyrics_box.set_margin_bottom(24);
        lyr_scroll.set_child(Some(&lyrics_box));
        lyrics_page.append(&lyr_scroll);

        // Compact bottom bar in Lyrics View (matches MusicCard.svelte!)
        let lyr_bottom = GtkBox::new(Orientation::Vertical, 4);
        lyr_bottom.add_css_class("lyrics-bottom-bar");

        let lyr_seek_scale = Scale::with_range(Orientation::Horizontal, 0.0, 100.0, 0.5);
        lyr_seek_scale.add_css_class("music-seek");
        lyr_seek_scale.set_draw_value(false);
        lyr_seek_scale.set_hexpand(true);
        lyr_seek_scale.set_cursor_from_name(Some("pointer"));
        crate::ui::disable_scale_scroll(&lyr_seek_scale);

        let lyr_mini_row = GtkBox::new(Orientation::Horizontal, 6);
        lyr_mini_row.set_valign(Align::Center);
        let lyr_time_lbl = Label::new(Some("0:00 / 0:00"));
        lyr_time_lbl.add_css_class("sub-label");

        // Compact lyric sync offset controls (tap − to delay lyrics when too fast)
        let sync_box = GtkBox::new(Orientation::Horizontal, 2);
        sync_box.set_margin_start(8);
        let sync_minus = Button::with_label("−");
        sync_minus.add_css_class("pill-btn");
        sync_minus.set_tooltip_text(Some("Mundurkan lirik 0.5 detik (jika kecepatan)"));
        sync_minus.set_cursor_from_name(Some("pointer"));
        let sync_val_btn = Button::with_label(&fmt_offset(*sync_offset_sec.borrow()));
        sync_val_btn.add_css_class("pill-btn");
        sync_val_btn.set_tooltip_text(Some("Offset sinkronisasi lirik (klik untuk reset ke 0.0s)"));
        sync_val_btn.set_cursor_from_name(Some("pointer"));
        let sync_plus = Button::with_label("+");
        sync_plus.add_css_class("pill-btn");
        sync_plus.set_tooltip_text(Some("Majukan lirik 0.5 detik (jika telat)"));
        sync_plus.set_cursor_from_name(Some("pointer"));
        sync_box.append(&sync_minus);
        sync_box.append(&sync_val_btn);
        sync_box.append(&sync_plus);

        let lyr_sp = GtkBox::new(Orientation::Horizontal, 0);
        lyr_sp.set_hexpand(true);
        let lyr_prev = Button::with_label("⏮");
        lyr_prev.add_css_class("icon-btn");
        let lyr_play_btn = Button::with_label("▶");
        lyr_play_btn.add_css_class("transport-play");
        let lyr_next = Button::with_label("⏭");
        lyr_next.add_css_class("icon-btn");

        lyr_mini_row.append(&lyr_time_lbl);
        lyr_mini_row.append(&sync_box);
        lyr_mini_row.append(&lyr_sp);
        lyr_mini_row.append(&lyr_prev);
        lyr_mini_row.append(&lyr_play_btn);
        lyr_mini_row.append(&lyr_next);

        for (btn, delta) in [(&sync_minus, -0.5f64), (&sync_plus, 0.5f64)] {
            let off = sync_offset_sec.clone();
            let vbtn = sync_val_btn.clone();
            let lp = last_pos_sec.clone();
            let clyr = current_lyrics.clone();
            let lbtns = lyric_buttons.clone();
            let lidx = last_active_idx.clone();
            let lsc = lyr_scroll.clone();
            let lbox = lyrics_box.clone();
            btn.connect_clicked(move |_| {
                let next = (*off.borrow() + delta).clamp(-10.0, 10.0);
                *off.borrow_mut() = next;
                save_lyrics_offset(next);
                vbtn.set_label(&fmt_offset(next));
                sync_active_lyric(
                    *lp.borrow(),
                    next,
                    &clyr.borrow(),
                    &lbtns.borrow(),
                    &lidx,
                    &lsc,
                    &lbox,
                );
            });
        }
        {
            let off = sync_offset_sec.clone();
            let vbtn = sync_val_btn.clone();
            let lp = last_pos_sec.clone();
            let clyr = current_lyrics.clone();
            let lbtns = lyric_buttons.clone();
            let lidx = last_active_idx.clone();
            let lsc = lyr_scroll.clone();
            let lbox = lyrics_box.clone();
            sync_val_btn.connect_clicked(move |_| {
                *off.borrow_mut() = 0.0;
                save_lyrics_offset(0.0);
                vbtn.set_label("0.0s");
                sync_active_lyric(
                    *lp.borrow(),
                    0.0,
                    &clyr.borrow(),
                    &lbtns.borrow(),
                    &lidx,
                    &lsc,
                    &lbox,
                );
            });
        }

        // Fast 220ms position ticker ONLY while lyrics view is open and playing (0% CPU otherwise!)
        {
            let lo = is_lyrics_open.clone();
            let playing = is_playing.clone();
            let lp = last_pos_sec.clone();
            let off = sync_offset_sec.clone();
            let clyr = current_lyrics.clone();
            let lbtns = lyric_buttons.clone();
            let lidx = last_active_idx.clone();
            let lsc = lyr_scroll.clone();
            let lbox = lyrics_box.clone();
            let ltl = lyr_time_lbl.clone();
            let cdur = current_duration.clone();
            let busy = Rc::new(RefCell::new(false));
            glib::timeout_add_local(std::time::Duration::from_millis(220), move || {
                if !*lo.borrow() || !*playing.borrow() || *busy.borrow() {
                    return glib::ControlFlow::Continue;
                }
                if clyr.borrow().as_ref().map(|r| r.synced.is_empty()).unwrap_or(true) {
                    return glib::ControlFlow::Continue;
                }
                *busy.borrow_mut() = true;
                let (tx, rx) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    let _ = tx.send(mpris::get_position_sec());
                });
                let busy2 = busy.clone();
                let lp2 = lp.clone();
                let off2 = off.clone();
                let clyr2 = clyr.clone();
                let lbtns2 = lbtns.clone();
                let lidx2 = lidx.clone();
                let lsc2 = lsc.clone();
                let lbox2 = lbox.clone();
                let ltl2 = ltl.clone();
                let cdur2 = cdur.clone();
                glib::timeout_add_local(std::time::Duration::from_millis(40), move || {
                    if let Ok(pos_opt) = rx.try_recv() {
                        *busy2.borrow_mut() = false;
                        if let Some(pos) = pos_opt {
                            *lp2.borrow_mut() = pos;
                            ltl2.set_text(&format!("{} / {}", fmt_time(pos), fmt_time(*cdur2.borrow())));
                            sync_active_lyric(
                                pos,
                                *off2.borrow(),
                                &clyr2.borrow(),
                                &lbtns2.borrow(),
                                &lidx2,
                                &lsc2,
                                &lbox2,
                            );
                        }
                        return glib::ControlFlow::Break;
                    }
                    glib::ControlFlow::Continue
                });
                glib::ControlFlow::Continue
            });
        }

        lyr_bottom.append(&lyr_seek_scale);
        lyr_bottom.append(&lyr_mini_row);
        lyrics_page.append(&lyr_bottom);

        lyrics_overlay.add_overlay(&lyrics_page);
        lyrics_frame.append(&lyrics_overlay);

        stack.add_named(&player_page, Some("player"));
        stack.add_named(&lyrics_frame, Some("lyrics"));
        stack.set_visible_child_name("player");

        // Wire controls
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

        for scale in [&seek_scale, &lyr_seek_scale] {
            let guard = updating_seek.clone();
            let dur = current_duration.clone();
            scale.connect_value_changed(move |sc| {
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
            let max_flag = is_lyrics_maximized.clone();
            let mbtn = lyr_max_btn.clone();
            let lf = lyrics_frame.clone();
            let on_max = on_lyrics_maximize.clone();
            let lbtns = lyric_buttons.clone();
            let lidx = last_active_idx.clone();
            let lsc = lyr_scroll.clone();
            let lbox = lyrics_box.clone();
            lyr_max_btn.connect_clicked(move |_| {
                let next = !*max_flag.borrow();
                *max_flag.borrow_mut() = next;
                if next {
                    mbtn.set_label("⤡");
                    mbtn.set_tooltip_text(Some("Kembali ke ukuran normal"));
                    lf.add_css_class("maximized");
                } else {
                    mbtn.set_label("⛶");
                    mbtn.set_tooltip_text(Some("Perbesar lirik setengah layar"));
                    lf.remove_css_class("maximized");
                }
                on_max(next);
                let lbtns2 = lbtns.clone();
                let lidx2 = lidx.clone();
                let lsc2 = lsc.clone();
                let lbox2 = lbox.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(260), move || {
                    if let Some(ai) = *lidx2.borrow() {
                        if let Some(btn) = lbtns2.borrow().get(ai) {
                            let adj = lsc2.vadjustment();
                            let page = adj.page_size();
                            if let Some(bounds) = btn.compute_bounds(&lbox2) {
                                if page > 0.0 {
                                    let target_y = (bounds.y() as f64) - (page * 0.36);
                                    adj.set_value(target_y.clamp(0.0, (adj.upper() - page).max(0.0)));
                                }
                            }
                        }
                    }
                });
            });
        }
        {
            let st = stack.clone();
            let cb = on_lyrics_toggle.clone();
            let lo = is_lyrics_open.clone();
            let max_flag = is_lyrics_maximized.clone();
            let mbtn = lyr_max_btn.clone();
            let lf = lyrics_frame.clone();
            let on_max = on_lyrics_maximize.clone();
            back_btn.connect_clicked(move |_| {
                if *max_flag.borrow() {
                    *max_flag.borrow_mut() = false;
                    mbtn.set_label("⛶");
                    mbtn.set_tooltip_text(Some("Perbesar lirik setengah layar"));
                    lf.remove_css_class("maximized");
                    on_max(false);
                } else {
                    *lo.borrow_mut() = false;
                    st.set_visible_child_name("player");
                    cb(false);
                }
            });
        }
        {
            let cp = current_player.clone();
            let col = on_collapse.clone();
            lyr_open_btn.connect_clicked(move |_| {
                let p = cp.borrow().clone();
                col();
                window_ops::open_media_player(p);
            });
        }

        Self {
            root,
            stack,
            album_stack,
            album_canvas,
            album_surface,
            lyrics_bg_canvas,
            lyrics_blur_surface,
            lyrics_frame,
            title_lbl,
            artist_lbl,
            player_lbl,
            status_lbl,
            play_btn,
            seek_scale,
            time_cur_lbl,
            time_tot_lbl,
            lyr_song_lbl,
            lyrics_status,
            lyr_max_btn,
            lyr_open_btn,
            lyr_scroll,
            lyrics_box,
            lyr_seek_scale,
            lyr_time_lbl,
            lyr_play_btn,
            is_lyrics_maximized,
            is_lyrics_open,
            is_playing,
            last_pos_sec,
            sync_offset_sec,
            updating_seek,
            last_track_key,
            last_art_url,
            current_lyrics,
            lyric_buttons,
            last_active_idx,
            current_player,
            current_duration,
        }
    }

    pub fn exit_lyrics_maximize(&self) {
        *self.is_lyrics_maximized.borrow_mut() = false;
        self.lyr_max_btn.set_label("⛶");
        self.lyr_max_btn.set_tooltip_text(Some("Perbesar lirik setengah layar"));
        self.lyrics_frame.remove_css_class("maximized");
    }

    pub fn close_lyrics(&self) {
        *self.is_lyrics_open.borrow_mut() = false;
        self.exit_lyrics_maximize();
        self.stack.set_visible_child_name("player");
    }

    pub fn update(&self, data: &AppData) {
        let Some(ref m) = data.media else {
            *self.is_playing.borrow_mut() = false;
            self.title_lbl.set_text("No Media Playing");
            self.artist_lbl.set_text("Buka Spotify, Firefox, MPV, atau VLC");
            self.player_lbl.set_text("MPRIS");
            self.status_lbl.set_text("Idle");
            self.play_btn.set_label("▶");
            self.lyr_play_btn.set_label("▶");
            self.album_stack.set_visible_child_name("fallback");
            *self.lyrics_blur_surface.borrow_mut() = None;
            self.lyrics_frame.remove_css_class("has-backdrop");
            self.lyrics_bg_canvas.queue_draw();
            return;
        };

        *self.current_player.borrow_mut() = Some(m.player.clone());
        *self.current_duration.borrow_mut() = m.duration_sec;
        *self.last_pos_sec.borrow_mut() = m.position_sec;

        self.title_lbl.set_text(&m.title);
        self.artist_lbl.set_text(&m.artist);
        self.player_lbl.set_text(&m.player);
        self.lyr_song_lbl.set_text(&format!("{} • {}", m.title, m.artist));
        self.lyr_open_btn.set_label(&format!("↗ {}", m.player));

        let is_playing = m.status == "Playing";
        *self.is_playing.borrow_mut() = is_playing;
        self.status_lbl.set_text(&m.status);
        self.status_lbl.remove_css_class("music-status-playing");
        self.status_lbl.remove_css_class("music-status-paused");
        self.status_lbl.add_css_class(if is_playing {
            "music-status-playing"
        } else {
            "music-status-paused"
        });

        let play_icon = if is_playing { "⏸" } else { "▶" };
        self.play_btn.set_label(play_icon);
        self.lyr_play_btn.set_label(play_icon);

        let cur_s = fmt_time(m.position_sec);
        let tot_s = fmt_time(m.duration_sec);
        self.time_cur_lbl.set_text(&cur_s);
        self.time_tot_lbl.set_text(&tot_s);
        self.lyr_time_lbl.set_text(&format!("{} / {}", cur_s, tot_s));

        *self.updating_seek.borrow_mut() = true;
        let pct = if m.duration_sec > 0.0 {
            ((m.position_sec / m.duration_sec) * 100.0).clamp(0.0, 100.0)
        } else {
            0.0
        };
        self.seek_scale.set_value(pct);
        self.lyr_seek_scale.set_value(pct);
        *self.updating_seek.borrow_mut() = false;

        // Async album art loader (supports file:// and https://)
        if *self.last_art_url.borrow() != m.art_url {
            *self.last_art_url.borrow_mut() = m.art_url.clone();
            if m.art_url.trim().is_empty() {
                self.album_stack.set_visible_child_name("fallback");
                *self.lyrics_blur_surface.borrow_mut() = None;
                self.lyrics_frame.remove_css_class("has-backdrop");
                self.lyrics_bg_canvas.queue_draw();
            } else {
                let art_url = m.art_url.clone();
                let (tx, rx) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    let _ = tx.send(load_art_bytes(&art_url));
                });
                let canvas = self.album_canvas.clone();
                let surf_holder = self.album_surface.clone();
                let blur_canvas = self.lyrics_bg_canvas.clone();
                let blur_holder = self.lyrics_blur_surface.clone();
                let lyr_frame = self.lyrics_frame.clone();
                let astack = self.album_stack.clone();
                glib::timeout_add_local(std::time::Duration::from_millis(80), move || {
                    if let Ok(bytes_opt) = rx.try_recv() {
                        if let Some(bytes) = bytes_opt {
                            if let Some(surf) = decode_square_surface(&bytes, 104) {
                                let blur_surf = make_blurred_backdrop(&surf);
                                *surf_holder.borrow_mut() = Some(surf);
                                if let Some(bs) = blur_surf {
                                    *blur_holder.borrow_mut() = Some(bs);
                                    lyr_frame.add_css_class("has-backdrop");
                                } else {
                                    *blur_holder.borrow_mut() = None;
                                    lyr_frame.remove_css_class("has-backdrop");
                                }
                                canvas.queue_draw();
                                blur_canvas.queue_draw();
                                astack.set_visible_child_name("image");
                                return glib::ControlFlow::Break;
                            }
                        }
                        *surf_holder.borrow_mut() = None;
                        *blur_holder.borrow_mut() = None;
                        lyr_frame.remove_css_class("has-backdrop");
                        blur_canvas.queue_draw();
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
            self.lyric_buttons.borrow_mut().clear();
            *self.current_lyrics.borrow_mut() = None;

            let title = m.title.clone();
            let artist = m.artist.clone();
            let duration_sec = m.duration_sec;
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let _ = tx.send(lyrics::fetch_lyrics(&title, &artist, duration_sec));
            });

            let lbox = self.lyrics_box.clone();
            let lstat = self.lyrics_status.clone();
            let clyr = self.current_lyrics.clone();
            let lbtns = self.lyric_buttons.clone();
            glib::timeout_add_local(std::time::Duration::from_millis(120), move || {
                if let Ok(res_opt) = rx.try_recv() {
                    while let Some(c) = lbox.first_child() {
                        lbox.remove(&c);
                    }
                    lbtns.borrow_mut().clear();
                    if let Some(res) = res_opt {
                        if !res.synced.is_empty() {
                            lstat.set_text("🎤 Real-time Synced • Klik baris untuk loncat");
                            for line in &res.synced {
                                let b = Button::new();
                                b.add_css_class("lyric-btn");
                                b.set_cursor_from_name(Some("pointer"));
                                let lbl = Label::new(Some(&line.text));
                                lbl.set_wrap(true);
                                lbl.set_xalign(0.0);
                                b.set_child(Some(&lbl));
                                let ts = line.time;
                                b.set_tooltip_text(Some(&format!("Loncat ke {}", fmt_time(ts))));
                                b.connect_clicked(move |_| {
                                    std::thread::spawn(move || {
                                        let _ = mpris::seek(ts);
                                    });
                                });
                                lbox.append(&b);
                                lbtns.borrow_mut().push(b);
                            }
                        } else if let Some(ref plain) = res.plain {
                            lstat.set_text("📝 Plain Lyrics");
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

        // Highlight active synced lyric line & smoothly auto-scroll to center
        sync_active_lyric(
            m.position_sec,
            *self.sync_offset_sec.borrow(),
            &self.current_lyrics.borrow(),
            &self.lyric_buttons.borrow(),
            &self.last_active_idx,
            &self.lyr_scroll,
            &self.lyrics_box,
        );
    }
}
