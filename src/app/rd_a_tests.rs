// Include inside app::tests, after tests.rs, to reuse its private CPUI fixtures.
// These are Windows app tests: a native Linux cargo test does NOT execute them.
// Observe reading via rendered full text and per-message presentation state.

fn rd_a_message(thread: &str, text: &str) -> Message {
    Message::display_only("acct", thread, "Group", "Alice", text, "rd-a", true, 0)
}

fn rd_a_has_value(context: &Context, value: &str) -> bool {
    context
        .accessibility()
        .nodes
        .iter()
        .any(|(_, node)| node.value() == Some(value) || node.label() == Some(value))
}

fn rd_a_assert_composer(app: &Popup, context: &Context, id: u64, expected: bool) {
    assert_eq!(
        app.0.composer_open.contains(&id),
        expected,
        "composer state is independent of expanded reading state"
    );
    assert_eq!(
        context
            .accessibility()
            .nodes
            .iter()
            .any(|(_, node)| matches!(node.role(),
                cpui::accesskit::Role::TextInput
                    | cpui::accesskit::Role::MultilineTextInput
                    | cpui::accesskit::Role::PasswordInput)),
        expected,
        "body reading must never create a reply input"
    );
    assert_eq!(rd_a_has_value(context, ">"), expected);
}

fn rd_a_assert_reading(app: &Popup, id: u64, expected: bool) {
    let toast = app
        .0
        .toasts
        .items
        .iter()
        .find(|toast| toast.card.id == id)
        .unwrap();
    assert_eq!(toast.expanded, expected, "expanded tracks reading only");
    assert_eq!(!toast.read_messages.is_empty(), expected);
}

fn rd_a_click_at(
    app: &mut Popup,
    context: &mut Context,
    target: &mut Offscreen,
    point: (f32, f32),
) {
    context.input.pointer = Some(point);
    context.input.pressed = true;
    context.frame(target, app);
    context.input.released = true;
    context.frame(target, app);
}

fn rd_a_click_body(
    app: &mut Popup,
    context: &mut Context,
    target: &mut Offscreen,
    id: u64,
    index: usize,
) {
    let (x, y, width, height) = app.0.message_rows[&(id, index)];
    assert!(width > 20.0 && height > 0.0);
    // Left edge of line one: never the reply/reaction overlay on the right,
    // nor the centre of a long label that lies outside its scroll viewport.
    rd_a_click_at(app, context, target, (x + 8.0, y + height.min(22.0) / 2.0));
}

fn rd_a_preview_has_hint(context: &Context) -> bool {
    context.accessibility().nodes.iter().any(|(_, node)| {
        node.value().or(node.label()).is_some_and(|text| {
            text.contains("...") || text.contains('…') || text.contains("Xem hết")
        })
    })
}

#[test]
fn rd_a_body_toggles_fulltext_and_never_opens_composer() {
    let text = "one\ntwo\nthree\nfour\nfive\nsix\nlast line";
    let full = format!("Alice: {text}");
    let mut app = popup();
    let id = app.0.popup_mgr.add(rd_a_message("body", text));
    let mut context = static_context();
    let mut target = settle(&mut app, &mut context);
    let compact_height = app.0.popup_size.1;
    assert!(!rd_a_has_value(&context, &full));
    assert!(
        rd_a_preview_has_hint(&context),
        "truncated body needs an explicit hint"
    );
    rd_a_assert_composer(&app, &context, id, false);

    rd_a_click_body(&mut app, &mut context, &mut target, id, 0);
    target = settle(&mut app, &mut context);
    assert!(
        rd_a_has_value(&context, &full),
        "reading must expose all original text"
    );
    rd_a_assert_composer(&app, &context, id, false);
    rd_a_assert_reading(&app, id, true);
    assert!(
        app.0.popup_size.1 > compact_height,
        "reading expands in place"
    );
    assert_eq!(app.0.popup_mgr.snapshot()[0].message.text, text);

    rd_a_click_body(&mut app, &mut context, &mut target, id, 0);
    settle(&mut app, &mut context);
    assert!(
        !rd_a_has_value(&context, &full),
        "second body click is the collapse affordance"
    );
    assert!(rd_a_preview_has_hint(&context));
    rd_a_assert_composer(&app, &context, id, false);
    rd_a_assert_reading(&app, id, false);
    assert!((app.0.popup_size.1 - compact_height).abs() <= 1.0);
}

#[test]
fn rd_a_reply_alone_opens_composer_without_enabling_reading() {
    let text = "one\ntwo\nthree\nfour\nfive\nsix";
    let full = format!("Alice: {text}");
    let mut app = popup();
    let id = app.0.popup_mgr.add(rd_a_message("reply", text));
    let mut context = static_context();
    let mut target = settle(&mut app, &mut context);
    let compact_height = app.0.popup_size.1;
    let compact_rows = app.0.message_rows.clone();
    let compact_history = app.0.history_viewports.clone();
    hover_message_row(&mut app, &mut context, &mut target, id, 0);
    click_label(&mut app, &mut context, &mut target, "↶");
    settle(&mut app, &mut context);
    rd_a_assert_composer(&app, &context, id, true);
    rd_a_assert_reading(&app, id, false);
    assert!(
        !rd_a_has_value(&context, &full),
        "reply must not implicitly expand reading"
    );
    assert!(
        app.0.popup_size.1 > compact_height,
        "RD-B2 footer grows below unchanged compact history"
    );
    assert_eq!(app.0.message_rows, compact_rows);
    assert_eq!(app.0.history_viewports, compact_history);
}

#[test]
fn rd_a_reaction_and_picker_do_not_open_either_layer() {
    let text = "one\ntwo\nthree\nfour\nfive\nsix";
    let full = format!("Alice: {text}");
    let mut app = popup();
    let id = app.0.popup_mgr.add(rd_a_message("reaction", text));
    let mut context = static_context();
    let mut target = settle(&mut app, &mut context);
    hover_message_row(&mut app, &mut context, &mut target, id, 0);
    click_label(&mut app, &mut context, &mut target, "☺");
    // Rendering eight frames is not synchronization with Manager's reaction
    // worker. Preserve the production Sending spinner; wait for its real result
    // before asserting that retry/dwell controls are available again.
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        settle(&mut app, &mut context);
        let card = app.0.popup_mgr.snapshot().into_iter().find(|c| c.id == id).unwrap();
        if card.react_status != CardStatus::Sending { break; }
        assert!(Instant::now() < deadline, "reaction worker did not finish: {:?}", card.react_status);
        std::thread::sleep(Duration::from_millis(1));
    }
    // The worker can finish after settle's last frame but before snapshot().
    // A completed Manager status does not mean the accessibility tree has left
    // its Sending frame. Render after observing completion before finding ☺.
    target = settle(&mut app, &mut context);
    rd_a_assert_composer(&app, &context, id, false);
    rd_a_assert_reading(&app, id, false);
    assert!(!rd_a_has_value(&context, &full));
    assert!(
        app.0.action_overlay_rects.contains_key(&(id, 0)),
        "completed reaction must restore rendered retry controls"
    );
    dwell_open_picker(&mut app, &mut context, &mut target, id, 0);
    assert!(app.0.picker_overlay_rects.contains_key(&(id, 0)));
    rd_a_assert_composer(&app, &context, id, false);
    rd_a_assert_reading(&app, id, false);
    assert!(!rd_a_has_value(&context, &full));
}

#[test]
fn rd_a_long_read_is_fulltext_bounded_and_actually_scrollable() {
    let text = (0..120)
        .map(|index| format!("line {index:03}"))
        .collect::<Vec<_>>()
        .join("\n");
    let full = format!("Alice: {text}");
    let mut app = popup();
    let id = app.0.popup_mgr.add(rd_a_message("scroll", &text));
    let mut context = static_context();
    let mut target = settle(&mut app, &mut context);
    rd_a_click_body(&mut app, &mut context, &mut target, id, 0);
    target = settle(&mut app, &mut context);
    rd_a_assert_composer(&app, &context, id, false);
    assert!(
        rd_a_has_value(&context, &full),
        "the read label must contain the tail, not a preview"
    );
    let (x, y, width, height) = app.0.history_viewports[&id];
    assert!(
        height > 0.0 && height <= 360.0,
        "long reading requires a bounded in-card viewport, got {height}"
    );
    assert!(
        app.0.popup_size.1 < 600.0,
        "one long message must not grow the toast indefinitely"
    );
    let body_top = |context: &Context| {
        context
            .accessibility()
            .nodes
            .iter()
            .find(|(_, node)| node.value() == Some(full.as_str()))
            .expect("full read label missing")
            .1
            .bounds()
            .unwrap()
            .y0
    };
    context.input.pointer = Some((x + width / 2.0, y + height / 2.0));
    context.input.scroll_began = true;
    context.input.scroll = -100_000.0;
    for _ in 0..4 {
        context.frame(&mut target, &mut app);
    }
    let top = body_top(&context);
    context.input.scroll_began = true;
    context.input.scroll = 100_000.0;
    for _ in 0..4 {
        context.frame(&mut target, &mut app);
    }
    let bottom = body_top(&context);
    assert!(
        (bottom - top).abs() > 100.0,
        "wheel input must move full text inside the card: top={top}, bottom={bottom}"
    );
    assert_eq!(app.0.popup_mgr.snapshot()[0].message.text, text);
    rd_a_assert_composer(&app, &context, id, false);
    rd_a_assert_reading(&app, id, true);
}

#[test]
fn rd_a_escape_and_outside_dismiss_composer_before_reading() {
    for outside in [false, true] {
        let text = "one\ntwo\nthree\nfour\nfive\nsix";
        let full = format!("Alice: {text}");
        let mut app = popup();
        let id = app.0.popup_mgr.add(rd_a_message("layers", text));
        let mut context = static_context();
        let mut target = settle(&mut app, &mut context);
        rd_a_click_body(&mut app, &mut context, &mut target, id, 0);
        target = settle(&mut app, &mut context);
        assert!(rd_a_has_value(&context, &full));
        hover_message_row(&mut app, &mut context, &mut target, id, 0);
        click_label(&mut app, &mut context, &mut target, "↶");
        target = settle(&mut app, &mut context);
        rd_a_assert_composer(&app, &context, id, true);
        rd_a_assert_reading(&app, id, true);
        let read_rows = app.0.message_rows.clone();
        let read_history = app.0.history_viewports.clone();
        for layer in 0..2 {
            if outside {
                // The transparent margin is outside both the card and composer.
                rd_a_click_at(&mut app, &mut context, &mut target, (1.0, 1.0));
            } else {
                context.input.keys.push(cpui::Key::Escape);
                context.frame(&mut target, &mut app);
            }
            target = settle(&mut app, &mut context);
            rd_a_assert_composer(&app, &context, id, false);
            rd_a_assert_reading(&app, id, layer == 0);
            assert_eq!(
                rd_a_has_value(&context, &full),
                layer == 0,
                "outside={outside}: first dismissal closes only composer, second folds reading"
            );
            assert_eq!(
                app.0.toasts.items.len(),
                1,
                "dismissal must not remove the toast"
            );
            if layer == 0 {
                assert_eq!(app.0.message_rows, read_rows,
                    "closing footer must not collapse the read layer");
                assert_eq!(app.0.history_viewports, read_history);
            }
        }
    }
}

#[test]
fn rd_a_locked_message_remains_readable_and_unknown_remains_replyable() {
    for permission in [Some(false), None, Some(true)] {
        let text = "one\ntwo\nthree\nfour\nfive\nsix";
        let full = format!("Alice: {text}");
        let mut app = popup();
        let mut msg = rd_a_message("permission", text);
        msg.interaction = Some(advisory(permission));
        let id = app.0.popup_mgr.add(msg);
        let mut context = static_context();
        let mut target = settle(&mut app, &mut context);
        rd_a_click_body(&mut app, &mut context, &mut target, id, 0);
        target = settle(&mut app, &mut context);
        assert!(
            rd_a_has_value(&context, &full),
            "reading must ignore can_reply={permission:?}"
        );
        rd_a_assert_composer(&app, &context, id, false);
        rd_a_assert_reading(&app, id, true);
        hover_message_row(&mut app, &mut context, &mut target, id, 0);
        let allowed = permission != Some(false);
        for label in ["☺", "↶"] {
            assert_eq!(
                rd_a_has_value(&context, label),
                allowed,
                "{label}: {permission:?}"
            );
        }
        if allowed {
            click_label(&mut app, &mut context, &mut target, "↶");
            settle(&mut app, &mut context);
            rd_a_assert_composer(&app, &context, id, true);
            rd_a_assert_reading(&app, id, true);
        } else {
            assert!(!app.0.composer_overlay_rects.contains_key(&id));
            assert!(!app.0.reaction_pickers.contains_key(&id));
        }
    }
}

#[test]
fn rd_a_reading_state_does_not_leak_to_another_card() {
    let first = "first one\nfirst two\nfirst three\nfirst four\nfirst five";
    let second = "second one\nsecond two\nsecond three\nsecond four\nsecond five";
    let mut app = popup();
    let first_id = app.0.popup_mgr.add(rd_a_message("first-card", first));
    let second_id = app.0.popup_mgr.add(rd_a_message("second-card", second));
    assert_ne!(first_id, second_id);
    let mut context = static_context();
    let mut target = settle(&mut app, &mut context);
    rd_a_click_body(&mut app, &mut context, &mut target, first_id, 0);
    settle(&mut app, &mut context);
    assert!(rd_a_has_value(&context, &format!("Alice: {first}")));
    assert!(!rd_a_has_value(&context, &format!("Alice: {second}")));
    rd_a_assert_reading(&app, first_id, true);
    rd_a_assert_reading(&app, second_id, false);
    let first_toast = app
        .0
        .toasts
        .items
        .iter()
        .find(|toast| toast.card.id == first_id)
        .unwrap();
    assert_eq!(first_toast.read_messages.len(), 1);
    assert_eq!(first_toast.read_messages[0].text, first);
    rd_a_assert_composer(&app, &context, first_id, false);
    rd_a_assert_composer(&app, &context, second_id, false);
    assert!(!rd_a_has_value(&context, ">"));
}
