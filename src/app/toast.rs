//! Presentation state is separate from delivery state: dismissed cards remain
//! drawable (but inert) just long enough to finish their exit transition.
use std::ops::Range;
use std::time::{Duration, Instant};

use cpui::{Font, FontSystem, TextDirection, Ui};
use zrust_notify_cpui::cards::Card;
use zrust_notify_cpui::engine::Message;

/// Metadata, not decoder/network state, owns the reserved thumbnail geometry.
/// Fit extreme portraits/landscapes without distorting their aspect ratio.
pub(super) fn image_slot(width: u32, height: u32, available: f32) -> (f32, f32) {
    let available = available.max(1.0);
    let (width, height) = if width == 0 || height == 0 {
        (4.0, 3.0)
    } else {
        (width as f32, height as f32)
    };
    let scale = (available / width).min(110.0 / height);
    ((width * scale).min(available), (height * scale).min(110.0))
}

pub(super) fn image_visible(
    row: Option<(f32, f32, f32, f32)>,
    viewport: Option<(f32, f32, f32, f32)>,
) -> bool {
    row.zip(viewport).is_some_and(|((x, y, w, h), (vx, vy, vw, vh))| {
        w > 0.0 && h > 0.0 && vw > 0.0 && vh > 0.0
            && x < vx + vw && x + w > vx && y < vy + vh && y + h > vy
    })
}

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

    /// Width of `range` as CPUI 0.4.0's wrap measures a line: the text is split into the
    /// same UAX #14 break units CPUI uses and each unit is measured on its own (plus CPUI's
    /// squeeze seam between adjacent full-width punctuation). `FontSystem::measure` is not
    /// additive for a whole slice containing ZWJ emoji, so measuring a whole prefix here
    /// disagreed with CPUI's wrap/clamp unit sum and let CPUI rewrap the preview.
    fn width(&self, range: Range<usize>, fonts: &FontSystem, font: Font) -> f32 {
        let text = &self.text[range.clone()];
        let runs = self.style_runs(range, 0, font);
        Self::measured(text, &runs, fonts)
    }

    /// Style runs of `range` relative to its start, with `extra` trailing bytes in `font`.
    fn style_runs(&self, range: Range<usize>, extra: usize, font: Font) -> Vec<(Range<usize>, Font)> {
        let mut runs = Vec::new();
        self.runs(range.clone(), font, |r, f| {
            runs.push((r.start - range.start..r.end - range.start, f))
        });
        if extra > 0 {
            let len = range.len();
            runs.push((len..len + extra, font));
        }
        runs
    }

    fn styled_width(
        text: &str,
        runs: &[(Range<usize>, Font)],
        range: Range<usize>,
        fonts: &FontSystem,
    ) -> f32 {
        let mut width = 0.0;
        for (run, font) in runs {
            let lo = run.start.max(range.start);
            let hi = run.end.min(range.end);
            if lo < hi {
                width += fonts.measure(*font, &text[lo..hi]);
            }
        }
        width
    }

    /// Byte ranges of one paragraph's CPUI wrap units: the UAX #14 line-break segmeter CPUI
    /// 0.4.0 uses in `wrap::breaks` (`LineSegmenter::new_for_non_complex_scripts`), ending
    /// at the paragraph end.
    fn units(paragraph: &str) -> Vec<Range<usize>> {
        use icu_segmenter::options::LineBreakOptions;
        use icu_segmenter::LineSegmenter;
        let segmenter = LineSegmenter::new_for_non_complex_scripts(LineBreakOptions::default());
        let mut units = Vec::new();
        let mut start = 0;
        for at in segmenter.segment_str(paragraph) {
            if at > 0 {
                units.push(start..at);
                start = at;
            }
        }
        units
    }

    /// CPUI's prefilter for full-width punctuation that squeezes across a unit seam.
    fn squeezable(c: char) -> bool {
        matches!(c as u32,
            0x2018..=0x201F | 0x3001..=0x303F | 0xFF01..=0xFF0F | 0xFF1A..=0xFF1F
            | 0xFF3B..=0xFF3D | 0xFF5B..=0xFF65)
    }

    /// CPUI `wrap::joint`: how much wider (usually negative) adjacent units `a` and `b` are
    /// joined than measured apart, for squeezable full-width punctuation only.
    fn joint_width(
        text: &str,
        a: &Range<usize>,
        b: &Range<usize>,
        runs: &[(Range<usize>, Font)],
        fonts: &FontSystem,
    ) -> f32 {
        let (Some(p), Some(n)) = (
            text[a.clone()].chars().next_back(),
            text[b.clone()].chars().next(),
        ) else {
            return 0.0;
        };
        if !Self::squeezable(p) || !Self::squeezable(n) {
            return 0.0;
        }
        let (from, to) = (a.end - p.len_utf8(), b.start + n.len_utf8());
        Self::styled_width(text, runs, from..to, fonts)
            - Self::styled_width(text, runs, from..a.end, fonts)
            - Self::styled_width(text, runs, b.start..to, fonts)
    }

    /// Width of `text` as CPUI 0.4.0's wrap accumulates a line: sum every unit measured on
    /// its own, plus the squeeze seam between consecutive units.
    fn measured(text: &str, runs: &[(Range<usize>, Font)], fonts: &FontSystem) -> f32 {
        let mut width = 0.0;
        let mut prev: Option<Range<usize>> = None;
        for unit in Self::units(text) {
            if let Some(prev) = prev.replace(unit.clone()) {
                width += Self::joint_width(text, &prev, &unit, runs, fonts);
            }
            width += Self::styled_width(text, runs, unit, fonts);
        }
        width
    }

    fn trimmed_end(&self, range: Range<usize>) -> Range<usize> {
        range.start..range.start + self.text[range].trim_end_matches(' ').len()
    }

    /// Width of `self.text[range]` plus the literal `...` the preview appends, measured as
    /// CPUI wraps that final preview line.
    fn dotted_width(&self, range: Range<usize>, fonts: &FontSystem, font: Font) -> f32 {
        let slice = &self.text[range.clone()];
        let mut text = String::with_capacity(slice.len() + 3);
        text.push_str(slice);
        text.push_str("...");
        let runs = self.style_runs(range, 3, font);
        Self::measured(&text, &runs, fonts)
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
        self.compact_lines(width, fonts, font, 3)
    }

    pub fn compact_lines(&self, width: f32, fonts: &FontSystem, font: Font, max_lines: usize) -> Self {
        let max_lines = max_lines.max(1);
        let dots = fonts.measure(font, "...");
        let width = width.max(dots);
        let mut preview = Self::default();
        let mut lines = 0;
        let mut base = 0;
        // Candidates are the shaped text's clusters (never splitting a space/combining-mark
        // cluster or a ZWJ emoji) and each candidate is measured with `width`, which sums the
        // same UAX #14 units CPUI 0.4.0's wrap/clamp sums, so CPUI does not rewrap the preview.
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
                if lines == max_lines && !self.text[base + end..].trim().is_empty() {
                    let mut cut = end;
                    while cut > start
                        && self.dotted_width(base + start..base + trim_end(cut), fonts, font) > width
                    {
                        cut = *ends.iter().rev().find(|&&end| end < cut).unwrap_or(&start);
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
            if lines >= max_lines {
                break;
            }
        }
        preview
    }

    pub fn render(&self, ui: &mut Ui<'_>, expanded: bool) {
        self.render_lines(ui, if expanded { None } else { Some(3) });
    }

    pub fn render_lines(&self, ui: &mut Ui<'_>, max_lines: Option<usize>) {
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
        if let Some(lines) = max_lines {
            label.line_clamp(lines as u32);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hover_layout_small_height_eases_and_reverses_without_snap() {
        let now = Instant::now();
        let mut height = Transition::new(100.0, now);
        assert_eq!(height.step(110.0, now, true, 200.0), 100.0);
        let midway = now + Duration::from_millis(90);
        let shown = height.step(110.0, midway, true, 200.0);
        assert!(shown > 100.0 && shown < 110.0);
        assert_eq!(height.step(100.0, midway, true, 200.0), shown);
        let reversed = height.step(100.0, midway + Duration::from_millis(90), true, 200.0);
        assert!(reversed > 100.0 && reversed < shown);
        assert_eq!(height.step(100.0, midway + Duration::from_millis(180), true, 200.0), 100.0);
    }

    fn width_stack(now: Instant) -> ToastStack {
        let manager = zrust_notify_cpui::cards::Manager::new(None);
        manager.show_demo();
        let mut stack = ToastStack::default();
        stack.sync(&manager.snapshot(), now, false);
        stack
    }

    #[test]
    fn dim_width_geometry_halves_available_width_and_preserves_right_anchor() {
        for bounds in [(0, 0, 1920, 1080), (-1920, -100, 0, 980), (0, 0, 240, 480)] {
            for scale in [1.0, 1.25, 2.0] {
                let full = geometry(bounds, scale, 240.0).0 .0;
                for dim in [0.0, 0.25, 0.5, 1.0] {
                    let ((width, _), (x, _)) = geometry_dimmed(bounds, scale, 240.0, dim);
                    assert_eq!(width, full * (1.0 - 0.5 * dim));
                    assert!(((x + width) * scale - bounds.2 as f32).abs() < 0.001);
                }
            }
        }
        assert_eq!(
            geometry_dimmed((0, 0, 1920, 1080), 1.0, 240.0, 0.0).0 .0,
            380.0
        );
        assert_eq!(
            geometry_dimmed((0, 0, 1920, 1080), 1.0, 240.0, 1.0).0 .0,
            190.0
        );
    }

    #[test]
    fn dim_width_tracks_fade_and_hover_reverse_with_motion() {
        let now = Instant::now();
        let mut stack = width_stack(now);
        stack.items[0].visuals(now, true);
        let idle = now + ARRIVAL_BRIGHT;
        assert_eq!(stack.items[0].visuals(idle, true).0, 0.0);
        let midway = idle + Duration::from_millis(90);
        let fade = stack.items[0].visuals(midway, true).0;
        assert!(fade > 0.0 && fade < 1.0);
        assert_eq!(stack.width_dim(), fade);
        let end = idle + Duration::from_millis(180);
        assert_eq!(stack.items[0].visuals(end, true).0, 1.0);
        assert_eq!(stack.width_dim(), 1.0);
        stack.items[0].interact(true, false, end);
        assert_eq!(stack.items[0].visuals(end, true).0, 1.0);
        let reverse = stack.items[0]
            .visuals(end + Duration::from_millis(90), true)
            .0;
        assert!(reverse > 0.0 && reverse < 1.0);
        assert_eq!(stack.width_dim(), reverse);
        stack.items[0].visuals(end + Duration::from_millis(180), true);
        assert_eq!(stack.width_dim(), 0.0);
    }

    #[test]
    fn dim_width_motion_off_applies_immediately_and_protects_expanded_drafts() {
        let now = Instant::now();
        let mut stack = width_stack(now);
        stack.items[0].visuals(now, false);
        let idle = now + ARRIVAL_BRIGHT;
        stack.items[0].visuals(idle, false);
        assert_eq!(stack.width_dim(), 1.0);
        stack.items[0].expanded = true;
        assert_eq!(stack.width_dim(), 0.0);
        stack.items[0].visuals(idle, false);
        assert_eq!(stack.width_dim(), 0.0);
        stack.items[0].expanded = false;
        stack.items[0].visuals(idle, false);
        stack.items[0].card.draft = "  saved draft  ".into();
        assert_eq!(stack.width_dim(), 0.0);
        assert_eq!(stack.items[0].card.draft, "  saved draft  ");
        stack.items[0].card.draft.clear();
        stack.items[0].interact(true, false, idle);
        stack.items[0].visuals(idle, false);
        assert_eq!(stack.width_dim(), 0.0);
    }

    #[test]
    fn dim_width_arrivals_restore_the_shared_stack_using_existing_fade() {
        let now = Instant::now();
        let manager = zrust_notify_cpui::cards::Manager::new(None);
        let mut message =
            Message::display_only("acct", "room", "Chat", "Alice", "body", "1", true, 0);
        manager.add(message.clone());
        manager.show_demo();
        let mut stack = ToastStack::default();
        stack.sync(&manager.snapshot(), now, false);
        let idle = now + ARRIVAL_BRIGHT;
        for toast in &mut stack.items {
            toast.visuals(idle, false);
        }
        assert_eq!(stack.width_dim(), 1.0);
        message.message_id = "2".into();
        manager.add(message);
        stack.sync(&manager.snapshot(), idle, true);
        for toast in &mut stack.items {
            toast.visuals(idle, true);
            toast.visuals(idle + Duration::from_millis(90), true);
        }
        let dim = stack.width_dim();
        assert!(dim > 0.0 && dim < 1.0);
        for toast in &mut stack.items {
            toast.visuals(idle + Duration::from_millis(180), true);
        }
        assert_eq!(stack.width_dim(), 0.0);
        stack.bulk_hover(true, idle + Duration::from_millis(180));
        assert_eq!(stack.width_dim(), 0.0);
    }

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

// Match CPUI's scalar EaseOut transition, but keep its clock in presentation
// state so bulk hover can freeze a partially completed fade or height change.
#[derive(Clone)]
struct Transition {
    from: f32,
    to: f32,
    progress: f32,
    shown: f32,
    last: Instant,
    height_excursion: f32,
    height_duration: f32,
}

impl Transition {
    fn new(value: f32, now: Instant) -> Self {
        Self {
            from: value,
            to: value,
            progress: 1.0,
            shown: value,
            last: now,
            height_excursion: 0.0,
            height_duration: 0.18,
        }
    }

    fn step(&mut self, target: f32, now: Instant, motion: bool, range: f32) -> f32 {
        if self.to != target {
            if range > 1.0 {
                let distance = (target - self.shown).abs();
                let direction = (target - self.shown) * (self.to - self.from);
                let reversing = self.active() && direction < 0.0;
                let continuing = self.active() && direction > 0.0;
                // A fresh height change (even a small hover delta) gets 180ms.
                // Measurement can refine the endpoint on later layout passes:
                // keep that segment's deadline instead of restarting its clock.
                // Reverse only the travelled part of the full excursion.
                self.height_excursion = if reversing {
                    self.height_excursion.max(distance)
                } else if continuing {
                    self.height_excursion.max((target - self.from).abs())
                } else {
                    distance
                };
                self.height_duration = if distance == 0.0 {
                    0.0
                } else if continuing {
                    self.height_duration * (1.0 - self.progress)
                } else if reversing && self.height_excursion > 0.0 {
                    0.18 * distance / self.height_excursion
                } else {
                    0.18
                };
            }
            self.from = self.shown;
            self.to = target;
            self.progress = 0.0;
            self.last = now;
        }
        // Height reversal timing is fixed at retarget, not recomputed each frame.
        // Leave the dim clock and its existing distance-based timing unchanged.
        let duration = if range > 1.0 {
            self.height_duration
        } else {
            0.18 * (self.to - self.from).abs() / range
        };
        self.progress = if motion && duration > 0.0 {
            (self.progress + now.saturating_duration_since(self.last).as_secs_f32() / duration)
                .min(1.0)
        } else {
            1.0
        };
        self.last = now;
        self.shown = self.from + (self.to - self.from) * cpui::Easing::EaseOut.at(self.progress);
        self.shown
    }

    fn active(&self) -> bool {
        self.progress < 1.0
    }
}

/// Advisory replays may change permissions without changing the message.
pub(super) fn same_read_message(a: &Message, b: &Message) -> bool {
    if !a.message_id.is_empty() || !a.msg_id.is_empty() || !a.cli_msg_id.is_empty() {
        a.message_id == b.message_id && a.msg_id == b.msg_id && a.cli_msg_id == b.cli_msg_id
    } else {
        a.timestamp == b.timestamp && a.sender == b.sender && a.text == b.text
    }
}

#[derive(Clone)]
pub(super) struct Toast {
    pub card: Card,
    pub entered: Instant,
    pub exit: Option<(Instant, f32)>,
    pub expanded: bool,
    /// Full-text reading follows message identity, independently of reply state.
    pub read_messages: Vec<Message>,
    /// An outside-composer press consumes lower-layer collapse for this gesture.
    pub block_read_gesture: bool,
    /// None while hovered/expanded; otherwise the next compact dimming deadline.
    pub dim_at: Option<Instant>,
    /// Composer/focus/typing engagement outlives a plain hover leave: remember
    /// it so leaving that state arms one seven-second arrival window instead
    /// of the two-second hover-leave window.
    composer_engaged: bool,
    pub focus_editor: bool,
    /// Last laid-out height of the five newest compact previews, including gaps.
    pub compact_history_height: f32,
    /// Intrinsic inner height; the card animates toward this without constraining measurement.
    pub content_height: f32,
    dim: Option<Transition>,
    height: Option<Transition>,
    // Remaining arrival time; its wall clock starts as soon as bulk hover ends.
    pending_bright: Option<(Duration, Option<Instant>)>,
}

impl Toast {
    pub fn measure_height(&mut self, height: f32, now: Instant, motion: bool) {
        self.content_height = height;
        self.height
            .get_or_insert_with(|| Transition::new(height, now))
            .step(height, now, motion, 200.0);
    }

    pub fn visuals(&mut self, now: Instant, motion: bool) -> (f32, f32, bool) {
        let target = if self.dimmed(now) { 1.0 } else { 0.0 };
        let dim = self.dim.get_or_insert_with(|| Transition::new(target, now));
        let opacity = dim.step(target, now, motion, 1.0);
        let mut active = dim.active();
        let height = if self.content_height > 0.0 {
            let height = self
                .height
                .get_or_insert_with(|| Transition::new(self.content_height, now));
            let shown = height.step(self.content_height, now, motion, 200.0);
            active |= height.active();
            shown
        } else {
            0.0
        };
        (opacity, height, active)
    }

    fn resume(&mut self, at: Instant, shift: Duration) {
        self.entered += shift;
        if let Some((start, _)) = &mut self.exit {
            *start += shift;
        }
        if let Some(deadline) = &mut self.dim_at {
            *deadline += shift;
        }
        for animation in [&mut self.dim, &mut self.height].into_iter().flatten() {
            animation.last += shift;
        }
        if let Some((remaining, started)) = self.pending_bright.take() {
            let left = remaining.saturating_sub(
                started.map_or(Duration::ZERO, |start| at.saturating_duration_since(start)),
            );
            self.dim_at = Some(at + left);
            self.dim = Some(Transition::new(0.0, at));
        }
    }

    pub fn dimmed(&self, now: Instant) -> bool {
        !self.card.pinned && !self.expanded && self.dim_at.is_some_and(|at| now >= at)
    }

    pub fn interact(&mut self, hovered: bool, composer_engaged: bool, now: Instant) {
        if hovered || composer_engaged || self.expanded || self.card.pinned {
            self.composer_engaged |= composer_engaged;
            self.dim_at = None;
        } else if self.dim_at.is_none() {
            self.dim_at = Some(now + if self.composer_engaged {
                ARRIVAL_BRIGHT
            } else {
                LEAVE_BRIGHT
            });
            self.composer_engaged = false;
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
    paused_at: Option<Instant>,
    restore_at: Option<Instant>,
}

impl ToastStack {
    /// Use the least-dim card's existing animation clock: a bright arrival or
    /// restored card keeps the shared window wide. Expanded composers and saved
    /// drafts must never be squeezed, including the frame they are opened.
    pub fn width_dim(&self) -> f32 {
        if self.highlighted() {
            return 0.0;
        }
        self.items.iter().fold(1.0f32, |dim, toast| {
            let shown = if toast.card.pinned || toast.expanded || !toast.card.draft.is_empty() {
                0.0
            } else {
                toast.dim.as_ref().map_or(0.0, |dim| dim.shown)
            };
            dim.min(shown)
        })
    }

    pub fn highlighted(&self) -> bool {
        self.paused_at.is_some()
    }

    pub fn time(&self, now: Instant) -> Instant {
        self.paused_at.unwrap_or(now)
    }

    pub fn restore_at(&self) -> Option<Instant> {
        self.restore_at
    }

    pub fn bulk_hover(&mut self, hovered: bool, now: Instant) -> bool {
        self.resume_due(now);
        if hovered {
            if self.paused_at.is_none() {
                self.paused_at = Some(now);
                return true;
            }
            if self.restore_at.take().is_some() {
                for toast in &mut self.items {
                    if let Some((remaining, started)) = &mut toast.pending_bright {
                        *remaining = remaining.saturating_sub(
                            started.take().map_or(Duration::ZERO, |start| {
                                now.saturating_duration_since(start)
                            }),
                        );
                    }
                }
                return true;
            }
        } else if self.paused_at.is_some() && self.restore_at.is_none() {
            self.restore_at = Some(now + LEAVE_BRIGHT);
            for toast in &mut self.items {
                if let Some((_, started)) = &mut toast.pending_bright {
                    *started = Some(now);
                }
            }
            return true;
        }
        false
    }

    fn resume_due(&mut self, now: Instant) {
        if let Some(at) = self.restore_at.filter(|&at| now >= at) {
            self.resume(at);
        }
    }

    fn resume(&mut self, at: Instant) {
        if let Some(paused) = self.paused_at.take() {
            for toast in &mut self.items {
                toast.resume(at, at.saturating_duration_since(paused));
            }
        }
        self.restore_at = None;
    }

    pub fn sync(&mut self, cards: &[Card], now: Instant, motion: bool) {
        // Explicit dismissal/disconnect must finish even while the button is hovered.
        if cards.is_empty() {
            self.resume(now);
        } else {
            self.resume_due(now);
        }
        let paused = self.highlighted();
        let counting = self.restore_at.map(|_| now);
        let now = self.time(now);
        if paused {
            // Keep exits already in progress, but respect new removals/overflow
            // immediately instead of accumulating frozen exit snapshots forever.
            self.items.retain(|toast| {
                toast.exit.is_some() || cards.iter().any(|card| card.id == toast.card.id)
            });
        }
        for toast in &mut self.items {
            if let Some(card) = cards.iter().find(|c| c.id == toast.card.id) {
                if card.message_count != toast.card.message_count {
                    toast.dim_at = if card.pinned { None } else { Some(now + ARRIVAL_BRIGHT) };
                    if paused {
                        toast.pending_bright = Some((ARRIVAL_BRIGHT, counting));
                    }
                }
                let reading_before = toast.read_messages.len();
                toast.read_messages.retain(|message| card.messages.iter()
                    .any(|current| same_read_message(message, current)));
                if reading_before != toast.read_messages.len() {
                    toast.expanded = !toast.read_messages.is_empty();
                }
                // Delivery never opens reading or a composer.
                if card.status == super::CardStatus::Sending {
                    toast.focus_editor = false;
                }
                if toast.card.pinned != card.pinned {
                    toast.dim_at = if card.pinned { None } else { Some(now + ARRIVAL_BRIGHT) };
                    toast.dim = Some(Transition::new(0.0, now));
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
                    entered: if paused { now - ENTER } else { now },
                    exit: None,
                    expanded: false,
                    read_messages: Vec::new(),
                    block_read_gesture: false,
                    dim_at: if card.pinned { None } else { Some(now + ARRIVAL_BRIGHT) },
                    composer_engaged: false,
                    focus_editor: false,
                    compact_history_height: 0.0,
                    content_height: 0.0,
                    dim: None,
                    height: None,
                    pending_bright: paused.then_some((ARRIVAL_BRIGHT, counting)),
                });
            }
        }
        // Match the manager's pinned-first order after toggles and arrivals.
        self.items.sort_by_key(|toast| (!toast.card.pinned, cards.iter().position(|card| card.id == toast.card.id).unwrap_or(usize::MAX)));
    }
}

/// Anchor the outer window to the selected work area's bottom-right edge.
/// Content taller than the work area remains scrollable; card padding is internal.
pub(super) fn geometry(
    bounds: (i32, i32, i32, i32),
    scale: f32,
    content_height: f32,
) -> ((f32, f32), (f32, f32)) {
    geometry_dimmed(bounds, scale, content_height, 0.0)
}

/// Shrink the actual viewport, so MessageBody's existing width-aware compact
/// layout reflows at every animation step rather than clipping a full-width card.
pub(super) fn geometry_dimmed(
    bounds: (i32, i32, i32, i32),
    scale: f32,
    content_height: f32,
    dim: f32,
) -> ((f32, f32), (f32, f32)) {
    let (left, top, right, bottom) = bounds;
    let scale = scale.max(f32::EPSILON);
    let available_w = ((right - left) as f32 / scale).max(1.0);
    let available_h = ((bottom - top) as f32 / scale).max(1.0);
    let width = (380.0f32.min(available_w) * (1.0 - 0.5 * dim.clamp(0.0, 1.0))).max(1.0);
    let height = content_height.ceil().clamp(1.0, available_h);
    let x = right as f32 / scale - width;
    let y = bottom as f32 / scale - height;
    ((width, height), (x, y))
}
