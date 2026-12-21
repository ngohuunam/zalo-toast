//! Connection-state model for the dynamic tray icon.
//!
//! The four icon variants mirror the owner's colour rule:
//!   green  = connected (live/up)
//!   yellow = connecting / reconnecting / stream silent / node health down
//!   red    = disconnected (link down, auth denied, connection error, needs login)
//!   gray   = off / not running / not configured
//!
//! Every input maps an existing engine/app signal (no invented state):
//! session status strings from `engine::STATUS_*`, node health states
//! (`HealthUpdate.state`), and QR-login phases (`LoginUpdate.phase`).

use crate::engine::{
    STATUS_CONNECTED, STATUS_CONNECTING, STATUS_RECONNECTING, STATUS_STREAM_SILENT,
};

/// One of the four icon colours/states.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ConnState {
    /// Green: app↔node stream is live, node Zalo health not down. Non-blocking
    /// warnings are shown in the chat banner/details, never by forcing yellow.
    Connected,
    /// Yellow: startup before first status, connecting, reconnecting, stream
    /// silent, or node Zalo health `down` (retrying).
    Connecting,
    /// Red: terminal link failure, auth denied, session needs login, login error.
    Disconnected,
    /// Gray: app off / not configured / user disconnected cleanly.
    #[default]
    Off,
}

impl ConnState {
    pub const ALL: [ConnState; 4] = [
        ConnState::Connected,
        ConnState::Connecting,
        ConnState::Disconnected,
        ConnState::Off,
    ];

    /// Short Vietnamese label used in the tray tooltip.
    pub fn label_vi(self) -> &'static str {
        match self {
            ConnState::Connected => "Đã nối",
            ConnState::Connecting => "Đang nối",
            ConnState::Disconnected => "Mất nối",
            ConnState::Off => "Tắt",
        }
    }

    /// Colour word for docs/render labels.
    pub fn color_vi(self) -> &'static str {
        match self {
            ConnState::Connected => "xanh",
            ConnState::Connecting => "vàng",
            ConnState::Disconnected => "đỏ",
            ConnState::Off => "xám",
        }
    }
}

/// Fine-grained stream phase shown by the chat window header/banner.
///
/// Unlike the tray-colour [`LinkPhase`] (which keeps both retry causes yellow),
/// this preserves the exact engine status distinction requested by the owner:
/// `Connected` (live stream), `StreamSilent` (`STATUS_STREAM_SILENT` — 45s
/// watchdog fired, no bytes), `Reconnecting` (`STATUS_RECONNECTING` — explicit
/// retry/backoff), and `Offline` (startup/stopped/other non-connected status).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum StreamLink {
    #[default]
    Offline,
    Connected,
    StreamSilent,
    Reconnecting,
}

impl StreamLink {
    /// Classify an engine status string without inventing a state: only the
    /// existing `engine::STATUS_*` tails/values map to a live/retry variant.
    pub fn from_engine_status(status: &str) -> Self {
        if status.ends_with(STATUS_CONNECTED) {
            Self::Connected
        } else if status == STATUS_STREAM_SILENT {
            Self::StreamSilent
        } else if status == STATUS_RECONNECTING {
            Self::Reconnecting
        } else {
            Self::Offline
        }
    }

    /// Short header label (text, never colour-only).
    pub fn header_label(self) -> &'static str {
        match self {
            Self::Connected => "đã nối",
            Self::StreamSilent => "im lặng",
            Self::Reconnecting => "nối lại",
            Self::Offline => "mất nối",
        }
    }

    /// One-line banner copy for non-live states; `None` only while live.
    pub fn banner_text(self) -> Option<&'static str> {
        match self {
            Self::Connected => None,
            Self::StreamSilent => {
                Some("Luồng im lặng — chưa có dữ liệu từ node, vẫn xem lịch sử trong RAM")
            }
            Self::Reconnecting => {
                Some("Đang kết nối lại node — thử lại theo backoff, vẫn xem lịch sử trong RAM")
            }
            Self::Offline => Some("Mất kết nối node — vẫn xem lịch sử trong RAM"),
        }
    }

    pub fn is_connected(self) -> bool {
        matches!(self, Self::Connected)
    }
}

/// App↔node session phase derived from `engine::STATUS_*` strings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum LinkPhase {
    /// No session / cleanly stopped / disconnected by the user.
    #[default]
    Idle,
    /// Preflight or SSE opening (`STATUS_CONNECTING`).
    Connecting,
    /// Exact `STATUS_CONNECTED` (healthy live stream).
    Live,
    /// `STATUS_CONNECTED` with the degraded-bus warning prefix.
    Degraded,
    /// `STATUS_RECONNECTING` or `STATUS_STREAM_SILENT` (engine retrying).
    Retrying,
    /// Session run ended with a terminal error (`RunEnded(Some(err))`).
    Failed,
}

/// Node-published Zalo connection health (`HealthUpdate.state`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum HealthPhase {
    #[default]
    Unknown,
    Up,
    Down,
    NeedsLogin,
}

/// Node QR-login phase (`LoginUpdate.phase`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum LoginPhase {
    #[default]
    None,
    Pending,
    Success,
    Failed,
}

/// Tracks the last real signal of each family and resolves the icon state.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct ConnectionTracker {
    pub link: LinkPhase,
    pub health: HealthPhase,
    pub login: LoginPhase,
    /// Distinguishes silent stream vs explicit reconnect while `link` stays
    /// `Retrying` (tray stays yellow for both). Derived from engine status.
    pub stream: StreamLink,
    /// A non-blocking warning is present (degraded-bus or unfit-satellite).
    /// Informational only: warnings are surfaced by the chat banner/details
    /// and never turn a healthy live tray dot yellow.
    pub degraded: bool,
}

impl ConnectionTracker {
    /// Fresh tracker: no connection attempt yet → Off (gray).
    pub fn new() -> Self {
        Self::default()
    }

    /// Record an engine session status string. Returns true when recognized.
    pub fn apply_status(&mut self, status: &str) -> bool {
        if status.ends_with(STATUS_CONNECTED) {
            // A warning prefix (degraded bus or unfit/overlay warning) is
            // non-blocking: the stream is live and the tray stays green.
            self.degraded = status != STATUS_CONNECTED;
            self.link = LinkPhase::Live;
            self.stream = StreamLink::Connected;
            return true;
        }
        if status == STATUS_CONNECTING || status.ends_with(STATUS_CONNECTING) {
            self.link = LinkPhase::Connecting;
            self.stream = StreamLink::Offline;
            return true;
        }
        if status == STATUS_RECONNECTING || status == STATUS_STREAM_SILENT {
            self.link = LinkPhase::Retrying;
            self.stream = StreamLink::from_engine_status(status);
            return true;
        }
        false
    }

    /// Record a node health state. Returns true when recognized.
    pub fn apply_health(&mut self, state: &str) -> bool {
        match state {
            "up" => self.health = HealthPhase::Up,
            "down" => self.health = HealthPhase::Down,
            "needs_login" => self.health = HealthPhase::NeedsLogin,
            _ => return false,
        }
        true
    }

    /// Record a QR-login phase. Returns true when recognized.
    pub fn apply_login(&mut self, phase: &str) -> bool {
        match phase {
            "qr" | "scanned" | "confirmed" => self.login = LoginPhase::Pending,
            "success" => self.login = LoginPhase::Success,
            "error" | "expired" => self.login = LoginPhase::Failed,
            _ => return false,
        }
        true
    }

    /// Reset link signal when a new connection attempt starts.
    pub fn begin_connect(&mut self) {
        self.link = LinkPhase::Connecting;
        self.stream = StreamLink::Offline;
        self.health = HealthPhase::Unknown;
        self.login = LoginPhase::None;
        self.degraded = false;
    }

    /// Update the non-blocking warning flag directly (the app's refreshed
    /// manifest snapshot can change before the next engine status line).
    pub fn set_warning(&mut self, warning: bool) {
        self.degraded = warning;
    }

    /// Reset everything when no connection exists (startup without config,
    /// clean disconnect).
    pub fn reset_off(&mut self) {
        *self = Self::default();
    }

    /// Terminal session end: the run stopped for good with an error.
    pub fn end_failed(&mut self) {
        self.link = LinkPhase::Failed;
        self.stream = StreamLink::Offline;
        self.health = HealthPhase::Unknown;
        self.login = LoginPhase::None;
        self.degraded = false;
    }

    /// Fine-grained UI stream state for the current link signal.
    pub fn stream_link(&self) -> StreamLink {
        self.stream
    }

    /// Resolve the four-colour state from the recorded signals.
    ///
    /// Priority: auth/session failure (red) > node health needs_login (red) >
    /// health down (yellow) > live stream (green, even with non-blocking
    /// warnings) > login failure (red) > in-progress connecting/retry/login
    /// (yellow) > off (gray).
    pub fn resolve(&self) -> ConnState {
        if self.health == HealthPhase::NeedsLogin || self.link == LinkPhase::Failed {
            return ConnState::Disconnected;
        }
        if self.health == HealthPhase::Down {
            return ConnState::Connecting;
        }
        if matches!(self.link, LinkPhase::Live | LinkPhase::Degraded) {
            return ConnState::Connected;
        }
        if self.login == LoginPhase::Failed {
            return ConnState::Disconnected;
        }
        if matches!(self.link, LinkPhase::Connecting | LinkPhase::Retrying)
            || matches!(self.login, LoginPhase::Pending | LoginPhase::Success)
        {
            return ConnState::Connecting;
        }
        ConnState::Off
    }
}

/// Tray tooltip carries the app title/version plus the short Vietnamese
/// connection-state label (e.g. "Zalo Toast v0.1.43 · Đã nối"), so the state
/// is readable as text, not colour alone.
pub fn tray_tooltip(title: &str, state: ConnState, _notifications: Option<bool>) -> String {
    format!("{title} · {}", state.label_vi())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_conn_state_has_label_and_colour() {
        let pairs: Vec<(ConnState, &str, &str)> = ConnState::ALL
            .iter()
            .map(|s| (*s, s.label_vi(), s.color_vi()))
            .collect();
        assert_eq!(
            pairs,
            vec![
                (ConnState::Connected, "Đã nối", "xanh"),
                (ConnState::Connecting, "Đang nối", "vàng"),
                (ConnState::Disconnected, "Mất nối", "đỏ"),
                (ConnState::Off, "Tắt", "xám"),
            ]
        );
    }

    #[test]
    fn engine_status_strings_map_to_expected_phases_and_colors() {
        let cases = [
            (STATUS_CONNECTED, LinkPhase::Live, ConnState::Connected),
            (STATUS_CONNECTING, LinkPhase::Connecting, ConnState::Connecting),
            (STATUS_RECONNECTING, LinkPhase::Retrying, ConnState::Connecting),
            (STATUS_STREAM_SILENT, LinkPhase::Retrying, ConnState::Connecting),
        ];
        for (status, phase, color) in cases {
            let mut t = ConnectionTracker::new();
            assert!(t.apply_status(status), "unrecognized status {status:?}");
            assert_eq!(t.link, phase, "{status:?}");
            assert_eq!(t.resolve(), color, "{status:?}");
        }
        // Degraded prefix on the connected status is non-blocking: live stays green.
        let degraded = format!("Node báo tình trạng luồng tin đang suy giảm. {STATUS_CONNECTED}");
        let mut t = ConnectionTracker::new();
        assert!(t.apply_status(&degraded));
        assert_eq!(t.link, LinkPhase::Live);
        assert!(t.degraded, "degraded/warning prefix is recorded as informational");
        assert_eq!(t.resolve(), ConnState::Connected, "non-blocking warning keeps live green");
        // Unknown sentence is not invented into a state.
        assert!(!t.apply_status("Một trạng thái lạ"));
        assert_eq!(t.link, LinkPhase::Live);
    }

    #[test]
    fn health_states_map_to_expected_colors() {
        for (state, phase, color) in [
            ("up", HealthPhase::Up, ConnState::Off), // alone, no live link → still Off
            ("down", HealthPhase::Down, ConnState::Connecting),
            ("needs_login", HealthPhase::NeedsLogin, ConnState::Disconnected),
        ] {
            let mut t = ConnectionTracker::new();
            assert!(t.apply_health(state));
            assert_eq!(t.health, phase);
            assert_eq!(t.resolve(), color, "health {state}");
        }
        let mut t = ConnectionTracker::new();
        assert!(!t.apply_health("bogus"));
        assert_eq!(t.health, HealthPhase::Unknown);
    }

    #[test]
    fn login_phases_map_to_expected_colors() {
        for phase in ["qr", "scanned", "confirmed"] {
            let mut t = ConnectionTracker::new();
            assert!(t.apply_login(phase));
            assert_eq!(t.login, LoginPhase::Pending);
            assert_eq!(t.resolve(), ConnState::Connecting, "{phase}");
        }
        let mut t = ConnectionTracker::new();
        assert!(!t.apply_login("yes")); // unknown ignored
        assert_eq!(t.login, LoginPhase::None);
        assert!(t.apply_login("success"));
        assert_eq!(t.resolve(), ConnState::Connecting);
        assert!(t.apply_login("error"));
        assert_eq!(t.login, LoginPhase::Failed);
        assert_eq!(t.resolve(), ConnState::Disconnected);
        let mut t = ConnectionTracker::new();
        assert!(t.apply_login("expired"));
        assert_eq!(t.resolve(), ConnState::Disconnected);
    }

    #[test]
    fn transitions_reach_all_four_colors() {
        let mut t = ConnectionTracker::new();
        // Startup before any status: no attempt → Off; with attempt → yellow.
        assert_eq!(t.resolve(), ConnState::Off);
        t.begin_connect();
        assert_eq!(t.resolve(), ConnState::Connecting);
        t.apply_status(STATUS_CONNECTED);
        assert_eq!(t.resolve(), ConnState::Connected);
        t.apply_status(STATUS_RECONNECTING);
        assert_eq!(t.resolve(), ConnState::Connecting);
        t.end_failed();
        assert_eq!(t.resolve(), ConnState::Disconnected);
        t.reset_off();
        assert_eq!(t.resolve(), ConnState::Off);
    }

    #[test]
    fn priority_rules_cross_families() {
        // Live link + health down → yellow (node Zalo reconnecting).
        let mut t = ConnectionTracker::new();
        t.link = LinkPhase::Live;
        t.health = HealthPhase::Down;
        assert_eq!(t.resolve(), ConnState::Connecting);
        // Live link + needs_login → red.
        t.health = HealthPhase::NeedsLogin;
        assert_eq!(t.resolve(), ConnState::Disconnected);
        // Live link + health up → green.
        t.health = HealthPhase::Up;
        assert_eq!(t.resolve(), ConnState::Connected);
        // A live link stays green even with a non-blocking warning.
        t.health = HealthPhase::Unknown;
        t.link = LinkPhase::Degraded;
        assert_eq!(t.resolve(), ConnState::Connected);
        t.set_warning(false);
        t.link = LinkPhase::Live;
        assert_eq!(t.resolve(), ConnState::Connected);
        // Live link ignores a stale login failure: link still proves live.
        t.link = LinkPhase::Live;
        t.login = LoginPhase::Failed;
        assert_eq!(t.resolve(), ConnState::Connected);
        // Terminal link failure is red even with health up.
        t.link = LinkPhase::Failed;
        t.health = HealthPhase::Up;
        assert_eq!(t.resolve(), ConnState::Disconnected);
    }

    #[test]
    fn tooltip_has_state_label_and_version_for_all_states_and_notification_flags() {
        for state in ConnState::ALL {
            for notifications in [None, Some(true), Some(false)] {
                assert_eq!(
                    tray_tooltip("Zalo Toast v0.1.36", state, notifications),
                    format!("Zalo Toast v0.1.36 · {}", state.label_vi())
                );
            }
        }
    }

    #[test]
    fn tray_state_mapping_and_tooltip_follow_current_connection() {
        let mut tracker = ConnectionTracker::new();
        assert_eq!(tracker.resolve(), ConnState::Off);

        assert!(tracker.apply_status(STATUS_CONNECTING));
        assert_eq!(tracker.resolve(), ConnState::Connecting);
        assert!(tracker.apply_status(STATUS_STREAM_SILENT));
        assert_eq!(tracker.resolve(), ConnState::Connecting);
        assert!(tracker.apply_status(STATUS_RECONNECTING));
        assert_eq!(tracker.resolve(), ConnState::Connecting);

        assert!(tracker.apply_status(STATUS_CONNECTED));
        tracker.set_warning(false);
        assert_eq!(tracker.resolve(), ConnState::Connected);
        let tooltip = tray_tooltip("Zalo Toast v0.1.43", tracker.resolve(), None);
        assert!(tooltip.contains("Zalo Toast v0.1.43"), "{tooltip}");
        assert!(tooltip.contains("Đã nối"), "{tooltip}");

        tracker.apply_status(STATUS_RECONNECTING);
        tracker.end_failed();
        assert_eq!(tracker.resolve(), ConnState::Disconnected);
    }

    #[test]
    fn tray_state_mapping_reaches_green_without_warning_and_red_after_failure() {
        let mut tracker = ConnectionTracker::new();
        tracker.apply_status(STATUS_CONNECTING);
        assert_eq!(tracker.resolve(), ConnState::Connecting);
        tracker.apply_status(STATUS_STREAM_SILENT);
        assert_eq!(tracker.resolve(), ConnState::Connecting);
        tracker.apply_status(STATUS_CONNECTED);
        tracker.set_warning(false);
        assert_eq!(tracker.resolve(), ConnState::Connected);
        tracker.begin_connect();
        tracker.end_failed();
        assert_eq!(tracker.resolve(), ConnState::Disconnected);
        tracker.reset_off();
        assert_eq!(tracker.resolve(), ConnState::Off);
    }

    #[test]
    fn live_connected_with_nonblocking_warning_stays_green() {
        let mut tracker = ConnectionTracker::new();
        tracker.begin_connect();
        tracker.apply_health("up");
        let warning_connected =
            format!("Node báo tình trạng luồng tin đang suy giảm. {STATUS_CONNECTED}");
        assert!(tracker.apply_status(&warning_connected));
        assert_eq!(
            tracker.resolve(),
            ConnState::Connected,
            "a live node with a non-blocking warning must keep the connected green dot"
        );
    }

    #[test]
    fn tray_state_transition_sequence_gray_yellow_green_yellow_green_red_gray() {
        let mut t = ConnectionTracker::new();
        let mut seen = vec![t.resolve()];
        t.apply_status(STATUS_CONNECTING);
        seen.push(t.resolve());
        t.apply_status(STATUS_CONNECTED);
        seen.push(t.resolve());
        t.apply_health("down");
        seen.push(t.resolve());
        t.apply_health("up");
        seen.push(t.resolve());
        t.apply_health("needs_login");
        seen.push(t.resolve());
        t.reset_off();
        seen.push(t.resolve());
        assert_eq!(seen, vec![
            ConnState::Off, ConnState::Connecting, ConnState::Connected,
            ConnState::Connecting, ConnState::Connected,
            ConnState::Disconnected, ConnState::Off,
        ]);
    }
}
