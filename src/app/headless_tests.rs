// Included in app::tests only on non-Windows; production renderer and fixture
// are shared with Windows tests, but all interactions below use cpui-test.
use cpui_test::{Harness as ToastHarness, Role as ToastRole, Setup as ToastSetup};

#[test]
fn pinfilter_headless_header_toggle_and_hidden_footer_restore() {
    let app = popup();
    let id = app.0.popup_mgr.add(Message::display_only("account", "room", "Room", "Sender", "pinfilter body", "", false, 1));
    let mut h = headless_popup(app);
    h.click(ToastRole::Button, "Ghim");
    headless_frames(&mut h);
    assert!(h.app.0.popup_mgr.snapshot()[0].pinned);
    h.get(ToastRole::Button, "Bỏ ghim");
    assert!(h.app.0.toasts.items.iter().find(|t| t.card.id == id).unwrap().dim_at.is_none());
    h.click(ToastRole::Button, "Bỏ ghim");
    headless_frames(&mut h);
    assert!(!h.app.0.popup_mgr.snapshot()[0].pinned);
    h.app.0.popup_mgr.set_filter(zrust_notify_cpui::cards::ToastFilter {
        enabled: true, keyword: "no match".into(), ..Default::default()
    });
    headless_frames(&mut h);
    assert_eq!(h.app.0.popup_mgr.filtered_count(), 1);
    assert!(h.app.0.popup_mgr.snapshot().is_empty());
    h.click(ToastRole::Button, "Lọc: 1 — tắt");
    headless_frames(&mut h);
    assert_eq!(h.app.0.popup_mgr.snapshot()[0].id, id);
    assert_eq!(h.app.0.popup_mgr.filtered_count(), 0);
}

#[test]
fn imgview_a_headless_viewer_preserves_bitmap_and_escape_closes() {
    struct Viewer;
    impl App for Viewer {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            image_viewer_ui(ui);
        }
    }
    imgview_a_seed();
    let mut h = ToastHarness::with(ToastSetup::new().size(600, 450), Viewer);
    for _ in 0..4 { h.frame(); }
    // URL export is attached to the image itself, with no separate button row.
    let r = h.get(ToastRole::Image, "Ảnh kích thước lớn").rect();
    assert!(r.w > 0.0 && r.h > 0.0 && r.x >= 0.0 && r.y >= 0.0);
    assert!(r.x + r.w <= 600.0 && r.y + r.h <= 450.0);
    assert!((r.x + r.w / 2.0 - 300.0).abs() < 0.6);
    assert!((r.y + r.h / 2.0 - 225.0).abs() < 0.6);
    h.key(cpui::Key::Escape);
    TOAST_IMAGES.with(|images| {
        assert!(images.borrow().viewer.is_none());
        assert!(images.borrow().full.is_none());
    });
}

#[test]
fn headless_f_composer_drop_inserts_once_at_caret() {
    let mut app = popup();
    let id = app.0.popup_mgr.show_demo();
    app.0.composer_open.insert(id);
    let mut h = headless_popup(app);
    let editor = h.only(ToastRole::MultilineTextInput);
    h.click_at(editor.center());
    h.type_text("AB");
    h.key(cpui::Key::Home);
    // A drop at the left of the real native editor must not append or duplicate.
    let r = h.only(ToastRole::MultilineTextInput).rect();
    h.move_to((r.x + 3.0, r.y + r.h / 2.0));
    h.ctx.input.dropped_text = Some("X".to_owned());
    h.frame();
    assert_eq!(h.app.0.popup_mgr.snapshot()[0].draft, "XAB");
}

fn headless_frames(h: &mut ToastHarness<Popup>) {
    // Advance presentation time as well as rendering; explicit per-control
    // Motion animations do not settle on repeated zero-time frames.
    h.advance(Duration::from_millis(240));
    let (width, height) = h.app.0.popup_size;
    if width > 0.0 && height > 0.0 {
        h.resize(width, height);
    }
    for _ in 0..8 {
        let output = h.frame();
        if let Some((width, height)) = output.window_size {
            h.resize(width, height);
        }
    }
}
fn headless_popup(app: Popup) -> ToastHarness<Popup> {
    let mut theme = Theme::dark();
    // Frozen harness time must not leave controls midway through animation.
    theme.motion = 0.0;
    let mut h = ToastHarness::with(ToastSetup::new().size(380, 900).theme(theme), app);
    headless_frames(&mut h);
    h
}
fn headless_hover_row(h: &mut ToastHarness<Popup>, id: u64, index: usize) {
    let (x, y, _, height) = h.app.0.message_rows[&(id, index)];
    h.move_to((x + 2.0, y + height / 2.0));
    headless_frames(h);
}
fn headless_picker(h: &mut ToastHarness<Popup>, id: u64, index: usize) {
    headless_hover_row(h, id, index);
    h.hover(ToastRole::Button, "☺");
    headless_frames(h);
    // The app uses wall-clock Instant, not Harness's simulated clock.
    // Real dwell is necessary to exercise its production opening condition.
    std::thread::sleep(Duration::from_millis(520));
    headless_frames(h);
    assert_eq!(h.app.0.picker_overlay_rects[&(id, index)].len(), 6);
    for icon in REACTION_PICKER_ICONS {
        h.get(ToastRole::Button, reaction_glyph(icon));
    }
}

#[test]
fn headless_rule18_hover_and_picker_remain_below_header() {
    let app = popup();
    let id = app.0.popup_mgr.add(message("body"));
    let mut h = headless_popup(app);
    headless_picker(&mut h, id, 0);
    let close = h.get(ToastRole::Button, "✕").rect();
    let (bx, by, bw, bh) = h.app.0.history_viewports[&id];
    assert!(
        by >= close.y + close.h - 1.0,
        "history must start below header"
    );
    for rect in h.app.0.action_overlay_rects[&(id, 0)]
        .iter()
        .chain(h.app.0.picker_overlay_rects[&(id, 0)].iter())
    {
        let &(x, y, w, height) = rect;
        assert!(w > 0.0 && height > 0.0);
        assert!(
            x >= bx - 0.1 && y >= by - 0.1 && x + w <= bx + bw + 0.1 && y + height <= by + bh + 0.1,
            "action/picker {rect:?} must remain in history {bx:?},{by:?},{bw:?},{bh:?}"
        );
    }
    h.get(ToastRole::Button, "↶");
}

#[test]
fn headless_rule19_picker_does_not_grow_card() {
    let app = popup();
    let id = app.0.popup_mgr.add(message("stable body"));
    let mut h = headless_popup(app);
    headless_hover_row(&mut h, id, 0);
    let before = h.app.0.picker_card_rects[&id];
    let size = h.app.0.popup_size;
    headless_picker(&mut h, id, 0);
    assert_eq!(h.app.0.popup_size, size);
    assert_eq!(h.app.0.picker_card_rects[&id], before);
    for icon in REACTION_PICKER_ICONS {
        let r = h.get(ToastRole::Button, reaction_glyph(icon)).rect();
        assert!(r.w > 0.0 && r.h > 0.0);
    }
}

#[test]
fn headless_rule20_history_initially_shows_tail() {
    let app = popup();
    let mut id = 0;
    for index in 0..23 {
        id = app.0.popup_mgr.add(Message::display_only(
            "acct",
            "room",
            "Chat",
            "Alice",
            &format!("tail {index:02}"),
            &format!("tail-{index}"),
            false,
            0,
        ));
    }
    let mut h = headless_popup(app);
    let (_, top, _, height) = h.app.0.history_viewports[&id];
    let visible: Vec<_> = (0..23)
        .filter(|index| {
            let r = h.get(ToastRole::Label, &format!("tail {index:02}")).rect();
            r.y >= top - 0.1 && r.y + r.h <= top + height + 0.1
        })
        .collect();
    assert_eq!(visible, vec![18, 19, 20, 21, 22]);
    // Counting complete labels alone misses a clipped sixth row at the top.
    let (_, previous_y, _, previous_h) = h.app.0.message_rows[&(id, 17)];
    assert!(previous_h > 0.0 && previous_y + previous_h <= top + 0.1,
        "previous row y={previous_y} h={previous_h} crosses viewport top={top}");
    h.get(ToastRole::Label, "+18 tin cũ hơn — cuộn lên");
    let initial_size = h.app.0.popup_size;
    let (x, y, w, height) = h.app.0.history_viewports[&id];
    h.scroll_at((x + w / 2.0, y + height / 2.0), 0.0, -100_000.0);
    headless_frames(&mut h);
    let oldest = h.get(ToastRole::Label, "tail 00").rect();
    assert!(oldest.y >= top - 0.1 && oldest.y + oldest.h <= top + height + 0.1);
    assert_eq!(h.app.0.popup_size, initial_size);
}

#[test]
fn headless_can_reply_false_hides_real_actions_and_composer() {
    let app = popup();
    let mut msg = message("locked body");
    msg.interaction = Some(zrust_notify_cpui::engine::Interaction {
        can_reply: Some(false),
        reason: String::new(),
        basis: String::new(),
    });
    let id = app.0.popup_mgr.add(msg);
    let mut h = headless_popup(app);
    headless_hover_row(&mut h, id, 0);
    h.get(ToastRole::Label, "locked body");
    for name in ["☺", "↶", ">"] {
        assert!(h.find(ToastRole::Button, name).is_none());
    }
    assert!(h.all(ToastRole::MultilineTextInput).is_empty());
    assert!(!h.app.0.action_overlay_rects.contains_key(&(id, 0)));
}

#[test]
fn headless_composer_enter_sends_demo_and_clears_draft() {
    let mut app = popup();
    let id = app.0.popup_mgr.show_demo();
    // Start from an open-composer fixture: this regression specifically
    // tests real text entry and Enter submission, not reply-button activation.
    app.0.composer_open.insert(id);
    let mut h = headless_popup(app);
    let input = h.only(ToastRole::MultilineTextInput);
    assert!(input.rect().w > 0.0 && input.rect().h > 0.0);
    h.click_at(input.center());
    h.type_text("headless demo reply");
    assert_eq!(h.app.0.popup_mgr.snapshot()[0].draft, "headless demo reply");
    h.get(ToastRole::Button, ">");
    h.key(cpui::Key::Enter);
    headless_frames(&mut h);
    let cards = h.app.0.popup_mgr.snapshot();
    assert_eq!(cards[0].status, CardStatus::Succeeded);
    assert!(cards[0].draft.is_empty());
    assert!(!h.app.0.composer_open.contains(&id));
    assert!(h.all(ToastRole::MultilineTextInput).is_empty());
}

#[test]
fn headless_reply_composer_open_typing_never_fades() {
    let mut app = popup();
    let id = app.0.popup_mgr.add(message("compact body"));
    let mut context = static_context();
    let mut target = settle(&mut app, &mut context);
    let surface_alpha = |target: &Offscreen| {
        let snap = target.snapshot();
        let x = snap.width as usize / 2;
        let y = 12.min(snap.height.saturating_sub(1) as usize);
        snap.pixels[y * snap.width as usize + x] >> 24
    };
    let expire = |app: &mut Popup, context: &mut Context, target: &mut Offscreen| {
        app.0.toasts.items[0].dim_at = Some(Instant::now() - Duration::from_secs(1));
        for _ in 0..8 { context.frame(target, app); }
    };

    open_popup_reply(&mut app, &mut context, &mut target, id, 0);
    assert!(app.0.composer_open.contains(&id));
    assert!(!app.0.toasts.items[0].expanded, "reply must stay compact");

    // Composer open, pointer outside, stale deadline: still bright.
    context.input.pointer = None;
    for _ in 0..3 { context.frame(&mut target, &mut app); }
    expire(&mut app, &mut context, &mut target);
    assert!(
        !app.0.toasts.items[0].dimmed(Instant::now()),
        "open composer must cancel the fade deadline"
    );
    assert_eq!(surface_alpha(&target), 255, "open composer surface must stay opaque");

    // Typing with the composer open, pointer outside and stale deadline: bright and draft kept.
    let input = context.accessibility().nodes.iter()
        .find(|(_, node)| node.role() == cpui::accesskit::Role::MultilineTextInput)
        .expect("composer input")
        .1.bounds().expect("composer input bounds");
    context.input.pointer = Some((
        ((input.x0 + input.x1) / 2.0) as f32,
        ((input.y0 + input.y1) / 2.0) as f32,
    ));
    context.input.pressed = true;
    context.frame(&mut target, &mut app);
    context.input.released = true;
    context.frame(&mut target, &mut app);
    context.input.text.push_str("chưa nữa chị ơiS");
    context.frame(&mut target, &mut app);
    assert_eq!(app.0.popup_mgr.snapshot()[0].draft, "chưa nữa chị ơiS");
    context.input.pointer = None;
    for _ in 0..3 { context.frame(&mut target, &mut app); }
    expire(&mut app, &mut context, &mut target);
    assert!(
        !app.0.toasts.items[0].dimmed(Instant::now()),
        "typing in open composer must never fade"
    );
    assert_eq!(surface_alpha(&target), 255, "typing composer surface must stay opaque");
    assert_eq!(app.0.popup_mgr.snapshot()[0].draft, "chưa nữa chị ơiS");

    // Closing the composer arms the seven-second arrival deadline once.
    context.input.keys.push(cpui::Key::Escape);
    context.frame(&mut target, &mut app);
    target = settle(&mut app, &mut context);
    assert!(!app.0.composer_open.contains(&id));
    let armed = app.0.toasts.items[0]
        .dim_at
        .expect("closing composer must arm the fade deadline");
    let remaining = armed.saturating_duration_since(Instant::now());
    assert!(
        remaining > Duration::from_secs(6) && remaining <= toast::ARRIVAL_BRIGHT,
        "closing composer must arm ~7s, remaining={remaining:?}"
    );

    expire(&mut app, &mut context, &mut target);
    assert!(app.0.toasts.items[0].dimmed(Instant::now()));
    let faded_alpha = surface_alpha(&target);
    assert!(
        (25..=27).contains(&faded_alpha),
        "faded surface alpha={faded_alpha}"
    );

    // Hover again restores opacity and clears the deadline.
    let close = context.accessibility().nodes.iter()
        .find(|(_, node)| node.label() == Some("✕"))
        .expect("close button")
        .1.bounds().expect("close bounds");
    context.input.pointer = Some((
        ((close.x0 + close.x1) / 2.0) as f32,
        ((close.y0 + close.y1) / 2.0) as f32,
    ));
    context.frame(&mut target, &mut app);
    assert!(app.0.toasts.items[0].dim_at.is_none());
    context.frame(&mut target, &mut app);
    assert_eq!(surface_alpha(&target), 255, "hover must restore opaque surface");
}

#[test]
fn toggleui_f_header_nowrap_long_title_count_and_time() {
    let app = popup();
    let title = "Hội thoại có tên rất dài ".repeat(12);
    for index in 0..11 {
        app.0.popup_mgr.add(Message::display_only(
            "acct", "room", &title, "Alice", "Tin mới", &format!("msg-{index}"), false, 1,
        ));
    }
    let mut h = headless_popup(app);
    let name = h.get(ToastRole::Label, &title).rect();
    let count = h.get(ToastRole::Label, "11 tin").rect();
    let clock = h.get(ToastRole::Label, "12:00").rect();
    let pin = h.get(ToastRole::Button, "Ghim").rect();
    println!("header name={name:?} count={count:?} clock={clock:?} pin={pin:?}");
    // A fixed-height header alone can hide a wrapped second line.
    assert!(clock.h > 0.0 && clock.h <= 22.0);
    for label in [name, count, clock] {
        assert!(label.w > 0.0 && (label.h - clock.h).abs() <= 1.0);
        assert!((label.y - clock.y).abs() <= 1.0);
    }
    assert!(name.x + name.w <= count.x);
    assert!(count.x + count.w <= clock.x);
    assert!(clock.x + clock.w <= pin.x);
}

#[test]
fn toggleui_d_long_sender_arrow_clear_of_reply() {
    let app = popup();
    let mut source = message("[Ảnh]");
    source.is_group = true;
    source.sender = "Người gửi rất dài ".repeat(12);
    source.media = Some(img_c_media());
    assert!(source.can_reply());
    let id = app.0.popup_mgr.add(source);
    let mut h = headless_popup(app);
    let card = h.app.0.picker_card_rects[&id];
    headless_hover_row(&mut h, id, 0);
    for (state, size) in [("rest", CONTROL_REST_SIZE), ("full", CONTROL_HOVER_SIZE)] {
        if state == "full" {
            h.hover(ToastRole::Button, "↶");
            headless_frames(&mut h);
        }
        let row = h.app.0.message_rows[&(id, 0)];
        let arrow @ (ax, ay, aw, ah) = h.app.0.image_toggle_rects[&id];
        let actions = &h.app.0.action_overlay_rects[&(id, 0)];
        assert_eq!(actions.len(), 2);
        let reply @ (x, y, w, height) = actions[1];
        let overlap = ((ax + aw).min(x + w) - ax.max(x)).max(0.0)
            * ((ay + ah).min(y + height) - ay.max(y)).max(0.0);
        let (cx, cy) = (ax + aw / 2.0, ay + ah / 2.0);
        let center_in_reply = cx >= x && cx < x + w && cy >= y && cy < y + height;
        println!("{state} row={row:?} arrow={arrow:?} reply={reply:?} overlap_px2={overlap} center_in_reply={center_in_reply}");
        assert_eq!((w, height), (size, size));
        assert_eq!((row.3, aw, ah), (22.0, 22.0, 22.0));
        assert_eq!(h.app.0.picker_card_rects[&id], card);
        assert_eq!(overlap, 0.0);
        assert!(!center_in_reply);
    }
}

#[test]
fn toggleui_d_caption_collapsed_and_expanded() {
    let app = popup();
    let caption = "Chú thích";
    let mut source = message(caption);
    source.media = Some(img_c_media());
    let id = app.0.popup_mgr.add(source);
    let mut h = headless_popup(app);
    for expanded in [false, true] {
        let toast = &mut h.app.0.toasts.items[0];
        toast.expanded = expanded;
        toast.dim_at = (!expanded).then(|| Instant::now() - Duration::from_secs(1));
        headless_frames(&mut h);
        assert_eq!(h.app.0.toasts.items[0].expanded, expanded);
        let row = h.app.0.message_rows[&(id, 0)];
        let tree = h.ctx.accessibility();
        let contains = |text: &str| tree.nodes.iter().any(|(_, n)| {
            n.label().or(n.value()).unwrap_or("").contains(text)
        });
        let lines = row.3 / 22.0;
        println!("expanded={expanded} row={row:?} lines={lines} caption_visible={}", contains(caption));
        assert!(contains("[Ảnh]"));
        assert_eq!(contains(caption), expanded);
        if expanded {
            assert!(row.3 >= 44.0);
        } else {
            assert_eq!(row.3, 22.0);
            assert_eq!(lines, 1.0);
        }
    }
}

#[test]
fn headless_rule21_inline_thumbnail_adds_only_decoded_slot() {
    let media = img_c_media();
    TOAST_IMAGES.with(|images| {
        images.borrow_mut().bitmaps.remove(&media.thumb);
    });
    let mut h = ToastHarness::with(
        ToastSetup::new().size(380, 300),
        ImgCSlot {
            media: media.clone(),
            height: 0.0,
        },
    );
    for _ in 0..4 {
        h.frame();
    }
    let before = h.app.height;
    assert_eq!(before, 22.0);
    let arrow = h.get(ToastRole::Button, "↓").rect();
    assert_eq!(arrow.h, before);
    assert!(h.all(ToastRole::Image).is_empty());
    // Real decoded Bitmap is injected at the cache seam, avoiding network in
    // a geometry regression. Decoder/network integration is separately tested.
    TOAST_IMAGES.with(|images| {
        let mut images = images.borrow_mut();
        images.cache.request_gated(&media.thumb, MediaVariant::Thumbnail, true, "test", false, true);
        images.bitmaps.insert(
            media.thumb.clone(),
            Bitmap::from_rgba(2, 1, vec![255; 8]).unwrap(),
        );
    });
    for _ in 0..4 {
        h.frame();
    }
    // Owner-approved behaviour since e1b943d ("Ảnh thu nhỏ thay cả [Ảnh] và nút
    // tải"): the decoded 56px thumbnail replaces the 22px "[Ảnh] … ↓" line, so
    // card height goes 22 -> 56, not 22 + 56. The 2x1 decoded bitmap differs
    // from the 800x600 media on purpose: decoded dimensions may not resize the
    // slot (same contract as img_c_native_bitmap_replaces_placeholder_with_thumbnail).
    assert!((h.app.height - 56.0).abs() < 0.1);
    assert!(h.find(ToastRole::Button, "↓").is_none());
    let image = h.get(ToastRole::Image, "Ảnh — bấm để xem lớn").rect();
    assert!(image.w > 0.0 && image.h == 56.0 && image.y >= 0.0 && (image.y - arrow.y).abs() < 0.1);
    TOAST_IMAGES.with(|images| {
        images.borrow_mut().bitmaps.remove(&media.thumb);
    });
}

#[test]
fn faded_a_faded_download_button_follows_card_dim() {
    // Owner screenshot (v0.1.27): on a dimmed card the download button kept a
    // solid dark fill while text/header icons faded. The card container
    // opacity must reach the button surface too: no full-strength dark
    // button pixel may survive on a dimmed card, for outline (manual) and
    // for primary/accent (auto) buttons, at normal and compact widths.
    // Full-strength = a pixel inside the 22x22 button rect that is
    // near-opaque and far darker than the faded card surface around it.
    let dark = |p: u32| -> bool {
        let a = (p >> 24) & 255;
        let r = ((p >> 16) & 255) as i32;
        let g = ((p >> 8) & 255) as i32;
        let b = (p & 255) as i32;
        a > 200 && r < 90 && g < 90 && b < 90 && (r.max(g).max(b) - r.min(g).min(b)) < 24
    };
    let count_dark = |img: &(Vec<u32>, u32), rect: (f32, f32, f32, f32)| -> usize { let (pixels, width) = img; let width = *width as usize;
        let (x, y, w, h) = rect;
        let mut n = 0;
        for py in y as i32..(y + h) as i32 {
            for px in x as i32..(x + w) as i32 {
                if px < 0 || py < 0 || px >= width as i32 || py as usize >= pixels.len() / width.max(1) { continue; }
                if dark(pixels[py as usize * width + px as usize]) { n += 1; }
            }
        }
        n
    };
    let run = |auto: bool, dimmed: bool, hover: bool| -> ((Vec<u32>, u32), (f32, f32, f32, f32), f32) {
        TOAST_IMAGES.with(|images| *images.borrow_mut() = ToastImages::default());
        let mut app = popup();
        let mut source = Message::display_only("acct", "room", "BÁO LIVE+ÚP HÀNG 1", "Giang Hà Linh", "[Ảnh]", "m0", true, 5);
        source.is_group = true;
        source.media = Some(img_c_media());
        let id = app.0.popup_mgr.add(source.clone());
        if auto {
            let (_, owner) = image_identity(&source);
            app.0.image_prefs.set(&source.account, &owner, true).unwrap();
        }
        let mut context = static_context();
        let mut target = settle(&mut app, &mut context);
        if dimmed {
            app.0.toasts.items[0].dim_at = Some(Instant::now() - Duration::from_secs(1));
            for _ in 0..8 { context.frame(&mut target, &mut app); }
        }
        assert_eq!(app.0.toasts.items[0].dimmed(Instant::now()), dimmed, "dim fixture auto={auto}");
        let rect = app.0.image_toggle_rects[&id];
        assert_eq!((rect.2, rect.3), (22.0, 22.0), "download btn stays 22x22 auto={auto}");
        if hover {
            hover_message_row(&mut app, &mut context, &mut target, id, 0);
            for _ in 0..6 { context.frame(&mut target, &mut app); }
        }
        let rect = app.0.image_toggle_rects[&id];
        // Card surface just left of the button, same row band.
        let img = target.snapshot();
        let dim_level = app.0.popup_dim();
        ((img.pixels.clone(), img.width), rect, dim_level)
    };
    for auto in [false, true] {
        let (img_faded, rect, dim_faded) = run(auto, true, false);
        let dark_faded = count_dark(&img_faded, rect);
        let (img_bright, _, _) = run(auto, false, false);
        let dark_bright = count_dark(&img_bright, rect);
        println!("faded_a auto={auto} dim={dim_faded:.2} btn={rect:?} dark_faded={dark_faded} dark_bright={dark_bright}");
        assert!(dim_faded > 0.9, "fixture must be fully dimmed, got {dim_faded}");
        assert!(dark_bright >= 40, "bright card must show the solid button, auto={auto} dark={dark_bright}");
        assert!(dark_faded <= 2, "faded card button must fade with card, auto={auto} faded={dark_faded} bright={dark_bright}");
    }
}

/// Linkdown-A visual gate harness (manual render, not an assertion
/// suite): writes BMP snapshots of the REAL popup renderer for the
/// LinkDown alert state and the recovered state (same message card,
/// banner cleared by an incoming message) when
/// ZRUST_LINKDOWN_RENDER_DIR is set. Run with:
///   ZRUST_LINKDOWN_RENDER_DIR=<dir> cargo test --test toast_headless \
///     linkdown_a_render_harness -- --ignored --nocapture
/// Convert BMP->PNG externally; alpha is composited on dark because
/// the snapshot is a transparent window over the desktop.
#[test]
#[ignore]
fn linkdown_a_render_harness() {
    let dir = std::env::var_os("ZRUST_LINKDOWN_RENDER_DIR").expect("set ZRUST_LINKDOWN_RENDER_DIR");
    let save = |target: &Offscreen, name: &str| {
        let image = target.snapshot();
        let (w, h) = (image.width as usize, image.height as usize);
        let bytes = (w * h * 4) as u32;
        let mut bmp = Vec::new();
        bmp.extend_from_slice(b"BM");
        bmp.extend_from_slice(&(54 + bytes).to_le_bytes());
        bmp.extend_from_slice(&[0; 4]);
        bmp.extend_from_slice(&54u32.to_le_bytes());
        bmp.extend_from_slice(&40u32.to_le_bytes());
        bmp.extend_from_slice(&(w as i32).to_le_bytes());
        bmp.extend_from_slice(&(-(h as i32)).to_le_bytes());
        bmp.extend_from_slice(&1u16.to_le_bytes());
        bmp.extend_from_slice(&32u16.to_le_bytes());
        bmp.extend_from_slice(&[0; 24]);
        bmp.extend_from_slice(&image.pixels.iter().map(|p| p.to_le_bytes()).collect::<Vec<_>>().concat());
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(PathBuf::from(&dir).join(name), bmp).unwrap();
        println!("wrote {name} {w}x{h}");
    };
    let fixture = || {
        let mut app = popup();
        app.0.popup_mgr.add(Message::display_only(
            "huunam", "room", "Nhóm Triển Khai Công Nghệ", "Mỹ Hạnh",
            "Nay đi có 1 ngày", "live-1406", true, 1,
        ));
        app
    };
    // LinkDown state: reconnecting raises the banner above the card.
    let mut app = fixture();
    app.0.session_status(
        0,
        zrust_notify_cpui::engine::STATUS_RECONNECTING.to_string(),
    );
    assert_eq!(
        app.0.popup_mgr.alert(wall_now_ms()).unwrap().kind,
        AlertKind::LinkDown
    );
    let mut context = static_context();
    let target = settle(&mut app, &mut context);
    save(&target, "linkdown-a-render-linkdown.bmp");
    // Connected state: replay interrupt -> reconnect -> message in.
    // The degraded-prefixed connected status (engine effective_status)
    // must clear the banner; the incoming message proves it too.
    let mut app = fixture();
    app.0.session_status(
        0,
        zrust_notify_cpui::engine::STATUS_RECONNECTING.to_string(),
    );
    assert!(app.0.popup_mgr.alert(wall_now_ms()).is_some());
    app.0.session_status(
        0,
        format!(
            "Node báo tình trạng luồng tin đang suy giảm — failed: SIZE_MISMATCH (19 mục). {}",
            zrust_notify_cpui::engine::STATUS_CONNECTED
        ),
    );
    let (ack, received) = mpsc::channel();
    app.0.deliver_message(
        0,
        Message::display_only(
            "huunam", "room", "Nhóm Triển Khai Công Nghệ", "Mỹ Hạnh",
            "Ko đi kịp ngân", "live-1406b", true, 1,
        ),
        ack,
    );
    assert!(received.try_recv().unwrap().is_ok());
    assert!(
        app.0.popup_mgr.alert(wall_now_ms()).is_none(),
        "connected render must have no link banner"
    );
    let mut context = static_context();
    let target = settle(&mut app, &mut context);
    save(&target, "linkdown-a-render-connected.bmp");
}

/// Faded-A visual gate harness (manual render, not an assertion suite):
/// writes BMP snapshots of the REAL popup renderer for the faded/hover x
/// normal/compact states when ZRUST_FADED_RENDER_DIR is set. Run with:
///   ZRUST_FADED_RENDER_DIR=<dir> cargo test --test toast_headless \
///     faded_a_render_harness -- --ignored --nocapture
/// Convert BMP->PNG externally (ffmpeg/Pillow); alpha is composited on
/// white because the snapshot is a transparent window over the desktop.
#[test]
#[ignore]
fn faded_a_render_harness() {
    let dir = std::env::var_os("ZRUST_FADED_RENDER_DIR").expect("set ZRUST_FADED_RENDER_DIR");
    let save = |target: &Offscreen, name: &str| {
        let image = target.snapshot();
        let (w, h) = (image.width as usize, image.height as usize);
        let bytes = (w * h * 4) as u32;
        let mut bmp = Vec::new();
        bmp.extend_from_slice(b"BM");
        bmp.extend_from_slice(&(54 + bytes).to_le_bytes());
        bmp.extend_from_slice(&[0; 4]);
        bmp.extend_from_slice(&54u32.to_le_bytes());
        bmp.extend_from_slice(&40u32.to_le_bytes());
        bmp.extend_from_slice(&(w as i32).to_le_bytes());
        bmp.extend_from_slice(&(-(h as i32)).to_le_bytes());
        bmp.extend_from_slice(&1u16.to_le_bytes());
        bmp.extend_from_slice(&32u16.to_le_bytes());
        bmp.extend_from_slice(&[0; 24]);
        bmp.extend_from_slice(&image.pixels.iter().map(|p| p.to_le_bytes()).collect::<Vec<_>>().concat());
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(PathBuf::from(&dir).join(name), bmp).unwrap();
        println!("wrote {name} {w}x{h}");
    };
    let fixture = |_compact: bool| -> (Popup, u64) {
        TOAST_IMAGES.with(|images| *images.borrow_mut() = ToastImages::default());
        let mut app = popup();
        let names = ["BÁO LIVE+ÚP HÀNG 1", "HỘI NHÓM BÁN HÀNG THÁNG MƯỜI HAI RẤT DÀI ĐỂ KIỂM TRA HEADER NOWRAP"];
        let mut id = 0;
        for (i, &name) in names.iter().enumerate() {
            for j in 0..5 {
                let mut m = Message::display_only("acct", &format!("room{i}"), name, "Giang Hà Linh", "[Ảnh]", &format!("m{i}-{j}"), true, 1);
                m.media = Some(img_c_media());
                id = app.0.popup_mgr.add(m);
            }
        }
        (app, id)
    };
    for (label, compact, dimmed, hover) in [
        ("faded-normal", false, true, false),
        ("hover-normal", false, false, true),
        ("faded-compact", false, true, false),
    ] {
        let (mut app, id) = fixture(compact);
        // Compact fixture: top card expanded (full history) shows the
        // un-collapsed geometry; bottom card stays in its 1-line faded
        // compact preview (expanded/pinned never fade, by design).
        let mut context = static_context();
        let mut target = settle(&mut app, &mut context);
        if label == "faded-compact" {
            assert_eq!(app.0.toasts.items.len(), 2, "both fixture cards synced");
            app.0.toasts.items[0].expanded = true;
            for _ in 0..10 { context.frame(&mut target, &mut app); }
        }
        // Force the visual state last: dimmed = fully faded thumb, still
        // 380px wide (offscreen width easing cannot spawn a narrower
        // desktop; compact is shown via expanded history instead).
        if dimmed {
            app.0.toasts.items[1].dim_at = Some(Instant::now() - Duration::from_secs(1));
            for _ in 0..10 { context.frame(&mut target, &mut app); }
        }
        assert_eq!(app.0.toasts.items[1].dimmed(Instant::now()), dimmed, "{label} dim fixture");
        // The 22x22 download button exists for every unloaded image row;
        // expanded card rows may be scrolled out of the retained map.
        for rect in app.0.image_toggle_rects.values().chain(app.0.earlier_image_rects.values().flatten()) {
            assert_eq!((rect.2, rect.3), (22.0, 22.0), "{label} dl 22x22");
        }
        if hover { hover_message_row(&mut app, &mut context, &mut target, id, 4); }
        save(&target, &format!("faded-a-render-{label}.bmp"));
        println!("{label}: popup={:?} card={:?} dls={:?} expanded={:?}", app.0.popup_size, app.0.picker_card_rects[&id], app.0.image_toggle_rects.get(&id), app.0.toasts.items.iter().map(|t| t.expanded).collect::<Vec<_>>());
    }
    // hover-compact: expanded card 2, hover last row.
    let (mut app, id) = fixture(false);
    let mut context = static_context();
    let mut target = settle(&mut app, &mut context);
    assert_eq!(app.0.toasts.items.len(), 2, "both fixture cards synced");
    app.0.toasts.items[0].expanded = true;
    for _ in 0..10 { context.frame(&mut target, &mut app); }
    hover_message_row(&mut app, &mut context, &mut target, id, 4);
    save(&target, "faded-a-render-hover-compact.bmp");
    println!("hover-compact: popup={:?} card={:?} dl={:?} expanded={:?}", app.0.popup_size, app.0.picker_card_rects[&id], app.0.image_toggle_rects.get(&id), app.0.toasts.items.iter().map(|t| t.expanded).collect::<Vec<_>>());
}


/// react-c visual gate harness (manual render, not an assertion suite): writes
/// PNG snapshots of the REAL popup renderer for the picker hover-zone states
/// including frame 5 (leave-zone grace, hovered row 2 without action buttons).
/// Run with:
///   ZRUST_REACT_C_RENDER_DIR=<dir> cargo test --test toast_headless \
///     react_c_render_harness -- --ignored --nocapture
#[test]
#[ignore]
fn react_c_render_harness() {
    let dir = PathBuf::from(std::env::var_os("ZRUST_REACT_C_RENDER_DIR").expect("set ZRUST_REACT_C_RENDER_DIR"));
    std::fs::create_dir_all(&dir).unwrap();
    let fixture = |count: usize| -> (Popup, u64, Vec<Message>) {
        TOAST_IMAGES.with(|images| *images.borrow_mut() = ToastImages::default());
        react_b_messages(count)
    };
    let save = |target: &Offscreen, name: &str, caption: &str| {
        let image = target.snapshot();
        let (w, h) = (image.width as usize, image.height as usize);
        let rgba: Vec<u8> = image.pixels.iter().flat_map(|&px| {
            let a = ((px >> 24) & 0xFF) as u8;
            let r = ((px >> 16) & 0xFF) as u8;
            let g = ((px >> 8) & 0xFF) as u8;
            let b = (px & 0xFF) as u8;
            [b, g, r, a]
        }).collect();
        let img = image::RgbaImage::from_vec(image.width, image.height, rgba).unwrap();
        img.save(dir.join(name)).unwrap();
        println!("REACTC_PANEL {name} {w}x{h} caption={caption}");
    };

    // 1) hover: react (☺) and reply (↶) buttons visible on row 0.
    let (mut app, id, messages) = fixture(3);
    let mut context = static_context();
    let mut target = settle(&mut app, &mut context);
    hover_message_row(&mut app, &mut context, &mut target, id, 0);
    println!("REACTC_POINTER 1-hover {:?}", context.input.pointer);
    save(&target, "rc-1-hover.png", "1 hover row 0: react + reply buttons, no picker");

    // 2) dwell opens picker; cursor parked in the 4px gap/corridor over row 1.
    dwell_open_picker(&mut app, &mut context, &mut target, id, 0);
    assert_eq!(app.0.reaction_pickers.get(&id), Some(&messages[0]));
    let react = app.0.react_button_rects[&(id, 0)];
    let picker = app.0.picker_panel_rects[&(id, 0)];
    assert!(picker.1 >= react.1 + react.3, "fixture expects picker below on row 0");
    let gap_y = (react.1 + react.3 + picker.1) / 2.0;
    let corridor = ((picker.0 + react.0 + react.2) / 2.0, gap_y);
    react_b_frame_at(&mut app, &mut context, &mut target, corridor, 2);
    assert_eq!(app.0.reaction_pickers.get(&id), Some(&messages[0]), "corridor must keep picker open");
    assert_eq!(app.0.picker_overlay_rects[&(id, 0)].len(), 6);
    println!("REACTC_POINTER 2-gap-corridor {corridor:?}");
    save(&target, "rc-2-gap-corridor.png", "2 dwell open: cursor in gap/corridor over next row, picker stays");

    // 3) cursor on the 4px gap between picker cells 3 and 4 (still in zone).
    let cell = picker_cell_width(picker.2);
    let gx = picker.0 + 3.0 * cell + 2.0 * PICKER_GAP + PICKER_GAP / 2.0;
    let cell_gap = (gx, picker.1 + PICKER_HEIGHT / 2.0);
    react_b_frame_at(&mut app, &mut context, &mut target, cell_gap, 2);
    assert_eq!(app.0.reaction_pickers.get(&id), Some(&messages[0]), "cell gap must keep picker open");
    assert_eq!(app.0.picker_overlay_rects[&(id, 0)].len(), 6);
    println!("REACTC_POINTER 3-cell-gap {cell_gap:?}");
    save(&target, "rc-3-cell-gap.png", "3 cursor on 4px gap between picker cells, picker stays");

    // 4) click heart: picker closes, reaction goes to row 0 (in-flight spinner
    // rendered on the row), no composer/reflow. Hold the connection slot lock so
    // the real react callback thread stays in flight for the captured frame.
    let normal_rows = react_b_snapshot_state(&app, id);
    let normal_card = app.0.picker_card_rects[&id];
    let normal_text = react_b_label_bounds(&context);
    let conn = app.0.conn.clone();
    let conn_guard = conn.lock().unwrap();
    click_label(&mut app, &mut context, &mut target, reaction_glyph("heart"));
    assert!(!app.0.reaction_pickers.contains_key(&id));
    assert!(!app.0.composer_open.contains(&id));
    context.frame(&mut target, &mut app);
    let card = app.0.popup_mgr.snapshot().remove(0);
    assert_eq!(card.reaction_for(&messages[0]).expect("heart on row 0").icon, "heart");
    assert_eq!(card.reaction_for(&messages[0]).unwrap().status, CardStatus::Sending);
    assert!(card.reaction_for(&messages[1]).is_none());
    assert_eq!(react_b_snapshot_state(&app, id), normal_rows, "react click must not reflow");
    assert_eq!(app.0.picker_card_rects[&id], normal_card);
    assert_eq!(react_b_label_bounds(&context), normal_text);
    println!("REACTC_POINTER 4-click-heart {:?}", context.input.pointer);
    println!("REACTC_STATUS 4-click-heart Sending");
    save(&target, "rc-4-click-heart.png", "4 clicked heart: picker closed, row 0 sending spinner, no composer/reflow");
    drop(conn_guard);
    let deadline = Instant::now() + Duration::from_secs(2);
    while app.0.popup_mgr.snapshot()[0].reaction_for(&messages[0]).is_some_and(|r| r.status == CardStatus::Sending)
        && Instant::now() < deadline
    {
        std::thread::sleep(Duration::from_millis(2));
    }

    // 5) leave zone: before 300ms the picker is still open.
    let (mut app, id, messages) = fixture(3);
    let mut context = static_context();
    let mut target = settle(&mut app, &mut context);
    hover_message_row(&mut app, &mut context, &mut target, id, 0);
    dwell_open_picker(&mut app, &mut context, &mut target, id, 0);
    assert_eq!(app.0.reaction_pickers.get(&id), Some(&messages[0]));
    let react = app.0.react_button_rects[&(id, 0)];
    let picker = app.0.picker_panel_rects[&(id, 0)];
    let other = app.0.message_rows[&(id, 2)];
    let outside = (other.0 + 2.0, other.1 + other.3 / 2.0);
    assert!(!picker_zone_contains(react, picker, outside));
    react_b_frame_at(&mut app, &mut context, &mut target, outside, 1);
    assert_eq!(app.0.reaction_pickers.get(&id), Some(&messages[0]), "grace must keep picker open");
    assert!(app.0.picker_left_at.contains_key(&(id, 0)));
    assert_eq!(app.0.picker_overlay_rects[&(id, 0)].len(), 6, "frame 5: all six picker cells stay");
    assert!(app.0.action_overlay_rects.get(&(id, 2)).is_none(), "frame 5: row 2 hover actions must not paint under the picker");
    let tree = context.accessibility();
    for label in ["☺", "↶"] {
        assert!(!tree.nodes.iter().any(|(_, n)| n.label() == Some(label)), "frame 5: no {label} action button while picker open");
    }
    println!("REACTC_POINTER 5-leave-before-300 {outside:?}");
    save(&target, "rc-5-leave-before-300.png", "5 cursor left zone to row 2 text, <300ms: picker still open, no row 2 actions");

    // 6) after 300ms grace the picker closes; row 2's own hover actions return.
    app.0.picker_left_at.insert((id, 0), Instant::now() - PICKER_CLOSE_GRACE - Duration::from_millis(100));
    for _ in 0..4 { context.frame(&mut target, &mut app); }
    assert!(!app.0.reaction_pickers.contains_key(&id));
    assert!(app.0.picker_overlay_rects.get(&(id, 0)).is_none());
    assert_eq!(app.0.action_overlay_rects.get(&(id, 2)).map(Vec::len), Some(2), "frame 6: row 2 actions return after grace");
    let tree = context.accessibility();
    for label in ["☺", "↶"] {
        assert!(tree.nodes.iter().any(|(_, n)| n.label() == Some(label)), "frame 6: {label} action button restored on row 2");
    }
    println!("REACTC_POINTER 6-leave-after-300 {outside:?}");
    save(&target, "rc-6-leave-after-300.png", "6 same cursor outside zone, >300ms: picker closed, row 2 actions back");

    // 7) flip above near the bottom: 5-row card, newest row (index 4).
    let (mut app, id, messages) = fixture(5);
    let mut context = static_context();
    let mut target = settle(&mut app, &mut context);
    let target_index = 4;
    hover_message_row(&mut app, &mut context, &mut target, id, target_index);
    dwell_open_picker(&mut app, &mut context, &mut target, id, target_index);
    assert_eq!(app.0.reaction_pickers.get(&id), Some(&messages[target_index]));
    let react = app.0.react_button_rects[&(id, target_index)];
    let picker = app.0.picker_panel_rects[&(id, target_index)];
    assert!(picker.1 + picker.3 <= react.1, "picker must flip above: react={react:?} picker={picker:?}");
    let gap_y = (picker.1 + picker.3 + react.1) / 2.0;
    let corridor = ((picker.0 + react.0 + react.2) / 2.0, gap_y);
    react_b_frame_at(&mut app, &mut context, &mut target, corridor, 2);
    assert_eq!(app.0.reaction_pickers.get(&id), Some(&messages[target_index]));
    assert_eq!(app.0.picker_overlay_rects[&(id, target_index)].len(), 6);
    println!("REACTC_POINTER 7-flip-above {corridor:?}");
    save(&target, "rc-7-flip-above.png", "7 near bottom: picker flips above, cursor in upper corridor");

    // 8) locked group: hover shows no react/reply and no picker.
    let (mut app, id, messages) = fixture(2);
    let mut locked = messages[0].clone();
    locked.conversation_id = "locked-room".into();
    locked.conversation_name = "Nhóm Khóa".into();
    locked.message_id = "locked-1".into();
    locked.interaction = Some(advisory(Some(false)));
    let locked_id = app.0.popup_mgr.add(locked.clone());
    assert_ne!(locked_id, id);
    let mut context = static_context();
    let mut target = settle(&mut app, &mut context);
    hover_message_row(&mut app, &mut context, &mut target, locked_id, 0);
    let tree = context.accessibility();
    assert!(!tree.nodes.iter().any(|(_, n)| n.label() == Some("☺")));
    assert!(!tree.nodes.iter().any(|(_, n)| n.label() == Some("↶")));
    assert!(!app.0.reaction_pickers.contains_key(&locked_id));
    println!("REACTC_POINTER 8-locked {:?}", context.input.pointer);
    save(&target, "rc-8-locked.png", "8 locked group hover: no react/reply/picker");
}

// ---------------------------------------------------------------------------
// lock-c visual gate: renders production card_ui offscreen at 2x for the
// normal (expanded reading), compact and faded states of both lock icons plus
// an icon-less control. Gated by LOCK_C_RENDER_DIR.

struct LockCRender {
    app: NotifyApp,
    start: Instant,
    now: Instant,
    motion: bool,
    expanded: bool,
    faded: bool,
    height: f32,
}

impl App for LockCRender {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let cards = self.app.popup_mgr.snapshot();
        self.app.toasts.sync(&cards, self.now, self.motion);
        for toast in &mut self.app.toasts.items {
            toast.expanded = self.expanded;
            if self.expanded {
                toast.read_messages = toast.card.messages.to_vec();
            }
        }
        let (_, content) = ui
            .column()
            .w_fill()
            .p(8.0)
            .children_with_response(|ui| {
                for card in &cards {
                    self.app.card_ui(ui, card, 1.0, false, self.now, self.motion, None);
                }
            });
        self.height = content.rect().h;
    }
}

fn lock_c_card(
    conv: &str,
    name: &str,
    messages: &[(&str, &str)],
    is_group: bool,
    interaction: Option<zrust_notify_cpui::engine::Interaction>,
) -> NotifyApp {
    let mut app = popup().0;
    for (i, (sender, text)) in messages.iter().enumerate() {
        let mut m = Message::display_only(
            "acct",
            conv,
            name,
            sender,
            text,
            &format!("{conv}-{i}"),
            is_group,
            19 * 3600 + 12 * 60,
        );
        if i == 0 {
            m.interaction = interaction.clone();
        }
        app.popup_mgr.add(m);
    }
    app
}

fn lock_c_advisory(reason: &str) -> Option<zrust_notify_cpui::engine::Interaction> {
    Some(zrust_notify_cpui::engine::Interaction {
        can_reply: Some(false),
        reason: reason.into(),
        basis: "group_state".into(),
    })
}

fn lock_c_tile(
    app: NotifyApp,
    expanded: bool,
    faded: bool,
    pointer: Option<(f32, f32)>,
    logical_w: f32,
) -> (Offscreen, bool) {
    let start = Instant::now();
    let mut theme = Theme::dark();
    theme.motion = 0.0;
    theme.background = Color::hex(0x18181b);
    let mut context = Context::new(theme);
    let mut target = Offscreen::new_transparent(logical_w, 420.0, 2.0).unwrap();
    let mut state = LockCRender {
        app,
        start,
        now: start,
        motion: false,
        expanded,
        faded,
        height: 0.0,
    };
    context.input.time = Some(start);
    for _ in 0..4 {
        context.frame(&mut target, &mut state);
    }
    state.now = start + Duration::from_millis(if faded { 8000 } else { 1000 });
    context.input.time = Some(state.now);
    for _ in 0..8 {
        context.frame(&mut target, &mut state);
    }
    let mut tooltip = false;
    if let Some((x, y)) = pointer {
        context.input.pointer = Some((x, y));
        for step in 0..24 {
            state.now = start + Duration::from_millis(1000 + step * 25);
            context.input.time = Some(state.now);
            context.frame(&mut target, &mut state);
        }
        let tree = context.accessibility();
        tooltip = tree.nodes.iter().any(|(_, n)| {
            n.role() == cpui::accesskit::Role::Tooltip
                || n.label().is_some_and(|l| l.contains("Nhóm đã tắt chat"))
        });
    }
    (target, tooltip)
}

fn lock_c_place(canvas: &mut [u32], cw: u32, ch: u32, tile: &Offscreen, ox: u32, oy: u32) {
    let snap = tile.snapshot();
    let (tw, th) = (snap.width, snap.height);
    for y in 0..th.min(ch.saturating_sub(oy)) {
        for x in 0..tw.min(cw.saturating_sub(ox)) {
            let px = snap.pixels[(y * tw + x) as usize];
            let a = ((px >> 24) & 0xff) as u32;
            let dst = ((oy + y) * cw + ox + x) as usize;
            if a == 255 {
                canvas[dst] = px;
            } else if a > 0 {
                let bg = canvas[dst];
                let mix = |shift: u32| -> u32 {
                    let f = (px >> shift) & 0xff;
                    let b = (bg >> shift) & 0xff;
                    ((f * a + b * (255 - a)) / 255) & 0xff
                };
                canvas[dst] = 0xff00_0000 | (mix(16) << 16) | (mix(8) << 8) | mix(0);
            }
        }
    }
}

#[test]
fn lock_c_render_states() {
    let Ok(dir) = std::env::var("LOCK_C_RENDER_DIR") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();

    let group_msgs = [
        ("Mai", "Tối nay nhóm mình học bài lúc 7h nhé, mọi người nhớ mang vở."),
        ("Trung", "Ok mình có mặt."),
        ("Mai", "Nhóm trưởng đã tắt chat, chỉ đọc được thôi."),
    ];
    let direct_msgs = [
        ("A", "Alo, cậu có ở đó không?"),
        ("A", "Cho mình xin lại tài liệu hôm qua nhé."),
    ];
    let control_msgs = [
        ("Mẹ", "Tối nay con ăn cơm nhà không?"),
        ("Con", "Dạ con về ăn ạ."),
    ];

    let group = || {
        lock_c_card(
            "nhom-nhung",
            "Nhà Nhung",
            &group_msgs,
            true,
            lock_c_advisory("group_locked"),
        )
    };
    let direct = || {
        lock_c_card(
            "nguyen-van-a",
            "Nguyễn Văn A",
            &direct_msgs,
            false,
            lock_c_advisory("counterpart_blocked"),
        )
    };
    let control = || lock_c_card("gia-dinh", "Gia đình", &control_msgs, true, None);

    let tile_h = 840u32;
    let cw = 2400u32;
    let row_step = tile_h + 8;
    let ch = 8 + 3 * row_step;
    let mut canvas = vec![0xff18_181bu32; (cw * ch) as usize];

    let layouts = [(true, false), (false, false), (false, true)];
    for (r, (expanded, faded)) in layouts.iter().enumerate() {
        for c in 0..3 {
            let app = match c {
                0 => group(),
                1 => direct(),
                _ => control(),
            };
            let logical_w = if *faded { 206.0 } else { 396.0 };
            let (tile, _) = lock_c_tile(app, *expanded, *faded, None, logical_w);
            lock_c_place(&mut canvas, cw, ch, &tile, (c as u32) * 804, 8 + (r as u32) * row_step);
        }
    }
    let bytes: Vec<u8> = canvas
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
    let path = dir.join("lock-c-render-2400.png");
    image::save_buffer(&path, &bytes, cw, ch, image::ColorType::Rgba8).unwrap();
    println!("wrote {} {}x{}", path.display(), cw, ch);

    // Tooltip hover attempt: pointer rests on the first header icon cell.
    let (hover_tile, tooltip_seen) = lock_c_tile(group(), false, false, Some((26.0, 38.0)), 396.0);
    let snap = hover_tile.snapshot();
    let rgba: Vec<u8> = snap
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
    let path2 = dir.join("lock-c-render-tooltip.png");
    image::save_buffer(&path2, &rgba, snap.width, snap.height, image::ColorType::Rgba8).unwrap();
    println!("wrote {} {}x{} tooltip_seen={tooltip_seen}", path2.display(), snap.width, snap.height);
    assert!(tooltip_seen, "CPUI tooltip must appear on hover over the lock icon");
}

/// fc3 fade/composer visual gate harness (manual render + pixel asserts):
/// writes PNG snapshots of the REAL CPUI popup renderer for the four
/// engaged/faded states from fc1-spec when ZRUST_FADE_COMPOSER_RENDER_DIR is
/// set. Run with:
///   ZRUST_FADE_COMPOSER_RENDER_DIR=<dir> cargo test --test toast_headless \
///     fc3_fade_composer_render_harness -- --ignored --nocapture
#[test]
#[ignore]
fn fc3_fade_composer_render_harness() {
    let dir = PathBuf::from(
        std::env::var_os("ZRUST_FADE_COMPOSER_RENDER_DIR")
            .expect("set ZRUST_FADE_COMPOSER_RENDER_DIR"),
    );
    std::fs::create_dir_all(&dir).unwrap();
    let save = |target: &Offscreen, name: &str| {
        let snap = target.snapshot();
        let rgba: Vec<u8> = snap.pixels.iter().flat_map(|&px| {
            [
                ((px >> 16) & 0xFF) as u8,
                ((px >> 8) & 0xFF) as u8,
                (px & 0xFF) as u8,
                ((px >> 24) & 0xFF) as u8,
            ]
        }).collect();
        let path = dir.join(name);
        image::save_buffer(&path, &rgba, snap.width, snap.height, image::ColorType::Rgba8).unwrap();
        println!("FC3_RENDER {name} {}x{}", snap.width, snap.height);
        (snap.width as usize, snap.height as usize)
    };
    // Card surface alpha: same sample point the fc2b headless assertion
    // uses (top strip of the card); also report the brightest alpha inside
    // the card to corroborate that the whole surface is faded/opaque.
    let surface_alpha = |target: &Offscreen| -> u32 {
        let snap = target.snapshot();
        let x = snap.width as usize / 2;
        let y = 12.min(snap.height.saturating_sub(1) as usize);
        snap.pixels[y * snap.width as usize + x] >> 24
    };
    let expire = |app: &mut Popup, context: &mut Context, target: &mut Offscreen| {
        app.0.toasts.items[0].dim_at = Some(Instant::now() - Duration::from_secs(1));
        for _ in 0..8 { context.frame(target, app); }
    };

    // State 1: composer open, typing "chưa nữa chị ơiS", pointer outside,
    // stale fade deadline -> MUST stay fully opaque (alpha 255).
    {
        let mut app = popup();
        let id = app.0.popup_mgr.add(message("compact body"));
        let mut context = static_context();
        let mut target = settle(&mut app, &mut context);
        open_popup_reply(&mut app, &mut context, &mut target, id, 0);
        assert!(app.0.composer_open.contains(&id));
        assert!(!app.0.toasts.items[0].expanded, "reply must stay compact");
        let input = context.accessibility().nodes.iter()
            .find(|(_, node)| node.role() == cpui::accesskit::Role::MultilineTextInput)
            .expect("composer input")
            .1.bounds().expect("composer input bounds");
        context.input.pointer = Some((
            ((input.x0 + input.x1) / 2.0) as f32,
            ((input.y0 + input.y1) / 2.0) as f32,
        ));
        context.input.pressed = true;
        context.frame(&mut target, &mut app);
        context.input.released = true;
        context.frame(&mut target, &mut app);
        context.input.text.push_str("chưa nữa chị ơiS");
        context.frame(&mut target, &mut app);
        context.input.pointer = None;
        for _ in 0..3 { context.frame(&mut target, &mut app); }
        expire(&mut app, &mut context, &mut target);
        let alpha = surface_alpha(&target);
        println!("FC3_ALPHA 1-composer-open-typing alpha={alpha} dimmed={} draft={:?}",
            app.0.toasts.items[0].dimmed(Instant::now()),
            app.0.popup_mgr.snapshot()[0].draft);
        assert_eq!(app.0.popup_mgr.snapshot()[0].draft, "chưa nữa chị ơiS");
        assert!(!app.0.toasts.items[0].dimmed(Instant::now()),
            "open composer while typing must never fade");
        assert_eq!(alpha, 255, "open-composer card surface must stay opaque");
        let dims = save(&target, "fc3-1-composer-open-typing-bright.png");
        println!("FC3_RENDER 1 dims={dims:?} alpha={alpha}");

        // State 3: close composer (Escape), deadline armed ~7s, expire +
        // settle the 180ms fade -> surface fades to ~10% (alpha ~25).
        context.input.keys.push(cpui::Key::Escape);
        context.frame(&mut target, &mut app);
        target = settle(&mut app, &mut context);
        assert!(!app.0.composer_open.contains(&id), "Escape must close composer");
        let armed = app.0.toasts.items[0].dim_at.expect("closing composer must arm deadline");
        let remaining = armed.saturating_duration_since(Instant::now());
        println!("FC3_ARMED 3-composer-closed remaining_ms={}", remaining.as_millis());
        assert!(remaining > Duration::from_secs(6) && remaining <= toast::ARRIVAL_BRIGHT,
            "closing composer must arm ~7s, remaining={remaining:?}");
        expire(&mut app, &mut context, &mut target);
        // Real product fade is 180ms; headless motion=0 snaps, real sleep
        // + frames assert the settled faded state either way.
        std::thread::sleep(Duration::from_millis(200));
        for _ in 0..4 { context.frame(&mut target, &mut app); }
        let alpha = surface_alpha(&target);
        println!("FC3_ALPHA 3-composer-closed-faded alpha={alpha} dimmed={}",
            app.0.toasts.items[0].dimmed(Instant::now()));
        assert!(app.0.toasts.items[0].dimmed(Instant::now()),
            "closed composer must fade after deadline");
        assert!((25..=27).contains(&alpha), "faded surface alpha must be ~25, got {alpha}");
        let dims = save(&target, "fc3-3-composer-closed-faded.png");
        println!("FC3_RENDER 3 dims={dims:?} alpha={alpha}");
    }

    // State 2: ordinary card faded then hover restores it -> alpha 255.
    {
        let mut app = popup();
        let id = app.0.popup_mgr.add(message("compact body"));
        let mut context = static_context();
        let mut target = settle(&mut app, &mut context);
        expire(&mut app, &mut context, &mut target);
        assert!(app.0.toasts.items[0].dimmed(Instant::now()), "faded fixture before hover");
        hover_message_row(&mut app, &mut context, &mut target, id, 0);
        for _ in 0..4 { context.frame(&mut target, &mut app); }
        let alpha = surface_alpha(&target);
        println!("FC3_ALPHA 2-hover-bright alpha={alpha} dimmed={} dim_at_none={}",
            app.0.toasts.items[0].dimmed(Instant::now()),
            app.0.toasts.items[0].dim_at.is_none());
        assert!(app.0.toasts.items[0].dim_at.is_none(), "hover must cancel the deadline");
        assert!(!app.0.toasts.items[0].dimmed(Instant::now()), "hover must stay bright");
        assert_eq!(alpha, 255, "hover-restored card surface must be opaque");
        let dims = save(&target, "fc3-2-hover-restored-bright.png");
        println!("FC3_RENDER 2 dims={dims:?} alpha={alpha}");
    }

    // State 4: ordinary card past its 7s deadline -> surface alpha ~25.
    {
        let mut app = popup();
        app.0.popup_mgr.add(message("compact body"));
        let mut context = static_context();
        let mut target = settle(&mut app, &mut context);
        expire(&mut app, &mut context, &mut target);
        std::thread::sleep(Duration::from_millis(200));
        for _ in 0..4 { context.frame(&mut target, &mut app); }
        let alpha = surface_alpha(&target);
        println!("FC3_ALPHA 4-normal-faded alpha={alpha} dimmed={}",
            app.0.toasts.items[0].dimmed(Instant::now()));
        assert!(app.0.toasts.items[0].dimmed(Instant::now()), "normal card must fade past 7s");
        assert!((25..=27).contains(&alpha), "faded surface alpha must be ~25, got {alpha}");
        let dims = save(&target, "fc3-4-normal-7s-faded.png");
        println!("FC3_RENDER 4 dims={dims:?} alpha={alpha}");
    }
    println!("FC3_RENDER_DIR {}", dir.display());
}

/// cl3b-render visual gate harness: renders the REAL popup/card renderer for
/// the four call-label states through the production `media_label` /
/// `guard_legacy_call_text` path. Writes RGBA PNGs into
/// ZRUST_CALL_LABEL_RENDER_DIR and asserts labels + no-reflow geometry.
/// Run with:
///   ZRUST_CALL_LABEL_RENDER_DIR=<dir> cargo test --test toast_headless \
///     call_label_render_harness -- --ignored --nocapture
#[test]
#[ignore]
fn call_label_render_harness() {
    use zrust_notify_cpui::engine::{guard_legacy_call_text, media_label};
    let dir = PathBuf::from(
        std::env::var_os("ZRUST_CALL_LABEL_RENDER_DIR")
            .expect("set ZRUST_CALL_LABEL_RENDER_DIR"),
    );
    std::fs::create_dir_all(&dir).unwrap();
    let save_png = |target: &Offscreen, name: &str| -> (u32, u32) {
        let image = target.snapshot();
        let (w, h) = (image.width, image.height);
        let rgba: Vec<u8> = image.pixels.iter().flat_map(|&px| {
            let a = ((px >> 24) & 0xFF) as u8;
            let r = ((px >> 16) & 0xFF) as u8;
            let g = ((px >> 8) & 0xFF) as u8;
            let b = (px & 0xFF) as u8;
            [r, g, b, a]
        }).collect();
        let img = image::RgbaImage::from_vec(w, h, rgba).unwrap();
        img.save(dir.join(name)).unwrap();
        (w, h)
    };
    let recommended = |action: &str, description: &str, params: &str| {
        serde_json::json!({
            "msgType": "chat.recommended",
            "content": {
                "action": action,
                "description": description,
                "params": params,
                "title": "sendBubbleMessage",
                "type": 0
            }
        })
    };
    // (key, file, label from production path, expected label)
    let cases: Vec<(&str, &str, String, &str)> = vec![
        (
            "duration15",
            "cl3b-render-duration15.png",
            media_label(&recommended(
                "recommened.calltime",
                "Cuộc gọi",
                r#"{"callId":"c1","duration":15,"isCaller":0,"calltype":0,"isEnableCallback":0}"#,
            )),
            "Cuộc gọi · 15 giây",
        ),
        (
            "no-duration",
            "cl3b-render-no-duration.png",
            media_label(&recommended("recommened.calltime", "Cuộc gọi", "{}")),
            "Cuộc gọi",
        ),
        (
            "misscall",
            "cl3b-render-misscall.png",
            media_label(&recommended("recommened.misscall", "Cuộc gọi nhỡ", "{}")),
            "Cuộc gọi nhỡ",
        ),
        (
            "legacy-raw",
            "cl3b-render-legacy-raw.png",
            guard_legacy_call_text(" sendBubbleMessage "),
            "Cuộc gọi",
        ),
    ];
    // Geometry of the baseline state; every other state must match within 2px.
    let mut baseline: Option<((f32, f32, f32, f32), (f32, f32, f32, f32), (f32, f32, f32, f32), (f32, f32), (f32, f32, f32, f32))> = None;
    for (key, file, label, expected) in cases {
        assert_eq!(label, expected, "{key}: production label");
        assert!(!label.contains("sendBubbleMessage"), "{key}: raw identifier leaked");
        let mut app = popup();
        let msg = Message::display_only(
            "acct", "room", "Thức", "Thức", &label, &format!("call-{key}"), false, 1,
        );
        let id = app.0.popup_mgr.add(msg);
        let mut context = static_context();
        let target = settle(&mut app, &mut context);
        let tree = context.accessibility();
        let has_label = tree.nodes.iter().any(|(_, n)| {
            n.value().is_some_and(|v| v.contains(expected))
                || n.label().is_some_and(|l| l.contains(expected))
        });
        assert!(has_label, "{key}: expected label {expected:?} not rendered");
        assert!(
            !tree.nodes.iter().any(|(_, n)| {
                n.value().is_some_and(|v| v.contains("sendBubbleMessage"))
                    || n.label().is_some_and(|l| l.contains("sendBubbleMessage"))
            }),
            "{key}: raw sendBubbleMessage still rendered"
        );
        let close = tree.nodes.iter()
            .find(|(_, n)| n.label() == Some("✕") || n.value() == Some("✕"))
            .expect("close button bounds")
            .1.bounds().expect("close bounds");
        let title = tree.nodes.iter()
            .find(|(_, n)| n.value() == Some("Thức") || n.label() == Some("Thức"))
            .expect("header title bounds")
            .1.bounds().expect("title bounds");
        let card = app.0.picker_card_rects[&id];
        let row = app.0.message_rows[&(id, 0)];
        let popup_size = app.0.popup_size;
        let (w, h) = save_png(&target, file);
        assert!(w as f32 == popup_size.0 && h as f32 == popup_size.1, "{key}: png {w}x{h} vs popup {popup_size:?}");
        let close_rect = (((close.x0 + close.x1) / 2.0) as f32, ((close.y0 + close.y1) / 2.0) as f32,
            (close.x1 - close.x0) as f32, (close.y1 - close.y0) as f32);
        let title_rect = (((title.x0 + title.x1) / 2.0) as f32, ((title.y0 + title.y1) / 2.0) as f32,
            (title.x1 - title.x0) as f32, (title.y1 - title.y0) as f32);
        println!(
            "CALL_LABEL_RENDER {key} label={label:?} png={file} {w}x{h} card={card:?} row={row:?} close={close_rect:?} title={title_rect:?} popup={popup_size:?}"
        );
        let geom = (card, row, close_rect, popup_size, title_rect);
        if let Some(base) = baseline {
            let near = |a: f32, b: f32| (a - b).abs() <= 2.0;
            let (bcard, brow, bclose, bpopup, btitle) = base;
            assert!(near(card.0, bcard.0) && near(card.1, bcard.1) && near(card.2, bcard.2) && near(card.3, bcard.3),
                "{key}: card geometry drifted card={card:?} base={bcard:?}");
            assert!(near(row.1, brow.1) && near(row.2, brow.2) && near(row.3, brow.3),
                "{key}: message row geometry drifted row={row:?} base={brow:?}");
            assert!(near(close_rect.0, bclose.0) && near(close_rect.1, bclose.1)
                && near(close_rect.2, bclose.2) && near(close_rect.3, bclose.3),
                "{key}: header close control drifted close={close_rect:?} base={bclose:?}");
            assert!(near(title_rect.0, btitle.0) && near(title_rect.1, btitle.1)
                && near(title_rect.2, btitle.2) && near(title_rect.3, btitle.3),
                "{key}: header title drifted title={title_rect:?} base={btitle:?}");
            assert!(near(popup_size.0, bpopup.0) && near(popup_size.1, bpopup.1),
                "{key}: popup size drifted popup={popup_size:?} base={bpopup:?}");
        } else {
            baseline = Some(geom);
        }
    }
    println!("CALL_LABEL_RENDER_DIR {}", dir.display());
}
