//! Host adapter evidence for addendum owner 2026-12-17 07:44:
//! tray "Danh bạ" = background-run toggle (✓), enabled starts hidden,
//! edge hover unhides, leaving 1s hides (return <1s cancels), Esc hides
//! while staying enabled, × disables + persists, restart matches ✓.
use super::*;

struct Panel(NotifyApp, i64);
impl App for Panel {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.0.contacts_ui_at(ui, self.1);
    }
}

fn setup(contacts_closed: bool) -> (Panel, Context, Offscreen, PathBuf) {
    let mut app = traycrash_app(7);
    let rows: Vec<_> = [
        ("Minh Thư", "Bạn: Hẹn gặp bạn chiều nay nhé!", 3, false),
        ("Hoàng Anh", "Mình đã gửi tài liệu cho bạn rồi.", 1, false),
        ("Nhóm Dự án", "Phương: Cả nhóm xem bản thiết kế mới nhé", 12, true),
    ]
    .iter()
    .enumerate()
    .map(|(i, (name, text, unread, group))| {
        serde_json::json!({
            "conv_id": format!("c{i}"),
            "thread": if *group { "group" } else { "user" },
            "name": name,
            "unread_count": unread,
            "last_message": {"text": text, "ts": 1},
        })
    })
    .collect();
    {
        let mut d = app.contacts.lock().unwrap();
        assert!(d.start_load(7, "work"));
        assert!(d.apply_page(
            7,
            "work",
            crate::contacts::NodePage::parse(&serde_json::json!({"items": rows})).unwrap()
        ));
    }
    let dir = std::env::temp_dir().join(format!(
        "contacts-b2a-{}-{}",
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
    let mut theme = Theme::dark();
    theme.motion = 0.;
    let context = Context::new(theme);
    let mut fonts = cpui::FontSet::default();
    fonts.ui = vec![cpui::FontSpec::Name("Noto Sans".into())];
    let target = Offscreen::with_fonts(360., 720., 1., &fonts).unwrap();
    (Panel(app, 122_400_000), context, target, env)
}

fn click(p: &mut Panel, c: &mut Context, t: &mut Offscreen, x: f32, y: f32) -> cpui::FrameOutput {
    c.input.pointer = Some((x, y));
    c.frame(t, p);
    c.input.pressed = true;
    c.frame(t, p);
    c.input.released = true;
    c.frame(t, p)
}

fn run_update(p: &mut Panel) {
    cpui::doctest::update(|control| p.0.update(control));
}

fn persisted_closed(env: &Path) -> bool {
    settings::load(env).unwrap().unwrap().contacts_closed
}

fn toggle_tray(p: &mut Panel) {
    p.0.bus.push(AppMsg::Contacts);
    run_update(p);
}

fn edge_hover(p: &mut Panel) {
    p.0.bus.push(AppMsg::ContactsEdgeHover);
    run_update(p);
}

fn flush_bus(p: &mut Panel) {
    let msgs = p.0.bus.drain();
    for m in msgs {
        p.0.bus.push(m);
    }
    run_update(p);
}

#[test]
fn contacts_b2a_tray_toggles_background_run_and_persists_across_restart() {
    use crate::contacts_panel_state::Mode;
    let (mut p, _c, _t, env) = setup(true);
    // Persisted off → no ✓, edge hover does nothing (no background run).
    assert_eq!(p.0.contacts_panel_state.mode(), Mode::Closed);
    assert!(!p.0.contacts_panel_state.tray_checked());
    edge_hover(&mut p);
    assert_eq!(p.0.contacts_panel_state.mode(), Mode::Closed, "off: edge must not show");
    // Tray click ON → ✓, enabled+hidden, persist false.
    toggle_tray(&mut p);
    assert_eq!(p.0.contacts_panel_state.mode(), Mode::Hidden, "enabled starts hidden");
    assert!(p.0.contacts_panel_state.tray_checked(), "✓ = background running");
    assert_eq!(persisted_closed(&env), false);
    // Edge hover → unhide (Open), still ✓.
    edge_hover(&mut p);
    assert_eq!(p.0.contacts_panel_state.mode(), Mode::Open);
    assert!(p.0.contacts_panel_state.tray_checked());
    // Tray click OFF while open → fully closed, ✓ clears, persist true.
    toggle_tray(&mut p);
    assert_eq!(p.0.contacts_panel_state.mode(), Mode::Closed);
    assert!(!p.0.contacts_panel_state.tray_checked());
    assert_eq!(persisted_closed(&env), true);
    // Restart reads persisted closed: off, startup does nothing, edge dead.
    let mut restarted = crate::contacts_panel_state::PanelState::from_persisted(persisted_closed(&env));
    assert_eq!(restarted.startup(), None);
    assert!(!restarted.tray_checked());
    assert_eq!(restarted.edge_hover(), None);
    // Tray click ON again, restart while enabled → starts hidden with ✓.
    toggle_tray(&mut p);
    assert_eq!(persisted_closed(&env), false);
    let mut restarted_on = crate::contacts_panel_state::PanelState::from_persisted(persisted_closed(&env));
    let start = restarted_on.startup().unwrap();
    assert_eq!(start.effect, crate::contacts_panel_state::Effect::EnableHidden);
    assert!(restarted_on.tray_checked());
    assert_eq!(restarted_on.mode(), Mode::Hidden);
    std::fs::remove_dir_all(env.parent().unwrap()).unwrap();
}

#[test]
fn contacts_b2a_pointer_leave_hides_after_1s_and_return_under_1s_cancels() {
    use crate::contacts_panel_state::Mode;
    let (mut p, mut c, mut t, env) = setup(false);
    toggle_tray(&mut p);
    edge_hover(&mut p);
    assert_eq!(p.0.contacts_panel_state.mode(), Mode::Open);
    let t0 = 122_400_000i64;
    p.1 = t0;
    c.input.pointer = Some((120., 330.));
    c.frame(&mut t, &mut p);
    // Rời chuột tại t0: chưa ẩn ngay.
    c.input.pointer = None;
    p.1 = t0;
    let out = c.frame(&mut t, &mut p);
    assert!(!out.hide_window, "1s timer starts on leave, no immediate hide");
    assert_eq!(p.0.contacts_panel_state.mode(), Mode::Open);
    // Rê lại vào panel trong <1s: hủy hẹn ẩn.
    p.1 = t0 + 400;
    c.input.pointer = Some((120., 330.));
    let out = c.frame(&mut t, &mut p);
    assert!(!out.hide_window);
    p.1 = t0 + 1500;
    let out = c.frame(&mut t, &mut p);
    assert!(!out.hide_window, "returned before 1s cancels pending hide");
    assert!(p.0.contacts_leave_since.is_none());
    // Rời lại và đúng 1s → hide (vẫn chạy nền, ✓ giữ, không persist).
    c.input.pointer = None;
    p.1 = t0 + 2000;
    c.frame(&mut t, &mut p);
    p.1 = t0 + 2999;
    let out = c.frame(&mut t, &mut p);
    assert!(!out.hide_window, "not yet 1s");
    p.1 = t0 + 3000;
    let out = c.frame(&mut t, &mut p);
    assert!(out.hide_window, "hide at exactly 1s");
    flush_bus(&mut p);
    assert_eq!(p.0.contacts_panel_state.mode(), Mode::Hidden);
    assert!(p.0.contacts_panel_state.tray_checked(), "still running background ✓");
    assert_eq!(persisted_closed(&env), false);
    // Rê mép lại → unhide lại.
    edge_hover(&mut p);
    assert_eq!(p.0.contacts_panel_state.mode(), Mode::Open);
    std::fs::remove_dir_all(env.parent().unwrap()).unwrap();
}

#[test]
fn contacts_b2a_escape_hides_immediately_keeps_check_and_edge_reopens() {
    use crate::contacts_panel_state::Mode;
    let (mut p, mut c, mut t, env) = setup(false);
    toggle_tray(&mut p);
    edge_hover(&mut p);
    assert_eq!(p.0.contacts_panel_state.mode(), Mode::Open);
    c.input.pointer = Some((120., 330.));
    c.frame(&mut t, &mut p);
    c.input.keys.push(cpui::Key::Escape);
    let out = c.frame(&mut t, &mut p);
    c.input.keys.clear();
    assert!(out.hide_window, "Esc hides immediately");
    assert!(!out.close_window);
    flush_bus(&mut p);
    assert_eq!(p.0.contacts_panel_state.mode(), Mode::Hidden);
    assert!(p.0.contacts_panel_state.tray_checked(), "Esc keeps background ✓");
    assert_eq!(persisted_closed(&env), false, "Esc never persists closed");
    edge_hover(&mut p);
    assert_eq!(p.0.contacts_panel_state.mode(), Mode::Open, "edge hover reopens");
    std::fs::remove_dir_all(env.parent().unwrap()).unwrap();
}

#[test]
fn contacts_b2a_close_button_disables_background_clears_check_and_restart() {
    use crate::contacts_panel_state::Mode;
    let (mut p, mut c, mut t, env) = setup(false);
    toggle_tray(&mut p);
    edge_hover(&mut p);
    assert_eq!(p.0.contacts_panel_state.mode(), Mode::Open);
    c.input.pointer = Some((120., 330.));
    c.frame(&mut t, &mut p);
    let out = click(&mut p, &mut c, &mut t, 322., 41.);
    assert!(out.close_window, "× closes panel window immediately (no motion)");
    assert!(!out.hide_window, "× is not a temporary hide");
    flush_bus(&mut p);
    assert_eq!(p.0.contacts_panel_state.mode(), Mode::Closed);
    assert!(!p.0.contacts_panel_state.tray_checked(), "× clears ✓ / background off");
    assert!(p.0.contacts_panel_state.persisted_closed());
    assert_eq!(persisted_closed(&env), true);
    edge_hover(&mut p);
    assert_eq!(p.0.contacts_panel_state.mode(), Mode::Closed, "edge dead after ×");
    let mut restarted = crate::contacts_panel_state::PanelState::from_persisted(persisted_closed(&env));
    assert_eq!(restarted.startup(), None);
    assert!(!restarted.tray_checked());
    std::fs::remove_dir_all(env.parent().unwrap()).unwrap();
}
