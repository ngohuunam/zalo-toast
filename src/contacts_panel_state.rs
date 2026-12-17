//! Pure lifecycle model for the CPUI contacts panel (addendum owner 2026-12-17 07:44).
//!
//! Semantics (replaces the 3-state label design):
//! 1. Tray menu item "Danh bạ" is the background-run toggle: ✓ = running in
//!    the background (enabled), no ✓ = fully off; clicking flips it and
//!    persists across restarts. Label stays "Danh bạ" in both states.
//! 2. While enabled the panel starts HIDDEN; hovering the left screen edge
//!    (the dock edge) unhides it with a slide-in.
//! 3. Leaving the panel hides it after exactly 1 second; returning within
//!    1 second cancels the pending hide. Hovering the edge again unhides.
//! 4. Disabled (no ✓): panel fully closed, edge hover does nothing, no timer;
//!    only the tray can re-enable it. × in the panel = disable background
//!    (✓ clears, persist closed), same as clicking the tray toggle off.
//! 5. Esc while visible hides immediately, stays enabled (✓ kept); edge
//!    hover shows it again.

/// Panel lifecycle: `Closed` = background off; `Hidden` = enabled but not
/// visible (default when enabled); `Open` = visible.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Closed,
    Hidden,
    Open,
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
    /// Create the panel window in the hidden state (background enabled).
    EnableHidden,
    /// Show the existing hidden window (edge hover unhide).
    Show,
    /// Hide the visible window (Esc / 1s pointer leave); stays enabled.
    Hide,
    /// Close the window (background disabled via tray or ×).
    Close,
    /// Legacy open (kept for slide-out/tests).
    Open,
}

/// Result of an input/startup event on [`PanelState`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Transition {
    pub effect: Effect,
    /// `Some(true)` writes persisted contacts_closed=true (background off),
    /// `Some(false)` writes false (enabled); `None` leaves it untouched.
    pub persist: Option<bool>,
    /// Whether to request a directory load for the window that (re)opened.
    pub load: bool,
    /// Whether the window should take keyboard focus.
    pub focus: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PanelState {
    mode: Mode,
    persisted_closed: bool,
}

impl Default for PanelState {
    fn default() -> Self {
        Self::from_persisted(false)
    }
}

impl PanelState {
    pub fn from_persisted(persisted_closed: bool) -> Self {
        Self {
            mode: Mode::Closed,
            persisted_closed,
        }
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    pub fn persisted_closed(&self) -> bool {
        self.persisted_closed
    }

    /// Tray "Danh bạ" ✓ = background running (enabled), including while the
    /// panel is hidden.
    pub fn tray_checked(&self) -> bool {
        self.mode != Mode::Closed
    }

    /// Startup: enabled (not persisted closed) → create the panel hidden so
    /// edge hover can unhide it. Disabled → nothing at startup.
    pub fn startup(&mut self) -> Option<Transition> {
        if self.persisted_closed || self.mode != Mode::Closed {
            return None;
        }
        self.mode = Mode::Hidden;
        Some(Transition {
            effect: Effect::EnableHidden,
            persist: None,
            load: false,
            focus: false,
        })
    }

    /// Tray "Danh bạ": flips background-run on/off. Off → Hidden (enabled,
    /// no ✓ flip until checked), persists enabled; Hidden/Open → Closed,
    /// persists closed, ✓ clears.
    pub fn tray_toggle(&mut self) -> Transition {
        match self.mode {
            Mode::Closed => {
                self.mode = Mode::Hidden;
                self.persisted_closed = false;
                Transition {
                    effect: Effect::EnableHidden,
                    persist: Some(false),
                    load: false,
                    focus: false,
                }
            }
            Mode::Hidden | Mode::Open => {
                self.mode = Mode::Closed;
                self.persisted_closed = true;
                Transition {
                    effect: Effect::Close,
                    persist: Some(true),
                    load: false,
                    focus: false,
                }
            }
        }
    }

    /// Mouse reaches the dock edge: only when enabled+hidden → show panel.
    /// Disabled does nothing (no edge activation).
    pub fn edge_hover(&mut self) -> Option<Transition> {
        if self.mode != Mode::Hidden {
            return None;
        }
        self.mode = Mode::Open;
        Some(Transition {
            effect: Effect::Show,
            persist: None,
            load: true,
            focus: false,
        })
    }

    /// Esc or the 1-second pointer-leave timer: hide while staying enabled.
    pub fn hide_panel(&mut self) -> Option<Transition> {
        if self.mode != Mode::Open {
            return None;
        }
        self.mode = Mode::Hidden;
        Some(Transition {
            effect: Effect::Hide,
            persist: None,
            load: false,
            focus: false,
        })
    }

    /// Compatibility alias: temporary hide (Esc / pointer leave) never
    /// disables background or writes persist.
    pub fn temporary_hide(&mut self) -> Option<Transition> {
        self.hide_panel()
    }

    /// `×` header button: turns background run OFF, persists closed across
    /// restart and clears ✓ (same end state as tray toggle-off).
    pub fn close_clicked(&mut self) -> Transition {
        self.mode = Mode::Closed;
        self.persisted_closed = true;
        Transition {
            effect: Effect::Close,
            persist: Some(true),
            load: false,
            focus: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_enabled_is_hidden_and_edge_hover_shows() {
        let mut state = PanelState::from_persisted(false);
        let start = state.startup().unwrap();
        assert_eq!(start.effect, Effect::EnableHidden);
        assert_eq!(state.mode(), Mode::Hidden);
        assert!(state.tray_checked(), "enabled shows ✓ while hidden");
        let show = state.edge_hover().unwrap();
        assert_eq!(show.effect, Effect::Show);
        assert_eq!(show.persist, None);
        assert_eq!(state.mode(), Mode::Open);
        assert!(state.tray_checked());
    }

    #[test]
    fn disabled_edge_hover_does_nothing_and_hidden_has_no_timer() {
        let mut state = PanelState::from_persisted(true);
        assert_eq!(state.startup(), None);
        assert_eq!(state.mode(), Mode::Closed);
        assert!(!state.tray_checked());
        assert_eq!(state.edge_hover(), None);
        assert_eq!(state.hide_panel(), None);
    }

    #[test]
    fn tray_toggle_flips_background_run_and_persists() {
        let mut state = PanelState::from_persisted(true);
        assert!(!state.tray_checked());
        let on = state.tray_toggle();
        assert_eq!(on.effect, Effect::EnableHidden);
        assert_eq!(on.persist, Some(false));
        assert!(state.tray_checked());
        assert_eq!(state.mode(), Mode::Hidden);
        let show = state.edge_hover().unwrap();
        assert_eq!(show.effect, Effect::Show);
        let off = state.tray_toggle();
        assert_eq!(off.effect, Effect::Close);
        assert_eq!(off.persist, Some(true));
        assert!(!state.tray_checked());
        assert_eq!(state.mode(), Mode::Closed);
        assert_eq!(state.edge_hover(), None);
    }

    #[test]
    fn hide_keeps_enabled_and_edge_shows_again() {
        let mut state = PanelState::from_persisted(false);
        state.startup().unwrap();
        state.edge_hover().unwrap();
        let hide = state.hide_panel().unwrap();
        assert_eq!(hide.effect, Effect::Hide);
        assert_eq!(hide.persist, None);
        assert_eq!(state.mode(), Mode::Hidden);
        assert!(state.tray_checked(), "hide keeps ✓ / background running");
        assert_eq!(state.hide_panel(), None, "already hidden is idempotent");
        let show = state.edge_hover().unwrap();
        assert_eq!(show.effect, Effect::Show);
        assert_eq!(state.mode(), Mode::Open);
    }

    #[test]
    fn close_button_disables_background_persists_closed_and_survives_restart() {
        let mut state = PanelState::from_persisted(false);
        state.startup().unwrap();
        state.edge_hover().unwrap();
        let t = state.close_clicked();
        assert_eq!(t.effect, Effect::Close);
        assert_eq!(t.persist, Some(true));
        assert!(!state.tray_checked(), "× clears ✓ / background off");
        assert_eq!(state.edge_hover(), None, "edge cannot reopen after ×");
        let mut restarted = PanelState::from_persisted(true);
        assert_eq!(restarted.startup(), None);
        assert!(!restarted.tray_checked());
        assert_eq!(restarted.edge_hover(), None);
    }
}
