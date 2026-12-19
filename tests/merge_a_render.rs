//! merge-a render harness: real production PanelView offscreen for four states
//! (pinned empty A, pinned cards 2-column, rows + error band, loaded clean).
//! Writes 360x720@1.25 PNGs into MERGE_A_RENDER_DIR (default ../results/merge-a-render).
pub use zrust_notify_cpui::contacts;
#[path = "../src/contacts_cpui.rs"]
mod contacts_cpui;

use contacts::{Directory, LoadErrorKind, NodePage};
use contacts_cpui::PanelView;
use cpui::{App, Color, Context, FontSet, FontSpec, Offscreen, Theme, Ui};
use std::collections::HashSet;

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
    Offscreen::with_fonts(360., 720., 1.25, &fonts).unwrap()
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
        dir.observe(&m);
    }
    dir
}

fn fixture(dir: &Directory, pins: &HashSet<String>) -> Fixture {
    let view = dir.view("", pins, &|_| (false, false));
    let total = dir.search("").len();
    let status = dir.load_status_line();
    let mut panel = PanelView::default();
    panel.sync_status = (!status.is_empty()).then_some(status);
    panel.failed = dir.page_failed();
    panel.loading = dir.is_loading();
    panel.empty = matches!(dir.empty_kind(), Some(contacts::EmptyKind::TrulyEmpty));
    Fixture { panel, view, total }
}

fn shot(dir: &Directory, pins: &HashSet<String>, path: &std::path::Path) {
    let mut theme = Theme::dark();
    theme.motion = 0.;
    theme.background = Color::hex(0x0b0d0f);
    let mut ctx = Context::new(theme);
    let mut t = target();
    let mut f = fixture(dir, pins);
    for _ in 0..4 {
        ctx.frame(&mut t, &mut f);
    }
    save(&t, path);
}

fn results_dir() -> std::path::PathBuf {
    let dir = std::env::var("MERGE_A_RENDER_DIR").unwrap_or_else(|_| "../results/merge-a-render".into());
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn merge_a_render_four_states() {
    let out = results_dir();
    let empty_pins = HashSet::new();

    // (1) Pinned empty A: no ĐÃ GHIM section; Gần đây rises under search.
    let mut empty_a = nine_sse_rows();
    assert!(empty_a.start_load(1, "huunam"));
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
    assert!(empty_a.apply_page(1, "huunam", page));
    assert!(empty_a.view("", &empty_pins, &|_| (false, false)).pinned.is_empty());
    shot(&empty_a, &empty_pins, &out.join("state1-pinned-empty-a.png"));

    // (2) Pinned present: two-column cards 154x65, old geometry.
    let mut pinned_dir = nine_sse_rows();
    assert!(pinned_dir.start_load(2, "huunam"));
    let _ = pinned_dir.apply_page(
        2,
        "huunam",
        NodePage::parse(&serde_json::json!({"items": names.iter().enumerate().map(|(i,n)| serde_json::json!({"conv_id": format!("c{i}"), "thread": if i == 0 {"group"} else {"user"}, "name": n})).collect::<Vec<_>>(), "next_cursor": null})).unwrap(),
    );
    let mut pins = HashSet::new();
    for c in pinned_dir.search("") {
        if c.name == "Nhóm Dự án" || c.name == "Minh Thư" {
            pins.insert(contacts::pin_identity(&c));
        }
    }
    assert_eq!(pins.len(), 2);
    let pv = pinned_dir.view("", &pins, &|_| (false, false));
    assert_eq!(pv.pinned.len(), 2);
    assert!(!pv.recent.is_empty());
    shot(&pinned_dir, &pins, &out.join("state2-pinned-cards.png"));

    // (3) Rows + page error band / footer chưa tải đủ (pinned empty).
    let mut rows_err = nine_sse_rows();
    assert!(rows_err.start_load(3, "huunam"));
    assert!(rows_err.fail_load(3, "huunam", LoadErrorKind::EndpointMissing));
    assert!(rows_err.load_status_line().contains("chưa tải đủ"));
    shot(&rows_err, &empty_pins, &out.join("state3-rows-error-band.png"));

    // (4) Loaded clean (4 rows, no error, pinned empty): recent viewport runs
    // to the footer with no band and no scrollbar.
    let mut loaded4 = Directory::default();
    assert!(loaded4.start_load(4, "huunam"));
    let items4: Vec<serde_json::Value> = names
        .iter()
        .take(4)
        .enumerate()
        .map(|(i, n)| {
            serde_json::json!({
                "conv_id": format!("c{i}"), "thread": if i == 0 { "group" } else { "user" }, "name": n
            })
        })
        .collect();
    let page4 = NodePage::parse(&serde_json::json!({"items": items4, "next_cursor": null})).unwrap();
    assert!(loaded4.apply_page(4, "huunam", page4));
    assert_eq!(loaded4.search("").len(), 4);
    assert!(!loaded4.page_failed());
    assert!(loaded4.load_status_line().is_empty());
    assert!(loaded4.view("", &empty_pins, &|_| (false, false)).pinned.is_empty());
    shot(&loaded4, &empty_pins, &out.join("state4-loaded.png"));
    println!("PASS merge-a render: 4 states rendered to {}", out.display());
}
