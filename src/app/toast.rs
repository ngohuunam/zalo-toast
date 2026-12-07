//! Presentation state is separate from delivery state: dismissed cards remain
//! drawable (but inert) just long enough to finish their exit transition.
use std::ops::Range;
use std::time::{Duration, Instant};

use cpui::{Font, FontSystem, TextDirection, Ui};
use zrust_notify_cpui::cards::Card;
use zrust_notify_cpui::engine::Message;

#[derive(Clone, Default)]
pub(super) struct MessageBody {
    pub text: String,
    sender_end: usize,
    mentions: Vec<Range<usize>>,
}

impl MessageBody {
    pub fn new(message: &Message) -> Self {
        let prefix = if message.is_group && !message.sender.is_empty() {
            format!("{}: ", message.sender)
        } else {
            String::new()
        };
        let mut mentions = message.mentions.clone();
        if mentions.is_empty() {
            // shortcut: without wire spans, only contiguous @names are unambiguous;
            // use protocol metadata when names contain spaces.
            for (start, _) in message.text.match_indices('@') {
                if message.text[..start]
                    .chars()
                    .next_back()
                    .is_some_and(|c| c.is_alphanumeric() || matches!(c, '_' | '.' | '/' | '@'))
                {
                    continue;
                }
                let tail = &message.text[start + 1..];
                if !tail
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_alphanumeric() || c == '_')
                {
                    continue;
                }
                let len = tail
                    .find(|c: char| {
                        c.is_whitespace()
                            || (c.is_ascii_punctuation() && c != '_' && c != '-')
                            || matches!(c, '“' | '”' | '‘' | '’' | '。' | '、' | '，' | '！' | '？')
                    })
                    .unwrap_or(tail.len());
                mentions.push(start..start + 1 + len);
            }
        }
        mentions.retain(|range| {
            message
                .text
                .get(range.clone())
                .is_some_and(|s| s.starts_with('@'))
        });
        mentions.sort_unstable_by_key(|r| (r.start, r.end));
        let mut end = 0;
        mentions.retain(|range| {
            if range.start < end {
                return false;
            }
            end = range.end;
            true
        });
        let offset = prefix.len();
        Self {
            sender_end: offset.saturating_sub(1),
            text: format!("{prefix}{}", message.text),
            mentions: mentions
                .into_iter()
                .map(|r| r.start + offset..r.end + offset)
                .collect(),
        }
    }

    fn runs(&self, range: Range<usize>, font: Font, mut visit: impl FnMut(Range<usize>, Font)) {
        let mut start = range.start;
        for bold in std::iter::once(0..self.sender_end).chain(self.mentions.iter().cloned()) {
            let lo = bold.start.max(start);
            let hi = bold.end.min(range.end);
            if lo >= hi {
                continue;
            }
            if start < lo {
                visit(start..lo, font);
            }
            visit(lo..hi, font.bold());
            start = hi;
        }
        if start < range.end {
            visit(start..range.end, font);
        }
    }

    fn width(&self, range: Range<usize>, fonts: &FontSystem, font: Font) -> f32 {
        let mut width = 0.0;
        self.runs(range, font, |r, font| {
            width += fonts.measure(font, &self.text[r])
        });
        width
    }

    fn append(&self, range: Range<usize>, out: &mut Self) {
        let offset = out.text.len();
        out.text.push_str(&self.text[range.clone()]);
        if range.start < self.sender_end {
            out.sender_end = offset + self.sender_end.min(range.end) - range.start;
        }
        for mention in &self.mentions {
            let start = range.start.max(mention.start);
            let end = range.end.min(mention.end);
            if start < end {
                out.mentions
                    .push(offset + start - range.start..offset + end - range.start);
            }
        }
    }

    /// Preserve style spans across explicit wraps and cuts. CPUI's own clamp uses `…`,
    /// so reserve literal `...` in the same regular/bold fonts that the label draws.
    pub fn compact(&self, width: f32, fonts: &FontSystem, font: Font) -> Self {
        let dots = fonts.measure(font, "...");
        let width = width.max(dots);
        let mut preview = Self::default();
        let mut lines = 0;
        let mut base = 0;
        for paragraph in self.text.split('\n') {
            let mut ends = vec![0];
            self.runs(base..base + paragraph.len(), font, |range, font| {
                fonts.clusters(
                    font,
                    &self.text[range.clone()],
                    TextDirection::of(paragraph),
                    |cluster| {
                        ends.push(range.start - base + cluster.range.end);
                    },
                );
            });
            ends.sort_unstable();
            ends.dedup();
            let mut start = 0;
            loop {
                let trim_end = |end| start + paragraph[start..end].trim_end_matches(' ').len();
                let mut end = start;
                for &next in ends.iter().filter(|&&end| end > start) {
                    if self.width(base + start..base + trim_end(next), fonts, font) > width {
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
                if lines > 0 {
                    preview.text.push('\n');
                }
                lines += 1;
                if lines == 3 && !self.text[base + end..].trim().is_empty() {
                    let mut cut = end;
                    while self.width(base + start..base + trim_end(cut), fonts, font) + dots > width
                    {
                        cut = *ends.iter().rev().find(|&&end| end < cut).unwrap_or(&start);
                        if cut == start {
                            break;
                        }
                    }
                    self.append(base + start..base + trim_end(cut), &mut preview);
                    preview.text.push_str("...");
                    return preview;
                }
                self.append(base + start..base + trim_end(end), &mut preview);
                if end == paragraph.len() {
                    break;
                }
                start = end;
            }
            base += paragraph.len() + 1;
            if lines >= 3 {
                break;
            }
        }
        self.clone()
    }

    pub fn render(&self, ui: &mut Ui<'_>, expanded: bool) {
        let theme = ui.theme();
        let label = ui
            .rich_text::<()>(|t| {
                if self.sender_end > 0 {
                    t.bold(&self.text[..self.sender_end])
                        .text_color(theme.foreground);
                }
                let mut start = self.sender_end;
                for mention in &self.mentions {
                    t.text(&self.text[start..mention.start]);
                    t.bold(&self.text[mention.clone()])
                        .text_color(theme.accent)
                        .bg(theme.accent.alpha(0.14));
                    start = mention.end;
                }
                t.text(&self.text[start..]);
            })
            .muted()
            .w_fill();
        if !expanded {
            label.line_clamp(3);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mentions_use_whole_metadata_spans_or_bounded_literal_names() {
        let mut message = Message::display_only(
            "",
            "",
            "",
            "Alice",
            "@Linh, (@Bình) a@b.test https://x/@handle @e\u{301}!",
            "",
            false,
            0,
        );
        let body = MessageBody::new(&message);
        let names: Vec<_> = body
            .mentions
            .iter()
            .map(|r| &body.text[r.clone()])
            .collect();
        assert_eq!(names, ["@Linh", "@Bình", "@e\u{301}"]);
        message.text = "😀 @Nguyễn Thị An, nhận tin".to_string();
        let start = message.text.find('@').unwrap();
        let end = start + "@Nguyễn Thị An".len();
        message.mentions = vec![start..end, start..end, start + 1..end, 0..usize::MAX];
        message.is_group = true;
        let body = MessageBody::new(&message);
        assert_eq!(&body.text[..body.sender_end], "Alice:");
        assert_eq!(body.mentions.len(), 1);
        assert_eq!(&body.text[body.mentions[0].clone()], "@Nguyễn Thị An");
        assert_eq!(message.text, "😀 @Nguyễn Thị An, nhận tin");
    }
}

pub(super) const ENTER: Duration = Duration::from_millis(180);
pub(super) const EXIT: Duration = Duration::from_millis(140);
pub(super) const ARRIVAL_BRIGHT: Duration = Duration::from_secs(7);
pub(super) const LEAVE_BRIGHT: Duration = Duration::from_secs(2);

#[derive(Clone)]
pub(super) struct Toast {
    pub card: Card,
    pub entered: Instant,
    pub exit: Option<(Instant, f32)>,
    pub expanded: bool,
    /// None while hovered/expanded; otherwise the next compact dimming deadline.
    pub dim_at: Option<Instant>,
    pub focus_editor: bool,
    /// Last laid-out height of the five newest compact previews, including gaps.
    pub compact_history_height: f32,
    /// Intrinsic inner height; the card animates toward this without constraining measurement.
    pub content_height: f32,
}

impl Toast {
    pub fn dimmed(&self, now: Instant) -> bool {
        !self.expanded && self.dim_at.is_some_and(|at| now >= at)
    }

    pub fn interact(&mut self, hovered: bool, now: Instant) {
        if hovered || self.expanded {
            self.dim_at = None;
        } else if self.dim_at.is_none() {
            self.dim_at = Some(now + LEAVE_BRIGHT);
        }
    }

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
                if card.message_count != toast.card.message_count {
                    toast.dim_at = Some(now + ARRIVAL_BRIGHT);
                }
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
                    dim_at: Some(now + ARRIVAL_BRIGHT),
                    focus_editor: false,
                    compact_history_height: 0.0,
                    content_height: 0.0,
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
