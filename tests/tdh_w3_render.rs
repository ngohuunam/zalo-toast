//! tdh-w3 visual gate render: production CPUI chat painter + real button/token
//! states, download chips, and a zoomed "Thu ve toast" vector icon.
#![allow(dead_code)]
pub use zrust_notify_cpui::chat_history;
pub use zrust_notify_cpui::chat_history::{
    ConversationHistory, HistoryMedia, HistoryMessage, HistoryStatus,
};
pub use zrust_notify_cpui::chat_persist;
pub use zrust_notify_cpui::chatwindow;
#[path = "../src/chatwindow_cpui.rs"]
mod chatwindow_cpui;

use chatwindow::{
    ChatMediaDownloadState, ChatVm, StreamLink,
};
use chatwindow_cpui::{draw_toast_card_preview, Action, ChatWindowView};
use cpui::{App, Color, Context, Font, FontSet, FontSpec, Offscreen, Rect, Theme, Ui};
use std::collections::HashMap;
use std::path::Path;

const NOW: i64 = 1_797_739_200_000;

fn msg(id: &str, name: &str, text: &str, is_self: bool) -> HistoryMessage {
    HistoryMessage {
        msg_id: id.into(),
        cli_msg_id: String::new(),
        ts: NOW,
        text: text.into(),
        sender_name: name.into(),
        from_uid: if is_self { "me" } else { "u1" }.into(),
        is_self,
        is_group: true,
        msg_type: "text".into(),
        media: None,
        deleted: false,
        is_action: false,
        source: "history".into(),
        quote: None,
    }
}

fn media_msg(id: &str, typ: &str, href: &str) -> HistoryMessage {
    let mut m = msg(id, "Nhung", "", false);
    m.msg_type = typ.into();
    m.media = Some(HistoryMedia {
        href: href.into(),
        thumb: String::new(),
        width: 1200,
        height: 800,
    });
    m
}

fn history(msgs: Vec<HistoryMessage>) -> ConversationHistory {
    let mut c = ConversationHistory::default();
    c.status = HistoryStatus::Loaded;
    c.loaded_once = true;
    c.exhausted = true;
    c.messages = msgs;
    c
}

fn main_msgs() -> Vec<HistoryMessage> {
    vec![
        msg("m0", "Lan", "Chị gửi bảng giá tháng này giúp em nhé", false),
        media_msg("m1", "image", "https://cdn.example/locked-photo.jpg?sig=synthetic"),
        media_msg("m2", "file", "https://cdn.example/bao-cao.pdf"),
        msg("m3", "", "Dạ em nhận rồi, em theo dõi ngay", true),
    ]
}

struct ChatFx {
    vm: ChatVm,
    view: ChatWindowView,
}
impl App for ChatFx {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.view.ui(ui, &self.vm, NOW);
    }
}

fn offscreen(w: f32, h: f32) -> (Offscreen, Context) {
    let mut fonts = FontSet::default();
    fonts.ui = vec![FontSpec::Name("Noto Sans".into())];
    let target = Offscreen::with_fonts(w, h, 1., &fonts).unwrap();
    let mut theme = Theme::dark();
    theme.motion = 0.;
    (target, Context::new(theme))
}

struct Inp {
    pointer: Option<(f32, f32)>,
    down: bool,
    pressed: bool,
}

fn render_chat(vm: ChatVm, view: ChatWindowView, input: Inp) -> (Vec<u32>, u32, u32) {
    let (mut target, mut ctx) = offscreen(720., 860.);
    let mut fx = ChatFx { vm, view };
    for _ in 0..3 {
        ctx.input.pointer = input.pointer;
        ctx.input.down = input.down;
        ctx.input.pressed = input.pressed;
        ctx.input.released = false;
        ctx.frame(&mut target, &mut fx);
        ctx.input.pressed = false;
    }
    let s = target.snapshot();
    (s.pixels.to_vec(), s.width, s.height)
}

fn vm_for(connected: bool, msgs: Vec<HistoryMessage>) -> ChatVm {
    let c = history(msgs);
    let link = if connected { StreamLink::Connected } else { StreamLink::Offline };
    ChatVm::from_history("acc", "conv", "Nhóm Khách Hàng", &c, connected, false, true)
        .with_link_state(link)
        .with_storage(4, 4096)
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
            let f = if bold { Font::ui(size).bold() } else { Font::ui(size) };
            p.text(f, (10., 4.), &text, Color::hex(color));
        });
    }
}

fn strip(text: &str, w: u32, h: u32, size: f32, color: u32, bold: bool) -> (Vec<u32>, u32, u32) {
    let (mut target, mut ctx) = offscreen(w as f32, h as f32);
    let mut fx = TextFx { text: text.into(), w, h, size, color, bold };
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

fn put(dst: &mut [u32], cw: u32, ch: u32, p: &(Vec<u32>, u32, u32), x: u32, y: u32) {
    blit(dst, cw, ch, &p.0, p.1, p.2, x, y);
}

fn crop(src: &(Vec<u32>, u32, u32), x0: u32, y0: u32, w: u32, h: u32) -> (Vec<u32>, u32, u32) {
    let mut out = vec![0u32; (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            out[(y * w + x) as usize] = src.0[((y0 + y) * src.1 + (x0 + x)) as usize];
        }
    }
    (out, w, h)
}

fn scale_nearest(src: &(Vec<u32>, u32, u32), k: u32) -> (Vec<u32>, u32, u32) {
    let (w, h) = (src.1 * k, src.2 * k);
    let mut out = vec![0u32; (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            out[(y * w + x) as usize] = src.0[((y / k) * src.1 + (x / k)) as usize];
        }
    }
    (out, w, h)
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
fn tdh_w3_render_2400() {
    let dir = std::env::var("TDH_W3_RENDER_DIR").unwrap_or_else(|_| "../results".into());
    let dir = std::path::Path::new(&dir);
    let cw = 2400u32;
    let ch = 1380u32;
    let mut board = vec![0x0b0d0fu32; (cw * ch) as usize];

    put(&mut board, cw, ch, &strip(
        "Zalo Toast tdh-w3 — cửa sổ chat đã nối / mất nối · button states · chip tải · icon Thu về toast",
        cw, 34, 14., 0x79f1d9, true,
    ), 0, 8);
    put(&mut board, cw, ch, &strip(
        "Production painter chatwindow_cpui::ChatWindowView::ui (720×860, Noto Sans 1×) · tokens mockup #141416/#232327/#2C2C31/#214B44/#28685D/#1F2023 · GUI Windows thật NOT_VERIFIED",
        cw, 26, 11., 0xb0b7bf, false,
    ), 0, 42);

    // Two full production chat windows: connected and offline.
    let connected = render_chat(
        vm_for(true, main_msgs()),
        ChatWindowView::default(),
        Inp { pointer: None, down: false, pressed: false },
    );
    let offline = render_chat(
        vm_for(false, main_msgs()),
        ChatWindowView::default(),
        Inp { pointer: None, down: false, pressed: false },
    );
    put(&mut board, cw, ch, &strip(
        "1) ĐÃ NỐI — header chấm xanh, chips ảnh/file (icon vector + Tải), composer Gửi disabled (draft rỗng)",
        740, 24, 11.5, 0x79f1d9, true,
    ), 20, 80);
    put(&mut board, cw, ch, &connected, 20, 106);
    put(&mut board, cw, ch, &strip(
        "2) MẤT NỐI — banner vàng giữ lịch sử RAM",
        740, 24, 11.5, 0xfde68a, true,
    ), 760, 80);
    put(&mut board, cw, ch, &offline, 760, 106);

    // Right column: explicit button state header strips.
    let header_default = crop(&connected, 0, 0, 720, 64);
    let save_hover = render_chat(
        vm_for(true, main_msgs()), ChatWindowView::default(),
        Inp { pointer: Some((394., 32.)), down: false, pressed: false },
    );
    let save_press = render_chat(
        vm_for(true, main_msgs()), ChatWindowView::default(),
        Inp { pointer: Some((394., 32.)), down: true, pressed: true },
    );
    let mut focus_view = ChatWindowView::default();
    focus_view.set_focus(Some(Action::Minimize));
    let minimize_focus = render_chat(
        vm_for(true, main_msgs()), focus_view,
        Inp { pointer: None, down: false, pressed: false },
    );
    let mut menu_view = ChatWindowView::default();
    menu_view.menu_open = true;
    let disabled_menu = render_chat(
        ChatVm::from_history("acc", "conv", "Nhóm Khách Hàng", &history(main_msgs()), true, false, true)
            .with_link_state(StreamLink::Connected)
            .with_storage(0, 0),
        menu_view,
        Inp { pointer: None, down: false, pressed: false },
    );

    let mut y = 80u32;
    put(&mut board, cw, ch, &strip("3) BUTTON STATES — header default", 820, 22, 11.5, 0x79f1d9, true), 1500, y); y += 24;
    put(&mut board, cw, ch, &header_default, 1500, y); y += 68;
    put(&mut board, cw, ch, &strip("hover: Lưu local (#2C2C31 + viền teal)", 820, 22, 11.5, 0x79f1d9, true), 1500, y); y += 24;
    put(&mut board, cw, ch, &crop(&save_hover, 0, 0, 720, 64), 1500, y); y += 68;
    put(&mut board, cw, ch, &strip("press: Lưu local (#28685D)", 820, 22, 11.5, 0x79f1d9, true), 1500, y); y += 24;
    put(&mut board, cw, ch, &crop(&save_press, 0, 0, 720, 64), 1500, y); y += 68;
    put(&mut board, cw, ch, &strip("focus-visible: Thu về toast (ring teal 2px + icon teal)", 820, 22, 11.5, 0x79f1d9, true), 1500, y); y += 24;
    put(&mut board, cw, ch, &crop(&minimize_focus, 0, 0, 720, 64), 1500, y); y += 68;
    put(&mut board, cw, ch, &strip("disabled: menu Xóa dữ liệu đã lưu (0 tin, #1F2023/#9AA2AB)", 820, 22, 11.5, 0x79f1d9, true), 1500, y); y += 24;
    put(&mut board, cw, ch, &crop(&disabled_menu, 0, 0, 720, 192), 1500, y); y += 196;

    // Download chip states window (idle/loading/failed/disabled + keyboard focus on first).
    let chip_msgs = vec![
        media_msg("c0", "image", "https://cdn.example/idle.jpg"),
        media_msg("c1", "image", "https://cdn.example/loading.jpg"),
        media_msg("c2", "image", "https://cdn.example/failed.jpg"),
        media_msg("c3", "image", "https://cdn.example/disabled.jpg"),
    ];
    let mut chip_map = HashMap::new();
    chip_map.insert(1, ChatMediaDownloadState::Loading);
    chip_map.insert(2, ChatMediaDownloadState::Failed("HTTP 500".into()));
    chip_map.insert(3, ChatMediaDownloadState::Disabled("Không có liên kết tải".into()));
    let chip_vm = ChatVm::from_history(
        "acc", "conv", "Nhóm Khách Hàng", &history(chip_msgs), true, false, true,
    )
    .with_link_state(StreamLink::Connected)
    .with_media_downloads(chip_map);
    let mut chip_view = ChatWindowView::default();
    chip_view.set_focus(Some(Action::Download(0)));
    let chip_img = render_chat(
        chip_vm, chip_view,
        Inp { pointer: None, down: false, pressed: false },
    );
    put(&mut board, cw, ch, &strip(
        "4) CHIP TẢI — idle (focus ring) · Đang tải… · Thử lại (lỗi) · Thiếu link (disabled)",
        820, 22, 11.5, 0x79f1d9, true,
    ), 1500, y); y += 24;
    put(&mut board, cw, ch, &crop(&chip_img, 0, 64, 720, 360), 1500, y);

    // Zoomed icon (actual production 1x header pixels, 6x nearest) at bottom-right.
    let icon_1x = crop(&connected, 476, 16, 132, 32);
    let icon_zoom_small = crop(&connected, 476, 16, 44, 32);
    let icon_zoom = scale_nearest(&icon_zoom_small, 5);
    put(&mut board, cw, ch, &strip(
        "5) ICON THU VỀ TOAST phóng to 5× (từ pixel thật 1x: ô 24×24, viewBox 24×24, nét 1.75)",
        820, 22, 11.5, 0x79f1d9, true,
    ), 1500, 1160);
    put(&mut board, cw, ch, &icon_zoom, 1500, 1184);
    put(&mut board, cw, ch, &icon_1x, 1740, 1192);

    let out = dir.join("tdh-render-2400.png");
    save_png(&out, &board, cw, ch);
    assert_eq!(cw, 2400);
}
