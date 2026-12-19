//! CPUI Danh bạ bubble (owner chốt phương án A: VUÔNG 44x44, bo góc r=8,
//! TUYỆT ĐỐI không tròn) — cửa sổ CPUI nhỏ riêng, cùng style panel
//! (màu/border/shadow/icon danh bạ), vẽ vector antialiased không icon font.
//!
//! Pure geometry + view; host (`app.rs`) creates the CPUI window at
//! [`bubble_position_for`] (or the saved per-monitor position), routes
//! clicks to `PanelState::bubble_clicked`, and owns the separate tooltip
//! window (S2: tooltip bubble cửa sổ riêng, không đè/không cắt).

use cpui::*;
pub use zrust_notify_cpui::winpos::{BubblePositions, SavedBubble};

pub const BUBBLE_SIZE: f32 = 44.0;
pub const BUBBLE_RADIUS: f32 = 8.0;
pub const BUBBLE_TIP: &str = "Danh bạ — bấm để mở";
pub const BUBBLE_TIP_W: f32 = 164.0;
pub const BUBBLE_TIP_H: f32 = 28.0;
/// Gap between bubble and its separate tooltip window (logical px).
pub const BUBBLE_TIP_GAP: f32 = 8.0;
/// CPUI click-vs-drag distance is 4 logical px per axis (`DOUBLE_CLICK_DISTANCE`).
pub const DRAG_DISTANCE: f32 = 4.0;
pub const TOOLTIP_DELAY_MS: i64 = 400;

// Same palette as contacts_cpui / mockup A.
const FILL_REST: u32 = 0x1c1e20;
const FILL_HOVER: u32 = 0x1d3631;
const FILL_PRESS: u32 = 0x19191c;
const ICON_REST: u32 = 0xb3bec7;
const ICON_HOVER: u32 = 0x79f1d9;
const TEAL: u32 = 0x4dd7c1;

/// Bubble top-left in logical px: left dock edge `work.left`, vertically
/// centered in the work area, clamped inside the work area (negative monitor
/// coordinates included).
pub fn bubble_position(work_logical: (i32, i32, i32, i32)) -> (f32, f32) {
    let (left, top, right, bottom) = work_logical;
    let y = top + (bottom - top - BUBBLE_SIZE as i32) / 2;
    let max_x = right - BUBBLE_SIZE as i32;
    let max_y = bottom - BUBBLE_SIZE as i32;
    (left.clamp(left, max_x.max(left)) as f32, y.clamp(top, max_y.max(top)) as f32)
}

/// Clamp a dropped bubble top-left (logical px) fully inside the work area
/// of its monitor: all four edges, negative-origin monitors, work areas
/// smaller than 44px, any DPI (caller supplies logical work area).
pub fn clamp_bubble(work_logical: (i32, i32, i32, i32), x: f32, y: f32) -> (f32, f32) {
    let (left, top, right, bottom) = work_logical;
    let max_x = (right - BUBBLE_SIZE as i32).max(left);
    let max_y = (bottom - BUBBLE_SIZE as i32).max(top);
    let cx = if x.is_finite() { x } else { left as f32 };
    let cy = if y.is_finite() { y } else { top as f32 };
    (
        cx.clamp(left as f32, max_x as f32),
        cy.clamp(top as f32, max_y as f32),
    )
}

/// Physical Win32 work area (per-monitor DPI aware) → logical CPUI position.
/// Uses the same system-DPI conversion as the contacts panel options.
pub fn bubble_position_for(work_physical: (i32, i32, i32, i32), system_scale: f32) -> (f32, f32) {
    bubble_position(zrust_notify_cpui::winpos::logical_work_area(work_physical, system_scale))
}

/// Position of the separate tooltip window (top-left logical px): beside the
/// bubble on the side with room (right, else left), else above/below, and
/// finally hard-clamped to all four work-area edges so it never covers the
/// bubble and is never clipped by the monitor edge.
pub fn bubble_tip_position(
    bubble: (f32, f32),
    work_logical: (i32, i32, i32, i32),
) -> (f32, f32) {
    let (left, top, right, bottom) = work_logical;
    let (l, t, r, b) = (left as f32, top as f32, right as f32, bottom as f32);
    let (bx, by) = bubble;
    let gap = BUBBLE_TIP_GAP;
    let right_x = bx + BUBBLE_SIZE + gap;
    let left_x = bx - gap - BUBBLE_TIP_W;
    let centred_y = by + (BUBBLE_SIZE - BUBBLE_TIP_H) / 2.0;
    let (mut x, mut y) = if right_x + BUBBLE_TIP_W <= r {
        (right_x, centred_y)
    } else if left_x >= l {
        (left_x, centred_y)
    } else {
        // No horizontal room: above, else below, horizontally centred on bubble.
        let cx = bx + (BUBBLE_SIZE - BUBBLE_TIP_W) / 2.0;
        let above_y = by - gap - BUBBLE_TIP_H;
        let below_y = by + BUBBLE_SIZE + gap;
        if above_y >= t {
            (cx, above_y)
        } else if below_y + BUBBLE_TIP_H <= b {
            (cx, below_y)
        } else {
            (cx, centred_y)
        }
    };
    let max_x = if r - BUBBLE_TIP_W >= l { r - BUBBLE_TIP_W } else { l };
    let max_y = if b - BUBBLE_TIP_H >= t { b - BUBBLE_TIP_H } else { t };
    x = x.clamp(l, max_x);
    y = y.clamp(t, max_y);
    (x, y)
}

fn lerp(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let ch = |shift: u32| {
        let x = ((a >> shift) & 0xff) as f32;
        let y = ((b >> shift) & 0xff) as f32;
        (((x + (y - x) * t).round()) as u32 & 0xff) << shift
    };
    ch(16) | ch(8) | ch(0)
}

/// Vector "contact card" icon: card frame, head, shoulders, 2 text lines.
fn draw_contacts_icon(p: &mut Painter<'_>, x: f32, y: f32, size: f32, color: Color) {
    let s = size / 24.0;
    let stroke = 1.9 * s;
    {
        let mut line = |a: (f32, f32), b: (f32, f32)| {
            p.line((x + a.0 * s, y + a.1 * s), (x + b.0 * s, y + b.1 * s), stroke, color)
        };
        for (a, b) in [
            ((5., 3.), (19., 3.)),
            ((19., 3.), (19., 21.)),
            ((19., 21.), (5., 21.)),
            ((5., 21.), (5., 3.)),
        ] {
            line(a, b);
        }
        line((6.5, 17.5), (9., 15.2));
        line((9., 15.2), (11.5, 15.2));
        line((11.5, 15.2), (13.5, 17.5));
        line((14.5, 8.), (17., 8.));
        line((14.5, 12.5), (17., 12.5));
    }
    p.circle((x + 10. * s, y + 9.5 * s), 2.6 * s, stroke, color);
}

#[derive(Default)]
pub struct BubbleView {
    press: bool,
    press_at: Option<(f32, f32)>,
    dragging: bool,
    hovered: bool,
    dropped: bool,
    /// Drag handed to CPUI's native move loop; position tracking stays active
    /// until the final settled drop is emitted (click flushes it too).
    drag_tracking: bool,
    drag_start: Option<(f32, f32)>,
    drag_seen: Option<(f32, f32)>,
    drag_changed_at: i64,
    drag_emitted: Option<(f32, f32)>,
    dropped_at: Option<(f32, f32)>,
}

/// How long the window position must stay unchanged after CPUI 0.4.0 forces
/// `input.down=false` (right after posting the async OS drag) before the
/// position is considered the final drop. Later moves re-arm the timer.
pub const DRAG_SETTLE_MS: i64 = 200;

impl BubbleView {
    /// Draw the 44x44 bubble and drive CPUI drag/click. Returns true only for
    /// a full click (press+release inside without dragging). A press calls
    /// `ui.drag_window()`; CPUI waits for its own 4px click-vs-drag distance
    /// and swallows the release when a drag starts, so no click is emitted.
    fn emit_drop_at(&mut self, position: Option<(f32, f32)>) {
        self.dropped = true;
        self.dropped_at = position;
        if let Some(p) = position {
            self.drag_emitted = Some(p);
        }
    }

    pub fn ui(&mut self, ui: &mut Ui<'_>, now: i64) -> bool {
        let pointer = ui.pointer();
        let down = ui.input().down;
        let released = ui.input().released;
        let window_pos = ui.window_position();
        let inside = pointer.is_some_and(|(x, y)| x >= 0. && x < BUBBLE_SIZE && y >= 0. && y < BUBBLE_SIZE);
        self.hovered = inside;
        if ui.input().pressed {
            if self.drag_tracking {
                // A click right after a drag must see the final position even
                // before the settle timer fired: flush it on the new press.
                if window_pos.is_some() && window_pos != self.drag_emitted {
                    self.emit_drop_at(window_pos);
                }
                self.drag_tracking = false;
                self.drag_start = None;
                self.drag_seen = None;
                self.drag_emitted = None;
            }
            if inside {
                self.press = true;
                self.press_at = pointer;
                self.dragging = false;
            } else {
                self.press = false;
                self.press_at = None;
            }
        }
        let mut drag_frame = false;
        if self.press && down {
            if let (Some(a), Some(b)) = (self.press_at, pointer) {
                if (b.0 - a.0).abs() > DRAG_DISTANCE || (b.1 - a.1).abs() > DRAG_DISTANCE {
                    drag_frame = true;
                }
            }
            // CPUI owns the actual native move (threshold + modal OS loop).
            ui.drag_window();
            if drag_frame {
                self.press = false;
                self.press_at = None;
                self.dragging = true;
                self.drag_tracking = true;
                self.drag_start = window_pos;
                self.drag_seen = window_pos;
                self.drag_changed_at = now;
                self.drag_emitted = None;
                self.dropped_at = None;
            }
        }
        if self.drag_tracking {
            if let Some(p) = window_pos {
                if self.drag_seen != Some(p) {
                    self.drag_seen = Some(p);
                    self.drag_changed_at = now;
                }
            }
            if self.dragging {
                if released {
                    // Real release delivered (harness / OS did not swallow it).
                    self.dragging = false;
                    self.drag_tracking = false;
                    self.emit_drop_at(window_pos);
                } else if !down {
                    // CPUI 0.4.0 forces input.down=false immediately after
                    // posting the async OS drag. Do not emit/persist yet.
                    self.dragging = false;
                }
            }
            if self.drag_tracking && !self.dragging && released {
                if window_pos.is_some() {
                    if window_pos != self.drag_emitted {
                        self.emit_drop_at(window_pos);
                    }
                } else if self.drag_emitted.is_none() {
                    self.emit_drop_at(None);
                }
                self.drag_tracking = false;
            } else if self.drag_tracking && !self.dragging && !down {
                if let Some(p) = window_pos {
                    let moved_from_start = self.drag_start != Some(p);
                    let new_position = self.drag_emitted != Some(p);
                    if moved_from_start
                        && new_position
                        && now.saturating_sub(self.drag_changed_at) >= DRAG_SETTLE_MS
                    {
                        self.emit_drop_at(Some(p));
                    }
                }
            }
        }
        let visual_drag = drag_frame || (self.dragging && down);
        let visual_press = (self.press && down) || visual_drag;
        let hover = ui.animate("bubble-hover", if inside && !visual_press { 1.0 } else { 0.0 });
        let press_anim = ui.animate("bubble-press", if visual_press { 1.0 } else { 0.0 });
        let mut clicked = false;
        if ui.input().released {
            clicked = self.press && inside;
            self.press = false;
            self.press_at = None;
            self.dragging = false;
        }
        if inside || visual_press {
            ui.set_cursor(if visual_press { CursorIcon::Grabbing } else { CursorIcon::Grab });
        }
        ui.canvas(BUBBLE_SIZE as i32, BUBBLE_SIZE as i32).paint(|p| {
            let fill = lerp(lerp(FILL_REST, FILL_HOVER, hover), FILL_PRESS, press_anim);
            let border = if press_anim > 0.01 {
                Color::hex(TEAL).alpha(0.75 * press_anim)
            } else if hover > 0.01 {
                Color::hex(TEAL).alpha(0.4 * hover)
            } else {
                Color::hex(0xffffff).alpha(0.125)
            };
            p.rounded(Rect::new(0., 0., BUBBLE_SIZE, BUBBLE_SIZE), BUBBLE_RADIUS, border);
            p.rounded(
                Rect::new(1., 1., BUBBLE_SIZE - 2., BUBBLE_SIZE - 2.),
                BUBBLE_RADIUS - 1.,
                Color::hex(fill),
            );
            let icon = if press_anim > 0.01 { TEAL } else { lerp(ICON_REST, ICON_HOVER, hover) };
            draw_contacts_icon(p, 10., 10., 24., Color::hex(icon));
        });
        if hover > 0.01 && hover < 0.99 || (hover > 0.01 && !inside) {
            ui.request_repaint();
        }
        clicked
    }

    /// Pointer is over the bubble this frame.
    pub fn hovering(&self) -> bool {
        self.hovered
    }

    /// Pressed or dragging: the separate tooltip must stay hidden.
    pub fn busy(&self) -> bool {
        self.press
            || self.dragging
            || (self.drag_tracking
                && (self.drag_seen != self.drag_start || self.drag_emitted != self.drag_seen))
    }

    /// True once on the frame a drag's final settled position is ready; host
    /// clamps and persists the bubble position on that frame.
    pub fn take_dropped(&mut self) -> bool {
        std::mem::take(&mut self.dropped)
    }

    /// Final position observed for the last emitted drop, if the platform
    /// reported one. Host prefers this over a possibly stale window read.
    pub fn dropped_at(&self) -> Option<(f32, f32)> {
        self.dropped_at
    }
}

/// Paint the separate tooltip window content (S2): dark pill + full text.
pub fn bubble_tip_ui(ui: &mut Ui<'_>) {
    ui.canvas(BUBBLE_TIP_W as i32, BUBBLE_TIP_H as i32).paint(|p| {
        p.rounded(Rect::new(0., 0., BUBBLE_TIP_W, BUBBLE_TIP_H), 6., Color::hex(0xffffff).alpha(0.16));
        p.rounded(Rect::new(1., 1., BUBBLE_TIP_W - 2., BUBBLE_TIP_H - 2.), 5., Color::hex(0x111315));
        p.text(Font::ui(12.), (11., 6.), BUBBLE_TIP, Color::hex(0xe6edf3));
    });
}

/// Rendered frame of the bubble window (offscreen test helper): returns the
/// painted pixel at the bubble center and the rendered size.
pub fn bubble_fill_pixel(pixels: &[u32], w: usize) -> Option<u32> {
    pixels.get((BUBBLE_SIZE as usize / 2) * w + BUBBLE_SIZE as usize / 2).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bubble_is_square_44_r8_not_round() {
        assert_eq!(BUBBLE_SIZE, 44.0);
        assert_eq!(BUBBLE_RADIUS, 8.0);
        assert!(BUBBLE_RADIUS * 2.0 < BUBBLE_SIZE, "r=8 ≠ pill/circle");
        assert!(BUBBLE_TIP.contains("bấm để mở"));
    }

    #[test]
    fn bubble_position_left_edge_vertical_center_clamped() {
        assert_eq!(bubble_position((0, 0, 1920, 1040)), (0.0, 498.0));
        assert_eq!(bubble_position((-1920, 0, 0, 1080)), (-1920.0, 518.0));
        assert_eq!(bubble_position((60, 10, 1920, 1050)), (60.0, 508.0));
        let (x, y) = bubble_position((0, 0, 30, 30));
        assert!(x >= 0.0 && y >= 0.0, "clamped inside tiny work area");
    }

    #[test]
    fn bubble_position_converts_physical_to_logical_at_150_and_negative_monitor() {
        assert_eq!(bubble_position_for((0, 0, 2880, 1560), 1.5), (0.0, 498.0));
        let (x, y) = bubble_position_for((-3840, 0, 0, 1560), 1.5);
        assert_eq!(x, -2560.0);
        assert!(y >= 0.0);
        assert_eq!(bubble_position_for((-1920, 0, 0, 1040), 1.0), (-1920.0, 498.0));
    }

    #[test]
    fn clamp_bubble_all_dpis_edges_negative_and_tiny_work_area() {
        // 100/125/150/200% logical work areas from physical 1920x1040 equivalents.
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let work = zrust_notify_cpui::winpos::logical_work_area(
                (0, 0, (1920.0 * scale) as i32, (1040.0 * scale) as i32),
                scale,
            );
            assert_eq!(clamp_bubble(work, -500.0, -500.0), (0.0, 0.0));
            assert_eq!(clamp_bubble(work, 9999.0, 9999.0), (1920.0 - 44.0, 1040.0 - 44.0));
        }
        // Negative secondary monitor.
        assert_eq!(clamp_bubble((-1920, 0, 0, 1080), -5000.0, 9999.0), (-1920.0, 1080.0 - 44.0));
        // Work area smaller than the bubble: pinned to top-left, never off-screen.
        assert_eq!(clamp_bubble((10, 20, 40, 50), 500.0, 500.0), (10.0, 20.0));
        assert_eq!(clamp_bubble((0, 0, 30, 30), -5.0, -5.0), (0.0, 0.0));
        // NaN falls back inside the work area.
        assert_eq!(clamp_bubble((0, 0, 1920, 1040), f32::NAN, f32::NAN), (0.0, 0.0));
    }

    #[test]
    fn tooltip_position_four_edges_never_overlaps_or_clips() {
        let work = (0, 0, 1920, 1040);
        let overlaps = |t: (f32, f32), b: (f32, f32)| {
            t.0 < b.0 + BUBBLE_SIZE && t.0 + BUBBLE_TIP_W > b.0
                && t.1 < b.1 + BUBBLE_SIZE && t.1 + BUBBLE_TIP_H > b.1
        };
        let inside = |t: (f32, f32)| {
            t.0 >= 0.0 && t.1 >= 0.0
                && t.0 + BUBBLE_TIP_W <= 1920.0 && t.1 + BUBBLE_TIP_H <= 1040.0
        };
        // Left edge bubble: tooltip to the right, vertically centred.
        let b = (0.0, 498.0);
        let t = bubble_tip_position(b, work);
        assert_eq!(t, (52.0, 506.0));
        assert!(!overlaps(t, b) && inside(t));
        // Right edge bubble: tooltip to the left.
        let b = (1920.0 - 44.0, 498.0);
        let t = bubble_tip_position(b, work);
        assert!(!overlaps(t, b) && inside(t));
        assert!(t.0 + BUBBLE_TIP_W <= b.0);
        // Top edge: still clamped below the top edge and beside bubble.
        let b = (0.0, 0.0);
        let t = bubble_tip_position(b, work);
        assert!(!overlaps(t, b) && inside(t));
        assert!(t.1 >= 0.0);
        // Bottom edge: centred tooltip clamped above the bottom edge.
        let b = (0.0, 1040.0 - 44.0);
        let t = bubble_tip_position(b, work);
        assert!(!overlaps(t, b) && inside(t));
        assert!(t.1 + BUBBLE_TIP_H <= 1040.0);
        // Negative monitor right edge.
        let neg = (-1920, 0, 0, 1080);
        let b = (-44.0, 1000.0);
        let t = bubble_tip_position(b, neg);
        assert!(!overlaps(t, b));
        assert!(t.0 >= -1920.0 && t.0 + BUBBLE_TIP_W <= 0.0 && t.1 + BUBBLE_TIP_H <= 1080.0 && t.1 >= 0.0);
        // Tiny work area: hard clamp to top-left.
        let t = bubble_tip_position((0.0, 0.0), (0, 0, 100, 20));
        assert_eq!(t, (0.0, 0.0));
    }

    struct BubProbe {
        view: BubbleView,
        now: i64,
        drops: Vec<Option<(f32, f32)>>,
        clicks: usize,
    }
    impl cpui::App for BubProbe {
        fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
            if self.view.ui(ui, self.now) {
                self.clicks += 1;
            }
            if self.view.take_dropped() {
                self.drops.push(ui.window_position());
            }
            self.now += 16;
        }
    }
    fn bub_harness() -> cpui_test::Harness<BubProbe> {
        let mut theme = cpui::Theme::dark();
        theme.motion = 0.0;
        let probe = BubProbe { view: BubbleView::default(), now: 0, drops: Vec::new(), clicks: 0 };
        cpui_test::Harness::with(cpui_test::Setup::new().size(44, 44).theme(theme), probe)
    }

    /// CPUI 0.4.0 view.rs:663-667 forces input.down=false right after posting
    /// an asynchronous OS drag; a frame drawn during the native move loop
    /// still reads the drag-start window_position. That must neither emit
    /// dropped nor persist the start/intermediate position; only the settled
    /// final drop position is emitted.
    #[test]
    fn bub_b_cpui_forced_down_false_waits_for_final_drop_position() {
        let mut h = bub_harness();
        h.ctx.set_window_position(Some((0.0, 498.0)));
        for _ in 0..2 { h.frame(); }
        h.press_at((10.0, 10.0));
        let out = h.move_to((22.0, 10.0));
        assert!(out.drag_window, "CPUI native drag requested once past 4px");
        // CPUI forces down=false immediately after posting the async OS drag.
        h.ctx.input.down = false;
        h.ctx.set_window_position(Some((0.0, 498.0)));
        h.frame();
        assert!(h.app.drops.is_empty(), "must not persist the drag-start position");
        // Intermediate position while the native move loop is still running.
        h.ctx.set_window_position(Some((320.0, 300.0)));
        for _ in 0..3 { h.frame(); }
        assert!(h.app.drops.is_empty(), "must not persist an intermediate drag position");
        // Final position after the native loop settles.
        h.ctx.set_window_position(Some((700.0, 300.0)));
        for _ in 0..20 { h.frame(); }
        assert_eq!(h.app.drops.last().copied(), Some(Some((700.0, 300.0))));
        assert_eq!(h.app.clicks, 0, "drag must never become a click");
    }

    #[test]
    fn bub_b_click_under_4px_is_click_without_drop() {
        let mut h = bub_harness();
        h.ctx.set_window_position(Some((0.0, 498.0)));
        for _ in 0..2 { h.frame(); }
        h.press_at((10.0, 10.0));
        h.move_to((12.0, 12.0)); // 2px: under the 4px drag threshold
        h.release_at((12.0, 12.0));
        for _ in 0..5 { h.frame(); }
        assert_eq!(h.app.clicks, 1, "short press inside bubble is a click");
        assert!(h.app.drops.is_empty(), "click must not persist a position");
    }

    #[test]
    fn bub_b_click_right_after_drag_flushes_final_position() {
        let mut h = bub_harness();
        h.ctx.set_window_position(Some((0.0, 498.0)));
        for _ in 0..2 { h.frame(); }
        h.press_at((10.0, 10.0));
        let out = h.move_to((22.0, 10.0));
        assert!(out.drag_window);
        h.ctx.input.down = false;
        h.ctx.set_window_position(Some((700.0, 300.0)));
        h.frame(); // not yet settled (needs settle window)
        assert!(h.app.drops.is_empty());
        // Immediate click after release: final position must be flushed before
        // the click opens the panel.
        h.ctx.input.pointer = Some((10.0, 10.0));
        h.ctx.input.pressed = true;
        h.ctx.input.down = true;
        h.frame();
        assert_eq!(h.app.drops.last().copied(), Some(Some((700.0, 300.0))),
            "new press flushes the final drag position");
        h.ctx.input.pressed = false;
        h.ctx.input.released = true;
        h.ctx.input.down = false;
        h.frame();
        assert_eq!(h.app.clicks, 1, "click after drag opens the panel");
    }
}
