//! Connection-state model for the dynamic tray icon.
//!
//! The four icon variants mirror the owner's colour rule:
//!   green  = connected (live/up)
//!   yellow = connecting / reconnecting / degraded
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
    /// Green: app↔node stream is live and not degraded, node Zalo health not down.
    Connected,
    /// Yellow: startup before first status, connecting, reconnecting, stream
    /// silent, degraded preflight/stream, or node Zalo health `down` (retrying).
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
}

impl ConnectionTracker {
    /// Fresh tracker: no connection attempt yet → Off (gray).
    pub fn new() -> Self {
        Self::default()
    }

    /// Record an engine session status string. Returns true when recognized.
    pub fn apply_status(&mut self, status: &str) -> bool {
        if status.ends_with(STATUS_CONNECTED) {
            // The engine prefixes STATUS_CONNECTED with the degraded-bus
            // warning when the node preflight verdict was `degraded`.
            self.link = if status == STATUS_CONNECTED {
                LinkPhase::Live
            } else {
                LinkPhase::Degraded
            };
            return true;
        }
        if status == STATUS_CONNECTING {
            self.link = LinkPhase::Connecting;
            return true;
        }
        if status == STATUS_RECONNECTING || status == STATUS_STREAM_SILENT {
            self.link = LinkPhase::Retrying;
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
        self.health = HealthPhase::Unknown;
        self.login = LoginPhase::None;
    }

    /// Reset everything when no connection exists (startup without config,
    /// clean disconnect).
    pub fn reset_off(&mut self) {
        *self = Self::default();
    }

    /// Terminal session end: the run stopped for good with an error.
    pub fn end_failed(&mut self) {
        self.link = LinkPhase::Failed;
        self.health = HealthPhase::Unknown;
        self.login = LoginPhase::None;
    }

    /// Resolve the four-colour state from the recorded signals.
    ///
    /// Priority: auth/session failure (red) > node health down (yellow,
    /// retrying) > degraded stream (yellow) > live stream (green) > login
    /// failure (red) > in-progress connecting/login (yellow) > off (gray).
    pub fn resolve(&self) -> ConnState {
        if self.health == HealthPhase::NeedsLogin || self.link == LinkPhase::Failed {
            return ConnState::Disconnected;
        }
        if self.health == HealthPhase::Down {
            return ConnState::Connecting;
        }
        if self.link == LinkPhase::Degraded {
            return ConnState::Connecting;
        }
        if self.link == LinkPhase::Live {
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

/// Tray tooltip keeps the existing information (click hint / notification
/// toggle shortcut) and adds the short Vietnamese state label.
pub fn tray_tooltip(title: &str, state: ConnState, notifications: Option<bool>) -> String {
    match notifications {
        None => format!("{title} — {} — nhấp để mở", state.label_vi()),
        Some(true) => format!(
            "{title} — {} — thông báo bật — Ctrl+Shift+M",
            state.label_vi()
        ),
        Some(false) => format!(
            "{title} — {} — thông báo tạm tắt — Ctrl+Shift+M",
            state.label_vi()
        ),
    }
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
        // Degraded prefix on the connected status → yellow.
        let degraded = format!("Node báo tình trạng luồng tin đang suy giảm. {STATUS_CONNECTED}");
        let mut t = ConnectionTracker::new();
        assert!(t.apply_status(&degraded));
        assert_eq!(t.link, LinkPhase::Degraded);
        assert_eq!(t.resolve(), ConnState::Connecting);
        // Unknown sentence is not invented into a state.
        assert!(!t.apply_status("Một trạng thái lạ"));
        assert_eq!(t.link, LinkPhase::Degraded);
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
        // Live link + degraded warning → yellow.
        t.health = HealthPhase::Unknown;
        t.link = LinkPhase::Degraded;
        assert_eq!(t.resolve(), ConnState::Connecting);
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
    fn tooltip_keeps_old_information_and_adds_state() {
        assert_eq!(
            tray_tooltip("Zalo Toast v0.1.33", ConnState::Connected, None),
            "Zalo Toast v0.1.33 — Đã nối — nhấp để mở"
        );
        assert_eq!(
            tray_tooltip("Zalo Toast v0.1.33", ConnState::Connecting, Some(true)),
            "Zalo Toast v0.1.33 — Đang nối — thông báo bật — Ctrl+Shift+M"
        );
        assert_eq!(
            tray_tooltip("Zalo Toast v0.1.33", ConnState::Disconnected, Some(false)),
            "Zalo Toast v0.1.33 — Mất nối — thông báo tạm tắt — Ctrl+Shift+M"
        );
        assert_eq!(
            tray_tooltip("Zalo Toast v0.1.33", ConnState::Off, None),
            "Zalo Toast v0.1.33 — Tắt — nhấp để mở"
        );
    }
}
