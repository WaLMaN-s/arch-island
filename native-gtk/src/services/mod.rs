pub mod audio;
pub mod battery;
pub mod brightness;
pub mod display;
pub mod hardware;
pub mod lyrics;
pub mod mpris;
pub mod network;
pub mod notifications;
pub mod qr_wifi;
pub mod quick_extras;
pub mod screen_recorder;
pub mod storage;
pub mod system_stats;
pub mod system_toggles;
pub mod window_ops;
pub mod x11;

#[derive(Debug, Clone)]
pub enum AppEvent {
    Notification(notifications::NotificationPayload),
    Hardware(hardware::HardwareEventPayload),
}
