//! Zalo Toast — the third variant of the Zrust Notify tray app.
//!
//! The library half is platform-independent: [`engine`] is the zbus/1
//! client (a port of the Go variants' Core package) and [`cards`] is
//! the popup card state machine (a port of the Go custom variant's
//! Popups package). The Windows UI lives in the binary.

pub mod cards;
pub mod changelog;
pub mod chat_history;
pub mod chat_persist;
pub mod chatwindow;
#[cfg(any(windows, test))]
pub mod chatwindow_cpui;
pub mod conn_status;
pub mod contacts;
pub mod contacts_click;
pub mod contacts_panel_state;
pub mod contacts_persist;
pub mod contacts_slide;
pub mod contacts_dock;
pub mod contacts_edge_watch;
pub mod engine;
pub mod file_dl;
pub mod media;
pub mod node_metadata;
pub mod image_prefs;
pub mod image_viewer;
pub mod update;
pub mod settings;
pub mod toast_lock;
pub mod tray_text;
pub mod winpos;
