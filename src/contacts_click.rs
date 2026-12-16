//! Pure (cross-platform) hit-testing for the contacts panel listbox.
//!
//! The CPUI contacts panel lives in `contacts_cpui.rs` / `contacts_panel_state.rs`.
//! only), which made its click routing untestable headlessly — that is
//! how the two dead-button bugs survived: `LB_GETITEMRECT` success was
//! checked as `== 0` (MSDN: success is anything but `LB_ERR`), and the
//! LPARAM coordinates were masked unsigned. Everything decision-shaped
//! lives here so Linux CI can pin the exact per-button behavior; the
//! Win32 panel only marshals `RECT`s/messages into these functions.

use crate::contacts::ICON_SIZE;

/// Value of `LB_ERR` (windows-sys 0.59, `Win32::UI::WindowsAndMessaging`).
pub const LB_ERR: i32 = -1;

/// `LB_GETITEMRECT` success check. MSDN: the return value is `LB_ERR`
/// (-1) on error and a nonzero TRUE (1) on success — never assume 0.
pub fn lb_getitemrect_ok(ret: i32) -> bool {
    ret != LB_ERR
}

/// Extract signed client coordinates from a `WM_LBUTTONUP` LPARAM
/// (x = low word, y = high word, both signed 16-bit per Win32 docs).
pub fn decode_lparam_xy(lparam: i32) -> (i32, i32) {
    (lparam as i16 as i32, (lparam >> 16) as i16 as i32)
}

/// Which part of a row was hit: the icon buttons, the row body, or a
/// row with no zones (sections, LoadingMore, PageFailed, RetryButton —
/// the panel handles those two retry rows itself).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    Pin,
    Filter,
    Auto,
    Body,
    None,
}

/// Platform-free stand-in for the panel's `RowKind` (only the variants
/// that carry hit zones matter here).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HitKind {
    PinPair,
    Recent,
    Other,
}

/// Platform-free `RECT` (client coordinates from `LB_GETITEMRECT`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ItemRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

/// Span of one pinned card inside a `PinPair` row: `(offset, width)`
/// relative to the row's left edge. Cards are two-up with an 8px gap
/// and 8px side insets.
pub fn card_span(width: i32, second: bool) -> (i32, i32) {
    let gap = 8;
    let w = (width - gap - 16) / 2;
    if second {
        (w + 8 + gap, w)
    } else {
        (8, w)
    }
}

/// Zone for a hit at local `x` (already relative to the row/card left
/// edge) inside a row of the given `width`.
pub fn zone_for(kind: HitKind, x: i32, width: i32, second: bool) -> Zone {
    match kind {
        HitKind::PinPair => {
            // `width` here is already the CARD width (the caller subtracts
            // the card offset before calling), so divide it into thirds
            // directly. The old `let (w, _) = card_span(...)` took the
            // offset (first tuple element) as the card width, which
            // collapsed every third to 2px and mis-hit the icons.
            let w = width;
            let _ = second; // card offset already applied by the caller
            let third = w / 3;
            if x < w / 3 {
                Zone::Pin
            } else if x < 2 * third {
                Zone::Filter
            } else if x < w {
                Zone::Auto
            } else {
                Zone::Body
            }
        }
        HitKind::Recent => {
            let right = width - 8;
            if x >= right - 3 * (ICON_SIZE + 4) && x < right - 2 * (ICON_SIZE + 4) {
                Zone::Pin
            } else if x >= right - 2 * (ICON_SIZE + 4) && x < right - (ICON_SIZE + 4) {
                Zone::Filter
            } else if x >= right - (ICON_SIZE + 4) && x < right {
                Zone::Auto
            } else {
                Zone::Body
            }
        }
        HitKind::Other => Zone::None,
    }
}

/// Find the row containing client point `(x, y)` and its zone.
/// `kinds`/`rects` are per-row (from `LB_GETITEMRECT`); rows whose
/// rect fetch failed arrive as zero rects and can never contain a
/// point. Returns `(row index, zone, is_second_card)`.
pub fn zone_at_rects(
    kinds: &[HitKind],
    rects: &[ItemRect],
    x: i32,
    y: i32,
) -> Option<(usize, Zone, bool)> {
    for (idx, (kind, rc)) in kinds.iter().zip(rects.iter()).enumerate() {
        if y >= rc.top && y < rc.bottom && x >= rc.left && x < rc.right {
            let w = rc.right - rc.left;
            let (zone, second) = if *kind == HitKind::PinPair {
                // Pin card: two-up; decide half by x.
                let (_, cw) = card_span(w, false);
                let mid = rc.left + 8 + cw + 8;
                let s = x >= mid;
                let (off, cw2) = card_span(w, s);
                (zone_for(*kind, x - rc.left - off, cw2, s), s)
            } else {
                (zone_for(*kind, x - rc.left, w, false), false)
            };
            return Some((idx, zone, second));
        }
    }
    None
}

/// Retry-strip hit test for a `PageFailed` row: the button occupies
/// the right ~120px, so hits start 132px before the row's right edge.
pub fn page_failed_retry_hit(row_right: i32, x: i32) -> bool {
    x >= row_right - 132
}

/// Decides whether an `LBN_SELCHANGE` should open the selection.
///
/// The listbox changes its selection (and notifies) while processing
/// `WM_LBUTTONDOWN`, before the subclass sees `WM_LBUTTONUP`. Without
/// a gate, a mouse-down on an icon of an unselected row would also
/// fire `ContactSelected` (via the keyboard-pointing `x < 0` path),
/// and a body click would fire it twice. The panel therefore marks
/// the mouse gesture at button-down and drops SELCHANGEs that arrive
/// inside it; the single `LBUTTONUP` hit-test then decides exactly
/// once (icon → toggle, body → select). SELCHANGEs outside any mouse
/// gesture come from the keyboard and are honored.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SelchangeGate {
    in_gesture: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelAction {
    /// Honor this SELCHANGE (keyboard path: open the selection).
    Select,
    /// Drop it: the enclosing mouse gesture owns the outcome.
    Ignore,
}

impl SelchangeGate {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn on_mouse_down(&mut self) {
        self.in_gesture = true;
    }

    pub fn on_mouse_up(&mut self) {
        self.in_gesture = false;
    }

    pub fn on_selchange(&self) -> SelAction {
        if self.in_gesture {
            SelAction::Ignore
        } else {
            SelAction::Select
        }
    }

    pub fn in_gesture(&self) -> bool {
        self.in_gesture
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Legacy listbox content width = 360 - 2*8 padding = 344 (library helper only).
    const W: i32 = 344;
    // Recent-row icon zones (ICON_SIZE=26, step 30, right inset 8):
    // Pin [246,276), Filter [276,306), Auto [306,336); centers below.
    const PIN_CX: i32 = 261;
    const FILTER_CX: i32 = 291;
    const AUTO_CX: i32 = 321;

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> ItemRect {
        ItemRect {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn lb_getitemrect_ok_matches_msdn_contract() {
        // Success returns TRUE (1); error returns LB_ERR (-1). Lock the
        // contract so `== 0` (the original dead-button bug) cannot return.
        assert!(lb_getitemrect_ok(1));
        assert!(lb_getitemrect_ok(0));
        assert!(!lb_getitemrect_ok(-1));
        assert!(!lb_getitemrect_ok(LB_ERR));
    }

    #[test]
    fn lparam_decode_keeps_signs() {
        let pack = |x: i32, y: i32| ((y as u32) << 16 | (x as u32 & 0xFFFF)) as i32;
        assert_eq!(decode_lparam_xy(pack(100, 200)), (100, 200));
        assert_eq!(decode_lparam_xy(pack(-1, -5)), (-1, -5));
        assert_eq!(decode_lparam_xy(pack(-320, 12)), (-320, 12));
        assert_eq!(decode_lparam_xy(pack(0, -1)), (0, -1));
    }

    #[test]
    fn zone_for_recent_icons_and_body() {
        assert_eq!(zone_for(HitKind::Recent, PIN_CX, W, false), Zone::Pin);
        assert_eq!(zone_for(HitKind::Recent, FILTER_CX, W, false), Zone::Filter);
        assert_eq!(zone_for(HitKind::Recent, AUTO_CX, W, false), Zone::Auto);
        assert_eq!(zone_for(HitKind::Recent, 10, W, false), Zone::Body);
        // Zone boundaries: first/last pixel of each icon band.
        assert_eq!(zone_for(HitKind::Recent, 246, W, false), Zone::Pin);
        assert_eq!(zone_for(HitKind::Recent, 276, W, false), Zone::Filter);
        assert_eq!(zone_for(HitKind::Recent, 306, W, false), Zone::Auto);
        assert_eq!(zone_for(HitKind::Recent, 245, W, false), Zone::Body);
        assert_eq!(zone_for(HitKind::Recent, 336, W, false), Zone::Body);
    }

    #[test]
    fn zone_for_pinpair_both_halves() {
        // Card width (344-8-16)/2 = 160; thirds at 53/106/160.
        // First card local centers: 26 / 79 / 133.
        assert_eq!(zone_for(HitKind::PinPair, 26, 160, false), Zone::Pin);
        assert_eq!(zone_for(HitKind::PinPair, 79, 160, false), Zone::Filter);
        assert_eq!(zone_for(HitKind::PinPair, 133, 160, false), Zone::Auto);
        // Second card local centers (same within-card x).
        assert_eq!(zone_for(HitKind::PinPair, 26, 160, true), Zone::Pin);
        assert_eq!(zone_for(HitKind::PinPair, 133, 160, true), Zone::Auto);
    }

    #[test]
    fn zone_at_rects_recent_icons_and_body() {
        let kinds = [HitKind::Other, HitKind::Recent];
        let rects = [rect(0, 0, W, 26), rect(0, 26, W, 98)];
        let at = |x: i32| zone_at_rects(&kinds, &rects, x, 60);
        assert_eq!(at(PIN_CX), Some((1, Zone::Pin, false)));
        assert_eq!(at(FILTER_CX), Some((1, Zone::Filter, false)));
        assert_eq!(at(AUTO_CX), Some((1, Zone::Auto, false)));
        assert_eq!(at(10), Some((1, Zone::Body, false)));
        // Section row and outside-any-row points.
        assert_eq!(
            zone_at_rects(&kinds, &rects, 10, 10),
            Some((0, Zone::None, false))
        );
        assert_eq!(zone_at_rects(&kinds, &rects, 10, 500), None);
        assert_eq!(zone_at_rects(&kinds, &rects, -3, 60), None);
        // Failed rect fetch (zero rect) never contains a point.
        let zero = [rect(0, 0, 0, 0)];
        assert_eq!(zone_at_rects(&[HitKind::Recent], &zero, 0, 0), None);
    }

    #[test]
    fn zone_at_rects_pinpair_two_halves() {
        let kinds = [HitKind::PinPair];
        let rects = [rect(0, 0, W, 126)];
        // mid = 8 + 160 + 8 = 176; second card offset 176.
        assert_eq!(
            zone_at_rects(&kinds, &rects, 8 + 26, 60),
            Some((0, Zone::Pin, false))
        );
        assert_eq!(
            zone_at_rects(&kinds, &rects, 8 + 79, 60),
            Some((0, Zone::Filter, false))
        );
        assert_eq!(
            zone_at_rects(&kinds, &rects, 8 + 133, 60),
            Some((0, Zone::Auto, false))
        );
        assert_eq!(
            zone_at_rects(&kinds, &rects, 176 + 26, 60),
            Some((0, Zone::Pin, true))
        );
        assert_eq!(
            zone_at_rects(&kinds, &rects, 176 + 79, 60),
            Some((0, Zone::Filter, true))
        );
        assert_eq!(
            zone_at_rects(&kinds, &rects, 176 + 133, 60),
            Some((0, Zone::Auto, true))
        );
    }

    #[test]
    fn pagefailed_retry_band_and_retrybutton_row() {
        // PageFailed strip: hit zone starts 132px left of row right.
        assert!(page_failed_retry_hit(W, W - 10));
        assert!(page_failed_retry_hit(W, W - 132));
        assert!(!page_failed_retry_hit(W, W - 133));
        assert!(!page_failed_retry_hit(W, 10));
        // The row itself hit-tests (zone None; panel maps the row
        // kind to on_retry, same for the empty-state RetryButton row).
        let kinds = [HitKind::Recent, HitKind::Other];
        let rects = [rect(0, 0, W, 72), rect(0, 72, W, 106)];
        assert_eq!(
            zone_at_rects(&kinds, &rects, 200, 90),
            Some((1, Zone::None, false))
        );
    }

    #[test]
    fn selchange_gate_mouse_icon_fires_no_select() {
        // Simulated order: mouse-down changes selection + SELCHANGE,
        // then LBUTTONUP hit-test resolves the icon → toggle only.
        let mut gate = SelchangeGate::new();
        let mut selects = 0u32;
        gate.on_mouse_down();
        if gate.on_selchange() == SelAction::Select {
            selects += 1;
        }
        gate.on_mouse_up();
        assert_eq!(selects, 0, "icon click must not also fire ContactSelected");
        // The LBUTTONUP path resolves the same point to the icon zone.
        let kinds = [HitKind::Recent];
        let rects = [rect(0, 0, W, 72)];
        assert_eq!(
            zone_at_rects(&kinds, &rects, PIN_CX, 30),
            Some((0, Zone::Pin, false))
        );
    }

    #[test]
    fn selchange_gate_mouse_body_selects_exactly_once() {
        // Mouse-down SELCHANGE is gated; the LBUTTONUP body hit is the
        // one and only ContactSelected of the gesture.
        let mut gate = SelchangeGate::new();
        let mut selects = 0u32;
        gate.on_mouse_down();
        if gate.on_selchange() == SelAction::Select {
            selects += 1;
        }
        gate.on_mouse_up();
        let kinds = [HitKind::Recent];
        let rects = [rect(0, 0, W, 72)];
        match zone_at_rects(&kinds, &rects, 10, 30) {
            Some((_, Zone::Body, _)) => selects += 1,
            other => panic!("body point must hit Body, got {other:?}"),
        }
        assert_eq!(selects, 1);
    }

    #[test]
    fn selchange_gate_keyboard_always_selects() {
        let mut gate = SelchangeGate::new();
        assert_eq!(gate.on_selchange(), SelAction::Select);
        // And again after a completed mouse gesture (gate released).
        gate.on_mouse_down();
        gate.on_mouse_up();
        assert_eq!(gate.on_selchange(), SelAction::Select);
        assert!(!gate.in_gesture());
    }
}
