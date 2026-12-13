//! Focus-independent contacts panel. All coordinates are screen pixels.

const PANEL_WIDTH: i32 = 360;
const STRIP_WIDTH: i32 = 4;
const SLIDE_MS: u64 = 200;
const TRAY_GRACE_MS: u64 = 3_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorkArea {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placement {
    pub x: i32,
    pub y: i32,
    /// Visible clip width of the dock window.
    pub width: i32,
    /// Fixed layout width used by child controls throughout the slide.
    pub layout_width: i32,
    /// Horizontal offset of the fixed-width content inside the clipped window.
    pub content_offset: i32,
    pub height: i32,
    pub activate: bool,
}

#[derive(Default, Debug)]
pub struct Dock {
    last_ms: u64,
    progress_ms: u64,
    opening: bool,
    tray_until: Option<u64>,
    escaped: bool,
}

impl Dock {
    // Keep a single reversible timeline so changing direction never jumps.
    fn advance(&mut self, now_ms: u64) {
        let elapsed = now_ms.saturating_sub(self.last_ms);
        self.last_ms = now_ms;
        self.progress_ms = if self.opening {
            self.progress_ms.saturating_add(elapsed).min(SLIDE_MS)
        } else {
            self.progress_ms.saturating_sub(elapsed)
        };
    }

    pub fn open(&mut self, now_ms: u64) {
        self.advance(now_ms);
        self.escaped = false;
        self.opening = true;
        self.tray_until = Some(now_ms.saturating_add(TRAY_GRACE_MS));
    }

    pub fn escape(&mut self) {
        self.opening = false;
        self.progress_ms = 0;
        self.tray_until = None;
        self.escaped = true;
    }

    pub fn tick(&mut self, now_ms: u64, area: WorkArea, pointer: (i32, i32)) -> Placement {
        self.advance(now_ms);
        let full = area.right.saturating_sub(area.left).clamp(0, PANEL_WIDTH);
        let strip = STRIP_WIDTH.min(full);
        let t = self.progress_ms as f64 / SLIDE_MS as f64;
        let eased = t * t * (3.0 - 2.0 * t);
        // Keep the layout at its full width and translate it behind the
        // expanding clip. Resizing child controls would squeeze their content.
        let width = strip + (f64::from(full - strip) * eased).round() as i32;
        // Move the full-width content from behind the left edge as the clip
        // opens. At full width the offset is zero; mid-slide it is negative.
        let content_offset = width - full;
        let inside = |w| {
            (area.left..area.left + w).contains(&pointer.0)
                && (area.top..area.bottom).contains(&pointer.1)
        };
        if self.escaped {
            self.escaped = inside(strip);
        } else {
            if inside(width) || self.tray_until.is_some_and(|end| now_ms >= end) {
                self.tray_until = None;
            }
            // Let the pointer move into the panel ahead of its growing edge.
            // Once closing, only the still-visible portion can reopen it.
            let hit_width = if self.opening { full } else { width };
            self.opening = self.tray_until.is_some() || inside(hit_width);
        }

        Placement {
            x: area.left,
            y: area.top,
            width,
            layout_width: full,
            content_offset,
            height: area.bottom.saturating_sub(area.top).max(0),
            activate: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: WorkArea = WorkArea {
        left: -1280,
        top: -40,
        right: 0,
        bottom: 960,
    };
    const EDGE: (i32, i32) = (-1280, -40);
    const OUT: (i32, i32) = (50, 300);

    #[test]
    fn stays_in_negative_work_area_without_activation() {
        let mut dock = Dock::default();
        dock.open(0);
        for now in (0..=SLIDE_MS).step_by(10) {
            let p = dock.tick(now, AREA, EDGE);
            assert_eq!((p.x, p.y, p.height), (-1280, -40, 1000));
            assert!((STRIP_WIDTH..=PANEL_WIDTH).contains(&p.width));
            assert!(!p.activate);
        }
        let narrow = WorkArea {
            right: -1120,
            ..AREA
        };
        assert_eq!(dock.tick(210, narrow, EDGE).width, 160);
        dock.escape();
        let tiny = WorkArea {
            right: -1278,
            ..AREA
        };
        assert_eq!(dock.tick(220, tiny, EDGE).width, 2);
    }

    #[test]
    fn tray_grace_ends_on_arrival_or_timeout() {
        let mut dock = Dock::default();
        dock.open(0);
        assert_eq!(dock.tick(500, AREA, OUT).width, PANEL_WIDTH);
        assert_eq!(dock.tick(1500, AREA, OUT).width, PANEL_WIDTH);
        dock.tick(1600, AREA, (-1100, 100));
        dock.tick(1700, AREA, OUT);
        assert_eq!(dock.tick(1900, AREA, OUT).width, STRIP_WIDTH);
        dock.open(2000);
        let end = 2000 + TRAY_GRACE_MS;
        assert_eq!(dock.tick(end, AREA, OUT).width, PANEL_WIDTH);
        assert_eq!(dock.tick(end + SLIDE_MS, AREA, OUT).width, STRIP_WIDTH);
    }

    #[test]
    fn edge_entry_and_leave_respect_exclusive_bounds() {
        let mut dock = Dock::default();
        for (i, point) in [(-1281, 0), (-1276, 0), (-1280, 960), (-1280, -41), EDGE]
            .into_iter()
            .enumerate()
        {
            assert_eq!(
                dock.tick(i as u64 * SLIDE_MS, AREA, point).width,
                STRIP_WIDTH
            );
        }
        dock.tick(810, AREA, (-1050, 100));
        assert_eq!(dock.tick(1000, AREA, (-921, 959)).width, PANEL_WIDTH);
        dock.tick(1010, AREA, (-920, 959));
        let closed = dock.tick(1210, AREA, OUT);
        assert_eq!(closed.width, STRIP_WIDTH);
        assert!(!closed.activate);
    }

    #[test]
    fn escape_hides_immediately_until_strip_exit_or_tray_action() {
        let mut dock = Dock::default();
        dock.open(0);
        dock.tick(200, AREA, OUT);
        dock.escape();
        for now in [200, 400, 800] {
            let p = dock.tick(now, AREA, EDGE);
            assert_eq!(p.width, STRIP_WIDTH);
            assert!(!p.activate);
        }
        dock.tick(900, AREA, OUT);
        dock.tick(1000, AREA, EDGE);
        assert_eq!(dock.tick(1200, AREA, EDGE).width, PANEL_WIDTH);
        dock.escape();
        dock.open(1200);
        assert_eq!(dock.tick(1400, AREA, EDGE).width, PANEL_WIDTH);
    }

    #[test]
    fn slide_eases_without_squeezing_fixed_width_content() {
        let mut dock = Dock::default();
        let placements = [0, 50, 100, 150, 200].map(|now| dock.tick(now, AREA, EDGE));
        let widths = placements.map(|p| p.width);
        let [a, b, c, d, e] = widths;
        assert!(widths.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(b - a < c - b && e - d < d - c);
        for p in placements {
            assert_eq!(p.layout_width, PANEL_WIDTH);
            assert_eq!(p.content_offset, p.width - PANEL_WIDTH);
            if p.width < PANEL_WIDTH {
                assert_ne!(p.content_offset, 0);
            }
            // The fixed-width content slides under the left-anchored clip;
            // the visible intersection grows without resizing the controls.
            let content_left = p.x + p.content_offset;
            let content_right = content_left + p.layout_width;
            let clip_left = p.x;
            let clip_right = p.x + p.width;
            assert!(content_left < clip_right);
            assert_eq!(content_right, clip_right);
            assert_eq!(clip_left, p.x);
        }
        assert_eq!(dock.tick(200, AREA, OUT).width, e);
        assert_eq!(dock.tick(250, AREA, OUT).width, d);
        assert_eq!(dock.tick(250, AREA, EDGE).width, d);
        assert_eq!(dock.tick(300, AREA, EDGE).width, e);
    }
}
