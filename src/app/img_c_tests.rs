// Included in app::tests. Native UI tests require Windows; geometry is pure.

fn img_c_media() -> zrust_notify_cpui::engine::Media {
    zrust_notify_cpui::engine::Media {
        href: "https://example.invalid/image.png".into(),
        thumb: "https://example.invalid/thumb.png".into(),
        width: 800,
        height: 600,
    }
}

#[test]
fn img_c_slot_preserves_aspect_and_caps_portraits_and_landscapes() {
    for (w, h) in [(800, 600), (600, 800), (1, 10000), (10000, 1)] {
        for available in [80.0, 168.0, 348.0] {
            let (sw, sh) = toast::image_slot(w, h, available);
            assert!(sw > 0.0 && sw <= available && sh > 0.0 && sh <= 110.001);
            assert!((sw / sh - w as f32 / h as f32).abs() <= 0.01);
        }
    }
}

#[test]
fn img_c_missing_metadata_is_a_stable_four_three_slot() {
    assert_eq!(toast::image_slot(0, 0, 100.0), (100.0, 75.0));
    assert_eq!(toast::image_slot(0, 10, 100.0), (100.0, 75.0));
    assert_eq!(toast::image_slot(10, 0, 100.0), (100.0, 75.0));
}

#[test]
fn img_c_lazy_gate_rejects_unmeasured_hidden_and_edge_touching_rows() {
    let body = Some((10.0, 60.0, 300.0, 140.0));
    assert!(!toast::image_visible(None, body));
    assert!(!toast::image_visible(
        Some((10.0, 60.0, 300.0, 100.0)),
        None
    ));
    for row in [
        (10.0, -40.0, 300.0, 100.0),
        (10.0, 200.0, 300.0, 100.0),
        (310.0, 60.0, 100.0, 100.0),
        (10.0, 60.0, 0.0, 100.0),
    ] {
        assert!(!toast::image_visible(Some(row), body));
    }
    assert!(toast::image_visible(Some((10.0, 59.0, 300.0, 100.0)), body));
}

#[test]
fn img_c_invisible_image_does_not_start_cache_request() {
    let url = "https://example.invalid/not-visible-img-c.png";
    assert!(TOAST_IMAGES.with(|images| !images.borrow().cache.contains(url)));
    assert_eq!(bitmap_for(url, false, MediaVariant::Thumbnail, "test", true, false).1, "Ảnh — chưa tải");
    assert!(TOAST_IMAGES.with(|images| !images.borrow().cache.contains(url)));
}

#[test]
fn imgbudget_c_owner_separates_accounts_and_conversation_kinds() {
    let mut message = fields_restricted("");
    message.account = "a:group:b".into();
    message.conversation_id = "c".into();
    message.is_group = true;
    let group = image_identity(&message);
    message.conversation_name = "renamed".into();
    assert_eq!(group, image_identity(&message));
    message.is_group = false;
    assert_ne!(group.0, image_identity(&message).0);
    message.is_group = true;
    message.account = "a".into();
    message.conversation_id = "bgroup:c".into();
    assert_ne!(group.1, image_identity(&message).1);
}

#[test]
fn imgbudget_c_blocked_thumbnail_is_idle_until_manual_click() {
    let url = "http://example.invalid/imgbudget-c-manual.png";
    let thumb = MediaVariant::Thumbnail;
    let contains = || TOAST_IMAGES.with(|images| images.borrow().cache.contains_variant(url, thumb));
    assert_eq!(bitmap_for(url, true, thumb, "owner", false, false).1, "Ảnh — chưa tải");
    assert!(!contains());
    assert!(bitmap_for(url, true, thumb, "owner", false, true).1.contains("HTTPS"));
    assert!(contains());
    assert!(TOAST_IMAGES.with(|images| !images.borrow().cache.contains(url)));
}

#[test]
fn imgbudget_c_toggle_on_open_card_loads_then_cancels_only_its_queue() {
    use MediaVariant::Thumbnail;

    // Hold all four workers at a loopback TLS handshake. FIFO requests behind
    // them stay queued until the listener drops, even on a fast network.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("https://{}", listener.local_addr().unwrap());
    let current = format!("{base}/current");
    let other = format!("{base}/other");
    let cache = TOAST_IMAGES.with(|images| images.borrow().cache.clone());
    let blockers = (0..4).map(|i| format!("{base}/hold-{i}")).collect::<Vec<_>>();
    for url in &blockers {
        cache.request(url);
    }

    let mut app = popup();
    let mut source = fields_restricted("");
    source.account = "account".into();
    source.conversation_id = "current".into();
    source.is_group = true;
    source.media = Some(img_c_media());
    source.media.as_mut().unwrap().thumb = current.clone();
    let (conversation, owner) = image_identity(&source);
    let mut sibling = source.clone();
    sibling.conversation_id = "other".into();
    let (_, other_owner) = image_identity(&sibling);
    let id = app.0.popup_mgr.add(source);
    let mut context = static_context();
    let mut target = settle(&mut app, &mut context);
    assert!(app.0.image_toggle_rects.contains_key(&id));
    assert!(!app.0.image_prefs.enabled("account", &conversation));
    assert!(!cache.contains_variant(&current, Thumbnail));

    click_label(&mut app, &mut context, &mut target, "Tự tải ảnh");
    context.frame(&mut target, &mut app);
    assert!(app.0.image_prefs.enabled("account", &conversation));
    // A missing entry also reports Loading, so require a real owner and key.
    let assert_queued = |url: &str, owner: &str| {
        assert!(cache.contains_variant(url, Thumbnail));
        assert!(cache.is_authorized(url, Thumbnail, owner));
        assert!(matches!(cache.state_variant(url, Thumbnail), MediaState::Loading));
    };
    assert_queued(&current, &owner);
    cache.request_gated(&other, Thumbnail, true, &other_owner, true, false);
    assert_queued(&other, &other_owner);

    click_label(&mut app, &mut context, &mut target, "Tự tải ảnh");
    context.frame(&mut target, &mut app);
    assert!(app.0.image_toggle_rects.contains_key(&id));
    assert!(!app.0.image_prefs.enabled("account", &conversation));
    assert!(!cache.contains_variant(&current, Thumbnail));
    assert!(!cache.is_authorized(&current, Thumbnail, &owner));
    assert_queued(&other, &other_owner);
    assert!(blockers.iter().all(|url| matches!(cache.state(url), MediaState::Loading)));
}

#[test]
fn img_c_loader_rejection_reason_survives_ui_mapping() {
    let (_, error) = bitmap_for("http://example.invalid/rejected.png", true, MediaVariant::Thumbnail, "test", true, false);
    assert!(error.contains("HTTPS"), "{error}");
    assert!(!error.contains("hết hạn"));
}

struct ImgCSlot {
    media: zrust_notify_cpui::engine::Media,
    height: f32,
}
impl App for ImgCSlot {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let (_, response) = ui.column().w(300.0).children_with_response(|ui| {
            toast_image_ui(ui, &self.media, false, "test", false);
        });
        self.height = response.rect().h;
    }
}

#[test]
fn img_c_native_bitmap_and_placeholder_share_reserved_height() {
    let media = img_c_media();
    TOAST_IMAGES.with(|images| *images.borrow_mut() = ToastImages::default());
    let mut app = ImgCSlot {
        media: media.clone(),
        height: 0.0,
    };
    let mut context = static_context();
    let mut target = Offscreen::new_transparent(380.0, 300.0, 1.0).unwrap();
    for _ in 0..4 {
        context.frame(&mut target, &mut app);
    }
    let placeholder_height = app.height;
    assert!(placeholder_height > 0.0);
    // Decoder dimensions deliberately differ: decoded content may not resize slot.
    let bitmap = Bitmap::from_rgba(2, 1, vec![255u8; 8]).unwrap();
    TOAST_IMAGES.with(|images| {
        let mut images = images.borrow_mut();
        images.cache.request_gated(&media.thumb, MediaVariant::Thumbnail, true, "test", false, true);
        images.bitmaps.insert(media.thumb.clone(), bitmap);
    });
    for _ in 0..4 {
        context.frame(&mut target, &mut app);
    }
    assert!((app.height - placeholder_height).abs() < 0.1);
    assert!(context.accessibility().nodes.iter().any(|(_, node)| {
        node.role() == cpui::accesskit::Role::Image && node.label() == Some("Ảnh — bấm để xem lớn")
    }));
    TOAST_IMAGES.with(|images| *images.borrow_mut() = ToastImages::default());
}

#[test]
fn img_c_locked_group_body_opens_viewer_without_reply_or_react() {
    let mut app = popup();
    let mut source = fields_restricted("");
    source.account = "img-c-account".into();
    source.conversation_id = "locked".into();
    source.is_group = true;
    source.media = Some(img_c_media());
    let (conversation, _) = image_identity(&source);
    app.0.image_prefs.set(&source.account, &conversation, true).unwrap();
    let id = app.0.popup_mgr.add(source);
    let bitmap = Bitmap::from_rgba(2, 1, vec![255u8; 8]).unwrap();
    TOAST_IMAGES.with(|images| {
        let mut images = images.borrow_mut();
        *images = ToastImages::default();
        images.bitmaps.insert(img_c_media().thumb, bitmap);
    });
    let mut context = static_context();
    let mut target = Offscreen::new_transparent(380.0, 720.0, 1.0).unwrap();
    for _ in 0..12 {
        context.frame(&mut target, &mut app);
    }
    let (x, y, _, h) = app.0.message_rows[&(id, 0)];
    context.input.pointer = Some((x + 2.0, y + h / 2.0));
    context.input.pressed = true;
    context.frame(&mut target, &mut app);
    context.input.released = true;
    context.frame(&mut target, &mut app);
    assert!(TOAST_IMAGES.with(|images| images.borrow().viewer.is_some()));
    assert!(!app.0.composer_open.contains(&id));
    assert!(!app.0.reaction_pickers.contains_key(&id));
    assert!(!app.0.toasts.items[0].expanded);
    TOAST_IMAGES.with(|images| *images.borrow_mut() = ToastImages::default());
}

#[test]
fn img_c_viewer_escape_clears_state_without_touching_composer() {
    struct Viewer;
    impl App for Viewer {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            image_viewer_ui(ui);
        }
    }
    TOAST_IMAGES.with(|images| images.borrow_mut().viewer = Some(img_c_media()));
    let mut context = static_context();
    let mut target = Offscreen::new_transparent(380.0, 300.0, 1.0).unwrap();
    context.input.keys.push(cpui::Key::Escape);
    context.frame(&mut target, &mut Viewer);
    assert!(TOAST_IMAGES.with(|images| images.borrow().viewer.is_none()));
}
