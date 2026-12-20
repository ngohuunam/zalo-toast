//! C render proof (headless, Linux offscreen): production painter
//! `ChatWindowView::ui` cho toggle Lưu local BẬT/TẮT, tooltip lưu văn bản,
//! menu cửa sổ + dung lượng/số tin đã lưu, hộp hỏi "Xóa luôn dữ liệu đã lưu?"
//! và trạng thái đọc file offline. Gated by C_RENDER_DIR (hoặc B2_RENDER_DIR).
#![allow(dead_code)]
pub use zrust_notify_cpui::chat_history;
pub use zrust_notify_cpui::chat_history::{
    ConversationHistory, HistoryMedia, HistoryMessage, HistoryStatus, Quote,
};
pub use zrust_notify_cpui::chat_persist;
pub use zrust_notify_cpui::chatwindow;
#[path = "../src/chatwindow_cpui.rs"]
mod chatwindow_cpui;

use chatwindow::ChatVm;
use chatwindow_cpui::{Action, ChatWindowView};
use cpui::{App, Color, Context, Font, FontSet, FontSpec, Offscreen, Rect, Theme, Ui};
use std::path::Path;

const NOW: i64 = 1_797_739_200_000;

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
        msg("m3", NOW - 3_600_000, "me", "", "Ok chị, em theo dõi giúp", true),
        msg("m4", NOW - 3_540_000, "u1", "Nhung", "Cảm ơn em", false),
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

#[test]
fn c_render_proof() {
    let dir = std::env::var("C_RENDER_DIR")
        .or_else(|_| std::env::var("B2_RENDER_DIR"))
        .or_else(|_| std::env::var("B1_RENDER_DIR"));
    let Ok(dir) = dir else {
        eprintln!("C_RENDER_DIR not set; skipping C render proof");
        return;
    };
    let dir = Path::new(&dir);
    let cw = 2400u32;
    let ch = 1940u32;
    let mut board = vec![0x0b0d0fu32; (cw * ch) as usize];
    let title = "C — Persist local opt-in: toggle BẬT/TẮT, tooltip lưu văn bản, menu dung lượng/số tin, hộp hỏi Xóa/Giữ, đọc file offline — render thật headless";
    put(&mut board, cw, ch, strip(title, 2360, 36, 20., 0x79f1d9, true), 20, 10);
    let sub = "Production painter (chatwindow_cpui::ChatWindowView::ui) · Noto Sans 1× · so mockup results/chatwindow-mockup-2400.png · JSONL %APPDATA%\\zalo-toast\\chat\\<account>\\<conv_id>.jsonl · GUI Windows thật NOT_VERIFIED";
    put(&mut board, cw, ch, strip(sub, 2360, 24, 12., 0xb0b7bf, false), 20, 46);

    let full = conv(HistoryStatus::Loaded, messages());
    let base = || ChatVm::from_history("acc", "conv", "Nhà Nhung", &full, true, true, true);

    // ===== Cột 1 (x=20): toggle BẬT + menu dung lượng · toggle TẮT + menu rỗng · tooltip =====
    let mut y = 86u32;
    put(
        &mut board, cw, ch,
        strip("1. Toggle Lưu local BẬT + menu cửa sổ (dung lượng/số tin đã lưu + nút Xóa dữ liệu đã lưu)", 720, 26, 12.5, 0x79f1d9, true),
        20, y,
    );
    y += 30;
    let mut view = ChatWindowView::default();
    view.menu_open = true;
    let mut fx = ChatFx {
        view,
        vm: base().with_storage(4, 1_876),
        now_ms: NOW,
    };
    let p = render_chat(&mut fx, 720., 520., Input::default(), 3);
    put(&mut board, cw, ch, p, 20, y);
    put(
        &mut board, cw, ch,
        strip("BẬT 720×520: header \"Lưu local: BẬT\" teal · menu mở \"Đã lưu: 4 tin · 1.8 KB\" + \"Xóa dữ liệu đã lưu\" + ghi chú không cloud/telemetry", 720, 22, 11., 0xb0b7bf, false),
        20, y + 520,
    );
    y += 558;

    let mut y2 = y;
    put(
        &mut board, cw, ch,
        strip("2. Toggle Lưu local TẮT + menu chưa có dữ liệu (nút Xóa disabled) — RAM-only mặc định", 720, 26, 12.5, 0x79f1d9, true),
        20, y2,
    );
    y2 += 30;
    let mut view = ChatWindowView::default();
    view.menu_open = true;
    let mut fx = ChatFx {
        view,
        vm: ChatVm::from_history("acc", "conv", "Nhà Nhung", &full, true, false, true)
            .with_storage(0, 0),
        now_ms: NOW,
    };
    let p = render_chat(&mut fx, 720., 520., Input::default(), 3);
    put(&mut board, cw, ch, p, 20, y2);
    put(
        &mut board, cw, ch,
        strip("TẮT 720×520: header \"Lưu local: TẮT\" · menu \"Chưa có dữ liệu đã lưu\" · nút Xóa mờ disabled — toggle tắt không ghi đĩa bất kỳ đâu", 720, 22, 11., 0xb0b7bf, false),
        20, y2 + 520,
    );
    y2 += 558;

    put(
        &mut board, cw, ch,
        strip("3. Hover [Lưu local] — tooltip \"Lưu dạng văn bản trên máy này — không cloud/telemetry\"", 720, 26, 12.5, 0x79f1d9, true),
        20, y2,
    );
    y2 += 30;
    let mut view = ChatWindowView::default();
    view.set_focus(Some(Action::ToggleSave));
    let mut fx = ChatFx {
        view,
        vm: ChatVm::from_history("acc", "conv", "Nhà Nhung", &full, true, false, true)
            .with_storage(0, 0),
        now_ms: NOW,
    };
    let p = render_chat(&mut fx, 720., 460., Input { pointer: Some((394., 32.)), ..Default::default() }, 3);
    assert_eq!(fx.view.hover, Some(Action::ToggleSave), "hover nút Lưu local phải nhận đúng rect");
    put(&mut board, cw, ch, p, 20, y2);
    put(
        &mut board, cw, ch,
        strip("Tooltip 720×460: hover/focus viền teal nút Lưu local + tooltip ngay dưới header ghi rõ lưu văn bản trần trên máy này", 720, 22, 11., 0xb0b7bf, false),
        20, y2 + 460,
    );

    // ===== Cột 2 (x=790): hộp hỏi xóa khi tắt toggle · menu dữ liệu lớn (5000 tin) =====
    let mut y3 = 86u32;
    put(
        &mut board, cw, ch,
        strip("4. Tắt toggle còn dữ liệu → hộp hỏi \"Xóa luôn dữ liệu đã lưu? [Xóa] [Giữ lại]\" (không xóa lén)", 720, 26, 12.5, 0x79f1d9, true),
        790, y3,
    );
    y3 += 30;
    let view = ChatWindowView::default();
    let mut fx = ChatFx {
        view,
        vm: ChatVm::from_history("acc", "conv", "Nhà Nhung", &full, true, false, true)
            .with_storage(5, 2_345)
            .with_delete_confirm(true),
        now_ms: NOW,
    };
    let p = render_chat(&mut fx, 720., 520., Input::default(), 3);
    put(&mut board, cw, ch, p, 790, y3);
    put(
        &mut board, cw, ch,
        strip("Hộp hỏi 720×520: overlay tối + dialog \"Xóa luôn dữ liệu đã lưu?\" · \"Đã lưu: 5 tin · 2.3 KB — thao tác không thể hoàn tác\" · nút [Xóa] đỏ + [Giữ lại] đứng cạnh", 720, 22, 11., 0xb0b7bf, false),
        790, y3 + 520,
    );
    y3 += 558;

    put(
        &mut board, cw, ch,
        strip("5. Menu với dữ liệu lớn (trần 5.000 tin/hội thoại): dung lượng MB + hover nút Xóa", 720, 26, 12.5, 0x79f1d9, true),
        790, y3,
    );
    y3 += 30;
    let mut view = ChatWindowView::default();
    view.menu_open = true;
    view.set_focus(Some(Action::DeleteStored));
    let mut fx = ChatFx {
        view,
        vm: ChatVm::from_history("acc", "conv", "Nhà Nhung", &full, true, true, true)
            .with_storage(5000, 2_500_000),
        now_ms: NOW,
    };
    let p = render_chat(&mut fx, 720., 520., Input::default(), 3);
    put(&mut board, cw, ch, p, 790, y3);
    put(
        &mut board, cw, ch,
        strip("Dữ liệu lớn 720×520: \"Đã lưu: 5000 tin · 2.4 MB\" (cắt cũ nhất khi vượt trần) · nút Xóa viền đỏ focus teal", 720, 22, 11., 0xb0b7bf, false),
        790, y3 + 520,
    );
    // ===== Cột 3 (x=1560): đọc file hiện ngay offline · xác nhận Xóa hover/focus =====
    let mut y4 = 86u32;
    put(
        &mut board, cw, ch,
        strip("6. Mở lại khi BẬT: đọc file hiện ngay (offline xem được) → fetch bù node khử trùng msg_id", 720, 26, 12.5, 0x79f1d9, true),
        1560, y4,
    );
    y4 += 30;
    let mut offline = ConversationHistory::default();
    offline.status = HistoryStatus::Error(cpui_error());
    offline.messages = messages();
    let view = ChatWindowView::default();
    let mut fx = ChatFx {
        view,
        vm: ChatVm::from_history("acc", "conv", "Nhà Nhung", &offline, false, true, true)
            .with_storage(4, 1_876),
        now_ms: NOW,
    };
    let p = render_chat(&mut fx, 720., 520., Input::default(), 3);
    put(&mut board, cw, ch, p, 1560, y4);
    put(
        &mut board, cw, ch,
        strip("Offline 720×520: banner vàng mất nối + danh sách tin từ file JSONL vẫn hiện đủ (4 tin), band lỗi + Thử lại giữ RAM đã đọc", 720, 22, 11., 0xb0b7bf, false),
        1560, y4 + 520,
    );
    y4 += 558;
    put(
        &mut board, cw, ch,
        strip("7. Hộp hỏi — trạng thái hover [Xóa] (đỏ) để phân biệt [Giữ lại] (thường)", 720, 26, 12.5, 0x79f1d9, true),
        1560, y4,
    );
    y4 += 30;
    let mut fx = ChatFx {
        view: ChatWindowView::default(),
        vm: ChatVm::from_history("acc", "conv", "Nhà Nhung", &full, true, false, true)
            .with_storage(5, 2_345)
            .with_delete_confirm(true),
        now_ms: NOW,
    };
    // Dialog 720×520: dialog x=(720-440)/2=140, y=(520-176)/2=172, 440×176;
    // del_btn x = 140+440-24-100-8-88 = 360..448, y=172+176-24-34=290..324.
    let p = render_chat(&mut fx, 720., 520., Input { pointer: Some((400., 306.)), ..Default::default() }, 3);
    put(&mut board, cw, ch, p, 1560, y4);
    put(
        &mut board, cw, ch,
        strip("Hover [Xóa] 720×520: nút Xóa đỏ đậm hơn khi hover, hit chọn đúng lựa chọn Xóa (không xóa lén khi chọn Giữ lại)", 720, 22, 11., 0xb0b7bf, false),
        1560, y4 + 520,
    );

    let foot = "C: RAM-only mặc định (toggle TẮT không tạo thư mục/file) · BẬT ghi JSONL %APPDATA%\\zalo-toast\\chat\\<account>\\<conv_id>.jsonl ngoài thư mục cài, append+fsync, dòng cụt cuối bị bỏ qua, trần 5000 tin cắt cũ nhất, chỉ metadata+href, file 0600 · test log results/c-tests.log · GUI Windows thật NOT_VERIFIED.";
    put(&mut board, cw, ch, strip(foot, 2360, 24, 11., 0xb0b7bf, false), 20, ch - 30);

    let out = dir.join("c-render-2400.png");
    save_png(&out, &board, cw, ch);
    println!("PASS: C render 2400×{ch} — toggle BẬT/TẮT, tooltip, menu dung lượng/số tin, hộp hỏi Xóa/Giữ, đọc file offline");
}

fn cpui_error() -> zrust_notify_cpui::chat_history::HistoryError {
    zrust_notify_cpui::chat_history::HistoryError {
        status: 0,
        code: "NETWORK".to_string(),
        message: "Không kết nối được node — đang xem file đã lưu".to_string(),
    }
}
