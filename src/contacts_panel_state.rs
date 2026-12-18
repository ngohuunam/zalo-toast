//! Pure lifecycle model for the CPUI contacts panel + Danh bạ bubble
//! (addendum owner 2026-12-17 12:11, phương án A vuông 44x44 r=8).
//!
//! Semantics (updated by atom lock-b — durable state restore):
//! 1. Tray menu item "Danh bạ" = background-run toggle: ✓ = running in the
//!    background (enabled), no ✓ = fully off; clicking flips it and persists
//!    across restarts.
//! 2. Turning the tray item ON (Closed → enabled) SHOWS THE BUBBLE immediately
//!    (owner chọn mặc định addendum), persists enabled, no panel load.
//! 3. Startup restores the persisted state: Closed → nothing; Bubble → the
//!    BUBBLE at its saved dragged position; Panel → the PANEL opens again
//!    (load directory, no focus steal) so an open panel survives restart.
//! 4. Click bubble → panel opens slide-in + directory load; bubble ẩn khi
//!    panel mở; panel mode is persisted.
//! 5. Nút "Thu gọn" trên panel, Esc, hoặc rời chuột đúng 1 giây → panel thu
//!    về bubble (✓ giữ, mode persist = Bubble, không tắt background). Rê lại
//!    <1s hủy hẹn thu (host lo).
//! 6. × trên panel / tắt tray → tắt hẳn: panel + bubble biến mất, mất ✓,
//!    persist Closed across restart.
//! 7. Edge-hover KHÔNG còn mở panel (bỏ phụ thuộc poll mép); `edge_hover()`
//!    giữ lại như no-op để code cũ compile.

use serde::{Deserialize, Serialize};

/// Panel/bubble lifecycle: `Closed` = background off (no window);
/// `Hidden` = enabled, BUBBLE visible, panel hidden; `Open` = panel visible,
/// bubble hidden.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Closed,
    Hidden,
    Open,
}

/// What survives a restart: background off, bubble visible, or panel open.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PersistMode {
    Closed,
    #[default]
    Bubble,
    Panel,
}

/// Per-row action toggled from the CPUI contacts panel header/row buttons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToggleKind {
    Pin,
    Filter,
    AutoImage,
}

/// Window operation the host must apply for a transition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Create/show the 44x44 bubble window (no panel window, no load).
    ShowBubble,
    /// Open/show the panel window (bubble hidden), slide-in + load.
    Open,
    /// Collapse the panel back to the bubble (hide panel window, show bubble).
    Collapse,
    /// Close everything (panel + bubble); background disabled.
    Close,
}

/// Result of an input/startup event on [`PanelState`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Transition {
    pub effect: Effect,
    /// Legacy closed flag: `Some(true)` writes contacts_closed=true
    /// (background off), `Some(false)` writes false (enabled); `None` leaves
    /// the legacy flag untouched (the durable mode below still records the
    /// panel/bubble state).
    pub persist: Option<bool>,
    /// Durable panel/bubble/closed state to persist after this transition.
    pub persist_mode: PersistMode,
    /// Whether to request a directory load for the window that (re)opened.
    pub load: bool,
    /// Whether the window should take keyboard focus.
    pub focus: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PanelState {
    mode: Mode,
    persisted_mode: PersistMode,
}

impl Default for PanelState {
    fn default() -> Self {
        Self::from_persisted(false)
    }
}

impl PanelState {
    /// Backwards-compatible constructor from the legacy `contacts_closed`
    /// boolean (false → enabled bubble, true → closed).
    pub fn from_persisted(persisted_closed: bool) -> Self {
        Self::from_persisted_mode(if persisted_closed {
            PersistMode::Closed
        } else {
            PersistMode::Bubble
        })
    }

    /// Startup from the durable panel/bubble/closed mode.
    pub fn from_persisted_mode(persisted_mode: PersistMode) -> Self {
        Self {
            mode: Mode::Closed,
            persisted_mode,
        }
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    pub fn persisted_mode(&self) -> PersistMode {
        self.persisted_mode
    }

    pub fn persisted_closed(&self) -> bool {
        self.persisted_mode == PersistMode::Closed
    }

    /// Tray "Danh bạ" ✓ = background running (enabled), including while the
    /// bubble is shown or the panel is open.
    pub fn tray_checked(&self) -> bool {
        self.mode != Mode::Closed
    }

    /// Startup restores the persisted state:
    /// - Closed → nothing (background off, ✓ clear);
    /// - Bubble → bubble shown at its saved position (no panel, no load);
    /// - Panel  → panel opens again with directory load, without focus steal.
    pub fn startup(&mut self) -> Option<Transition> {
        if self.mode != Mode::Closed {
            return None;
        }
        match self.persisted_mode {
            PersistMode::Closed => None,
            PersistMode::Bubble => {
                self.mode = Mode::Hidden;
                Some(Transition {
                    effect: Effect::ShowBubble,
                    persist: None,
                    persist_mode: PersistMode::Bubble,
                    load: false,
                    focus: false,
                })
            }
            PersistMode::Panel => {
                self.mode = Mode::Open;
                Some(Transition {
                    effect: Effect::Open,
                    persist: None,
                    persist_mode: PersistMode::Panel,
                    load: true,
                    focus: false,
                })
            }
        }
    }

    /// Tray "Danh bạ": flips background-run on/off. Off → bubble shown
    /// immediately (✓ kept), persists enabled. Hidden/Open → Closed,
    /// persists closed, ✓ clears.
    pub fn tray_toggle(&mut self) -> Transition {
        match self.mode {
            Mode::Closed => {
                self.mode = Mode::Hidden;
                self.persisted_mode = PersistMode::Bubble;
                Transition {
                    effect: Effect::ShowBubble,
                    persist: Some(false),
                    persist_mode: PersistMode::Bubble,
                    load: false,
                    focus: false,
                }
            }
            Mode::Hidden | Mode::Open => {
                self.mode = Mode::Closed;
                self.persisted_mode = PersistMode::Closed;
                Transition {
                    effect: Effect::Close,
                    persist: Some(true),
                    persist_mode: PersistMode::Closed,
                    load: false,
                    focus: false,
                }
            }
        }
    }

    /// Bubble click: bubble → panel slide-in + directory load; mode Panel is
    /// persisted so a restart reopens the panel.
    pub fn bubble_clicked(&mut self) -> Option<Transition> {
        if self.mode != Mode::Hidden {
            return None;
        }
        self.mode = Mode::Open;
        self.persisted_mode = PersistMode::Panel;
        Some(Transition {
            effect: Effect::Open,
            persist: None,
            persist_mode: PersistMode::Panel,
            load: true,
            focus: true,
        })
    }

    /// Legacy edge-hover entry point: NO-OP. Panel opening is driven only by
    /// the bubble click; there is no pointer-edge polling dependency.
    pub fn edge_hover(&mut self) -> Option<Transition> {
        None
    }

    /// Nút "Thu gọn" / Esc / 1s pointer-leave: collapse panel back to bubble.
    /// Persists Bubble mode (still enabled, ✓ kept) so a restart shows the
    /// bubble at its saved dragged position.
    pub fn hide_panel(&mut self) -> Option<Transition> {
        if self.mode != Mode::Open {
            return None;
        }
        self.mode = Mode::Hidden;
        self.persisted_mode = PersistMode::Bubble;
        Some(Transition {
            effect: Effect::Collapse,
            persist: None,
            persist_mode: PersistMode::Bubble,
            load: false,
            focus: false,
        })
    }

    /// Compatibility alias for the Esc/1s collapse transition.
    pub fn temporary_hide(&mut self) -> Option<Transition> {
        self.hide_panel()
    }

    /// `×` header button: turns background run OFF, persists closed across
    /// restart and clears ✓ (same end state as tray toggle-off).
    pub fn close_clicked(&mut self) -> Transition {
        self.mode = Mode::Closed;
        self.persisted_mode = PersistMode::Closed;
        Transition {
            effect: Effect::Close,
            persist: Some(true),
            persist_mode: PersistMode::Closed,
            load: false,
            focus: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_enabled_shows_bubble_not_panel() {
        let mut state = PanelState::from_persisted(false);
        let start = state.startup().unwrap();
        assert_eq!(start.effect, Effect::ShowBubble);
        assert_eq!(start.persist_mode, PersistMode::Bubble);
        assert_eq!(start.load, false);
        assert_eq!(start.focus, false);
        assert_eq!(state.mode(), Mode::Hidden);
        assert!(state.tray_checked());
    }

    #[test]
    fn startup_panel_mode_reopens_panel_with_load_and_no_focus_steal() {
        let mut state = PanelState::from_persisted_mode(PersistMode::Panel);
        let start = state.startup().unwrap();
        assert_eq!(start.effect, Effect::Open);
        assert_eq!(start.load, true);
        assert_eq!(start.focus, false);
        assert_eq!(start.persist_mode, PersistMode::Panel);
        assert_eq!(state.mode(), Mode::Open);
        assert!(state.tray_checked(), "tray ✓ restored for persisted panel");
        assert_eq!(state.persisted_mode(), PersistMode::Panel);
        assert!(state.startup().is_none(), "startup is idempotent");
    }

    #[test]
    fn disabled_startup_does_nothing_and_edge_never_opens() {
        let mut state = PanelState::from_persisted(true);
        assert_eq!(state.startup(), None);
        assert_eq!(state.mode(), Mode::Closed);
        assert_eq!(state.edge_hover(), None);
        assert_eq!(state.hide_panel(), None);
        assert_eq!(state.bubble_clicked(), None);
    }

    #[test]
    fn tray_toggle_from_closed_shows_bubble_and_persists_enabled() {
        let mut state = PanelState::from_persisted(true);
        let on = state.tray_toggle();
        assert_eq!(on.effect, Effect::ShowBubble);
        assert_eq!(on.persist, Some(false));
        assert_eq!(on.persist_mode, PersistMode::Bubble);
        assert_eq!(on.load, false);
        assert!(state.tray_checked());
        assert_eq!(state.mode(), Mode::Hidden);
        let off = state.tray_toggle();
        assert_eq!(off.effect, Effect::Close);
        assert_eq!(off.persist, Some(true));
        assert_eq!(off.persist_mode, PersistMode::Closed);
        assert_eq!(state.mode(), Mode::Closed);
        assert!(!state.tray_checked());
    }

    #[test]
    fn bubble_click_opens_panel_with_load_and_focus() {
        let mut state = PanelState::from_persisted(false);
        state.startup().unwrap();
        let open = state.bubble_clicked().unwrap();
        assert_eq!(open.effect, Effect::Open);
        assert_eq!(open.load, true);
        assert_eq!(open.focus, true);
        assert_eq!(open.persist, None);
        assert_eq!(open.persist_mode, PersistMode::Panel);
        assert_eq!(state.mode(), Mode::Open);
        assert_eq!(state.persisted_mode(), PersistMode::Panel);
        assert!(state.tray_checked());
        assert_eq!(state.bubble_clicked(), None, "Open: bubble click no-op");
    }

    #[test]
    fn collapse_and_escape_return_to_bubble_keeping_check() {
        let mut state = PanelState::from_persisted(false);
        state.startup().unwrap();
        state.bubble_clicked().unwrap();
        let c = state.hide_panel().unwrap();
        assert_eq!(c.effect, Effect::Collapse);
        assert_eq!(c.persist, None);
        assert_eq!(c.persist_mode, PersistMode::Bubble);
        assert_eq!(c.load, false);
        assert_eq!(state.mode(), Mode::Hidden);
        assert_eq!(state.persisted_mode(), PersistMode::Bubble);
        assert!(state.tray_checked());
        assert_eq!(state.hide_panel(), None, "idempotent when bubble shown");
        assert_eq!(state.temporary_hide(), None);
        assert_eq!(state.bubble_clicked().unwrap().effect, Effect::Open);
        assert_eq!(state.temporary_hide().unwrap().effect, Effect::Collapse);
        assert_eq!(state.mode(), Mode::Hidden);
    }

    #[test]
    fn tray_off_from_bubble_and_open_closes_everything() {
        for start in [Mode::Hidden, Mode::Open] {
            let mut state = PanelState::from_persisted(false);
            state.startup().unwrap();
            if start == Mode::Open {
                state.bubble_clicked().unwrap();
            }
            assert_eq!(state.mode(), start);
            let off = state.tray_toggle();
            assert_eq!(off.effect, Effect::Close);
            assert_eq!(off.persist, Some(true));
            assert_eq!(off.persist_mode, PersistMode::Closed);
            assert_eq!(state.mode(), Mode::Closed);
            assert!(!state.tray_checked());
        }
    }

    #[test]
    fn close_button_from_any_mode_is_closed_persist_true() {
        for start in [Mode::Closed, Mode::Hidden, Mode::Open] {
            let mut state = PanelState::from_persisted(false);
            if start != Mode::Closed {
                state.startup().unwrap();
                if start == Mode::Open {
                    state.bubble_clicked().unwrap();
                }
            }
            let t = state.close_clicked();
            assert_eq!(t.effect, Effect::Close);
            assert_eq!(t.persist, Some(true));
            assert_eq!(t.persist_mode, PersistMode::Closed);
            assert_eq!(t.load, false);
            assert_eq!(state.mode(), Mode::Closed);
            assert!(!state.tray_checked());
        }
    }

    #[test]
    fn close_persists_across_restart_and_edge_stays_dead() {
        let mut state = PanelState::from_persisted(false);
        state.startup().unwrap();
        state.bubble_clicked().unwrap();
        state.close_clicked();
        assert_eq!(state.edge_hover(), None);
        let mut restarted = PanelState::from_persisted(true);
        assert_eq!(restarted.startup(), None);
        assert_eq!(restarted.mode(), Mode::Closed);
        assert!(!restarted.tray_checked());
        assert_eq!(restarted.edge_hover(), None);
        let on = restarted.tray_toggle();
        assert_eq!(on.effect, Effect::ShowBubble);
        assert_eq!(on.persist, Some(false));
    }

    #[test]
    fn restart_cycle_panel_open_then_collapse_restores_both_states() {
        // Panel open persisted → restart reopens panel; collapse then persists
        // Bubble → next restart shows the bubble, tray ✓ stays checked.
        let mut state = PanelState::from_persisted(false);
        state.startup().unwrap();
        state.bubble_clicked().unwrap();
        let panel_mode = state.persisted_mode();
        assert_eq!(panel_mode, PersistMode::Panel);
        let mut restarted = PanelState::from_persisted_mode(panel_mode);
        let start = restarted.startup().unwrap();
        assert_eq!(start.effect, Effect::Open);
        assert!(restarted.tray_checked());
        let collapse = restarted.hide_panel().unwrap();
        let mut restarted2 = PanelState::from_persisted_mode(collapse.persist_mode);
        let start2 = restarted2.startup().unwrap();
        assert_eq!(start2.effect, Effect::ShowBubble);
        assert!(restarted2.tray_checked());
    }
}
