// Included in app::tests. Native UI tests require Windows; geometry is pure.


#[test]
fn img_c_inline_arrow_layout() {
    let mut app = popup();
    let mut source = fields_restricted("[Ảnh]");
    source.account = "account".into();
    source.conversation_id = "current".into();
    source.conversation_name = "Tuyền khui bom ❤️".into();
    source.sender = "Bich Tuyền Lê".into();
    source.is_group = true;
    let mut plain = popup();
    let plain_id = plain.0.popup_mgr.add(source.clone());
    let mut plain_context = static_context();
    let _plain_target = settle(&mut plain, &mut plain_context);
    let plain_row = plain.0.message_rows[&(plain_id, 0)];
    let plain_card = plain.0.picker_card_rects[&plain_id];
    source.media = Some(img_c_media());
    source.media.as_mut().unwrap().thumb = "http://example.invalid/inline-error".into();
    let (conversation, _) = image_identity(&source);
    let id = app.0.popup_mgr.add(source);
    let mut context = static_context();
    let mut target = settle(&mut app, &mut context);
    for _ in 0..6 { context.frame(&mut target, &mut app); }
    let layout = |app: &Popup| (
        app.0.picker_card_rects[&id], app.0.history_viewports[&id],
        app.0.message_rows[&(id, 0)], app.0.image_toggle_rects[&id],
    );
    let before = layout(&app);
    let (card, history, row, arrow) = before;
    let tree = context.accessibility();
    let bounds = |label: &str| tree.nodes.iter().find(|(_, n)| n.label() == Some(label))
        .unwrap().1.bounds().unwrap();
    let pin = bounds("Ghim");
    let load = bounds("↓");
    let header = (card.0 + 10.0, card.1 + 10.0, card.2 - 20.0, CONTROL_HOVER_SIZE);
    println!("header {header:?} card {card:?} plain {plain_card:?} history {history:?} row {row:?} plain row {plain_row:?} arrow {arrow:?} pin {pin:?} load {load:?}");
    assert_eq!(plain_row.3, 22.0);
    assert_eq!(row.3, plain_row.3);
    assert_eq!(card.3, plain_card.3);
    assert!(row.1 >= history.1 && row.1 >= header.1 + header.3);
    assert!(arrow.0 > row.0 && arrow.0 + arrow.2 <= row.0 + row.2);
    assert_eq!((arrow.1, arrow.3), (row.1, row.3));
    assert_eq!((load.x0 as f32, load.y0 as f32, load.width() as f32, load.height() as f32), arrow);
    assert!(pin.x0 >= header.0 as f64 && pin.y1 <= history.1 as f64);
    assert_eq!(tree.nodes.iter().filter(|(_, n)| n.label() == Some("↓")).count(), 1);
    assert!(tree.nodes.iter().all(|(_, n)| !matches!(n.label(), Some("Tự tải ảnh" | "Tải"))));
    assert!(tree.nodes.iter().any(|(_, n)| n.label().or(n.value()).unwrap_or("").contains("[Ảnh]")));
    hover_label(&mut app, &mut context, &mut target, "↓");
    assert_eq!(layout(&app), before);
    click_label(&mut app, &mut context, &mut target, "↓");
    for _ in 0..4 { context.frame(&mut target, &mut app); }
    assert_eq!(layout(&app), before);
    assert!(!app.0.image_prefs.enabled("account", &conversation));
    assert!(context.accessibility().nodes.iter().any(|(_, n)| n.label().or(n.value()) == Some("!")));
    click_label(&mut app, &mut context, &mut target, "↓");
    assert_eq!(layout(&app), before);
    assert!(!app.0.composer_open.contains(&id));
    assert!(!app.0.reaction_pickers.contains_key(&id));
}

#[test]
fn img_c_two_message_long_title_header() {
    let title = "Tuyền khui bom ❤️ nhóm chia sẻ hình ảnh gia đình và bạn bè cuối tuần";
    let mut app = popup();
    let mut first = Message::display_only("acct", "room", title, "Bich Tuyền Lê", "Chào", "text", true, 1);
    first.interaction = fields_restricted("").interaction;
    let id = app.0.popup_mgr.add(first);
    let mut image = Message::display_only("acct", "room", title, "Bich Tuyền Lê", "[Ảnh]", "image", true, 2);
    image.interaction = fields_restricted("").interaction;
    image.media = Some(img_c_media());
    assert_eq!(app.0.popup_mgr.add(image), id);
    let mut context = static_context();
    let mut target = settle(&mut app, &mut context);
    for pin in ["Ghim", "Bỏ ghim"] {
        if pin == "Bỏ ghim" {
            click_label(&mut app, &mut context, &mut target, "Ghim");
        }
        for expanded in [false, true] {
            app.0.toasts.items[0].expanded = expanded;
            target = settle(&mut app, &mut context);
            let tree = context.accessibility();
            let node = |name: &str| tree.nodes.iter().find(|(_, n)| {
                n.label() == Some(name) || n.value() == Some(name)
            });
            assert_eq!(node("Thu nhỏ").is_some(), expanded);
            let mut labels = vec![title, "2 tin"];
            if expanded {
                labels.push("Thu nhỏ");
            }
            labels.extend([pin, zrust_notify_cpui::chatwindow::EXPAND_TOOLTIP, "✕"]);
            let rects = labels.into_iter().map(|name| {
                node(name).unwrap_or_else(|| panic!("missing {name}")).1.bounds().unwrap()
            }).collect::<Vec<_>>();
            let (x, y, w, _) = app.0.picker_card_rects[&id];
            println!("expanded={expanded} title/count/{pin}/✕ {rects:?}");
            let mut left = x + 10.0;
            for rect in &rects {
                assert!(rect.x0 as f32 >= left && rect.x1 > rect.x0, "{rect:?} after {left}");
                assert!(rect.y0 as f32 >= y + 10.0 && rect.y1 > rect.y0);
                assert!(rect.y1 as f32 <= y + 10.0 + CONTROL_HOVER_SIZE);
                left = rect.x1 as f32;
            }
            assert!(left <= x + w - 10.0);
            assert!(node("Tự tải ảnh").is_none());
            // Lock-c: a locked group header spends 16 + 4 logical px on the
            // padlock badge before this title (see toast_lock::ICON_SIZE/GAP),
            // so the 124 px unlocked long-title budget leaves 104 px here.
            // The expand button added a 22 px cell plus one header gap to the
            // fixed controls, taken out of that same title budget.
            assert!(
                rects[0].width()
                    >= 124.0
                        - zrust_notify_cpui::toast_lock::ICON_SIZE as f64
                        - zrust_notify_cpui::toast_lock::ICON_GAP as f64
                        - crate::chatwindow_cpui::EXPAND_CELL as f64
                        - 3.0,
                "{rects:?}"
            );
            let arrow = node("↓").unwrap().1.bounds().unwrap();
            assert!(arrow.y0 >= (y + 10.0 + CONTROL_HOVER_SIZE) as f64);
            assert_eq!(arrow.height(), 22.0);
        }
    }
}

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
    assert!(!app.0.composer_open.contains(&id));
    assert!(!app.0.reaction_pickers.contains_key(&id));
    assert!(!app.0.toasts.items[0].expanded);
    assert!(TOAST_IMAGES.with(|images| images.borrow().viewer.is_none()));

    hover_label(&mut app, &mut context, &mut target, "↓");
    context.input.secondary = true;
    assert!(context.frame(&mut target, &mut app).open_windows.is_empty());
    context.frame(&mut target, &mut app);
    assert!(app.0.image_prefs.enabled("account", &conversation));
    // A missing entry also reports Loading, so require a real owner and key.
    let assert_queued = |url: &str, owner: &str| {
        assert!(cache.contains_variant(url, Thumbnail));
        assert!(cache.is_authorized(url, Thumbnail, owner));
        assert!(matches!(cache.state_variant(url, Thumbnail), MediaState::Loading));
    };
    assert_queued(&current, &owner);
    assert_eq!(app.0.message_rows[&(id, 0)].3, 22.0);
    assert!(context.accessibility().nodes.iter().any(|(_, n)| n.label().or(n.value()) == Some("…")));
    cache.request_gated(&other, Thumbnail, true, &other_owner, true, false);
    assert_queued(&other, &other_owner);

    hover_label(&mut app, &mut context, &mut target, "↓");
    context.input.secondary = true;
    assert!(context.frame(&mut target, &mut app).open_windows.is_empty());
    context.frame(&mut target, &mut app);
    assert!(app.0.image_toggle_rects.contains_key(&id));
    assert!(!app.0.image_prefs.enabled("account", &conversation));
    assert!(!cache.contains_variant(&current, Thumbnail));
    assert!(!app.0.composer_open.contains(&id));
    assert!(!app.0.reaction_pickers.contains_key(&id));
    assert!(!app.0.toasts.items[0].expanded);
    assert!(TOAST_IMAGES.with(|images| images.borrow().viewer.is_none()));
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
        let (_, response) = ui.column().w(300.0).gap(0.0).children_with_response(|ui| {
            toast_image_ui(ui, &self.media, false, "test", false);
        });
        self.height = response.rect().h;
    }
}

fn toggleui_n_seed_loaded(source: &Message, auto: bool) {
    let (_, owner) = image_identity(source);
    let url = source.media.as_ref().unwrap().thumbnail_url();
    let mut rgba = Vec::new();
    for y in 0..60_i32 {
        for x in 0..80_i32 {
            let color = if y > 52 - (x - 40).abs() / 2 { [31, 115, 98, 255] }
                else if y > 15 + (x - 26).abs() { [68, 109, 156, 255] }
                else if (x - 58).pow(2) + (y - 15).pow(2) < 64 { [255, 199, 60, 255] }
                else { [158, 218, 250, 255] };
            rgba.extend_from_slice(&color);
        }
    }
    TOAST_IMAGES.with(|images| {
        let mut images = images.borrow_mut();
        images.cache.request_gated(url, MediaVariant::Thumbnail, true, &owner, auto, !auto);
        images.bitmaps.insert(url.into(), Bitmap::from_rgba(80, 60, rgba).unwrap());
    });
}

#[test]
fn toggleui_n_loaded_replaces_marker_and_download_for_manual_and_auto() {
    for auto in [false, true] {
        TOAST_IMAGES.with(|images| *images.borrow_mut() = ToastImages::default());
        let mut app = popup();
        let mut source = Message::display_only("acct", "room", "Ng H Nam", "Bich Tuyền Lê", "[Ảnh]", "m0", true, 1);
        source.media = Some(img_c_media());
        let id = app.0.popup_mgr.add(source.clone());
        let mut context = static_context();
        let mut target = settle(&mut app, &mut context);
        assert_eq!(app.0.image_toggle_rects[&id].2, 22.0);
        if auto {
            app.0.image_prefs.set(&source.account, &image_identity(&source).0, true).unwrap();
        }
        toggleui_n_seed_loaded(&source, auto);
        for _ in 0..20 {
            context.frame(&mut target, &mut app);
        }
        assert!(!app.0.image_toggle_rects.contains_key(&id));
        assert!(app.0.earlier_image_rects[&id].is_empty());
        let tree = context.accessibility();
        assert!(tree.nodes.iter().any(|(_, n)| n.role() == cpui::accesskit::Role::Image));
        assert!(!tree.nodes.iter().filter_map(|(_, n)| n.label().or(n.value()))
            .any(|s| s.contains("[Ảnh]") || s == "↓"));
    }
    TOAST_IMAGES.with(|images| *images.borrow_mut() = ToastImages::default());
}

#[test]
fn img_c_native_bitmap_replaces_placeholder_with_thumbnail() {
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
    let inline_height = app.height;
    assert_eq!(inline_height, 22.0);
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
    assert!((app.height - 56.0).abs() < 0.1);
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
