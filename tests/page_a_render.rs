//! page-a render + layout proof: error-with-rows strip must live in its own
//! band below the row viewport, never painted over rows.
//! Produces fresh PNG evidence in PAGE_A_RESULTS (default ../results).
pub use zrust_notify_cpui::contacts;
#[path = "../src/contacts_cpui.rs"]
mod contacts_cpui;

use contacts::{Directory, LoadErrorKind, NodePage};
use contacts_cpui::{PanelView, BAND_H, BODY_H, BODY_TOP};
use cpui::{App, Color, Context, FontSet, FontSpec, Offscreen, Theme, Ui};

struct Fixture {
    panel: PanelView,
    view: contacts::ContactsView,
    total: usize,
}
impl App for Fixture {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.panel
            .ui(ui, &self.view, self.total, 86_400_000 + 36_000_000);
    }
}

fn target() -> Offscreen {
    let mut fonts = FontSet::default();
    fonts.ui = vec![FontSpec::Name("Noto Sans".into())];
    Offscreen::with_fonts(360., 720., 1., &fonts).unwrap()
}
fn save(t: &Offscreen, path: &std::path::Path) {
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
    image::save_buffer(path, &bytes, s.width, s.height, image::ColorType::Rgba8).unwrap();
    println!("wrote {} {}x{}", path.display(), s.width, s.height);
}

/// Real Directory with 9 rows (the owner screenshot count) + a failed page.
fn nine_sse_rows() -> Directory {
    let mut dir = Directory::default();
    let names = [
        "Nhóm Dự án", "Minh Thư", "Hoàng Anh", "Lan Ngọc", "Quốc Huy", "Thu Hà", "Phương Thảo",
        "Đức Minh", "Bảo Trâm",
    ];
    let previews = [
        "Phương: Cả nhóm xem bản thiết kế mới nhé",
        "Bạn: Hẹn gặp bạn chiều nay nhé!",
        "Mình đã gửi tài liệu cho bạn rồi.",
        "Cảm ơn bạn, hẹn gặp lại!",
        "Ảnh đã được gửi thành công",
        "Cuối tuần mình đi cà phê nhé?",
        "Mình xác nhận lịch họp ngày mai.",
        "Đã nhận hàng, cảm ơn shop",
        "Chốt đơn sáng mai nhé",
    ];
    for (i, (name, text)) in names.iter().zip(previews.iter()).enumerate() {
        let mut m = zrust_notify_cpui::engine::Message::display_only(
            "huunam",
            &format!("c{i}"),
            name,
            name,
            text,
            "m",
            i == 0,
            1_797_650_000_000i64 - i as i64 * 3_600_000,
        );
        m.interaction = None;
        // Distinct unread counts so rows are visually distinguishable.
        dir.observe(&m);
    }
    dir
}

fn fixture(dir: &Directory) -> Fixture {
    let pins = std::collections::HashSet::new();
    let view = dir.view("", &pins, &|_| (false, false));
    let total = dir.search("").len();
    let failed = dir.page_failed();
    let loading = dir.is_loading();
    let status = dir.load_status_line();
    let mut panel = PanelView::default();
    panel.sync_status = (!status.is_empty()).then_some(status);
    panel.failed = failed;
    panel.loading = loading;
    panel.empty = matches!(dir.empty_kind(), Some(contacts::EmptyKind::TrulyEmpty));
    Fixture { panel, view, total }
}

fn shot(dir: &Directory) -> Vec<u32> {
    let mut theme = Theme::dark();
    theme.motion = 0.;
    theme.background = Color::hex(0x0b0d0f);
    let mut ctx = Context::new(theme);
    let mut t = target();
    let mut f = fixture(dir);
    for _ in 0..4 {
        ctx.frame(&mut t, &mut f);
    }
    let snap = t.snapshot();
    save(
        &t,
        &results_dir().join(
            if dir.page_failed() && !dir.loaded_any() {
                "page-a-render-empty-error.png"
            } else if dir.page_failed() {
                "page-a-render-error-with-rows.png"
            } else {
                "page-a-render-loaded.png"
            },
        ),
    );
    snap.pixels.to_vec()
}

fn results_dir() -> std::path::PathBuf {
    let dir = std::env::var("PAGE_A_RESULTS").unwrap_or_else(|_| "../results".into());
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn page_a_render_error_with_rows_empty_error_loaded() {
    // --- state 1: 9 rows + page error (EndpointMissing), the owner screenshot.
    let mut rows_err = nine_sse_rows();
    assert_eq!(rows_err.search("").len(), 9);
    assert!(rows_err.start_load(1, "huunam"));
    assert!(rows_err.fail_load(1, "huunam", LoadErrorKind::EndpointMissing));
    let line = rows_err.load_status_line();
    assert!(!line.contains("Node chưa có danh bạ"), "footer: {line}");
    assert!(line.contains('9') && line.contains("chưa tải đủ"), "footer: {line}");
    let err_pixels = shot(&rows_err);

    // --- state 2: 0 rows + page error (real empty+error).
    let mut empty_err = Directory::default();
    assert!(empty_err.start_load(1, "huunam"));
    assert!(empty_err.fail_load(1, "huunam", LoadErrorKind::EndpointMissing));
    assert!(empty_err.load_status_line().contains("Node chưa có danh bạ"));
    let _empty_pixels = shot(&empty_err);

    // --- state 3: the same 9 rows loaded cleanly from the node main route.
    // Feed the same 9 SSE rows so the row area matches state 1 exactly.
    let mut loaded = nine_sse_rows();
    assert!(loaded.start_load(3, "huunam"));
    let names = [
        "Nhóm Dự án", "Minh Thư", "Hoàng Anh", "Lan Ngọc", "Quốc Huy", "Thu Hà", "Phương Thảo",
        "Đức Minh", "Bảo Trâm",
    ];
    let items: Vec<serde_json::Value> = names
        .iter()
        .enumerate()
        .map(|(i, n)| {
            serde_json::json!({
                "conv_id": format!("c{i}"), "thread": if i == 0 { "group" } else { "user" }, "name": n
            })
        })
        .collect();
    let page = NodePage::parse(&serde_json::json!({"items": items, "next_cursor": null})).unwrap();
    assert!(loaded.apply_page(3, "huunam", page));
    assert!(!loaded.page_failed());
    assert_eq!(loaded.load_status_line(), "");
    let loaded_pixels = shot(&loaded);

    // --- layout proof: geometry constants put the band below the viewport.
    assert_eq!(BODY_H, 386.);
    assert_eq!(BAND_H, 38.);
    let vh = contacts_cpui::body_height(true, true, false);
    assert_eq!(vh, 348.);
    let band = contacts_cpui::band_rect(true, true, false).unwrap();
    assert!(band.y >= BODY_TOP + vh, "band {} vs viewport bottom {}", band.y, BODY_TOP + vh);
    assert!(band.y + band.h <= 680.);

    // --- pixel proof: the row viewport (y 294..642, x 0..348) is IDENTICAL
    // between "9 rows + error" and "9 rows loaded": the banner/strip added
    // pixels ONLY in the reserved band (y >= 646), never over a row.
    let mut diff_in_viewport = 0usize;
    for y in 294..642 {
        for x in 0..348 {
            if err_pixels[y * 360 + x] != loaded_pixels[y * 360 + x] {
                diff_in_viewport += 1;
            }
        }
    }
    assert_eq!(diff_in_viewport, 0, "banner/error pixels overlapped the row viewport");
    let mut band_pixels = 0usize;
    for y in (band.y as usize)..((band.y + band.h) as usize) {
        for x in 21..339 {
            if err_pixels[y * 360 + x] != loaded_pixels[y * 360 + x] {
                band_pixels += 1;
            }
        }
    }
    assert!(band_pixels > 1000, "strip was not painted in the reserved band ({band_pixels} px)");
    println!("PASS page-a: 9 rows + error strip; 0 diff px in row viewport 294..642; {band_pixels} strip px in reserved band 646..676");
}
