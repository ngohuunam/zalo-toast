//! Linux-only offscreen access to the unchanged Windows popup renderer.
//! Platform adapters never open a tray, desktop window, session or network.
#![cfg(not(windows))]
#![allow(dead_code)]

pub use zrust_notify_cpui::media;
const APP_TITLE: &str = "Zalo Toast headless regression";
#[path = "../src/app.rs"]
mod app;
#[path = "../src/app_icon.rs"]
mod app_icon;

mod tray {
    pub struct DesktopTray;
    pub fn start(_: std::sync::Arc<crate::app::Bus>) -> Result<DesktopTray, String> {
        Err("headless tests have no tray".into())
    }
    pub fn notify_connected() -> bool {
        false
    }
    impl DesktopTray {
        pub fn set_notifications_enabled(&self, _: bool) {}
        pub fn wake_with(&self, _: cpui::Waker) {}
        pub fn poll(&self) {}
    }
}

mod winutil {
    pub struct Monitor {
        pub device: String,
        pub work_area: (i32, i32, i32, i32),
        pub primary: bool,
    }
    pub fn monitors() -> Vec<Monitor> {
        Vec::new()
    }
    pub fn selected_monitor<'a>(m: &'a [Monitor], _: &str) -> Option<&'a Monitor> {
        m.first()
    }
    pub fn next_monitor<'a>(m: &'a [Monitor], _: &str) -> Option<&'a Monitor> {
        m.first()
    }
    // Opt in to production sizing for tests that mirror window resize requests.
    pub const OFFSCREEN_MONITOR: &str = "offscreen";
    pub fn work_area(device: &str) -> Option<(i32, i32, i32, i32)> {
        (device == OFFSCREEN_MONITOR).then_some((0, 0, 1280, 960))
    }
    pub fn animations_enabled() -> bool {
        false
    }
    pub fn system_scale_factor() -> f32 {
        1.0
    }
    pub fn local_hhmm(_: i64) -> String {
        "12:00".into()
    }
    pub fn integrity_rid() -> Option<u32> {
        None
    }
}
