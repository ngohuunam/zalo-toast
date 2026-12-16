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
    use std::collections::HashSet;
    use std::sync::{Arc, Mutex};

    use zrust_notify_cpui::contacts::{Contact, Directory};
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub enum ToggleKind { Pin, Filter, AutoImage }
    pub type PanelState = ();
    /// Headless stand-in for the Win32 panel thread: records open calls so
    /// tests can assert the tray→panel path replays without a desktop.
    /// `open_full` mirrors the real contract: returns Ok and never panics;
    /// `open_count` proves repeated opens reuse one panel (no window leak).
    #[derive(Default)]
    pub struct Panel {
        pub open_count: usize,
        pub last_error: Option<String>,
    }
    impl Panel {
        pub fn set_pinned_keys(&mut self, _keys: HashSet<String>) {}
        pub fn set_filters(&self, _prefs: &zrust_notify_cpui::image_prefs::ImagePrefs) {}
        pub fn set_auto_images(&self, _prefs: &zrust_notify_cpui::image_prefs::ImagePrefs) {}
        pub fn set_on_open(&mut self, _cb: Option<Arc<dyn Fn() + Send + Sync>>) {}
        pub fn set_next_page(&mut self, _cb: Option<Arc<dyn Fn() + Send + Sync>>) {}
        pub fn open_full(
            &mut self,
            _directory: Arc<Mutex<Directory>>,
            _on_select: Arc<dyn Fn(Contact) + Send + Sync>,
            _on_toggle: Arc<dyn Fn(Contact, ToggleKind) + Send + Sync>,
            _on_retry: Arc<dyn Fn() + Send + Sync>,
        ) -> Result<(), String> {
            self.open_count += 1;
            if self.open_count > 50 {
                let e = "panel mở lặp quá nhiều lần".to_string();
                self.last_error = Some(e.clone());
                return Err(e);
            }
            Ok(())
        }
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
