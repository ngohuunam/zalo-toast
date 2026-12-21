//! Render-only cửa sổ chat CPUI (chặng B1). Nhận `ChatVm` (từ engine RAM A) và
//! vẽ toàn bộ header/list/composer-placeholder/trạng thái; host đọc `Action`
//! để điều khiển cửa sổ + ChatHistory. Cùng file được app.rs (Windows) và
//! harness render headless dùng chung — không có code riêng cho ảnh.
#![allow(dead_code)]

use crate::chatwindow::{
    build_rows, classify_media, picker_slots, preview_excerpt, ChatMediaDownloadState, ChatUiState,
    ChatVm, ComposerState, EnterResult, ListRow, MediaKind, MessageHover, ScrollState,
    COMPOSER_PLACEHOLDER, EMPTY_TEXT, EXPAND_TOOLTIP, LOCK_REASON, OFFLINE_BANNER,
    PICKER_GAP, PICKER_ITEM, QUOTE_CANCEL_LABEL, QUOTE_LANE_PREFIX, REACT_ICONS,
    RETRY_SEND_LABEL, SAVE_LOCAL_TOOLTIP, SENDING_LABEL,
};
use crate::chat_persist::{
    storage_summary, DELETE_CONFIRM_TEXT, DELETE_LABEL, DELETE_STORED_LABEL, KEEP_LABEL,
    StoredStats,
};
use cpui::{Color, Font, Key, LineCap, LineJoin, Painter, Path, Rect, StrokeStyle, Ui};

pub const W: f32 = 720.0;
pub const H: f32 = 860.0;
pub const HEADER_H: f32 = 64.0;
pub const BANNER_H: f32 = 36.0;
pub const COMPOSER_BAR_H: f32 = 76.0;
/// Nút phóng trên thẻ toast: icon 16×16 trong cell 22×22 (SPEC §1).
pub const EXPAND_CELL: f32 = 22.0;
pub const EXPAND_ICON: f32 = 16.0;
/// Nút hành động hover trên tin (react / reply): 26×24.
pub const ACT_W: f32 = 26.0;
pub const ACT_H: f32 = 24.0;
pub const ACT_GAP: f32 = 4.0;
/// Avatar toast card (ISSUE-1 B2FIX): đĩa 30px tâm card.x+30. Painter::circle
/// vẽ nét giữa trên radius nên radius 7.5 + width 15 → bán kính ngoài 15,
/// kết thúc card.x+45, khe 9px tới chữ preview bắt đầu card.x+54.
pub const TOAST_AVATAR_CX: f32 = 30.0;
pub const TOAST_AVATAR_OUTER: f32 = 15.0;
pub const TOAST_AVATAR_RADIUS: f32 = 7.5;
pub const TOAST_AVATAR_WIDTH: f32 = 15.0;
pub const TOAST_PREVIEW_X: f32 = 54.0;

const BG: u32 = 0x141416;
const SURFACE: u32 = 0x1b1b1f;
const TEXT: u32 = 0xf2f3f4;
const MUTED: u32 = 0xb0b7bf;
const TEAL: u32 = 0x2dd4bf;
const TEAL_TEXT: u32 = 0x79f1d9;
const BUBBLE_MINE: u32 = 0x134e4a;
const BUBBLE_OTHER: u32 = 0x24242a;
const WARN_BG: u32 = 0x3a2f10;
const WARN_TEXT: u32 = 0xfde68a;
const ERR_BG: u32 = 0x3a1d1d;
const ERR_TEXT: u32 = 0xfca5a5;
const GREEN: u32 = 0x4ade80;
const AMBER: u32 = 0xf59e0b;
// Design tokens from results/tdh-mockup-spec.md (RGB sRGB opaque).
const SURFACE_BTN: u32 = 0x232327;
const SURFACE_HOVER: u32 = 0x2c2c31;
const SURFACE_PRESS: u32 = 0x214b44;
const SURFACE_PRESS_STRONG: u32 = 0x28685d;
const SURFACE_DISABLED: u32 = 0x1f2023;
const TEXT_DISABLED: u32 = 0x9aa2ab;
const DANGER_HOVER: u32 = 0x3a1d1d;
const DANGER_PRESS: u32 = 0x5a2222;
const CHIP_IDLE: u32 = 0x1d3631;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Thu về toast (giữ RAM lịch sử + draft) — nút/Esc.
    Minimize,
    /// Tắt hẳn: đóng + remove RAM engine.
    Close,
    /// Thử lại sau lỗi node (giữ RAM).
    Retry,
    /// Badge "tin mới ↓": xuống đáy + xoá badge.
    JumpToBottom,
    /// Cuộn lên gần đầu: tải thêm 100 tin.
    LoadMore,
    /// Bật/tắt "Lưu local" opt-in từng hội thoại — host ghi settings + file JSONL.
    ToggleSave,
    /// Mở/đóng menu cửa sổ (dung lượng/số tin đã lưu + nút Xóa dữ liệu đã lưu).
    ToggleMenu,
    /// Bấm "Xóa dữ liệu đã lưu" trong menu → host hiện hộp hỏi xác nhận.
    DeleteStored,
    /// Trả lời hộp hỏi "Xóa luôn dữ liệu đã lưu?": true = Xóa, false = Giữ lại.
    ConfirmDelete(bool),
    /// Composer: draft đổi (host gọi ChatHistory::set_draft để giữ khi thu về toast).
    DraftChanged(String),
    /// Keyboard focus opens the message reaction picker.
    FocusReact(usize),
    /// Keyboard focus on the composer input (no host side effect).
    FocusComposer,
    /// Keyboard focus on the composer Send button (no host side effect).
    FocusSend,
    /// Composer: Enter/nút Gửi — gửi qua đường send hiện có với cli + idem.
    Send {
        cli_msg_id: String,
        idem: String,
        text: String,
        quote: Option<usize>,
    },
    /// Bấm "Gửi lại" trên tin Failed: dùng lại đúng idem cũ.
    RetrySend(String),
    /// Hover tin → reply-quote: đặt composer vào chế độ trích dẫn tin `index`.
    ReplyTo(usize),
    /// Hủy trích dẫn trong composer.
    CancelReply,
    /// Chọn react trong picker cho tin `index` (icon = tên engine: heart/like/…).
    React { index: usize, icon: String },
    /// Bấm ảnh thumbnail: mở viewer lớn (image_viewer).
    OpenImage(usize),
    /// Bấm nút tải ảnh/file (file_dl).
    Download(usize),
}

#[derive(Default)]
pub struct ChatWindowView {
    pub scroll: ScrollState,
    /// Trạng thái hiển thị của toggle Lưu local (đồng bộ từ vm.save_local).
    pub save_local: bool,
    /// Menu cửa sổ đang mở (chặng C).
    pub menu_open: bool,
    /// Composer: draft, quote, tin Sending/Failed (thuần, test headless).
    pub composer: ComposerState,
    /// Hover/react/reply state thuần.
    pub msg_hover: MessageHover,
    /// Vị trí focus bàn phím (viền teal) cho test hover/focus/pressed.
    pub focus: Option<Action>,
    /// Composer nhận text chỉ sau khi người dùng click vào vùng nhập.
    pub composer_focused: bool,
    /// Hover đang vẽ (đọc được sau frame cho test).
    pub hover: Option<Action>,
    /// Composer submit hover (not an Action until click).
    pub hover_submit: bool,
    press: Option<Hit>,
    actions: Vec<Action>,
    prev_tail: Option<String>,
    prev_len: usize,
    prev_content_h: f32,
    inited: bool,
    load_more_latched: bool,
    draft_synced: bool,
}

/// Hit nội bộ của một frame (một số hit không phải Action gửi host).
#[derive(Clone, Debug, PartialEq, Eq)]
enum Hit {
    Act(Action),
    OpenPicker(usize),
    PickIcon { index: usize, icon: usize },
    FocusComposer,
    SubmitComposer,
    Noop,
}

fn inside(r: Rect, p: Option<(f32, f32)>) -> bool {
    p.is_some_and(|(x, y)| x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h)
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
    let f = if bold { Font::ui(size).bold() } else { Font::ui(size) };
    p.text(f, (at.0, at.1 + 2.), s, Color::hex(color));
}

fn clipped(p: &mut Painter<'_>, at: (f32, f32), size: f32, s: &str, width: f32, color: u32) {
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

fn clipped_bold(p: &mut Painter<'_>, at: (f32, f32), size: f32, s: &str, width: f32, color: u32) {
    let font = Font::ui(size).bold();
    let mut s = s.to_string();
    if p.measure(font, &s) > width {
        while !s.is_empty() && p.measure(font, &format!("{s}…")) > width {
            s.pop();
        }
        s.push('…');
    }
    p.text(font, (at.0, at.1 + 2.), s, Color::hex(color));
}

fn wrapped(
    measure: &dyn Fn(Font, &str) -> f32,
    font: Font,
    text: &str,
    max_w: f32,
) -> Vec<String> {
    let mut lines = Vec::new();
    for para in text.replace('\r', "").split('\n') {
        let mut line = String::new();
        for word in para.split_whitespace() {
            let cand = if line.is_empty() {
                word.to_string()
            } else {
                format!("{line} {word}")
            };
            if measure(font, &cand) <= max_w {
                line = cand;
            } else {
                if !line.is_empty() {
                    lines.push(std::mem::take(&mut line));
                }
                if measure(font, word) <= max_w {
                    line = word.to_string();
                } else {
                    // Từ quá dài (URL): cắt theo ký tự để không tràn bong bóng.
                    for ch in word.chars() {
                        let cand = format!("{line}{ch}");
                        if !line.is_empty() && measure(font, &cand) > max_w {
                            lines.push(std::mem::take(&mut line));
                        }
                        line.push(ch);
                    }
                }
            }
        }
        lines.push(line);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

// ---------------------------------------------------------------------------
// Icon vector expand 16×16 (mũi tên chéo ra góc) — nút phóng trên thẻ toast.

/// Vẽ icon expand (lucide `maximize-2`: hai mũi tên chéo ra hai góc) trong
/// hộp `size×size` tại `(x, y)`, stroke 1.6 round. Không dùng icon font.
pub fn draw_expand_icon(p: &mut Painter<'_>, x: f32, y: f32, size: f32, color: Color) {
    let s = size / 24.0;
    let stroke = (1.7 * s).max(1.1);
    let mut line = |a: (f32, f32), b: (f32, f32)| {
        p.line(
            (x + a.0 * s, y + a.1 * s),
            (x + b.0 * s, y + b.1 * s),
            stroke,
            color,
        )
    };
    // Góc trên-phải.
    line((15., 3.), (21., 3.));
    line((21., 3.), (21., 9.));
    line((21., 3.), (14., 10.));
    // Góc dưới-trái.
    line((9., 21.), (3., 21.));
    line((3., 21.), (3., 15.));
    line((3., 21.), (10., 14.));
}

/// Icon “Thu về toast”: chevron đi vào khay toast, viewBox 24×24, nét 1.75px
/// round cap/join, căn giữa quang học trong ô 24×24 (nút 132×32 giữ nguyên).
/// Vùng nét được giữ trong ô vẽ 16×16 để không tràn cell; không dùng glyph font.
pub fn draw_minimize_toast_icon(p: &mut Painter<'_>, x: f32, y: f32, size: f32, color: Color) {
    let view = 24.0;
    // Nét 1.75px tại 1x; chiều rộng nét thực được chặn trong hộp 16×16.
    let eff = size * 0.5;
    let s = eff / view;
    let cx = x + size / 2.0;
    let cy = y + size / 2.0;
    let tx = cx - 12.0 * s;
    let ty = cy - 12.5 * s;
    let pt = |vx: f32, vy: f32| (tx + vx * s, ty + vy * s);
    let mut chevron = Path::new();
    let (a, b, c) = (pt(7., 6.), pt(12., 11.), pt(17., 6.));
    chevron.move_to(a.0, a.1).line_to(b.0, b.1).line_to(c.0, c.1);
    let mut tray = Path::new();
    let (m0, m1, q1, q2, m2, l1, q3, q4, m3) = (
        pt(4., 13.),
        pt(4., 16.),
        pt(4., 19.),
        pt(7., 19.),
        pt(7., 19.),
        pt(17., 19.),
        pt(20., 19.),
        pt(20., 16.),
        pt(20., 13.),
    );
    tray.move_to(m0.0, m0.1)
        .line_to(m1.0, m1.1)
        .quad_to(q1.0, q1.1, q2.0, q2.1)
        .line_to(m2.0, m2.1)
        .line_to(l1.0, l1.1)
        .quad_to(q3.0, q3.1, q4.0, q4.1)
        .line_to(m3.0, m3.1);
    let mut inner = Path::new();
    let (ia, ib) = (pt(9., 16.), pt(15., 16.));
    inner.move_to(ia.0, ia.1).line_to(ib.0, ib.1);
    let style = StrokeStyle::new(1.75).cap(LineCap::Round).join(LineJoin::Round);
    p.stroke_path(&chevron, style.clone(), color);
    p.stroke_path(&tray, style.clone(), color);
    p.stroke_path(&inner, style, color);
}

/// Icon tải xuống (mũi tên vào khay) viewBox 16×16 cùng hệ nét 1.75px.
pub fn draw_download_icon(p: &mut Painter<'_>, x: f32, y: f32, size: f32, color: Color) {
    let s = size / 16.0;
    let pt = |vx: f32, vy: f32| (x + vx * s, y + vy * s);
    let mut stem = Path::new();
    let (a, b) = (pt(8., 2.5), pt(8., 9.5));
    stem.move_to(a.0, a.1).line_to(b.0, b.1);
    let mut head = Path::new();
    let (h0, h1, h2) = (pt(5., 7.), pt(8., 10.), pt(11., 7.));
    head.move_to(h0.0, h0.1).line_to(h1.0, h1.1).line_to(h2.0, h2.1);
    let mut tray = Path::new();
    let (t0, t1, t2, t3, t4, t5, t6, t7) = (
        pt(3., 11.),
        pt(3., 12.5),
        pt(3., 14.),
        pt(4.5, 14.),
        pt(4.5, 14.),
        pt(11.5, 14.),
        pt(13., 14.),
        pt(13., 12.5),
    );
    tray.move_to(t0.0, t0.1)
        .line_to(t1.0, t1.1)
        .quad_to(t2.0, t2.1, t3.0, t3.1)
        .line_to(t4.0, t4.1)
        .line_to(t5.0, t5.1)
        .quad_to(t6.0, t6.1, t7.0, t7.1)
        .line_to(pt(13., 11.).0, pt(13., 11.).1);
    let style = StrokeStyle::new(1.75).cap(LineCap::Round).join(LineJoin::Round);
    p.stroke_path(&stem, style.clone(), color);
    p.stroke_path(&head, style.clone(), color);
    p.stroke_path(&tray, style, color);
}

/// Hover overlay của nút phóng: cùng ngôn ngữ nút ghim/lọc/tải-ảnh hiện có
/// (ghost 22×22, hover nền sáng nhẹ, pressed teal tối, focus viền teal).
/// `faded` = thẻ đang mờ (faded) → icon mờ theo như các nút khác.
pub fn draw_expand_button(
    p: &mut Painter<'_>,
    cell: Rect,
    faded: bool,
    hover: bool,
    pressed: bool,
    focused: bool,
) {
    let alpha = if faded { 0.42 } else { 1.0 };
    let radius = 6.0;
    if pressed {
        p.rounded(cell, radius, Color::hex(0x214b44).alpha(0.9 * alpha));
    } else if hover {
        p.rounded(cell, radius, Color::hex(0xffffff).alpha(0.08 * alpha));
    }
    if focused {
        p.rounded(
            cell,
            radius,
            Color::hex(TEAL).alpha(0.95),
        );
        p.rounded(
            Rect::new(cell.x + 1.5, cell.y + 1.5, cell.w - 3., cell.h - 3.),
            radius - 1.,
            Color::hex(if pressed { 0x214b44 } else { BG }),
        );
    }
    let idx = (cell.w - EXPAND_ICON) / 2.0;
    let idy = (cell.h - EXPAND_ICON) / 2.0;
    let icon_color = if faded {
        0x9aa2ab
    } else if hover || pressed || focused {
        TEAL_TEXT
    } else {
        TEXT
    };
    draw_expand_icon(
        p,
        cell.x + idx,
        cell.y + idy,
        EXPAND_ICON,
        Color::hex(icon_color).alpha(alpha),
    );
}

// ---------------------------------------------------------------------------
// Cửa sổ chat

struct MsgGeom {
    index: usize,
    sender: String,
    first: bool,
    mine: bool,
    lines: Vec<String>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    quote: Option<String>,
    media: Option<MediaKind>,
    link: bool,
}

struct DayGeom {
    label: String,
    y: f32,
}

struct OutGeom {
    cli: String,
    lines: Vec<String>,
    failed: Option<String>,
    sending: bool,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

fn action_anchor(m: &MsgGeom, by: f32, win_w: f32) -> (f32, f32) {
    let total = ACT_W * 2.0 + ACT_GAP;
    let mut ax = if m.mine { m.x - 8.0 - total } else { m.x + m.w + 8.0 };
    if ax < 4.0 {
        ax = 4.0;
    }
    if ax + total > win_w - 4.0 {
        ax = (win_w - 4.0 - total).max(4.0);
    }
    (ax, by + 4.0)
}

impl ChatWindowView {
    pub fn drain_actions(&mut self) -> impl Iterator<Item = Action> + '_ {
        self.actions.drain(..)
    }

    pub fn set_focus(&mut self, focus: Option<Action>) {
        self.focus = focus;
    }

    fn trigger_action(&mut self, a: Action, vm: &ChatVm) {
        if let Action::FocusReact(index) = a {
            self.focus = Some(Action::FocusReact(index));
            self.msg_hover.open_picker(index);
            return;
        }
        if a == Action::FocusComposer {
            self.focus = Some(a);
            self.composer_focused = true;
            return;
        }
        if a == Action::FocusSend {
            if vm.can_reply && !self.composer.draft.trim().is_empty() {
                self.focus = Some(a);
                self.try_submit(vm);
            }
            return;
        }
        if a == Action::ToggleMenu {
            self.menu_open = !self.menu_open;
        }
        if a == Action::DeleteStored {
            self.menu_open = false;
        }
        if a == Action::JumpToBottom {
            self.scroll.jump_to_bottom();
        }
        if let Action::ReplyTo(i) = a {
            self.composer.reply = crate::chatwindow::reply_target_for(&vm.messages, i);
            self.msg_hover.close_picker();
        }
        if a == Action::CancelReply {
            self.composer.reply = None;
            self.msg_hover.cancel_reply();
        }
        if let Action::RetrySend(cli) = &a {
            self.composer.retry(cli);
        }
        self.actions.push(a);
    }

    fn try_submit(&mut self, vm: &ChatVm) {
        if let Some(item) = self.composer.submit(&vm.account, &vm.conv_id) {
            self.actions.push(Action::Send {
                cli_msg_id: item.cli_msg_id.clone(),
                idem: item.idem.clone(),
                text: item.text.clone(),
                quote: item.quote.as_ref().map(|q| q.index),
            });
            self.actions.push(Action::DraftChanged(String::new()));
        }
    }

    /// Vẽ một frame. `now_ms` cho nhãn ngày (Hôm nay/Hôm qua/dd-mm-yyyy).
    pub fn ui(&mut self, ui: &mut Ui<'_>, vm: &ChatVm, now_ms: i64) {
        let pointer = ui.pointer();
        let down = ui.input().down;
        let pressed = ui.input().pressed;
        let released = ui.input().released;
        let wheel = ui.input().scroll;
        let keys = ui.input().keys.clone();
        let typed = ui.input().text.clone();
        let shift = ui.input().shift;
        let (win_w, win_h) = ui.window_size();
        let mut w = ui.available_width().max(win_w);
        let mut h = win_h;
        if !(w.is_finite() && w >= 320.0) {
            w = W;
        }
        if !(h.is_finite() && h >= 400.0) {
            h = H;
        }
        // Draft từ engine (ChatHistory::snapshot) chỉ sync lần đầu; sau đó view
        // giữ draft và báo DraftChanged để host set_draft (giữ khi thu về toast).
        if !self.draft_synced {
            if self.composer.draft.is_empty() && !vm.draft.is_empty() {
                self.composer.draft = vm.draft.clone();
            }
            self.draft_synced = true;
        }
        self.save_local = vm.save_local;
        let esc = keys.contains(&Key::Escape);
        if esc {
            if self.menu_open {
                self.menu_open = false;
            } else if self.msg_hover.picker_for.is_some() {
                self.msg_hover.close_picker();
            } else if self.composer_focused {
                self.composer_focused = false;
            } else if self.composer.reply.is_some() {
                self.composer.reply = None;
                self.actions.push(Action::CancelReply);
            } else {
                self.actions.push(Action::Minimize);
            }
        }
        // Bàn phím composer: gõ text, Backspace, Enter gửi / Shift+Enter xuống dòng.
        if vm.can_reply && self.composer_focused && self.composer.composer_visible(vm.can_reply) {
            let mut draft_changed = false;
            if !typed.is_empty() {
                crate::chatwindow::composer_push_text(&mut self.composer.draft, &typed);
                draft_changed = true;
            }
            if keys.contains(&Key::Backspace) {
                crate::chatwindow::composer_backspace(&mut self.composer.draft);
                draft_changed = true;
            }
            if keys.contains(&Key::Enter) {
                match crate::chatwindow::composer_enter(&mut self.composer.draft, shift) {
                    EnterResult::Newline => draft_changed = true,
                    EnterResult::Submit(text) => {
                        self.composer.draft = text;
                        self.try_submit(vm);
                        draft_changed = false;
                    }
                    EnterResult::Empty => {}
                }
            }
            if draft_changed {
                self.actions.push(Action::DraftChanged(self.composer.draft.clone()));
            }
        }
        let state = vm.ui_state();
        let link = vm.link;
        let banner = !link.is_connected() && state != ChatUiState::Loading;
        let list_top = HEADER_H + if banner { BANNER_H } else { 0.0 };
        let composer_top = h - COMPOSER_BAR_H;
        let err_text = vm.error_text();
        let err_band = state == ChatUiState::Ready && err_text.is_some();
        let band_h = if err_band { 40.0 } else { 0.0 };
        let list_bottom = if vm.can_reply { composer_top } else { h - 34.0 };
        let viewport_h = (list_bottom - list_top - band_h).max(40.0);
        let content_top = list_top + band_h;

        // ----- Đo & dàn trang (dùng font system của CPUI, ngoài paint) ----
        let pad_x = 20.0;
        let bubble_max = (w - pad_x * 2.0 - 90.0).clamp(180.0, 470.0);
        let font = Font::ui(13.5);
        let mut days: Vec<DayGeom> = Vec::new();
        let mut msgs: Vec<MsgGeom> = Vec::new();
        let mut outs: Vec<OutGeom> = Vec::new();
        let mut cursor = 10.0f32;
        if state == ChatUiState::Ready {
            let rows = build_rows(&vm.messages, now_ms);
            let fonts = ui.font_system();
            let measure = |f: Font, s: &str| fonts.measure(f, s);
            for row in rows {
                match row {
                    ListRow::Day { label, .. } => {
                        days.push(DayGeom { label, y: cursor });
                        cursor += 34.0;
                    }
                    ListRow::Message { index, group_first, sender } => {
                        let Some(m) = vm.messages.get(index) else { continue };
                        let media = classify_media(m);
                        let body = if m.deleted {
                            "(tin đã thu hồi)".to_string()
                        } else {
                            match &media {
                                Some(MediaKind::Image) => "[Ảnh] bấm xem lớn · Tải".to_string(),
                                Some(MediaKind::File) => {
                                    format!("[Tệp] {} · Tải", crate::chatwindow::media_title(m))
                                }
                                Some(MediaKind::Missing(t)) => t.clone(),
                                None => {
                                    if m.text.is_empty() {
                                        "(trống)".to_string()
                                    } else {
                                        m.text.clone()
                                    }
                                }
                            }
                        };
                        let quote = m.quote.as_ref().map(|q| {
                            preview_excerpt(
                                if q.content.trim().is_empty() { "(trích dẫn)" } else { &q.content },
                                64,
                            )
                        });
                        let lines = wrapped(&measure, font, &body, bubble_max - 24.0);
                        let text_w = lines
                            .iter()
                            .map(|l| measure(font, l))
                            .fold(0.0f32, f32::max)
                            .min(bubble_max - 24.0);
                        let bw = (text_w + 24.0).max(64.0).max(if media.is_some() { 190.0 } else { 0.0 });
                        let label_h = if group_first && !sender.is_empty() { 16.0 } else { 0.0 };
                        let quote_h = if quote.is_some() { 24.0 } else { 0.0 };
                        // Chừa dải dưới cho chip "⬇ tải" để không đè lên chữ cuối.
                        let chip_h = if matches!(media, Some(MediaKind::Image) | Some(MediaKind::File) | Some(MediaKind::Missing(_))) {
                            22.0
                        } else {
                            0.0
                        };
                        let bh = (lines.len() as f32 * 19.0 + 16.0 + label_h + quote_h + chip_h).max(36.0);
                        let mine = m.is_self;
                        let x = if mine { w - pad_x - bw } else { pad_x };
                        let link = lines.len() == 1
                            && (lines[0].starts_with("http://") || lines[0].starts_with("https://"));
                        msgs.push(MsgGeom {
                            index,
                            sender: sender.clone(),
                            first: group_first,
                            mine,
                            lines,
                            x,
                            y: cursor,
                            w: bw,
                            h: bh,
                            quote,
                            media,
                            link,
                        });
                        cursor += bh + 8.0;
                    }
                }
            }
            // Tin gửi đi (Sending/Failed) vẽ sau danh sách, cùng phía phải.
            for o in &self.composer.outgoing {
                let lines = wrapped(&measure, font, &o.text, bubble_max - 24.0);
                let text_w = lines
                    .iter()
                    .map(|l| measure(font, l))
                    .fold(0.0f32, f32::max)
                    .min(bubble_max - 24.0);
                let bw = (text_w + 24.0).max(120.0);
                let (failed, sending) = match &o.state {
                    crate::chatwindow::SendState::Failed(reason) => (Some(reason.clone()), false),
                    crate::chatwindow::SendState::Sending => (None, true),
                    crate::chatwindow::SendState::Sent => (None, false),
                };
                let status_h = if failed.is_some() { 42.0 } else if sending { 18.0 } else { 0.0 };
                let bh = lines.len() as f32 * 19.0 + 12.0 + status_h;
                let x = w - pad_x - bw;
                outs.push(OutGeom {
                    cli: o.cli_msg_id.clone(),
                    lines,
                    failed,
                    sending,
                    x,
                    y: cursor,
                    w: bw,
                    h: bh,
                });
                cursor += bh + 8.0;
            }
        }
        let content_h = if state == ChatUiState::Ready { cursor + 6.0 } else { 0.0 };

        // ----- Cập nhật scroll/badge thuần (chatwindow::ScrollState) -------
        let tail_key = vm
            .messages
            .last()
            .map(|m| {
                m.dedupe_key()
                    .map(str::to_string)
                    .unwrap_or_else(|| format!("ts:{}", m.ts))
            });
        let len = vm.messages.len();
        let appended = if self.inited {
            if tail_key != self.prev_tail && tail_key.is_some() {
                len.saturating_sub(self.prev_len).max(1)
            } else {
                0
            }
        } else {
            0
        };
        let prepended = self.inited && len > self.prev_len && tail_key == self.prev_tail;
        if state == ChatUiState::Ready {
            if prepended {
                let added_h = (content_h - self.prev_content_h).max(0.0);
                self.scroll.on_metrics(content_h, viewport_h, 0);
                self.scroll.preserve_after_prepend(added_h);
            } else {
                self.scroll.on_metrics(content_h, viewport_h, appended);
            }
        }
        self.prev_tail = tail_key;
        self.prev_len = len;
        self.prev_content_h = content_h;
        self.inited = true;

        let list_rect = Rect::new(0., content_top, w, viewport_h);
        if inside(list_rect, pointer) && wheel != 0.0 {
            self.scroll.scroll_by(wheel);
        }
        let scroll = self.scroll.offset;

        // Hover tin: con trỏ trong bong bóng → hiện react/reply; ngoài hết thì bỏ hover.
        let mut hovered_msg: Option<usize> = None;
        for m in &msgs {
            let by = content_top + m.y - scroll;
            let br = Rect::new(m.x, by, m.w, m.h);
            if inside(br, pointer) {
                hovered_msg = Some(m.index);
            }
        }
        if hovered_msg.is_some() {
            self.msg_hover.hover(hovered_msg);
        } else if self.msg_hover.picker_for.is_none() && pressed {
            self.msg_hover.hover(None);
        }
        // Click ra ngoài picker + nút khi picker mở → đóng picker.
        if let Some(pi) = self.msg_hover.picker_for {
            if false && pressed && !hovered_msg.is_some_and(|i| i == pi) {
                self.msg_hover.close_picker();
            }
        }

        // ----- Hit rects ----------------------------------------------------
        let btn_y = 16.0;
        let close_r = Rect::new(w - 20. - 84., btn_y, 84., 32.);
        let min_r = Rect::new(close_r.x - 8. - 132., btn_y, 132., 32.);
        let save_r = Rect::new(min_r.x - 8. - 148., btn_y, 148., 32.);
        // Chặng C: nút menu cửa sổ "⋮" bên trái Lưu local (chừa chỗ khi cửa sổ hẹp).
        let menu_r = if save_r.x >= 120. {
            Rect::new(save_r.x - 6. - 28., btn_y, 28., 32.)
        } else {
            Rect::new(0., 0., 0., 0.)
        };
        let name_limit = if menu_r.w > 0. { menu_r.x } else { min_r.x };
        let panel = Rect::new(w - 20. - 300., HEADER_H + 6., 300., 122.);
        let panel_delete_r = Rect::new(panel.x + 8., panel.y + 52., panel.w - 16., 34.);
        let dialog = Rect::new((w - 440.) / 2., (h - 176.) / 2., 440., 176.);
        let keep_btn = Rect::new(dialog.x + dialog.w - 24. - 100., dialog.y + dialog.h - 24. - 34., 100., 34.);
        let del_btn = Rect::new(keep_btn.x - 8. - 88., keep_btn.y, 88., 34.);
        let badge_r = Rect::new(w - 20. - 168., content_top + 12., 168., 32.);
        let retry_r = if matches!(state, ChatUiState::Error(_)) {
            Rect::new(w / 2.0 - 60., content_top + viewport_h / 2.0 + 34., 120., 36.)
        } else if err_band {
            Rect::new(w - 20. - 92., list_top + 4., 92., 32.)
        } else {
            Rect::new(0., 0., 0., 0.)
        };

        let mut hits: Vec<(Rect, Hit)> = vec![
            (save_r, Hit::Act(Action::ToggleSave)),
            (min_r, Hit::Act(Action::Minimize)),
            (close_r, Hit::Act(Action::Close)),
        ];
        if menu_r.w > 0. {
            hits.push((menu_r, Hit::Act(Action::ToggleMenu)));
        }
        if self.menu_open {
            hits.push((panel, Hit::Noop));
            if vm.stored_messages > 0 {
                hits.push((panel_delete_r, Hit::Act(Action::DeleteStored)));
            }
        }
        let modal = vm.show_delete_confirm;
        if modal {
            hits = vec![
                (del_btn, Hit::Act(Action::ConfirmDelete(true))),
                (keep_btn, Hit::Act(Action::ConfirmDelete(false))),
            ];
        }
        if self.scroll.show_new_badge() {
            hits.push((badge_r, Hit::Act(Action::JumpToBottom)));
        }
        if (matches!(state, ChatUiState::Error(_)) || err_band) && retry_r.w > 0.0 {
            hits.push((retry_r, Hit::Act(Action::Retry)));
        }

        // Composer hit rects + reply lane.
        let reply_lane = vm.can_reply && self.composer.reply.is_some();
        let input_r = if reply_lane {
            Rect::new(20., composer_top + 34., w - 20. - 20. - 92. - 8., 34.)
        } else {
            Rect::new(20., composer_top + 16., w - 20. - 20. - 92. - 8., 44.)
        };
        let send_r = Rect::new(
            w - 20. - 92.,
            if reply_lane { composer_top + 34. } else { composer_top + 16. },
            92.,
            if reply_lane { 34. } else { 44. },
        );
        let cancel_quote_r = Rect::new(w - 20. - 64., composer_top + 8., 60., 20.);
        if vm.can_reply {
            hits.push((input_r, Hit::FocusComposer));
            if reply_lane {
                hits.push((cancel_quote_r, Hit::Act(Action::CancelReply)));
            }
            if !self.composer.draft.trim().is_empty() {
                hits.push((send_r, Hit::SubmitComposer));
            }
        }

        // Media hits (ảnh/file vẫn bấm được cả khi khóa — chỉ xem/tải).
        if state == ChatUiState::Ready {
            for m in &msgs {
                let by = content_top + m.y - scroll;
                if by + m.h < content_top || by > content_top + viewport_h {
                    continue;
                }
                let br = Rect::new(m.x, by, m.w, m.h);
                match &m.media {
                    Some(MediaKind::Image) => {
                        hits.push((br, Hit::Act(Action::OpenImage(m.index))));
                        let disabled = matches!(
                            vm.media_downloads.get(&m.index),
                            Some(ChatMediaDownloadState::Disabled(_))
                        );
                        if !disabled {
                            let chip = Rect::new(m.x + m.w - 68., by + m.h - 24., 60., 18.);
                            hits.push((chip, Hit::Act(Action::Download(m.index))));
                        }
                    }
                    Some(MediaKind::File) => {
                        let disabled = matches!(
                            vm.media_downloads.get(&m.index),
                            Some(ChatMediaDownloadState::Disabled(_))
                        );
                        if !disabled {
                            let chip = Rect::new(m.x + m.w - 68., by + m.h - 24., 60., 18.);
                            hits.push((chip, Hit::Act(Action::Download(m.index))));
                            hits.push((br, Hit::Act(Action::Download(m.index))));
                        }
                    }
                    _ => {}
                }
            }
            // Hover actions react/reply (chỉ khi can_reply — nhóm khóa vẫn xem/tải).
            if vm.can_reply {
                for m in &msgs {
                    if self.msg_hover.hovered != Some(m.index)
                        && self.msg_hover.picker_for != Some(m.index)
                        && self.focus != Some(Action::FocusReact(m.index))
                        && self.focus != Some(Action::ReplyTo(m.index))
                    {
                        continue;
                    }
                    let by = content_top + m.y - scroll;
                    if by + m.h < content_top || by > content_top + viewport_h {
                        continue;
                    }
                    let (ax, ay) = action_anchor(m, by, w);
                    let react_r = Rect::new(ax, ay, ACT_W, ACT_H);
                    let reply_r = Rect::new(ax + ACT_W + ACT_GAP, ay, ACT_W, ACT_H);
                    hits.push((react_r, Hit::OpenPicker(m.index)));
                    hits.push((reply_r, Hit::Act(Action::ReplyTo(m.index))));
                }
            }
            // Picker react: slot rời nhau, đặt trên action row, kẹp trong cửa sổ.
            if let Some(pi) = self.msg_hover.picker_for {
                if let Some(m) = msgs.iter().find(|m| m.index == pi) {
                    let by = content_top + m.y - scroll;
                    let (ax, ay) = action_anchor(m, by, w);
                    for s in picker_slots(ax, ay, w, REACT_ICONS.len()) {
                        let r = Rect::new(s.x, s.y, s.w, s.h);
                        hits.push((r, Hit::PickIcon { index: pi, icon: s.icon_index }));
                    }
                }
            }
            // Nút "Gửi lại" trên tin Failed.
            for o in &outs {
                if o.failed.is_some() {
                    let by = content_top + o.y - scroll;
                    let rr = Rect::new(o.x + o.w - 80., by + o.h - 26., 72., 20.);
                    hits.push((rr, Hit::Act(Action::RetrySend(o.cli.clone()))));
                }
            }
        }

        let hit_now = hits.iter().rev().find(|(r, _)| inside(*r, pointer));
        self.hover = hit_now.and_then(|(_, h)| match h {
            Hit::Act(a) => Some(a.clone()),
            _ => None,
        });
        self.hover_submit = hit_now.is_some_and(|(_, h)| matches!(h, Hit::SubmitComposer));

        // Tab/Shift+Tab moves keyboard focus across every chat control in
        // visual order; Enter/Space activates the focused control.
        let mut focusables: Vec<Action> = Vec::new();
        if modal {
            focusables.push(Action::ConfirmDelete(true));
            focusables.push(Action::ConfirmDelete(false));
        } else {
            if menu_r.w > 0. {
                focusables.push(Action::ToggleMenu);
            }
            focusables.extend([
                Action::ToggleSave,
                Action::Minimize,
                Action::Close,
            ]);
            if self.menu_open && vm.stored_messages > 0 {
                focusables.push(Action::DeleteStored);
            }
            if self.scroll.show_new_badge() {
                focusables.push(Action::JumpToBottom);
            }
            if (matches!(state, ChatUiState::Error(_)) || err_band) && retry_r.w > 0.0 {
                focusables.push(Action::Retry);
            }
            if vm.can_reply {
                focusables.push(Action::FocusComposer);
            }
            if vm.can_reply && reply_lane {
                focusables.push(Action::CancelReply);
            }
            if vm.can_reply {
                focusables.push(Action::FocusSend);
            }
            if state == ChatUiState::Ready {
                for m in &msgs {
                    let by = content_top + m.y - scroll;
                    if by + m.h < content_top || by > content_top + viewport_h {
                        continue;
                    }
                    let disabled = matches!(
                        vm.media_downloads.get(&m.index),
                        Some(ChatMediaDownloadState::Disabled(_))
                    );
                    if !disabled && matches!(m.media, Some(MediaKind::Image) | Some(MediaKind::File)) {
                        focusables.push(Action::Download(m.index));
                    }
                    if vm.can_reply {
                        focusables.push(Action::FocusReact(m.index));
                        focusables.push(Action::ReplyTo(m.index));
                    }
                }
                for o in &outs {
                    if o.failed.is_some() {
                        focusables.push(Action::RetrySend(o.cli.clone()));
                    }
                }
            }
        }
        if keys.contains(&Key::Tab) && !focusables.is_empty() {
            let dir: isize = if shift { -1 } else { 1 };
            let n = focusables.len() as isize;
            let next = match self
                .focus
                .as_ref()
                .and_then(|f| focusables.iter().position(|a| a == f))
            {
                Some(i) => (i as isize + dir).rem_euclid(n) as usize,
                None => {
                    if dir > 0 {
                        0
                    } else {
                        (n - 1) as usize
                    }
                }
            };
            self.focus = Some(focusables[next].clone());
            self.composer_focused = focusables[next] == Action::FocusComposer;
        }
        if (keys.contains(&Key::Enter) || keys.contains(&Key::Space))
            && !keys.contains(&Key::Tab)
            && !self.composer_focused
        {
            if let Some(a) = self.focus.clone() {
                if focusables.contains(&a) {
                    self.trigger_action(a, vm);
                }
            }
        }

        if pressed {
            self.press = hits
                .iter()
                .rev()
                .find(|(r, _)| inside(*r, pointer))
                .map(|(_, h)| h.clone());
            if self.press.is_none() && !inside(input_r, pointer) {
                self.composer_focused = false;
            }
        }
        if released {
            if let Some(start) = self.press.take() {
                if let Some((_, hit)) = hits
                    .iter()
                    .rev()
                    .find(|(r, h)| *h == start && inside(*r, pointer))
                {
                    let mut keep_focus = false;
                    match hit.clone() {
                        Hit::FocusComposer => {
                            self.composer_focused = true;
                            keep_focus = true;
                        }
                        Hit::Act(a) => {
                            let loading_dl = matches!(
                                &a,
                                Action::Download(i)
                                    if matches!(
                                        vm.media_downloads.get(i),
                                        Some(ChatMediaDownloadState::Loading)
                                    )
                            );
                            if !loading_dl {
                                self.trigger_action(a, vm);
                            }
                        }
                        Hit::OpenPicker(i) => {
                            self.msg_hover.open_picker(i);
                        }
                        Hit::PickIcon { index, icon } => {
                            if self.msg_hover.picker_for == Some(index) {
                                if let Some((idx, name)) = self.msg_hover.choose_react(icon) {
                                    self.actions.push(Action::React { index: idx, icon: name.to_string() });
                                }
                            }
                        }
                        Hit::SubmitComposer => {
                            self.try_submit(vm);
                            keep_focus = true;
                        }
                        Hit::Noop => {
                            if self.menu_open && !vm.show_delete_confirm && !inside(panel, pointer) && !inside(menu_r, pointer) {
                                self.menu_open = false;
                            }
                        }
                    }
                    // Clicking anywhere outside the editor (or Esc above) blurs it.
                    if !keep_focus {
                        self.composer_focused = false;
                    }
                }
            }
        }
        // Cuộn lên gần đầu → xin thêm 100 tin (một lần mỗi lần chạm ngưỡng).
        if state == ChatUiState::Ready
            && self.scroll.wants_load_more(vm.exhausted, vm.loading_more)
        {
            if !self.load_more_latched {
                self.load_more_latched = true;
                self.actions.push(Action::LoadMore);
            }
        } else if !vm.loading_more {
            self.load_more_latched = false;
        }

        let focus = self.focus.clone();
        let hover = self.hover.clone();
        let hover_submit = self.hover_submit;
        let msg_hovered = self.msg_hover.hovered;
        let picker_for = self.msg_hover.picker_for;
        let reply_lane_on = reply_lane;
        let composer_draft = self.composer.draft.clone();
        let composer_reply = self.composer.reply.clone();
        let outgoing = self.composer.outgoing.clone();

        ui.canvas(w as i32, h as i32).track_pointer().paint(|p| {
            // Nền cửa sổ.
            p.rect(Rect::new(0., 0., w, h), Color::hex(BG));

            // ----- Header -----
            let av = Rect::new(20., 14., 36., 36.);
            let initials: String = vm
                .title
                .split_whitespace()
                .filter_map(|t| t.chars().next())
                .take(2)
                .collect::<String>()
                .to_uppercase();
            p.rounded(av, 18., Color::hex(0x7c5cff));
            let iw = p.measure(Font::ui(12.).bold(), &initials);
            text(p, (av.x + (av.w - iw) / 2., av.y + 10.), 12., true, &initials, TEXT);
            let conn_reserve = 52. + if vm.can_reply { 0. } else { 20. };
            let name_max = (name_limit - 66. - 12. - conn_reserve).max(60.0);
            clipped_bold(p, (66., 20.), 16., &vm.title, name_max, TEXT);
            let name_w = p.measure(Font::ui(16.).bold(), &vm.title).min(name_max);
            let mut dot_x = 66. + name_w + 12.;
            if !vm.can_reply {
                let lx = dot_x;
                p.circle((lx + 6., 29.), 5., 1.5, Color::hex(WARN_TEXT));
                p.line((lx + 2.6, 33.4), (lx + 9.4, 26.6), 1.5, Color::hex(WARN_TEXT));
                dot_x += 20.;
            }
            let (dot_c, conn_label, conn_col) = if link.is_connected() {
                (GREEN, link.header_label(), GREEN)
            } else {
                (AMBER, link.header_label(), AMBER)
            };
            p.circle((dot_x + 4., 29.), 4., 8., Color::hex(dot_c));
            text(p, (dot_x + 14., 21.), 12., false, conn_label, conn_col);

            let save_hover = hover == Some(Action::ToggleSave);
            let save_down = down && save_hover;
            let save_focus = focus == Some(Action::ToggleSave);
            let save_fill = if save_down {
                0x28685d
            } else if save_hover {
                0x214b44
            } else if self.save_local {
                0x1d3631
            } else {
                0x232327
            };
            let save_border = if self.save_local {
                Color::hex(TEAL).alpha(0.55)
            } else {
                Color::hex(0xffffff).alpha(0.10)
            };
            bordered(p, save_r, 8., save_fill, if save_focus { Color::hex(TEAL) } else { save_border });
            let save_label = if self.save_local { "Lưu local: BẬT" } else { "Lưu local: TẮT" };
            let sw = p.measure(Font::ui(12.), save_label);
            text(
                p,
                (save_r.x + (save_r.w - sw) / 2., save_r.y + 9.),
                12.,
                false,
                save_label,
                if self.save_local { TEAL_TEXT } else { MUTED },
            );
            let min_hover = hover == Some(Action::Minimize);
            let min_down = down && min_hover;
            let min_fill = if min_down {
                0x214b44
            } else if min_hover {
                0x2c2c31
            } else {
                0x232327
            };
            bordered(
                p,
                min_r,
                8.,
                min_fill,
                if focus == Some(Action::Minimize) { Color::hex(TEAL) } else { Color::hex(0xffffff).alpha(0.10) },
            );
            let min_icon_color = if min_hover || min_down || focus == Some(Action::Minimize) { TEAL_TEXT } else { TEXT };
            draw_minimize_toast_icon(p, min_r.x + 8., min_r.y + 8., 16., Color::hex(min_icon_color));
            text(p, (min_r.x + 26., min_r.y + 9.), 12., false, "Thu về toast", TEXT);
            let close_hover = hover == Some(Action::Close);
            let close_down = down && close_hover;
            let close_fill = if close_down {
                0x5a2222
            } else if close_hover {
                0x3a1d1d
            } else {
                0x232327
            };
            bordered(
                p,
                close_r,
                8.,
                close_fill,
                if focus == Some(Action::Close) { Color::hex(ERR_TEXT) } else { Color::hex(0xffffff).alpha(0.10) },
            );
            let close_label = "✕ Tắt";
            let cw = p.measure(Font::ui(12.), close_label);
            text(
                p,
                (close_r.x + (close_r.w - cw) / 2., close_r.y + 9.),
                12.,
                false,
                close_label,
                if close_hover { ERR_TEXT } else { TEXT },
            );
            if menu_r.w > 0. {
                let mh = hover == Some(Action::ToggleMenu);
                let md = down && mh;
                let mf = focus == Some(Action::ToggleMenu);
                bordered(
                    p,
                    menu_r,
                    8.,
                    if md { 0x214b44 } else if mh { 0x2c2c31 } else { 0x232327 },
                    if mf { Color::hex(TEAL) } else { Color::hex(0xffffff).alpha(0.10) },
                );
                let ml = "⋮";
                let mw = p.measure(Font::ui(14.).bold(), ml);
                p.text(
                    Font::ui(14.).bold(),
                    (menu_r.x + (menu_r.w - mw) / 2., menu_r.y + 5.),
                    ml,
                    Color::hex(if mh || md || mf { TEAL_TEXT } else { TEXT }),
                );
            }
            p.rect(Rect::new(0., HEADER_H, w, 1.), Color::hex(0xffffff).alpha(0.07));

            // ----- Banner mất kết nối (vàng) — vẫn xem RAM, gửi lỗi giữ draft -----
            if banner {
                p.rect(Rect::new(0., HEADER_H, w, BANNER_H), Color::hex(WARN_BG));
                p.circle((26., HEADER_H + 18.), 5., 1.6, Color::hex(WARN_TEXT));
                p.line((26., HEADER_H + 15.), (26., HEADER_H + 19.), 1.6, Color::hex(WARN_TEXT));
                let banner_text = link.banner_text().unwrap_or(OFFLINE_BANNER);
                text(p, (40., HEADER_H + 10.), 12., false, banner_text, WARN_TEXT);
            }

            // ----- Band lỗi khi vẫn còn RAM -----
            if err_band {
                p.rect(Rect::new(0., list_top, w, band_h), Color::hex(ERR_BG));
                let msg = err_text.as_deref().unwrap_or("");
                clipped(p, (20., list_top + 12.), 12., msg, retry_r.x - 32., ERR_TEXT);
                let rh = hover == Some(Action::Retry);
                bordered(
                    p,
                    retry_r,
                    8.,
                    if down && rh { 0x28685d } else if rh { 0x214b44 } else { 0x232327 },
                    if focus == Some(Action::Retry) { Color::hex(TEAL) } else { Color::hex(ERR_TEXT).alpha(0.5) },
                );
                let rw = p.measure(Font::ui(12.), "Thử lại");
                text(p, (retry_r.x + (retry_r.w - rw) / 2., retry_r.y + 9.), 12., false, "Thử lại", TEXT);
            }

            // ----- Thân danh sách -----
            let clip_top = content_top;
            let clip_bottom = content_top + viewport_h;
            if vm.loading_with_messages() {
                // Chỉ báo nổi, không đổi chiều cao danh sách/không reflow.
                let label = "Đang tải lịch sử…";
                let lw = p.measure(Font::ui(11.5), label);
                let pill = Rect::new(w - 20. - lw - 22., content_top + 8., lw + 22., 24.);
                bordered(p, pill, 12., 0x232327, Color::hex(TEAL).alpha(0.55));
                text(p, (pill.x + 11., pill.y + 4.), 11.5, false, label, TEAL_TEXT);
            }
            match &state {
                ChatUiState::Loading => {
                    for i in 0..5 {
                        let y = content_top + 18. + i as f32 * 54.;
                        p.rounded(Rect::new(20., y, 30., 30.), 15., Color::hex(0x1f1f24));
                        let w1 = 220. + (i as f32 * 37.0) % 140.0;
                        p.rounded(Rect::new(62., y + 1., 96., 11.), 5., Color::hex(0x1f1f24));
                        p.rounded(Rect::new(62., y + 18., w1, 12.), 5., Color::hex(0x232328));
                    }
                }
                ChatUiState::Empty => {
                    let cy = content_top + viewport_h / 2.0 - 12.;
                    let ew = p.measure(Font::ui(14.), EMPTY_TEXT);
                    text(p, ((w - ew) / 2., cy), 14., false, EMPTY_TEXT, MUTED);
                }
                ChatUiState::Error(e) => {
                    let cy = content_top + viewport_h / 2.0 - 44.;
                    let ew = p.measure(Font::ui(14.), e);
                    clipped(p, ((w - ew.min(w - 40.)) / 2., cy), 14., e, w - 40., ERR_TEXT);
                    let rh = hover == Some(Action::Retry);
                    bordered(
                        p,
                        retry_r,
                        10.,
                        if down && rh { 0x28685d } else if rh { 0x214b44 } else { 0x232327 },
                        if focus == Some(Action::Retry) { Color::hex(TEAL) } else { Color::hex(ERR_TEXT).alpha(0.5) },
                    );
                    let rw = p.measure(Font::ui(13.), "Thử lại");
                    text(p, (retry_r.x + (retry_r.w - rw) / 2., retry_r.y + 10.), 13., false, "Thử lại", TEXT);
                }
                ChatUiState::Ready => {
                    // Phân cách ngày.
                    for d in &days {
                        let y = content_top + d.y - scroll + 8.;
                        if y < clip_top || y + 20. > clip_bottom {
                            continue;
                        }
                        let label = format!("— {} —", d.label);
                        let lw = p.measure(Font::ui(11.5), &label);
                        text(p, ((w - lw) / 2., y), 11.5, false, &label, MUTED);
                    }
                    // Bong bóng tin.
                    for m in &msgs {
                        // Cắt nội dung vào đúng viewport danh sách (painter không có
                        // scissor): bong bóng bị cuộn mép trên/dưới chỉ vẽ phần nhìn
                        // thấy, góc bị cắt làm phẳng — không đè header/composer.
                        let by = content_top + m.y - scroll;
                        let vis_top = by.max(clip_top);
                        let vis_bottom = (by + m.h).min(clip_bottom);
                        if vis_bottom - vis_top < 2.0 {
                            continue;
                        }
                        let r_top = if by < clip_top { 0.0 } else { 12.0 };
                        let r_bot = if by + m.h > clip_bottom { 0.0 } else { 12.0 };
                        p.rounded(
                            Rect::new(m.x, vis_top, m.w, vis_bottom - vis_top),
                            cpui::Corners {
                                top_left: r_top,
                                top_right: r_top,
                                bottom_right: r_bot,
                                bottom_left: r_bot,
                            },
                            Color::hex(if m.mine { BUBBLE_MINE } else { BUBBLE_OTHER }),
                        );
                        let mut body_y = by + 8.;
                        let label_h = if m.first && !m.sender.is_empty() { 16.0 } else { 0.0 };
                        if label_h > 0.0 {
                            let lc = if m.mine { TEAL_TEXT } else { MUTED };
                            if by + 7. >= clip_top && by + 7. + 16. <= clip_bottom {
                                p.text(
                                    Font::ui(11.).bold(),
                                    (m.x + 12., by + 7.),
                                    &m.sender,
                                    Color::hex(lc),
                                );
                            }
                            body_y += label_h;
                        }
                        if let Some(q) = &m.quote {
                            if body_y >= clip_top && body_y + 20. <= clip_bottom {
                                p.rounded(Rect::new(m.x + 8., body_y, m.w - 16., 20.), 5., Color::hex(0x000000).alpha(0.30));
                                p.rect(Rect::new(m.x + 11., body_y + 3., 2.5, 14.), Color::hex(TEAL));
                                clipped(p, (m.x + 18., body_y + 3.), 11., q, m.w - 32., TEAL_TEXT);
                            }
                            body_y += 24.0;
                        }
                        let col = match &m.media {
                            Some(MediaKind::Missing(_)) => MUTED,
                            _ if m.link => TEAL_TEXT,
                            _ => TEXT,
                        };
                        for (li, line) in m.lines.iter().enumerate() {
                            let ty = body_y + li as f32 * 19.;
                            if ty >= clip_top && ty + 16. <= clip_bottom + 1.0 {
                                text(p, (m.x + 12., ty), 13.5, false, line, col);
                            }
                        }
                        // Chip tải (ảnh + file) góc dưới-phải bong bóng.
                        if matches!(m.media, Some(MediaKind::Image) | Some(MediaKind::File) | Some(MediaKind::Missing(_))) {
                            let chip = Rect::new(m.x + m.w - 68., by + m.h - 24., 60., 18.);
                            if chip.y >= clip_top && chip.y + chip.h <= clip_bottom {
                                let chip_action = Action::Download(m.index);
                                let chip_hover = hover.as_ref() == Some(&chip_action);
                                let chip_down = down && chip_hover;
                                let chip_focus = focus.as_ref() == Some(&chip_action);
                                let chip_state = vm.media_downloads.get(&m.index);
                                let missing = matches!(m.media, Some(MediaKind::Missing(_)));
                                let disabled = missing || matches!(chip_state, Some(ChatMediaDownloadState::Disabled(_)));
                                let loading = matches!(chip_state, Some(ChatMediaDownloadState::Loading));
                                let failed = matches!(chip_state, Some(ChatMediaDownloadState::Failed(_)));
                                let fill = if disabled { SURFACE_DISABLED } else if chip_down { SURFACE_PRESS_STRONG } else if chip_hover { SURFACE_PRESS } else { CHIP_IDLE };
                                let border = if chip_focus { Color::hex(TEAL) } else if failed { Color::hex(ERR_TEXT) } else { Color::hex(TEAL).alpha(0.55) };
                                if chip_focus {
                                    p.rounded(chip, 6., Color::hex(TEAL));
                                    let inner = Rect::new(chip.x + 1.5, chip.y + 1.5, chip.w - 3., chip.h - 3.);
                                    bordered(p, inner, 4.5, fill, border);
                                } else {
                                    bordered(p, chip, 6., fill, border);
                                }
                                if loading {
                                    text(p, (chip.x + 6., chip.y + 2.), 11., false, "Đang tải…", TEXT);
                                } else if failed {
                                    text(p, (chip.x + 6., chip.y + 2.), 11., false, "Thử lại", ERR_TEXT);
                                } else if disabled {
                                    text(p, (chip.x + 6., chip.y + 2.), 11., false, "Thiếu link", TEXT_DISABLED);
                                } else {
                                    draw_download_icon(p, chip.x + 5., chip.y + 3., 12., Color::hex(TEAL_TEXT));
                                    text(p, (chip.x + 20., chip.y + 2.), 11., false, "Tải", TEAL_TEXT);
                                }
                            }
                        }
                    }
                    // Tin gửi đi Sending/Failed + nút Gửi lại.
                    for o in &outgoing {
                        let oy = o_display_y(&outs, &o.cli_msg_id, content_top, scroll);
                        let Some(og) = outs.iter().find(|g| g.cli == o.cli_msg_id) else { continue };
                        let vis_top = oy.max(clip_top);
                        let vis_bottom = (oy + og.h).min(clip_bottom);
                        if vis_bottom - vis_top < 2.0 {
                            continue;
                        }
                        let failed = matches!(o.state, crate::chatwindow::SendState::Failed(_));
                        let r_top = if oy < clip_top { 0.0 } else { 12.0 };
                        let r_bot = if oy + og.h > clip_bottom { 0.0 } else { 12.0 };
                        let corners = cpui::Corners {
                            top_left: r_top,
                            top_right: r_top,
                            bottom_right: r_bot,
                            bottom_left: r_bot,
                        };
                        if failed {
                            if oy >= clip_top && oy + og.h <= clip_bottom {
                                bordered(p, Rect::new(og.x, oy, og.w, og.h), 12., BUBBLE_MINE, Color::hex(ERR_TEXT).alpha(0.85));
                            } else {
                                p.rounded(Rect::new(og.x, vis_top, og.w, vis_bottom - vis_top), corners, Color::hex(BUBBLE_MINE));
                            }
                        } else {
                            p.rounded(Rect::new(og.x, vis_top, og.w, vis_bottom - vis_top), corners, Color::hex(BUBBLE_MINE));
                        }
                        for (li, line) in og.lines.iter().enumerate() {
                            let ty = oy + 7. + li as f32 * 19.;
                            if ty >= clip_top && ty + 16. <= clip_bottom + 1.0 {
                                text(p, (og.x + 12., ty), 13.5, false, line, TEXT);
                            }
                        }
                        let sy = oy + 7. + og.lines.len() as f32 * 19. + 2.;
                        if sy < clip_top || sy + 16. > clip_bottom {
                            continue;
                        }
                        match &o.state {
                            crate::chatwindow::SendState::Sending => {
                                text(p, (og.x + 12., sy), 11., false, SENDING_LABEL, AMBER);
                            }
                            crate::chatwindow::SendState::Failed(reason) => {
                                let line = format!("Gửi lỗi: {reason} — giữ draft");
                                clipped(p, (og.x + 12., sy), 11., &line, og.w - 24., ERR_TEXT);
                                let rr = Rect::new(og.x + og.w - 80., oy + og.h - 26., 72., 20.);
                                let retry_action = Action::RetrySend(o.cli_msg_id.clone());
                                let retry_hover = hover.as_ref() == Some(&retry_action);
                                bordered(p, rr, 6., if down && retry_hover { SURFACE_PRESS_STRONG } else if retry_hover { SURFACE_HOVER } else { DANGER_HOVER }, if focus.as_ref() == Some(&retry_action) { Color::hex(TEAL) } else { Color::hex(ERR_TEXT).alpha(0.75) });
                                let lw = p.measure(Font::ui(11.), RETRY_SEND_LABEL);
                                text(p, (rr.x + (rr.w - lw) / 2., rr.y + 2.), 11., false, RETRY_SEND_LABEL, TEXT);
                            }
                            crate::chatwindow::SendState::Sent => {}
                        }
                    }
                    if vm.loading_more {
                        let label = "Đang tải thêm…";
                        let lw = p.measure(Font::ui(11.5), label);
                        text(p, ((w - lw) / 2., clip_top - 26. + scroll.min(26.)), 11.5, false, label, MUTED);
                    }
                    // Hover action row: react (mở picker) + reply-quote.
                    if vm.can_reply {
                        for m in &msgs {
                            let is_active = msg_hovered == Some(m.index)
                                || picker_for == Some(m.index)
                                || focus == Some(Action::FocusReact(m.index))
                                || focus == Some(Action::ReplyTo(m.index));
                            if !is_active {
                                continue;
                            }
                            let by = content_top + m.y - scroll;
                            let (ax, ay) = action_anchor(m, by, w);
                            if ay < clip_top || ay + ACT_H > clip_bottom {
                                continue;
                            }
                            p.rounded(
                                Rect::new(ax - 3., ay - 3., ACT_W * 2. + ACT_GAP + 6., ACT_H + 6.),
                                9.,
                                Color::hex(0x2c2c31),
                            );
                            let react_r = Rect::new(ax, ay, ACT_W, ACT_H);
                            let react_hover = inside(react_r, pointer);
                            let react_down = down && self.press == Some(Hit::OpenPicker(m.index));
                            let react_focus = focus == Some(Action::FocusReact(m.index));
                            p.rounded(react_r, 6., Color::hex(if react_down { SURFACE_PRESS_STRONG } else if react_hover { SURFACE_HOVER } else { SURFACE_PRESS }));
                            if react_focus {
                                p.rounded(react_r, 6., Color::hex(TEAL));
                                p.rounded(Rect::new(ax + 2., ay + 2., ACT_W - 4., ACT_H - 4.), 4., Color::hex(SURFACE_PRESS));
                            }
                            text(p, (ax + 6., ay + 3.), 13., false, "❤", TEAL_TEXT);
                            let rx = ax + ACT_W + ACT_GAP;
                            let reply_r = Rect::new(rx, ay, ACT_W, ACT_H);
                            let reply_hover = inside(reply_r, pointer);
                            let reply_down = down && self.press == Some(Hit::Act(Action::ReplyTo(m.index)));
                            let reply_focus = focus == Some(Action::ReplyTo(m.index));
                            p.rounded(reply_r, 6., Color::hex(if reply_down { SURFACE_PRESS_STRONG } else if reply_hover { SURFACE_HOVER } else { SURFACE_BTN }));
                            if reply_focus {
                                p.rounded(reply_r, 6., Color::hex(TEAL));
                                p.rounded(Rect::new(rx + 2., ay + 2., ACT_W - 4., ACT_H - 4.), 4., Color::hex(if reply_hover { SURFACE_HOVER } else { SURFACE_BTN }));
                            }
                            text(p, (rx + 6., ay + 3.), 13., false, "↶", if reply_hover || reply_focus { TEAL_TEXT } else { TEXT });
                        }
                    }
                    // Picker react ngang — không chồng lên nhau / action row.
                    if let Some(pi) = picker_for {
                        if let Some(m) = msgs.iter().find(|m| m.index == pi) {
                            let by = content_top + m.y - scroll;
                            let (ax, ay) = action_anchor(m, by, w);
                            let slots = picker_slots(ax, ay, w, REACT_ICONS.len());
                            // Không vẽ picker tràn lên header / xuống composer.
                            if !slots.is_empty()
                                && slots[0].y - 4. >= clip_top
                                && slots[0].y + PICKER_ITEM + 4. <= clip_bottom
                            {
                                let total = slots.len() as f32 * PICKER_ITEM + (slots.len() - 1) as f32 * PICKER_GAP;
                                let pr = Rect::new(slots[0].x - 4., slots[0].y - 4., total + 8., PICKER_ITEM + 8.);
                                bordered(p, pr, 10., 0x232327, Color::hex(0xffffff).alpha(0.12));
                                for s in &slots {
                                    let r = Rect::new(s.x, s.y, s.w, s.h);
                                    if inside(r, pointer) {
                                        let down_here = self.press == Some(Hit::PickIcon { index: pi, icon: s.icon_index });
                                        p.rounded(r, 8., Color::hex(if down && down_here { SURFACE_PRESS_STRONG } else { SURFACE_PRESS }));
                                    }
                                    let g = REACT_ICONS[s.icon_index].0;
                                    let gw = p.measure(Font::ui(16.), g);
                                    text(p, (s.x + (s.w - gw) / 2., s.y + 6.), 16., false, g, TEXT);
                                }
                            }
                        }
                    }
                }
            }
            p.rect(Rect::new(0., clip_top - 1., w, 1.), Color::hex(BG));

            // ----- Badge "tin mới ↓" -----
            if self.scroll.show_new_badge() {
                let bh = hover == Some(Action::JumpToBottom);
                let fill = if down && bh { 0x28685d } else if bh { 0x214b44 } else { 0x1d3631 };
                bordered(
                    p,
                    badge_r,
                    16.,
                    fill,
                    if focus == Some(Action::JumpToBottom) { Color::hex(TEAL) } else { Color::hex(TEAL).alpha(0.55) },
                );
                let label = self.scroll.badge_label();
                let bw = p.measure(Font::ui(12.).bold(), &label);
                p.text(Font::ui(12.).bold(), (badge_r.x + (badge_r.w - bw) / 2., badge_r.y + 9.), label, Color::hex(TEAL_TEXT));
            }

            // Scrollbar mảnh bên phải.
            let max_off = self.scroll.max_offset();
            if max_off > 0.0 && state == ChatUiState::Ready {
                let track_h = viewport_h - 16.;
                let thumb_h = (track_h * (viewport_h / self.scroll.content_h)).clamp(28.0, track_h);
                let t = (self.scroll.offset / max_off).clamp(0.0, 1.0);
                let ty = clip_top + 8. + (track_h - thumb_h) * t;
                p.rounded(Rect::new(w - 8., ty, 4., thumb_h), 2., Color::hex(0xffffff).alpha(0.16));
            }

            // ----- Composer thật (B2) / dòng lý do khóa -----
            p.rect(Rect::new(0., composer_top, w, 1.), Color::hex(0xffffff).alpha(0.07));
            if vm.can_reply && reply_lane_on {
                if let Some(rep) = &composer_reply {
                    p.rounded(Rect::new(20., composer_top + 6., w - 40., 24.), 6., Color::hex(0x1d3631));
                    p.rect(Rect::new(24., composer_top + 10., 2.5, 16.), Color::hex(TEAL));
                    let line = format!("{QUOTE_LANE_PREFIX} {}: {}", rep.sender, rep.excerpt);
                    clipped(p, (32., composer_top + 10.), 11.5, &line, w - 40. - 84., TEAL_TEXT);
                    let cancel_hover = hover == Some(Action::CancelReply);
                    bordered(p, cancel_quote_r, 6., if down && cancel_hover { SURFACE_PRESS_STRONG } else if cancel_hover { SURFACE_HOVER } else { SURFACE_BTN }, if focus == Some(Action::CancelReply) { Color::hex(TEAL) } else { Color::hex(0xffffff).alpha(0.12) });
                    text(p, (cancel_quote_r.x + 8., cancel_quote_r.y + 3.), 11., false, QUOTE_CANCEL_LABEL, TEXT);
                }
            }
            if vm.can_reply {
                if self.composer_focused {
                    // Focus-visible: viền teal 2px bao ngoài ô nhập (≥3:1 trên nền).
                    p.rounded(input_r, 12., Color::hex(TEAL));
                    p.rounded(
                        Rect::new(input_r.x + 2., input_r.y + 2., input_r.w - 4., input_r.h - 4.),
                        10.,
                        Color::hex(SURFACE),
                    );
                } else {
                    bordered(p, input_r, 12., SURFACE, Color::hex(0xffffff).alpha(0.09));
                }
                let shown: String = if composer_draft.is_empty() {
                    COMPOSER_PLACEHOLDER.to_string()
                } else {
                    composer_draft.replace('\n', " ↵ ")
                };
                let max_w = (input_r.w - 28.).max(60.0);
                let font_c = Font::ui(13.);
                let mut txt = shown.clone();
                if p.measure(font_c, &txt) > max_w {
                    while !txt.is_empty() && p.measure(font_c, &format!("…{txt}")) > max_w {
                        txt.remove(0);
                    }
                    txt = format!("…{txt}");
                }
                text(
                    p,
                    (input_r.x + 14., input_r.y + (input_r.h - 18.) / 2.),
                    13.,
                    false,
                    &txt,
                    if composer_draft.is_empty() { MUTED } else { TEXT },
                );
                let active = !composer_draft.trim().is_empty();
                let send_hover = hover_submit;
                let send_down = down && send_hover;
                bordered(
                    p,
                    send_r,
                    12.,
                    if !active { SURFACE_DISABLED } else if send_down { SURFACE_PRESS_STRONG } else if send_hover { SURFACE_HOVER } else { TEAL },
                    if focus == Some(Action::FocusSend) { Color::hex(TEAL) } else { Color::hex(0xffffff).alpha(if active { 0.0 } else { 0.06 }) },
                );
                let lw = p.measure(Font::ui(13.).bold(), "Gửi");
                p.text(
                    Font::ui(13.).bold(),
                    (send_r.x + (send_r.w - lw) / 2., send_r.y + (send_r.h - 20.) / 2.),
                    "Gửi",
                    Color::hex(if active && (send_hover || send_down) { TEXT } else if active { BG } else { TEXT_DISABLED }),
                );
            } else {
                let lw = p.measure(Font::ui(12.), LOCK_REASON);
                text(p, ((w - lw) / 2., composer_top + 26.), 12., false, LOCK_REASON, WARN_TEXT);
            }

            // ----- Chặng C: tooltip Lưu local (lưu văn bản trần trên máy này) -----
            if hover == Some(Action::ToggleSave) && !modal && !self.menu_open {
                let tip = SAVE_LOCAL_TOOLTIP;
                let tw = p.measure(Font::ui(11.), tip) + 20.;
                let tx = (save_r.x + save_r.w / 2. - tw / 2.)
                    .clamp(8., (w - tw - 8.).max(8.));
                let tr = Rect::new(tx, HEADER_H + 8., tw, 26.);
                bordered(p, tr, 7., 0x232327, Color::hex(TEAL).alpha(0.45));
                text(p, (tr.x + 10., tr.y + 5.), 11., false, tip, TEXT);
            }

            // ----- Chặng C: menu cửa sổ — dung lượng/số tin đã lưu + Xóa dữ liệu -----
            if self.menu_open && !modal {
                bordered(p, panel, 10., 0x232327, Color::hex(0xffffff).alpha(0.14));
                let stats = StoredStats {
                    messages: vm.stored_messages,
                    bytes: vm.stored_bytes,
                };
                text(p, (panel.x + 14., panel.y + 11.), 12., false, &storage_summary(&stats), TEXT);
                text(
                    p,
                    (panel.x + 14., panel.y + 29.),
                    10.5,
                    false,
                    "Lưu dạng văn bản trên máy này · không cloud/telemetry",
                    MUTED,
                );
                p.rect(
                    Rect::new(panel.x + 8., panel.y + 46., panel.w - 16., 1.),
                    Color::hex(0xffffff).alpha(0.08),
                );
                let enabled = vm.stored_messages > 0;
                let dh = enabled && hover == Some(Action::DeleteStored);
                let df = enabled && focus == Some(Action::DeleteStored);
                bordered(
                    p,
                    panel_delete_r,
                    7.,
                    if !enabled { SURFACE_DISABLED }
                    else if down && dh { DANGER_PRESS }
                    else if dh { DANGER_HOVER }
                    else { 0x2a1d1d },
                    if df {
                        Color::hex(TEAL)
                    } else {
                        Color::hex(ERR_TEXT).alpha(if enabled { 0.6 } else { 0.18 })
                    },
                );
                text(
                    p,
                    (panel_delete_r.x + 12., panel_delete_r.y + 8.),
                    12.,
                    false,
                    DELETE_STORED_LABEL,
                    if enabled { ERR_TEXT } else { MUTED },
                );
            }

            // ----- Chặng C: hộp hỏi "Xóa luôn dữ liệu đã lưu? [Xóa] [Giữ lại]" -----
            if modal {
                p.rect(Rect::new(0., 0., w, h), Color::hex(0x000000).alpha(0.58));
                bordered(p, dialog, 14., 0x1d1d22, Color::hex(0xffffff).alpha(0.16));
                let tw = p.measure(Font::ui(15.).bold(), DELETE_CONFIRM_TEXT);
                p.text(
                    Font::ui(15.).bold(),
                    (dialog.x + (dialog.w - tw) / 2., dialog.y + 20.),
                    DELETE_CONFIRM_TEXT,
                    Color::hex(TEXT),
                );
                let stats = StoredStats {
                    messages: vm.stored_messages,
                    bytes: vm.stored_bytes,
                };
                let sub = format!("{} — thao tác không thể hoàn tác", storage_summary(&stats));
                clipped(p, (dialog.x + 20., dialog.y + 52.), 11.5, &sub, dialog.w - 40., MUTED);
                let del_h = hover == Some(Action::ConfirmDelete(true));
                let del_d = down && del_h;
                let del_f = focus == Some(Action::ConfirmDelete(true));
                bordered(
                    p,
                    del_btn,
                    8.,
                    if del_d { 0x7f2626 } else if del_h { 0x6a2222 } else { 0x4a1d1d },
                    if del_f { Color::hex(TEAL) } else { Color::hex(ERR_TEXT).alpha(0.85) },
                );
                let dw = p.measure(Font::ui(12.5).bold(), DELETE_LABEL);
                p.text(
                    Font::ui(12.5).bold(),
                    (del_btn.x + (del_btn.w - dw) / 2., del_btn.y + 9.),
                    DELETE_LABEL,
                    Color::hex(TEXT),
                );
                let keep_h = hover == Some(Action::ConfirmDelete(false));
                let keep_d = down && keep_h;
                let keep_f = focus == Some(Action::ConfirmDelete(false));
                bordered(
                    p,
                    keep_btn,
                    8.,
                    if keep_d { 0x28685d } else if keep_h { 0x214b44 } else { 0x232327 },
                    if keep_f { Color::hex(TEAL) } else { Color::hex(0xffffff).alpha(0.16) },
                );
                let kw = p.measure(Font::ui(12.5).bold(), KEEP_LABEL);
                p.text(
                    Font::ui(12.5).bold(),
                    (keep_btn.x + (keep_btn.w - kw) / 2., keep_btn.y + 9.),
                    KEEP_LABEL,
                    Color::hex(TEXT),
                );
            }
        });
        let _ = EXPAND_TOOLTIP;
    }
}

fn o_display_y(outs: &[OutGeom], cli: &str, content_top: f32, scroll: f32) -> f32 {
    outs.iter()
        .find(|g| g.cli == cli)
        .map(|g| content_top + g.y - scroll)
        .unwrap_or(-1000.0)
}

// ---------------------------------------------------------------------------
// Harness dùng chung: vẽ thẻ toast thu nhỏ có nút phóng (production painter).

/// Vẽ một thẻ toast (bố cục compact như card_ui) với nút phóng thật
/// `draw_expand_button` để render proof + test hover/pressed/faded.
/// Trả về hit rect của nút phóng (để host/test kiểm 22×22).
pub fn draw_toast_card_preview(
    p: &mut Painter<'_>,
    card: Rect,
    title: &str,
    count_text: &str,
    preview: &str,
    faded: bool,
    hover_expand: bool,
    press_expand: bool,
    focus_expand: bool,
) -> Rect {
    let radius = 12.0;
    bordered(p, card, radius, 0x1b1b1f, Color::hex(0xffffff).alpha(0.08));
    // Header: tên + "2 tin" + nút ghim + nút phóng + × (đúng thứ tự mockup).
    let close = Rect::new(
        card.x + card.w - 10. - EXPAND_CELL,
        card.y + 9.,
        EXPAND_CELL,
        EXPAND_CELL,
    );
    let expand = Rect::new(close.x - 3. - EXPAND_CELL, close.y, EXPAND_CELL, EXPAND_CELL);
    let pin = Rect::new(expand.x - 3. - EXPAND_CELL, expand.y, EXPAND_CELL, EXPAND_CELL);
    let title_max = pin.x - (card.x + 12.) - 72.;
    clipped_bold(
        p,
        (card.x + 12., card.y + 10.),
        13.,
        title,
        title_max.max(40.0),
        TEXT,
    );
    let cw = p.measure(Font::ui(11.5), count_text);
    text(
        p,
        (pin.x - 6. - cw, card.y + 12.),
        11.5,
        false,
        count_text,
        MUTED,
    );
    // Nút ghim (ghost 22×22, icon ghim đơn giản) — cùng cell 22 như thật.
    if !faded {
        p.rounded(pin, 6., Color::hex(0xffffff).alpha(0.06));
    }
    let pin_c = Color::hex(if faded { 0x9aa2ab } else { TEXT });
    p.line((pin.x + 11., pin.y + 6.5), (pin.x + 11., pin.y + 11.), 1.6, pin_c);
    p.rounded(Rect::new(pin.x + 8., pin.y + 11., 6., 4.), 1., pin_c);
    // Nút đóng ×.
    if !faded {
        p.rounded(close, 6., Color::hex(0xffffff).alpha(0.06));
    }
    p.line((close.x + 7.5, close.y + 7.5), (close.x + 14.5, close.y + 14.5), 1.6, pin_c);
    p.line((close.x + 14.5, close.y + 7.5), (close.x + 7.5, close.y + 14.5), 1.6, pin_c);
    // Nút phóng thật (production painter) — vị trí giữa ghim và × như mockup.
    draw_expand_button(p, expand, faded, hover_expand, press_expand, focus_expand);
    // Thân: avatar + preview.
    // ISSUE-1 (B2FIX): Painter::circle(center, radius, width) là nét viền
    // width đặt giữa trên đường tròn radius → bán kính ngoài = radius+width/2.
    // Trước đây radius=15, width=30 → bán kính ngoài 30 (đĩa 60px, kết thúc
    // card.x+60) đè chữ preview bắt đầu card.x+54. Nay đĩa 30px: radius 7.5,
    // width 15 → ngoài 15, kết thúc card.x+45, khe 9px tới preview.
    p.circle(
        (card.x + TOAST_AVATAR_CX, card.y + 60.),
        TOAST_AVATAR_RADIUS,
        TOAST_AVATAR_WIDTH,
        Color::hex(0x7c5cff),
    );
    let nn = "NN";
    let nw = p.measure(Font::ui(11.).bold(), nn);
    text(
        p,
        (card.x + TOAST_AVATAR_CX - nw / 2., card.y + 52.),
        11.,
        true,
        nn,
        TEXT,
    );
    clipped(
        p,
        (card.x + TOAST_PREVIEW_X, card.y + 51.),
        12.5,
        preview,
        card.w - 70.,
        if faded { MUTED } else { TEXT },
    );
    expand
}

#[cfg(test)]
mod tests {
    use super::*;
    use cpui::{App, Context, FontSet, FontSpec, Offscreen, Theme, Ui};

    struct CellFx {
        faded: bool,
        hover: bool,
        pressed: bool,
        focused: bool,
    }

    impl App for CellFx {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            let (faded, hover, pressed, focused) =
                (self.faded, self.hover, self.pressed, self.focused);
            ui.canvas(44, 44).paint(|p| {
                p.rect(Rect::new(0., 0., 44., 44.), Color::hex(BG));
                draw_expand_button(
                    p,
                    Rect::new(11., 11., EXPAND_CELL, EXPAND_CELL),
                    faded,
                    hover,
                    pressed,
                    focused,
                );
            });
        }
    }

    fn render_cell(faded: bool, hover: bool, pressed: bool, focused: bool) -> Vec<u32> {
        let mut fonts = FontSet::default();
        fonts.ui = vec![FontSpec::Name("Noto Sans".into())];
        let mut target = Offscreen::with_fonts(44., 44., 1., &fonts).unwrap();
        let mut theme = Theme::dark();
        theme.motion = 0.;
        let mut ctx = Context::new(theme);
        let mut fx = CellFx { faded, hover, pressed, focused };
        for _ in 0..3 {
            ctx.frame(&mut target, &mut fx);
        }
        target.snapshot().pixels.to_vec()
    }

    #[test]
    fn b1_expand_button_22x22_icon16_and_state_overlays() {
        assert_eq!(EXPAND_CELL, 22.0);
        assert_eq!(EXPAND_ICON, 16.0);
        assert_eq!(EXPAND_TOOLTIP, "Mở cửa sổ chat");
        let normal = render_cell(false, false, false, false);
        let hover = render_cell(false, true, false, false);
        let pressed = render_cell(false, false, true, false);
        let focused = render_cell(false, false, false, true);
        let faded = render_cell(true, false, false, false);
        assert_ne!(normal, hover, "hover overlay phải đổi pixel");
        assert_ne!(normal, pressed, "pressed overlay phải đổi pixel");
        assert_ne!(normal, focused, "focus ring phải đổi pixel");
        assert_ne!(normal, faded, "faded phải mờ hơn");
        let lum = |px: &[u32]| -> u64 {
            px.iter()
                .map(|c| {
                    ((c >> 16) & 255) as u64
                        + ((c >> 8) & 255) as u64
                        + (c & 255) as u64
                })
                .sum()
        };
        assert!(lum(&faded) < lum(&normal), "faded phải tối hơn normal");
        // Icon 16×16 căn giữa cell 22×22 tại (11,11): 4 góc cell vẫn là nền.
        // Snapshot pixels mang alpha 0xFFxxxxxx → mask RGB.
        for (x, y) in [(11, 11), (32, 11), (11, 32), (32, 32)] {
            assert_eq!(
                normal[y * 44 + x] & 0xFFFFFF,
                BG,
                "góc cell 22×22 không được vẽ icon"
            );
        }
        let mut icon_px = 0;
        for y in (11 + 3)..(11 + 3 + 16) {
            for x in (11 + 3)..(11 + 3 + 16) {
                if normal[y * 44 + x] & 0xFFFFFF != BG {
                    icon_px += 1;
                }
            }
        }
        assert!(icon_px > 10, "icon vector 16×16 phải được vẽ trong cell");
    }

    struct ToastFx;
    impl App for ToastFx {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            ui.canvas(660, 120).paint(|p| {
                p.rect(Rect::new(0., 0., 660., 120.), Color::hex(0x0b0d0f));
                draw_toast_card_preview(
                    p,
                    Rect::new(10., 8., 640., 104.),
                    "Nhà Nhung",
                    "2 tin",
                    "Nhung: chốt đơn sáng nay nhé",
                    false,
                    false,
                    false,
                    false,
                );
            });
        }
    }

    #[test]
    fn b2fix_toast_avatar_ends_before_preview_gap() {
        // Hình học thuần: nét giữa trên radius → ngoài = radius + width/2.
        assert_eq!(TOAST_AVATAR_RADIUS + TOAST_AVATAR_WIDTH / 2.0, TOAST_AVATAR_OUTER);
        assert!(TOAST_AVATAR_CX + TOAST_AVATAR_OUTER <= 45.0, "avatar kết thúc ≤ card.x+45");
        assert!(TOAST_PREVIEW_X - (TOAST_AVATAR_CX + TOAST_AVATAR_OUTER) >= 9.0, "khe ≥ 9px");
        // Bằng chứng pixel: render production painter 660×120.
        let mut fonts = FontSet::default();
        fonts.ui = vec![FontSpec::Name("Noto Sans".into())];
        let mut target = Offscreen::with_fonts(660., 120., 1., &fonts).unwrap();
        let mut theme = Theme::dark();
        theme.motion = 0.;
        let mut ctx = Context::new(theme);
        for _ in 0..3 {
            ctx.frame(&mut target, &mut ToastFx);
        }
        let s = target.snapshot();
        let px = &s.pixels;
        let (mut min_x, mut max_x) = (u32::MAX, 0u32);
        for y in 0..120u32 {
            for x in 0..660u32 {
                let c = px[(y * 660 + x) as usize] & 0xFFFFFF;
                let r = (c >> 16) & 255;
                let g = (c >> 8) & 255;
                let b = c & 255;
                if b > 200 && r > 70 && g < 150 && b > r + 60 {
                    min_x = min_x.min(x);
                    max_x = max_x.max(x);
                }
            }
        }
        assert!(min_x != u32::MAX, "phải có pixel tím avatar");
        // card.x = 10 → đĩa 30px từ card.x+15..card.x+45 = 25..55.
        assert!(min_x >= 25, "avatar bắt đầu {} < card.x+15", min_x);
        assert!(max_x <= 55, "avatar kết thúc x={} > card.x+45=55", max_x);
        // Khe card.x+46..card.x+54 (56..63) trong dải avatar/preview phải là nền thẻ.
        for y in 44u32..88 {
            for x in 56u32..64 {
                assert_eq!(
                    px[(y * 660 + x) as usize] & 0xFFFFFF,
                    0x1b1b1f,
                    "khe giữa avatar và preview bị vẽ đè tại ({x},{y})"
                );
            }
        }
    }

    struct FocusFx {
        vm: ChatVm,
        view: ChatWindowView,
    }
    impl App for FocusFx {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            self.view.ui(ui, &self.vm, 1_797_739_200_000);
        }
    }

    #[test]
    fn composer_click_focuses_and_accepts_text_and_shows_focus_ring() {
        use crate::chat_history::{ConversationHistory, HistoryStatus};
        let mut c = ConversationHistory::default();
        c.status = HistoryStatus::Loaded;
        c.loaded_once = true;
        let cvm = ChatVm::from_history("acc", "conv", "Nhà Nhung", &c, true, false, true);
        let mut fonts = FontSet::default();
        fonts.ui = vec![FontSpec::Name("Noto Sans".into())];
        let mk = || {
            let target = Offscreen::with_fonts(720., 860., 1., &fonts).unwrap();
            let mut theme = Theme::dark();
            theme.motion = 0.;
            (target, Context::new(theme))
        };
        // Baseline: gõ khi chưa focus bị bỏ qua, chưa có focus ring.
        let (mut t0, mut c0) = mk();
        let mut fx0 = FocusFx { vm: cvm.clone(), view: ChatWindowView::default() };
        c0.input.text = "ignored".into();
        c0.frame(&mut t0, &mut fx0);
        assert_eq!(fx0.view.composer.draft, "");
        let before = t0.snapshot().pixels.to_vec();

        // Click vào ô nhập (input_r = 20, composer_top+16, ... với 720×860).
        let click = (120.0_f32, 820.0_f32);
        let (mut t1, mut c1) = mk();
        let mut fx1 = FocusFx { vm: cvm.clone(), view: ChatWindowView::default() };
        c1.input.pointer = Some(click);
        c1.input.down = true;
        c1.input.pressed = true;
        c1.frame(&mut t1, &mut fx1);
        c1.input.pressed = false;
        c1.input.released = true;
        c1.input.down = false;
        c1.frame(&mut t1, &mut fx1);
        assert!(fx1.view.composer_focused, "click ô nhập phải focus composer");
        let focused_px = t1.snapshot().pixels.to_vec();
        assert_ne!(before, focused_px, "focus ring phải đổi pixel");

        // Gõ text sau focus → vào draft + phát DraftChanged.
        c1.input.released = false;
        c1.input.pointer = None;
        c1.input.text = "Xin chào".into();
        c1.frame(&mut t1, &mut fx1);
        assert_eq!(fx1.view.composer.draft, "Xin chào");
        assert!(fx1
            .view
            .drain_actions()
            .any(|a| matches!(a, Action::DraftChanged(t) if t == "Xin chào")));
    }

    /// D-fix: khi danh sách dài hơn viewport (cửa sổ 720×520, cuộn đáy),
    /// bong bóng bị cắt mép trên KHÔNG được vẽ tràn vào header (painter không
    /// có scissor nên production painter phải tự cắt vào viewport list).
    struct ClipFx {
        vm: ChatVm,
        view: ChatWindowView,
    }
    impl App for ClipFx {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            self.view.ui(ui, &self.vm, 1_797_739_200_000);
        }
    }

    #[test]
    fn d_long_list_is_clipped_to_viewport_not_over_header() {
        use crate::chat_history::{ConversationHistory, HistoryMessage, HistoryStatus};
        let now = 1_797_739_200_000i64;
        let mk = |i: usize, txt: &str| HistoryMessage {
            msg_id: format!("m{i}"),
            cli_msg_id: String::new(),
            ts: now - 3_600_000 + i as i64 * 60_000,
            text: txt.to_string(),
            sender_name: "Nhung".to_string(),
            from_uid: "u1".to_string(),
            is_self: false,
            is_group: true,
            msg_type: "text".to_string(),
            media: None,
            deleted: false,
            is_action: false,
            source: "history".to_string(),
            quote: None,
        };
        let msgs: Vec<HistoryMessage> = (0..8)
            .map(|i| mk(i, "Nay tôi báo đơn khách đi hết, khách không nt khiếu nại"))
            .collect();
        let mut c = ConversationHistory::default();
        c.status = HistoryStatus::Loaded;
        c.messages = msgs;
        c.loaded_once = true;
        c.exhausted = true;
        let cvm = ChatVm::from_history("acc", "conv", "Nhà Nhung", &c, true, false, true);
        let mut fonts = FontSet::default();
        fonts.ui = vec![FontSpec::Name("Noto Sans".into())];
        let mut target = Offscreen::with_fonts(720., 520., 1., &fonts).unwrap();
        let mut theme = Theme::dark();
        theme.motion = 0.;
        let mut ctx = Context::new(theme);
        let mut fx = ClipFx { vm: cvm, view: ChatWindowView::default() };
        for _ in 0..3 {
            ctx.frame(&mut target, &mut fx);
        }
        assert!(fx.view.scroll.offset > 0.0, "danh sách phải dài hơn viewport để cuộn");
        let s = target.snapshot();
        let px = &s.pixels;
        // Vùng header (y 0..63) không được có pixel nền bong bóng 0x24242a.
        let mut bubble_in_header = 0;
        for y in 0..63u32 {
            for x in 0..720u32 {
                if px[(y * 720 + x) as usize] & 0xFFFFFF == BUBBLE_OTHER {
                    bubble_in_header += 1;
                }
            }
        }
        assert_eq!(
            bubble_in_header, 0,
            "bong bóng tin tràn lên header ({bubble_in_header} px) — thiếu cắt viewport"
        );
        // Vùng list vẫn có bong bóng (nội dung không bị mất trắng).
        let mut bubble_in_list = 0;
        for y in 64..440u32 {
            for x in 20..700u32 {
                if px[(y * 720 + x) as usize] & 0xFFFFFF == BUBBLE_OTHER {
                    bubble_in_list += 1;
                }
            }
        }
        assert!(bubble_in_list > 20_000, "list phải còn vẽ bong bóng ({bubble_in_list} px)");
    }
}
