//! unfit-c UI/tray/status tests and real CPUI offscreen renders.
//! Non-Windows only (uses the shared toast_headless harness, like the
//! other render suites). Set ZRUST_POPUP_RENDER_DIR=../results to publish
//! unfit-c-render-{warning,fit,blocking}.png plus the 2400px board.

use std::sync::Arc;

use cpui::{App, Context, Offscreen, Theme};
use cpui_test::{Harness, Role, Setup};
use image::{imageops, RgbaImage};
use zrust_notify_cpui::conn_status::{ConnState, ConnectionTracker};
use zrust_notify_cpui::engine::{
    warning_summary, FitnessIssue, IssueSeverity, NodeCheckSnapshot, PreflightOutcome, Session,
    Options as EngineOptions, STATUS_CONNECTED,
};

use crate::app_icon::{connection_icon_rgba, ConnectionIcon};
use super::{dark_theme, popup, static_context, MainForm};

#[test]
fn thv2_render_connection_metadata_real_cpui_states() {
    let Some(dir) = std::env::var_os("THV3_RENDER_DIR").or_else(|| std::env::var_os("THV2_RENDER_DIR")) else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    let cases = [
        ("connected", "http://100.73.190.37:8790", "Connected", Some("0.28.0"), "zrust v0.28.0"),
        ("not-connected", "http://100.73.190.37:8790", "Offline", None, "chưa kết nối"),
        ("reconnecting", "http://100.73.190.37:8790", "Reconnecting", None, "đang nối lại"),
        ("old-host", "http://100.73.190.37:8790", "Connected", None, "host cũ, chưa báo version"),
        ("long-host", "https://zalo-node-production-west-01.customer-support.enterprise.example.internal:8790/path", "Connected", Some("0.28.0"), "zrust v0.28.0"),
    ];
    for (name, url, link, version, expected) in cases {
        let mut app = MainForm(popup().0);
        app.0.node_url = url.to_string();
        app.0.node_metadata.begin_session(url, 7);
        app.0.conn_tracker.apply_status(match link {
            "Connected" => STATUS_CONNECTED,
            "Reconnecting" => zrust_notify_cpui::engine::STATUS_RECONNECTING,
            _ => "offline",
        });
        if let Some(version) = version {
            app.0.node_metadata.accept_version(7, Some(version.to_string()));
        }
        let mut context = static_context();
        let mut target = cpui::Offscreen::new_transparent(720.0, 1600.0, 1.0).unwrap();
        for _ in 0..3 { context.frame(&mut target, &mut app); }
        let image = target.snapshot();
        let rgba: Vec<u8> = image.pixels.iter().flat_map(|&px| [
            ((px >> 16) & 255) as u8, ((px >> 8) & 255) as u8,
            (px & 255) as u8, ((px >> 24) & 255) as u8,
        ]).collect();
        image::save_buffer(
            dir.join(format!("thv3-render-{name}.png")), &rgba,
            image.width, image.height, image::ColorType::Rgba8,
        ).unwrap();
        if name == "reconnecting" || name == "old-host" {
            let amber = (610..634).flat_map(|y| (28..42).map(move |x| (x, y)))
                .filter(|&(x, y)| {
                    let i = ((y * image.width + x) * 4) as usize;
                    rgba[i..i + 3] == [0xf5, 0xc4, 0x6b]
                }).count();
            assert!(amber >= 4, "{name} dot lacks amber core pixels: {amber}");
        }
        let tree = context.accessibility();
        let values: Vec<&str> = tree.nodes.iter().flat_map(|(_, n)| [n.label(), n.value()]).flatten().collect();
        assert!(values.iter().any(|value| value.contains("Node ")), "metadata absent from CPUI accessibility tree for {name}: {values:?}");
        assert!(values.iter().any(|value| value.contains(expected)), "expected state {expected:?} absent for {name}: {values:?}");
        if name == "long-host" {
            assert!(values.iter().any(|value| value.contains("zalo-node-production-west-01") || value.contains("zrust v0.28.0")), "long-host metadata inaccessible: {values:?}");
        }
        println!("THV2_REAL_CPUI_RENDER state={name} size={}x{} path={}", image.width, image.height, dir.join(format!("thv3-render-{name}.png")).display());
    }
}

fn dummy_session() -> Arc<Session> {
    let dir = std::env::temp_dir().join(format!(
        "unfit-c-session-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    Arc::new(
        Session::new(
            EngineOptions {
                node_url: "http://127.0.0.1:9".into(),
                token: "t".into(),
                account: String::new(),
                thread: String::new(),
                trust_private_http: false,
            client_id: String::new(),
            },
            &dir,
        )
        .expect("dummy session"),
    )
}

fn warning_issues() -> Vec<FitnessIssue> {
    vec![
        FitnessIssue {
            severity: IssueSeverity::Warning,
            check: "satellite_in_sync".into(),
            name_vi: "Đồng bộ vệ tinh".into(),
            status: "fail".into(),
            detail: "lag 120 bytes".into(),
            satellite: Some("cloud-bussync".into()),
            account: Some("huunam".into()),
        },
        FitnessIssue {
            severity: IssueSeverity::Warning,
            check: "log_size".into(),
            name_vi: "Kích thước nhật ký node".into(),
            status: "warn".into(),
            detail: "Nhật ký node đang lớn: 512 MB".into(),
            satellite: None,
            account: None,
        },
        FitnessIssue {
            severity: IssueSeverity::Info,
            check: "auth_mode".into(),
            name_vi: "Chế độ xác thực".into(),
            status: "warn".into(),
            detail: "compat mode".into(),
            satellite: None,
            account: None,
        },
    ]
}

fn warning_outcome() -> PreflightOutcome {
    let issues = warning_issues();
    let warning = warning_summary(&issues);
    assert!(
        warning
            .as_deref()
            .is_some_and(|w| w.contains("satellite_in_sync") && w.contains("(và 1 mục nữa)")),
        "banner must show heaviest + real remaining count: {warning:?}"
    );
    PreflightOutcome {
        verdict: "unfit".into(),
        issues,
        warning,
        node_version: None,
    }
}

fn seed_warning_app() -> MainForm {
    let mut app = MainForm(popup().0);
    app.0.session = Some(dummy_session());
    app.0.node_outcome = Some(warning_outcome());
    app.0.node_checked_at_ms = Some(1_700_000_000_000);
    app.0.detail_open = true;
    let warning = app.0.node_outcome.as_ref().unwrap().warning.clone().unwrap();
    app.0.status = format!("{warning} {STATUS_CONNECTED}");
    app.0.conn_tracker.begin_connect();
    app.0.conn_tracker.apply_health("up");
    app.0.conn_tracker.apply_status(&app.0.status);
    assert_eq!(
        app.0.conn_tracker.resolve(),
        ConnState::Connected,
        "non-blocking warning while live keeps the connected green dot"
    );
    app
}

fn seed_fit_app() -> MainForm {
    let mut app = MainForm(popup().0);
    app.0.session = Some(dummy_session());
    app.0.node_outcome = Some(PreflightOutcome {
        verdict: "fit".into(),
        issues: Vec::new(),
        warning: None,
        node_version: None,
    });
    app.0.node_checked_at_ms = Some(1_700_000_000_000);
    app.0.status = STATUS_CONNECTED.into();
    app.0.conn_tracker.begin_connect();
    app.0.conn_tracker.apply_health("up");
    app.0.conn_tracker.apply_status(&app.0.status);
    assert_eq!(app.0.conn_tracker.resolve(), ConnState::Connected);
    app
}

fn seed_blocking_app() -> MainForm {
    let mut app = MainForm(popup().0);
    app.0.node_outcome = Some(PreflightOutcome {
        verdict: "unfit".into(),
        issues: vec![FitnessIssue {
            severity: IssueSeverity::Blocking,
            check: "envelope_supported".into(),
            name_vi: "Hợp đồng đường truyền".into(),
            status: "fail".into(),
            detail: "node không hỗ trợ envelope".into(),
            satellite: None,
            account: None,
        }],
        warning: None,
        node_version: None,
    });
    app.0.status =
        "Kết nối dừng: Node báo bus chưa đạt (unfit) — Hợp đồng đường truyền (envelope_supported): node không hỗ trợ envelope.".into();
    app.0.conn_tracker.begin_connect();
    app.0.conn_tracker.end_failed();
    assert_eq!(app.0.conn_tracker.resolve(), ConnState::Disconnected);
    app
}

fn render(app: &mut MainForm) -> (Offscreen, Context) {
    let mut context = static_context();
    let mut target = Offscreen::new_transparent(720.0, 1600.0, 1.0).unwrap();
    for _ in 0..4 {
        context.frame(&mut target, app);
    }
    (target, context)
}

fn labels(context: &Context) -> Vec<String> {
    context
        .accessibility()
        .nodes
        .iter()
        .flat_map(|(_, n)| [n.label(), n.value()])
        .flatten()
        .map(|s| s.to_owned())
        .collect()
}

fn snapshot_rgba(target: &Offscreen) -> RgbaImage {
    let image = target.snapshot();
    let rgba: Vec<u8> = image
        .pixels
        .iter()
        .flat_map(|&px| {
            let a = ((px >> 24) & 0xFF) as u8;
            let r = ((px >> 16) & 0xFF) as u8;
            let g = ((px >> 8) & 0xFF) as u8;
            let b = (px & 0xFF) as u8;
            [r, g, b, a]
        })
        .collect();
    RgbaImage::from_vec(image.width, image.height, rgba).unwrap()
}

/// Real CPUI main-window snapshot (720px) plus the actual production tray
/// icon for the resolved ConnectionTracker state (80px strip => 800px).
fn state_sheet(target: &Offscreen, state: ConnState) -> RgbaImage {
    let icon = match state {
        ConnState::Connected => ConnectionIcon::Green,
        ConnState::Connecting => ConnectionIcon::Yellow,
        ConnState::Disconnected => ConnectionIcon::Red,
        ConnState::Off => ConnectionIcon::Gray,
    };
    let main = snapshot_rgba(target);
    let (w, h) = main.dimensions();
    let mut sheet = RgbaImage::new(w + 80, h);
    imageops::overlay(&mut sheet, &main, 0, 0);
    let bg = [0x18, 0x18, 0x1b, 0xFF];
    for y in 0..h {
        for x in w..w + 80 {
            sheet.put_pixel(x, y, image::Rgba(bg));
        }
        sheet.put_pixel(w, y, image::Rgba([0x2e, 0x2e, 0x33, 0xFF]));
    }
    let ico = connection_icon_rgba(icon, 48).expect("embedded 48px tray icon");
    let ox = w + 16;
    let oy = 24;
    for y in 0..ico.height {
        for x in 0..ico.width {
            let s = ico.rgba[((y * ico.width + x) * 4) as usize..][..4].to_vec();
            let a = s[3] as u32;
            if a == 0 {
                continue;
            }
            let dst = *sheet.get_pixel(ox + x, oy + y);
            let blend = |sc: u8, dc: u8| -> u8 {
                ((sc as u32 * a + dc as u32 * (255 - a)) / 255) as u8
            };
            sheet.put_pixel(
                ox + x,
                oy + y,
                image::Rgba([blend(s[0], dst[0]), blend(s[1], dst[1]), blend(s[2], dst[2]), 255]),
            );
        }
    }
    sheet
}

fn publish(sheets: &[(&str, RgbaImage)]) {
    let Some(dir) = std::env::var_os("ZRUST_POPUP_RENDER_DIR") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    for (name, img) in sheets {
        assert!(
            name.starts_with("unfit-cfix-"),
            "this batch only publishes unfit-cfix artifacts: {name}"
        );
        img.save(dir.join(name)).unwrap();
    }
}

#[test]
fn unfit_c_render_warning_fit_blocking_and_2400_board() {
    let mut app = seed_warning_app();
    let (warn_target, warn_ctx) = render(&mut app);
    let warn_labels = labels(&warn_ctx);
    for needle in [
        "Chi tiết kiểm tra node",
        "Đồng bộ vệ tinh (satellite_in_sync)",
        "lag 120 bytes",
        "Kích thước nhật ký node (log_size)",
        "Chế độ xác thực (auth_mode)",
        "compat mode",
        "Kiểm lại ngay",
        "Kiểm lúc 12:00:00",
        "Cảnh báo (2)",
        "Thông tin thêm (1)",
        "Ẩn chi tiết",
    ] {
        assert!(
            warn_labels.iter().any(|l| l.contains(needle)),
            "warning render missing {needle:?}: {warn_labels:?}"
        );
    }
    assert!(
        warn_labels.iter().any(|l| l.contains("(và 1 mục nữa)")),
        "banner merged count missing: {warn_labels:?}"
    );
    assert!(
        !warn_labels.iter().any(|l| l == "×"),
        "banner must have no close control: {warn_labels:?}"
    );
    let warn_sheet = state_sheet(&warn_target, app.0.conn_tracker.resolve());

    let mut fit_app = seed_fit_app();
    let (fit_target, fit_ctx) = render(&mut fit_app);
    let fit_labels = labels(&fit_ctx);
    assert!(
        !fit_labels.iter().any(|l| l.contains("Node báo tình trạng")),
        "fit render must have no warning banner: {fit_labels:?}"
    );
    assert!(
        fit_labels.iter().any(|l| l.contains(STATUS_CONNECTED)),
        "fit status missing: {fit_labels:?}"
    );
    let fit_sheet = state_sheet(&fit_target, fit_app.0.conn_tracker.resolve());

    let mut block_app = seed_blocking_app();
    let (block_target, block_ctx) = render(&mut block_app);
    let block_labels = labels(&block_ctx);
    assert!(
        block_labels.iter().any(|l| l.contains("Kết nối dừng")),
        "blocking status missing: {block_labels:?}"
    );
    assert!(
        !block_labels.iter().any(|l| l.contains("Chi tiết kiểm tra node")),
        "blocking must not show the live warning panel: {block_labels:?}"
    );
    let block_sheet = state_sheet(&block_target, block_app.0.conn_tracker.resolve());

    let mut board = RgbaImage::new(2400, 1600);
    let sheets = [
        ("unfit-cfix-render-warning.png", warn_sheet),
        ("unfit-cfix-render-fit.png", fit_sheet),
        ("unfit-cfix-render-blocking.png", block_sheet),
    ];
    for (i, (_, img)) in sheets.iter().enumerate() {
        assert_eq!(img.dimensions(), (800, 1600));
        imageops::overlay(&mut board, img, (i * 800) as i64, 0);
    }
    assert_eq!(board.dimensions(), (2400, 1600));
    let mut to_publish: Vec<(&str, RgbaImage)> =
        sheets.iter().map(|(n, img)| (*n, img.clone())).collect();
    to_publish.push(("unfit-cfix-render-board-2400.png", board));
    publish(&to_publish);
}

#[test]
fn unfit_c_detail_toggle_escape_states_and_recheck_click() {
    let mut app = seed_warning_app();
    app.0.detail_open = false;
    let mut h = Harness::with(
        Setup::new().size(720, 1600).theme({
            let mut t = Theme::dark().with_accent(cpui::Color::hex(0x2dd4bf));
            t.motion = 0.0;
            t
        }),
        app,
    );
    for _ in 0..4 {
        h.frame();
    }
    assert!(!h.app.0.detail_open);
    h.click(Role::Button, "Chi tiết");
    for _ in 0..3 {
        h.frame();
    }
    assert!(h.app.0.detail_open, "Chi tiết opens the per-check panel");
    h.click(Role::Button, "Ẩn chi tiết");
    for _ in 0..3 {
        h.frame();
    }
    assert!(!h.app.0.detail_open, "Ẩn chi tiết closes it");
    h.click(Role::Button, "Chi tiết");
    for _ in 0..3 {
        h.frame();
    }
    assert!(h.app.0.detail_open);
    h.key(cpui::Key::Escape);
    for _ in 0..3 {
        h.frame();
    }
    assert!(!h.app.0.detail_open, "Esc closes the detail panel");
    h.click(Role::Button, "Chi tiết");
    for _ in 0..3 {
        h.frame();
    }

    // Loading + error + all-clear/empty renders are all explicit states.
    let mut app = seed_warning_app();
    app.0.rechecking = true;
    let (_, ctx) = render(&mut app);
    let ls = labels(&ctx);
    assert!(ls.iter().any(|l| l.contains("Đang kiểm tra lại node…")), "{ls:?}");
    assert!(ls.iter().any(|l| l.contains("Kiểm lại ngay")), "{ls:?}");

    let mut app = seed_warning_app();
    app.0.recheck_error = Some("mất mạng".into());
    let (_, ctx) = render(&mut app);
    let ls = labels(&ctx);
    assert!(ls.iter().any(|l| l.contains("Kiểm lại thất bại: mất mạng")), "{ls:?}");
    // The previous good list stays visible on failure.
    assert!(ls.iter().any(|l| l.contains("satellite_in_sync")), "{ls:?}");

    let mut app = seed_fit_app();
    app.0.detail_open = true;
    let (_, ctx) = render(&mut app);
    let ls = labels(&ctx);
    assert!(
        ls.iter()
            .any(|l| l.contains("Mọi mục kiểm tra đều đạt — không có cảnh báo.")),
        "all-clear/empty state missing: {ls:?}"
    );

    // Clicking Kiểm lại ngay with a session starts the immediate manifest
    // worker (engine tests pin that recheck_now polls /bus/status, no SSE).
    let dir = std::env::temp_dir().join(format!("unfit-c-click-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let session = Session::new(
        EngineOptions {
            node_url: "http://127.0.0.1:9".into(),
            token: "t".into(),
            account: String::new(),
            thread: String::new(),
            trust_private_http: false,
            client_id: String::new(),
        },
        &dir,
    )
    .expect("session for click test");
    let session = Arc::new(session);
    let mut app = seed_warning_app();
    app.0.session = Some(session.clone());
    let mut h = Harness::with(
        Setup::new().size(720, 1600).theme({
            let mut t = Theme::dark().with_accent(cpui::Color::hex(0x2dd4bf));
            t.motion = 0.0;
            t
        }),
        app,
    );
    for _ in 0..4 {
        h.frame();
    }
    assert!(!h.app.0.rechecking);
    h.click(Role::Button, "Kiểm lại ngay");
    assert!(h.app.0.rechecking, "recheck click must start the poll worker");
    session.close();
}

#[test]
fn unfit_c_tray_status_and_warning_snapshot_contract() {
    // Non-blocking warning while live keeps the connected green dot; the
    // warning stays visible in the banner/details.
    let mut t = ConnectionTracker::new();
    t.begin_connect();
    t.apply_health("up");
    let warn = format!(
        "{} {STATUS_CONNECTED}",
        warning_summary(&warning_issues()).unwrap()
    );
    assert!(t.apply_status(&warn));
    assert_eq!(t.resolve(), ConnState::Connected);
    assert!(t.degraded);
    // Clearing the warning returns green at the next plain connected status.
    assert!(t.apply_status(STATUS_CONNECTED));
    assert!(!t.degraded);
    assert_eq!(t.resolve(), ConnState::Connected);
    // Direct snapshot clear (recheck without waiting for a status line).
    assert!(t.apply_status(&warn));
    t.set_warning(false);
    assert_eq!(t.resolve(), ConnState::Connected);

    // Connected + blocking failure is red; off is gray.
    t.end_failed();
    assert_eq!(t.resolve(), ConnState::Disconnected);
    t.reset_off();
    assert_eq!(t.resolve(), ConnState::Off);

    // A warning prefix on the *connecting* status is recognized too.
    let mut t = ConnectionTracker::new();
    assert!(t.apply_status(&format!(
        "{} Đang kết nối tới luồng tin của node…",
        warning_summary(&warning_issues()).unwrap()
    )));
    assert_eq!(t.resolve(), ConnState::Connecting);

    // NodeCheckSnapshot is comparable/canonical for the refetch guard.
    let snap = NodeCheckSnapshot {
        outcome: warning_outcome(),
        checked_at_ms: 1,
    };
    assert_eq!(snap.clone(), snap);
}

struct ContactsWarningApp(crate::contacts_cpui::PanelView);

impl App for ContactsWarningApp {
    fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
        let view = zrust_notify_cpui::contacts::ContactsView {
            pinned: Vec::new(),
            recent: Vec::new(),
        };
        self.0.ui(ui, &view, 0, 1_700_000_000_000);
    }
}

#[test]
fn unfit_c_contacts_footer_warning_render() {
    let mut panel = crate::contacts_cpui::PanelView::default();
    panel.sync_status = Some("Đã đồng bộ".into());
    panel.node_warning = Some(
        "Cảnh báo: Node báo tình trạng luồng tin đang suy giảm — Đồng bộ vệ tinh (satellite_in_sync) (và 1 mục nữa)."
            .into(),
    );
    let mut app = ContactsWarningApp(panel);
    let mut theme = Theme::dark();
    theme.motion = 0.0;
    let mut context = Context::new(theme);
    let mut target = Offscreen::new_transparent(360.0, 720.0, 1.0).unwrap();
    for _ in 0..4 {
        context.frame(&mut target, &mut app);
    }
    publish(&[("unfit-cfix-render-contacts-warning.png", snapshot_rgba(&target))]);
}

fn rel_luminance(c: cpui::Color) -> f32 {
    fn chan(v: f32) -> f32 {
        if v <= 0.03928 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    }
    0.2126 * chan(c.r) + 0.7152 * chan(c.g) + 0.0722 * chan(c.b)
}

fn contrast_ratio(a: cpui::Color, b: cpui::Color) -> f32 {
    let (la, lb) = (rel_luminance(a), rel_luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// unfit-cfix: banner text is a single ellipsized line at a fixed height,
/// the Chi tiết button stays whole, and the amber border meets WCAG
/// non-text 3:1 against both the card and the banner fill.
#[test]
fn unfit_c_banner_one_line_border_contrast_and_button_not_clipped() {
    use super::node_ui::{
        banner_caption, CARD_SURFACE, WARN_BG, WARN_BORDER, WARN_ICON, WARN_TEXT,
    };

    let border_card = contrast_ratio(WARN_BORDER, CARD_SURFACE);
    let border_bg = contrast_ratio(WARN_BORDER, WARN_BG);
    let text_bg = contrast_ratio(WARN_TEXT, WARN_BG);
    let icon_bg = contrast_ratio(WARN_ICON, WARN_BG);
    assert!(
        border_card >= 3.0,
        "banner border vs card {border_card:.2}:1 < 3:1"
    );
    assert!(
        border_bg >= 3.0,
        "banner border vs banner fill {border_bg:.2}:1 < 3:1"
    );
    assert!(text_bg >= 4.5, "banner text {text_bg:.2}:1 < 4.5:1");
    assert!(icon_bg >= 3.0, "banner icon {icon_bg:.2}:1 < 3:1");

    // Compact one-line caption keeps the heaviest warning + real count;
    // the full sentence and every check stay in the detail panel.
    let caption = banner_caption(&warning_outcome()).expect("banner caption");
    assert!(caption.contains("Đồng bộ vệ tinh"), "{caption}");
    assert!(caption.contains("(và 1 mục nữa)"), "{caption}");
    assert!(
        !caption.contains("Đã kết nối — vẫn nhận tin bình thường."),
        "caption must be the compact lead: {caption}"
    );

    let mut app = seed_warning_app();
    app.0.detail_open = false;
    let mut h = Harness::with(
        Setup::new().size(720, 1600).theme({
            let mut t = Theme::dark().with_accent(cpui::Color::hex(0x2dd4bf));
            t.motion = 0.0;
            t
        }),
        app,
    );
    for _ in 0..4 {
        h.frame();
    }
    let btn = h.get(Role::Button, "Chi tiết").rect();
    assert!(btn.w > 0.0 && btn.h > 0.0, "Chi tiết button vanished: {btn:?}");
    assert!(
        btn.x > 0.0 && btn.x + btn.w <= 720.0 - 16.0,
        "Chi tiết button pushed/clipped outside the card: {btn:?}"
    );
    let banner = h
        .all(Role::Label)
        .into_iter()
        .find(|e| {
            e.name()
                .is_some_and(|n| n.starts_with("Đã kết nối — vẫn nhận tin. Cảnh báo:"))
        })
        .expect("banner label present");
    let lr = banner.rect();
    assert!(
        lr.h > 0.0 && lr.h <= 26.0,
        "banner text must stay one line (h={}): {lr:?}",
        lr.h
    );
    assert!(
        lr.x + lr.w <= btn.x + 0.5,
        "banner text overlaps the Chi tiết button: {lr:?} vs {btn:?}"
    );

    // Ellipsis path: a very long warning name stays on one line, is
    // shortened before the button and never pushes it out of the banner.
    let mut app = seed_warning_app();
    app.0.detail_open = false;
    let mut long_outcome = warning_outcome();
    for issue in &mut long_outcome.issues {
        if issue.severity == IssueSeverity::Warning {
            issue.name_vi = "Đồng bộ nhật ký vệ tinh lưu trữ đám mây khu vực châu Á — Thái Bình Dương đang lệch nhiều byte".into();
            issue.detail = "lag rất lớn trên nhiều phân vùng".into();
            break;
        }
    }
    long_outcome.warning = warning_summary(&long_outcome.issues);
    app.0.node_outcome = Some(long_outcome);
    let mut h = Harness::with(
        Setup::new().size(720, 1600).theme({
            let mut t = Theme::dark().with_accent(cpui::Color::hex(0x2dd4bf));
            t.motion = 0.0;
            t
        }),
        app,
    );
    for _ in 0..4 {
        h.frame();
    }
    let btn = h.get(Role::Button, "Chi tiết").rect();
    assert!(
        btn.w > 0.0 && btn.x + btn.w <= 720.0 - 16.0,
        "long warning pushed the Chi tiết button out: {btn:?}"
    );
    let banner = h
        .all(Role::Label)
        .into_iter()
        .find(|e| {
            e.name()
                .is_some_and(|n| n.starts_with("Đã kết nối — vẫn nhận tin. Cảnh báo:"))
        })
        .expect("long banner label present");
    let lr = banner.rect();
    assert!(
        lr.h > 0.0 && lr.h <= 26.0,
        "long banner text must stay one line (h={}): {lr:?}",
        lr.h
    );
    assert!(
        lr.x + lr.w <= btn.x + 0.5,
        "long banner text overlaps the Chi tiết button: {lr:?} vs {btn:?}"
    );
    let mut app = h.app;
    let (target, _) = render(&mut app);
    publish(&[(
        "unfit-cfix-render-long-warning.png",
        snapshot_rgba(&target),
    )]);
}
