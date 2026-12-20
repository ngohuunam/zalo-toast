//! Zalo Toast binary. The Windows application lives in the
//! `app` module; other platforms get a stub (the engine and cards in
//! the library are platform-independent and fully tested there).

#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

#[cfg(windows)]
pub use zrust_notify_cpui::{contacts, contacts_panel_state, contacts_persist, contacts_slide, image_prefs, media};

#[cfg(windows)]
mod contacts_cpui;
#[cfg(windows)]
mod chatwindow_cpui;
#[cfg(windows)]
pub use zrust_notify_cpui::chatwindow;
#[cfg(windows)]
pub use zrust_notify_cpui::chat_persist;
pub use zrust_notify_cpui::chat_history;
#[cfg(windows)]
mod contacts_bubble;

#[cfg(windows)]
mod app;
#[cfg(windows)]
mod app_icon;
#[cfg(any(windows, all(test, not(windows))))]
mod tray;
#[cfg(windows)]
mod winutil;

#[cfg(all(test, not(windows)))]
mod app {
    pub enum AppMsg {
        TrayOpen,
        Contacts,
        TrayDemo,
        TrayCheckUpdate,
        TrayChangelog,
        TrayNextMonitor,
        TrayQuit,
        StatusLine(String),
    }

    pub struct Bus;
    impl Bus {
        pub fn push(&self, _message: AppMsg) {}
    }
}

#[cfg(all(test, not(windows)))]
mod winutil {
    pub fn monitors() -> Vec<()> {
        Vec::new()
    }
}

#[cfg(all(test, not(windows)))]
#[path = "app_icon.rs"]
mod app_icon;

#[cfg(all(test, not(windows)))]
pub use zrust_notify_cpui::{contacts, contacts_panel_state};

#[cfg(windows)]
const APP_TITLE: &str = concat!("Zalo Toast v", env!("CARGO_PKG_VERSION"));
#[cfg(all(test, not(windows)))]
const APP_TITLE: &str = concat!("Zalo Toast v", env!("CARGO_PKG_VERSION"));

#[cfg(windows)]
fn main() {
    app::run();
}

#[cfg(not(windows))]
fn main() {
    eprintln!(
        "zrust-notify-cpui is a Windows tray application; this build only exercises the library."
    );
}
