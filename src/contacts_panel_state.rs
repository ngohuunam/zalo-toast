//! Pure lifecycle model for the CPUI contacts panel (atom impl-b2a).
//!
//! Three product behaviours live here so the host and Linux tests share one
//! source of truth:
//! 1. `×` closes the panel fully and persists "closed" across restarts; it
//!    never becomes a 4px strip and touching the screen edge cannot reopen it.
//! 2. Tray "Danh bạ" is a two-way toggle: `tray_checked()` is true while the
//!    panel is open (including opened from the tray) and false after `×` or a
//!    tray toggle-close. Clicking the tray opens when closed and closes when
//!    open.
//! 3. Temporary hide (Esc / pointer leaving) hides the window but keeps the
//!    tray checkmark and does NOT write persisted-closed state; the tray can
//!    show it again.

/// Logical panel state. `HiddenTemp` is still "checked" in the tray.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Closed,
    Open,
    HiddenTemp,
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
    Open,
    Show,
    Close,
    Hide,
}

/// Result of an input/startup event on [`PanelState`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Transition {
    pub effect: Effect,
    /// `Some(true)` writes persisted contacts_closed=true, `Some(false)`
    /// writes false; `None` leaves the persisted value untouched (temporary
    /// hide never writes it).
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

    /// Tray "Danh bạ" shows ✓ while the panel is logically open, including
    /// while it is only temporarily hidden with Esc / pointer leave.
    pub fn tray_checked(&self) -> bool {
        self.mode != Mode::Closed
    }

    /// Startup: auto-open the panel only when the previous explicit close
    /// (`×` or tray toggle-close) did not persist "closed".
    pub fn startup(&mut self) -> Option<Transition> {
        if self.persisted_closed || self.mode != Mode::Closed {
            return None;
        }
        self.mode = Mode::Open;
        Some(Transition {
            effect: Effect::Open,
            persist: None,
            load: true,
            focus: false,
        })
    }

    /// Tray menu "Danh bạ": closed → open, temporarily hidden → show again
    /// (✓ stays), open → close and clear ✓ (deliberate close persists).
    pub fn tray_toggle(&mut self) -> Transition {
        match self.mode {
            Mode::Closed => {
                self.mode = Mode::Open;
                self.persisted_closed = false;
                Transition {
                    effect: Effect::Open,
                    persist: Some(false),
                    load: true,
                    focus: true,
                }
            }
            Mode::HiddenTemp => {
                self.mode = Mode::Open;
                Transition {
                    effect: Effect::Show,
                    persist: None,
                    load: true,
                    focus: true,
                }
            }
            Mode::Open => {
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

    /// `×` header button: full close, persists closed across restart.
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

    /// Esc or pointer leaving the panel: hide temporarily, keep tray ✓ and
    /// never touch persisted state.
    pub fn temporary_hide(&mut self) -> Option<Transition> {
        if self.mode != Mode::Open {
            return None;
        }
        self.mode = Mode::HiddenTemp;
        Some(Transition {
            effect: Effect::Hide,
            persist: None,
            load: false,
            focus: false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn close_button_persists_closed_and_survives_restart() {
        let mut state = PanelState::from_persisted(false);
        assert_eq!(
            state.startup().map(|t| t.effect),
            Some(Effect::Open),
            "fresh session opens the panel"
        );
        assert!(state.tray_checked());
        let t = state.close_clicked();
        assert_eq!(t.effect, Effect::Close);
        assert_eq!(t.persist, Some(true));
        assert!(!state.tray_checked());
        // Restart: reload the persisted flag into a new state object.
        let mut restarted = PanelState::from_persisted(true);
        assert_eq!(restarted.startup(), None, "× close must not reopen at startup");
        assert!(!restarted.tray_checked());
        assert_eq!(restarted.mode(), Mode::Closed);
    }

    #[test]
    fn tray_toggle_checks_and_unchecks_in_both_directions() {
        let mut state = PanelState::from_persisted(true);
        assert!(!state.tray_checked());
        let open = state.tray_toggle();
        assert_eq!(open.effect, Effect::Open);
        assert_eq!(open.persist, Some(false));
        assert!(open.load && open.focus);
        assert!(state.tray_checked(), "opened via tray shows ✓");
        let close = state.tray_toggle();
        assert_eq!(close.effect, Effect::Close);
        assert_eq!(close.persist, Some(true));
        assert!(!state.tray_checked(), "tray toggle-close removes ✓");
        assert_eq!(state.mode(), Mode::Closed);
        let again = state.tray_toggle();
        assert_eq!(again.effect, Effect::Open);
        assert!(state.tray_checked());
    }

    #[test]
    fn temporary_hide_keeps_tray_check_and_does_not_persist() {
        let mut state = PanelState::from_persisted(false);
        state.startup().unwrap();
        assert!(state.tray_checked());
        let hide = state.temporary_hide().unwrap();
        assert_eq!(hide.effect, Effect::Hide);
        assert_eq!(hide.persist, None, "temporary hide must not write persist");
        assert_eq!(state.persisted_closed(), false);
        assert_eq!(state.mode(), Mode::HiddenTemp);
        assert!(state.tray_checked(), "temporarily hidden panel keeps ✓");
        assert_eq!(state.temporary_hide(), None, "already hidden is idempotent");
        // Tray click re-shows the temporarily hidden panel and keeps ✓.
        let show = state.tray_toggle();
        assert_eq!(show.effect, Effect::Show);
        assert_eq!(show.persist, None);
        assert_eq!(state.mode(), Mode::Open);
        assert!(state.tray_checked());
        // A restart after only temporary hide still opens (persist unchanged).
        let mut restarted = PanelState::from_persisted(state.persisted_closed());
        assert!(restarted.startup().is_some());
    }

    #[test]
    fn temporary_hide_then_explicit_close_persists_closed() {
        let mut state = PanelState::from_persisted(false);
        state.startup().unwrap();
        state.temporary_hide().unwrap();
        assert!(state.tray_checked());
        let t = state.tray_toggle(); // show
        assert_eq!(t.effect, Effect::Show);
        let t = state.close_clicked();
        assert_eq!(t.persist, Some(true));
        assert!(!state.tray_checked());
        assert_eq!(PanelState::from_persisted(state.persisted_closed()).startup(), None);
    }
}
