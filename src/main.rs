//! Zrust Notify CPUI binary. The Windows application lives in the
//! `app` module; other platforms get a stub (the engine and cards in
//! the library are platform-independent and fully tested there).

#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

#[cfg(windows)]
mod app;
#[cfg(windows)]
mod tray;
#[cfg(windows)]
mod winutil;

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
