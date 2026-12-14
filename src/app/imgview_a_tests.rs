// Exercises the production viewer, not a geometry-only facsimile.
#[test]
fn imgview_a_drag_url_directly_from_image() {
    imgview_a_seed();
    let mut context = static_context();
    let mut target = Offscreen::new_transparent(640.0, 480.0, 1.0).unwrap();
    for _ in 0..4 { context.frame(&mut target, &mut ImgviewA); }
    context.input.pointer = Some((320.0, 240.0));
    context.frame(&mut target, &mut ImgviewA);
    context.input.pressed = true;
    context.input.down = true;
    context.frame(&mut target, &mut ImgviewA);
    context.input.pointer = Some((360.0, 240.0));
    context.input.down = true;
    let output = context.frame(&mut target, &mut ImgviewA);
    assert!(output.drag_out.is_some(), "image did not start native URL export");
    assert!(TOAST_IMAGES.with(|images| images.borrow().viewer.is_some()));
    TOAST_IMAGES.with(|images| images.borrow_mut().viewer = None);
}

struct ImgviewA;
impl App for ImgviewA {
    fn ui(&mut self, ui: &mut Ui<'_>) { image_viewer_ui(ui); }
}

fn imgview_a_seed() {
    let media = zrust_notify_cpui::engine::Media {
        href: "https://example.invalid/imgview-a.png".into(),
        thumb: String::new(), width: 400, height: 200,
    };
    TOAST_IMAGES.with(|slot| {
        let mut images = ToastImages::default();
        images.cache.set_viewer(Some(&media.href));
        images.viewer_owner = "imgview-a".into();
        images.cache.request_gated(
            &media.href, MediaVariant::Full, true, &images.viewer_owner, false, true,
        );
        images.full = Some(
            Bitmap::from_rgba(4, 2, vec![255; 32]).unwrap());
        images.viewer = Some(media);
        slot.replace(images);
    });
}

#[test]
fn imgview_a_renderer_single_surface_centered_fit() {
    for (width, height) in [(640.0, 480.0), (320.0, 720.0), (1000.0, 250.0)] {
        imgview_a_seed();
        let mut context = static_context();
        let mut target = Offscreen::new_transparent(width, height, 1.0).unwrap();
        for _ in 0..4 { context.frame(&mut target, &mut ImgviewA); }
        let tree = context.accessibility();
        let image_nodes: Vec<_> = tree.nodes.iter().filter(|(_, node)|
            node.role() == cpui::accesskit::Role::Image).collect();
        assert_eq!(image_nodes.len(), 1);
        let bounds = image_nodes[0].1.bounds().expect("image bounds");
        assert!(((bounds.x0 + bounds.x1) / 2.0 - width as f64 / 2.0).abs() < 0.6,
            "image not horizontally centered: {bounds:?}");
        assert!(((bounds.y0 + bounds.y1) / 2.0 - height as f64 / 2.0).abs() < 0.6,
            "image not vertically centered: {bounds:?}");
        assert!(bounds.x0 >= 0.0 && bounds.y0 >= 0.0
            && bounds.x1 <= width as f64 && bounds.y1 <= height as f64);
        assert!(((bounds.x1 - bounds.x0) / (bounds.y1 - bounds.y0) - 2.0).abs() < 0.02);
        assert!(!tree.nodes.iter().any(|(_, node)| node.role() == cpui::accesskit::Role::Button));
        assert!(!tree.nodes.iter().any(|(_, node)| node.label() == Some("Xem ảnh — Esc để đóng")
            || node.label() == Some("Kéo liên kết ảnh ra ngoài")));
        // Production source guards the layout-only overlay against a nested card returning.
        let source = include_str!("../app.rs");
        let viewer = source.split("fn image_viewer_ui(").nth(1).unwrap()
            .split("fn popup_window(").next().unwrap();
        for forbidden in ["floating_panel", ".bg_surface()", ".closable()", "ui.button("] {
            assert!(!viewer.contains(forbidden), "nested viewer surface: {forbidden}");
        }
    }
    TOAST_IMAGES.with(|images| images.borrow_mut().viewer = None);
}

#[test]
fn imgview_a_escape_and_outside_press_close_but_image_press_does_not() {
    for event in 0..4 {
        imgview_a_seed();
        let mut context = static_context();
        let mut target = Offscreen::new_transparent(640.0, 480.0, 1.0).unwrap();
        for _ in 0..3 { context.frame(&mut target, &mut ImgviewA); }
        match event {
            0 => context.input.keys.push(cpui::Key::Escape),
            1 => { context.input.pointer = Some((1.0, 1.0)); context.input.pressed = true; }
            2 => { context.input.pointer = Some((320.0, 240.0)); context.input.pressed = true; }
            _ => { context.input.pointer = Some((1.0, 1.0)); context.input.released = true; }
        }
        context.frame(&mut target, &mut ImgviewA);
        assert_eq!(TOAST_IMAGES.with(|images| images.borrow().viewer.is_some()), event >= 2);
    }
    TOAST_IMAGES.with(|images| images.borrow_mut().viewer = None);
}
