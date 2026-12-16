//! Executes the production app -> Directory -> CPUI -> app-message adapter.
use super::*;
struct Panel(NotifyApp);
impl App for Panel {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.0.contacts_ui_at(ui, 122_400_000);
    }
}
fn setup() -> (Panel, Context, Offscreen) {
    let mut app = traycrash_app(7);
    // 24 real conversations in the fixture: the 5 rows visible at scroll 0 match
    // the mock-b reference; the remaining 19 are reachable by scrolling.
    let entries: Vec<(&str, &str, u32, i64, i64, bool)> = {
        let mut v: Vec<(&str, &str, u32, i64, i64, bool)> = vec![
            ("Minh Thư", "Bạn: Hẹn gặp bạn chiều nay nhé!", 3, 9, 41, false),
            ("Hoàng Anh", "Mình đã gửi tài liệu cho bạn rồi.", 1, 9, 32, false),
            ("Nhóm Dự án", "Phương: Cả nhóm xem bản thiết kế mới nhé", 12, 9, 18, true),
            ("Lan Ngọc", "Cảm ơn bạn, hẹn gặp lại!", 0, 0, 0, false),
            ("Quốc Huy", "Ảnh đã được gửi thành công", 0, 0, 0, false),
        ];
        let rest: [(&str, &str, u32, i64, bool); 19] = [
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
        for (name, text, unread, h, group) in rest {
            v.push((name, text, unread, h, 0, group));
        }
        v
    };
    let rows: Vec<_> = entries.iter().enumerate().map(|(i, (name, text, unread, h, m, group))| serde_json::json!({
        "conv_id": format!("c{i}"), "thread": if *group {"group"} else {"user"},
        "name": name, "unread_count": unread,
        "last_message": {"text": text, "ts": if *h > 0 {86_400_000+h*3_600_000+m*60_000} else if *m > 0 {m*60_000} else {1}},
    })).collect();
    {
        let mut d = app.contacts.lock().unwrap();
        assert!(d.start_load(7, "work"));
        assert!(d.apply_page(
            7,
            "work",
            crate::contacts::NodePage::parse(&serde_json::json!({"items":rows})).unwrap()
        ));
        let keys = d
            .search("")
            .iter()
            .filter(|c| c.name == "Minh Thư" || c.name == "Nhóm Dự án")
            .map(crate::contacts::pin_identity)
            .collect();
        app.popup_mgr.set_pinned_conversations(keys);
    }
    let mut theme = Theme::dark();
    theme.motion = 0.;
    let context = Context::new(theme);
    let mut fonts = cpui::FontSet::default();
    fonts.ui = vec![cpui::FontSpec::Name("Noto Sans".into())];
    let target = Offscreen::with_fonts(360., 720., 1., &fonts).unwrap();
    (Panel(app), context, target)
}
fn click(p: &mut Panel, c: &mut Context, t: &mut Offscreen, x: f32, y: f32) -> bool {
    c.input.pointer = Some((x, y));
    c.frame(t, p);
    c.input.pressed = true;
    c.frame(t, p);
    c.input.released = true;
    c.frame(t, p).close_window
}
#[test]
fn contacts_b1_real_adapter_toggles_selects_searches_and_closes() {
    let (mut p, mut c, mut t) = setup();
    let dir = std::env::temp_dir().join(format!("contacts-b1-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let env = dir.join("settings.env");
    settings::save(&env, &Settings::default()).unwrap();
    p.0.env_path = Some(env);
    let contact = p.0.contacts.lock().unwrap().search("Minh Thư")[0].clone();
    let ident = crate::contacts::pin_identity(&contact);
    for (x, kind) in [
        (263., crate::contacts_panel_state::ToggleKind::Pin),
        (294., crate::contacts_panel_state::ToggleKind::Filter),
        (325., crate::contacts_panel_state::ToggleKind::AutoImage),
    ] {
        for _ in 0..2 {
            click(&mut p, &mut c, &mut t, x, 348.);
            let msgs = p.0.bus.drain();
            assert!(msgs.iter().any(|m| matches!(m,AppMsg::ContactToggle(7,who,k) if crate::contacts::pin_identity(who) == ident && *k == kind)));
            for m in msgs {
                p.0.bus.push(m);
            }
            cpui::doctest::update(|control| p.0.update(control));
        }
    }
    assert!(p.0.popup_mgr.pinned_conversations().contains(&ident));
    assert!(!p.0.filter_prefs.enabled("work", &contact.popup_key()));
    assert!(!p.0.image_prefs.enabled("work", &contact.popup_key()));
    click(&mut p, &mut c, &mut t, 120., 330.);
    assert!(p.0.bus.drain().iter().any(|m|matches!(m,AppMsg::ContactSelected(7,who) if crate::contacts::pin_identity(who) == ident)));
    click(&mut p, &mut c, &mut t, 280., 41.);
    assert!(p.0.contacts_view.unread_only);
    click(&mut p, &mut c, &mut t, 280., 41.);
    assert!(!p.0.contacts_view.unread_only);
    click(&mut p, &mut c, &mut t, 120., 100.);
    c.input.text = "Hoàng".into();
    c.frame(&mut t, &mut p);
    c.frame(&mut t, &mut p);
    assert_eq!(p.0.contacts_view.query, "Hoàng");
    click(&mut p, &mut c, &mut t, 120., 330.);
    assert!(p
        .0
        .bus
        .drain()
        .iter()
        .any(|m| matches!(m,AppMsg::ContactSelected(7,who) if who.name == "Hoàng Anh")));
    let out = click(&mut p, &mut c, &mut t, 322., 41.);
    assert!(out);
    std::fs::remove_dir_all(dir).unwrap();
}
#[test]
fn contacts_b1_retry_control_reaches_host_retry_handler() {
    let (mut p, mut c, mut t) = setup();
    // Empty directory, first page in flight: loading state is host-driven.
    {
        let mut d = p.0.contacts.lock().unwrap();
        *d = crate::contacts::Directory::default();
        assert!(d.start_load(7, "work"));
    }
    c.frame(&mut t, &mut p);
    assert!(p.0.contacts_view.loading && !p.0.contacts_view.failed);
    // Clicking where the retry button would be must not emit Retry while loading.
    click(&mut p, &mut c, &mut t, 180., 498.);
    assert!(!p.0.bus.drain().iter().any(|m| matches!(m, AppMsg::ContactsRetry)));
    // Fetch fails with no rows: the empty-failed body shows the retry button.
    {
        let mut d = p.0.contacts.lock().unwrap();
        assert!(d.fail_load(
            7,
            "work",
            crate::contacts::LoadErrorKind::Network
        ));
    }
    c.frame(&mut t, &mut p);
    assert!(p.0.contacts_view.failed && !p.0.contacts_view.loading);
    click(&mut p, &mut c, &mut t, 180., 498.);
    let msgs = p.0.bus.drain();
    assert!(msgs.iter().any(|m| matches!(m, AppMsg::ContactsRetry)));
    for m in msgs {
        p.0.bus.push(m);
    }
    cpui::doctest::update(|control| p.0.update(control));
    // Handler ran without a session: stamped NotConnected on the directory.
    assert!(matches!(
        p.0.contacts.lock().unwrap().load_state(),
        crate::contacts::LoadState::Failed(crate::contacts::LoadErrorKind::NotConnected)
    ));
    // Rows on screen + failed next page: strip retry keeps rows visible.
    {
        let mut d = p.0.contacts.lock().unwrap();
        assert!(d.start_load(7, "work"));
        let page = crate::contacts::NodePage::parse(&serde_json::json!({
            "items": [{
                "conv_id": "x1", "thread": "user", "name": "Minh Thư", "unread_count": 3,
                "last_message": {"text": "Bạn: Hẹn gặp bạn chiều nay nhé!", "ts": 86_400_000 + 9 * 3_600_000 + 41 * 60_000}
            }]
        }))
        .unwrap();
        assert!(d.apply_page(7, "work", page));
        assert!(d.start_reload_first_page(7, "work"));
        assert!(d.fail_load(7, "work", crate::contacts::LoadErrorKind::Network));
    }
    c.frame(&mut t, &mut p);
    assert!(p.0.contacts_view.failed);
    click(&mut p, &mut c, &mut t, 301., 667.);
    assert!(p.0.bus.drain().iter().any(|m| matches!(m, AppMsg::ContactsRetry)));
    assert_eq!(p.0.contacts.lock().unwrap().search("").len(), 1);
}
#[test]
fn contacts_b1_render_from_real_directory_projection() {
    let (mut p, mut c, mut t) = setup();
    for _ in 0..4 {
        c.frame(&mut t, &mut p);
    }
    let out = std::env::var("IMPL_B1_FIX_RESULTS").or_else(|_| std::env::var("IMPL_B1_RESULTS"));
    let save = |t: &Offscreen, name: &str| {
        if let Ok(dir) = &out {
            let snap = t.snapshot();
            let bytes: Vec<_> = snap
                .pixels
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
                std::path::Path::new(dir).join(name),
                &bytes,
                snap.width,
                snap.height,
                image::ColorType::Rgba8,
            )
            .unwrap();
        }
    };
    save(&t, "impl-b1-fix-panel-360.png");
    assert_eq!(p.0.contacts.lock().unwrap().search("").len(), 24);
    assert_eq!(p.0.popup_mgr.pinned_conversations().len(), 2);
    // Scroll the recent list: the remaining 19 rows must be reachable.
    c.input.pointer = Some((120., 400.));
    c.input.scroll_began = true;
    c.input.scroll = 100_000.0;
    c.frame(&mut t, &mut p);
    let scrolled = p.0.contacts_view.scroll;
    assert!(scrolled > 1000., "scroll did not move: {scrolled}");
    c.input.scroll = 0.0;
    c.input.scroll_began = false;
    c.input.pointer = None;
    c.frame(&mut t, &mut p);
    save(&t, "impl-b1-fix-scroll-360.png");
}
