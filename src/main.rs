//! Zalo Toast binary. The Windows application lives in the
//! `app` module; other platforms get a stub (the engine and cards in
//! the library are platform-independent and fully tested there).

#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

#[cfg(windows)]
pub use zrust_notify_cpui::{contacts, contacts_panel_state, contacts_slide, image_prefs, media};

#[cfg(windows)]
mod contacts_cpui;

#[cfg(windows)]
mod app;
#[cfg(windows)]
mod app_icon;
#[cfg(windows)]
mod pe_icon;
#[cfg(windows)]
mod tray;
#[cfg(windows)]
mod winutil;

#[cfg(windows)]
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
