//! Pure 240ms ease-out-cubic slide model for the CPUI contacts panel (atom impl-b2b).
//!
//! The host drives this from `Ui::contacts_ui_at` and applies the returned
//! `(offset_x, opacity)` to the panel's root CPUI container (paint-time
//! transform + opacity; nothing in the layout reflows and the window size is
//! never changed). The model never touches persistence or the tray checkmark —
//! those stay with `contacts_panel_state`.

/// Slide duration in milliseconds (owner/brief: 240ms).
pub const SLIDE_MS: u64 = 240;
/// Horizontal travel of the slide transform in logical pixels.
pub const SLIDE_SHIFT_X: f32 = 28.0;
/// CPUI motion duration in seconds (exact 240ms).
pub const SLIDE_SECONDS: f32 = SLIDE_MS as f32 / 1000.0;

/// Standard ease-out-cubic: `1 - (1 - t)^3`.
/// Values: `t=0 -> 0`, `t=0.5 -> 0.875`, `t=1 -> 1`.
pub fn ease_out_cubic(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let inv = 1.0 - t;
    1.0 - inv * inv * inv
}

/// Eased progress for an elapsed time since the slide started.
pub fn progress_at(elapsed_ms: u64) -> f32 {
    ease_out_cubic(elapsed_ms.min(SLIDE_MS) as f32 / SLIDE_MS as f32)
}

/// Transform + opacity for a slide progress in `0..=1`.
/// Returns `(offset_x, opacity)`: panel slides in 28px from the left and fades in.
pub fn transform(progress: f32) -> (f32, f32) {
    let p = progress.clamp(0.0, 1.0);
    (-SLIDE_SHIFT_X * (1.0 - p), p)
}

/// Stateful reversible slide. Timing starts on the first `value(now_ms)` call
/// after a target change, so the host can request a transition and let the
/// next rendered frame establish the clock deterministically.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slide {
    progress: f32,
    target: f32,
    anim: Option<(u64, f32, f32)>,
}

impl Default for Slide {
    fn default() -> Self {
        Self {
            progress: 1.0,
            target: 1.0,
            anim: None,
        }
    }
}

impl Slide {
    /// Jump to a fixed progress without animating (reduced motion / tests).
    pub fn snap(&mut self, progress: f32) {
        let p = progress.clamp(0.0, 1.0);
        self.progress = p;
        self.target = p;
        self.anim = None;
    }

    /// Aim at `target` (1 = open, 0 = closed); the next frame starts the
    /// 240ms ease-out-cubic clock from the current progress.
    pub fn request(&mut self, target: f32) {
        self.target = target.clamp(0.0, 1.0);
        self.anim = None;
    }

    pub fn target(&self) -> f32 {
        self.target
    }

    pub fn progress(&self) -> f32 {
        self.progress
    }

    pub fn is_animating(&self) -> bool {
        self.anim.is_some() || (self.progress - self.target).abs() > f32::EPSILON
    }

    /// Advance to `now_ms`; returns the eased progress in `0..=1`.
    pub fn value(&mut self, now_ms: u64) -> f32 {
        if (self.progress - self.target).abs() <= f32::EPSILON {
            self.progress = self.target;
            self.anim = None;
            return self.progress;
        }
        let (start, from, to) = match self.anim {
            Some(a) => a,
            None => {
                let a = (now_ms, self.progress, self.target);
                self.anim = Some(a);
                a
            }
        };
        let elapsed = now_ms.saturating_sub(start);
        if elapsed >= SLIDE_MS {
            self.progress = to;
            self.anim = None;
        } else {
            let f = elapsed as f32 / SLIDE_MS as f32;
            self.progress = from + (to - from) * ease_out_cubic(f);
        }
        let _ = (from, to);
        self.progress
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contacts_b2b_slide_duration_and_easing_constants() {
        assert_eq!(SLIDE_MS, 240, "slide duration must be exactly 240ms");
        assert!((SLIDE_SECONDS - 0.24).abs() < f32::EPSILON);
        assert_eq!(ease_out_cubic(0.0), 0.0);
        assert!((ease_out_cubic(0.5) - 0.875).abs() < 1e-6, "ease-out-cubic midpoint = 1-(0.5)^3");
        assert!((ease_out_cubic(1.0) - 1.0).abs() < 1e-6);
        assert_eq!(progress_at(0), 0.0);
        assert!((progress_at(120) - 0.875).abs() < 1e-6);
        assert_eq!(progress_at(240), 1.0);
        assert_eq!(progress_at(10_000), 1.0);
        let (ox0, op0) = transform(0.0);
        let (oxm, opm) = transform(0.5);
        let (ox1, op1) = transform(1.0);
        assert_eq!((ox0, op0), (-SLIDE_SHIFT_X, 0.0));
        assert!((oxm + SLIDE_SHIFT_X / 2.0).abs() < 1e-6 && (opm - 0.5).abs() < 1e-6);
        assert_eq!((ox1, op1), (0.0, 1.0));
    }

    #[test]
    fn contacts_b2b_slide_open_and_close_are_240ms_ease_out_cubic() {
        let mut s = Slide::default();
        // Open: 0 -> 1 over 240ms.
        s.snap(0.0);
        s.request(1.0);
        assert_eq!(s.value(1_000), 0.0, "t=0 -> 0");
        assert!((s.value(1_120) - 0.875).abs() < 1e-6, "mid -> 0.875");
        assert_eq!(s.value(1_240), 1.0, "end -> 1");
        assert!(!s.is_animating());
        // Close: 1 -> 0 over the same 240ms ease-out-cubic curve.
        s.request(0.0);
        assert!((s.value(2_000) - 1.0).abs() < 1e-6);
        assert_eq!(s.value(2_000), 1.0);
        assert!((s.value(2_120) - 0.125).abs() < 1e-6, "1 - 0.875");
        assert_eq!(s.value(2_240), 0.0);
        assert!(!s.is_animating());
        // Reversal mid-flight starts from the current progress.
        s.request(1.0);
        let _ = s.value(3_000);
        let mid_open = s.value(3_120);
        s.request(0.0);
        let _ = s.value(4_000);
        assert_eq!(s.value(4_000), mid_open);
        assert_eq!(s.value(4_240), 0.0);
    }
}
