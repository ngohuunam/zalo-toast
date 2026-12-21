//! Tray-dot render proof (headless, Linux offscreen, 2400px wide): four
//! connection states drawn with the embedded production artwork decoder
//! (`src/app_icon.rs::connection_icon_rgba`) enlarged to 256px plus the real
//! 32px tray bitmap, each with its state label and tooltip sample.
//! Gated by TRAY_RENDER_DIR (writes ttd-render-2400.png there).
#[path = "../src/app_icon.rs"]
mod app_icon;

use app_icon::{connection_icon_rgba, ConnectionIcon};
use cpui::{App, Color, Context, Font, FontSet, FontSpec, Offscreen, Rect, Theme, Ui};
use std::path::Path;
use zrust_notify_cpui::conn_status::{tray_tooltip, ConnState};

const APP_TITLE: &str = concat!("Zalo Toast v", env!("CARGO_PKG_VERSION"));

fn offscreen(w: f32, h: f32) -> (Offscreen, Context) {
    let mut fonts = FontSet::default();
    fonts.ui = vec![FontSpec::Name("Noto Sans".into())];
    let target = Offscreen::with_fonts(w, h, 1., &fonts).unwrap();
    let mut theme = Theme::dark();
    theme.motion = 0.;
    (target, Context::new(theme))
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

fn strip(text: &str, w: u32, h: u32, size: f32, color: u32, bold: bool) -> image::RgbaImage {
    let (mut target, mut ctx) = offscreen(w as f32, h as f32);
    let mut fx = TextFx { text: text.to_string(), w, h, size, color, bold };
    for _ in 0..2 {
        ctx.frame(&mut target, &mut fx);
    }
    let s = target.snapshot();
    let bytes: Vec<u8> = s
        .pixels
        .iter()
        .flat_map(|px| [((px >> 16) & 255) as u8, ((px >> 8) & 255) as u8, (px & 255) as u8, 255])
        .collect();
    image::RgbaImage::from_raw(w, h, bytes).unwrap()
}

fn icon_image(icon: ConnectionIcon, size: u32) -> image::RgbaImage {
    let rgba = connection_icon_rgba(icon, size).unwrap();
    assert_eq!((rgba.width, rgba.height), (size, size));
    image::RgbaImage::from_raw(size, size, rgba.rgba).unwrap()
}

fn icon_for(state: ConnState) -> ConnectionIcon {
    match state {
        ConnState::Connected => ConnectionIcon::Green,
        ConnState::Connecting => ConnectionIcon::Yellow,
        ConnState::Disconnected => ConnectionIcon::Red,
        ConnState::Off => ConnectionIcon::Gray,
    }
}

#[test]
fn tray_render_four_states_2400() {
    let Ok(dir) = std::env::var("TRAY_RENDER_DIR") else {
        eprintln!("TRAY_RENDER_DIR not set; skipping tray render proof");
        return;
    };
    let dir = Path::new(&dir);
    std::fs::create_dir_all(dir).unwrap();

    let (w, h) = (2400u32, 760u32);
    let mut board = image::RgbaImage::from_pixel(w, h, image::Rgba([0x0b, 0x0d, 0x0f, 255]));
    image::imageops::overlay(
        &mut board,
        &strip(
            "TRAY — 4 trạng thái chấm màu · icon production (app_icon::connection_icon_rgba 256px + 32px thật)",
            2360,
            38,
            20.,
            0xf2f3f4,
            true,
        ),
        20,
        14,
    );
    image::imageops::overlay(
        &mut board,
        &strip(
            "Mỗi ô: icon 256px (phóng to chấm) + bitmap tray 32px thật + nhãn trạng thái chữ + tooltip production · GUI Windows thật NOT_VERIFIED",
            2360,
            26,
            12.,
            0xb0b7bf,
            false,
        ),
        20,
        54,
    );

    let cell_w = 570u32;
    let margin = 30u32;
    let gap = 20u32;
    let mut samples = Vec::new();
    for (i, state) in ConnState::ALL.iter().copied().enumerate() {
        let x = margin + i as u32 * (cell_w + gap);
        let icon = icon_for(state);
        // Enlarged 256px production decode; centre dot lands at (0.79, 0.20).
        let big = icon_image(icon, 256);
        let dot_x = (0.79 * 256.0) as u32;
        let dot_y = (0.20 * 256.0) as u32;
        let px = big.get_pixel(dot_x, dot_y).0;
        let (ring, fill) = icon.dot_rgb();
        assert_eq!([px[0], px[1], px[2]], fill, "dot centre must match {icon:?} fill");
        samples.push((state, dot_x, dot_y, [px[0], px[1], px[2]], ring, x));

        let card = image::RgbaImage::from_pixel(cell_w, 470, image::Rgba([0x14, 0x16, 0x19, 255]));
        image::imageops::overlay(&mut board, &card, x as i64, 96);
        // Card border.
        let border = image::Rgba([0x2a, 0x2e, 0x35, 255]);
        for bx in 0..cell_w {
            board.put_pixel(x + bx, 96, border);
            board.put_pixel(x + bx, 96 + 469, border);
        }
        for by in 0..470 {
            board.put_pixel(x, 96 + by, border);
            board.put_pixel(x + cell_w - 1, 96 + by, border);
        }
        image::imageops::overlay(&mut board, &big, (x + 32) as i64, 126);
        let small = icon_image(icon, 32);
        image::imageops::overlay(&mut board, &small, (x + 330) as i64, 138);
        let label = format!("{} ({})", state.label_vi(), state.color_vi());
        image::imageops::overlay(
            &mut board,
            &strip(&label, cell_w - 60, 40, 22., 0xf2f3f4, true),
            (x + 32) as i64,
            400,
        );
        let tooltip = format!("Tooltip: {}", tray_tooltip(APP_TITLE, state, None));
        image::imageops::overlay(
            &mut board,
            &strip(&tooltip, cell_w - 60, 30, 14., 0x79f1d9, false),
            (x + 32) as i64,
            448,
        );
        let tooltip2 = format!("Tooltip (notif bật): {}", tray_tooltip(APP_TITLE, state, Some(true)));
        image::imageops::overlay(
            &mut board,
            &strip(&tooltip2, cell_w - 60, 26, 12., 0xb0b7bf, false),
            (x + 32) as i64,
            486,
        );
    }
    let out = dir.join("ttd-render-2400.png");
    board.save(&out).unwrap();
    println!("wrote {} {w}x{h}", out.display());
    for (state, dx, dy, rgb, ring, x) in samples {
        println!(
            "PIXEL {} @({dx},{dy}) RGB={},{},{} ring={:?} cell_x={x}",
            state.label_vi(),
            rgb[0],
            rgb[1],
            rgb[2],
            ring
        );
    }
}
