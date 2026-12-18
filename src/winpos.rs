//! Main-window placement geometry (pure, no GUI) and the per-monitor saved
//! entry shape persisted in `.env`.
//!
//! Units: all values here are LOGICAL pixels, the unit CPUI uses for
//! `Options::position`, `Options::size`, `Ui::window_position` and
//! `Ui::monitors()[i].work_area` (see CPUI `crates/cpui/src/window.rs`).
//! Callers convert the Win32 physical work area once with the monitor scale.
//!
//! Geometry model: `x`/`y` are the OUTER top-left corner (with title bar, as
//! `Ui::window_position` reports it and `Options::position` consumes it);
//! `w`/`h` are the CONTENT size (`Options::size` / `Ui::window_size`). CPUI
//! does not expose the outer size, so the decorated title bar is modelled by
//! `CHROME_HEIGHT` for bottom-edge constraints.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Logical content size the main window asks for when nothing is saved.
pub const DEFAULT_WIDTH: i32 = 720;
pub const DEFAULT_HEIGHT: i32 = 920;
/// Floor mirroring `main_options().min_size(430, 500)`.
pub const MIN_WIDTH: i32 = 430;
pub const MIN_HEIGHT: i32 = 500;
/// Default placement: top gap under the work-area top and minimum gap
/// between the decorated bottom edge and the work-area bottom.
pub const TOP_GAP: i32 = 24;
pub const BOTTOM_GAP: i32 = 16;
/// Height of the decorated title bar/border reserved for the bottom edge.
pub const CHROME_HEIGHT: i32 = 32;

/// One rectangle in logical pixels: `(left, top, right, bottom)`.
pub type WorkArea = (i32, i32, i32, i32);

/// Outer top-left position plus content size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placement {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// Saved entry for one monitor device (`\\.\DISPLAY1` → x/y outer top-left and
/// w/h content size, logical pixels).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedWindow {
    pub x: i32,
    pub y: i32,
    #[serde(default)]
    pub w: i32,
    #[serde(default)]
    pub h: i32,
}

impl SavedWindow {
    pub fn placement(&self) -> Placement {
        Placement { x: self.x, y: self.y, w: self.w, h: self.h }
    }
    pub fn from_placement(p: Placement) -> Self {
        Self { x: p.x, y: p.y, w: p.w, h: p.h }
    }
}

/// Persisted map monitor device -> saved window placement.
pub type WindowPositions = BTreeMap<String, SavedWindow>;

/// Saved Danh bạ bubble top-left (logical px) per monitor device.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedBubble {
    pub x: i32,
    pub y: i32,
}

/// Persisted map monitor device -> saved bubble position (logical px).
pub type BubblePositions = BTreeMap<String, SavedBubble>;

fn work_size(work: WorkArea) -> (i32, i32) {
    ((work.2 - work.0).max(1), (work.3 - work.1).max(1))
}

/// Default placement for a monitor with no saved position: high on the
/// monitor, horizontally centred, bottom edge at least `BOTTOM_GAP` above
/// the work-area bottom, content shrunk to fit while respecting the
/// 430x500 floor whenever the work area can hold it.
pub fn default_geometry(work: WorkArea, desired: (i32, i32)) -> Placement {
    let (work_w, work_h) = work_size(work);
    // Width: desired, shrunk to the work area, never below the floor unless
    // the work area itself is narrower.
    let max_w = work_w;
    let min_w = MIN_WIDTH.min(max_w);
    let w = desired.0.clamp(min_w, max_w.max(min_w)).min(max_w);

    // Height: leave the top gap, bottom gap and title chrome inside the work
    // area; shrink toward the floor, then clamp so the outer rect fits.
    let max_outer_h = (work_h - TOP_GAP - BOTTOM_GAP).max(1);
    let max_h = (max_outer_h - CHROME_HEIGHT).max(1);
    let min_h = MIN_HEIGHT.min(max_h);
    let h = desired.1.clamp(min_h, max_h.max(min_h)).min(max_h);

    let x = work.0 + (work_w - w) / 2;
    // Top starts TOP_GAP below the work-area top; the outer bottom must stay
    // BOTTOM_GAP above the work-area bottom, or the work-area top.
    let lowest_y = (work.3 - BOTTOM_GAP - CHROME_HEIGHT - h).max(work.1);
    let y = (work.1 + TOP_GAP).min(lowest_y).max(work.1);
    Placement { x, y, w, h }
}

/// Clamp any placement fully inside `work`: all four sides, negative-origin
/// monitors, work areas that changed or shrank, and sizes below the floor.
pub fn clamp(work: WorkArea, placement: Placement) -> Placement {
    let (work_w, work_h) = work_size(work);
    let max_w = work_w.max(1);
    let min_w = MIN_WIDTH.min(max_w);
    let w = placement.w.clamp(min_w, max_w).min(max_w);

    let max_h = (work_h - CHROME_HEIGHT).max(1);
    let min_h = MIN_HEIGHT.min(max_h);
    let h = placement.h.clamp(min_h, max_h).min(max_h);

    let max_x = work.2 - w;
    let x = placement.x.clamp(work.0, max_x.max(work.0)).min(max_x.max(work.0));
    let max_y = work.3 - CHROME_HEIGHT - h;
    let y = placement.y.clamp(work.1, max_y.max(work.1)).min(max_y.max(work.1));
    Placement { x, y, w, h }
}

/// Convert a Win32 physical work area to logical pixels for CPUI: divide the
/// edges by the scale (physical pixels per logical pixel).
pub fn logical_work_area(physical: WorkArea, scale: f32) -> WorkArea {
    let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
    let conv = |v: i32| (v as f32 / scale).round() as i32;
    (conv(physical.0), conv(physical.1), conv(physical.2), conv(physical.3))
}

/// Whether a point (logical window centre) lies inside a work area.
pub fn work_area_contains(work: WorkArea, x: i32, y: i32) -> bool {
    x >= work.0 && x < work.2 && y >= work.1 && y < work.3
}

#[cfg(test)]
mod tests {
    use super::*;

    const HD: WorkArea = (0, 0, 1920, 1040); // 1080 screen minus 40px taskbar

    #[test]
    fn default_is_high_centred_and_bottom_never_covered() {
        let p = default_geometry(HD, (DEFAULT_WIDTH, DEFAULT_HEIGHT));
        assert_eq!(p.y, 24);
        assert_eq!(p.x, (1920 - DEFAULT_WIDTH) / 2);
        assert_eq!(p.w, 720);
        // 1040 - 24 top gap - 16 bottom gap - 32 chrome = 968 max content,
        // so the 920 request fits with its bottom clear of the taskbar.
        assert_eq!(p.h, DEFAULT_HEIGHT);
        assert!(p.y + CHROME_HEIGHT + p.h <= HD.3 - BOTTOM_GAP);
        assert!(p.x >= HD.0 && p.x + p.w <= HD.2);
    }

    #[test]
    fn default_shrinks_on_short_work_area_and_respects_floor() {
        // 768-high laptop minus taskbar = 728: available content 728-40-32=656.
        let work = (0, 0, 1366, 728);
        let p = default_geometry(work, (DEFAULT_WIDTH, DEFAULT_HEIGHT));
        assert_eq!(p.y, 24);
        assert_eq!(p.h, 656);
        assert!(p.h >= MIN_HEIGHT);
        assert!(p.y + CHROME_HEIGHT + p.h <= work.3 - BOTTOM_GAP);
        assert_eq!(p.w, 720);
        // Narrow work area shrinks width, not below the floor if it fits.
        let narrow = (0, 0, 800, 728);
        let p = default_geometry(narrow, (DEFAULT_WIDTH, DEFAULT_HEIGHT));
        assert_eq!(p.w, 720); // still fits 800
        let tiny = (0, 0, 500, 400);
        let p = default_geometry(tiny, (DEFAULT_WIDTH, DEFAULT_HEIGHT));
        assert_eq!(p.w, 500);
        assert_eq!(p.x, 0);
        assert!(p.h <= 400 - CHROME_HEIGHT);
        assert!(p.y >= tiny.1);
        assert!(p.y + CHROME_HEIGHT + p.h <= tiny.3);
    }

    #[test]
    fn clamp_four_sides_and_small_work_area() {
        let base = Placement { x: 100, y: 100, w: 720, h: 920 };
        // Left/top off-screen.
        let p = clamp(HD, Placement { x: -500, y: -300, ..base });
        assert_eq!((p.x, p.y), (0, 0));
        // Right/bottom off-screen (past the taskbar).
        let p = clamp(HD, Placement { x: 5000, y: 5000, ..base });
        assert_eq!(p.x, 1920 - 720);
        assert_eq!(p.y, 1040 - CHROME_HEIGHT - 920);
        assert!(p.y + CHROME_HEIGHT + p.h <= HD.3);
        // Oversized saved size is shrunk into the work area.
        let p = clamp(HD, Placement { x: 10, y: 10, w: 4000, h: 4000 });
        assert_eq!(p.w, 1920);
        assert_eq!(p.h, 1040 - CHROME_HEIGHT);
        assert_eq!((p.x, p.y), (0, 0));
        // Below-floor saved size raised to the 430x500 floor when possible.
        let p = clamp(HD, Placement { x: 50, y: 50, w: 100, h: 100 });
        assert_eq!((p.w, p.h), (MIN_WIDTH, MIN_HEIGHT));
        assert_eq!((p.x, p.y), (50, 50));
        // Work area smaller than the floor: keep the floor only if it fits;
        // otherwise the outer rect still sits inside the work area.
        let tiny = (0, 0, 400, 480);
        let p = clamp(tiny, Placement { x: -9999, y: 9999, w: 720, h: 920 });
        assert_eq!(p.w, 400);
        assert_eq!(p.h, 480 - CHROME_HEIGHT);
        assert_eq!((p.x, p.y), (0, 0));
        assert!(p.y + CHROME_HEIGHT + p.h <= tiny.3);
    }

    #[test]
    fn clamp_handles_negative_origin_monitor_and_changed_work_area() {
        // A monitor to the left of the primary: negative coordinates.
        let left: WorkArea = (-1920, -200, 0, 840);
        let p = clamp(left, Placement { x: 50, y: 100, w: 720, h: 920 });
        assert!(p.x >= left.0 && p.x + p.w <= left.2);
        assert!(p.y >= left.1 && p.y + CHROME_HEIGHT + p.h <= left.3);
        assert_eq!(p.x, -720); // pushed to right edge 0 - 720
        assert_eq!(p.y, 840 - CHROME_HEIGHT - 920); // pulled up, bottom at -200+1040
        assert_eq!(p.y, -112);
        // Saved position inside the old larger work area now outside the
        // shrunken one: clamped inside on all sides.
        let changed: WorkArea = (-1920, -200, 0, 400);
        let p = clamp(changed, Placement { x: -1900, y: 300, w: 720, h: 920 });
        assert_eq!(p.x, -1900);
        // Work height is 400 - (-200) = 600 logical px.
        assert_eq!(p.h, 600 - CHROME_HEIGHT);
        assert_eq!(p.y, -200); // max_y = 400 - 32 - 568 = -200
        assert!(p.y >= changed.1 && p.y + CHROME_HEIGHT + p.h <= changed.3);
    }

    #[test]
    fn logical_conversion_divides_physical_by_scale() {
        assert_eq!(logical_work_area((0, 0, 2560, 1400), 1.0), (0, 0, 2560, 1400));
        assert_eq!(logical_work_area((0, 0, 2560, 1400), 1.25), (0, 0, 2048, 1120));
        assert_eq!(logical_work_area((-1920, -200, 0, 840), 1.0), (-1920, -200, 0, 840));
        assert_eq!(logical_work_area((0, 0, 100, 100), 0.0), (0, 0, 100, 100));
    }
}
