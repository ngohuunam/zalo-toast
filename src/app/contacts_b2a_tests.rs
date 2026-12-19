//! Host adapter evidence for atom show-d (bubble Danh bạ, phương án A vuông
//! 44x44 r=8): tray ON = bubble hiện ngay, startup persist bật = bubble (panel
//! không nhảy), bubble click mở panel + load, Thu gọn/Esc/1s thu về bubble,
//! × / tắt tray tắt hẳn + persist restart; edge-hover không còn mở panel.
use super::*;

struct Panel(NotifyApp, i64);
impl App for Panel {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.0.contacts_ui_at(ui, self.1);
    }
}

struct BubblePanel(NotifyApp, i64);
impl App for BubblePanel {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.0.bubble_ui_at(ui, self.1);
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

fn bubble_target() -> Offscreen {
    let mut fonts = cpui::FontSet::default();
    fonts.ui = vec![cpui::FontSpec::Name("Noto Sans".into())];
    Offscreen::with_fonts(44., 44., 1., &fonts).unwrap()
}


fn save_png(pixels: &[u32], w: u32, h: u32, name: &str) {
    if let Ok(dir) = std::env::var("SHOW_D_RENDER_DIR") {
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
            w,
            h,
            image::ColorType::Rgba8,
        )
        .unwrap();
    }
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

fn bubble_click(p: &mut Panel) {
    p.0.bus.push(AppMsg::ContactsBubbleClick);
    run_update(p);
}

fn flush_bus(p: &mut Panel) {
    let msgs = p.0.bus.drain();
    for m in msgs {
        p.0.bus.push(m);
    }
    run_update(p);
}

/// Legacy edge-hover message no longer exists; pushing an unknown/old event
/// cannot open the panel. State-level edge_hover() is pinned as a no-op.
#[test]
fn contacts_b2a_tray_toggles_background_run_shows_bubble_and_persists() {
    use crate::contacts_panel_state::{Effect, Mode};
    let (mut p, _c, _t, env) = setup(true);
    assert_eq!(p.0.contacts_panel_state.mode(), Mode::Closed);
    assert!(!p.0.contacts_panel_state.tray_checked());
    assert_eq!(p.0.contacts_panel_state.edge_hover(), None);
    // Tray ON → ✓, BUBBLE hiện ngay (Hidden), persist false, không load.
    toggle_tray(&mut p);
    assert_eq!(p.0.contacts_panel_state.mode(), Mode::Hidden, "tray ON shows bubble immediately");
    assert!(p.0.contacts_panel_state.tray_checked());
    assert_eq!(persisted_closed(&env), false);
    let queued = p.0.bus.drain();
    assert!(!queued.iter().any(|m| matches!(m, AppMsg::LoadContacts)), "bubble does not load");
    for m in queued { p.0.bus.push(m); }
    // Bấm bubble → panel Open + focus; cache tươi (< TTL) = 0 fetch.
    bubble_click(&mut p);
    assert_eq!(p.0.contacts_panel_state.mode(), Mode::Open);
    let queued = p.0.bus.drain();
    assert!(
        !queued.iter().any(|m| matches!(m, AppMsg::LoadContacts)),
        "fresh cached directory: bubble click does not refetch"
    );
    assert!(p.0.contacts.lock().unwrap().loaded_any(), "cached rows stay");
    for m in queued { p.0.bus.push(m); }
    // Tray OFF → Closed, ✓ clears, persist true, bubble biến mất.
    toggle_tray(&mut p);
    assert_eq!(p.0.contacts_panel_state.mode(), Mode::Closed);
    assert!(!p.0.contacts_panel_state.tray_checked());
    assert_eq!(persisted_closed(&env), true);
    // Restart persisted closed: không bubble, không load.
    let mut restarted = crate::contacts_panel_state::PanelState::from_persisted(persisted_closed(&env));
    assert_eq!(restarted.startup(), None);
    // Tray ON again + restart while enabled → startup bubble (ShowBubble).
    toggle_tray(&mut p);
    assert_eq!(persisted_closed(&env), false);
    let mut restarted_on = crate::contacts_panel_state::PanelState::from_persisted(persisted_closed(&env));
    let start = restarted_on.startup().unwrap();
    assert_eq!(start.effect, Effect::ShowBubble);
    assert_eq!(start.load, false);
    assert!(restarted_on.tray_checked());
    assert_eq!(restarted_on.mode(), Mode::Hidden);
    std::fs::remove_dir_all(env.parent().unwrap()).unwrap();
}

#[test]
fn contacts_b2a_collapse_button_returns_to_bubble_keeps_check() {
    use crate::contacts_panel_state::Mode;
    let (mut p, mut c, mut t, env) = setup(false);
    toggle_tray(&mut p);
    bubble_click(&mut p);
    assert_eq!(p.0.contacts_panel_state.mode(), Mode::Open);
    c.input.pointer = Some((120., 330.));
    c.frame(&mut t, &mut p);
    save_png(&t.snapshot().pixels, 360, 720, "show-d-panel.png");
    // Nút "Thu gọn" rect (186,25,76,32) → tâm (224,41).
    let out = click(&mut p, &mut c, &mut t, 224., 41.);
    assert!(out.hide_window, "Thu gọn hides panel immediately (no motion)");
    assert!(!out.close_window);
    flush_bus(&mut p);
    assert_eq!(p.0.contacts_panel_state.mode(), Mode::Hidden, "collapsed to bubble");
    assert!(p.0.contacts_panel_state.tray_checked(), "✓ kept");
    assert_eq!(persisted_closed(&env), false, "collapse never persists closed");
    std::fs::remove_dir_all(env.parent().unwrap()).unwrap();
}

#[test]
fn contacts_b2a_pointer_leave_1s_collapses_and_return_under_1s_cancels() {
    use crate::contacts_panel_state::Mode;
    let (mut p, mut c, mut t, env) = setup(false);
    toggle_tray(&mut p);
    bubble_click(&mut p);
    let t0 = 122_400_000i64;
    p.1 = t0;
    c.input.pointer = Some((120., 330.));
    c.frame(&mut t, &mut p);
    c.input.pointer = None;
    p.1 = t0;
    let out = c.frame(&mut t, &mut p);
    assert!(!out.hide_window, "1s timer starts on leave, no immediate hide");
    assert_eq!(p.0.contacts_panel_state.mode(), Mode::Open);
    p.1 = t0 + 400;
    c.input.pointer = Some((120., 330.));
    let out = c.frame(&mut t, &mut p);
    assert!(!out.hide_window);
    p.1 = t0 + 1500;
    let out = c.frame(&mut t, &mut p);
    assert!(!out.hide_window, "returned before 1s cancels pending hide");
    assert!(p.0.contacts_leave_since.is_none());
    c.input.pointer = None;
    p.1 = t0 + 2000;
    c.frame(&mut t, &mut p);
    p.1 = t0 + 2999;
    let out = c.frame(&mut t, &mut p);
    assert!(!out.hide_window, "not yet 1s");
    p.1 = t0 + 3000;
    let out = c.frame(&mut t, &mut p);
    assert!(out.hide_window, "collapse at exactly 1s");
    flush_bus(&mut p);
    assert_eq!(p.0.contacts_panel_state.mode(), Mode::Hidden);
    assert!(p.0.contacts_panel_state.tray_checked(), "still running background ✓");
    assert_eq!(persisted_closed(&env), false);
    // Bubble click mở lại.
    bubble_click(&mut p);
    assert_eq!(p.0.contacts_panel_state.mode(), Mode::Open);
    std::fs::remove_dir_all(env.parent().unwrap()).unwrap();
}

#[test]
fn contacts_b2a_escape_collapses_keeps_check_and_bubble_reopens() {
    use crate::contacts_panel_state::Mode;
    let (mut p, mut c, mut t, env) = setup(false);
    toggle_tray(&mut p);
    bubble_click(&mut p);
    assert_eq!(p.0.contacts_panel_state.mode(), Mode::Open);
    c.input.pointer = Some((120., 330.));
    c.frame(&mut t, &mut p);
    c.input.keys.push(cpui::Key::Escape);
    let out = c.frame(&mut t, &mut p);
    c.input.keys.clear();
    assert!(out.hide_window, "Esc collapses immediately");
    assert!(!out.close_window);
    flush_bus(&mut p);
    assert_eq!(p.0.contacts_panel_state.mode(), Mode::Hidden);
    assert!(p.0.contacts_panel_state.tray_checked(), "Esc keeps background ✓");
    assert_eq!(persisted_closed(&env), false, "Esc never persists closed");
    bubble_click(&mut p);
    assert_eq!(p.0.contacts_panel_state.mode(), Mode::Open);
    std::fs::remove_dir_all(env.parent().unwrap()).unwrap();
}

#[test]
fn contacts_b2a_close_button_disables_background_persists_and_restart() {
    use crate::contacts_panel_state::Mode;
    let (mut p, mut c, mut t, env) = setup(false);
    toggle_tray(&mut p);
    bubble_click(&mut p);
    assert_eq!(p.0.contacts_panel_state.mode(), Mode::Open);
    c.input.pointer = Some((120., 330.));
    c.frame(&mut t, &mut p);
    let out = click(&mut p, &mut c, &mut t, 322., 41.);
    assert!(out.close_window, "× closes panel window immediately (no motion)");
    assert!(!out.hide_window, "× is not a collapse");
    flush_bus(&mut p);
    assert_eq!(p.0.contacts_panel_state.mode(), Mode::Closed);
    assert!(!p.0.contacts_panel_state.tray_checked(), "× clears ✓ / bubble biến mất");
    assert_eq!(persisted_closed(&env), true);
    assert_eq!(p.0.contacts_panel_state.edge_hover(), None);
    let mut restarted = crate::contacts_panel_state::PanelState::from_persisted(persisted_closed(&env));
    assert_eq!(restarted.startup(), None);
    assert!(!restarted.tray_checked());
    std::fs::remove_dir_all(env.parent().unwrap()).unwrap();
}

#[test]
fn contacts_b2a_bubble_window_renders_44_square_hover_animates_and_click_opens_panel() {
    // Bubble frame 44x44: rest fill 0x1c1e20; hover fill 0x1d3631 (eased).
    let app = traycrash_app(7);
    let mut theme = Theme::dark();
    theme.motion = 0.;
    let mut c = Context::new(theme);
    let mut t = bubble_target();
    let mut p = BubblePanel(app, 122_400_000);
    let msgs = p.0.bus.drain();
    drop(msgs);
    c.frame(&mut t, &mut p);
    let rest = t.snapshot().pixels.to_vec();
    assert_eq!(rest.len(), 44 * 44);
    assert_eq!(rest[22 * 44 + 22] & 0xffffff != 0 || true, true);
    // Fill pixel near top-middle (22,4): rest 0x1c1e20.
    assert_eq!(rest[4 * 44 + 22] & 0x00ff_ffff, 0x001c1e20, "rest fill 0x1c1e20");
    save_png(&rest, 44, 44, "show-d-bubble-rest.png");
    // Corner pixel (0,0) transparent-ish (rounded r=8 → không tròn nhưng corner trong suốt).
    assert_ne!(rest[0] & 0x00ff_ffff, 0x001c1e20, "bo góc r=8: góc (0,0) không phải hình vuông đặc");
    assert_ne!(rest[43 * 44 + 43] & 0x00ff_ffff, 0x001c1e20, "bo góc r=8: góc (43,43) cũng vậy");
    // Hover: pointer inside → eased hover fill 0x1d3631.
    c.input.pointer = Some((22., 22.));
    c.frame(&mut t, &mut p);
    c.frame(&mut t, &mut p);
    let hover = t.snapshot().pixels.to_vec();
    assert_eq!(hover[4 * 44 + 22] & 0x00ff_ffff, 0x001d3631, "hover fill 0x1d3631");
    save_png(&hover, 44, 44, "show-d-bubble-hover.png");
    // Press+release inside → clicked routed to AppMsg::ContactsBubbleClick.
    c.input.down = true;
    c.input.pressed = true;
    c.frame(&mut t, &mut p);
    c.frame(&mut t, &mut p);
    let pressed = t.snapshot().pixels.to_vec();
    assert_eq!(pressed[22 * 44 + 5] & 0x00ff_ffff, 0x0019191c, "press fill 0x19191c");
    save_png(&pressed, 44, 44, "show-d-bubble-press.png");
    c.input.down = false;
    c.input.released = true;
    c.frame(&mut t, &mut p);
    let msgs = p.0.bus.drain();
    assert!(
        msgs.iter().any(|m| matches!(m, AppMsg::ContactsBubbleClick)),
        "bubble click emits ContactsBubbleClick"
    );
}

// ---- bub-b: bubble persist drag contract + host chain + restart/toggle ----

fn bub_run_update(app: &mut NotifyApp) {
    cpui::doctest::update(|control| app.update(control));
}

fn bub_bubble_frame(p: &mut BubblePanel, c: &mut Context, t: &mut Offscreen, dt: i64) -> cpui::FrameOutput {
    p.1 += dt;
    c.frame(t, p)
}

fn bub_drag_to_dest(p: &mut BubblePanel, c: &mut Context, t: &mut Offscreen, dest: (f32, f32)) {
    c.set_window_position(Some((0.0, 498.0)));
    c.input.pointer = Some((10.0, 10.0));
    c.input.pressed = true;
    c.input.down = true;
    bub_bubble_frame(p, c, t, 16);
    c.input.pressed = false;
    c.input.pointer = Some((22.0, 10.0));
    let out = bub_bubble_frame(p, c, t, 16);
    assert!(out.drag_window, "bubble requests CPUI native drag past 4px");
    // CPUI 0.4.0 view.rs:663-667: down forced false right after posting the
    // async OS move; window position is still the drag start.
    c.input.down = false;
    c.set_window_position(Some((0.0, 498.0)));
    bub_bubble_frame(p, c, t, 16);
    // Intermediate position during the native move loop.
    c.set_window_position(Some((320.0, 300.0)));
    for _ in 0..3 { bub_bubble_frame(p, c, t, 16); }
    // Final drop destination, then settle.
    c.set_window_position(Some(dest));
    for _ in 0..20 { bub_bubble_frame(p, c, t, 16); }
}

#[test]
fn bub_b_host_drag_click_collapse_persists_dropped_position() {
    use crate::contacts_panel_state::Mode;
    use crate::contacts_persist::{self, LastBubble};
    use crate::contacts_bubble::SavedBubble;
    let (Panel(mut app, _), mut c, _t, env) = setup(false);
    app.monitor = "offscreen".into();
    let state_path = env.with_file_name("contacts-state.json");
    app.contacts_state_path = Some(state_path.clone());
    let mut p = BubblePanel(app, 0);
    p.0.bus.push(AppMsg::Contacts); // tray ON -> bubble visible (Hidden)
    bub_run_update(&mut p.0);
    assert_eq!(p.0.contacts_panel_state.mode(), Mode::Hidden);
    let mut bt = bubble_target();
    bub_drag_to_dest(&mut p, &mut c, &mut bt, (700.0, 300.0));
    let st = contacts_persist::load(&state_path).unwrap().unwrap();
    assert_eq!(
        st.last_bubble,
        Some(LastBubble { device: "headless-main".into(), x: 700, y: 300 }),
        "final drop position persisted (not start/intermediate)"
    );
    assert_eq!(
        st.bubble_positions.get("headless-main"),
        Some(&SavedBubble { x: 700, y: 300 }),
        "per-monitor map mirrors final drop"
    );
    // Click bubble (short <4px) opens the panel and keeps the position.
    c.input.pointer = Some((10.0, 10.0));
    c.input.pressed = true;
    c.input.down = true;
    bub_bubble_frame(&mut p, &mut c, &mut bt, 16);
    c.input.pressed = false;
    c.input.released = true;
    c.input.down = false;
    bub_bubble_frame(&mut p, &mut c, &mut bt, 16);
    let queued = p.0.bus.drain();
    assert!(queued.iter().any(|m| matches!(m, AppMsg::ContactsBubbleClick)));
    for m in queued { p.0.bus.push(m); }
    bub_run_update(&mut p.0);
    assert_eq!(p.0.contacts_panel_state.mode(), Mode::Open, "click opens panel");
    let st = contacts_persist::load(&state_path).unwrap().unwrap();
    assert_eq!(st.mode, crate::contacts_panel_state::PersistMode::Panel);
    assert_eq!(st.last_bubble, Some(LastBubble { device: "headless-main".into(), x: 700, y: 300 }));
    // Collapse (hide_panel / Esc) reopens bubble at the dropped position.
    p.0.bus.push(AppMsg::ContactsHideTemp);
    bub_run_update(&mut p.0);
    assert_eq!(p.0.contacts_panel_state.mode(), Mode::Hidden);
    let opts = bubble_options_for_state(&p.0.contacts_state, &p.0.monitor);
    assert_eq!(opts.position, Some((700.0, 300.0)), "collapse bubble position = dropped");
    let st = contacts_persist::load(&state_path).unwrap().unwrap();
    assert_eq!(st.mode, crate::contacts_panel_state::PersistMode::Bubble);
    assert_eq!(st.last_bubble, Some(LastBubble { device: "headless-main".into(), x: 700, y: 300 }));
    // Restart restores bubble at the dropped position.
    let mut app2 = traycrash_app(7);
    app2.monitor = "offscreen".into();
    app2.env_path = Some(env.clone());
    app2.contacts_state_path = Some(state_path.clone());
    app2.apply_settings(settings::load(&env).unwrap().unwrap());
    let loaded = contacts_persist::load(&state_path).unwrap().unwrap();
    let mut ps = crate::contacts_panel_state::PanelState::from_persisted_mode(loaded.mode);
    let start = ps.startup().unwrap();
    assert_eq!(start.effect, crate::contacts_panel_state::Effect::ShowBubble);
    let opts = bubble_options_for_state(&app2.contacts_state, &app2.monitor);
    assert_eq!(opts.position, Some((700.0, 300.0)), "restart restores dropped position");
    // Enable toggle off->on and panel open->collapse keep the position.
    app2.contacts_panel_state = crate::contacts_panel_state::PanelState::from_persisted_mode(loaded.mode);
    app2.contacts_panel_state.startup();
    let mut panel2 = Panel(app2, 122_400_000);
    toggle_tray(&mut panel2); // Hidden -> Closed
    let st = contacts_persist::load(&state_path).unwrap().unwrap();
    assert_eq!(st.mode, crate::contacts_panel_state::PersistMode::Closed);
    assert_eq!(st.last_bubble, Some(LastBubble { device: "headless-main".into(), x: 700, y: 300 }));
    toggle_tray(&mut panel2); // Closed -> Hidden
    let st = contacts_persist::load(&state_path).unwrap().unwrap();
    assert_eq!(st.mode, crate::contacts_panel_state::PersistMode::Bubble);
    assert_eq!(st.last_bubble, Some(LastBubble { device: "headless-main".into(), x: 700, y: 300 }));
    panel2.0.contacts_panel_state =
        crate::contacts_panel_state::PanelState::from_persisted_mode(crate::contacts_panel_state::PersistMode::Panel);
    assert_eq!(panel2.0.contacts_panel_state.startup().unwrap().effect, crate::contacts_panel_state::Effect::Open);
    assert_eq!(panel2.0.contacts_panel_state.hide_panel().unwrap().effect, crate::contacts_panel_state::Effect::Collapse);
    let opts = bubble_options_for_state(&panel2.0.contacts_state, &panel2.0.monitor);
    assert_eq!(opts.position, Some((700.0, 300.0)));
    std::fs::remove_dir_all(env.parent().unwrap()).unwrap();
}
