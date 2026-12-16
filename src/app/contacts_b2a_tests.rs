//! Host adapter evidence for atom impl-b2a: × full close persists across
//! restart, tray "Danh bạ" ✓ toggles both ways, and Esc / pointer-leave hides
//! temporarily while keeping ✓ without writing persisted-closed state.
use super::*;

struct Panel(NotifyApp);
impl App for Panel {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.0.contacts_ui_at(ui, 122_400_000);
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
    (Panel(app), context, target, env)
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

#[test]
fn contacts_b2a_close_button_persists_closed_across_restart() {
    let (mut p, mut c, mut t, env) = setup(false);
    assert_eq!(persisted_closed(&env), false);
    // Open through the tray: ✓ is on (panel logically open).
    p.0.bus.push(AppMsg::Contacts);
    run_update(&mut p);
    assert_eq!(p.0.contacts_panel_state.mode(), crate::contacts_panel_state::Mode::Open);
    assert!(p.0.contacts_panel_state.tray_checked());
    assert_eq!(persisted_closed(&env), false, "opening clears persisted closed");
    // × in the header closes the window immediately and asks the host to persist.
    let out = click(&mut p, &mut c, &mut t, 322., 41.);
    assert!(out.close_window, "× closes the panel window");
    assert!(!out.hide_window, "× is a full close, not a temporary hide");
    let msgs = p.0.bus.drain();
    assert!(msgs.iter().any(|m| matches!(m, AppMsg::ContactsCloseExplicit)));
    for m in msgs {
        p.0.bus.push(m);
    }
    run_update(&mut p);
    assert_eq!(p.0.contacts_panel_state.mode(), crate::contacts_panel_state::Mode::Closed);
    assert_eq!(p.0.contacts_panel_state.mode(), crate::contacts_panel_state::Mode::Closed,
        "× is not a temp hide");
    assert!(p.0.contacts_panel_state.persisted_closed());
    assert!(!p.0.contacts_panel_state.tray_checked(), "✓ removed after ×");
    // Persisted state read back from disk after restart = closed.
    assert_eq!(persisted_closed(&env), true, "× writes ZRUST_NOTIFY_CONTACTS_CLOSED=true");
    let restarted = crate::contacts_panel_state::PanelState::from_persisted(persisted_closed(&env));
    assert_eq!(restarted.tray_checked(), false);
    let mut restarted = restarted;
    assert_eq!(restarted.startup(), None, "restart must not auto-open the panel");
    std::fs::remove_dir_all(env.parent().unwrap()).unwrap();
}

#[test]
fn contacts_b2a_tray_toggle_checks_and_unchecks_both_directions() {
    let (mut p, mut c, mut t, env) = setup(true);
    // Persisted closed from a previous ×: tray ✓ off.
    assert!(!p.0.contacts_panel_state.tray_checked());
    // Tray click while closed → open, ✓ on.
    p.0.bus.push(AppMsg::Contacts);
    run_update(&mut p);
    assert_eq!(p.0.contacts_panel_state.mode(), crate::contacts_panel_state::Mode::Open);
    assert!(p.0.contacts_panel_state.tray_checked(), "✓ when opened via tray");
    assert_eq!(persisted_closed(&env), false);
    // Tray click while open → close, ✓ off, persisted closed.
    p.0.bus.push(AppMsg::Contacts);
    run_update(&mut p);
    assert_eq!(p.0.contacts_panel_state.mode(), crate::contacts_panel_state::Mode::Closed);
    assert!(!p.0.contacts_panel_state.tray_checked(), "tray toggle-close removes ✓");
    assert_eq!(persisted_closed(&env), true);
    // Tray click again → open, ✓ on.
    p.0.bus.push(AppMsg::Contacts);
    run_update(&mut p);
    assert!(p.0.contacts_panel_state.tray_checked());
    // Open via tray, then ×: ✓ must drop too (two-way sync from both closes).
    c.input.pointer = Some((120., 330.));
    c.frame(&mut t, &mut p);
    let out = click(&mut p, &mut c, &mut t, 322., 41.);
    assert!(out.close_window);
    run_update(&mut p);
    assert!(!p.0.contacts_panel_state.tray_checked(), "× removes ✓ after tray open");
    assert_eq!(persisted_closed(&env), true);
    std::fs::remove_dir_all(env.parent().unwrap()).unwrap();
}

#[test]
fn contacts_b2a_escape_and_pointer_leave_hide_temp_keep_check_and_persist() {
    let (mut p, mut c, mut t, env) = setup(false);
    p.0.bus.push(AppMsg::Contacts);
    run_update(&mut p);
    assert_eq!(p.0.contacts_panel_state.mode(), crate::contacts_panel_state::Mode::Open);
    assert_eq!(persisted_closed(&env), false);
    // Pointer enters the panel, then leaves the window → temporary hide.
    c.input.pointer = Some((120., 330.));
    c.frame(&mut t, &mut p);
    c.input.pointer = None;
    let out = c.frame(&mut t, &mut p);
    assert!(out.hide_window, "pointer leave hides the panel window");
    assert!(!out.close_window, "pointer leave must not close the window");
    let msgs = p.0.bus.drain();
    assert!(msgs.iter().any(|m| matches!(m, AppMsg::ContactsHideTemp)));
    assert!(!msgs.iter().any(|m| matches!(m, AppMsg::ContactsCloseExplicit)));
    for m in msgs {
        p.0.bus.push(m);
    }
    run_update(&mut p);
    assert_eq!(p.0.contacts_panel_state.mode(), crate::contacts_panel_state::Mode::HiddenTemp);
    assert!(p.0.contacts_panel_state.tray_checked(), "hide tạm keeps ✓");
    assert_eq!(p.0.contacts_panel_state.persisted_closed(), false);
    assert_eq!(persisted_closed(&env), false, "hide tạm must not write persisted closed");
    // Tray click while temporarily hidden shows it again and keeps ✓.
    p.0.bus.push(AppMsg::Contacts);
    run_update(&mut p);
    assert_eq!(p.0.contacts_panel_state.mode(), crate::contacts_panel_state::Mode::Open);
    assert!(p.0.contacts_panel_state.tray_checked());
    assert_eq!(persisted_closed(&env), false);
    // Esc hides temporarily as well (keeps ✓, no persisted write).
    c.input.pointer = Some((120., 330.));
    c.frame(&mut t, &mut p);
    c.input.keys.push(cpui::Key::Escape);
    let out = c.frame(&mut t, &mut p);
    c.input.keys.clear();
    assert!(out.hide_window, "Esc hides the panel window");
    assert!(!out.close_window, "Esc must not close the window");
    let msgs = p.0.bus.drain();
    assert!(msgs.iter().any(|m| matches!(m, AppMsg::ContactsHideTemp)));
    assert!(!msgs.iter().any(|m| matches!(m, AppMsg::ContactsCloseExplicit)));
    for m in msgs {
        p.0.bus.push(m);
    }
    run_update(&mut p);
    assert_eq!(p.0.contacts_panel_state.mode(), crate::contacts_panel_state::Mode::HiddenTemp);
    assert!(p.0.contacts_panel_state.tray_checked(), "Esc hide tạm keeps ✓");
    assert_eq!(persisted_closed(&env), false, "Esc hide tạm must not write persisted closed");
    // A restart after only temporary hide still auto-opens (persist unchanged).
    let mut restarted = crate::contacts_panel_state::PanelState::from_persisted(persisted_closed(&env));
    assert!(restarted.startup().is_some());
    std::fs::remove_dir_all(env.parent().unwrap()).unwrap();
}
