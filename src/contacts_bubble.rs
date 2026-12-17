//! CPUI Danh bạ bubble (owner chốt phương án A: VUÔNG 44x44, bo góc r=8,
//! TUYỆT ĐỐI không tròn) — cửa sổ CPUI nhỏ riêng, cùng style panel
//! (màu/border/shadow/icon danh bạ), vẽ vector antialiased không icon font.
//!
//! Pure geometry + view; host (`app.rs`) creates the CPUI window at
//! [`bubble_position_for`] and routes clicks to `PanelState::bubble_clicked`.

use cpui::*;

pub const BUBBLE_SIZE: f32 = 44.0;
pub const BUBBLE_RADIUS: f32 = 8.0;
pub const BUBBLE_TIP: &str = "Danh bạ — bấm để mở";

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

/// Physical Win32 work area (per-monitor DPI aware) → logical CPUI position.
/// Uses the same system-DPI conversion as the contacts panel options.
pub fn bubble_position_for(work_physical: (i32, i32, i32, i32), system_scale: f32) -> (f32, f32) {
    bubble_position(zrust_notify_cpui::winpos::logical_work_area(work_physical, system_scale))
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
        // Card frame.
        for (a, b) in [
            ((5., 3.), (19., 3.)),
            ((19., 3.), (19., 21.)),
            ((19., 21.), (5., 21.)),
            ((5., 21.), (5., 3.)),
        ] {
            line(a, b);
        }
        // Shoulders.
        line((6.5, 17.5), (9., 15.2));
        line((9., 15.2), (11.5, 15.2));
        line((11.5, 15.2), (13.5, 17.5));
        // Two text lines.
        line((14.5, 8.), (17., 8.));
        line((14.5, 12.5), (17., 12.5));
    }
    // Head.
    p.circle((x + 10. * s, y + 9.5 * s), 2.6 * s, stroke, color);
}

#[derive(Default)]
pub struct BubbleView {
    press: bool,
}

impl BubbleView {
    /// Draw the 44x44 bubble. Returns true when a full click (press+release
    /// inside) completed this frame.
    pub fn ui(&mut self, ui: &mut Ui<'_>, _now: i64) -> bool {
        let pointer = ui.pointer();
        let down = ui.input().down;
        let inside = pointer.is_some_and(|(x, y)| x >= 0. && x < BUBBLE_SIZE && y >= 0. && y < BUBBLE_SIZE);
        let hover = ui.animate("bubble-hover", if inside { 1.0 } else { 0.0 });
        let press_anim = ui.animate("bubble-press", if self.press && inside && down { 1.0 } else { 0.0 });
        if ui.input().pressed {
            self.press = inside;
        }
        let mut clicked = false;
        if ui.input().released {
            clicked = self.press && inside;
            self.press = false;
        }
        let resp = ui.canvas(BUBBLE_SIZE as i32, BUBBLE_SIZE as i32).paint(|p| {
            let fill = lerp(lerp(FILL_REST, FILL_HOVER, hover), FILL_PRESS, press_anim);
            let border = if hover > 0.01 {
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
            let icon = lerp(ICON_REST, ICON_HOVER, hover);
            draw_contacts_icon(p, 10., 10., 24., Color::hex(icon));
        });
        // Tooltip "Danh bạ — bấm để mở" chỉ hiện khi hover, không đổi kích thước.
        if resp.hovered() {
            ui.tooltip(&resp, BUBBLE_TIP);
        }
        if hover > 0.01 && hover < 0.99 || (hover > 0.01 && !inside) {
            ui.request_repaint();
        }
        clicked
    }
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
        // 1920x1040 work area at origin → (0, 498) per mockup A.
        assert_eq!(bubble_position((0, 0, 1920, 1040)), (0.0, 498.0));
        // Negative secondary monitor: left edge = work.left (-1920), centered.
        assert_eq!(bubble_position((-1920, 0, 0, 1080)), (-1920.0, 518.0));
        // Work area with taskbar offset at top-left.
        assert_eq!(bubble_position((60, 10, 1920, 1050)), (60.0, 508.0));
        // Tiny work area: clamped inside, never off-screen.
        let (x, y) = bubble_position((0, 0, 30, 30));
        assert!(x >= 0.0 && y >= 0.0, "clamped inside tiny work area");
    }

    #[test]
    fn bubble_position_converts_physical_to_logical_at_150_and_negative_monitor() {
        // 150% DPI: physical 2880x1560 → logical 1920x1040 → (0, 498).
        assert_eq!(bubble_position_for((0, 0, 2880, 1560), 1.5), (0.0, 498.0));
        // Negative monitor physical left -3840 at 150% → logical -2560.
        let (x, y) = bubble_position_for((-3840, 0, 0, 1560), 1.5);
        assert_eq!(x, -2560.0);
        assert!(y >= 0.0);
        // 100% negative monitor: exact left edge, centered vertically.
        assert_eq!(bubble_position_for((-1920, 0, 0, 1040), 1.0), (-1920.0, 498.0));
    }
}
