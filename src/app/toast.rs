//! Presentation state is separate from delivery state: dismissed cards remain
//! drawable (but inert) just long enough to finish their exit transition.
use std::time::{Duration, Instant};

use zrust_notify_cpui::cards::Card;

pub(super) const ENTER: Duration = Duration::from_millis(180);
pub(super) const EXIT: Duration = Duration::from_millis(140);

#[derive(Clone)]
pub(super) struct Toast {
    pub card: Card,
    pub entered: Instant,
    pub exit: Option<(Instant, f32)>,
}

impl Toast {
    pub fn progress(&self, now: Instant, motion: bool) -> f32 {
        if !motion {
            return if self.exit.is_some() { 0.0 } else { 1.0 };
        }
        if let Some((start, from)) = self.exit {
            let t = (now.saturating_duration_since(start).as_secs_f32() / EXIT.as_secs_f32())
                .clamp(0.0, 1.0);
            from * (1.0 - t * t)
        } else {
            let t = (now.saturating_duration_since(self.entered).as_secs_f32()
                / ENTER.as_secs_f32())
            .clamp(0.0, 1.0);
            1.0 - (1.0 - t).powi(2)
        }
    }
}

#[derive(Default)]
pub(super) struct ToastStack {
    pub items: Vec<Toast>,
}

impl ToastStack {
    pub fn sync(&mut self, cards: &[Card], now: Instant, motion: bool) {
        for toast in &mut self.items {
            if let Some(card) = cards.iter().find(|c| c.id == toast.card.id) {
                toast.card = card.clone();
                toast.exit = None;
            } else if toast.exit.is_none() {
                toast.exit = Some((now, toast.progress(now, motion)));
            }
        }
        self.items.retain(|toast| {
            toast
                .exit
                .is_none_or(|(start, _)| motion && now.saturating_duration_since(start) < EXIT)
        });
        for card in cards {
            if !self.items.iter().any(|t| t.card.id == card.id) {
                self.items.push(Toast {
                    card: card.clone(),
                    entered: now,
                    exit: None,
                });
            }
        }
    }
}

/// The only height limit is the actual available desktop, not a fraction of it.
/// Keep a small margin on every edge; oversized content remains scrollable.
pub(super) fn geometry(
    work_area: (i32, i32, i32, i32),
    scale: f32,
    content_height: f32,
) -> ((f32, f32), (f32, f32)) {
    let (left, top, right, bottom) = work_area;
    let scale = scale.max(f32::EPSILON);
    let available_w = ((right - left) as f32 / scale).max(1.0);
    let available_h = ((bottom - top) as f32 / scale).max(1.0);
    let margin = 10.0f32
        .min((available_w - 1.0) / 2.0)
        .min((available_h - 1.0) / 2.0);
    let width = 380.0f32.min(available_w - margin * 2.0);
    let height = content_height.ceil().clamp(1.0, available_h - margin * 2.0);
    let x = right as f32 / scale - width - margin;
    let y = bottom as f32 / scale - height - margin;
    ((width, height), (x, y))
}
