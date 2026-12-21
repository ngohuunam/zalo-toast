//! CPUI owns the tray icon, menu, event queue and the startup system
//! notification. Keep DesktopTray on the application thread for the lifetime
//! of the background application. Phase B replaced the Win32
//! Shell_NotifyIconW balloon (and its temporary second tray icon) with
//! `cpui_notify::Notifications`: the pinned cpui-desktop API exposes no
//! balloon or HWND, while CPUI's native notification crate posts a Windows
//! toast and reports the click back to `App::update`.

use std::cell::Cell;
use std::sync::Arc;
#[cfg(windows)]
use std::sync::OnceLock;

use cpui::Bitmap;
use cpui_desktop::{Tray, TrayEvent, TrayItem, TrayMenu};

use zrust_notify_cpui::conn_status::ConnState;

use crate::app::{AppMsg, Bus};
use zrust_notify_cpui::tray_text;

const APP_ID: &str = "com.deeix.zalo-toast";
const OPEN: &str = "open";
const CONTACTS: &str = "contacts";
const DEMO: &str = "demo";
const UPDATE: &str = "update";
const NEXT_MONITOR: &str = "next-monitor";
const QUIT: &str = "quit";
const CHANGELOG: &str = "changelog";

// notify_connected is called by existing connection handling, not necessarily
// while borrowing DesktopTray.
#[cfg(windows)]
const CONNECTED_NOTIFICATION: &str = "startup-connected";

/// Native notification handle, created once from `App::update` with the app
/// waker so a click requests a frame. `None` = the service is unavailable.
#[cfg(windows)]
static NOTIFICATIONS: OnceLock<Option<cpui_notify::Notifications>> = OnceLock::new();

pub struct DesktopTray {
    tray: Tray,
    bus: Arc<Bus>,
    multiple_monitors: Cell<bool>,
    contacts_enabled: Cell<bool>,
    /// Last connection state applied to the tray icon/tooltip.
    connection: Cell<ConnState>,
    /// None = startup default tooltip (click hint); Some = notification
    /// toggle known (bật / tạm tắt + Ctrl+Shift+M).
    notifications: Cell<Option<bool>>,
}

/// Menu item label is always "Danh bạ"; ✓ is the background-run toggle:
/// ✓ = enabled/running in background (panel hidden or visible), no ✓ = off.
pub fn contacts_item(enabled: bool) -> (&'static str, bool) {
    ("Danh bạ", enabled)
}

/// Tooltip = app title/version plus the short connection-state label so the
/// tray state is readable as text, not colour alone.
fn merged_tooltip(state: ConnState, _notifications: Option<bool>) -> String {
    format!("{} · {}", crate::APP_TITLE, state.label_vi())
}

/// Construct on the app thread and retain the result in the application.
/// On Windows the pinned backend starts its own message pump, so construction
/// before the CPUI runner is supported. Other platforms may require App::update.
pub fn start(bus: Arc<Bus>, initial: ConnState) -> Result<DesktopTray, String> {
    let icon = tray_bitmap_for(initial)?;
    let tray = Tray::new(APP_ID, &icon).map_err(|error| error.to_string())?;
    tray.set_tooltip(&merged_tooltip(initial, None));
    let multiple_monitors = crate::winutil::monitors().len() >= 2;
    tray.set_menu(&menu(multiple_monitors, false));
    Ok(DesktopTray {
        tray,
        bus,
        multiple_monitors: Cell::new(multiple_monitors),
        contacts_enabled: Cell::new(false),
        connection: Cell::new(initial),
        notifications: Cell::new(None),
    })
}

impl DesktopTray {
    pub fn set_notifications_enabled(&self, enabled: bool) {
        self.notifications.set(Some(enabled));
        self.tray
            .set_tooltip(&merged_tooltip(self.connection.get(), Some(enabled)));
    }

    /// Swap the tray icon to the state's variant and refresh the tooltip
    /// (state label + existing click/toggle information). Called on every
    /// connection-state transition, not only at startup.
    pub fn set_connection_state(&self, state: ConnState) {
        if self.connection.replace(state) == state {
            return;
        }
        match tray_bitmap_for(state) {
            Ok(bitmap) => self.tray.set_icon(&bitmap),
            Err(error) => self.bus.push(AppMsg::StatusLine(format!(
                "Không đổi được biểu tượng khay: {error}"
            ))),
        }
        self.tray
            .set_tooltip(&merged_tooltip(state, self.notifications.get()));
    }

    /// Sync the tray "Danh bạ" ✓ with background-run (enabled = true when the
    /// panel is hidden or visible; false when fully off).
    pub fn set_contacts_enabled(&self, enabled: bool) {
        if self.contacts_enabled.replace(enabled) != enabled {
            self.tray.set_menu(&menu(self.multiple_monitors.get(), enabled));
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
                self.contacts_enabled.get(),
            ));
        }
        for event in self.tray.events() {
            if let Some(message) = app_message(event) {
                self.bus.push(message);
            }
        }
    }
}

/// Creates the native notification service once with the app waker so a click
/// requests a frame. Call from `App::update`; later calls are no-ops.
#[cfg(windows)]
pub fn init_notifications(waker: cpui::Waker) {
    let _ = NOTIFICATIONS.get_or_init(|| cpui_notify::Notifications::new(crate::APP_TITLE, waker).ok());
}

#[cfg(windows)]
pub const CONNECTED_NOTIFICATION_TEXT: &str =
    "Đã tự kết nối thành công từ .env. Ứng dụng đang chạy nền.";

/// Posts the startup "connected from .env" notice through CPUI's native
/// system notification (Windows toast). Returns false when the notification
/// service is unavailable or the notification is refused, so the caller can
/// surface the failure.
#[cfg(windows)]
pub fn notify_connected() -> bool {
    let Some(Some(notifications)) = NOTIFICATIONS.get() else {
        return false;
    };
    notifications
        .send(
            CONNECTED_NOTIFICATION,
            cpui_notify::Notification::new(crate::APP_TITLE)
                .body(CONNECTED_NOTIFICATION_TEXT)
                .show_in_front(true),
        )
        .is_ok()
}

/// Keys of notifications the user clicked since the last call; a clicked
/// startup notice is removed from the notification center.
#[cfg(windows)]
pub fn take_notification_clicks() -> Vec<String> {
    let Some(Some(notifications)) = NOTIFICATIONS.get() else {
        return Vec::new();
    };
    let clicked = notifications.clicked();
    for key in &clicked {
        notifications.remove(key);
    }
    clicked
}

#[cfg(not(windows))]
pub fn init_notifications(_waker: cpui::Waker) {}

#[cfg(not(windows))]
pub fn notify_connected() -> bool {
    false
}

#[cfg(not(windows))]
pub fn take_notification_clicks() -> Vec<String> {
    Vec::new()
}

/// Map the four connection states to the four icon variants.
pub fn connection_icon(state: ConnState) -> crate::app_icon::ConnectionIcon {
    use crate::app_icon::ConnectionIcon as Icon;
    match state {
        ConnState::Connected => Icon::Green,
        ConnState::Connecting => Icon::Yellow,
        ConnState::Disconnected => Icon::Red,
        ConnState::Off => Icon::Gray,
    }
}

fn tray_bitmap_for(state: ConnState) -> Result<Bitmap, String> {
    let icon = crate::app_icon::connection_icon_rgba(connection_icon(state), 32)
        .ok_or_else(|| "Không đọc được biểu tượng khay nhúng.".to_string())?;
    Bitmap::from_rgba(icon.width, icon.height, icon.rgba)
        .ok_or_else(|| "Biểu tượng khay không hợp lệ.".to_string())
}

fn menu(multiple_monitors: bool, contacts_enabled: bool) -> TrayMenu {
    TrayMenu::new()
        .item(TrayItem::new("version", crate::APP_TITLE).disabled(true))
        .separator()
        .item(TrayItem::new(DEMO, "Thử thông báo"))
        .item(TrayItem::new(NEXT_MONITOR, "Chuyển màn hình thông báo").disabled(!multiple_monitors))
        .item(TrayItem::new(OPEN, "Mở Zalo Toast"))
        .item(TrayItem::new(CONTACTS, "Danh bạ").checked(contacts_enabled))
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
    fn tray_connection_icon_matches_each_conn_state() {
        use crate::app_icon::ConnectionIcon as Icon;
        let cases = [
            (ConnState::Connected, Icon::Green),
            (ConnState::Connecting, Icon::Yellow),
            (ConnState::Disconnected, Icon::Red),
            (ConnState::Off, Icon::Gray),
        ];
        for (state, expected) in cases {
            assert_eq!(connection_icon(state), expected, "{state:?}");
        }
    }

    #[test]
    fn tray_tooltip_shows_state_words_and_version_for_every_state() {
        for state in ConnState::ALL {
            for notifications in [None, Some(true), Some(false)] {
                let tip = merged_tooltip(state, notifications);
                assert!(tip.contains(crate::APP_TITLE), "{state:?} {tip}");
                assert!(tip.contains(state.label_vi()), "{state:?} {tip}");
            }
        }
    }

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
    fn contacts_item_label_is_fixed_and_checkmark_toggles_background_run() {
        // Menu Debug directly: label always "Danh bạ", ✓ = background running.
        let off = format!("{:?}", menu(false, false));
        assert!(
            off.contains(r#"id: "contacts", label: "Danh bạ", checked: Some(false)"#),
            "off menu: {off}"
        );
        let on = format!("{:?}", menu(false, true));
        assert!(
            on.contains(r#"id: "contacts", label: "Danh bạ", checked: Some(true)"#),
            "on menu: {on}"
        );
        assert!(!off.contains("Mở danh bạ"));
        assert!(!on.contains("Hiện danh bạ"));
        assert!(!on.contains("Đóng danh bạ"));

        // Contacts stays right below "Mở Zalo Toast"; rest of order intact.
        let ids = [
            r#"id: "version""#,
            r#"id: "demo""#,
            r#"id: "next-monitor""#,
            r#"id: "open""#,
            r#"id: "contacts""#,
            r#"id: "update""#,
            r#"id: "changelog""#,
            r#"id: "quit""#,
        ];
        let positions: Vec<usize> = ids
            .iter()
            .map(|id| on.find(id).unwrap_or_else(|| panic!("missing {id} in {on}")))
            .collect();
        assert!(positions.windows(2).all(|w| w[0] < w[1]), "order: {positions:?}");

        // ✓ from PanelState = background running; toggle flips + persists.
        let mut state = crate::contacts_panel_state::PanelState::from_persisted(true);
        assert_eq!(contacts_item(state.tray_checked()), ("Danh bạ", false));
        let turn_on = state.tray_toggle();
        assert_eq!(turn_on.persist, Some(false));
        assert_eq!(turn_on.effect, crate::contacts_panel_state::Effect::ShowBubble);
        assert_eq!(turn_on.load, false);
        assert_eq!(contacts_item(state.tray_checked()), ("Danh bạ", true));
        assert_eq!(
            state.mode(),
            crate::contacts_panel_state::Mode::Hidden,
            "tray ON shows the bubble immediately (background run + ✓)"
        );
        let open = state.bubble_clicked().unwrap();
        assert_eq!(open.effect, crate::contacts_panel_state::Effect::Open);
        assert_eq!(state.mode(), crate::contacts_panel_state::Mode::Open);
        let collapse = state.hide_panel().unwrap();
        assert_eq!(collapse.effect, crate::contacts_panel_state::Effect::Collapse);
        assert_eq!(state.mode(), crate::contacts_panel_state::Mode::Hidden);
        assert_eq!(contacts_item(state.tray_checked()), ("Danh bạ", true));
        let turn_off = state.tray_toggle();
        assert_eq!(turn_off.persist, Some(true));
        assert_eq!(contacts_item(state.tray_checked()), ("Danh bạ", false));
    }

    #[test]
    fn left_click_opens_app_and_menu_contacts_is_the_toggle() {
        // Left-click stays TrayOpen (main app); the menu contacts item is the
        // one that maps to the state-labelled toggle.
        assert!(matches!(
            app_message(TrayEvent::Clicked),
            Some(AppMsg::TrayOpen)
        ));
        assert!(matches!(
            app_message(TrayEvent::Menu(CONTACTS.into())),
            Some(AppMsg::Contacts)
        ));
    }

    #[test]
    fn bitmap_uses_embedded_rgba_artwork() {
        let bitmap = tray_bitmap_for(ConnState::Off).unwrap();
        let source = crate::app_icon::connection_icon_rgba(crate::app_icon::ConnectionIcon::Gray, 32).unwrap();
        assert_eq!(bitmap.size(), (32, 32));
        assert_eq!(bitmap.rgba(), source.rgba.as_slice());
    }

    #[test]
    fn every_connection_state_selects_a_distinct_icon_bitmap() {
        let bitmaps: Vec<Vec<u8>> = ConnState::ALL
            .iter()
            .map(|state| {
                let bitmap = tray_bitmap_for(*state).unwrap();
                assert_eq!(bitmap.size(), (32, 32));
                bitmap.rgba().to_vec()
            })
            .collect();
        for (i, a) in bitmaps.iter().enumerate() {
            for (j, b) in bitmaps.iter().enumerate().skip(i + 1) {
                assert_ne!(a, b, "states {:?} and {:?} must differ", ConnState::ALL[i], ConnState::ALL[j]);
            }
        }
    }

    #[test]
    fn connection_state_maps_to_expected_icon_variant_and_version_only_tooltip() {
        use crate::app_icon::ConnectionIcon as Icon;
        for (state, icon) in [
            (ConnState::Connected, Icon::Green),
            (ConnState::Connecting, Icon::Yellow),
            (ConnState::Disconnected, Icon::Red),
            (ConnState::Off, Icon::Gray),
        ] {
            assert_eq!(connection_icon(state), icon);
            for notifications in [None, Some(true), Some(false)] {
                assert_eq!(
                    merged_tooltip(state, notifications),
                    format!("{} · {}", crate::APP_TITLE, state.label_vi())
                );
            }
            let _ = tray_text::tooltip;
        }
    }
}