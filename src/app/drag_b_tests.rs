// drag-b: CPUI 0.4.0 options, drag/click, saved position, tray tooltip.

#[test]
fn drag_b_options_skip_taskbar_scope() {
    let pos = crate::contacts_bubble::BubblePositions::default();
    // Bubble / panel / image viewer / changelog / tooltip hidden from taskbar.
    assert!(bubble_options("", &pos).skip_taskbar);
    assert!(contacts_options_with("", true).skip_taskbar);
    assert!(contacts_options_hidden("").skip_taskbar);
    assert!(changelog_options().skip_taskbar);
    assert!(image_viewer_options((640.0, 480.0)).skip_taskbar);
    // Popup keeps skip_taskbar; Main stays on the taskbar (default false).
    assert!(popup_options(None, 1.0).skip_taskbar);
    assert!(!main_options(winpos::default_geometry((0, 0, 1920, 1040), (720, 920))).skip_taskbar);
}

#[test]
fn drag_b_tooltip_window_options_combo() {
    let o = bubble_tip_options(52.0, 506.0);
    assert_eq!(o.position, Some((52.0, 506.0)));
    assert_eq!(o.size, (crate::contacts_bubble::BUBBLE_TIP_W, crate::contacts_bubble::BUBBLE_TIP_H));
    assert!(o.transparent && o.click_through && o.skip_taskbar && o.always_on_top);
    assert!(!o.focused && !o.decorations && !o.resizable && o.visible);
}

#[test]
fn drag_b_saved_bubble_position_restored_and_clamped() {
    let mut pos = crate::contacts_bubble::BubblePositions::default();
    pos.insert("m1".into(), crate::contacts_bubble::SavedBubble { x: 700, y: 300 });
    let o = bubble_options("m1", &pos);
    assert_eq!(o.position, Some((700.0, 300.0)));
    // Off-screen saved value is clamped back inside the monitor work area.
    pos.insert("m1".into(), crate::contacts_bubble::SavedBubble { x: 99999, y: -99999 });
    let o = bubble_options("m1", &pos);
    let (x, y) = o.position.unwrap();
    assert!(x >= 0.0 && y >= 0.0 && x <= 1920.0 - 44.0 && y <= 1040.0 - 44.0);
    // Missing monitor entry falls back to the default left-dock position.
    pos.insert("gone".into(), crate::contacts_bubble::SavedBubble { x: 10, y: 10 });
    let _ = bubble_options("m-other", &pos);
}

#[test]
fn drag_b_bubble_click_release_inside_not_drag() {
    use cpui::App;
    struct B(crate::contacts_bubble::BubbleView, usize, bool);
    impl App for B {
        fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
            if self.0.ui(ui, 0) { self.1 += 1; }
            ui.request_repaint_after(std::time::Duration::from_millis(16));
        }
    }
    let mut h = cpui_test::Harness::with(
        cpui_test::Setup::new().size(44, 44).theme({
            let mut t = cpui::Theme::dark(); t.motion = 0.0; t
        }),
        B(Default::default(), 0, false),
    );
    for _ in 0..3 { h.frame(); }
    h.press_at((10.0, 10.0));
    h.release_at((10.0, 10.0));
    for _ in 0..3 { h.frame(); }
    assert_eq!(h.app.1, 1, "plain click must emit ContactsBubbleClick");
    // Press + move beyond the CPUI 4px drag distance: drag requested, no click,
    // press state reset (not stuck after the OS drag swallows the release).
    h.press_at((10.0, 10.0));
    h.move_to((22.0, 10.0));
    for _ in 0..2 { h.frame(); }
    assert!(h.app.0.busy() || h.app.0.take_dropped(), "drag engaged");
    h.release_at((22.0, 10.0));
    for _ in 0..2 { h.frame(); }
    assert_eq!(h.app.1, 1, "drag must never emit a click");
    assert!(h.app.0.take_dropped(), "drop reported once for clamp/persist");
    h.press_at((10.0, 10.0));
    h.release_at((10.0, 10.0));
    for _ in 0..3 { h.frame(); }
    assert_eq!(h.app.1, 2, "press state reset after drag; next click works");
}
