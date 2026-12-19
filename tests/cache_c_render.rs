//! cache-c render harness: production `PanelView::ui` offscreen, real `Directory`
//! states wired through the same host projection as `src/app.rs` (cache-b flags
//! refreshing/loaded). Uses the existing `tests/*_render.rs` pattern, no hand-drawn
//! mock. Writes one 2400px-wide composite + per-frame PNGs.
//!
//! Output dir: CACHE_C_RENDER_DIR (default ../results/cache-c-render).
pub use zrust_notify_cpui::contacts;
#[path = "../src/contacts_cpui.rs"]
mod contacts_cpui;

use contacts::{Directory, LoadErrorKind, LoadState, NodePage};
use contacts_cpui::PanelView;
use cpui::{App, Color, Context, FontSet, FontSpec, Offscreen, Theme, Ui};
use std::collections::HashSet;

const NOW_MS: i64 = 122_400_000;

struct Fixture {
    panel: PanelView,
    view: contacts::ContactsView,
    total: usize,
}
impl App for Fixture {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.panel.ui(ui, &self.view, self.total, NOW_MS);
    }
}

/// Same projection the host applies in `src/app.rs` (contacts_view flags).
fn fixture(dir: &Directory, pins: &HashSet<String>) -> Fixture {
    let view = dir.view("", pins, &|_| (false, false));
    let total = dir.search("").len();
    let status = dir.load_status_line();
    let failed = dir.page_failed();
    let loading = dir.is_loading();
    let empty = matches!(
        dir.empty_kind(),
        Some(contacts::EmptyKind::TrulyEmpty)
    );
    let refreshing = dir.refreshing();
    let loaded = !loading
        && !failed
        && (dir.loaded_any()
            || matches!(dir.load_state(), LoadState::Loaded | LoadState::Empty));
    let mut panel = PanelView::default();
    panel.sync_status = (!status.is_empty()).then_some(status);
    panel.loading = loading;
    panel.failed = failed;
    panel.empty = empty;
    panel.refreshing = refreshing;
    panel.loaded = loaded;
    Fixture {
        panel,
        view,
        total,
    }
}

const NAMES: [(&str, &str, u32); 12] = [
    ("Minh Thư", "Bạn: Hẹn gặp bạn chiều nay nhé!", 3),
    ("Nhóm Dự án", "Phương: Cả nhóm xem bản thiết kế mới nhé", 12),
    ("Hoàng Anh", "Mình đã gửi tài liệu cho bạn rồi.", 1),
    ("Lan Ngọc", "Cảm ơn bạn, hẹn gặp lại!", 0),
    ("Quốc Huy", "Ảnh đã được gửi thành công", 0),
    ("Bảo Trâm", "Đã nhận hàng, cảm ơn shop", 0),
    ("Gia Bảo", "Chốt đơn sáng mai nhé", 0),
    ("Khánh Linh", "Cuối tuần mình đi cà phê nhé?", 0),
    ("Thu Hà", "Mình xác nhận lịch họp ngày mai.", 0),
    ("Phương Thảo", "Tài liệu đã cập nhật bản mới.", 0),
    ("Đức Minh", "Mai gặp ở văn phòng nhé.", 0),
    ("Ngọc Anh", "Cần gì cứ nhắn mình.", 0),
];

fn page_items(n: usize) -> NodePage {
    let items: Vec<serde_json::Value> = NAMES
        .iter()
        .take(n)
        .enumerate()
        .map(|(i, (name, preview, unread))| {
            serde_json::json!({
                "conv_id": format!("c{i}"),
                "thread": if i == 1 { "group" } else { "user" },
                "name": name,
                "unread_count": unread,
                "last_message": { "text": preview, "ts": NOW_MS - i as i64 * 3_600_000 }
            })
        })
        .collect();
    NodePage::parse(&serde_json::json!({ "items": items, "next_cursor": null })).unwrap()
}

fn loaded_dir(gen: u64) -> Directory {
    let mut d = Directory::default();
    assert!(d.start_load(gen, "work"));
    assert!(d.apply_page_at(gen, "work", page_items(12), NOW_MS));
    assert_eq!(d.load_state(), &LoadState::Loaded);
    assert_eq!(d.search("").len(), 12);
    d
}

fn pins_for(d: &Directory) -> HashSet<String> {
    let mut pins = HashSet::new();
    for c in d.search("") {
        if c.name == "Minh Thư" || c.name == "Nhóm Dự án" {
            pins.insert(contacts::pin_identity(&c));
        }
    }
    assert_eq!(pins.len(), 2);
    pins
}

fn target() -> Offscreen {
    let mut fonts = FontSet::default();
    fonts.ui = vec![FontSpec::Name("Noto Sans".into())];
    Offscreen::with_fonts(360., 720., 1., &fonts).unwrap()
}

fn target_w(w: f32, h: f32) -> Offscreen {
    let mut fonts = FontSet::default();
    fonts.ui = vec![FontSpec::Name("Noto Sans".into())];
    Offscreen::with_fonts(w, h, 1., &fonts).unwrap()
}

fn rgba(t: &Offscreen) -> image::RgbaImage {
    let s = t.snapshot();
    let mut bytes = Vec::with_capacity(s.pixels.len() * 4);
    for px in &s.pixels {
        bytes.extend_from_slice(&[
            ((px >> 16) & 255) as u8,
            ((px >> 8) & 255) as u8,
            (px & 255) as u8,
            255,
        ]);
    }
    image::RgbaImage::from_raw(s.width, s.height, bytes).unwrap()
}

fn save_png(img: &image::RgbaImage, path: &std::path::Path) {
    img.save(path).unwrap();
    println!("wrote {} {}x{}", path.display(), img.width(), img.height());
}

fn render(f: &mut Fixture) -> Offscreen {
    let mut theme = Theme::dark();
    theme.motion = 0.;
    theme.background = Color::hex(0x0b0d0f);
    let mut ctx = Context::new(theme);
    let mut t = target();
    for _ in 0..4 {
        ctx.frame(&mut t, f);
    }
    t
}

/// External state labels (drawn outside the 360x720 panel, above each frame).
struct Labels(Vec<(String, String)>);
impl App for Labels {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.canvas(2400, 72).paint(|p| {
            p.rect(
                cpui::Rect::new(0., 0., 2400., 72.),
                Color::hex(0x0b0d0f),
            );
            for (i, (title, detail)) in self.0.iter().enumerate() {
                let x = 40. + i as f32 * 392.;
                p.text(
                    cpui::Font::ui(15.5).bold(),
                    (x, 12.),
                    title,
                    Color::hex(0xf2f3f4),
                );
                p.text(
                    cpui::Font::ui(11.5),
                    (x, 38.),
                    detail,
                    Color::hex(0xb0b7bf),
                );
            }
        });
    }
}

fn results_dir() -> std::path::PathBuf {
    let dir = std::env::var("CACHE_C_RENDER_DIR").unwrap_or_else(|_| "../results/cache-c-render".into());
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn cache_c_render_six_states_2400() {
    let out = results_dir();

    // (1) CACHED reopen: loaded directory, 2 pinned cards + 10 recent rows,
    // preserved query "h" (8 matching rows), scroll mid-list, footer "Tải lại".
    let d1 = loaded_dir(1);
    let pins1 = pins_for(&d1);
    let mut f1 = fixture(&d1, &pins1);
    assert!(!f1.panel.loading && f1.panel.loaded && !f1.panel.refreshing && !f1.panel.failed);
    assert!(f1.view.recent.len() == 10 && f1.view.pinned.len() == 2);
    f1.panel.query = "h".into();
    f1.panel.scroll = 120.;
    let img1 = rgba(&render(&mut f1));

    // (2) REFRESHING stale: rows kept, background first-page reload in flight
    // (start_reload_first_page), band "Đang làm mới…", footer button hidden.
    let mut d2 = loaded_dir(2);
    let pins2 = pins_for(&d2);
    assert!(d2.start_reload_first_page(3, "work"));
    let mut f2 = fixture(&d2, &pins2);
    assert!(f2.panel.loading && f2.panel.refreshing && !f2.panel.loaded && !f2.panel.failed);
    assert_eq!(f2.view.recent.len(), 10, "rows kept during refresh");
    f2.panel.query = "h".into();
    f2.panel.scroll = 60.;
    let img2 = rgba(&render(&mut f2));

    // (3) ERROR-WITH-ROWS: background reload failed, rows still on screen;
    // strip "Lỗi làm mới · Thử lại", no footer Tải lại.
    let mut d3 = loaded_dir(3);
    let pins3 = pins_for(&d3);
    assert!(d3.start_reload_first_page(4, "work"));
    assert!(d3.fail_load(4, "work", LoadErrorKind::Network));
    let mut f3 = fixture(&d3, &pins3);
    assert!(f3.panel.failed && f3.panel.refreshing && !f3.panel.loading && !f3.panel.loaded);
    assert_eq!(f3.view.recent.len(), 10, "rows kept after failed refresh");
    let img3 = rgba(&render(&mut f3));

    // (4) LOADING first time: 0 rows, start_load, copy "Đang tải danh bạ…".
    let mut d4 = Directory::default();
    assert!(d4.start_load(1, "work"));
    let empty_pins = HashSet::new();
    let mut f4 = fixture(&d4, &empty_pins);
    assert!(f4.panel.loading && !f4.panel.refreshing && !f4.panel.failed && !f4.panel.loaded);
    assert_eq!(f4.view.recent.len(), 0);
    let img4 = rgba(&render(&mut f4));

    // (5) ERROR-EMPTY: 0 rows, failed NotConnected; "Không tải được danh bạ"
    // + centered Thử lại 84x32; footer status "Chưa kết nối node".
    let mut d5 = Directory::default();
    assert!(d5.start_load(1, "work"));
    assert!(d5.fail_load(1, "work", LoadErrorKind::NotConnected));
    let mut f5 = fixture(&d5, &empty_pins);
    assert!(f5.panel.failed && !f5.panel.loading && !f5.panel.refreshing && !f5.panel.loaded);
    assert_eq!(f5.view.recent.len(), 0);
    let img5 = rgba(&render(&mut f5));

    // (6) EMPTY: successful fetch with zero conversations (LoadState::Empty).
    let mut d6 = Directory::default();
    assert!(d6.start_load(1, "work"));
    let empty_page =
        NodePage::parse(&serde_json::json!({ "items": [], "next_cursor": null })).unwrap();
    assert!(d6.apply_page_at(1, "work", empty_page, NOW_MS));
    assert_eq!(d6.load_state(), &LoadState::Empty);
    let mut f6 = fixture(&d6, &empty_pins);
    assert!(f6.panel.empty && f6.panel.loaded && !f6.panel.loading && !f6.panel.failed);
    let img6 = rgba(&render(&mut f6));

    // Composite exactly 2400px wide: margin 40 + 6*360 + 5*32 + 40 = 2400.
    let title = "width=2400 height=816 frames=6x360x720 DPR=1";
    println!("{title}");
    let images = [img1, img2, img3, img4, img5, img6];
    let names = [
        "1-cached",
        "2-refreshing",
        "3-error-with-rows",
        "4-loading",
        "5-error-empty",
        "6-empty",
    ];
    for (img, name) in images.iter().zip(names.iter()) {
        assert_eq!((img.width(), img.height()), (360, 720));
        save_png(img, &out.join(format!("frame-{name}.png")));
    }
    let labels = vec![
        (
            "1 · CACHED (mở lại tươi)".to_string(),
            "loaded=true, query=\"h\", scroll=120, 0 fetch".to_string(),
        ),
        (
            "2 · REFRESHING (stale ≥7')".to_string(),
            "loading+refreshing, rows giữ, band 38px".to_string(),
        ),
        (
            "3 · ERROR-WITH-ROWS".to_string(),
            "failed+refreshing, strip \"Lỗi làm mới · Thử lại\"".to_string(),
        ),
        (
            "4 · LOADING lần đầu".to_string(),
            "0 rows, \"Đang tải danh bạ…\"".to_string(),
        ),
        (
            "5 · ERROR-EMPTY".to_string(),
            "0 rows, \"Không tải được danh bạ\" + Thử lại".to_string(),
        ),
        (
            "6 · EMPTY".to_string(),
            "LoadState::Empty, \"Danh bạ trống\"".to_string(),
        ),
    ];
    let mut ltheme = Theme::dark();
    ltheme.motion = 0.;
    ltheme.background = Color::hex(0x0b0d0f);
    let mut lctx = Context::new(ltheme);
    let mut lt = target_w(2400., 72.);
    let mut lapp = Labels(labels);
    for _ in 0..3 {
        lctx.frame(&mut lt, &mut lapp);
    }
    let label_img = rgba(&lt);
    assert_eq!((label_img.width(), label_img.height()), (2400, 72));

    let mut composite =
        image::RgbaImage::from_pixel(2400, 816, image::Rgba([0x0b, 0x0d, 0x0f, 255]));
    image::imageops::overlay(&mut composite, &label_img, 0, 0);
    for (i, img) in images.iter().enumerate() {
        image::imageops::overlay(&mut composite, img, 40 + i as i64 * 392, 72);
    }
    assert_eq!(composite.dimensions(), (2400, 816));
    let wide_path = out.join("../cache-c-render-2400.png");
    save_png(&composite, &wide_path);
    println!(
        "PASS cache-c render: 6 production PanelView states, gluing 2400x816 at {}",
        wide_path.display()
    );
}
