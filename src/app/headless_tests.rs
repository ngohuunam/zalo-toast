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
    let media = img_c_media();
    TOAST_IMAGES.with(|images| {
        let mut images = images.borrow_mut();
        images.viewer = Some(media.clone());
        images.bitmaps.insert(media.href.clone(), Bitmap::from_rgba(2, 1, vec![255; 8]).unwrap());
    });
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
        images.borrow_mut().bitmaps.remove(&media.href);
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
fn headless_rule21_thumbnail_placeholder_and_decoded_bitmap_keep_slot() {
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
    assert!(before > 0.0);
    h.get(ToastRole::Label, "Ảnh — chưa tải");
    // Real decoded Bitmap is injected at the cache seam, avoiding network in
    // a geometry regression. Decoder/network integration is separately tested.
    TOAST_IMAGES.with(|images| {
        images.borrow_mut().bitmaps.insert(
            media.thumb.clone(),
            Bitmap::from_rgba(2, 1, vec![255; 8]).unwrap(),
        );
    });
    for _ in 0..4 {
        h.frame();
    }
    assert!((h.app.height - before).abs() < 0.1);
    let image = h.get(ToastRole::Image, "Ảnh — bấm để xem lớn").rect();
    assert!(image.w > 0.0 && image.h > 0.0 && image.h <= before);
    TOAST_IMAGES.with(|images| {
        images.borrow_mut().bitmaps.remove(&media.thumb);
    });
}
