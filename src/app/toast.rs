//! Presentation state is separate from delivery state: dismissed cards remain
//! drawable (but inert) just long enough to finish their exit transition.
use std::time::{Duration, Instant};

use cpui::{Font, FontSystem, TextDirection};
use zrust_notify_cpui::cards::Card;

/// CPUI's built-in clamp uses `…`; the compact preview needs literal `...`.
/// Measure with the same font as the label, keeping shaped Unicode clusters intact.
/// Insert measured wraps explicitly so a long word cannot grow the preview's width.
pub(super) fn compact_body(text: &str, width: f32, fonts: &FontSystem, font: Font) -> String {
    let width = width.max(fonts.measure(font, "..."));
    let mut lines = Vec::new();
    let mut base = 0;
    for paragraph in text.split('\n') {
        let mut ends = vec![0];
        fonts.clusters(font, paragraph, TextDirection::of(paragraph), |cluster| {
            ends.push(cluster.range.end);
        });
        ends.sort_unstable();
        ends.dedup();
        let mut start = 0;
        loop {
            let mut end = start;
            for &next in ends.iter().filter(|&&end| end > start) {
                if fonts.measure(font, paragraph[start..next].trim_end_matches(' ')) > width {
                    break;
                }
                end = next;
            }
            // Even a cluster wider than the viewport must make forward progress.
            if end == start && start < paragraph.len() {
                end = *ends.iter().find(|&&end| end > start).unwrap();
            }
            if end < paragraph.len() {
                if let Some(space) = paragraph[start..end].rfind(' ') {
                    // A space can share a shaped cluster with combining marks.
                    if space > 0 && ends.binary_search(&(start + space + 1)).is_ok() {
                        end = start + space + 1;
                    }
                }
            }
            let line = &paragraph[start..end];
            lines.push(line.trim_end_matches(' ').to_string());
            if lines.len() == 3 && !text[base + end..].trim().is_empty() {
                let mut cut = end;
                while fonts.measure(
                    font,
                    &format!("{}...", paragraph[start..cut].trim_end_matches(' ')),
                ) > width
                {
                    cut = *ends.iter().rev().find(|&&end| end < cut).unwrap_or(&start);
                    if cut == start {
                        break;
                    }
                }
                *lines.last_mut().unwrap() =
                    format!("{}...", paragraph[start..cut].trim_end_matches(' '));
                return lines.join("\n");
            }
            if end == paragraph.len() {
                break;
            }
            start = end;
        }
        base += paragraph.len() + 1;
        if lines.len() >= 3 {
            break;
        }
    }
    text.to_string()
}

pub(super) const ENTER: Duration = Duration::from_millis(180);
pub(super) const EXIT: Duration = Duration::from_millis(140);

#[derive(Clone)]
pub(super) struct Toast {
    pub card: Card,
    pub entered: Instant,
    pub exit: Option<(Instant, f32)>,
    pub expanded: bool,
    pub focus_editor: bool,
    /// Last laid-out height of the five newest compact previews, including gaps.
    pub compact_history_height: f32,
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
                    expanded: false,
                    focus_editor: false,
                    compact_history_height: 0.0,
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
