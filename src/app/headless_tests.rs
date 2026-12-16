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
    assert!((h.app.height - before - 56.0).abs() < 0.1);
    let image = h.get(ToastRole::Image, "Ảnh — bấm để xem lớn").rect();
    assert!(image.w > 0.0 && image.h > 0.0 && image.h == 56.0 && image.y >= arrow.y + arrow.h);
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
