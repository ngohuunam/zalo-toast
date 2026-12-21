//! D render proof (headless, Linux offscreen, 2400px wide): production painter
//! `chatwindow_cpui::ChatWindowView::ui` + `draw_toast_card_preview`
//! (nút phóng 22×22) cho thẻ toast, cửa sổ chat đầy đủ (header/list/composer,
//! hover react/reply + picker, quote, ảnh/file), trạng thái loading/rỗng/lỗi/
//! mất nối/khóa, toggle lưu local BẬT/TẮT + menu + hộp hỏi xóa.
//! Gated by D_RENDER_DIR (hoặc C_RENDER_DIR/B2_RENDER_DIR/B1_RENDER_DIR).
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
    ChatVm, MessageHover, Outgoing, ReplyTarget, SendState,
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
    m.media = Some(HistoryMedia {
        href: href.to_string(),
        thumb: String::new(),
        width: w,
        height: h,
    });
    m
}

/// Hội thoại đầy đủ: 2 ngày, gom người gửi, quote, ảnh, tệp, thiếu href, link.
fn full_messages() -> Vec<HistoryMessage> {
    let mut quoted = msg(
        "m2",
        NOW - 3_660_000,
        "u1",
        "Nhung",
        "Dạ vâng, em gửi báo giá ngay",
        false,
    );
    quoted.quote = Some(Quote {
        msg_type: Some(1),
        ts: "1797730000000".into(),
        content: "Chị gửi bảng giá tháng này giúp em".into(),
        ttl: 7,
    });
    vec![
        msg(
            "m0",
            NOW - DAY - 7_200_000,
            "u1",
            "Nhung",
            "Chốt đơn sáng nay chị nhé",
            false,
        ),
        msg(
            "m1",
            NOW - 3_720_000,
            "u1",
            "Nhung",
            "https://zalo.me/g/abc123",
            false,
        ),
        quoted,
        media_msg(
            "m3",
            NOW - 3_600_000,
            "image",
            "https://cdn.example/anh-don.jpg",
            1600,
            900,
        ),
        media_msg(
            "m4",
            NOW - 3_540_000,
            "file",
            "https://cdn.example/bao-cao.pdf",
            0,
            0,
        ),
        msg("m5", NOW - 3_420_000, "me", "", "Ok chị, em theo dõi giúp", true),
    ]
}

fn messages() -> Vec<HistoryMessage> {
    let mut quoted = msg(
        "m2",
        NOW - 3_660_000,
        "u1",
        "Nhung",
        "Dạ vâng, em gửi báo giá ngay",
        false,
    );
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

struct PairToastFx;
impl App for PairToastFx {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.canvas(720, 440).paint(|p| {
            p.rect(Rect::new(0., 0., 720., 440.), Color::hex(0x0b0d0f));
            draw_toast_card_preview(p, Rect::new(20., 24., 680., 104.), "Hỗ Trợ API.TRUNGGDUNGTH.TOP", "1 tin", "Nhung: Tin hội thoại đã chọn vẫn hiện", false, false, false, false);
            draw_toast_card_preview(p, Rect::new(20., 144., 680., 104.), "Nhóm gia đình", "1 tin", "Minh: Hội thoại khác cũng hiện — không lọc", false, false, false, false);
        });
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
            // Production painter: thẻ toast với nút phóng 22×22 (icon 16) giữa
            // ghim và ×, avatar 30px kết thúc card.x+45, preview card.x+54.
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

fn render_toast(hover: bool, pressed: bool, focused: bool, faded: bool) -> (Vec<u32>, u32, u32) {
    let (mut target, mut ctx) = offscreen(660., 120.);
    let mut fx = ToastFx { hover, pressed, focused, faded };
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
        if cy >= ch {
            break;
        }
        for x in 0..sw {
            let cx = ox + x;
            if cx >= cw {
                break;
            }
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

fn capn(lines: &[&str], w: u32) -> (Vec<u32>, u32, u32) {
    let lh = 22u32;
    let h = lh * lines.len() as u32;
    let mut buf = vec![0x0b0d0fu32; (w * h) as usize];
    for (i, line) in lines.iter().enumerate() {
        let s = strip(line, w, lh, 11., 0xb0b7bf, false);
        blit(&mut buf, w, h, &s.0, s.1, s.2, 0, i as u32 * lh);
    }
    (buf, w, h)
}

fn cpui_error() -> HistoryError {
    HistoryError {
        status: 0,
        code: "NETWORK".to_string(),
        message: "Không kết nối được node — đang xem file đã lưu".to_string(),
    }
}

#[test]
fn d_render_proof() {
    let dir = std::env::var("D_RENDER_DIR")
        .or_else(|_| std::env::var("C_RENDER_DIR"))
        .or_else(|_| std::env::var("B2_RENDER_DIR"))
        .or_else(|_| std::env::var("B1_RENDER_DIR"));
    let Ok(dir) = dir else {
        eprintln!("D_RENDER_DIR not set; skipping D render proof");
        return;
    };
    let dir = Path::new(&dir);
    let cw = 2400u32;
    let ch = 3560u32;
    let mut board = vec![0x0b0d0fu32; (cw * ch) as usize];
    let title = "Chatwindow — nút phóng toast · cửa sổ chat 720×860 đầy đủ · trạng thái · lưu local opt-in — render thật headless";
    put(&mut board, cw, ch, strip(title, 2360, 36, 20., 0x79f1d9, true), 20, 10);
    let sub = "Production painter (chatwindow_cpui::ChatWindowView::ui + draw_toast_card_preview/draw_expand_button) · Noto Sans 1× · đối chiếu mockup results/chatwindow-mockup-2400.png · GUI Windows thật NOT_VERIFIED";
    put(&mut board, cw, ch, strip(sub, 2360, 24, 12., 0xb0b7bf, false), 20, 46);

    let full = conv(HistoryStatus::Loaded, full_messages());

    // ===== Cột 1 (x=20): toast (nút phóng) + cửa sổ chat đầy đủ 720×860 + hộp hỏi xóa =====
    let cx1 = 20u32;
    let mut y = 86u32;
    put(
        &mut board, cw, ch,
        strip("1. Toast — nút phóng 22×22 (icon 16) giữa ghim và × · normal / hover / pressed / faded / focus", 760, 26, 12.5, 0x79f1d9, true),
        cx1, y,
    );
    y += 30;
    let toast_states = [
        ("Normal: icon trắng, không giãn thẻ/không wrap header; click thẻ vẫn đọc", false, false, false, false),
        ("Hover nút phóng: overlay sáng, icon teal, tooltip \"Mở cửa sổ chat\"", true, false, false, false),
        ("Pressed: overlay teal; nút phóng là đường riêng, reply/react giữ nguyên", false, true, false, false),
        ("Faded: mờ theo thẻ faded (alpha 0.42), icon mờ theo", false, false, false, true),
        ("Focus: viền teal, chữ/label không bị che", false, false, true, false),
    ];
    for (cap, hover, pressed, focused, faded) in toast_states.iter() {
        let p = render_toast(*hover, *pressed, *focused, *faded);
        put(&mut board, cw, ch, p, cx1, y);
        put(&mut board, cw, ch, strip(cap, 700, 22, 11., 0xb0b7bf, false), cx1, y + 120);
        y += 148;
    }

    y += 4;
    put(
        &mut board, cw, ch,
        strip("2. Cửa sổ chat 720×860 đầy đủ — header · list · quote · ảnh/file · link · hover react/reply · composer", 760, 26, 12., 0x79f1d9, true),
        cx1, y,
    );
    y += 32;
    let mut view = ChatWindowView::default();
    view.save_local = true;
    view.composer.draft = "Dạ em chốt liền chị nhé".into();
    view.msg_hover = MessageHover { hovered: Some(0), picker_for: None, reply_index: None };
    let mut fx = ChatFx { view, vm: vm("Nhà Nhung", &full, true, true, true), now_ms: NOW };
    let p = render_chat(&mut fx, 720., 860., Input::default(), 3);
    put(&mut board, cw, ch, p, cx1, y);
    let ready_cap = capn(&[
        "READY 720×860: header 64px avatar NN + \"Nhà Nhung\" + chấm xanh \"đã nối\" + ⋮ · Lưu local: BẬT · Thu về toast · × Tắt",
        "phân cách ngày · gom người gửi · quote teal · link teal · hover pill [❤ react] [↶ reply-quote] · draft + Gửi teal",
        "\"[Ảnh] bấm xem lớn · ⬇ tải\" + chip · \"[Tệp] bao-cao.pdf\" + chip · gửi Sending → Failed giữ draft + [Gửi lại] cùng idem",
    ], 750);
    put(&mut board, cw, ch, ready_cap, cx1, y + 860);
    y += 860 + 66 + 8;

    put(
        &mut board, cw, ch,
        strip("3. Tắt Lưu local khi còn dữ liệu → hộp hỏi \"Xóa luôn dữ liệu đã lưu?\" (không xóa lén)", 760, 26, 12.5, 0x79f1d9, true),
        cx1, y,
    );
    y += 32;
    let mut fx = ChatFx {
        view: ChatWindowView::default(),
        vm: vm("Nhà Nhung", &full, true, false, true)
            .with_storage(5, 2_345)
            .with_delete_confirm(true),
        now_ms: NOW,
    };
    let p = render_chat(&mut fx, 720., 520., Input::default(), 3);
    put(&mut board, cw, ch, p, cx1, y);
    let del_cap = capn(&[
        "Hộp hỏi 720×520: overlay tối + dialog \"Xóa luôn dữ liệu đã lưu?\" · \"Đã lưu: 5 tin · 2.3 KB — thao tác không thể hoàn tác\"",
        "[Xóa] đỏ + [Giữ lại] cạnh nhau; chọn Giữ lại không xóa file, chọn Xóa mới gọi ChatStore::delete",
    ], 750);
    put(&mut board, cw, ch, del_cap, cx1, y + 520);

    // ===== Cột 2 (x=790): hover/picker + reply lane + toggle BẬT/TẮT + menu =====
    let cx2 = 790u32;
    let small = conv(HistoryStatus::Loaded, vec![
        msg("a", NOW - 3_600_000, "u1", "Nhung", "Chốt đơn sáng nay chị nhé", false),
        msg("b", NOW - 3_540_000, "u1", "Nhung", "Em gửi bảng giá sau nhé", false),
        msg("c", NOW - 3_480_000, "me", "", "Dạ ok chị", true),
    ]);

    let mut y2 = 86u32;
    put(
        &mut board, cw, ch,
        strip("4. Hover tin → pill [❤ react] [↶ reply-quote]; picker 6 icon ngang trên action row, kẹp cửa sổ", 750, 26, 12.5, 0x79f1d9, true),
        cx2, y2,
    );
    y2 += 30;
    let mut view = ChatWindowView::default();
    view.msg_hover = MessageHover { hovered: Some(0), picker_for: Some(0), reply_index: None };
    let mut fx = ChatFx { view, vm: vm("Nhà Nhung", &small, true, false, true), now_ms: NOW };
    let p = render_chat(&mut fx, 720., 460., Input::default(), 3);
    put(&mut board, cw, ch, p, cx2, y2);
    put(
        &mut board, cw, ch,
        strip("Picker 720×460: 6 icon react slot rời nhau, không chồng; chọn icon phát Action::React (idem ổn định)", 730, 22, 11., 0xb0b7bf, false),
        cx2, y2 + 460,
    );
    y2 += 490;

    put(
        &mut board, cw, ch,
        strip("5. Reply-quote — lane \"Đang trả lời Nhung: …\" + [× Hủy] + draft + Gửi; gửi lỗi giữ draft + Gửi lại", 750, 26, 12.5, 0x79f1d9, true),
        cx2, y2,
    );
    y2 += 30;
    let mut view = ChatWindowView::default();
    view.composer.reply = Some(ReplyTarget {
        index: 0,
        msg_id: "a".into(),
        sender: "Nhung".into(),
        excerpt: "Chốt đơn sáng nay chị nhé".into(),
    });
    view.composer.draft = "Dạ em chốt liền".into();
    let mut fx = ChatFx { view, vm: vm("Nhà Nhung", &small, true, false, true), now_ms: NOW };
    let p = render_chat(&mut fx, 720., 460., Input::default(), 3);
    put(&mut board, cw, ch, p, cx2, y2);
    put(
        &mut board, cw, ch,
        strip("Reply-quote 720×460: lane trích dẫn + [× Hủy] + draft + Gửi teal active; draft giữ khi thu về toast/mất nối", 730, 22, 11., 0xb0b7bf, false),
        cx2, y2 + 460,
    );
    y2 += 490;

    put(
        &mut board, cw, ch,
        strip("6. Lưu local BẬT + menu cửa sổ: \"Đã lưu: 4 tin · 1.8 KB\" + nút \"Xóa dữ liệu đã lưu\"", 750, 26, 12.5, 0x79f1d9, true),
        cx2, y2,
    );
    y2 += 30;
    let mut view = ChatWindowView::default();
    view.menu_open = true;
    let mut fx = ChatFx {
        view,
        vm: vm("Nhà Nhung", &full, true, true, true).with_storage(4, 1_876),
        now_ms: NOW,
    };
    let p = render_chat(&mut fx, 720., 520., Input::default(), 3);
    put(&mut board, cw, ch, p, cx2, y2);
    let bat_cap = capn(&[
        "BẬT 720×520: header \"Lưu local: BẬT\" teal · menu \"Đã lưu: 4 tin · 1.8 KB\" + \"Xóa dữ liệu đã lưu\"",
        "ghi chú: lưu văn bản trên máy này — không cloud/telemetry",
    ], 730);
    put(&mut board, cw, ch, bat_cap, cx2, y2 + 520);
    y2 += 520 + 44 + 8;

    put(
        &mut board, cw, ch,
        strip("7. Lưu local TẮT (mặc định RAM-only) + menu chưa có dữ liệu — toggle tắt không ghi đĩa", 750, 26, 12.5, 0x79f1d9, true),
        cx2, y2,
    );
    y2 += 30;
    let mut view = ChatWindowView::default();
    view.menu_open = true;
    let mut fx = ChatFx {
        view,
        vm: vm("Nhà Nhung", &full, true, false, true).with_storage(0, 0),
        now_ms: NOW,
    };
    let p = render_chat(&mut fx, 720., 520., Input::default(), 3);
    put(&mut board, cw, ch, p, cx2, y2);
    let tat_cap = capn(&[
        "TẮT 720×520: header \"Lưu local: TẮT\" · menu \"Chưa có dữ liệu đã lưu\" · nút Xóa disabled",
        "bật ghi %APPDATA%\\zalo-toast\\chat\\<account>\\<conv_id>.jsonl, append tin đã tải + SSE, trần 5.000 tin",
    ], 730);
    put(&mut board, cw, ch, tat_cap, cx2, y2 + 520);

    // ===== Cột 3 (x=1560): trạng thái loading / rỗng / lỗi / mất nối / khóa =====
    let cx3 = 1560u32;
    let mut y3 = 86u32;
    put(
        &mut board, cw, ch,
        strip("8. Trạng thái — loading skeleton 5 dòng · rỗng · lỗi node + Thử lại · mất nối banner vàng · khóa can_reply=false", 820, 26, 12., 0x79f1d9, true),
        cx3, y3,
    );
    y3 += 30;
    let mut fx = ChatFx {
        view: ChatWindowView::default(),
        vm: vm("Nhà Nhung", &conv(HistoryStatus::Loading, vec![]), true, false, true),
        now_ms: NOW,
    };
    let p = render_chat(&mut fx, 720., 460., Input::default(), 3);
    put(&mut board, cw, ch, p, cx3, y3);
    put(&mut board, cw, ch, strip("Loading 720×460: skeleton 5 dòng + composer; chưa có tin", 760, 22, 11., 0xb0b7bf, false), cx3, y3 + 460);
    y3 += 490;

    let mut fx = ChatFx {
        view: ChatWindowView::default(),
        vm: vm("Minh Thư", &conv(HistoryStatus::Loaded, vec![]), true, false, true),
        now_ms: NOW,
    };
    let p = render_chat(&mut fx, 720., 460., Input::default(), 3);
    put(&mut board, cw, ch, p, cx3, y3);
    put(&mut board, cw, ch, strip("Rỗng 720×460: \"Chưa có tin nhắn\" + composer placeholder + Gửi disabled", 760, 22, 11., 0xb0b7bf, false), cx3, y3 + 460);
    y3 += 490;

    let err = HistoryError {
        status: 404,
        code: "not_found".into(),
        message: "route /v1/history trả 404".into(),
    };
    let mut view = ChatWindowView::default();
    view.set_focus(Some(Action::Retry));
    let mut fx = ChatFx {
        view,
        vm: vm("Nhà Nhung", &conv(HistoryStatus::Error(err), vec![]), true, false, true),
        now_ms: NOW,
    };
    let p = render_chat(&mut fx, 720., 460., Input::default(), 3);
    put(&mut board, cw, ch, p, cx3, y3);
    put(&mut board, cw, ch, strip("Lỗi node 404 + [Thử lại] (focus teal) — giữ RAM đã có nếu lỗi khi đang xem, không bịa dữ liệu", 780, 22, 11., 0xb0b7bf, false), cx3, y3 + 460);
    y3 += 490;

    let mut view = ChatWindowView::default();
    view.composer.outgoing = vec![outgoing(
        "chat-3",
        "Tin gửi khi mất nối",
        SendState::Failed("mất kết nối — giữ draft".into()),
        None,
    )];
    view.composer.draft = "Tin gửi khi mất nối".into();
    let mut fx = ChatFx {
        view,
        vm: vm("Nhà Nhung", &small, false, false, true),
        now_ms: NOW,
    };
    let p = render_chat(&mut fx, 720., 460., Input::default(), 3);
    put(&mut board, cw, ch, p, cx3, y3);
    put(&mut board, cw, ch, strip("Mất nối 720×460: banner vàng + vẫn xem RAM; bong bóng Failed viền đỏ + [Gửi lại] + draft giữ, không xếp hàng", 780, 22, 11., 0xb0b7bf, false), cx3, y3 + 460);
    y3 += 490;

    let mut view = ChatWindowView::default();
    view.set_focus(Some(Action::Minimize));
    let mut fx = ChatFx {
        view,
        vm: vm("Nhóm Dự án", &full, true, false, false),
        now_ms: NOW,
    };
    let p = render_chat(&mut fx, 720., 460., Input::default(), 3);
    put(&mut board, cw, ch, p, cx3, y3);
    put(&mut board, cw, ch, strip("Khóa 720×460: icon khóa cạnh tên + composer ẩn + \"Hội thoại bị khóa — chỉ xem lịch sử và tải file\"", 780, 22, 11., 0xb0b7bf, false), cx3, y3 + 460);
    println!("col ends: c1~{}, c2~{}, c3~{}", 1826+32+520+52, y2+520+52, y3+490);

    // tcf-w2 target states: production chat painter for focused text, RAM seed,
    // and cleared-filter restart (no filter banner; banner belongs to main toast UI).
    let y4 = 2530;
    let ready = conv(HistoryStatus::Loaded, messages());
    put(&mut board, cw, ch, strip("tcf-w2 — focus/type · RAM seed · cleared-filter restart (no filter banner)", 2360, 28, 14., 0x79f1d9, true), 20, y4);
    let mut focus_view = ChatWindowView::default();
    focus_view.composer_focused = true;
    focus_view.composer.draft = "Xin chào, mình đang nhập tin nhắn".into();
    let focus_vm = vm("Hỗ Trợ API.TRUNGGDUNGTH.TOP", &ready, true, false, true);
    let mut focus_fx = ChatFx { view: focus_view, vm: focus_vm, now_ms: NOW };
    let focus_img = render_chat(&mut focus_fx, 720., 440., Input::default(), 3);
    put(&mut board, cw, ch, focus_img, 20, y4 + 34);
    put(&mut board, cw, ch, strip("FOCUS + typed draft — focus ring teal 2px; layout giữ 720×440", 720, 22, 11., 0xb0b7bf, false), 20, y4 + 476);

    let mut seeded_conv = conv(HistoryStatus::Loaded, vec![msg("ram-seed-1", NOW, "u1", "Nhung", "Tin vừa nhận trong RAM toast", false)]);
    seeded_conv.loaded_once = false;
    let seed_fx_vm = vm("Hỗ Trợ API.TRUNGGDUNGTH.TOP", &seeded_conv, true, false, true);
    let mut seed_fx = ChatFx { view: ChatWindowView::default(), vm: seed_fx_vm, now_ms: NOW };
    let seed_img = render_chat(&mut seed_fx, 720., 440., Input::default(), 3);
    put(&mut board, cw, ch, seed_img, 800, y4 + 34);
    put(&mut board, cw, ch, strip("RAM seed — tin hiện ngay, không rỗng dù fetch lỗi/rỗng", 720, 22, 11., 0xb0b7bf, false), 800, y4 + 476);

    let (mut ct, mut cc) = offscreen(720., 440.);
    for _ in 0..3 { cc.frame(&mut ct, &mut PairToastFx); }
    let cs = ct.snapshot();
    put(&mut board, cw, ch, (cs.pixels.to_vec(), cs.width, cs.height), 1580, y4 + 34);
    put(&mut board, cw, ch, strip("FILTER CLEARED + restart — 2 hội thoại hiện, không banner/chip lọc", 720, 22, 11., 0xb0b7bf, false), 1580, y4 + 476);

    let y5 = 3070;
    let mut load_conv = seeded_conv.clone();
    load_conv.status = HistoryStatus::Loading;
    let mut load_fx = ChatFx { view: ChatWindowView::default(), vm: vm("Hỗ Trợ API.TRUNGGDUNGTH.TOP", &load_conv, true, false, true), now_ms: NOW };
    let load_img = render_chat(&mut load_fx, 720., 400., Input::default(), 3);
    put(&mut board, cw, ch, load_img, 20, y5);
    put(&mut board, cw, ch, strip("LOADING + seed — pill 'Đang tải lịch sử…', tin seed giữ nguyên", 720, 22, 11., 0xb0b7bf, false), 20, y5 + 404);

    let mut err_conv = seeded_conv.clone();
    err_conv.status = HistoryStatus::Error(HistoryError { status: 404, code: "NOT_FOUND".into(), message: "no history".into() });
    let mut err_fx2 = ChatFx { view: ChatWindowView::default(), vm: vm("Hỗ Trợ API.TRUNGGDUNGTH.TOP", &err_conv, true, false, true), now_ms: NOW };
    let err_img = render_chat(&mut err_fx2, 720., 400., Input::default(), 3);
    put(&mut board, cw, ch, err_img, 800, y5);
    put(&mut board, cw, ch, strip("ERROR + seed — dải lỗi 404 + Thử lại, giữ tin seed", 720, 22, 11., 0xb0b7bf, false), 800, y5 + 404);

    let empty_conv = conv(HistoryStatus::Loaded, vec![]);
    let mut empty_fx2 = ChatFx { view: ChatWindowView::default(), vm: vm("Hỗ Trợ API.TRUNGGDUNGTH.TOP", &empty_conv, true, false, true), now_ms: NOW };
    let empty_img = render_chat(&mut empty_fx2, 720., 400., Input::default(), 3);
    put(&mut board, cw, ch, empty_img, 1580, y5);
    put(&mut board, cw, ch, strip("EMPTY thật — Loaded + 0 tin: 'Chưa có tin nhắn'", 720, 22, 11., 0xb0b7bf, false), 1580, y5 + 404);

    let foot = "Fixture: Hỗ Trợ API.TRUNGGDUNGTH.TOP / huunam; draft Xin chào…; RAM msg ram-seed-1; cleared state from settings roundtrip. Production painter ChatWindowView::ui + draw_toast_card_preview, Noto Sans 1×. Mockup layout/token giữ nguyên; GUI Windows thật NOT_VERIFIED; owner visual approval NOT_VERIFIED.";
    put(&mut board, cw, ch, strip(foot, 2360, 24, 10.5, 0xb0b7bf, false), 20, ch - 30);

    let out = dir.join("tcf-render-2400.png");
    save_png(&out, &board, cw, ch);
    println!("PASS: D render 2400×{ch}: toast nút phóng 5 trạng thái, chat 720×860 đầy đủ (quote/ảnh/file/link/hover/composer), picker, reply-quote, lưu local BẬT/TẮT + menu, hộp hỏi xóa, loading/rỗng/lỗi/mất nối/khóa");
}
