pub mod app;
pub mod clipboard;
pub mod compact;
pub mod control_center;
pub mod music;
pub mod schedule;
pub mod tasks;

use crate::services::{
    audio::{AudioSink, VolumeState},
    battery::BatteryState,
    brightness::BrightnessState,
    display::DisplayState,
    hardware::HardwareEventPayload,
    mpris::MediaState,
    network::NetworkState,
    notifications::NotificationPayload,
    screen_recorder::RecorderStatus,
    system_stats::SystemState,
    system_toggles::{BluetoothState, PrinterInfo, UsbDriveInfo},
};

const ARCH_LOGO_PNG: &[u8] = include_bytes!("arch_logo.png");

/// Crisp official Arch Linux logo image (#1793d1) rendered from embedded 32x32 PNG
pub fn arch_logo_image(pixel_size: i32) -> gtk4::Image {
    let img = if let Ok(tex) = gtk4::gdk::Texture::from_bytes(&gtk4::glib::Bytes::from_static(ARCH_LOGO_PNG)) {
        gtk4::Image::from_paintable(Some(&tex))
    } else {
        gtk4::Image::from_icon_name("network-wireless-symbolic")
    };
    img.set_pixel_size(pixel_size);
    img
}

/// Concave inverted rounded corner ("ear") rendered via Cairo so BOTH themes
/// (Arch Glass & Mac Black) merge seamlessly into the top edge of the monitor (NotchNook style).
pub fn make_notch_ear(
    is_left: bool,
    radius: i32,
    is_mac: std::rc::Rc<std::cell::RefCell<bool>>,
    is_expanded: bool,
) -> gtk4::DrawingArea {
    use gtk4::prelude::*;
    let da = gtk4::DrawingArea::new();
    da.set_content_width(radius);
    da.set_content_height(radius);
    da.set_size_request(radius, radius);
    da.set_hexpand(false);
    da.set_vexpand(false);
    da.set_valign(gtk4::Align::Start);
    da.set_halign(if is_left {
        gtk4::Align::End
    } else {
        gtk4::Align::Start
    });
    da.set_can_target(false);
    da.set_draw_func(move |_, cr, w, h| {
        let r = (w.min(h)) as f64;
        if *is_mac.borrow() {
            cr.set_source_rgb(0.0, 0.0, 0.0);
        } else if is_expanded {
            // Exact match to .expanded-card top gradient stop
            cr.set_source_rgba(19.0 / 255.0, 22.0 / 255.0, 35.0 / 255.0, 0.94);
        } else {
            // Exact match to .compact-notch top gradient stop
            cr.set_source_rgba(18.0 / 255.0, 21.0 / 255.0, 33.0 / 255.0, 0.92);
        }
        if is_left {
            cr.move_to(0.0, 0.0);
            cr.line_to(r, 0.0);
            cr.line_to(r, r);
            cr.arc_negative(0.0, r, r, 0.0, -std::f64::consts::FRAC_PI_2);
            cr.close_path();
        } else {
            cr.move_to(0.0, 0.0);
            cr.line_to(r, 0.0);
            cr.arc_negative(
                r,
                r,
                r,
                -std::f64::consts::FRAC_PI_2,
                -std::f64::consts::PI,
            );
            cr.close_path();
        }
        let _ = cr.fill();
    });
    da
}

/// Remove GTK4 Scale's built-in wheel scroll controller so scrolling inside Control Center
/// scrolls the page cleanly instead of accidentally changing volume/mic/brightness!
pub fn disable_scale_scroll(scale: &gtk4::Scale) {
    use gtk4::prelude::*;
    let model = scale.observe_controllers();
    let mut to_remove: Vec<gtk4::EventController> = Vec::new();
    for i in 0..model.n_items() {
        if let Some(obj) = model.item(i) {
            if obj.downcast_ref::<gtk4::EventControllerScroll>().is_some() {
                if let Ok(ctrl) = obj.downcast::<gtk4::EventController>() {
                    to_remove.push(ctrl);
                }
            }
        }
    }
    for ctrl in to_remove {
        scale.remove_controller(&ctrl);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IslandMode {
    Tucked,
    Compact,
    Expanded,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExpandedTab {
    Controls,
    Music,
    Tasks,
    Kuliah,
    Clipboard,
    Notification,
}

#[derive(Debug, Clone)]
pub struct ClipboardItem {
    pub text: String,
    pub time_str: String,
}

#[derive(Debug, Clone)]
pub struct AppData {
    pub mode: IslandMode,
    pub tab: ExpandedTab,
    pub is_hovered: bool,
    pub has_modal_open: bool,
    pub is_lyrics_open: bool,
    pub is_lyrics_maximized: bool,
    pub screen_width: i32,
    pub screen_height: i32,
    pub controls_target_size: (i32, i32),
    pub tasks_target_h: i32,
    pub kuliah_target_h: i32,

    pub media: Option<MediaState>,
    pub battery: Option<BatteryState>,
    pub network: NetworkState,
    pub volume: VolumeState,
    pub audio_sinks: Vec<AudioSink>,
    pub mic: VolumeState,
    pub brightness: BrightnessState,
    pub system: SystemState,
    pub bluetooth: BluetoothState,
    pub display: DisplayState,
    pub recorder: RecorderStatus,
    pub airplane_mode: bool,
    pub dnd_manual: bool,
    pub auto_dnd: bool,
    pub night_light: bool,
    pub caffeine: bool,
    pub mac_theme: bool,
    pub power_profile: String,
    pub clipboard_history: Vec<ClipboardItem>,
    pub usb_drives: Vec<UsbDriveInfo>,
    pub printers: Vec<PrinterInfo>,

    pub active_notification: Option<NotificationPayload>,
    pub selected_notification: Option<NotificationPayload>,
    pub notifications: Vec<NotificationPayload>,
    pub active_hardware: Option<HardwareEventPayload>,
    pub hud_label: Option<(String, u8)>, // (type: "volume"|"brightness", value)
}

impl Default for AppData {
    fn default() -> Self {
        Self {
            mode: IslandMode::Tucked,
            tab: ExpandedTab::Controls,
            is_hovered: false,
            has_modal_open: false,
            is_lyrics_open: false,
            is_lyrics_maximized: false,
            screen_width: 1920,
            screen_height: 1080,
            controls_target_size: (450, 356),
            tasks_target_h: 220,
            kuliah_target_h: 240,
            media: None,
            battery: None,
            network: NetworkState {
                connected: false,
                network_type: "disconnected".into(),
                ssid: None,
                signal_percent: 0,
                ethernet_connected: false,
                wifi_enabled: true,
            },
            volume: VolumeState { volume: 50, muted: false },
            audio_sinks: Vec::new(),
            mic: VolumeState { volume: 50, muted: false },
            brightness: BrightnessState { brightness: 50 },
            system: SystemState {
                cpu_percent: 0,
                ram_used_mb: 0,
                ram_total_mb: 0,
                ram_percent: 0,
                uptime_secs: 0,
            },
            bluetooth: BluetoothState {
                enabled: false,
                connected_device: None,
                connected_mac: None,
                battery_percent: None,
                devices: Vec::new(),
            },
            display: DisplayState::default(),
            recorder: RecorderStatus::default(),
            airplane_mode: false,
            dnd_manual: false,
            auto_dnd: true,
            night_light: false,
            caffeine: false,
            mac_theme: false,
            power_profile: "balanced".to_string(),
            clipboard_history: Vec::new(),
            usb_drives: Vec::new(),
            printers: Vec::new(),
            active_notification: None,
            selected_notification: None,
            notifications: Vec::new(),
            active_hardware: None,
            hud_label: None,
        }
    }
}

impl AppData {
    /// True when manual DND is enabled OR Auto-DND is active during recording/projector presentation
    pub fn is_dnd_active(&self) -> bool {
        self.dnd_manual
            || (self.auto_dnd
                && (self.recorder.is_recording || self.display.external_name.is_some()))
    }
}
