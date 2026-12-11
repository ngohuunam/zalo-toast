// Include in app::tests after tests.rs. Windows-only app tests, not Linux runtime evidence.

fn rd_b_bounds(
    context: &Context,
    predicate: impl Fn(&cpui::accesskit::Node) -> bool,
) -> cpui::accesskit::Rect {
    context
        .accessibility()
        .nodes
        .iter()
        .find_map(|(_, node)| {
            predicate(node).then(|| node.bounds().expect("observed widget needs bounds"))
        })
        .expect("missing RD-B widget")
}

fn rd_b_input(context: &Context) -> cpui::accesskit::Rect {
    rd_b_bounds(context, |node| {
        node.role() == cpui::accesskit::Role::MultilineTextInput
    })
}

fn rd_b_label(context: &Context, label: &str) -> cpui::accesskit::Rect {
    rd_b_bounds(context, |node| node.label() == Some(label))
}

fn rd_b_assert_send_row(context: &Context) {
    let input = rd_b_input(context);
    let send = rd_b_label(context, ">");
    assert!(
        (input.y0 - send.y0).abs() <= 1.0,
        "send/input top: {input:?} {send:?}"
    );
    assert!(
        (input.y1 - send.y1).abs() <= 1.0,
        "send/input bottom: {input:?} {send:?}"
    );
    assert!(
        input.x1 <= send.x0 && send.x0 - input.x1 <= 12.0,
        "send belongs immediately beside input: {input:?} {send:?}"
    );
}

fn rd_b_assert_no_floating_collapse(app: &Popup, context: &Context, id: u64) {
    let toast = app
        .0
        .toasts
        .items
        .iter()
        .find(|toast| toast.card.id == id)
        .unwrap();
    if !toast.expanded {
        assert!(
            !context.accessibility().nodes.iter().any(|(_, node)| {
                node.label() == Some("Thu nhỏ") || node.value() == Some("Thu nhỏ")
            }),
            "reading is closed: composer must not expose floating Thu nhỏ"
        );
    }
}

#[test]
fn rd_b_two_rows_quote_then_equal_height_input_send_inside_card() {
    for width in [300.0, 380.0] {
        let mut app = popup();
        let id = app.0.popup_mgr.add(message("source body"));
        let mut context = static_context();
        let mut target = Offscreen::new_transparent(width, 720.0, 1.0).unwrap();
        for _ in 0..12 {
            context.frame(&mut target, &mut app);
        }
        open_popup_reply(&mut app, &mut context, &mut target, id, 0);
        for _ in 0..8 {
            context.frame(&mut target, &mut app);
        }
        rd_b_assert_send_row(&context);
        assert!(
            !app.0.toasts.items[0].expanded,
            "reply alone must not open reading"
        );
        rd_b_assert_no_floating_collapse(&app, &context, id);
        let input = rd_b_input(&context);
        let cancel = rd_b_label(&context, "−");
        let quote = rd_b_bounds(&context, |node| {
            node.role() == cpui::accesskit::Role::Label
                && node
                    .value()
                    .is_some_and(|value| value.starts_with("Trích dẫn "))
        });
        let (cx, cy, cw, ch) = app.0.picker_card_rects[&id];
        let (x, y, w, h) = app.0.composer_overlay_rects[&id];
        assert!(
            x >= cx && x + w <= cx + cw + 1.0 && y >= cy && y + h <= cy + ch + 1.0,
            "composer must be inside its own card: {:?} {:?}",
            (x, y, w, h),
            (cx, cy, cw, ch)
        );
        assert!(
            (cy + ch - y - h).abs() <= 16.0,
            "composer anchored at card bottom"
        );
        assert!(
            quote.y1 <= input.y0 && cancel.y1 <= input.y0 + 1.0,
            "quote/cancel are one row above input: {quote:?} {cancel:?} {input:?}"
        );
        assert!(quote.x1 <= cancel.x0 + 1.0, "minus is at the chip end");
        assert!(
            quote.y1 - quote.y0 <= input.y1 - input.y0 + 1.0,
            "quote is single line"
        );
        assert!(
            f64::from(h) <= (input.y1 - input.y0) + (cancel.y1 - cancel.y0) + 24.0,
            "two rows only, no third control row or dead area: height={h}"
        );
        let (_, hy, _, hh) = app.0.history_viewports[&id];
        assert!(hy + hh <= y + 1.0, "composer may not cover source history");
        let row = app.0.message_rows[&(id, 0)];
        assert!(
            row.1 + row.3 <= y + 1.0,
            "source row must remain above composer"
        );
    }
}

#[test]
fn rd_b_long_quote_is_single_line_and_cancel_preserves_exact_draft_and_editor() {
    let mut app = popup();
    let text = "very long quote body ".repeat(40);
    let id = app.0.popup_mgr.add(message(&text));
    let draft = "  giữ nguyên bản nháp  ";
    app.0.popup_mgr.set_draft(id, draft);
    let mut context = static_context();
    let mut target = settle(&mut app, &mut context);
    open_popup_reply(&mut app, &mut context, &mut target, id, 0);
    target = settle(&mut app, &mut context);
    let input = rd_b_input(&context);
    let quote = rd_b_bounds(&context, |node| {
        node.role() == cpui::accesskit::Role::Label
            && node
                .value()
                .is_some_and(|value| value.starts_with("Trích dẫn "))
    });
    assert!(
        quote.y1 - quote.y0 <= input.y1 - input.y0,
        "long quote must not wrap"
    );
    let cancel = rd_b_label(&context, "−");
    assert!(
        quote.x1 <= cancel.x0 + 1.0,
        "long quote must leave minus visible"
    );
    // Native truncate may expose the full accessibility value while painting an ellipsis.
    // Bounds test clipping; actual ellipsis glyph still needs Windows visual acceptance.
    assert_eq!(app.0.popup_mgr.snapshot()[0].quote_message().text, text);
    click_label(&mut app, &mut context, &mut target, "−");
    target = settle(&mut app, &mut context);
    let card = &app.0.popup_mgr.snapshot()[0];
    assert!(!card.quoted);
    assert_eq!(card.draft, draft);
    assert_eq!(app.0.editors[&id], draft);
    assert!(app.0.composer_open.contains(&id));
    assert_eq!(
        rd_b_input(&context),
        input,
        "quote cancellation keeps editor row stable"
    );
    click_label(&mut app, &mut context, &mut target, draft);
    context.input.keys.push(cpui::Key::End);
    context.frame(&mut target, &mut app);
    context.input.text.push('!');
    context.frame(&mut target, &mut app);
    assert_eq!(app.0.popup_mgr.snapshot()[0].draft, format!("{draft}!"));
}

fn rd_b_input_pixels(target: &Offscreen, bounds: cpui::accesskit::Rect) -> Vec<u32> {
    let image = target.snapshot();
    let mut pixels = Vec::new();
    // Ignore borders, right-hand scrollbar and blinking caret at the far left.
    for y in (bounds.y0.ceil() as usize + 5)..(bounds.y1.floor() as usize - 5) {
        for x in (bounds.x0.ceil() as usize + 12)..(bounds.x1.floor() as usize - 12) {
            pixels.push(image.pixels[y * image.width as usize + x]);
        }
    }
    pixels
}

#[test]
fn rd_b_input_grows_one_to_three_lines_then_wheel_scrolls_inside_cap() {
    let mut app = popup();
    let id = app.0.popup_mgr.add(message("stable source"));
    let mut context = static_context();
    let mut target = settle(&mut app, &mut context);
    open_popup_reply(&mut app, &mut context, &mut target, id, 0);
    target = settle(&mut app, &mut context);
    let one = rd_b_input(&context);
    let rows = app.0.message_rows.clone();
    let history = app.0.history_viewports.clone();
    context.input.text.push_str("first");
    context.frame(&mut target, &mut app);
    context.input.shift = true;
    context.input.keys.push(cpui::Key::Enter);
    context.frame(&mut target, &mut app);
    context.input.shift = false;
    context.input.text.push_str("second");
    context.frame(&mut target, &mut app);
    target = settle(&mut app, &mut context);
    let two = rd_b_input(&context);
    assert!(two.y1 - two.y0 > one.y1 - one.y0 + 5.0);
    assert_eq!(
        app.0.popup_mgr.snapshot()[0].draft,
        "first\nsecond",
        "Shift+Enter inserts, not sends"
    );
    context.input.text.push_str("\nthird");
    context.frame(&mut target, &mut app);
    target = settle(&mut app, &mut context);
    let three = rd_b_input(&context);
    assert!(three.y1 - three.y0 > two.y1 - two.y0 + 5.0);
    rd_b_assert_send_row(&context);
    context
        .input
        .text
        .push_str("\nWWWWWW\niiiiii\n888888\nlast");
    context.frame(&mut target, &mut app);
    target = settle(&mut app, &mut context);
    let capped = rd_b_input(&context);
    assert!(
        ((capped.y1 - capped.y0) - (three.y1 - three.y0)).abs() <= 1.0,
        "input must cap at three rows, not lose overflow text"
    );
    assert_eq!(
        app.0.popup_mgr.snapshot()[0].draft,
        "first\nsecond\nthird\nWWWWWW\niiiiii\n888888\nlast"
    );
    context.input.pointer = Some((
        ((capped.x0 + capped.x1) / 2.0) as f32,
        ((capped.y0 + capped.y1) / 2.0) as f32,
    ));
    context.input.scroll_began = true;
    context.input.scroll = -100_000.0;
    for _ in 0..4 {
        context.frame(&mut target, &mut app);
    }
    let top = rd_b_input_pixels(&target, capped);
    context.input.scroll_began = true;
    context.input.scroll = 100_000.0;
    for _ in 0..4 {
        context.frame(&mut target, &mut app);
    }
    let bottom = rd_b_input_pixels(&target, capped);
    assert!(
        top.iter().zip(&bottom).filter(|(a, b)| a != b).count() > 20,
        "wheel over capped input must visibly scroll its content"
    );
    assert_eq!(rd_b_input(&context), capped);
    assert_eq!(
        app.0.message_rows, rows,
        "input scrolling/growth cannot reflow source"
    );
    assert_eq!(
        app.0.history_viewports, history,
        "input scroll cannot scroll history"
    );
    rd_b_assert_send_row(&context);
    rd_b_assert_no_floating_collapse(&app, &context, id);
}

#[test]
fn rd_b_composer_open_close_and_input_growth_have_intermediate_geometry() {
    let start = Instant::now();
    let mut app = AnimatedCards {
        app: popup().0,
        now: start,
        motion: true,
        height: 0.0,
    };
    let id = app.app.popup_mgr.add(message("animated source"));
    let mut context = Context::new(dark_theme());
    let mut target = Offscreen::new_transparent(380.0, 720.0, 1.0).unwrap();
    for ms in (0..=400).step_by(16) {
        animated_frame(&mut app, &mut context, &mut target, start, ms);
    }
    let closed_card = app.app.picker_card_rects[&id];
    open_animated_card_composer(&mut app, &mut context, &mut target, start, 500, id);
    let full_card = app.app.picker_card_rects[&id];
    assert!(
        full_card.3 > closed_card.3,
        "composer footer extends its card"
    );
    let rows = app.app.message_rows.clone();
    let history = app.app.history_viewports.clone();
    app.app.editors.insert(id, "one\ntwo\nthree".into());
    app.app.popup_mgr.set_draft(id, "one\ntwo\nthree");
    // CPUI responses expose the preceding layout: the native editor first
    // lays out its new rows, then the card observes that intrinsic height and
    // starts easing. Render at the same 16ms cadence as the settling frames,
    // rather than skipping the frames that feed those retained measurements.
    for ms in (1000..=1064).step_by(16) {
        animated_frame(&mut app, &mut context, &mut target, start, ms);
        assert_eq!(app.app.message_rows, rows, "growth frame {ms} moved source");
        assert_eq!(app.app.history_viewports, history);
    }
    let growing_card = app.app.picker_card_rects[&id];
    assert_eq!(app.app.message_rows, rows);
    assert_eq!(app.app.history_viewports, history);
    for ms in (1080..=1400).step_by(16) {
        animated_frame(&mut app, &mut context, &mut target, start, ms);
        assert_eq!(app.app.message_rows, rows, "growth frame {ms} moved source");
        assert_eq!(app.app.history_viewports, history);
    }
    let grown = app.app.composer_overlay_rects[&id];
    let grown_card = app.app.picker_card_rects[&id];
    assert!(
        full_card.3 < growing_card.3 && growing_card.3 < grown_card.3,
        "card/footer reveal must ease: {full_card:?} {growing_card:?} {grown_card:?}"
    );
    app.app.composer_open.remove(&id);
    for ms in (1500..=1564).step_by(16) {
        animated_frame(&mut app, &mut context, &mut target, start, ms);
        let footer = app.app.composer_overlay_rects.get(&id)
            .expect("closing controls stay mounted while fading");
        assert!(footer.2 > 0.0 && footer.3 > 0.0,
            "closing frame {ms} must retain measured visible geometry: {footer:?}");
        assert_eq!(app.app.message_rows, rows, "closing frame {ms} moved source");
        assert_eq!(app.app.history_viewports, history);
    }
    let closing = app
        .app
        .composer_overlay_rects
        .get(&id)
        .copied()
        .expect("exit retained for easing");
    let closing_card = app.app.picker_card_rects[&id];
    assert!(
        closed_card.3 < closing_card.3 && closing_card.3 < grown_card.3,
        "closing card height must have an intermediate state"
    );
    assert_eq!(app.app.message_rows, rows);
    assert_eq!(app.app.history_viewports, history);
    assert!(
        closing.1 > grown.1,
        "closing slides towards bottom: {grown:?} {closing:?}"
    );
    for ms in (1580..=1840).step_by(16) {
        animated_frame(&mut app, &mut context, &mut target, start, ms);
        assert_eq!(
            app.app.message_rows, rows,
            "closing frame {ms} moved source"
        );
        assert_eq!(app.app.history_viewports, history);
    }
    assert!(!app.app.composer_overlay_rects.contains_key(&id));
    app.app.composer_open.insert(id);
    for ms in (1900..=1964).step_by(16) {
        animated_frame(&mut app, &mut context, &mut target, start, ms);
        assert_eq!(app.app.message_rows, rows, "opening frame {ms} moved source");
        assert_eq!(app.app.history_viewports, history);
    }
    let opening = app.app.composer_overlay_rects[&id];
    let opening_card = app.app.picker_card_rects[&id];
    assert_eq!(app.app.message_rows, rows);
    assert_eq!(app.app.history_viewports, history);
    for ms in (1980..=2240).step_by(16) {
        animated_frame(&mut app, &mut context, &mut target, start, ms);
        assert_eq!(
            app.app.message_rows, rows,
            "opening frame {ms} moved source"
        );
        assert_eq!(app.app.history_viewports, history);
    }
    let opened = app.app.composer_overlay_rects[&id];
    let opened_card = app.app.picker_card_rects[&id];
    assert!(
        closed_card.3 < opening_card.3 && opening_card.3 < opened_card.3,
        "opening card height must have an intermediate state"
    );
    assert!(
        opening.1 > opened.1,
        "opening slides up from bottom, not snap"
    );
    assert_eq!(
        app.app.message_rows, rows,
        "all intermediate composer states retain source geometry"
    );
}
