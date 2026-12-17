//! Host adapter evidence for atom impl-b2b: 240ms ease-out-cubic slide
//! (transform + opacity) with b2a state semantics intact, and the overlay
//! scrollbar that never shifts content horizontally.
use super::*;

struct Panel(NotifyApp, i64);
impl App for Panel {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.0.contacts_ui_at(ui, self.1);
    }
}

fn rows_json(count: usize) -> Vec<serde_json::Value> {
    let first: [(&str, &str, u32, i64, i64, bool); 3] = [
        ("Minh Thư", "Bạn: Hẹn gặp bạn chiều nay nhé!", 3, 9, 41, false),
        ("Hoàng Anh", "Mình đã gửi tài liệu cho bạn rồi.", 1, 9, 32, false),
        ("Nhóm Dự án", "Phương: Cả nhóm xem bản thiết kế mới nhé", 12, 9, 18, true),
    ];
    let rest: [(&str, &str, u32, i64, bool); 21] = [
        ("Lan Ngọc", "Cảm ơn bạn, hẹn gặp lại!", 0, 0, false),
        ("Quốc Huy", "Ảnh đã được gửi thành công", 0, 0, false),
        ("Trần Mai", "Mai: Chiều nay họp lúc 3 giờ nhé", 0, 8, false),
        ("Nhóm Gia đình", "Mẹ: Tối nay cả nhà ăn cơm nhé", 5, 8, true),
        ("Bảo Long", "Long: Gửi mình xin link tài liệu", 2, 8, false),
        ("Thảo Vy", "Vy: Cảm ơn anh nhiều nha", 0, 7, false),
        ("Đức Minh", "Minh: Mai mình qua lấy máy", 0, 7, false),
        ("Nhóm Công việc", "Sếp: Báo cáo tuần gửi trước 5h", 4, 7, true),
        ("Hồng Nhung", "Nhung: Đặt vé chưa anh?", 0, 0, false),
        ("Tuấn Kiệt", "Kiệt: Ok anh, chốt vậy nhé", 0, 0, false),
        ("Ngọc Hân", "Hân: Bạn xem giúp mình file này", 1, 0, false),
        ("Văn Nam", "Nam: Sáng mai gặp ở quán cà phê", 0, 0, false),
        ("Nhóm Kỹ thuật", "Hùng: Deploy xong bản mới rồi", 6, 0, true),
        ("Thu Hà", "Hà: Nhớ mang theo sạc dự phòng", 0, 0, false),
        ("Gia Bảo", "Bảo: Mình nhận được hàng rồi", 0, 0, false),
        ("Khánh Linh", "Linh: Hẹn cuối tuần đi xem phim", 0, 0, false),
        ("Anh Dũng", "Dũng: Số điện thoại bên vận chuyển đây", 0, 0, false),
        ("Mỹ Duyên", "Duyên: Gửi lại mình bản hợp đồng nhé", 2, 0, false),
        ("Quang Vinh", "Vinh: Cảm ơn bạn đã hỗ trợ", 0, 0, false),
        ("Nhóm Du lịch", "Ly: Đặt phòng xong hết rồi nha", 3, 0, true),
        ("Thanh Trúc", "Trúc: Hẹn gặp bạn tối nay", 0, 0, false),
    ];
    (0..count)
        .map(|i| {
            let (name, text, unread, h, m, group) = if i < first.len() {
                first[i]
            } else {
                let (name, text, unread, h, group) = rest[i - first.len()];
                (name, text, unread, h, 0, group)
            };
            let ts = if h > 0 {
                86_400_000 + h * 3_600_000 + m * 60_000
            } else if m > 0 {
                m * 60_000
            } else {
                1
            };
            serde_json::json!({
                "conv_id": format!("c{i}"),
                "thread": if group { "group" } else { "user" },
                "name": name,
                "unread_count": unread,
                "last_message": {"text": text, "ts": ts},
            })
        })
        .collect()
}

fn setup(rows: usize, motion: f32, contacts_closed: bool) -> (Panel, Context, Offscreen, PathBuf) {
    let mut app = traycrash_app(7);
    {
        let mut d = app.contacts.lock().unwrap();
        assert!(d.start_load(7, "work"));
        assert!(d.apply_page(
            7,
            "work",
            crate::contacts::NodePage::parse(&serde_json::json!({"items": rows_json(rows)})).unwrap()
        ));
    }
    let dir = std::env::temp_dir().join(format!(
        "contacts-b2b-{}-{}-{}",
        rows,
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let env = dir.join(".env");
    settings::save(
        &env,
        &Settings {
            contacts_closed,
            ..Settings::default()
        },
    )
    .unwrap();
    app.env_path = Some(env.clone());
    app.apply_settings(settings::load(&env).unwrap().unwrap());
    {
        let d = app.contacts.lock().unwrap();
        let keys = d
            .search("")
            .iter()
            .filter(|c| c.name == "Minh Thư" || c.name == "Nhóm Dự án")
            .map(crate::contacts::pin_identity)
            .collect();
        drop(d);
        app.popup_mgr.set_pinned_conversations(keys);
    }
    let mut theme = Theme::dark();
    theme.motion = motion;
    let context = Context::new(theme);
    let mut fonts = cpui::FontSet::default();
    fonts.ui = vec![cpui::FontSpec::Name("Noto Sans".into())];
    let target = Offscreen::with_fonts(360., 720., 1., &fonts).unwrap();
    (Panel(app, 122_400_000), context, target, env)
}

fn frame(p: &mut Panel, c: &mut Context, t: &mut Offscreen, now: i64) -> cpui::FrameOutput {
    p.1 = now;
    c.frame(t, p)
}

fn run_update(p: &mut Panel) {
    cpui::doctest::update(|control| p.0.update(control));
}

fn persisted_closed(env: &Path) -> bool {
    settings::load(env).unwrap().unwrap().contacts_closed
}

#[test]
fn contacts_b2b_slide_open_close_240ms_and_respects_b2a_state() {
    let (mut p, mut c, mut t, env) = setup(3, 1.0, false);
    let t0 = 122_400_000i64;
    // Tray enables background (starts hidden); edge hover opens the panel:
    // state opens immediately, slide runs 0 -> 1 over 240ms.
    p.0.bus.push(AppMsg::Contacts);
    run_update(&mut p);
    assert_eq!(p.0.contacts_panel_state.mode(), crate::contacts_panel_state::Mode::Hidden);
    assert!(p.0.contacts_panel_state.tray_checked());
    p.0.bus.push(AppMsg::ContactsEdgeHover);
    run_update(&mut p);
    assert_eq!(p.0.contacts_panel_state.mode(), crate::contacts_panel_state::Mode::Open);
    assert!(p.0.contacts_panel_state.tray_checked());
    let out = frame(&mut p, &mut c, &mut t, t0);
    assert!(!out.close_window && !out.hide_window);
    assert_eq!(p.0.contacts_slide.progress(), 0.0, "slide starts at t=0");
    frame(&mut p, &mut c, &mut t, t0 + 120);
    assert!((p.0.contacts_slide.progress() - 0.875).abs() < 1e-4, "ease-out-cubic mid=0.875");
    frame(&mut p, &mut c, &mut t, t0 + 240);
    assert!((p.0.contacts_slide.progress() - 1.0).abs() < 1e-6, "slide ends at 240ms");
    assert_eq!(persisted_closed(&env), false);
    assert!(p.0.contacts_panel_state.tray_checked());

    // × during motion: state closes + persists immediately, close window deferred
    // 240ms while slide fades/slides out. Animation never writes persist or ✓.
    c.input.pointer = Some((322., 41.));
    frame(&mut p, &mut c, &mut t, t0 + 240);
    c.input.pressed = true;
    frame(&mut p, &mut c, &mut t, t0 + 240);
    c.input.released = true;
    let click_out = frame(&mut p, &mut c, &mut t, t0 + 240);
    assert!(!click_out.close_window, "close waits for the 240ms slide-out");
    let msgs = p.0.bus.drain();
    assert!(msgs.iter().any(|m| matches!(m, AppMsg::ContactsCloseExplicit)));
    for m in msgs {
        p.0.bus.push(m);
    }
    run_update(&mut p);
    assert_eq!(p.0.contacts_panel_state.mode(), crate::contacts_panel_state::Mode::Closed);
    assert!(!p.0.contacts_panel_state.tray_checked());
    assert_eq!(persisted_closed(&env), true, "× still persists immediately");
    let t1 = t0 + 240;
    let out0 = frame(&mut p, &mut c, &mut t, t1);
    assert!(!out0.close_window);
    let out_mid = frame(&mut p, &mut c, &mut t, t1 + 120);
    assert!((p.0.contacts_slide.progress() - 0.125).abs() < 1e-4, "slide-out mid=0.125");
    assert!(!out_mid.close_window, "window stays until slide-out finishes");
    assert_eq!(persisted_closed(&env), true, "animation must not rewrite persist");
    assert!(!p.0.contacts_panel_state.tray_checked(), "animation must not change ✓");
    let out_end = frame(&mut p, &mut c, &mut t, t1 + 240);
    assert_eq!(p.0.contacts_slide.progress(), 0.0);
    assert!(out_end.close_window, "window closes when slide-out completes");
    assert_eq!(persisted_closed(&env), true);
    assert!(!p.0.contacts_panel_state.tray_checked());

    // Re-enable via tray, then edge hover to reopen; then hide via Esc:
    // slide-out keeps ✓ and never writes persisted closed (b2a hide semantics).
    p.0.bus.push(AppMsg::Contacts);
    run_update(&mut p);
    assert_eq!(p.0.contacts_panel_state.mode(), crate::contacts_panel_state::Mode::Hidden);
    assert_eq!(persisted_closed(&env), false, "tray enable persists false");
    p.0.bus.push(AppMsg::ContactsEdgeHover);
    run_update(&mut p);
    assert_eq!(p.0.contacts_panel_state.mode(), crate::contacts_panel_state::Mode::Open);
    let t2 = 200_000_000i64;
    frame(&mut p, &mut c, &mut t, t2);
    frame(&mut p, &mut c, &mut t, t2 + 240);
    assert!((p.0.contacts_slide.progress() - 1.0).abs() < 1e-6);
    c.input.pointer = None;
    c.input.keys.push(cpui::Key::Escape);
    let esc = frame(&mut p, &mut c, &mut t, t2 + 240);
    c.input.keys.clear();
    assert!(!esc.hide_window, "Esc hide waits for slide-out when motion is on");
    let msgs = p.0.bus.drain();
    assert!(msgs.iter().any(|m| matches!(m, AppMsg::ContactsHideTemp)));
    assert!(!msgs.iter().any(|m| matches!(m, AppMsg::ContactsCloseExplicit)));
    for m in msgs {
        p.0.bus.push(m);
    }
    run_update(&mut p);
    assert_eq!(p.0.contacts_panel_state.mode(), crate::contacts_panel_state::Mode::Hidden);
    assert!(p.0.contacts_panel_state.tray_checked(), "hide keeps ✓ / background on");
    assert_eq!(persisted_closed(&env), false, "hide tạm must not write persist");
    let th = t2 + 240;
    let h0 = frame(&mut p, &mut c, &mut t, th);
    assert!(!h0.hide_window);
    let h_mid = frame(&mut p, &mut c, &mut t, th + 120);
    assert!(!h_mid.hide_window);
    assert_eq!(persisted_closed(&env), false, "slide-out never writes persist");
    assert!(p.0.contacts_panel_state.tray_checked(), "slide-out never changes ✓");
    let h_end = frame(&mut p, &mut c, &mut t, th + 240);
    assert!(h_end.hide_window, "window hides when slide-out completes");
    assert!(!h_end.close_window);
    assert_eq!(persisted_closed(&env), false);
    assert!(p.0.contacts_panel_state.tray_checked());
    std::fs::remove_dir_all(env.parent().unwrap()).unwrap();
}

#[test]
fn contacts_b2b_scrollbar_is_overlay_and_content_never_shifts() {
    let (mut p_long, mut c_long, mut t_long, env_long) = setup(24, 0.0, false);
    let now = 122_400_000i64;
    for _ in 0..4 {
        frame(&mut p_long, &mut c_long, &mut t_long, now);
    }
    let long = t_long.snapshot().pixels.to_vec();
    let save = |pixels: &[u32], name: &str| {
        if let Ok(dir) = std::env::var("IMPL_B2B_RESULTS") {
            let bytes: Vec<_> = pixels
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
            image::save_buffer(
                std::path::Path::new(&dir).join(name),
                &bytes,
                360,
                720,
                image::ColorType::Rgba8,
            )
            .unwrap();
        }
    };
    save(&long, "impl-b2b-panel-360.png");
    // Scrollbar visible on overflow at rest (mock-b position x=350..356, y=335..453).
    let long_bar = long[340 * 360 + 352] & 0x00ff_ffff;
    assert_eq!(long_bar, 0x0041_4447, "overlay scrollbar drawn at mock-b rest rect");
    // Short list (3 rows, no overflow): no scrollbar, same top rows.
    let (mut p_short, mut c_short, mut t_short, env_short) = setup(3, 0.0, false);
    for _ in 0..4 {
        frame(&mut p_short, &mut c_short, &mut t_short, now);
    }
    let short = t_short.snapshot().pixels.to_vec();
    assert_ne!(
        short[340 * 360 + 352] & 0x00ff_ffff, long_bar,
        "scrollbar hidden when rows fit"
    );
    // Horizontal proof: rows 0..3 occupy the same pixels whether the scrollbar
    // is shown or hidden — showing it never narrows/shifts the content.
    for y in 294..522 {
        let a = &long[y * 360..y * 360 + 348];
        let b = &short[y * 360..y * 360 + 348];
        assert_eq!(a, b, "content row pixels shifted horizontally at y={y}");
    }
    // Right-aligned row time/badge stay put as well (full 348px content width).
    // Scroll the long list: overlay thumb moves, content still 348px wide.
    c_long.input.pointer = Some((120., 400.));
    c_long.input.scroll_began = true;
    c_long.input.scroll = 100_000.0;
    let _ = frame(&mut p_long, &mut c_long, &mut t_long, now);
    let scrolled_value = p_long.0.contacts_view.scroll;
    assert!(scrolled_value > 0., "scroll moved");
    c_long.input.scroll = 0.0;
    c_long.input.scroll_began = false;
    c_long.input.pointer = None;
    let _ = frame(&mut p_long, &mut c_long, &mut t_long, now);
    let scrolled = t_long.snapshot().pixels.to_vec();
    save(&scrolled, "impl-b2b-scroll-360.png");
    // Thumb moved down: old top pixel cleared, lower thumb pixel painted.
    assert_ne!(
        scrolled[340 * 360 + 352] & 0x00ff_ffff, long_bar,
        "thumb cleared from rest position after scrolling"
    );
    assert_eq!(
        scrolled[520 * 360 + 352] & 0x00ff_ffff, 0x0041_4447,
        "overlay thumb travels with scroll"
    );
    // Header/footer untouched by scroll.
    for y in (0..294).chain(680..720) {
        let line = y * 360;
        assert_eq!(
            &long[line..line + 360],
            &scrolled[line..line + 360],
            "scroll outside viewport at y={y}"
        );
    }
    std::fs::remove_dir_all(env_long.parent().unwrap()).unwrap();
    std::fs::remove_dir_all(env_short.parent().unwrap()).unwrap();
}
