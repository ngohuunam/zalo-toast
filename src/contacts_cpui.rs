//! Render-only contacts panel. Receives the existing directory projection; the host
//! consumes actions and owns persistence/tray/window lifetime (atom B).
use crate::contacts::{initials, pin_identity, ContactView, ContactsView};
use cpui::{Color, Font, Key, Painter, Rect, Ui};

const BG: u32 = 0x141416;
const TEXT: u32 = 0xf2f3f4;
const MUTED: u32 = 0xb0b7bf;
const TEAL: u32 = 0x4dd7c1;
pub const CLOSE_TIP: &str = "Tắt panel (mở lại từ khay)";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Pin,
    Filter,
    AutoImage,
    Close,
    Search,
    Chevron,
    Warning,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Close,
    /// Nút "Thu gọn" trên header: panel thu về bubble (giữ ✓).
    Collapse,
    UnreadFilter(bool),
    Select(String),
    /// Dedicated, explicit global-filter selector; ordinary row clicks remain Select.
    SelectForFilter(String),
    Toggle(String, Icon),
    Search(String),
    Retry,
    /// Footer "Tải lại": explicit first-page reload keeping rows regardless TTL.
    ReloadFirstPage,
}

#[derive(Default)]
pub struct PanelView {
    pub query: String,
    pub unread_only: bool,
    pub selected: Option<String>,
    pub scroll: f32,
    /// Live host load state; None preserves the standalone visual fixture.
    pub sync_status: Option<String>,
    /// Compact node-warning line (unfit-c): icon + text in the footer,
    /// shown whenever a live non-blocking warning is active. Kept separate
    /// from sync_status so a node warning never hides directory sync state.
    pub node_warning: Option<String>,
    /// Host load flags (Directory::is_loading / page_failed / empty_kind).
    pub loading: bool,
    pub failed: bool,
    pub empty: bool,
    /// True when the in-flight/failed first-page reload kept rows
    /// (background refresh): band says "Đang làm mới…", strip "Lỗi làm mới".
    pub refreshing: bool,
    /// True when the directory is loaded and idle: footer shows "Tải lại".
    pub loaded: bool,
    press: Option<Action>,
    /// Presence comes from the host; directory contacts do not carry online metadata.
    pub online_keys: std::collections::HashSet<String>,
    actions: Vec<Action>,
}

/// Overlay scrollbar geometry: floats at the panel's right edge on top of the
/// content viewport; it never takes layout width from the rows.
pub const SCROLLBAR_X: f32 = 350.;
pub const SCROLLBAR_W: f32 = 6.;
pub const SCROLLBAR_TOP: f32 = 41.;
pub const SCROLLBAR_H: f32 = 118.;
pub const SCROLLBAR_TRAVEL: f32 = 180.;
/// Stable row-action geometry shared by painting, hit testing, and visual tests.
pub const FILTER_BUTTON_X: f32 = 266.;
pub const FILTER_BUTTON_Y_OFFSET: f32 = 3.;
pub const FILTER_BUTTON_W: f32 = 76.;
pub const FILTER_BUTTON_H: f32 = 32.;
/// Unread badge sits against the avatar's upper-right edge, away from the
/// explicit row action and its label. Coordinates are local to each row.
pub const UNREAD_BADGE_X: f32 = 48.;
pub const UNREAD_BADGE_Y_OFFSET: f32 = 10.;
/// Body viewport and the dedicated status band below it (page-a). The row
/// viewport ends at `top + body_height(..)`; the error strip / "loading
/// more" line gets its own reserved band between the viewport and the footer
/// divider (y=680), so it never paints over a row.
/// These legacy constants describe the layout WITH the pinned section
/// present (cards 173..238, Gần đây header 264, rows from 294).
pub const BODY_TOP: f32 = 294.;
pub const BODY_H: f32 = 386.;
pub const BAND_H: f32 = 38.;
pub const FOOTER_Y: f32 = 680.;
/// Pinempty A: when `view.pinned` is empty the whole ĐÃ GHIM section is
/// hidden (no header/chevron/gap, section height 0px) and Gần đây moves up
/// directly under the search box (mockup frame b: header 129, row top 169).
pub const PIN_EMPTY_BODY_TOP: f32 = 169.;
pub const PIN_EMPTY_BODY_H: f32 = 511.;
pub const RECENT_HEADER_Y: f32 = 264.;
pub const PIN_EMPTY_RECENT_HEADER_Y: f32 = 129.;
pub const PINNED_CARD_Y: f32 = 173.;
pub const PINNED_CARD_W: f32 = 154.;
pub const PINNED_CARD_H: f32 = 65.;
pub const PINNED_CARD_STEP: f32 = 164.;
pub fn recent_top(pinned_empty: bool) -> f32 {
    if pinned_empty {
        PIN_EMPTY_BODY_TOP
    } else {
        BODY_TOP
    }
}
pub fn recent_full_height(pinned_empty: bool) -> f32 {
    if pinned_empty {
        PIN_EMPTY_BODY_H
    } else {
        BODY_H
    }
}
pub fn recent_header_y(pinned_empty: bool) -> f32 {
    if pinned_empty {
        PIN_EMPTY_RECENT_HEADER_Y
    } else {
        RECENT_HEADER_Y
    }
}
pub fn bands_shown(has_rows: bool, failed: bool, loading: bool) -> bool {
    has_rows && (failed || loading)
}
/// Height of the scrolling row viewport for the pinned-present layout.
pub fn body_height(has_rows: bool, failed: bool, loading: bool) -> f32 {
    body_height_for(false, has_rows, failed, loading)
}
/// Height of the scrolling row viewport: full body, minus the reserved band
/// whenever the strip or the loading-more line is shown under the rows.
pub fn body_height_for(
    pinned_empty: bool,
    has_rows: bool,
    failed: bool,
    loading: bool,
) -> f32 {
    let full = recent_full_height(pinned_empty);
    if bands_shown(has_rows, failed, loading) {
        full - BAND_H
    } else {
        full
    }
}
/// Absolute panel rect of the reserved status band (pinned-present layout).
pub fn band_rect(has_rows: bool, failed: bool, loading: bool) -> Option<Rect> {
    band_rect_for(false, has_rows, failed, loading)
}
pub fn band_rect_for(
    pinned_empty: bool,
    has_rows: bool,
    failed: bool,
    loading: bool,
) -> Option<Rect> {
    bands_shown(has_rows, failed, loading).then(|| {
        Rect::new(
            21.,
            recent_top(pinned_empty)
                + body_height_for(pinned_empty, has_rows, failed, loading)
                + 4.,
            318.,
            30.,
        )
    })
}
pub fn scrollbar_visible(rows: usize) -> bool {
    scrollbar_visible_for(rows, BODY_H)
}
pub fn scrollbar_visible_for(rows: usize, viewport_h: f32) -> bool {
    rows as f32 * 76. > viewport_h
}
pub fn scrollbar_offset(scroll: f32, rows: usize) -> f32 {
    scrollbar_offset_for(scroll, rows, BODY_H)
}
/// Scrollbar thumb offset for a body viewport of height `viewport_h`; the
/// travel shrinks with the viewport so the thumb stays inside its track.
pub fn scrollbar_offset_for(scroll: f32, rows: usize, viewport_h: f32) -> f32 {
    let max_scroll = (rows as f32 * 76. - viewport_h).max(1.);
    let travel = SCROLLBAR_TRAVEL * (viewport_h / BODY_H).clamp(0.4, 1.0);
    (scroll / max_scroll).clamp(0., 1.) * travel
}
pub fn filter_button_rect(row_y: f32) -> Rect {
    Rect::new(FILTER_BUTTON_X, row_y + FILTER_BUTTON_Y_OFFSET, FILTER_BUTTON_W, FILTER_BUTTON_H)
}
pub fn unread_badge_rect(row_y: f32, unread: u32) -> Rect {
    Rect::new(
        UNREAD_BADGE_X,
        row_y + UNREAD_BADGE_Y_OFFSET,
        if unread >= 10 { 20. } else { 18. },
        18.,
    )
}
fn inside(r: Rect, p: Option<(f32, f32)>) -> bool {
    p.is_some_and(|(x, y)| x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h)
}
/// Intersection shared by painted recent viewport and pointer hit regions.
/// Clipped to the REAL row viewport (`vp_top..vp_top+viewport_h`) so hit
/// rects never extend into the reserved band/footer (page-c F2).
fn recent_hit(r: Rect, vp_top: f32, viewport_h: f32) -> Option<Rect> {
    let top = r.y.max(vp_top);
    let bottom = (r.y + r.h).min(vp_top + viewport_h);
    (bottom > top).then(|| Rect::new(r.x, top, r.w, bottom - top))
}
fn box_fill(p: &mut Painter<'_>, r: Rect, radius: f32, color: u32) {
    p.rounded(r, radius, Color::hex(color));
}
fn bordered(p: &mut Painter<'_>, r: Rect, radius: f32, fill: u32, border: Color) {
    p.rounded(r, radius, border);
    p.rounded(
        Rect::new(r.x + 1., r.y + 1., r.w - 2., r.h - 2.),
        (radius - 1.).max(0.),
        Color::hex(fill),
    );
}
fn text(p: &mut Painter<'_>, at: (f32, f32), size: f32, bold: bool, s: &str, color: u32) {
    let f = if bold {
        Font::ui(size).bold()
    } else {
        Font::ui(size)
    };
    p.text(f, (at.0, at.1 + 2.), s, Color::hex(color));
}
fn clipped_text(p: &mut Painter<'_>, at: (f32, f32), size: f32, s: &str, width: f32, color: u32) {
    let font = Font::ui(size);
    let mut s = s.to_string();
    if p.measure(font, &s) > width {
        while !s.is_empty() && p.measure(font, &format!("{s}…")) > width {
            s.pop();
        }
        s.push('…');
    }
    p.text(font, (at.0, at.1 + 2.), s, Color::hex(color));
}
/// All controls share these CPUI antialiased vector strokes; no icon fonts.
pub fn draw_icon(p: &mut Painter<'_>, icon: Icon, x: f32, y: f32, size: f32, color: Color) {
    let scale = size / 24.;
    let stroke = if matches!(icon, Icon::AutoImage | Icon::Search) {
        1.5
    } else {
        1.9
    };
    let mut line = |a: (f32, f32), b: (f32, f32)| {
        p.line(
            (x + a.0 * scale, y + a.1 * scale),
            (x + b.0 * scale, y + b.1 * scale),
            stroke * scale,
            color,
        )
    };
    match icon {
        Icon::Filter => {
            line((4., 6.), (20., 6.));
            line((7., 12.), (17., 12.));
            line((10., 18.), (14., 18.));
        }
        Icon::Close => {
            line((6., 6.), (18., 18.));
            line((6., 18.), (18., 6.));
        }
        Icon::Chevron => {
            line((8., 10.), (12., 14.));
            line((12., 14.), (16., 10.));
        }
        Icon::Warning => {
            // Lucide triangle-alert geometry; not colour-only: paired text.
            line((12., 3.5), (22., 20.));
            line((22., 20.), (2., 20.));
            line((2., 20.), (12., 3.5));
            line((12., 9.5), (12., 14.));
            p.circle((x + 12. * scale, y + 17. * scale), 1.15 * scale, 1.7 * scale, color);
        }
        Icon::Pin => {
            for (a, b) in [
                ((9., 3.), (15., 3.)),
                ((15., 3.), (14., 9.)),
                ((14., 9.), (18., 13.)),
                ((18., 13.), (18., 15.)),
                ((18., 15.), (6., 15.)),
                ((6., 15.), (6., 13.)),
                ((6., 13.), (10., 9.)),
                ((10., 9.), (9., 3.)),
                ((12., 15.), (12., 21.)),
            ] {
                line(a, b);
            }
        }
        Icon::Search => {
            line((16., 16.), (20.5, 20.5));
            p.circle(
                (x + 10.5 * scale, y + 10.5 * scale),
                6.5 * scale,
                stroke * scale,
                color,
            );
        }
        Icon::AutoImage => {
            for (a, b) in [
                ((4., 17.), (9., 12.)),
                ((9., 12.), (14., 17.)),
                ((18., 2.), (18., 8.)),
                ((15.5, 5.5), (18., 8.)),
                ((18., 8.), (20.5, 5.5)),
            ] {
                line(a, b);
            }
            let mut path = cpui::Path::new();
            // Leave the upper-right frame open around the download arrow.
            path.move_to(x + 13. * scale, y + 4. * scale)
                .line_to(x + 6. * scale, y + 4. * scale)
                .quad_to(
                    x + 3. * scale,
                    y + 4. * scale,
                    x + 3. * scale,
                    y + 7. * scale,
                )
                .line_to(x + 3. * scale, y + 17. * scale)
                .quad_to(
                    x + 3. * scale,
                    y + 20. * scale,
                    x + 6. * scale,
                    y + 20. * scale,
                )
                .line_to(x + 18. * scale, y + 20. * scale)
                .quad_to(
                    x + 21. * scale,
                    y + 20. * scale,
                    x + 21. * scale,
                    y + 17. * scale,
                )
                .line_to(x + 21. * scale, y + 11. * scale);
            p.stroke_path(&path, cpui::StrokeStyle::new(stroke * scale), color);
            p.circle(
                (x + 8. * scale, y + 9. * scale),
                1. * scale,
                1.2 * scale,
                color,
            );
        }
    }
}
pub fn draw_button(p: &mut Painter<'_>, icon: Icon, r: Rect, on: bool, hover: f32, pressed: bool) {
    draw_button_radius(p, icon, r, on, hover, pressed, 8.);
}
fn draw_button_radius(
    p: &mut Painter<'_>,
    icon: Icon,
    r: Rect,
    on: bool,
    hover: f32,
    pressed: bool,
    radius: f32,
) {
    let fill = if pressed {
        if on {
            0x28685d
        } else {
            0x383b3e
        }
    } else if hover > 0.01 {
        if on {
            0x214b44
        } else {
            0x27292c
        }
    } else if on {
        0x1d3631
    } else {
        0x19191c
    };
    let border = if on {
        Color::hex(TEAL).alpha(0.4)
    } else {
        Color::hex(0xffffff).alpha(0.125)
    };
    bordered(p, r, radius, fill, border);
    draw_icon(
        p,
        icon,
        r.x + (r.w - 21.) / 2.,
        r.y + (r.h - 21.) / 2.,
        21.,
        Color::hex(if on { 0x79f1d9 } else { 0xb3bec7 }),
    );
}
fn avatar(p: &mut Painter<'_>, row: &ContactView, x: f32, y: f32, size: f32) {
    let colors = [
        (0x254548, 0xa2ddd7),
        (0x403353, 0xd6b9ef),
        (0x283d55, 0xabc8ec),
        (0x533440, 0xe6b6c9),
        (0x503e2c, 0xe9bd83),
    ];
    let index = match row.contact.name.as_str() {
        "Minh Thư" => 0,
        "Hoàng Anh" => 1,
        "Nhóm Dự án" => 2,
        "Lan Ngọc" => 3,
        "Quốc Huy" => 4,
        _ => {
            crate::contacts::avatar_color_index(
                &row.contact.account,
                &row.contact.conversation_id,
                row.contact.is_group,
            ) % 5
        }
    };
    let (bg, fg) = colors[index];
    box_fill(p, Rect::new(x, y, size, size), size / 2., bg);
    let initial = if row.contact.is_group {
        let name = row
            .contact
            .name
            .strip_prefix("Nhóm ")
            .unwrap_or(&row.contact.name);
        name.split_whitespace()
            .filter_map(|s| s.chars().next())
            .take(2)
            .flat_map(char::to_uppercase)
            .map(|c| match c {
                'Á' | 'À' | 'Ả' | 'Ã' | 'Ạ' | 'Ă' | 'Â' => 'A',
                'Đ' => 'D',
                _ => c,
            })
            .collect::<String>()
    } else {
        initials(&row.contact.name, false)
    };
    let font = Font::ui(if size < 40. { 11. } else { 12. }).bold();
    let w = p.measure(font, &initial);
    p.text(
        font,
        (x + (size - w) / 2., y + (size - 16.) / 2.),
        initial,
        Color::hex(fg),
    );
}

fn retry_button(p: &mut Painter<'_>, r: Rect, hover: bool, down: bool) {
    let fill = if down {
        0x28685d
    } else if hover {
        0x214b44
    } else {
        0x1d3631
    };
    bordered(p, r, 8., fill, Color::hex(TEAL).alpha(0.45));
    let label = "Thử lại";
    let font = Font::ui(12.).bold();
    let w = p.measure(font, label);
    p.text(
        font,
        (r.x + (r.w - w) / 2., r.y + (r.h - 16.) / 2. + 2.),
        label,
        Color::hex(0x79f1d9),
    );
}

/// Footer "Tải lại" (cache-b): small loaded-state reload button, same
/// teal states as the retry button; drawn inside the fixed 40px footer so
/// it never reflows the layout. Hit-rect: (242, 686, 40, 22).
fn reload_button(p: &mut Painter<'_>, r: Rect, hover: bool, down: bool) {
    let fill = if down {
        0x28685d
    } else if hover {
        0x214b44
    } else {
        0x1d3631
    };
    bordered(p, r, 8., fill, Color::hex(TEAL).alpha(0.45));
    let label = "Tải lại";
    let font = Font::ui(10.5).bold();
    let w = p.measure(font, label);
    p.text(
        font,
        (r.x + (r.w - w) / 2., r.y + (r.h - 15.) / 2. + 1.),
        label,
        Color::hex(0x79f1d9),
    );
}
impl PanelView {
    pub fn drain_actions(&mut self) -> impl Iterator<Item = Action> + '_ {
        self.actions.drain(..)
    }
    /// Count and now come from the host, independently of the currently loaded page.
    pub fn ui(&mut self, ui: &mut Ui<'_>, view: &ContactsView, total: usize, _now: i64) {
        let pointer = ui.pointer();
        let down = ui.input().down;
        let recent: Vec<_> = view
            .recent
            .iter()
            .filter(|r| {
                (!self.unread_only || r.contact.unread_count.unwrap_or(0) > 0) && {
                    let query = self.query.trim().to_lowercase();
                    r.contact.name.to_lowercase().contains(&query)
                        || r.contact.label().to_lowercase().contains(&query)
                        || r.contact.conversation_id.to_lowercase().contains(&query)
                }
            })
            .collect();
        let pinned_empty = view.pinned.is_empty();
        let recent_top_y = recent_top(pinned_empty);
        let header_y = recent_header_y(pinned_empty);
        let no_rows = pinned_empty && recent.is_empty();
        // Reserve the status band BEFORE clamping/hit-testing: rows scroll in
        // the shortened viewport, the strip lives below it and never overlaps.
        let strip = self.failed && !no_rows;
        let viewport_h =
            body_height_for(pinned_empty, !no_rows, self.failed, self.loading);
        self.scroll = self
            .scroll
            .clamp(0., (recent.len() as f32 * 76. - viewport_h).max(0.));
        let body_rect = Rect::new(12., recent_top_y, 336., viewport_h);
        if inside(body_rect, pointer) {
            self.scroll = (self.scroll + ui.input().scroll)
                .clamp(0., (recent.len() as f32 * 76. - viewport_h).max(0.));
        }
        let body_pointer = pointer.filter(|_| inside(body_rect, pointer));
        let hover_row = recent
            .iter()
            .enumerate()
            .find(|(i, _)| {
                inside(
                    Rect::new(12., recent_top_y + *i as f32 * 76. - self.scroll, 336., 76.),
                    body_pointer,
                )
            })
            .map(|(i, _)| i);
        let fades: Vec<_> = recent
            .iter()
            .enumerate()
            .map(|(i, _)| {
                ui.animate(
                    ("contacts-hover", i),
                    if hover_row == Some(i) { 1. } else { 0. },
                )
            })
            .collect();
        let filtered_out = no_rows
            && !self.loading
            && !self.failed
            && !self.empty
            && total > 0
            && (!self.query.trim().is_empty() || self.unread_only);
        let empty_failed = no_rows && self.failed;
        let show_reload = self.loaded && !self.loading && !self.failed;
        let reload_rect = Rect::new(242., 686., 40., 22.);
        let band = band_rect_for(pinned_empty, !no_rows, self.failed, self.loading);
        let retry_hit = if empty_failed {
            Some(Rect::new(138., recent_top_y + 208., 84., 32.))
        } else if let Some(r) = band {
            strip.then_some(r)
        } else {
            None
        };
        let mut hits = vec![
            (
                Rect::new(267., 25., 32., 32.),
                Action::UnreadFilter(!self.unread_only),
            ),
            (Rect::new(307., 25., 32., 32.), Action::Close),
            (Rect::new(186., 25., 76., 32.), Action::Collapse),
        ];
        if let Some(r) = retry_hit {
            hits.push((r, Action::Retry));
        }
        if show_reload {
            hits.push((reload_rect, Action::ReloadFirstPage));
        }
        for (i, row) in view.pinned.iter().take(2).enumerate() {
            hits.push((
                Rect::new(
                    21. + i as f32 * PINNED_CARD_STEP,
                    PINNED_CARD_Y,
                    PINNED_CARD_W,
                    PINNED_CARD_H,
                ),
                Action::Select(pin_identity(&row.contact)),
            ));
        }
        for (i, row) in recent.iter().enumerate() {
            let y = recent_top_y + i as f32 * 76. - self.scroll;
            let Some(row_hit) =
                recent_hit(Rect::new(12., y, 236., 76.), recent_top_y, viewport_h)
            else {
                continue;
            };
            let key = pin_identity(&row.contact);
            hits.push((row_hit, Action::Select(key.clone())));
            // Persistent, distinct 76×32 hit target: selecting a row alone is
            // intentionally not the global-filter gesture.
            hits.push((filter_button_rect(y), Action::SelectForFilter(key.clone())));
            if hover_row == Some(i) {
                for (j, icon) in [Icon::Pin, Icon::Filter, Icon::AutoImage]
                    .into_iter()
                    .enumerate()
                {
                    if let Some(r) = recent_hit(
                        Rect::new(250. + j as f32 * 31., y + 41., 28., 28.),
                        recent_top_y,
                        viewport_h,
                    ) {
                        hits.push((r, Action::Toggle(key.clone(), icon)));
                    }
                }
            }
        }
        if ui.input().pressed {
            self.press = hits
                .iter()
                .find(|(r, _)| inside(*r, pointer))
                .map(|(_, a)| a.clone());
        }
        if ui.input().released {
            if let Some(start) = self.press.take() {
                if let Some((r, a)) = hits
                    .iter()
                    .find(|(r, a)| *a == start && inside(*r, pointer))
                {
                    if inside(*r, pointer) {
                        match a {
                            Action::UnreadFilter(v) => self.unread_only = *v,
                            Action::Select(k) | Action::SelectForFilter(k) => {
                                self.selected = Some(k.clone())
                            }
                            _ => {}
                        }
                        self.actions.push(a.clone());
                    }
                }
            }
        }
        ui.canvas(360, 720).paint(|p| {
            p.rounded(
                Rect::new(0., 0., 360., 720.),
                [0., 16., 16., 0.],
                Color::hex(0xffffff).alpha(0.08),
            );
            p.rounded(
                Rect::new(1., 1., 358., 718.),
                [0., 15., 15., 0.],
                Color::hex(BG),
            );
            text(p, (21., 25.), 20.5, true, "Danh bạ", TEXT);
            box_fill(p, Rect::new(112., 31., 28., 23.), 8., 0x1c1c1f);
            text(p, (119., 32.), 12., false, &total.to_string(), MUTED);
            for (i, icon) in [Icon::Filter, Icon::Close].into_iter().enumerate() {
                let r = hits[i].0;
                draw_button(
                    p,
                    icon,
                    r,
                    i == 0 && self.unread_only,
                    if inside(r, pointer) { 1. } else { 0. },
                    down && inside(r, pointer),
                );
            }
            // Nút "Thu gọn" (chữ đọc được + glyph ⌄) cạnh × theo mockup A.
            let collapse = Rect::new(186., 25., 76., 32.);
            let c_hover = inside(collapse, pointer);
            let c_down = down && c_hover;
            let c_fill = if c_down { 0x214b44 } else if c_hover { 0x28685d } else { 0x1d3631 };
            bordered(
                p,
                collapse,
                8.,
                c_fill,
                Color::hex(TEAL).alpha(0.4),
            );
            text(p, (193., 34.), 12., false, "Thu gọn", 0x79f1d9);
            draw_icon(
                p,
                Icon::Chevron,
                collapse.x + 55.,
                collapse.y + 7.,
                15.,
                Color::hex(0x79f1d9),
            );
            bordered(
                p,
                Rect::new(21., 81., 318., 40.),
                12.,
                0x191a1c,
                Color::hex(0xffffff).alpha(0.065),
            );
            draw_icon(p, Icon::Search, 34.5, 93.5, 17., Color::hex(0xaab4bf));
            if !pinned_empty {
                text(p, (24., 144.), 12., true, "ĐÃ GHIM", 0xb7c0c9);
                draw_icon(p, Icon::Chevron, 318., 143., 18., Color::hex(0xaab5bf));
                for (i, row) in view.pinned.iter().take(2).enumerate() {
                    let x = 21. + i as f32 * PINNED_CARD_STEP;
                    bordered(
                        p,
                        Rect::new(x, PINNED_CARD_Y, PINNED_CARD_W, PINNED_CARD_H),
                        12.,
                        0x171719,
                        Color::hex(0xffffff).alpha(0.04),
                    );
                    avatar(p, row, x + 10., 189., 34.);
                    text(p, (x + 51., 188.), 12., false, &row.contact.name, TEXT);
                    text(
                        p,
                        (x + 51., 209.),
                        11.5,
                        false,
                        &format!("{} tin nhắn mới", row.contact.unread_count.unwrap_or(0)),
                        0xb2bcc6,
                    );
                }
            }
            text(p, (24., header_y), 12., true, "GẦN ĐÂY", 0xb7c0c9);
            let label = format!("{total} hội thoại");
            let w = p.measure(Font::ui(12.), &label);
            text(p, (335. - w, header_y), 12., false, &label, 0xaab5bf);
            // Row backgrounds extend two pixels above content without moving text
            // or changing the content viewport used by partial-row scroll clipping.
            for (i, row) in recent.iter().enumerate() {
                let y = recent_top_y + i as f32 * 76. - self.scroll;
                let top = (y - 2.).max(recent_top_y - 2.);
                let bottom = (y + 74.).min(recent_top_y + viewport_h);
                if bottom <= top {
                    continue;
                }
                let selected =
                    self.selected.as_deref() == Some(pin_identity(&row.contact).as_str());
                if selected {
                    box_fill(p, Rect::new(11., top, 338., bottom - top), 12., 0x172122);
                } else if fades[i] > 0.001 {
                    p.rounded(
                        Rect::new(11., top, 338., bottom - top),
                        12.,
                        Color::hex(0xffffff).alpha(0.034 * fades[i]),
                    );
                }
            }
            p.rect(
                Rect::new(1., FOOTER_Y, 358., 1.),
                Color::hex(0xffffff).alpha(0.04),
            );
            if let Some(warn) = self.node_warning.as_deref() {
                draw_icon(p, Icon::Warning, 23., 698., 13., Color::hex(0xfbbf24));
                clipped_text(p, (39., 692.), 11., warn, 240., 0xfde68a);
            } else {
                box_fill(p, Rect::new(24., 698., 5., 5.), 2.5, TEAL);
                clipped_text(
                    p,
                    (35., 692.),
                    11.,
                    self.sync_status.as_deref().unwrap_or("Đã đồng bộ"),
                    if show_reload { 200. } else { 240. },
                    0xb0bbc4,
                );
                if show_reload {
                    reload_button(
                        p,
                        reload_rect,
                        inside(reload_rect, pointer),
                        down && inside(reload_rect, pointer),
                    );
                }
            }
            text(p, (286., 692.), 10.8, false, "Vừa xong", 0xb0bbc4);
        });
        // Native CPUI clipping retains partial rows without painting over sections/footer.
        ui.container(
            cpui::Style::column()
                .absolute()
                .left(0)
                .top(recent_top_y as i32)
                .w(348)
                .h(viewport_h as i32)
                .overflow_hidden(),
        )
        .children(|ui| {
            ui.canvas(348, viewport_h as i32).paint(|p| {
                let local_pointer = pointer.map(|(x, y)| (x, y - recent_top_y));
                for (i, row) in recent.iter().enumerate() {
                    let y = i as f32 * 76. - self.scroll;
                    if y + 76. <= 0. || y >= viewport_h {
                        continue;
                    }
                    let selected =
                        self.selected.as_deref() == Some(pin_identity(&row.contact).as_str());
                    if selected {
                        box_fill(p, Rect::new(11., y + 22., 3., 28.), 1.5, TEAL);
                    }
                    avatar(p, row, 23., y + 16., 40.);
                    if self.online_keys.contains(&pin_identity(&row.contact)) {
                        box_fill(p, Rect::new(54., y + 46., 10., 10.), 5., BG);
                        box_fill(p, Rect::new(56., y + 48., 6., 6.), 3., TEAL);
                    }
                    let unread = row.contact.unread_count.unwrap_or(0);
                    text(p, (74., y + 14.), 12.5, unread > 0, &row.contact.name, TEXT);
                    clipped_text(
                        p,
                        (74., y + 38.),
                        12.,
                        row.contact.last_text.as_deref().unwrap_or(""),
                        158.,
                        if unread > 0 { 0xd0d6dc } else { 0xaeb9c3 },
                    );
                    // Explicit global-filter action occupies the former timestamp
                    // slot; keep the row preview and all row geometry fixed.
                    let filter_rect = filter_button_rect(y);
                    let filter_hover = inside(filter_rect, local_pointer);
                    let filter_down = down && filter_hover;
                    let fill = if filter_down { 0x214b44 } else if filter_hover { 0x28685d } else { 0x1d3631 };
                    bordered(p, filter_rect, 7., fill, Color::hex(TEAL).alpha(0.65));
                    let label = "Lọc hội thoại";
                    let label_font = Font::ui(10.5).bold();
                    let label_w = p.measure(label_font, label);
                    p.text(label_font, (filter_rect.x + (filter_rect.w - label_w) / 2., filter_rect.y + 9.), label, Color::hex(TEXT));
                    if unread > 0 {
                        let label = unread.to_string();
                        let badge = unread_badge_rect(y, unread);
                        box_fill(
                            p,
                            badge,
                            badge.h / 2.,
                            if row.contact.is_group { 0xdf6876 } else { TEAL },
                        );
                        let w = p.measure(Font::ui(10.).bold(), &label);
                        text(
                            p,
                            (badge.x + (badge.w - w) / 2., badge.y + 1.),
                            10.,
                            true,
                            &label,
                            0x10211e,
                        );
                    }
                    if fades[i] > 0.01 {
                        box_fill(p, Rect::new(248., y + 39., 96., 32.), 9., 0x1c1e20);
                        for (j, (icon, on)) in [
                            (Icon::Pin, row.pinned),
                            (Icon::Filter, row.filter_on),
                            (Icon::AutoImage, row.auto_on),
                        ]
                        .into_iter()
                        .enumerate()
                        {
                            let r = Rect::new(250. + j as f32 * 31., y + 41., 28., 28.);
                            draw_button_radius(
                                p,
                                icon,
                                r,
                                on,
                                if inside(r, local_pointer) { 1. } else { 0. },
                                down && inside(r, local_pointer),
                                6.,
                            );
                        }
                    }
                }
                // Empty-body host state (0 rows): loading / empty / failed copy
                // and the retry control.
                if no_rows {
                    let msg = if filtered_out {
                        "Không có hội thoại khớp bộ lọc"
                    } else if empty_failed {
                        "Không tải được danh bạ"
                    } else if self.empty {
                        "Danh bạ trống"
                    } else {
                        "Đang tải danh bạ…"
                    };
                    let font = Font::ui(12.5);
                    let w = p.measure(font, msg);
                    p.text(
                        font,
                        ((348. - w) / 2., 180.),
                        msg,
                        Color::hex(MUTED),
                    );
                    if empty_failed {
                        // page-a: sit below the message with a clear gap
                        // (was 188, whose top edge overlapped the copy).
                        let r = Rect::new(138., 208., 84., 32.);
                        retry_button(
                            p,
                            r,
                            inside(r, local_pointer),
                            down && inside(r, local_pointer),
                        );
                    }
                }
            });
        });
        // Reserved status band under the row viewport (page-a): the error
        // strip / "loading more" line lives between the viewport and the
        // footer divider, never over a row. Rows keep their own geometry.
        if let Some(r) = band {
            let band_top = r.y - 4.;
            ui.container(
                cpui::Style::column()
                    .absolute()
                    .left(0)
                    .top(band_top)
                    .w(348)
                    .h(BAND_H),
            )
            .children(|ui| {
                ui.canvas(348, BAND_H).paint(|p| {
                    let local_pointer = pointer.map(|(x, y)| (x, y - band_top));
                    if strip {
                        let strip_r = Rect::new(21., 4., 318., 30.);
                        bordered(
                            p,
                            strip_r,
                            10.,
                            0x1b1719,
                            Color::hex(0xdf6876).alpha(0.35),
                        );
                        let strip_label = if self.refreshing {
                            "Lỗi làm mới"
                        } else {
                            "Lỗi tải trang"
                        };
                        text(p, (33., 9.), 11.5, false, strip_label, 0xe6b6c9);
                        let b = Rect::new(271., 7., 60., 24.);
                        retry_button(
                            p,
                            b,
                            inside(b, local_pointer),
                            down && inside(b, local_pointer),
                        );
                    } else if self.loading {
                        let msg = if self.refreshing {
                            "Đang làm mới…"
                        } else {
                            "Đang tải thêm…"
                        };
                        let font = Font::ui(11.5);
                        let w = p.measure(font, msg);
                        p.text(
                            font,
                            ((348. - w) / 2., 16.),
                            msg,
                            Color::hex(MUTED),
                        );
                    }
                });
            });
        }
        // Scrollbar overlay: painted in its own top-layer container over the
        // body viewport so showing/hiding it never changes row layout width
        // (content stays 348px wide; the bar floats at x=350..356).
        if scrollbar_visible_for(recent.len(), viewport_h) {
            ui.container(
                cpui::Style::column()
                    .absolute()
                    .left(0)
                    .top(recent_top_y as i32)
                    .w(360)
                    .h(viewport_h as i32),
            )
            .children(|ui| {
                ui.canvas(360, viewport_h as i32)
                    .pointer_events_none()
                    .paint(|p| {
                        box_fill(
                            p,
                            Rect::new(
                                SCROLLBAR_X,
                                SCROLLBAR_TOP
                                    + scrollbar_offset_for(self.scroll, recent.len(), viewport_h),
                                SCROLLBAR_W,
                                SCROLLBAR_H,
                            ),
                            3.,
                            0x414447,
                        );
                    });
            });
        }
        // A focusable CPUI canvas owns search IME, keeping the visual bounds fixed.
        ui.container(
            cpui::Style::column()
                .absolute()
                .left(61)
                .top(90)
                .w(265)
                .h(25),
        )
        .children(|ui| {
            let search = ui
                .canvas(265, 25)
                .ime()
                .aria_label("Tìm danh bạ")
                .paint(|p| {
                    text(
                        p,
                        (0., 2.),
                        12.8,
                        false,
                        if self.query.is_empty() {
                            "Tìm tên hoặc số điện thoại"
                        } else {
                            &self.query
                        },
                        0xaab2bb,
                    );
                });
            if let Some(ime) = ui.ime_on(&search) {
                if !ime.text().is_empty() {
                    self.query.push_str(ime.text());
                    self.actions.push(Action::Search(self.query.clone()));
                }
            }
            if ui.key_pressed_on(&search, Key::Backspace) {
                self.query.pop();
                self.actions.push(Action::Search(self.query.clone()));
            }
        });
        if inside(Rect::new(307., 25., 32., 32.), pointer) {
            ui.container(
                cpui::Style::column()
                    .absolute()
                    .left(99)
                    .top(126)
                    .w(240)
                    .h(28),
            )
            .children(|ui| {
                ui.canvas(240, 28)
                    .aria_role(cpui::accesskit::Role::Tooltip)
                    .aria_label(CLOSE_TIP)
                    .pointer_events_none()
                    .paint(|p| {
                        bordered(
                            p,
                            Rect::new(0., 0., 240., 28.),
                            8.,
                            0x202124,
                            Color::hex(0xffffff).alpha(0.08),
                        );
                        text(p, (10., 3.), 11., false, CLOSE_TIP, TEXT);
                    });
            });
        }
        ui.container(
            cpui::Style::column()
                .absolute()
                .left(307)
                .top(25)
                .w(32)
                .h(55),
        )
        .children(|ui| {
            let close = ui
                .canvas(32, 32)
                .aria_role(cpui::accesskit::Role::Button)
                .aria_label(CLOSE_TIP)
                .paint(|_| {});
            let _ = close;
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contacts_b2b_scrollbar_overlay_geometry_is_independent_of_content_width() {
        // Content viewport stays 348px wide (rows 0..348); the scrollbar is an
        // overlay at the panel edge 350..356 and never takes layout width.
        assert_eq!(SCROLLBAR_X, 350.);
        assert_eq!(SCROLLBAR_W, 6.);
        assert!(SCROLLBAR_X + SCROLLBAR_W <= 360.);
        assert!(!scrollbar_visible(5), "5 rows fit: no scrollbar");
        assert!(scrollbar_visible(6), "6 rows overflow: scrollbar shown");
        assert_eq!(scrollbar_offset(0., 24), 0., "thumb at mock-b rest position");
        assert_eq!(scrollbar_offset(100_000., 24), SCROLLBAR_TRAVEL);
        assert_eq!(SCROLLBAR_TOP, 41.);
        assert_eq!(SCROLLBAR_TOP + SCROLLBAR_TRAVEL, 221.);
    }

    #[test]
    fn page_a_status_band_is_reserved_below_rows_never_over_them() {
        // Rows + page error (the owner screenshot: 9 rows + error): the band
        // shrinks the scrolling viewport instead of painting over rows.
        let h = body_height(true, true, false);
        assert_eq!(h, BODY_H - BAND_H);
        let viewport_bottom = BODY_TOP + h;
        let band = band_rect(true, true, false).expect("strip band");
        assert!(band.y >= viewport_bottom, "band {} over viewport bottom {}", band.y, viewport_bottom);
        assert!(band.y + band.h <= 680., "band must stay above the footer divider");
        assert_eq!(band.y, 646.);
        assert_eq!(band.h, 30.);
        // Last visible row of 9 sits at 294 + 6*76 .. clipped at viewport bottom.
        assert!(viewport_bottom <= band.y);
        // Loading more with rows also reserves the band (no overlay on rows).
        let band_loading = band_rect(true, false, true).expect("loading band");
        assert!(band_loading.y >= BODY_TOP + body_height(true, false, true));
        assert_eq!(body_height(true, false, true), BODY_H - BAND_H);
        // No band when rows are absent (empty/loading/error copy lives in body)
        // or when there is no error/loading state.
        assert_eq!(band_rect(false, true, false), None);
        assert_eq!(band_rect(false, false, true), None);
        assert_eq!(body_height(false, true, false), BODY_H);
        assert_eq!(band_rect(true, false, false), None);
        assert_eq!(body_height(true, false, false), BODY_H);
        // Scrollbar travel stays inside the shortened viewport.
        let off = scrollbar_offset_for(100_000., 24, h);
        assert!(SCROLLBAR_TOP + off + SCROLLBAR_H <= BODY_TOP + h);
    }

    #[test]
    fn pin_empty_hides_pinned_section_and_recent_rises_under_search() {
        // Mockup frame b (owner chose A): no pinned -> whole ĐÃ GHIM section
        // hidden (0px, no header/chevron/gap); Gần đây header 129, row top 169.
        assert_eq!(recent_top(true), 169.);
        assert_eq!(recent_top(false), 294.);
        assert_eq!(recent_header_y(true), 129.);
        assert_eq!(recent_header_y(false), 264.);
        assert_eq!(recent_full_height(true), 511.);
        assert_eq!(recent_full_height(false), 386.);
        // Recent viewport grows to the footer (169 + 511 = 680).
        assert_eq!(recent_top(true) + recent_full_height(true), FOOTER_Y);
        assert_eq!(body_height_for(true, true, false, false), 511.);
        // Scroll clamp follows the new taller viewport: 6 rows (456px) fit
        // when pinned is empty, whereas pinned-present scrolls at 6 rows.
        assert!(!scrollbar_visible_for(6, 511.));
        assert!(scrollbar_visible_for(7, 511.));
        assert!(!scrollbar_visible(5) && scrollbar_visible(6));
        // Empty-error retry moves with the new viewport top (169 + 208).
        assert_eq!(recent_top(true) + 208., 377.);
    }

    #[test]
    fn pin_present_keeps_two_column_card_geometry() {
        // With pinned conversations: header 32px + 2-column cards 154x65 at
        // y=173 (take 2), Gần đây header 264, recent top 294/height 386.
        assert_eq!(PINNED_CARD_Y, 173.);
        assert_eq!(PINNED_CARD_W, 154.);
        assert_eq!(PINNED_CARD_H, 65.);
        assert_eq!(PINNED_CARD_STEP, 164.);
        let first = Rect::new(21., PINNED_CARD_Y, PINNED_CARD_W, PINNED_CARD_H);
        let second = Rect::new(
            21. + PINNED_CARD_STEP,
            PINNED_CARD_Y,
            PINNED_CARD_W,
            PINNED_CARD_H,
        );
        assert_eq!(second.x, 185.);
        assert!(first.x + first.w <= second.x, "two columns side by side");
        assert!(second.x + second.w <= 360., "second card stays inside panel");
        assert_eq!(first.y + first.h, 238.);
        assert!(first.y + first.h < recent_header_y(false));
        assert_eq!(recent_top(false), 294.);
        assert_eq!(body_height_for(false, true, false, false), 386.);
        // Not the rejected 1-column 76px row geometry.
        assert_ne!(PINNED_CARD_H, 76.);
    }

    #[test]
    fn pin_empty_with_error_band_keeps_band_clear_of_rows() {
        // 0 pinned + rows + page error: viewport 169..642, band stays
        // 646..676, footer 680 (page-a band never painted over rows).
        let vh = body_height_for(true, true, true, false);
        assert_eq!(vh, 473.);
        let vp_bottom = recent_top(true) + vh;
        assert_eq!(vp_bottom, 642.);
        let band = band_rect_for(true, true, true, false).expect("reserved band");
        assert_eq!(band.y, 646.);
        assert_eq!(band.h, 30.);
        assert!(band.y >= vp_bottom, "band {} over rows ending {}", band.y, vp_bottom);
        assert!(band.y + band.h <= FOOTER_Y);
        // Hit-rects clip to viewport_h (page-c F2): a row at 600..676 is
        // clipped at 642 and a row starting below 642 yields no hit at all.
        let clipped = recent_hit(Rect::new(12., 600., 236., 76.), recent_top(true), vh)
            .expect("partially visible row");
        assert_eq!(clipped.y + clipped.h, 642.);
        assert!(recent_hit(Rect::new(12., 642., 236., 76.), recent_top(true), vh).is_none());
        // 0 pinned + 0 rows + error: no band; empty copy at local 180 (abs 349)
        // and retry at local 208 (abs 377) inside the taller viewport.
        assert_eq!(band_rect_for(true, false, true, false), None);
        assert_eq!(body_height_for(true, false, true, false), 511.);
        assert!(377. + 32. <= FOOTER_Y);
        // Scrollbar travel stays inside the pin-empty viewport when band shown.
        let off = scrollbar_offset_for(100_000., 24, vh);
        assert!(recent_top(true) + SCROLLBAR_TOP + off + SCROLLBAR_H <= vp_bottom);
    }
}
