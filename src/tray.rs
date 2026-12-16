//! CPUI owns the persistent tray icon, menu and event queue. Keep DesktopTray
//! on the application thread for the lifetime of the background application.
//! Only the startup balloon uses a bounded, separate Win32 compatibility path:
//! the pinned cpui-desktop API does not expose balloons or its native HWND.

use std::cell::Cell;
use std::sync::{Arc, OnceLock, Weak};

use cpui::Bitmap;
use cpui_desktop::{Tray, TrayEvent, TrayItem, TrayMenu};

use crate::app::{AppMsg, Bus};

#[path = "tray_balloon.rs"]
mod balloon;

const APP_ID: &str = "com.deeix.zalo-toast";
const OPEN: &str = "open";
const CONTACTS: &str = "contacts";
const DEMO: &str = "demo";
const UPDATE: &str = "update";
const NEXT_MONITOR: &str = "next-monitor";
const QUIT: &str = "quit";
const CHANGELOG: &str = "changelog";

// notify_connected is called by existing connection handling, not necessarily
// while borrowing DesktopTray. A weak reference does not extend app lifetime.
static BALLOON_BUS: OnceLock<std::sync::Mutex<Weak<Bus>>> = OnceLock::new();

pub struct DesktopTray {
    tray: Tray,
    bus: Arc<Bus>,
    multiple_monitors: Cell<bool>,
    contacts_checked: Cell<bool>,
}

/// Construct on the app thread and retain the result in the application.
/// On Windows the pinned backend starts its own message pump, so construction
/// before the CPUI runner is supported. Other platforms may require App::update.
pub fn start(bus: Arc<Bus>) -> Result<DesktopTray, String> {
    let icon = tray_bitmap()?;
    let tray = Tray::new(APP_ID, &icon).map_err(|error| error.to_string())?;
    tray.set_tooltip(&format!("{} — nhấp để mở", crate::APP_TITLE));
    let multiple_monitors = crate::winutil::monitors().len() >= 2;
    tray.set_menu(&menu(multiple_monitors, false));
    *BALLOON_BUS
        .get_or_init(|| std::sync::Mutex::new(Weak::new()))
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Arc::downgrade(&bus);
    Ok(DesktopTray {
        tray,
        bus,
        multiple_monitors: Cell::new(multiple_monitors),
        contacts_checked: Cell::new(false),
    })
}

impl DesktopTray {
    pub fn set_notifications_enabled(&self, enabled: bool) {
        self.tray.set_tooltip(&format!("{} — thông báo {} — Ctrl+Shift+M", crate::APP_TITLE, if enabled { "bật" } else { "tạm tắt" }));
    }

    /// Sync the tray "Danh bạ" ✓ with the panel lifecycle. Temporary hide
    /// keeps the checkmark; × / tray toggle-close clears it.
    pub fn set_contacts_checked(&self, checked: bool) {
        if self.contacts_checked.replace(checked) != checked {
            self.tray.set_menu(&menu(self.multiple_monitors.get(), checked));
        }
    }

    /// Register the app waker before draining; queued pre-registration events
    /// remain available. Safe to repeat from every App::update.
    pub fn wake_with(&self, waker: cpui::Waker) {
        self.tray.wake_with(waker);
    }

    /// Call before draining Bus in App::update, including while no window is open.
    pub fn poll(&self) {
        let multiple_monitors = crate::winutil::monitors().len() >= 2;
        if self.multiple_monitors.replace(multiple_monitors) != multiple_monitors {
            self.tray.set_menu(&menu(
                multiple_monitors,
                self.contacts_checked.get(),
            ));
        }
        for event in self.tray.events() {
            if let Some(message) = app_message(event) {
                self.bus.push(message);
            }
        }
    }
}

pub fn notify_connected() -> bool {
    let Some(bus) = BALLOON_BUS.get().and_then(|bus| {
        bus.lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .upgrade()
    }) else {
        return false;
    };
    balloon::notify(bus)
}

fn tray_bitmap() -> Result<Bitmap, String> {
    let icon = crate::app_icon::window_icon_rgba(32)
        .ok_or_else(|| "Không đọc được biểu tượng khay nhúng.".to_string())?;
    Bitmap::from_rgba(icon.width, icon.height, icon.rgba)
        .ok_or_else(|| "Biểu tượng khay không hợp lệ.".to_string())
}

fn menu(multiple_monitors: bool, contacts_checked: bool) -> TrayMenu {
    TrayMenu::new()
        .item(TrayItem::new("version", crate::APP_TITLE).disabled(true))
        .separator()
        .item(TrayItem::new(DEMO, "Thử thông báo"))
        .item(TrayItem::new(NEXT_MONITOR, "Chuyển màn hình thông báo").disabled(!multiple_monitors))
        .item(TrayItem::new(OPEN, "Mở Zalo Toast"))
        .item(TrayItem::new(CONTACTS, "Danh bạ").checked(contacts_checked))
        .item(TrayItem::new(UPDATE, "Kiểm tra cập nhật"))
        .item(TrayItem::new(CHANGELOG, "Nhật ký thay đổi"))
        .separator()
        .item(TrayItem::new(QUIT, "Thoát"))
}

fn app_message(event: TrayEvent) -> Option<AppMsg> {
    match event {
        TrayEvent::Clicked => Some(AppMsg::TrayOpen),
        TrayEvent::Menu(id) => match id.as_str() {
            OPEN => Some(AppMsg::TrayOpen),
            CONTACTS => Some(AppMsg::Contacts),
            DEMO => Some(AppMsg::TrayDemo),
            UPDATE => Some(AppMsg::TrayCheckUpdate),
            CHANGELOG => Some(AppMsg::TrayChangelog),
            NEXT_MONITOR => Some(AppMsg::TrayNextMonitor),
            QUIT => Some(AppMsg::TrayQuit),
            _ => None,
        },
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpui_events_keep_all_existing_app_actions() {
        assert!(matches!(
            app_message(TrayEvent::Clicked),
            Some(AppMsg::TrayOpen)
        ));
        for (id, expected) in [
            (OPEN, 0),
            (DEMO, 1),
            (UPDATE, 2),
            (NEXT_MONITOR, 3),
            (QUIT, 4),
            (CONTACTS, 5),
            (CHANGELOG, 6),
        ] {
            let message = app_message(TrayEvent::Menu(id.into())).unwrap();
            let actual = match message {
                AppMsg::TrayOpen => 0,
                AppMsg::TrayDemo => 1,
                AppMsg::TrayCheckUpdate => 2,
                AppMsg::TrayNextMonitor => 3,
                AppMsg::TrayQuit => 4,
                AppMsg::Contacts => 5,
                AppMsg::TrayChangelog => 6,
                _ => panic!("unexpected tray action"),
            };
            assert_eq!(actual, expected);
        }
        assert!(app_message(TrayEvent::Menu("version".into())).is_none());
        assert!(app_message(TrayEvent::Menu("unknown".into())).is_none());
    }

    #[test]
    fn monitor_availability_changes_only_menu_state() {
        assert_ne!(menu(false, false), menu(true, false));
        assert_eq!(menu(false, false), menu(false, false));
    }

    #[test]
    fn contacts_item_is_checked_only_when_panel_is_logically_open() {
        // The tray menu carries the ✓ marker through TrayItem::checked; the
        // open/close state comes from contacts_panel_state::PanelState.
        let unchecked = menu(false, false);
        let checked = menu(false, true);
        assert_ne!(unchecked, checked);
        assert!(format!("{checked:?}").contains("Danh bạ"));
        assert_ne!(format!("{unchecked:?}"), format!("{checked:?}"));
    }

    #[test]
    fn bitmap_uses_embedded_rgba_artwork() {
        let bitmap = tray_bitmap().unwrap();
        let source = crate::app_icon::window_icon_rgba(32).unwrap();
        assert_eq!(bitmap.size(), (32, 32));
        assert_eq!(bitmap.rgba(), source.rgba.as_slice());
    }
}