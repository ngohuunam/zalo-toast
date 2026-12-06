use super::*;
use cpui::{Context, Offscreen};
use std::time::Duration;

struct Popup(NotifyApp);

impl App for Popup {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.0.popup_ui(ui);
    }
}

fn popup() -> Popup {
    let bus = Arc::new(Bus::new());
    let conn: ConnSlot = Arc::new(Mutex::new(None));
    let popup_mgr = build_manager(&bus, &conn);
    Popup(NotifyApp {
        bus,
        popup_mgr,
        conn,
        session: None,
        epoch: 0,
        node_url: String::new(),
        token: String::new(),
        account: String::new(),
        thread: String::new(),
        trust_http: false,
        reply_text: String::new(),
        pending_text: String::new(),
        pending_idem: String::new(),
        status: String::new(),
        recent: Vec::new(),
        last_msg: None,
        editors: HashMap::new(),
        popup_open: true,
        toasts: ToastStack::default(),
        popup_size: (0.0, 0.0),
        popup_pos: (0.0, 0.0),
        started: true,
        want_quit: false,
        tray_ready: false,
        demo_on_start: false,
        tray_mode: false,
    })
}

fn static_context() -> Context {
    let mut theme = dark_theme();
    theme.motion = 0.0;
    Context::new(theme)
}

/// Let last-frame measurements and native size requests settle, as the real
/// window runner does. Keep the same Context so widget IDs/layout survive.
fn settle(app: &mut Popup, context: &mut Context) -> Offscreen {
    let mut size = (380.0, 240.0);
    let mut target = Offscreen::new_transparent(size.0, size.1, 1.0).unwrap();
    for _ in 0..8 {
        let output = context.frame(&mut target, app);
        assert!(
            !output.focus_window,
            "an arriving popup must not take focus"
        );
        if let Some(new_size) = output.window_size {
            size = new_size;
            target = Offscreen::new_transparent(size.0, size.1, 1.0).unwrap();
        }
    }
    assert!(app.0.popup_size.0 > 0.0 && app.0.popup_size.1 > 0.0);
    target
}

fn bright_pixels(target: &Offscreen, from_y: usize, to_y: usize) -> usize {
    let image = target.snapshot();
    image.pixels[from_y * image.width as usize..to_y * image.width as usize]
        .iter()
        .filter(|&&p| ((p >> 16) & 255).max((p >> 8) & 255).max(p & 255) > 120)
        .count()
}

// Optional artifact for reviewing the real CPUI CPU-rendered output; no GUI or network needed.
fn save_render(target: &Offscreen, name: &str) {
    let Some(dir) = std::env::var_os("ZRUST_POPUP_RENDER_DIR") else {
        return;
    };
    let image = target.snapshot();
    let bytes = image.width * image.height * 4;
    let mut bmp = Vec::new();
    bmp.extend_from_slice(b"BM");
    bmp.extend_from_slice(&(54 + bytes).to_le_bytes());
    bmp.extend_from_slice(&[0; 4]);
    bmp.extend_from_slice(&54u32.to_le_bytes());
    bmp.extend_from_slice(&40u32.to_le_bytes());
    bmp.extend_from_slice(&(image.width as i32).to_le_bytes());
    bmp.extend_from_slice(&(-(image.height as i32)).to_le_bytes());
    bmp.extend_from_slice(&1u16.to_le_bytes());
    bmp.extend_from_slice(&32u16.to_le_bytes());
    bmp.extend_from_slice(&[0; 24]);
    for pixel in &image.pixels {
        bmp.extend_from_slice(&pixel.to_le_bytes());
    }
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(PathBuf::from(dir).join(name), bmp).unwrap();
}

#[test]
fn two_demo_popups_paint_content_in_both_halves() {
    let mut app = popup();
    app.0.popup_mgr.show_demo();
    app.0.popup_mgr.show_demo();
    let mut context = static_context();
    let target = settle(&mut app, &mut context);
    save_render(&target, "two-demo-popups.bmp");
    let half = target.snapshot().height as usize / 2;
    let upper = bright_pixels(&target, 0, half);
    let lower = bright_pixels(&target, half, target.snapshot().height as usize);
    assert!(upper > 200, "first card is blank: {upper} bright pixels");
    assert!(lower > 200, "second card is blank: {lower} bright pixels");
    let tree = context.accessibility();
    for label in ["Gửi", "✕"] {
        let controls: Vec<_> = tree
            .nodes
            .iter()
            .filter(|(_, n)| n.label() == Some(label))
            .collect();
        assert_eq!(
            controls.len(),
            2,
            "both cards need a visible {label} button"
        );
        for (_, control) in controls {
            let bounds = control.bounds().unwrap();
            assert!(
                bounds.y0 >= 6.0 && bounds.y1 <= f64::from(app.0.popup_size.1 - 6.0),
                "{label} is clipped: {bounds:?}"
            );
        }
    }
    println!(
        "two demos: {:?}, bright pixels upper={upper} lower={lower}",
        app.0.popup_size
    );
}

#[test]
fn overflow_footer_remains_visible_with_a_scrollable_stack() {
    let mut app = popup();
    for _ in 0..6 {
        app.0.popup_mgr.show_demo();
    }
    let mut context = static_context();
    let mut target = Offscreen::new_transparent(380.0, 360.0, 1.0).unwrap();
    for _ in 0..3 {
        context.frame(&mut target, &mut app);
    }
    assert_eq!(app.0.popup_mgr.snapshot().len(), 5);
    assert_eq!(app.0.popup_mgr.overflow(), 1);
    let tree = context.accessibility();
    for label in ["+1 tin nữa — mở app để xem", "Tắt hết"] {
        let footer = tree
            .nodes
            .iter()
            .find(|(_, n)| n.label() == Some(label))
            .expect("footer missing");
        let bounds = footer.1.bounds().unwrap();
        assert!(
            bounds.y0 >= 6.0 && bounds.y1 <= 354.0,
            "footer is clipped: {bounds:?}"
        );
    }
    assert!(
        bright_pixels(&target, 0, 300) > 200,
        "scrolling cards are blank"
    );
    save_render(&target, "overflow-popup-stack.bmp");
}

#[test]
fn popup_surface_keeps_outer_pixels_transparent_and_cards_readable() {
    assert!(popup_options().transparent);
    assert!(!popup_options().focused);
    let mut app = popup();
    app.0.popup_mgr.show_demo();
    let mut context = static_context();
    let target = settle(&mut app, &mut context);
    let image = target.snapshot();
    assert_eq!(image.pixels[0] >> 24, 0, "window corner must show desktop");
    assert!(image.pixels.iter().filter(|p| **p >> 24 == 0).count() > 1000);
    assert!(
        image.pixels.iter().filter(|p| **p >> 24 > 200).count() > 1000,
        "individual cards still need a readable surface"
    );
    save_render(&target, "transparent-popup.bmp");
}

#[test]
fn geometry_fits_content_without_a_seventy_percent_cap_or_blank_minimum() {
    let (size, pos) = toast::geometry((0, 0, 1920, 1080), 1.0, 900.0);
    assert_eq!(size, (380.0, 900.0));
    assert_eq!(pos, (1530.0, 170.0));
    assert_eq!(toast::geometry((0, 0, 1920, 1080), 1.0, 40.0).0 .1, 40.0);
    assert_eq!(
        toast::geometry((-1920, 0, 0, 1080), 1.0, 3000.0).0 .1,
        1060.0
    );
    let (size, pos) = toast::geometry((0, 0, 640, 480), 2.0, 900.0);
    assert_eq!(size, (300.0, 220.0));
    assert_eq!(pos, (10.0, 10.0));
}

fn message(text: &str) -> Message {
    Message::display_only("", "", "Thông báo", "Người gửi", text, "", false, 0)
}

#[test]
fn measured_height_accounts_for_explicit_newlines_not_character_estimates() {
    let mut short = popup();
    short.0.popup_mgr.add(message("a b c d e f g h"));
    let mut context = static_context();
    settle(&mut short, &mut context);
    let short_height = short.0.popup_size.1;
    let mut multiline = popup();
    multiline.0.popup_mgr.add(message("a\nb\nc\nd\ne\nf\ng\nh"));
    let mut context = static_context();
    settle(&mut multiline, &mut context);
    assert!(
        multiline.0.popup_size.1 > short_height + 80.0,
        "actual multiline height must grow: short={short_height}, multiline={:?}",
        multiline.0.popup_size
    );
}

#[test]
fn dismiss_all_button_clears_drafts_overflow_and_accepts_future_notifications() {
    let mut app = popup();
    for _ in 0..6 {
        let id = app.0.popup_mgr.show_demo();
        app.0.popup_mgr.set_draft(id, "nháp");
    }
    let mut context = static_context();
    let mut target = settle(&mut app, &mut context);
    let tree = context.accessibility();
    let bounds = tree
        .nodes
        .iter()
        .find(|(_, n)| n.label() == Some("Tắt hết"))
        .unwrap()
        .1
        .bounds()
        .unwrap();
    context.input.pointer = Some((
        ((bounds.x0 + bounds.x1) / 2.0) as f32,
        ((bounds.y0 + bounds.y1) / 2.0) as f32,
    ));
    context.input.pressed = true;
    context.frame(&mut target, &mut app);
    context.input.released = true;
    context.frame(&mut target, &mut app);
    assert!(app.0.popup_mgr.snapshot().is_empty());
    assert_eq!(app.0.popup_mgr.overflow(), 0);
    assert!(context.frame(&mut target, &mut app).close_window);
    assert!(app.0.editors.is_empty());
    app.0.popup_mgr.show_demo();
    assert_eq!(app.0.popup_mgr.snapshot().len(), 1);
    assert!(app.0.popup_mgr.snapshot()[0].draft.is_empty());
}

#[test]
fn animation_retains_exit_content_then_removes_it_and_reduced_motion_is_immediate() {
    let mgr = Manager::new(None);
    mgr.show_demo();
    let now = Instant::now();
    let mut stack = ToastStack::default();
    stack.sync(&mgr.snapshot(), now, true);
    assert_eq!(stack.items[0].progress(now, true), 0.0);
    let middle = now + toast::ENTER / 2;
    assert!((0.0..1.0).contains(&stack.items[0].progress(middle, true)));
    assert_eq!(stack.items[0].progress(now + toast::ENTER, true), 1.0);
    mgr.clear();
    let start = now + toast::ENTER;
    stack.sync(&mgr.snapshot(), start, true);
    assert_eq!(
        stack.items.len(),
        1,
        "retain render snapshot after delivery-state removal"
    );
    let middle = start + toast::EXIT / 2;
    stack.sync(&[], middle, true);
    assert!((0.0..1.0).contains(&stack.items[0].progress(middle, true)));
    stack.sync(&[], start + toast::EXIT, true);
    assert!(stack.items.is_empty());
    mgr.show_demo();
    stack.sync(&mgr.snapshot(), now, false);
    assert_eq!(stack.items[0].progress(now, false), 1.0);
    stack.sync(&[], now, false);
    assert!(
        stack.items.is_empty(),
        "reduced motion cannot wait for an animation event"
    );
}

#[test]
fn ui_keeps_last_card_window_open_during_exit_and_closes_afterwards() {
    // Native system animation may be disabled; pure transition coverage above
    // is deterministic on either setting, while this exercises the real UI path.
    if !winutil::animations_enabled() {
        return;
    }
    let mut app = popup();
    app.0.popup_mgr.show_demo();
    let mut context = Context::new(dark_theme());
    let mut target = Offscreen::new_transparent(380.0, 240.0, 1.0).unwrap();
    context.frame(&mut target, &mut app);
    app.0.toasts.items[0].entered = Instant::now() - Duration::from_secs(1);
    context.frame(&mut target, &mut app);
    app.0.popup_mgr.clear();
    let output = context.frame(&mut target, &mut app);
    assert!(!output.close_window);
    assert!(output.repaint);
    assert!(
        bright_pixels(&target, 0, 240) > 200,
        "exit snapshot must still render"
    );
    app.0.toasts.items[0].exit.as_mut().unwrap().0 = Instant::now() - Duration::from_secs(1);
    assert!(context.frame(&mut target, &mut app).close_window);
}
