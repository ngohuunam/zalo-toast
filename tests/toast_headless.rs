//! Linux-only offscreen access to the unchanged Windows popup renderer.
//! Platform adapters never open a tray, desktop window, session or network.
#![cfg(not(windows))]
#![allow(dead_code)]

pub use zrust_notify_cpui::media;
pub use zrust_notify_cpui::contacts;
#[cfg(windows)]
pub use zrust_notify_cpui::contacts_panel;
#[cfg(not(windows))]
pub mod contacts_panel {
    use zrust_notify_cpui::contacts::Contact;
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub enum ToggleKind { Pin, Filter, AutoImage }
    pub type PanelState = ();
    #[derive(Default)]
    pub struct Panel;
    impl Panel {
        pub fn set_pinned_keys(&mut self, _keys: std::collections::HashSet<String>) {}
    }
    pub fn _unused(_: &Contact) {}
}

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
        // Two fake displays so monitor-switching tests exercise the real
        // selection/cycling semantics offscreen (empty list made
        // `next_monitor(...).unwrap()` panic before any app code ran).
        vec![
            Monitor { device: "headless-main".into(), work_area: (0, 0, 1280, 960), primary: true },
            Monitor { device: "headless-second".into(), work_area: (1280, 0, 2560, 960), primary: false },
        ]
    }
    pub fn selected_monitor<'a>(m: &'a [Monitor], device: &str) -> Option<&'a Monitor> {
        m.iter().find(|x| x.device == device).or_else(|| m.iter().find(|x| x.primary)).or_else(|| m.first())
    }
    pub fn next_monitor<'a>(m: &'a [Monitor], device: &str) -> Option<&'a Monitor> {
        let current = selected_monitor(m, device)?;
        let index = m.iter().position(|x| x.device == current.device)?;
        Some(&m[(index + 1) % m.len()])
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
