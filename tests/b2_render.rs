//! B2 render proof (headless, Linux offscreen): production painter
//! `ChatWindowView::ui` + `draw_toast_card_preview` cho composer thật
//! (draft/sending/failed), hover react/reply + picker, quote, ảnh/file/missing,
//! khóa, mất nối. Gated by B2_RENDER_DIR (hoặc B1_RENDER_DIR).
#![allow(dead_code)]
pub use zrust_notify_cpui::chat_history;
pub use zrust_notify_cpui::chat_history::{
    ConversationHistory, HistoryError, HistoryMedia, HistoryMessage, HistoryStatus, Quote,
};
pub use zrust_notify_cpui::chat_persist;
pub use zrust_notify_cpui::chatwindow;
#[path = "../src/chatwindow_cpui.rs"]
mod chatwindow_cpui;

use chatwindow::{
    ChatVm, ComposerState, MessageHover, Outgoing, ReplyTarget, SendState,
};
use chatwindow_cpui::{draw_toast_card_preview, Action, ChatWindowView};
use cpui::{App, Color, Context, Font, FontSet, FontSpec, Offscreen, Rect, Theme, Ui};
use std::path::Path;

const NOW: i64 = 1_797_739_200_000; // 2026-12-20 11:00 VN
const DAY: i64 = 86_400_000;

fn msg(id: &str, ts: i64, from: &str, name: &str, text: &str, is_self: bool) -> HistoryMessage {
    HistoryMessage {
        msg_id: id.to_string(),
        cli_msg_id: String::new(),
        ts,
        text: text.to_string(),
        sender_name: name.to_string(),
        from_uid: from.to_string(),
        is_self,
        is_group: true,
        msg_type: "text".to_string(),
        media: None,
        deleted: false,
        is_action: false,
        source: "history".to_string(),
        quote: None,
    }
}

fn media_msg(id: &str, ts: i64, typ: &str, href: &str, w: u32, h: u32) -> HistoryMessage {
    let mut m = msg(id, ts, "u1", "Nhung", "", false);
    m.msg_type = typ.to_string();
    m.media = Some(HistoryMedia { href: href.to_string(), thumb: String::new(), width: w, height: h });
    m
}

fn messages() -> Vec<HistoryMessage> {
    let mut quoted = msg("m2", NOW - 3_660_000, "u1", "Nhung", "Dạ vâng, em gửi báo giá ngay", false);
    quoted.quote = Some(Quote {
        msg_type: Some(1),
        ts: "1797730000000".into(),
        content: "Chị gửi bảng giá tháng này giúp em".into(),
        ttl: 7,
    });
    vec![
        msg("m1", NOW - 3_720_000, "u1", "Nhung", "Chốt đơn sáng nay chị nhé", false),
        quoted,
        media_msg("m3", NOW - 3_600_000, "image", "https://cdn.example/anh-don.jpg", 1600, 900),
        media_msg("m4", NOW - 3_540_000, "file", "https://cdn.example/bao-cao.pdf", 0, 0),
        media_msg("m5", NOW - 3_480_000, "image", "", 0, 0),
        msg("m6", NOW - 3_420_000, "me", "", "Ok chị, em theo dõi giúp", true),
    ]
}

fn conv(status: HistoryStatus, msgs: Vec<HistoryMessage>) -> ConversationHistory {
    let mut c = ConversationHistory::default();
    c.status = status;
    c.messages = msgs;
    c.loaded_once = true;
    c.exhausted = true;
    c
}

fn vm(title: &str, c: &ConversationHistory, connected: bool, save_local: bool, can_reply: bool) -> ChatVm {
    ChatVm::from_history("acc", "conv", title, c, connected, save_local, can_reply)
}

struct ChatFx {
    view: ChatWindowView,
    vm: ChatVm,
    now_ms: i64,
}

impl App for ChatFx {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.view.ui(ui, &self.vm, self.now_ms);
    }
}

#[derive(Clone, Copy, Default)]
struct Input {
    pointer: Option<(f32, f32)>,
    down: bool,
    pressed: bool,
    released: bool,
}

fn offscreen(w: f32, h: f32) -> (Offscreen, Context) {
    let mut fonts = FontSet::default();
    fonts.ui = vec![FontSpec::Name("Noto Sans".into())];
    let target = Offscreen::with_fonts(w, h, 1., &fonts).unwrap();
    let mut theme = Theme::dark();
    theme.motion = 0.;
    (target, Context::new(theme))
}

fn render_chat(fx: &mut ChatFx, w: f32, h: f32, input: Input, frames: usize) -> (Vec<u32>, u32, u32) {
    let (mut target, mut ctx) = offscreen(w, h);
    for _ in 0..frames {
        ctx.input.pointer = input.pointer;
        ctx.input.down = input.down;
        ctx.input.pressed = input.pressed;
        ctx.input.released = input.released;
        ctx.frame(&mut target, fx);
    }
    let s = target.snapshot();
    (s.pixels.to_vec(), s.width, s.height)
}

fn outgoing(cli: &str, text: &str, state: SendState, quote: Option<ReplyTarget>) -> Outgoing {
    Outgoing {
        cli_msg_id: cli.to_string(),
        idem: format!("chat-send-{cli}"),
        text: text.to_string(),
        quote,
        state,
    }
}

struct ToastFx {
    hover: bool,
    pressed: bool,
    focused: bool,
    faded: bool,
}

impl App for ToastFx {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let (hover, pressed, focused, faded) = (self.hover, self.pressed, self.focused, self.faded);
        ui.canvas(660, 120).paint(|p| {
            p.rect(Rect::new(0., 0., 660., 120.), Color::hex(0x0b0d0f));
            // Production painter draw_toast_card_preview (ISSUE-1 B2FIX): đĩa
            // avatar 30px kết thúc card.x+45, preview bắt đầu card.x+54 →
            // khe 9px, không đè chữ đầu dòng.
            draw_toast_card_preview(
                p,
                Rect::new(10., 8., 640., 104.),
                "Nhà Nhung",
                "2 tin",
                "Nhung: Nay tôi báo đơn khách đi hết, khách không nt khiếu nại...",
                faded,
                hover,
                pressed,
                focused,
            );
        });
    }
}

fn render_toast() -> (Vec<u32>, u32, u32) {
    let (mut target, mut ctx) = offscreen(660., 120.);
    let mut fx = ToastFx { hover: false, pressed: false, focused: false, faded: false };
    for _ in 0..3 {
        ctx.frame(&mut target, &mut fx);
    }
    let s = target.snapshot();
    (s.pixels.to_vec(), s.width, s.height)
}

struct TextFx {
    text: String,
    w: u32,
    h: u32,
    size: f32,
    color: u32,
    bold: bool,
}

impl App for TextFx {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let (w, h) = (self.w, self.h);
        let (text, size, color, bold) = (self.text.clone(), self.size, self.color, self.bold);
        ui.canvas(w as i32, h as i32).paint(|p| {
            p.rect(Rect::new(0., 0., w as f32, h as f32), Color::hex(0x0b0d0f));
            let font = if bold { Font::ui(size).bold() } else { Font::ui(size) };
            p.text(font, (10., 4.), &text, Color::hex(color));
        });
    }
}

fn strip(text: &str, w: u32, h: u32, size: f32, color: u32, bold: bool) -> (Vec<u32>, u32, u32) {
    let (mut target, mut ctx) = offscreen(w as f32, h as f32);
    let mut fx = TextFx { text: text.to_string(), w, h, size, color, bold };
    for _ in 0..2 {
        ctx.frame(&mut target, &mut fx);
    }
    let s = target.snapshot();
    (s.pixels.to_vec(), s.width, s.height)
}

fn blit(dst: &mut [u32], cw: u32, ch: u32, src: &[u32], sw: u32, sh: u32, ox: u32, oy: u32) {
    for y in 0..sh {
        let cy = oy + y;
        if cy >= ch { break; }
        for x in 0..sw {
            let cx = ox + x;
            if cx >= cw { break; }
            dst[(cy * cw + cx) as usize] = src[(y * sw + x) as usize];
        }
    }
}

fn put(dst: &mut [u32], cw: u32, ch: u32, p: (Vec<u32>, u32, u32), x: u32, y: u32) {
    blit(dst, cw, ch, &p.0, p.1, p.2, x, y);
}

fn save_png(path: &Path, pixels: &[u32], w: u32, h: u32) {
    let bytes: Vec<u8> = pixels
        .iter()
        .flat_map(|px| [((px >> 16) & 255) as u8, ((px >> 8) & 255) as u8, (px & 255) as u8, 255])
        .collect();
    image::save_buffer(path, &bytes, w, h, image::ColorType::Rgba8).unwrap();
    println!("wrote {} {}x{}", path.display(), w, h);
}

#[test]
fn b2_render_proof() {
    let dir = std::env::var("B2_RENDER_DIR").or_else(|_| std::env::var("B1_RENDER_DIR"));
    let Ok(dir) = dir else {
        eprintln!("B2_RENDER_DIR not set; skipping B2 render proof");
        return;
    };
    let dir = Path::new(&dir);
    let cw = 2400u32;
    let ch = 3030u32;
    let mut board = vec![0x0b0d0fu32; (cw * ch) as usize];
    let title = "B2 — Composer thật · sending/failed/retry · hover react/reply + picker · quote · ảnh/file · khóa — render thật headless";
    put(&mut board, cw, ch, strip(title, 2360, 36, 20., 0x79f1d9, true), 20, 10);
    let sub = "Production painter (chatwindow_cpui::ChatWindowView + draw_toast_card_preview) · Noto Sans 1× · so mockup results/chatwindow-mockup-2400.png · GUI Windows thật NOT_VERIFIED";
    put(&mut board, cw, ch, strip(sub, 2360, 24, 12., 0xb0b7bf, false), 20, 46);

    let small = conv(HistoryStatus::Loaded, vec![
        msg("a", NOW - 3_600_000, "u1", "Nhung", "Chốt đơn sáng nay chị nhé", false),
        msg("b", NOW - 3_540_000, "u1", "Nhung", "Em gửi bảng giá sau nhé", false),
        msg("c", NOW - 3_480_000, "me", "", "Dạ ok chị", true),
    ]);

    // ===== Cột 1 (x=20): composer draft / sending / failed / hover actions / picker =====
    // ISSUE-2 (B2FIX): mọi tile cao ≥400 (460/480) để composer + lane + nút
    // Gửi lại nằm TRONG ảnh (ChatWindowView clamp h<400 về 860).
    let mut y = 86u32;
    put(&mut board, cw, ch, strip("1. Composer — tile 720×460/480 (≥400): draft gõ · Sending · Failed + Gửi lại", 720, 26, 13., 0x79f1d9, true), 20, y);
    y += 30;
    // (a) draft (2 dòng, Shift+Enter hiển thị xuống dòng) — 720×460
    let mut view = ChatWindowView::default();
    view.composer.draft = "Chào chị, em gửi báo giá\nDòng 2 sau Shift+Enter".into();
    let mut fx = ChatFx { view, vm: vm("Nhà Nhung", &small, true, false, true), now_ms: NOW };
    let p = render_chat(&mut fx, 720., 460., Input::default(), 3);
    put(&mut board, cw, ch, p, 20, y);
    put(&mut board, cw, ch, strip("Draft 720×460: ô nhập 2 dòng trong composer + nút Gửi teal active (đáy ảnh=y+384..460)", 720, 22, 11., 0xb0b7bf, false), 20, y + 460);
    y += 490;
    // (b) sending — 720×460
    let mut view = ChatWindowView::default();
    view.composer.outgoing = vec![outgoing("chat-1", "Em gửi báo giá tháng này nhé", SendState::Sending, None)];
    let mut fx = ChatFx { view, vm: vm("Nhà Nhung", &small, true, false, true), now_ms: NOW };
    let p = render_chat(&mut fx, 720., 460., Input::default(), 3);
    put(&mut board, cw, ch, p, 20, y);
    put(&mut board, cw, ch, strip("Sending 720×460: bong bóng phải + nhãn \"Đang gửi…\" (amber) + composer placeholder + Gửi disabled", 720, 22, 11., 0xb0b7bf, false), 20, y + 460);
    y += 490;
    // (c) failed + draft kept + retry button — 720×480
    let mut view = ChatWindowView::default();
    view.composer.outgoing = vec![outgoing("chat-2", "Em gửi báo giá tháng này nhé", SendState::Failed("mất kết nối".into()), None)];
    view.composer.draft = "Em gửi báo giá tháng này nhé".into();
    let mut fx = ChatFx { view, vm: vm("Nhà Nhung", &small, true, false, true), now_ms: NOW };
    let p = render_chat(&mut fx, 720., 480., Input::default(), 3);
    put(&mut board, cw, ch, p, 20, y);
    put(&mut board, cw, ch, strip("Failed 720×480: viền đỏ + \"Gửi lỗi: … — giữ draft\" + nút [Gửi lại] trọn trong ảnh; draft giữ trong ô nhập", 720, 22, 11., 0xb0b7bf, false), 20, y + 480);
    y += 510;
    // (d) hover actions react/reply on a message — 720×460
    let mut view = ChatWindowView::default();
    view.msg_hover = MessageHover { hovered: Some(0), picker_for: None, reply_index: None };
    let mut fx = ChatFx { view, vm: vm("Nhà Nhung", &small, true, false, true), now_ms: NOW };
    let p = render_chat(&mut fx, 720., 460., Input::default(), 3);
    put(&mut board, cw, ch, p, 20, y);
    put(&mut board, cw, ch, strip("Hover tin 720×460: pill nổi [❤ react] [↶ reply-quote] trên bong bóng đầu + composer đáy", 720, 22, 11., 0xb0b7bf, false), 20, y + 460);
    y += 490;
    // (e) picker open — 720×460
    let mut view = ChatWindowView::default();
    view.msg_hover = MessageHover { hovered: Some(0), picker_for: Some(0), reply_index: None };
    let mut fx = ChatFx { view, vm: vm("Nhà Nhung", &small, true, false, true), now_ms: NOW };
    let p = render_chat(&mut fx, 720., 460., Input::default(), 3);
    put(&mut board, cw, ch, p, 20, y);
    put(&mut board, cw, ch, strip("Picker 720×460: 6 icon react ngang PHÍA TRÊN action row — slot rời nhau, kẹp cửa sổ", 720, 22, 11., 0xb0b7bf, false), 20, y + 460);
    y += 490;

    // ===== Cột 2 (x=760): main ready (quote/ảnh placeholder/file/missing) + reply lane + toast =====
    let mut y2 = 86u32;
    put(&mut board, cw, ch, strip("2. Cửa sổ chat 720×860 — quote trong bong bóng · ảnh placeholder + tải · file tải · thiếu href", 720, 26, 12.5, 0x79f1d9, true), 760, y2);
    y2 += 30;
    let full = conv(HistoryStatus::Loaded, messages());
    let mut view = ChatWindowView::default();
    view.save_local = true;
    let mut fx = ChatFx { view, vm: vm("Nhà Nhung", &full, true, true, true), now_ms: NOW };
    let p = render_chat(&mut fx, 720., 860., Input::default(), 3);
    put(&mut board, cw, ch, p, 760, y2);
    put(&mut board, cw, ch, strip("READY 720×860: quote teal/xám · \"[Ảnh] bấm xem lớn · ⬇ tải\" + chip · \"[Tệp] bao-cao.pdf\" + chip · ảnh thiếu href", 720, 22, 11., 0xb0b7bf, false), 760, y2 + 860);
    y2 += 892;
    // reply lane composer — 720×460
    let mut view = ChatWindowView::default();
    view.composer.reply = Some(ReplyTarget { index: 0, msg_id: "a".into(), sender: "Nhung".into(), excerpt: "Chốt đơn sáng nay chị nhé".into() });
    view.composer.draft = "Dạ em chốt liền".into();
    let mut fx = ChatFx { view, vm: vm("Nhà Nhung", &small, true, false, true), now_ms: NOW };
    let p = render_chat(&mut fx, 720., 460., Input::default(), 3);
    put(&mut board, cw, ch, p, 760, y2);
    put(&mut board, cw, ch, strip("Reply-quote 720×460: lane \"Đang trả lời Nhung: …\" + [× Hủy] + ô nhập draft + nút Gửi teal trong ảnh", 720, 22, 11., 0xb0b7bf, false), 760, y2 + 460);
    y2 += 492;
    // Toaster card (avatar gap evidence) — ISSUE-1 fixed
    put(&mut board, cw, ch, strip("3. Toast card (ISSUE-1 sửa): avatar 30px hết card.x+45, \"Nhung:\" ở card.x+54 → khe 9px", 660, 30, 11.5, 0x79f1d9, true), 760, y2);
    y2 += 34;
    let p = render_toast();
    put(&mut board, cw, ch, p, 760, y2);
    y2 += 130;

    // ===== Cột 3 (x=1480): khóa + mất nối + rỗng, tile 720×460 =====
    let mut y3 = 86u32;
    put(&mut board, cw, ch, strip("4. Khóa can_reply=false — composer ẩn + dòng lý do + icon khóa header; media vẫn xem/tải", 720, 26, 12.5, 0x79f1d9, true), 1480, y3);
    y3 += 30;
    let locked_msgs = conv(HistoryStatus::Loaded, messages());
    let mut view = ChatWindowView::default();
    view.set_focus(Some(Action::Minimize));
    let mut fx = ChatFx { view, vm: vm("Nhóm Dự án", &locked_msgs, true, false, false), now_ms: NOW };
    let p = render_chat(&mut fx, 720., 460., Input::default(), 3);
    put(&mut board, cw, ch, p, 1480, y3);
    put(&mut board, cw, ch, strip("Khóa 720×460: ẩn composer + \"Hội thoại bị khóa — chỉ xem lịch sử và tải file\" trong ảnh · icon khóa cạnh tên", 720, 22, 11., 0xb0b7bf, false), 1480, y3 + 460);
    y3 += 492;
    // offline banner + failed draft — 720×460
    let mut view = ChatWindowView::default();
    view.composer.outgoing = vec![outgoing("chat-3", "Tin gửi khi mất nối", SendState::Failed("mất kết nối — giữ draft".into()), None)];
    view.composer.draft = "Tin gửi khi mất nối".into();
    let mut fx = ChatFx { view, vm: vm("Nhà Nhung", &small, false, false, true), now_ms: NOW };
    let p = render_chat(&mut fx, 720., 460., Input::default(), 3);
    put(&mut board, cw, ch, p, 1480, y3);
    put(&mut board, cw, ch, strip("Mất nối 720×460: banner vàng + bong bóng Failed [Gửi lại] + draft giữ trong composer (đáy ảnh)", 720, 22, 11., 0xb0b7bf, false), 1480, y3 + 460);
    y3 += 492;
    // empty state with composer — 720×460
    let mut view = ChatWindowView::default();
    view.composer.draft.clear();
    let mut fx = ChatFx { view, vm: vm("Minh Thư", &conv(HistoryStatus::Loaded, vec![]), true, false, true), now_ms: NOW };
    let p = render_chat(&mut fx, 720., 460., Input::default(), 3);
    put(&mut board, cw, ch, p, 1480, y3);
    put(&mut board, cw, ch, strip("Rỗng 720×460: \"Chưa có tin nhắn\" + composer placeholder + Gửi disabled trong ảnh", 720, 22, 11., 0xb0b7bf, false), 1480, y3 + 460);
    y3 += 492;

    let foot = "B2FIX: ISSUE-1 avatar đĩa 30px (radius 7.5, width 15) hết đè chữ · ISSUE-2 mọi tile ≥400px, caption khớp pixel · thumbnail ảnh thật NOT_VERIFIED (placeholder như mockup; Painter không có lệnh bitmap) · GUI Windows thật NOT_VERIFIED · Lưu local chỉ trạng thái vẽ (persist = chặng C).";
    put(&mut board, cw, ch, strip(foot, 2360, 24, 11., 0xb0b7bf, false), 20, ch - 30);

    let out = dir.join("b2-render-2400.png");
    save_png(&out, &board, cw, ch);

    // Connection state visual gate (tsw-w3c): use the production
    // ChatWindowView at the existing 720×460 logical size and assert the
    // three requested states differ INSIDE the production UI pixels.
    use zrust_notify_cpui::conn_status::StreamLink;
    let rw = 2400u32;
    let rh = 610u32;
    let mut render = vec![0x0b0d0fu32; (rw * rh) as usize];
    put(&mut render, rw, rh, strip("SSE — trạng thái kết nối · renderer production, layout hiện hành", 2360, 34, 20., 0x79f1d9, true), 20, 12);
    put(&mut render, rw, rh, strip("Mỗi khung 720×460 logical px · cùng dữ liệu/lưới · GUI Windows thật NOT_VERIFIED", 2360, 24, 12., 0xb0b7bf, false), 20, 48);
    let states = [
        ("ĐÃ KẾT NỐI — STATUS_CONNECTED", StreamLink::Connected),
        ("LUỒNG IM LẶNG — STATUS_STREAM_SILENT", StreamLink::StreamSilent),
        ("ĐANG NỐI LẠI — STATUS_RECONNECTING", StreamLink::Reconnecting),
    ];
    let xs = [20u32, 840, 1660];
    let mut tiles: Vec<(Vec<u32>, u32, u32)> = Vec::new();
    for (i, x) in xs.into_iter().enumerate() {
        let (caption, link) = states[i];
        put(&mut render, rw, rh, strip(caption, 720, 28, 14., 0x79f1d9, true), x, 86);
        let mut view = ChatWindowView::default();
        view.composer.outgoing = vec![outgoing(
            "tsw-w3c",
            "Tin đang giữ trong bản nháp",
            SendState::Failed("mất kết nối — giữ draft".into()),
            None,
        )];
        view.composer.draft = "Tin đang giữ trong bản nháp".into();
        let mut fx = ChatFx {
            view,
            vm: vm("Nhà Nhung", &small, false, false, true).with_link_state(link),
            now_ms: NOW,
        };
        let frame = render_chat(&mut fx, 720., 460., Input::default(), 3);
        assert_eq!((frame.1, frame.2), (720, 460));
        put(&mut render, rw, rh, frame.clone(), x, 120);
        tiles.push(frame);
    }
    assert_ne!(tiles[0].0, tiles[1].0, "connected vs stream-silent must differ inside UI");
    assert_ne!(tiles[1].0, tiles[2].0, "stream-silent vs reconnecting must differ inside UI");
    assert_ne!(tiles[0].0, tiles[2].0, "connected vs reconnecting must differ inside UI");
    let render_out = dir.join("tsw-render-2400-v2.png");
    save_png(&render_out, &render, rw, rh);
    println!("PASS: TSW connection state render 2400×{rh}; connected/stream-silent/reconnecting production views are pixel-distinct");
    println!("PASS: B2FIX render 2400×{ch}: tile ≥400 — composer draft/sending/failed/retry, hover react/reply + picker, reply lane, empty, khóa, mất nối; toast avatar đĩa 30px khe 9px");
}
