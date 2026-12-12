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
    assert_eq!(image_bitmap(url, false).1, "Ảnh — chưa tải");
    assert!(TOAST_IMAGES.with(|images| !images.borrow().cache.contains(url)));
}

#[test]
fn img_c_loader_rejection_reason_survives_ui_mapping() {
    let (_, error) = image_bitmap("http://example.invalid/rejected.png", true);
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
            toast_image_ui(ui, &self.media, false);
        });
        self.height = response.rect().h;
    }
}

#[test]
fn img_c_native_bitmap_and_placeholder_share_reserved_height() {
    let media = img_c_media();
    TOAST_IMAGES.with(|images| {
        images.borrow_mut().bitmaps.remove(&media.thumb);
    });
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
        images
            .borrow_mut()
            .bitmaps
            .insert(media.thumb.clone(), bitmap);
    });
    for _ in 0..4 {
        context.frame(&mut target, &mut app);
    }
    assert!((app.height - placeholder_height).abs() < 0.1);
    assert!(context.accessibility().nodes.iter().any(|(_, node)| {
        node.role() == cpui::accesskit::Role::Image && node.label() == Some("Ảnh — bấm để xem lớn")
    }));
    TOAST_IMAGES.with(|images| {
        images.borrow_mut().bitmaps.remove(&media.thumb);
    });
}

#[test]
fn img_c_locked_group_body_opens_viewer_without_reply_or_react() {
    let mut app = popup();
    let mut source = fields_restricted("");
    source.is_group = true;
    source.media = Some(img_c_media());
    let id = app.0.popup_mgr.add(source);
    let bitmap = Bitmap::from_rgba(2, 1, vec![255u8; 8]).unwrap();
    TOAST_IMAGES.with(|images| {
        let mut images = images.borrow_mut();
        images.viewer = None;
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
    TOAST_IMAGES.with(|images| {
        let mut images = images.borrow_mut();
        images.viewer = None;
        images.bitmaps.remove(&img_c_media().thumb);
    });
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
