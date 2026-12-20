//! B1 render proof (headless, Linux offscreen): production expand-button painter
//! + production `ChatWindowView::ui` for toast/chat states. Gated by B1_RENDER_DIR.
#![allow(dead_code)]
pub use zrust_notify_cpui::chat_history;
pub use zrust_notify_cpui::chat_history::{
    ConversationHistory, HistoryError, HistoryMessage, HistoryStatus,
};
pub use zrust_notify_cpui::chat_persist;
pub use zrust_notify_cpui::chatwindow;
#[path = "../src/chatwindow_cpui.rs"]
mod chatwindow_cpui;

use chatwindow::ChatVm;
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

fn messages() -> Vec<HistoryMessage> {
    vec![
        msg("m1", NOW - DAY - 7_200_000, "u1", "Nhung", "Chốt đơn sáng nay chị nhé", false),
        msg("m2", NOW - DAY - 7_140_000, "u1", "Nhung", "Em gửi bảng giá sau", false),
        msg("m3", NOW - 3_600_000, "u1", "Nhung", "Nay tôi báo đơn khách đi hết, khách không nt khiếu nại", false),
        msg("m4", NOW - 3_540_000, "u1", "Nhung", "xíu tôi live hộ cái nào khách lấy cái đó, y2k y2k", false),
        msg("m5", NOW - 3_480_000, "me", "", "Ok chị, em theo dõi giúp", true),
        msg("m6", NOW - 3_420_000, "u1", "Nhung", "[Ảnh] ⬇ tải · bấm xem lớn", false),
        msg("m7", NOW - 3_360_000, "u2", "Minh", "https://zalo.me/g/abc123", false),
        msg("m8", NOW - 3_300_000, "me", "", "Dạ em cảm ơn chị", true),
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

fn vm(
    title: &str,
    c: &ConversationHistory,
    connected: bool,
    save_local: bool,
    can_reply: bool,
) -> ChatVm {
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

fn render_chat(
    fx: &mut ChatFx,
    w: f32,
    h: f32,
    input: Input,
    frames: usize,
) -> (Vec<u32>, u32, u32) {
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

fn render_badge_panel() -> (Vec<u32>, u32, u32) {
    let all = messages();
    let mut c = conv(HistoryStatus::Loaded, all[..4].to_vec());
    c.loaded_once = true;
    let mut fx = ChatFx {
        view: ChatWindowView::default(),
        vm: vm("Nhà Nhung", &c, false, false, true),
        now_ms: NOW,
    };
    let (mut target, mut ctx) = offscreen(720., 440.);
    for _ in 0..2 {
        ctx.frame(&mut target, &mut fx);
    }
    // Cuộn lên trên rồi để 2 tin SSE mới vào: badge "2 tin mới ↓", không nhảy scroll.
    fx.view.scroll.scroll_to(0.0);
    fx.view.set_focus(Some(Action::JumpToBottom));
    fx.vm.messages.push(all[4].clone());
    fx.vm.messages.push(all[5].clone());
    for _ in 0..2 {
        ctx.frame(&mut target, &mut fx);
    }
    assert!(fx.view.scroll.show_new_badge(), "badge phải hiện khi đang cuộn trên");
    assert_eq!(fx.view.scroll.badge_label(), "2 tin mới ↓");
    let s = target.snapshot();
    (s.pixels.to_vec(), s.width, s.height)
}

struct ToastFx {
    hover: bool,
    pressed: bool,
    focused: bool,
    faded: bool,
}

impl App for ToastFx {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let (hover, pressed, focused, faded) =
            (self.hover, self.pressed, self.focused, self.faded);
        ui.canvas(660, 120).paint(|p| {
            p.rect(Rect::new(0., 0., 660., 120.), Color::hex(0x0b0d0f));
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
        let (text, size, color, bold) = (
            self.text.clone(),
            self.size,
            self.color,
            self.bold,
        );
        ui.canvas(w as i32, h as i32).paint(|p| {
            p.rect(
                Rect::new(0., 0., w as f32, h as f32),
                Color::hex(0x0b0d0f),
            );
            let font = if bold { Font::ui(size).bold() } else { Font::ui(size) };
            p.text(font, (10., 4.), &text, Color::hex(color));
        });
    }
}

fn strip(text: &str, w: u32, h: u32, size: f32, color: u32, bold: bool) -> (Vec<u32>, u32, u32) {
    let (mut target, mut ctx) = offscreen(w as f32, h as f32);
    let mut fx = TextFx {
        text: text.to_string(),
        w,
        h,
        size,
        color,
        bold,
    };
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
        .flat_map(|px| {
            [
                ((px >> 16) & 255) as u8,
                ((px >> 8) & 255) as u8,
                (px & 255) as u8,
                255,
            ]
        })
        .collect();
    image::save_buffer(path, &bytes, w, h, image::ColorType::Rgba8).unwrap();
    println!("wrote {} {}x{}", path.display(), w, h);
}

#[test]
fn b1_render_proof() {
    let Ok(dir) = std::env::var("B1_RENDER_DIR") else {
        eprintln!("B1_RENDER_DIR not set; skipping B1 render proof");
        return;
    };
    let dir = Path::new(&dir);
    let cw = 2400u32;
    let ch = 3030u32;
    let mut board = vec![0x0b0d0fu32; (cw * ch) as usize];

    let title = "B1 — Toast nút phóng 22×22 (icon 16) + cửa sổ chat CPUI 720×860 — render thật headless";
    put(&mut board, cw, ch, strip(title, 2360, 36, 20., 0x79f1d9, true), 20, 10);
    let sub = "Production painter (chatwindow_cpui::ChatWindowView + draw_expand_button) · Noto Sans 1× · so mockup results/chatwindow-mockup-2400.png · GUI Windows thật NOT_VERIFIED";
    put(&mut board, cw, ch, strip(sub, 2360, 24, 12., 0xb0b7bf, false), 20, 46);

    // ----- Cột 1: toast cards, nút phóng giữa ghim và × -----
    let c1 = "1. Toast — nút phóng 22×22 (icon 16) giữa ghim và ×: normal/hover/pressed/faded/focus";
    put(&mut board, cw, ch, strip(c1, 680, 26, 13., 0x79f1d9, true), 20, 82);
    let toast_states = [
        ("Normal — icon trắng, không giãn thẻ/không wrap header", false, false, false, false),
        ("Hover — overlay sáng, icon teal (tooltip \"Mở cửa sổ chat\")", true, false, false, false),
        ("Pressed — overlay teal", false, true, false, false),
        ("Faded — mờ theo thẻ faded (alpha 0.42)", false, false, false, true),
        ("Focus — viền teal, icon/label không bị che", false, false, true, false),
    ];
    for (i, (cap, hover, pressed, focused, faded)) in toast_states.iter().enumerate() {
        let y = 116 + i as u32 * 150;
        let card = render_toast(*hover, *pressed, *focused, *faded);
        put(&mut board, cw, ch, card, 20, y);
        put(&mut board, cw, ch, strip(cap, 660, 24, 11., 0xb0b7bf, false), 20, y + 120);
    }

    // ----- Cột 2: cửa sổ chat chính 720×860 + hover/focus -----
    let c2 = "2. Cửa sổ chat 720×860 — header/list/phân cách ngày/gom người gửi/composer placeholder";
    put(&mut board, cw, ch, strip(c2, 720, 26, 12.5, 0x79f1d9, true), 730, 82);

    let ready = conv(HistoryStatus::Loaded, messages());
    let mut main_view = ChatWindowView::default();
    main_view.save_local = true; // mockup: "Lưu local: BẬT" (chưa ghi đĩa — chặng C)
    let mut main_fx = ChatFx {
        view: main_view,
        vm: vm("Nhà Nhung", &ready, true, true, true),
        now_ms: NOW,
    };
    let main = render_chat(&mut main_fx, 720., 860., Input::default(), 3);
    put(&mut board, cw, ch, main, 730, 116);
    let cap2 = "READY 720×860 · mở ở đuôi · nhãn gửi trong bong bóng · link teal · composer placeholder + Gửi disabled (B2)";
    put(&mut board, cw, ch, strip(cap2, 720, 24, 11., 0xb0b7bf, false), 730, 980);

    let small = conv(HistoryStatus::Loaded, messages()[2..5].to_vec());
    let mut hover_view = ChatWindowView::default();
    hover_view.set_focus(Some(Action::Minimize));
    let mut hover_fx = ChatFx {
        view: hover_view,
        vm: vm("Nhà Nhung", &small, true, false, true),
        now_ms: NOW,
    };
    // Hover Lưu local (center 394,32) + focus Thu về toast (min 476..608).
    let hover_in = Input {
        pointer: Some((394., 32.)),
        ..Default::default()
    };
    let hover = render_chat(&mut hover_fx, 720., 440., hover_in, 3);
    assert_eq!(hover_fx.view.hover, Some(Action::ToggleSave));
    put(&mut board, cw, ch, hover, 730, 1012);
    put(
        &mut board,
        cw,
        ch,
        strip(
            "Hover [Lưu local: TẮT] + focus [Thu về toast] — viền focus không che chữ; Lưu local chưa ghi đĩa",
            720,
            24,
            11.,
            0xb0b7bf,
            false,
        ),
        730,
        1454,
    );

    // ----- Cột 3: các trạng thái -----
    let c3 = "3. Trạng thái — loading 5 dòng · rỗng · lỗi+Thử lại · mất nối+badge · khóa+hover/pressed";
    put(&mut board, cw, ch, strip(c3, 720, 26, 12.5, 0x79f1d9, true), 1480, 82);

    // (a) Loading skeleton 5 dòng.
    let mut loading_fx = ChatFx {
        view: ChatWindowView::default(),
        vm: vm(
            "Nhà Nhung",
            &conv(HistoryStatus::Loading, vec![]),
            true,
            false,
            true,
        ),
        now_ms: NOW,
    };
    let loading = render_chat(&mut loading_fx, 720., 440., Input::default(), 3);
    put(&mut board, cw, ch, loading, 1480, 116);
    put(&mut board, cw, ch, strip("Loading — skeleton 5 dòng (status Loading, chưa có tin)", 720, 24, 11., 0xb0b7bf, false), 1480, 556);

    // (b) Empty.
    let mut empty_fx = ChatFx {
        view: ChatWindowView::default(),
        vm: vm(
            "Nhà Nhung",
            &conv(HistoryStatus::Loaded, vec![]),
            true,
            false,
            true,
        ),
        now_ms: NOW,
    };
    let empty = render_chat(&mut empty_fx, 720., 440., Input::default(), 3);
    put(&mut board, cw, ch, empty, 1480, 590);
    put(&mut board, cw, ch, strip("Rỗng — \"Chưa có tin nhắn\" (status Loaded, 0 tin)", 720, 24, 11., 0xb0b7bf, false), 1480, 1030);

    // (c) Error node + Thử lại (focus).
    let err = HistoryError {
        status: 404,
        code: "not_found".into(),
        message: "route /v1/history trả 404".into(),
    };
    let mut err_view = ChatWindowView::default();
    err_view.set_focus(Some(Action::Retry));
    let mut err_fx = ChatFx {
        view: err_view,
        vm: vm(
            "Nhà Nhung",
            &conv(HistoryStatus::Error(err), vec![]),
            true,
            false,
            true,
        ),
        now_ms: NOW,
    };
    let error = render_chat(&mut err_fx, 720., 440., Input::default(), 3);
    put(&mut board, cw, ch, error, 1480, 1064);
    put(
        &mut board,
        cw,
        ch,
        strip(
            "Lỗi node 404 + [Thử lại] (focus ring teal) — giữ RAM nếu đã có, không bịa dữ liệu",
            720,
            24,
            11.,
            0xb0b7bf,
            false,
        ),
        1480,
        1504,
    );

    // (d) Offline banner + RAM + badge "2 tin mới ↓".
    let badge = render_badge_panel();
    put(&mut board, cw, ch, badge, 1480, 1538);
    put(
        &mut board,
        cw,
        ch,
        strip(
            "Mất nối — banner vàng vẫn xem RAM; SSE mới chèn cuối không nhảy scroll, badge \"2 tin mới ↓\" (focus)",
            720,
            24,
            11.,
            0xb0b7bf,
            false,
        ),
        1480,
        1978,
    );

    // (e) Locked (can_reply=false) + focus Minimize + pressed Close.
    let locked_view = {
        let mut v = ChatWindowView::default();
        v.set_focus(Some(Action::Minimize));
        v
    };
    let mut locked_fx = ChatFx {
        view: locked_view,
        vm: vm(
            "Nhóm Dự án",
            &conv(HistoryStatus::Loaded, messages()[2..4].to_vec()),
            true,
            false,
            false,
        ),
        now_ms: NOW,
    };
    // Close nằm phải cùng: x 616..700, y 16..48 → center (658, 32); pressed.
    let press_in = Input {
        pointer: Some((658., 32.)),
        down: true,
        pressed: true,
        released: false,
    };
    let locked = render_chat(&mut locked_fx, 720., 440., press_in, 3);
    assert_eq!(locked_fx.view.hover, Some(Action::Close));
    put(&mut board, cw, ch, locked, 1480, 2012);
    put(
        &mut board,
        cw,
        ch,
        strip(
            "Khóa (can_reply=false) — icon khóa cạnh tên + ẩn composer, dòng lý do; focus Thu về toast + pressed × Tắt",
            720,
            24,
            11.,
            0xb0b7bf,
            false,
        ),
        1480,
        2452,
    );

    let foot = "Ghi chú: Lưu local chỉ là trạng thái vẽ (chưa ghi đĩa — chặng C); Gửi disabled vì composer gửi thật là chặng B2; text/media đầy đủ hình ảnh/file là B2. Render từ production ChatWindowView::ui + draw_expand_button.";
    put(&mut board, cw, ch, strip(foot, 2360, 24, 11., 0xb0b7bf, false), 20, 2498);

    let out = dir.join("b1-render-2400.png");
    save_png(&out, &board, cw, ch);
    println!(
        "PASS: B1 render 2400×{ch}; toast states normal/hover/pressed/faded/focus; chat 720×860 ready; states loading/empty/error/offline+badge/locked; hover/focus/pressed"
    );
}
