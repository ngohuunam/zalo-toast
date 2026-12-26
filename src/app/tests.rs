use super::*;
use cpui::{Context, Offscreen};
use zrust_notify_cpui::cards::REACTION_ICONS;

#[test]
fn pinfilter_preferences_persist_without_saving_edited_credentials() {
    let dir = std::env::temp_dir().join(format!("pinfilter-preferences-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(".env");
    let mut saved = Settings::default();
    saved.token = "synthetic-saved".into();
    settings::save(&path, &saved).unwrap();
    let mut app = popup().0;
    app.env_path = Some(path.clone());
    app.token = "synthetic-not-saved".into();
    let id = app.popup_mgr.add(Message::display_only("a", "r", "R", "A", "hello", "", true, 1));
    app.popup_mgr.set_pinned(id, true);
    app.popup_mgr.set_filter(zrust_notify_cpui::cards::ToastFilter {
        enabled: true, keyword: "hello".into(), ..Default::default()
    });
    app.save_toast_preferences();
    let loaded = settings::load(&path).unwrap().unwrap();
    assert_eq!(loaded.token, "synthetic-saved");
    assert_eq!(loaded.pinned_conversations, app.popup_mgr.pinned_conversations());
    assert!(loaded.toast_filter == app.popup_mgr.filter());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn pinfilter_pinned_toast_stays_bright_sorted_and_unpin_resumes_deadline() {
    let mgr = Manager::new(None);
    let regular = mgr.add(Message::display_only("a", "normal", "Normal", "A", "hello", "", true, 1));
    let pin = mgr.add(Message::display_only("a", "pin", "Pinned", "A", "hello", "", true, 1));
    let now = Instant::now();
    let mut stack = ToastStack::default();
    stack.sync(&mgr.snapshot(), now, false);
    mgr.set_pinned(pin, true);
    stack.sync(&mgr.snapshot(), now, false);
    assert_eq!(stack.items[0].card.id, pin);
    let later = now + Duration::from_secs(60);
    for toast in &mut stack.items { toast.interact(false, false, later); toast.visuals(later, false); }
    assert!(!stack.items[0].dimmed(later));
    assert_eq!(stack.width_dim(), 0.0);
    assert!(stack.items.iter().find(|t| t.card.id == regular).unwrap().dimmed(later));
    mgr.set_pinned(pin, false);
    stack.sync(&mgr.snapshot(), later, false);
    let unpinned = stack.items.iter().find(|t| t.card.id == pin).unwrap();
    assert!(!unpinned.dimmed(later));
    assert!(unpinned.dimmed(later + Duration::from_secs(8)));
}

#[test]
fn pinfilter_history_rows_render_only_matches_and_restore_under_cap() {
    let mut app = popup();
    let id = app.0.popup_mgr.add(Message::display_only("a", "room", "Room", "A", "needle visible", "", true, 1));
    app.0.popup_mgr.add(Message::display_only("a", "room", "Room", "A", "secret filtered", "", true, 2));
    app.0.popup_mgr.set_filter(zrust_notify_cpui::cards::ToastFilter {
        enabled: true, keyword: "needle".into(), ..Default::default()
    });
    let mut context = static_context();
    let mut target = cpui::Offscreen::new_transparent(380.0, 400.0, 1.0).unwrap();
    for _ in 0..4 { context.frame(&mut target, &mut app); }
    assert_eq!(app.0.popup_mgr.filtered_count(), 1);
    assert!(app.0.message_rows.contains_key(&(id, 0)));
    assert!(!app.0.message_rows.contains_key(&(id, 1)));
    let tree = context.accessibility();
    assert!(tree.nodes.iter().any(|(_, n)| n.value().is_some_and(|v| v.contains("needle visible"))));
    assert!(!tree.nodes.iter().any(|(_, n)| n.value().is_some_and(|v| v.contains("secret filtered"))));
    for i in 0..7 {
        app.0.popup_mgr.add(Message::display_only("a", &format!("hidden-{i}"), "Hidden", "A", "hidden", "", true, 3));
    }
    app.0.popup_mgr.set_filter(Default::default());
    for _ in 0..4 { context.frame(&mut target, &mut app); }
    assert_eq!(app.0.popup_mgr.snapshot().len(), 5);
    assert_eq!(app.0.toasts.items.len(), 5);
    assert_eq!(app.0.popup_mgr.overflow(), 3);
    assert_eq!(app.0.popup_mgr.filtered_count(), 0);
}

fn hover_message_row(
    app: &mut Popup,
    context: &mut Context,
    target: &mut Offscreen,
    card_id: u64,
    index: usize,
) {
    let &(x, y, w, h) = app
        .0
        .message_rows
        .get(&(card_id, index))
        .expect("missing row geometry");
    assert!(w > 0.0 && h > 0.0);
    context.input.pointer = Some((x + 2.0, y + h / 2.0));
    // Hover visibility uses retained geometry and may need a repaint.
    for _ in 0..3 {
        context.frame(target, app);
    }
}

fn hover_label(app: &mut Popup, context: &mut Context, target: &mut Offscreen, label: &str) {
    let tree = context.accessibility();
    let bounds = tree
        .nodes
        .iter()
        .find(|(_, n)| n.label() == Some(label) || n.value() == Some(label))
        .unwrap_or_else(|| panic!(
            "missing {label}; hover={:?}; rows={:?}; history={:?}; actions={:?}; reaction_status={:?}",
            app.0.hover_row, app.0.message_rows, app.0.history_viewports,
            app.0.action_overlay_rects, app.0.popup_mgr.snapshot().iter()
                .map(|c| (c.id, c.react_status)).collect::<Vec<_>>()
        ))
        .1
        .bounds()
        .unwrap();
    context.input.pointer = Some((
        ((bounds.x0 + bounds.x1) / 2.0) as f32,
        ((bounds.y0 + bounds.y1) / 2.0) as f32,
    ));
    for _ in 0..3 {
        context.frame(target, app);
    }
}

// Compare the actual retained text bounds and row geometry through all
// four hover states, at both popup widths and in expanded/compact mode.
#[test]
fn hc_d_retained_row_keeps_live_anchor_but_real_scroll_occlusion_wins() {
    let body = (0.0, 40.0, 320.0, 40.0);
    let row = (10.0, 49.0, 300.0, 22.0);
    let retained = retained_row_rect((0.0, 0.0, 0.0, 0.0), Some(row));
    assert_eq!(retained, row);
    assert!(first_line_visible(retained, body));
    assert!(action_overlay_rect(retained, -9.0, 82.0, 40.0, body).is_some());
    let scrolled = (10.0, 39.0, 300.0, 22.0);
    assert_eq!(retained_row_rect(scrolled, Some(row)), scrolled);
    assert!(!first_line_visible(scrolled, body));
    assert!(picker_overlay_rect(scrolled, -9.0, 82.0, body, (320.0, 200.0)).is_none());
}

#[test]
fn compact_layout_budget_includes_action_edges() {
    assert_eq!(CONTROL_REST_SIZE, 30.0);
    assert_eq!(CONTROL_HOVER_SIZE, 40.0);
    assert_eq!(MESSAGE_LINE_HEIGHT, 22.0);
    assert_eq!(HISTORY_ROW_MIN_HEIGHT, 22.0);
    assert_eq!(HISTORY_ROW_GAP, 4.0);
    assert_eq!(HISTORY_ACTION_EDGE, 9.0);
    assert_eq!(COMPACT_HISTORY_HEIGHT, 144.0);
}

#[test]
fn compact_layout_hover_owns_only_its_protruding_action_lane() {
    let row = (10.0, 20.0, 300.0, 22.0);
    for y in [11.0, 19.0, 42.0, 50.9] {
        assert!(message_row_hovered(row, Some((300.0, y)), true));
        assert!(!message_row_hovered(row, Some((300.0, y)), false));
        assert!(!message_row_hovered(row, Some((20.0, y)), true));
    }
    for y in [10.9, 51.0, 80.0] {
        assert!(!message_row_hovered(row, Some((300.0, y)), true));
    }
    assert!(message_row_hovered(row, Some((20.0, 20.0)), false));
    assert!(!message_row_hovered(row, None, true));
    assert!(!message_row_hovered(row, Some((310.0, 30.0)), true));
}

#[test]
fn compact_layout_adjacent_action_envelopes_have_one_nearest_owner() {
    let upper = (0.0, 9.0, 300.0, 22.0);
    let lower = (0.0, 35.0, 300.0, 22.0);
    let rows = [(0, upper, true, false), (1, lower, true, false)];
    // Targets genuinely overlap. Row interiors beat a neighbour's protrusion;
    // the gap uses the nearest first-line centre, not declaration order.
    for (y, expected) in [(0.0, 0), (26.0, 0), (31.0, 0), (32.9, 0), (33.1, 1), (35.0, 1), (39.9, 1), (65.9, 1)] {
        assert_eq!(message_hover_owner(&rows, Some((290.0, y)), None), Some(expected));
        let reverse = [rows[1], rows[0]];
        assert_eq!(message_hover_owner(&reverse, Some((290.0, y)), None), Some(expected));
    }
    assert_eq!(message_hover_owner(&rows, Some((290.0, 33.0)), Some(0)), Some(0));
    assert_eq!(message_hover_owner(&rows, Some((290.0, 33.0)), Some(1)), Some(1));
    assert_eq!(message_hover_owner(&rows, Some((290.0, 66.0)), None), None);
    assert_eq!(message_hover_owner(&rows, None, Some(0)), None);
}

#[test]
fn compact_layout_current_overlay_cannot_steal_adjacent_row_or_locked_actions() {
    let upper = (0, (0.0, 9.0, 300.0, 22.0), true, true);
    let lower = (1, (0.0, 35.0, 300.0, 22.0), false, false);
    let rows = [upper, lower];
    assert_eq!(message_hover_owner(&rows, Some((290.0, 36.0)), Some(0)), Some(1));
    assert_eq!(message_hover_owner(&[lower], Some((290.0, 58.0)), Some(1)), None);
    let wrapped = (0.0, 20.0, 300.0, 66.0);
    assert!(message_row_hovered(wrapped, Some((290.0, 85.9)), true));
    assert!(!message_row_hovered(wrapped, Some((290.0, 86.0)), true));
}

#[test]
fn compact_layout_overlay_position_clamps_to_history_viewport() {
    let viewport = (20.0, 100.0, 220.0, 120.0);
    assert_eq!(clamp_overlay_position(10.0, 90.0, 82.0, 40.0, viewport), (20.0, 100.0));
    assert_eq!(clamp_overlay_position(200.0, 190.0, 82.0, 40.0, viewport), (158.0, 180.0));
    assert_eq!(clamp_overlay_position(15.0, 95.0, 300.0, 160.0, viewport), (20.0, 100.0));
}

#[test]
fn compact_layout_click_fallback_excludes_buttons_not_overlay_blank_space() {
    let buttons = [(108.0, 100.0, 30.0, 30.0), (150.0, 100.0, 30.0, 30.0)];
    assert!(hit_rects_contains(&buttons, (120.0, 110.0)));
    assert!(!hit_rects_contains(&buttons, (140.0, 110.0)));
    assert!(!hit_rects_contains(&buttons, (100.0, 110.0)));
}

#[test]
fn compact_layout_picker_flips_above_at_history_viewport_bottom() {
    let card = (0.0, 92.0, 260.0, 136.0);
    let viewport = (300.0, 300.0);
    assert_eq!(picker_overlay_rect((20.0, 125.0, 220.0, 30.0), -5.0, 82.0, card, viewport), Some((52.0, 164.0, 200.0, 30.0)));
    assert_eq!(picker_overlay_rect((20.0, 185.0, 220.0, 30.0), -5.0, 82.0, card, viewport), Some((52.0, 146.0, 200.0, 30.0)));
}

#[test]
fn compact_layout_picker_theme_removes_native_padding_without_changing_outer_theme() {
    let outer = cpui::Theme::dark();
    let before_spacing = outer.spacing;
    let picker = picker_button_theme(outer.clone());
    assert_eq!(picker.spacing, 0.0);
    assert_eq!(picker.control_height, PICKER_HEIGHT);
    assert_eq!(picker.font_size, 17.0);
    assert_eq!(outer.spacing, before_spacing);
    // Medium's horizontal padding is spacing * 1.75. With this theme the
    // native button's center() has the full cell on BOTH axes, for all six.
    for _ in 0..PICKER_CELL_COUNT {
        assert_eq!(picker_cell_width(PICKER_WIDTH) - 2.0 * picker.spacing * 1.75, 30.0);
        assert_eq!(picker.control_height, 30.0);
    }
}

#[test]
fn compact_layout_picker_equal_cells_fill_normal_and_narrow_widths() {
    for width in [200.0, 174.0] {
        let cell = picker_cell_width(width);
        assert!(cell >= 24.0);
        let mut previous_right = 0.0;
        for index in 0..PICKER_CELL_COUNT {
            let x = index as f32 * (cell + PICKER_GAP);
            assert!((x - previous_right - if index == 0 { 0.0 } else { PICKER_GAP }).abs() < 0.001);
            previous_right = x + cell;
        }
        assert!((previous_right - width).abs() < 0.001);
    }
    assert_eq!(picker_cell_width(200.0), 30.0);
    assert_eq!(PICKER_HEIGHT, 30.0);
}

#[test]
fn compact_layout_picker_clamps_both_card_edges_and_viewport_intersection() {
    for card in [(8.0, 8.0, 380.0, 240.0), (-20.0, -10.0, 380.0, 270.0), (8.0, 8.0, 190.0, 240.0)] {
        for row_x in [-50.0, 20.0, 300.0] {
            let (x, y, w, h) = picker_overlay_rect((row_x, 80.0, 356.0, 30.0), -5.0, 82.0, card, (350.0, 220.0)).unwrap();
            assert!(x >= card.0.max(0.0) + 8.0);
            assert!(x + w <= (card.0 + card.2).min(350.0) - 8.0 + 0.001);
            assert!(y >= card.1.max(0.0) + 8.0);
            assert!(y + h <= (card.1 + card.3).min(220.0) - 8.0);
        }
    }
}

#[test]
fn compact_layout_picker_full_multiline_row_never_overlaps_when_flipped() {
    let card = (0.0, 0.0, 380.0, 300.0);
    // The action is on line one; placing below it would cover the later lines.
    let row = (10.0, 100.0, 360.0, 150.0);
    let (_, y, _, h) = picker_overlay_rect(row, -9.0, 82.0, card, (380.0, 300.0)).unwrap();
    assert_eq!(y, 254.0);
    assert!(y >= row.1 + row.3 || y + h <= row.1);
    for row_y in 8..260 {
        let row = (10.0, row_y as f32, 360.0, 66.0);
        if let Some((_, y, _, h)) = picker_overlay_rect(row, -9.0, 82.0, card, (380.0, 300.0)) {
            assert!(y >= row.1 + row.3 || y + h <= row.1);
            assert!(y >= 8.0 && y + h <= 292.0);
        }
    }
}

#[test]
fn compact_layout_picker_short_body_overlaps_text_but_invalid_width_hides_explicitly() {
    // Law 19 replaces the old impossible-nonoverlap => None contract.
    assert_eq!(picker_overlay_rect((10.0, 8.0, 360.0, 84.0), -9.0, 82.0,
        (0.0, 0.0, 380.0, 100.0), (380.0, 100.0)), Some((172.0, 62.0, 200.0, 30.0)));
    assert_eq!(picker_overlay_rect((10.0, 60.0, 140.0, 22.0), -9.0, 82.0, (0.0, 0.0, 160.0, 240.0), (380.0, 300.0)), None);
    assert_eq!(picker_overlay_rect((0.0, 0.0, 0.0, 0.0), -9.0, 82.0, (0.0, 0.0, 380.0, 300.0), (380.0, 300.0)), None);
}

#[test]
fn hc_c_picker_body40_overlaps_only_visible_body_and_hides_occluded_anchor() {
    let body = (10.0, 60.0, 360.0, 40.0);
    let row = (10.0, 69.0, 360.0, 22.0);
    let (x, y, w, h) = picker_overlay_rect(row, -9.0, 82.0, body, (380.0, 300.0))
        .expect("law 19: a body40 picker must not be dropped");
    assert_eq!((y, h), (65.0, 30.0));
    assert!(x >= body.0 && x + w <= body.0 + body.2);
    assert!(y >= body.1 && y + h <= body.1 + body.3);
    assert!(y < row.1 + row.3 && y + h > row.1, "short body deliberately overlaps text");
    for row_y in [59.0, 50.0, 38.0] {
        assert_eq!(picker_overlay_rect((row.0, row_y, row.2, row.3), -9.0, 82.0,
            body, (380.0, 300.0)), None, "header-hidden anchor cannot use overlap fallback");
    }
    assert_eq!(picker_overlay_rect((10.0, 60.0, 360.0, 22.0), -9.0, 82.0,
        (10.0, 60.0, 360.0, 29.0), (380.0, 300.0)), None);
}

#[test]
fn compact_layout_overlay_preserves_one_line_geometry_across_hover_and_shrink() {
    let mut app = popup();
    let id = app.0.popup_mgr.add(message("one stable line"));
    let mut context = static_context();
    let mut target = Offscreen::new_transparent(380.0, 720.0, 1.0).unwrap();
    for _ in 0..8 { context.frame(&mut target, &mut app); }
    let bounds = |context: &Context| {
        context.accessibility().nodes.iter().filter_map(|(_, n)| {
            let value = n.value().or(n.label())?;
            (n.role() == cpui::accesskit::Role::Label && value.contains("one stable line"))
                .then(|| (value.to_owned(), n.bounds().unwrap()))
        }).collect::<Vec<_>>()
    };
    let normal_text = bounds(&context);
    let normal_row = app.0.message_rows[&(id, 0)];
    let normal_card = app.0.picker_card_rects[&id];
    let normal_history = app.0.history_viewports[&id];
    let normal_popup_size = app.0.popup_size;
    assert!((normal_history.3 - 40.0).abs() < 0.01, "one-line BODY must stay 40px");
    assert!(!normal_text.is_empty());

    hover_message_row(&mut app, &mut context, &mut target, id, 0);
    let hover_text = bounds(&context);
    let hover_row = app.0.message_rows[&(id, 0)];
    assert_eq!(normal_text, hover_text);
    assert_eq!(normal_row, hover_row);

    hover_label(&mut app, &mut context, &mut target, "☺");
    let button_text = bounds(&context);
    let button_row = app.0.message_rows[&(id, 0)];
    assert_eq!(normal_text, button_text);
    assert_eq!(normal_row, button_row);
    assert!(app.0.action_overlay_rects.contains_key(&(id, 0)));

    dwell_open_picker(&mut app, &mut context, &mut target, id, 0);
    let picker_text = bounds(&context);
    let picker_row = app.0.message_rows[&(id, 0)];
    assert_eq!(normal_text, picker_text);
    assert_eq!(normal_row, picker_row);
    assert!(app.0.picker_overlay_rects.contains_key(&(id, 0)));
    assert_eq!(app.0.picker_card_rects[&id], normal_card, "picker cannot grow the card");
    assert_eq!(app.0.history_viewports[&id], normal_history, "picker cannot grow BODY");
    assert_eq!(app.0.popup_size, normal_popup_size);
    let cells = &app.0.picker_overlay_rects[&(id, 0)];
    assert_eq!(cells.len(), PICKER_CELL_COUNT);
    let (cx, cy, cw, ch) = normal_card;
    let (hx, hy, hw, hh) = normal_history;
    let image = target.snapshot();
    let left = cx.max(hx).max(0.0);
    let top = cy.max(hy).max(0.0);
    let right = (cx + cw).min(hx + hw).min(image.width as f32);
    let bottom = (cy + ch).min(hy + hh).min(image.height as f32);
    assert!(top > cy, "header must be above the measured body");
    for &(x, y, w, h) in cells {
        assert!(w > 0.0 && h > 0.0);
        assert!(x >= left && y >= top && x + w <= right && y + h <= bottom,
            "short-card picker cell crosses body/header/window");
    }

    context.input.pointer = None;
    app.0.toasts.items[0].dim_at = Some(Instant::now() - Duration::from_secs(1));
    for _ in 0..8 { context.frame(&mut target, &mut app); }
    assert_eq!(normal_text, bounds(&context));
    assert_eq!(normal_row, app.0.message_rows[&(id, 0)]);
    assert!(app.0.toasts.items[0].dimmed(Instant::now()));
}

#[test]
fn hc_a_geometry_body_intersection_hides_occluded_anchors_and_contains_overlays() {
    let body = overlay_body_bounds((0.0, 10.0, 380.0, 300.0),
        (10.0, 60.0, 360.0, 220.0), (380.0, 300.0)).unwrap();
    assert_eq!(body, (10.0, 60.0, 360.0, 220.0));
    assert_eq!(overlay_body_bounds((0.0, 0.0, 380.0, 40.0), body, (380.0, 300.0)), None);
    for y in -40..300 {
        for height in [22.0, 88.0] {
            let row = (10.0, y as f32, 360.0, height);
            let visible = y >= 60 && y + 22 <= 280;
            assert_eq!(first_line_visible(row, body), visible);
            let action = action_overlay_rect(row, -9.0, 82.0, 40.0, body);
            assert_eq!(action.is_some(), visible);
            if let Some((x, ay, w, h)) = action {
                assert!(x >= body.0 && x + w <= body.0 + body.2);
                assert!(ay >= body.1 && ay + h <= body.1 + body.3);
                assert_eq!(ay, (row.1 - 9.0).clamp(60.0, 240.0));
            }
            // The production gate must suppress both paint paths, including
            // fade-out frames, once the first-line anchor is hidden.
            let picker = first_line_visible(row, body).then(||
                picker_overlay_rect(row, -9.0, 82.0, body, (380.0, 300.0))).flatten();
            if !visible { assert_eq!(picker, None); }
            if let Some((x, py, w, h)) = picker {
                assert!(x >= body.0 && x + w <= body.0 + body.2);
                assert!(py >= body.1 && py + h <= body.1 + body.3);
                assert!(py >= row.1 + row.3 || py + h <= row.1);
            }
        }
    }
    // A fully visible near-top row must still offer both overlay types.
    let row = (10.0, 69.0, 360.0, 22.0);
    assert_eq!(action_overlay_rect(row, -9.0, 82.0, 40.0, body), Some((288.0, 60.0, 82.0, 40.0)));
    assert!(picker_overlay_rect(row, -9.0, 82.0, body, (380.0, 300.0)).is_some());
}

#[test]
fn hc_g_huge_visible_fulltext_clamps_overlays_but_header_hidden_rows_stay_hidden() {
    // Exact HC-G Windows CI geometry: the first line is far above the header,
    // but the fulltext tail still occupies almost the entire visible BODY.
    let body = (16.0, 62.0, 348.0, 216.0);
    let row = (16.0, -1975.0, 348.0, 2244.0);
    assert!(!first_line_visible(row, body));
    let pointer = (body.0 + 2.0, body.1 + body.3 / 2.0);
    assert!(rect_contains(row, pointer) && rect_contains(body, pointer));
    let anchor = message_overlay_anchor(row, body)
        .expect("visible fulltext must provide the same BODY anchor used by production");
    assert_eq!(anchor, (16.0, 62.0, 348.0, 207.0));
    assert_eq!(message_hover_owner(&[(0, anchor, true, false)], Some(pointer), None), Some(0));
    let action = action_overlay_rect(anchor, -9.0, 82.0, 40.0, body)
        .expect("visible huge fulltext must retain actions despite its hidden first line");
    assert_eq!(action.1, body.1, "offscreen action anchor must clamp below header");
    let picker = picker_overlay_rect(anchor, -9.0, 82.0, body, (380.0, 720.0))
        .expect("visible huge fulltext must retain its BODY-only picker");
    for (x, y, w, h) in [action, picker] {
        assert!(w > 0.0 && h > 0.0);
        assert!(x >= body.0 && x + w <= body.0 + body.2);
        assert!(y >= body.1 && y + h <= body.1 + body.3,
            "huge-row overlay must never cross header or BODY bottom");
    }
    // Law 18 is not a blanket intersection test: a normal row whose first
    // line is partially hidden still suppresses both overlays. Even the huge
    // exception must not resurrect a row ending exactly at the BODY top.
    for hidden in [
        (16.0, 61.0, 348.0, 22.0),
        (16.0, 40.0, 348.0, 22.0),
        (16.0, body.1 - row.3, row.2, row.3),
    ] {
        assert!(message_overlay_anchor(hidden, body).is_none());
        assert!(action_overlay_rect(hidden, -9.0, 82.0, 40.0, body).is_none());
        assert!(picker_overlay_rect(hidden, -9.0, 82.0, body, (380.0, 720.0)).is_none());
    }
}

// HC-A exercises the actual nested history scroller and retained overlay hit
// rectangles, not just the placement helpers. Keep this filter Windows-only
// with the rest of app::tests; a Linux run cannot validate this regression.
#[test]
fn hc_a_scrolled_first_line_hides_overlays_and_visible_rows_stay_in_body_without_reflow() {
    let mut app = popup();
    let mut id = 0;
    for index in 0..40 {
        id = app.0.popup_mgr.add(Message::display_only(
            "acct", "room", "Chat", "Alice", &format!("hc-a row {index:02}"),
            &format!("hc-a-{index}"), true, 0,
        ));
    }
    app.0.toasts.sync(&app.0.popup_mgr.snapshot(), Instant::now(), false);
    app.0.toasts.items[0].expanded = true;
    let mut context = static_context();
    let mut target = settle(&mut app, &mut context);

    // Independently intersect measured surfaces: using the placement helper
    // here would let a faulty whole-card implementation validate itself.
    let body_bounds = |app: &Popup, target: &Offscreen| {
        let (cx, cy, cw, ch) = app.0.picker_card_rects[&id];
        let (hx, hy, hw, hh) = app.0.history_viewports[&id];
        let image = target.snapshot();
        let x = cx.max(hx).max(0.0);
        let y = cy.max(hy).max(0.0);
        let right = (cx + cw).min(hx + hw).min(image.width as f32);
        let bottom = (cy + ch).min(hy + hh).min(image.height as f32);
        assert!(right > x && bottom > y, "body must intersect card/history/window");
        assert!(y > cy, "fixture must have a header above history");
        (x, y, right - x, bottom - y)
    };
    let assert_contained = |rect: (f32, f32, f32, f32), body: (f32, f32, f32, f32)| {
        let (x, y, w, h) = rect;
        let (bx, by, bw, bh) = body;
        assert!(w > 0.0 && h > 0.0);
        assert!(x >= bx && y >= by && x + w <= bx + bw && y + h <= by + bh,
            "overlay crosses body/header/window: overlay={rect:?}, body={body:?}");
    };
    let text_bounds = |context: &Context| {
        context.accessibility().nodes.iter().filter_map(|(_, node)| {
            let value = node.value().or(node.label())?;
            (node.role() == cpui::accesskit::Role::Label && value.contains("hc-a row"))
                .then(|| (value.to_owned(), node.bounds().unwrap()))
        }).collect::<Vec<_>>()
    };

    let (hx, hy, hw, hh) = app.0.history_viewports[&id];
    context.input.pointer = Some((hx + hw / 2.0, hy + hh - 2.0));
    context.input.scroll_began = true;
    context.input.scroll = -100_000.0;
    for _ in 0..3 { context.frame(&mut target, &mut app); }
    context.input.pointer = None;
    for _ in 0..3 { context.frame(&mut target, &mut app); }
    let first = app.0.message_rows[&(id, 0)];
    let body = body_bounds(&app, &target);
    assert!(first.1 >= body.1 && first.1 + MESSAGE_LINE_HEIGHT <= body.1 + body.3);
    hover_message_row(&mut app, &mut context, &mut target, id, 0);
    dwell_open_picker(&mut app, &mut context, &mut target, id, 0);
    assert!(app.0.action_overlay_rects.contains_key(&(id, 0)));
    assert_eq!(app.0.picker_overlay_rects[&(id, 0)].len(), PICKER_CELL_COUNT,
        "picker must really be open before its anchor scrolls behind header");

    // Small real wheel deltas avoid assuming CPUI's wheel scale or padding.
    // Stop only at an explicitly asserted PARTIALLY hidden first-line anchor.
    let mut partially_hidden = false;
    for _ in 0..40 {
        let (hx, hy, hw, hh) = app.0.history_viewports[&id];
        context.input.pointer = Some((hx + 2.0, hy + hh - 2.0));
        context.input.scroll_began = true;
        context.input.scroll = 1.0;
        context.frame(&mut target, &mut app);
        context.input.pointer = None;
        for _ in 0..3 { context.frame(&mut target, &mut app); }
        let row = app.0.message_rows[&(id, 0)];
        let body = body_bounds(&app, &target);
        if row.1 < body.1 {
            assert!(row.1 + row.3.min(MESSAGE_LINE_HEIGHT) > body.1,
                "fixture skipped partial first-line occlusion: row={row:?}, body={body:?}");
            partially_hidden = true;
            break;
        }
    }
    assert!(partially_hidden, "wheel must scroll row zero partly behind header");
    let hidden_rows = app.0.message_rows.clone();
    let hidden_text = text_bounds(&context);
    assert!(!hidden_text.is_empty());
    // Hover the still-visible lower half: row hit testing alone must not
    // resurrect actions for the now-hidden first-line anchor.
    hover_message_row(&mut app, &mut context, &mut target, id, 0);
    assert!(!app.0.action_overlay_rects.contains_key(&(id, 0)),
        "partially hidden anchor must retire action hit rectangles");
    assert!(!app.0.picker_overlay_rects.contains_key(&(id, 0)),
        "already-open picker must disappear with its hidden anchor");
    for label in ["☺", "↶", "❤️", "👍", "😆", "😮", "😢", "😡"] {
        assert!(!context.accessibility().nodes.iter().any(|(_, n)| n.label() == Some(label)),
            "hidden anchor still paints accessible overlay {label}");
    }
    assert_eq!(hidden_rows, app.0.message_rows);
    assert_eq!(hidden_text, text_bounds(&context));

    // Row one is near the top body edge; row three has room to retain the
    // exact desired first-line anchor. Both must keep full 40px grown buttons.
    for index in [1, 3] {
        context.input.pointer = None;
        for _ in 0..3 { context.frame(&mut target, &mut app); }
        let rows = app.0.message_rows.clone();
        let text = text_bounds(&context);
        let viewport = app.0.history_viewports[&id];
        let popup_size = app.0.popup_size;
        let row = app.0.message_rows[&(id, index)];
        let body = body_bounds(&app, &target);
        assert!(row.1 >= body.1 && row.1 + MESSAGE_LINE_HEIGHT <= body.1 + body.3);
        hover_message_row(&mut app, &mut context, &mut target, id, index);
        hover_label(&mut app, &mut context, &mut target, "☺");
        let actions = app.0.action_overlay_rects.get(&(id, index)).unwrap_or_else(|| panic!(
            "visible row needs actions; index={index}; row={row:?}; body={body:?}; pointer={:?}; owner={:?}; all_actions={:?}; labels={:?}",
            context.input.pointer, app.0.hover_row, app.0.action_overlay_rects,
            context.accessibility().nodes.iter().filter_map(|(_, n)| n.label().map(str::to_owned)).collect::<Vec<_>>()
        ));
        assert_eq!(actions.len(), 2);
        for &rect in actions { assert_contained(rect, body); }
        let react = actions[0];
        assert_eq!(react.2, CONTROL_HOVER_SIZE);
        assert_eq!(react.3, CONTROL_HOVER_SIZE);
        let desired_y = row.1 + MESSAGE_LINE_HEIGHT / 2.0 - CONTROL_HOVER_SIZE / 2.0;
        let expected_y = desired_y.max(body.1).min(body.1 + body.3 - CONTROL_HOVER_SIZE);
        assert!((react.1 - expected_y).abs() < 0.01,
            "grown action must clamp only when needed, preserving first-line anchor");
        assert_eq!(rows, app.0.message_rows);
        assert_eq!(text, text_bounds(&context));
        dwell_open_picker(&mut app, &mut context, &mut target, id, index);
        let cells = app.0.picker_overlay_rects.get(&(id, index)).expect("visible row needs picker");
        assert_eq!(cells.len(), PICKER_CELL_COUNT);
        for &rect in cells {
            assert_contained(rect, body);
            assert!(rect.1 >= row.1 + row.3 || rect.1 + rect.3 <= row.1,
                "picker must not cover its anchor text");
        }
        assert_eq!(rows, app.0.message_rows, "picker must not reflow rows");
        assert_eq!(text, text_bounds(&context), "picker must not reflow text");
        assert_eq!(viewport, app.0.history_viewports[&id]);
        assert_eq!(popup_size, app.0.popup_size);
        save_render(&target, &format!("hc-a-body-overlay-row-{index}.bmp"));
        // react-b: leaving the merged hover zone closes the picker only after
        // PICKER_CLOSE_GRACE (300 ms) even when moving into another row, so
        // expire that timer deterministically before the next row's checks.
        context.input.pointer = None;
        for _ in 0..2 { context.frame(&mut target, &mut app); }
        for left in app.0.picker_left_at.values_mut() {
            *left = Instant::now() - PICKER_CLOSE_GRACE - Duration::from_millis(1);
        }
        context.frame(&mut target, &mut app);
        assert!(!app.0.reaction_pickers.contains_key(&id),
            "picker must close after leaving the merged zone past grace");
    }
}

// A 40px action clamped down from the top anchor overlaps its next row.
// Retained action pixels must keep their owner, not transfer to that text.
#[test]
fn hc_b_clamped_action_hit_keeps_owner_over_underlying_row() {
    let rows = [
        (0, (10.0, 69.0, 360.0, 22.0), true, true),
        (1, (10.0, 95.0, 360.0, 22.0), true, false),
    ];
    assert_eq!(message_hover_owner(&rows, Some((330.0, 96.0)), Some(0)), Some(0));
    let forbidden = [(0, rows[0].1, false, true), rows[1]];
    assert_eq!(message_hover_owner(&forbidden, Some((330.0, 96.0)), Some(0)), Some(1));
    let no_hit = [(0, rows[0].1, true, false), rows[1]];
    assert_eq!(message_hover_owner(&no_hit, Some((330.0, 96.0)), Some(0)), Some(1));
}

#[test]
fn hc_c_retained_action_ownership_respects_locked_text_in_either_order() {
    let upper = (0, (10.0, 69.0, 360.0, 22.0), true, true);
    let pointer = Some((330.0, 96.0));
    for allowed in [false, true] {
        let lower = (1, (10.0, 95.0, 360.0, 22.0), allowed, false);
        let expected = Some(if allowed { 0 } else { 1 });
        for rows in [[upper, lower], [lower, upper]] {
            for current in [None, Some(0), Some(1)] {
                assert_eq!(message_hover_owner(&rows, pointer, current), expected,
                    "locked text beats adjacent controls; allowed text preserves retained hit");
            }
        }
    }
}

#[test]
fn compact_layout_five_short_rows_use_144px_and_keep_edge_hover() {
    let mut app = popup();
    let mut id = 0;
    for index in 0..5 {
        id = app.0.popup_mgr.add(Message::display_only(
            "acct", "room", "Chat", "Alice", "short", &format!("row-{index}"), true, 0,
        ));
    }
    let mut context = static_context();
    let mut target = settle(&mut app, &mut context);
    assert!((app.0.toasts.items[0].compact_history_height - 144.0).abs() < 1.0);
    let rows = (0..5).map(|i| app.0.message_rows[&(id, i)]).collect::<Vec<_>>();
    for row in &rows { assert!((row.3 - 22.0).abs() < 1.0); }
    for pair in rows.windows(2) {
        assert!((pair[1].1 - pair[0].1 - pair[0].3 - 4.0).abs() < 1.0);
    }
    for index in [0, 4] {
        hover_message_row(&mut app, &mut context, &mut target, id, index);
        hover_label(&mut app, &mut context, &mut target, "☺");
        let (x, y, w, h) = app.0.message_rows[&(id, index)];
        context.input.pointer = Some((x + w - 20.0, if index == 0 { y - 4.0 } else { y + h + 4.0 }));
        for _ in 0..3 { context.frame(&mut target, &mut app); }
        assert_eq!(app.0.frame_hover_row, Some((id, index)));
        assert!(context.accessibility().nodes.iter().any(|(_, n)| n.label() == Some("☺")));
    }
}

#[test]
fn compact_layout_overlapping_controls_follow_nearest_row_without_reflow() {
    let mut app = popup();
    let mut id = 0;
    for index in 0..2 {
        id = app.0.popup_mgr.add(Message::display_only(
            "acct", "room", "Chat", "Alice", "short", &format!("owner-{index}"), true, 0,
        ));
    }
    let mut context = static_context();
    let mut target = settle(&mut app, &mut context);
    let rows = [app.0.message_rows[&(id, 0)], app.0.message_rows[&(id, 1)]];
    for index in [0, 1, 0, 1] {
        hover_message_row(&mut app, &mut context, &mut target, id, index);
        hover_label(&mut app, &mut context, &mut target, "☺");
        assert_eq!(app.0.frame_hover_row, Some((id, index)));
        assert!(app.0.action_overlay_rects.contains_key(&(id, index)));
        assert!(!app.0.action_overlay_rects.contains_key(&(id, 1 - index)));
        assert!(!app.0.control_hover.get(&(id, 1 - index, 0)).copied().unwrap_or(false));
        assert_eq!(rows, [app.0.message_rows[&(id, 0)], app.0.message_rows[&(id, 1)]]);
    }
}

#[test]
fn hover_layout_keeps_text_geometry_and_first_line_anchor() {
    for width in [190.0, 380.0] {
        for expanded in [false, true] {
            let mut app = popup();
            let id = app.0.popup_mgr.add(message("First line\nsecond line\nthird line\nfourth line"));
            app.0.toasts.sync(&app.0.popup_mgr.snapshot(), Instant::now(), false);
            app.0.toasts.items[0].expanded = expanded;
            let mut context = static_context();
            let mut target = Offscreen::new_transparent(width, 1600.0, 1.0).unwrap();
            for _ in 0..8 { context.frame(&mut target, &mut app); }
            let text_bounds = |context: &Context| {
                let tree = context.accessibility();
                tree.nodes.iter().filter_map(|(_, n)| {
                    let value = n.value().or(n.label())?;
                    if n.role() == cpui::accesskit::Role::Label && value.contains("First") {
                        Some((value.to_owned(), n.bounds().unwrap()))
                    } else { None }
                }).collect::<Vec<_>>()
            };
            let before = text_bounds(&context);
            assert!(!before.is_empty(), "message text must be observed");
            let row = app.0.message_rows[&(id, 0)];
            hover_message_row(&mut app, &mut context, &mut target, id, 0);
            assert_eq!(before, text_bounds(&context));
            assert_eq!(row, app.0.message_rows[&(id, 0)]);
            let button_bounds = |context: &Context| {
                context.accessibility().nodes.iter()
                    .find(|(_, n)| n.label() == Some("☺"))
                    .and_then(|(_, n)| n.bounds()).unwrap()
            };
            let rest = button_bounds(&context);
            assert_eq!(rest.y1 - rest.y0, 30.0);
            let text = before[0].1;
            // The explicit 22px text pitch also fixes the first-line anchor;
            // native regular/bold metrics must not change row/control pitch.
            let line = MESSAGE_LINE_HEIGHT;
            assert!(((rest.y0 + rest.y1) / 2.0 - (text.y0 + line as f64 / 2.0)).abs() < 1.0);
            hover_label(&mut app, &mut context, &mut target, "☺");
            assert_eq!(before, text_bounds(&context));
            assert_eq!(row, app.0.message_rows[&(id, 0)]);
            let grown = button_bounds(&context);
            assert_eq!(grown.y1 - grown.y0, 40.0);
            assert_eq!(rest.y0 + rest.y1, grown.y0 + grown.y1);
            context.input.pointer = None;
            for _ in 0..4 { context.frame(&mut target, &mut app); }
            assert_eq!(before, text_bounds(&context));
            assert_eq!(row, app.0.message_rows[&(id, 0)]);
        }
    }
}

#[test]
fn media_rows_expose_react_and_reply_on_hover() {
    let mut app = popup();
    let text = Message::display_only(
        "acct",
        "room",
        "Chat",
        "Alice",
        "text body",
        "m-text",
        true,
        0,
    );
    let mut photo = text.clone();
    photo.sender = "Bob".into();
    photo.text = "[Ảnh]".into();
    photo.message_id = "m-photo".into();
    let mut file = text.clone();
    file.sender = "Carol".into();
    file.text = "[File] bao-cao.pdf".into();
    file.message_id = "m-file".into();
    let id = app.0.popup_mgr.add(text);
    assert_eq!(app.0.popup_mgr.add(photo), id);
    assert_eq!(app.0.popup_mgr.add(file), id);
    let mut context = static_context();
    let mut target = settle(&mut app, &mut context);
    for index in 0..3 {
        hover_message_row(&mut app, &mut context, &mut target, id, index);
        let tree = context.accessibility();
        for label in ["☺", "↶"] {
            assert!(
                tree.nodes.iter().any(|(_, n)| n.label() == Some(label)),
                "row {index} should expose {label} on hover"
            );
        }
        context.input.pointer = None;
        target = settle(&mut app, &mut context);
    }
    // A media message alone in its own card gets the same treatment.
    let mut solo = popup();
    let only = Message::display_only(
        "acct",
        "room2",
        "Chat",
        "Dan",
        "[Ảnh]",
        "m-solo",
        true,
        0,
    );
    let solo_id = solo.0.popup_mgr.add(only);
    let mut context2 = static_context();
    let mut target2 = settle(&mut solo, &mut context2);
    hover_message_row(&mut solo, &mut context2, &mut target2, solo_id, 0);
    let tree = context2.accessibility();
    assert!(
        tree.nodes.iter().any(|(_, n)| n.label() == Some("☺")),
        "solo media row should expose react on hover"
    );
}

/// Hover the react button of one row, then backdate its dwell timer so
/// the next frames open the reaction picker for that row's message.
fn dwell_open_picker(
    app: &mut Popup,
    context: &mut Context,
    target: &mut Offscreen,
    card_id: u64,
    index: usize,
) {
    hover_label(app, context, target, "☺");
    app.0.react_hover_since.insert(
        (card_id, index),
        Instant::now() - REACTION_HOVER_DWELL - Duration::from_millis(100),
    );
    context.frame(target, app);
    context.frame(target, app);
}

fn assert_no_large_row_actions(tree: &cpui::accesskit::TreeUpdate) {
    for label in ["Cảm xúc…", "Trích dẫn"] {
        assert!(
            !tree.nodes.iter().any(|(_, n)| n.label() == Some(label)),
            "obsolete large action {label}"
        );
    }
}

#[test]
fn row_actions_hover_permissions_and_quote_target_preserve_draft() {
    let mut app = popup();
    let first = Message::display_only(
        "acct",
        "room",
        "Chat",
        "Alice",
        "first body",
        "first",
        true,
        0,
    );
    let mut locked = first.clone();
    locked.sender = "Bob".into();
    locked.text = "locked body".into();
    locked.message_id = "locked".into();
    locked.interaction = Some(advisory(Some(false)));
    // Conversation-wide false persists: the forbidden control must be a
    // separate conversation, not an unknown row in the allowed history.
    locked.conversation_id = "locked-room".into();
    let mut latest = first.clone();
    latest.sender = "Carol".into();
    latest.text = "latest body".into();
    latest.message_id = "latest".into();
    let id = app.0.popup_mgr.add(first.clone());
    assert_eq!(app.0.popup_mgr.add(latest.clone()), id);
    let locked_id = app.0.popup_mgr.add(locked);
    assert_ne!(locked_id, id);
    app.0.popup_mgr.set_draft(id, "retained draft");
    let mut context = static_context();
    let mut target = settle(&mut app, &mut context);
    // Compact cards expose row actions on hover only when reply is permitted.
    hover_message_row(&mut app, &mut context, &mut target, locked_id, 0);
    let compact_actions = context.accessibility();
    assert!(!compact_actions
        .nodes
        .iter()
        .any(|(_, n)| n.label() == Some("☺")));
    assert!(!compact_actions
        .nodes
        .iter()
        .any(|(_, n)| n.label() == Some("↶")));
    hover_message_row(&mut app, &mut context, &mut target, id, 0);
    let compact_actions = context.accessibility();
    for label in ["☺", "↶"] {
        assert!(compact_actions
            .nodes
            .iter()
            .any(|(_, n)| n.label() == Some(label)));
    }
    // Resting on the react button opens the picker for the hovered
    // message; picking a glyph reacts with that icon.
    dwell_open_picker(&mut app, &mut context, &mut target, id, 0);
    assert!(
        !app.0.toasts.items[0].expanded,
        "compact reaction must not expand the toast"
    );
    assert_eq!(
        app.0.reaction_pickers.get(&id),
        Some(&first),
        "dwell on the react button should open the picker for the hovered message"
    );
    target = settle(&mut app, &mut context);
    click_label(&mut app, &mut context, &mut target, "❤️");
    assert!(!app.0.reaction_pickers.contains_key(&id));
    assert_eq!(
        app.0.popup_mgr.snapshot()[0]
            .reaction_for(&first)
            .unwrap()
            .icon,
        "heart",
        "compact picker should react to the hovered message"
    );
    // The picked reaction is in flight and the row shows its spinner
    // instead of the buttons; let it land before clicking again.
    let deadline = Instant::now() + Duration::from_secs(2);
    while app.0.popup_mgr.snapshot()[0]
        .reaction_for(&first)
        .is_some_and(|state| state.status == CardStatus::Sending)
        && Instant::now() < deadline
    {
        context.frame(&mut target, &mut app);
        std::thread::sleep(Duration::from_millis(1));
    }
    // The pointer is still parked on the picker glyph, which sits
    // over the next row once the picker closes; re-hover the reacted
    // message's row so its own react button is the one exposed.
    target = settle(&mut app, &mut context);
    hover_message_row(&mut app, &mut context, &mut target, id, 0);
    // A plain click on the react button skips the picker and sends
    // the default 👍 at once.
    click_label(&mut app, &mut context, &mut target, "☺");
    assert!(!app.0.reaction_pickers.contains_key(&id));
    assert_eq!(
        app.0.popup_mgr.snapshot()[0]
            .reaction_for(&first)
            .unwrap()
            .icon,
        "like",
        "a plain click should send the default reaction"
    );
    // The default like travels on a worker thread; while it is in flight the
    // row shows its spinner instead of the hover action buttons. Let it land
    // before asserting row hover actions again (same rule as the picked
    // glyph above), otherwise a slow runner sees zero ☺ nodes on the row.
    let like_deadline = Instant::now() + Duration::from_secs(2);
    while app.0.popup_mgr.snapshot()[0]
        .reaction_for(&first)
        .is_some_and(|state| state.status == CardStatus::Sending)
        && Instant::now() < like_deadline
    {
        context.frame(&mut target, &mut app);
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_ne!(
        app.0.popup_mgr.snapshot()[0]
            .reaction_for(&first)
            .unwrap()
            .status,
        CardStatus::Sending,
        "the default reaction must land before row hover actions are checked"
    );
    let reacted_tree = context.accessibility();
    let focused_role = reacted_tree
        .nodes
        .iter()
        .find(|(node_id, _)| *node_id == reacted_tree.focus)
        .map(|(_, n)| n.role());
    assert!(
        !matches!(focused_role, Some(cpui::accesskit::Role::TextInput
            | cpui::accesskit::Role::MultilineTextInput
            | cpui::accesskit::Role::PasswordInput)),
        "reacting must not focus the composer"
    );
    click_label(&mut app, &mut context, &mut target, "Alice: first body");
    assert!(app.0.toasts.items.iter().find(|toast| toast.card.id == id).unwrap().expanded);
    context.input.pointer = None;
    target = settle(&mut app, &mut context);
    let tree = context.accessibility();
    assert_no_large_row_actions(&tree);
    for label in ["☺", "↶"] {
        assert!(!tree.nodes.iter().any(|(_, n)| n.label() == Some(label)));
    }
    hover_message_row(&mut app, &mut context, &mut target, locked_id, 0);
    let tree = context.accessibility();
    assert!(!tree.nodes.iter().any(|(_, n)| n.label() == Some("☺")));
    assert!(!tree.nodes.iter().any(|(_, n)| n.label() == Some("↶")));
    hover_message_row(&mut app, &mut context, &mut target, id, 0);
    // The row's left edge can overlap a left-clamped floating action. A
    // resting-size assertion needs row hover without actual button hover.
    let action_bounds: Vec<_> = context.accessibility().nodes.iter()
        .filter(|(_, n)| matches!(n.label(), Some("☺" | "↶")))
        .filter_map(|(_, n)| n.bounds())
        .collect();
    let &(x, y, w, h) = app.0.message_rows.get(&(id, 0)).unwrap();
    let resting_pointer = (1..20).map(|step| (x + w * step as f32 / 20.0, y + h / 2.0))
        .find(|&(px, py)| action_bounds.iter().all(|b|
            (px as f64) < b.x0 - 6.0 || (px as f64) > b.x1 + 6.0
                || (py as f64) < b.y0 - 6.0 || (py as f64) > b.y1 + 6.0))
        .expect("row must have a non-action hover point");
    context.input.pointer = Some(resting_pointer);
    for _ in 0..3 {
        context.frame(&mut target, &mut app);
    }
    let tree = context.accessibility();
    for label in ["☺", "↶"] {
        let actions: Vec<_> = tree
            .nodes
            .iter()
            .filter(|(_, n)| n.label() == Some(label))
            .collect();
        assert_eq!(actions.len(), 1, "only hovered row exposes {label}");
        let bounds = actions[0].1.bounds().unwrap();
        let (bw, bh) = (bounds.x1 - bounds.x0, bounds.y1 - bounds.y0);
        assert!(
            (29.5..=30.5).contains(&bw) && (29.5..=30.5).contains(&bh),
            "row action hit area should be about 30x30 at rest: {bounds:?}"
        );
    }
    assert!(!app.0.composer_open.contains(&id), "reading must not create an editor");
    open_popup_reply(&mut app, &mut context, &mut target, id, 0);
    let tree = context.accessibility();
    let editor_before_reply = tree.nodes.iter()
        .find(|(_, n)| n.role() == cpui::accesskit::Role::MultilineTextInput)
        .map(|(node_id, _)| *node_id)
        .expect("reply composer must remain accessible beneath row actions");
    click_label(&mut app, &mut context, &mut target, "↶");
    target = settle(&mut app, &mut context);
    let cards = app.0.popup_mgr.snapshot();
    assert!(cards[0].quoted);
    assert_eq!(cards[0].quote_message(), &first);
    assert_eq!(cards[0].message, latest);
    assert_eq!(cards[0].draft, "retained draft");
    assert_eq!(app.0.editors[&id], "retained draft");
    let replied_tree = context.accessibility();
    assert_static_text(&replied_tree, "Trích dẫn Alice: first body");
    let focused = replied_tree
        .nodes
        .iter()
        .find(|(node_id, _)| *node_id == replied_tree.focus)
        .expect("reply action should focus the composer");
    assert_eq!(focused.1.role(), cpui::accesskit::Role::MultilineTextInput);
    assert_eq!(focused.0, editor_before_reply, "quoting must retain the editor identity");
    let composer_bounds = focused.1.bounds().expect("composer bounds");
    let composer_width = composer_bounds.x1 - composer_bounds.x0;
    eprintln!("quoted composer bounds: {composer_bounds:?}, width={composer_width}");
    assert!(composer_width > 100.0, "quoted composer should fill available row width, got {composer_width}");
    context.input.text.push('!');
    context.frame(&mut target, &mut app);
    assert_eq!(app.0.popup_mgr.snapshot()[0].draft, "retained draft!");
    assert_no_large_row_actions(&context.accessibility());
}

#[test]
fn hover_dwell_on_react_button_opens_picker_without_click() {
    let mut app = popup();
    let message = Message::display_only(
        "acct",
        "room",
        "Chat",
        "Alice",
        "dwell body",
        "dwell",
        true,
        0,
    );
    let id = app.0.popup_mgr.add(message.clone());
    let mut context = static_context();
    let mut target = settle(&mut app, &mut context);
    hover_message_row(&mut app, &mut context, &mut target, id, 0);
    assert!(
        !app.0.reaction_pickers.contains_key(&id),
        "resting on the row alone must not open the picker"
    );
    hover_label(&mut app, &mut context, &mut target, "☺");
    assert!(
        !app.0.reaction_pickers.contains_key(&id),
        "a brief hover on the react button must not open the picker yet"
    );
    // Pretend the pointer has already rested on the button past the dwell.
    app.0.react_hover_since.insert(
        (id, 0),
        Instant::now() - REACTION_HOVER_DWELL - Duration::from_millis(100),
    );
    context.frame(&mut target, &mut app);
    context.frame(&mut target, &mut app);
    assert_eq!(app.0.reaction_pickers.get(&id), Some(&message));
}

#[test]
fn row_actions_picker_keeps_selected_identity_across_new_arrival_and_reacts_to_it() {
    let mut app = popup();
    let selected = Message::display_only(
        "acct",
        "room",
        "Chat",
        "Alice",
        "selected body",
        "selected",
        true,
        0,
    );
    let mut latest = selected.clone();
    latest.sender = "Bob".into();
    latest.text = "latest body".into();
    latest.message_id = "latest".into();
    let id = app.0.popup_mgr.add(selected.clone());
    let mut context = static_context();
    settle(&mut app, &mut context);
    app.0.toasts.items[0].expanded = true;
    let mut target = settle(&mut app, &mut context);
    hover_message_row(&mut app, &mut context, &mut target, id, 0);
    dwell_open_picker(&mut app, &mut context, &mut target, id, 0);
    assert_eq!(app.0.reaction_pickers.get(&id), Some(&selected));
    assert_eq!(app.0.popup_mgr.add(latest.clone()), id);
    context.input.pointer = None;
    target = settle(&mut app, &mut context);
    assert_eq!(app.0.reaction_pickers.get(&id), Some(&selected));
    assert_no_large_row_actions(&context.accessibility());
    click_label(&mut app, &mut context, &mut target, "❤️");
    assert!(!app.0.reaction_pickers.contains_key(&id));
    let cards = app.0.popup_mgr.snapshot();
    assert_eq!(
        cards[0]
            .reaction_for(&selected)
            .expect("selected row reaction missing")
            .icon,
        "heart"
    );
    assert!(cards[0].reaction_for(&latest).is_none());
    assert_eq!(cards[0].message, latest);
}

// CPUI exports ordinary ui.text as Role::Label/value, not a control label.
// Compare the complete value so newlines and trailing spaces remain significant.
fn assert_static_text(tree: &cpui::accesskit::TreeUpdate, expected: &str) {
    if tree.nodes.iter().any(|(_, node)| {
        node.role() == cpui::accesskit::Role::Label && node.value() == Some(expected)
    }) {
        return;
    }
    // Rank complete rendered values by their shared suffix: sender-prefixed
    // bodies stay near the top without weakening the exact-value assertion.
    let mut nearest: Vec<_> = tree.nodes.iter()
        .filter(|(_, node)| node.role() == cpui::accesskit::Role::Label)
        .map(|(id, node)| (id, node.value(), node.label(), node.bounds()))
        .collect();
    nearest.sort_by_key(|(_, value, _, _)| std::cmp::Reverse(
        value.unwrap_or("").chars().rev().zip(expected.chars().rev())
            .take_while(|(actual, wanted)| actual == wanted).count()
    ));
    nearest.truncate(8);
    panic!("missing static text {expected:?}; nearest static labels (id, value, label, bounds): {nearest:?}");
}

fn fields_restricted(text: &str) -> Message {
    let mut msg = message(text);
    msg.interaction = Some(zrust_notify_cpui::engine::Interaction {
        can_reply: Some(false),
        reason: "future_reason".into(),
        basis: "fixture".into(),
    });
    msg
}

#[test]
fn fields_popup_hides_all_restricted_reply_controls_but_keeps_legacy_card() {
    let mut app = popup();
    let restricted = app.0.popup_mgr.add(fields_restricted("restricted body"));
    app.0.popup_mgr.set_draft(restricted, "keep draft");
    // A retained quote must not leak preview/cancel controls when restricted.
    app.0
        .toasts
        .sync(&app.0.popup_mgr.snapshot(), Instant::now(), false);
    for toast in &mut app.0.toasts.items {
        toast.expanded = true;
    }
    let mut context = static_context();
    let mut target = settle(&mut app, &mut context);
    hover_message_row(&mut app, &mut context, &mut target, restricted, 0);
    let tree = context.accessibility();
    for label in [">", "↶", "Trích dẫn", "−", "Cảm xúc…", "☺"] {
        assert!(
            !tree.nodes.iter().any(|(_, n)| n.label() == Some(label)),
            "unexpected {label}"
        );
    }
    assert!(!tree.nodes.iter().any(|(_, n)| matches!(
        n.role(),
        cpui::accesskit::Role::TextInput | cpui::accesskit::Role::MultilineTextInput | cpui::accesskit::Role::PasswordInput
    )));
    for label in ["✕"] {
        assert!(
            tree.nodes.iter().any(|(_, n)| n.label() == Some(label)),
            "missing {label}"
        );
    }
    assert_static_text(&tree, "restricted body");
    let legacy = app.0.popup_mgr.add(message("legacy body"));
    app.0
        .toasts
        .sync(&app.0.popup_mgr.snapshot(), Instant::now(), false);
    for toast in &mut app.0.toasts.items {
        toast.expanded = true;
    }
    target = settle(&mut app, &mut context);
    open_popup_reply(&mut app, &mut context, &mut target, legacy, 0);
    hover_message_row(&mut app, &mut context, &mut target, legacy, 0);
    let tree = context.accessibility();
    for (label, count) in [
        (">", 1),
        ("↶", 1),
        ("✕", 2),
        ("☺", 1),
        ("Trích dẫn", 0),
        ("Cảm xúc…", 0),
    ] {
        assert_eq!(
            tree.nodes
                .iter()
                .filter(|(_, n)| n.label() == Some(label))
                .count(),
            count,
            "{label}"
        );
    }
    assert_eq!(
        tree.nodes
            .iter()
            .filter(|(_, n)| matches!(
                n.role(),
                cpui::accesskit::Role::TextInput | cpui::accesskit::Role::MultilineTextInput | cpui::accesskit::Role::PasswordInput
            ))
            .count(),
        1
    );
    assert_eq!(app.0.popup_mgr.snapshot()[0].draft, "keep draft");
}

fn advisory(value: Option<bool>) -> zrust_notify_cpui::engine::Interaction {
    zrust_notify_cpui::engine::Interaction {
        can_reply: value,
        reason: "unknown-reason".into(),
        basis: "unknown-basis".into(),
    }
}

#[test]
fn popup_accessibility_omits_reply_controls_only_for_explicit_false() {
    for interaction in [
        None,
        Some(advisory(None)),
        Some(advisory(Some(true))),
        Some(advisory(Some(false))),
    ] {
        let mut app = popup();
        let mut msg = message("visible body");
        msg.interaction = interaction;
        let allowed = msg.can_reply();
        let id = app.0.popup_mgr.add(msg);
        app.0.popup_mgr.set_draft(id, "  retained draft  ");
        let target_message = app.0.popup_mgr.snapshot()[0].message.clone();
        app.0.reaction_pickers.insert(id, target_message);
        // Intentionally stale visibility tests the permission gate, including
        // known false; ordinary interaction tests open via the reply action.
        app.0.composer_open.insert(id);
        app.0
            .toasts
            .sync(&app.0.popup_mgr.snapshot(), Instant::now(), false);
        for toast in &mut app.0.toasts.items {
            toast.expanded = true;
        }
        let mut context = static_context();
        let mut target = Offscreen::new_transparent(380.0, 1600.0, 1.0).unwrap();
        for _ in 0..3 {
            context.frame(&mut target, &mut app);
        }
        hover_message_row(&mut app, &mut context, &mut target, id, 0);
        let tree = context.accessibility();
        let inputs = tree
            .nodes
            .iter()
            .filter(|(_, n)| n.role() == cpui::accesskit::Role::MultilineTextInput)
            .count();
        assert_eq!(
            app.0.reaction_pickers.contains_key(&id), allowed,
            "permission checks must retire only an explicitly forbidden picker"
        );
        assert_eq!(inputs, usize::from(allowed), "picker must not remove an allowed composer");
        for label in [">", "↶"] {
            assert_eq!(
                tree.nodes.iter().any(|(_, n)| n.label() == Some(label)),
                allowed
            );
        }
        for label in ["☺", "❤️", "👍", "😆", "😮", "😢", "😡"] {
            assert_eq!(
                tree.nodes.iter().any(|(_, n)| n.label() == Some(label)),
                allowed,
                "reaction control {label}: allowed={allowed}"
            );
        }
        assert!(tree.nodes.iter().any(|(_, n)| n.label() == Some("✕")));
        for label in ["heart", "pray"] {
            assert!(
                !tree.nodes.iter().any(|(_, n)| n.label() == Some(label)),
                "picker must show glyphs, not the name {label}"
            );
        }
        assert_static_text(&tree, "visible body");
        assert_eq!(app.0.popup_mgr.snapshot()[0].draft, "  retained draft  ");
    }
}

#[test]
fn popup_accessibility_shows_verbatim_119_and_explicit_retry() {
    const ERROR: &str = "API_ERROR: 119 Thông báo nguyên văn\nDòng hai  ";
    let mut app = popup();
    let id = app.0.popup_mgr.add(message("body"));
    app.0.popup_mgr.set_draft(id, "  retained  ");
    assert!(app.0.popup_mgr.begin_send(id).is_some());
    app.0
        .popup_mgr
        .send_failed(id, &failure("API_ERROR", ERROR));
    app.0
        .toasts
        .sync(&app.0.popup_mgr.snapshot(), Instant::now(), false);
    for toast in &mut app.0.toasts.items {
        toast.expanded = true;
    }
    let mut context = static_context();
    let mut target = Offscreen::new_transparent(380.0, 1200.0, 1.0).unwrap();
    for _ in 0..3 {
        context.frame(&mut target, &mut app);
    }
    open_popup_reply(&mut app, &mut context, &mut target, id, 0);
    hover_message_row(&mut app, &mut context, &mut target, id, 0);
    let tree = context.accessibility();
    assert_static_text(&tree, ERROR);
    for label in [">", "☺", "↶"] {
        assert!(
            tree.nodes.iter().any(|(_, n)| n.label() == Some(label)),
            "missing {label}"
        );
    }
    assert_eq!(app.0.popup_mgr.snapshot()[0].draft, "  retained  ");
}

#[test]
fn popup_picker_exposes_only_the_six_basic_reactions() {
    let mut app = popup();
    let id = app.0.popup_mgr.show_demo();
    let target_message = app.0.popup_mgr.snapshot()[0].message.clone();
    app.0.reaction_pickers.insert(id, target_message);
    app.0
        .toasts
        .sync(&app.0.popup_mgr.snapshot(), Instant::now(), false);
    for toast in &mut app.0.toasts.items {
        toast.expanded = true;
    }
    let mut context = static_context();
    settle(&mut app, &mut context);
    let tree = context.accessibility();
    let is_picker_button = |n: &cpui::accesskit::Node, label: &str| {
        n.role() == cpui::accesskit::Role::Button && n.label() == Some(label)
    };
    for icon in REACTION_PICKER_ICONS {
        assert!(
            tree.nodes
                .iter()
                .any(|(_, n)| is_picker_button(n, reaction_glyph(icon))),
            "missing basic reaction {icon}"
        );
    }
    // The picker shows glyphs, never icon names — so no reaction
    // outside the six can be offered under its name either.
    for icon in REACTION_ICONS {
        assert!(
            !tree.nodes.iter().any(|(_, n)| is_picker_button(n, icon)),
            "reaction {icon} must not be offered by name"
        );
    }
    let glyph_buttons = tree
        .nodes
        .iter()
        .filter(|(_, n)| {
            n.role() == cpui::accesskit::Role::Button
                && n.label().is_some_and(|label| {
                    REACTION_PICKER_ICONS
                        .iter()
                        .any(|icon| reaction_glyph(icon) == label)
                })
        })
        .count();
    assert_eq!(
        glyph_buttons, 6,
        "picker must offer exactly the six basic reactions"
    );
    assert_eq!(REACTION_PICKER_ICONS, ["heart", "like", "haha", "wow", "cry", "angry"]);
    let card_rect = app.0.picker_card_rects[&id];
    let cells = app.0.picker_overlay_rects.values().next().expect("picker must retain real cell hit rectangles");
    assert_eq!(cells.len(), PICKER_CELL_COUNT);
    let first = cells[0];
    for (index, &(x, y, w, h)) in cells.iter().enumerate() {
        assert!((w - first.2).abs() < 0.01, "all six retained cells have equal widths");
        assert!((h - PICKER_HEIGHT).abs() < 0.01);
        assert!((y - first.1).abs() < 0.01);
        assert!((x + w / 2.0 - (first.0 + first.2 / 2.0 + index as f32 * (first.2 + PICKER_GAP))).abs() < 0.01);
        assert!((y + h / 2.0 - (first.1 + PICKER_HEIGHT / 2.0)).abs() < 0.01);
        assert!(x >= card_rect.0 + PICKER_SAFE_INSET - 0.01);
        assert!(x + w <= card_rect.0 + card_rect.2 - PICKER_SAFE_INSET + 0.01);
        assert!(y >= card_rect.1 + PICKER_SAFE_INSET - 0.01);
        assert!(y + h <= card_rect.1 + card_rect.3 - PICKER_SAFE_INSET + 0.01);
    }
}
use std::time::Duration;

#[test]
fn contacts_selection_does_not_arm_filter_or_persist_filter_state() {
    let mut app = popup().0;
    app.show_demo();
    assert!(app.contacts.lock().unwrap().search("").is_empty());
    let before = zrust_notify_cpui::cards::ToastFilter {
        version: zrust_notify_cpui::cards::FILTER_SCHEMA_VERSION,
        enabled: true,
        account: "unrelated-account".into(),
        ..Default::default()
    };
    app.popup_mgr.set_filter(before.clone());
    let (ack, received) = mpsc::channel();
    app.deliver_message(
        app.epoch,
        Message::display_only("work", "room-37", "Team", "A", "hello", "m1", true, 1),
        ack,
    );
    assert!(received.try_recv().unwrap().is_ok());
    assert!(app.popup_mgr.snapshot().iter().all(|card| card.demo));
    let mut rows = app.contacts.lock().unwrap().search("");
    assert_eq!(rows.len(), 1);
    let contact = rows.pop().unwrap();
    let path = std::env::temp_dir().join(format!("contacts-{}.env", std::process::id()));
    let mut saved = Settings::default();
    saved.token = "synthetic-saved".into();
    saved.toast_filter = before.clone();
    settings::save(&path, &saved).unwrap();
    app.env_path = Some(path.clone());
    app.token = "synthetic-unsaved".into();
    app.bus
        .push(AppMsg::ContactSelected(app.epoch, contact.clone()));
    cpui::doctest::update(|control| app.update(control));
    // Owner rule: clicking a Danh bạ row must not arm the global filter.
    assert_eq!(app.popup_mgr.filter(), before, "row click must leave filter unchanged");
    assert_eq!(app.popup_mgr.filter().version, before.version);
    assert!(!app.popup_mgr.filter().selected, "row click must not promote an only-conversation selector");
    assert!(app.popup_mgr.snapshot().iter().all(|card| card.demo));
    let loaded = settings::load(&path).unwrap().unwrap();
    assert_eq!(loaded.token, saved.token);
    assert_eq!(loaded.toast_filter, before, "row click must not persist contact.filter()");
    std::fs::remove_file(path).unwrap();
}

#[test]
fn tfd_w3_real_cpui_filter_button_and_row_click_persist_restart() {
    struct ContactPanel {
        panel: crate::contacts_cpui::PanelView,
        view: crate::contacts::ContactsView,
    }
    impl App for ContactPanel {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            self.panel.ui(ui, &self.view, 1, 86_400_000 + 36_000_000);
        }
    }
    let contact = crate::contacts::Contact {
        account: "huunam".into(),
        conversation_id: "3806282590532374561".into(),
        name: "Nhà Nè Nha".into(),
        is_group: true,
        can_reply: Some(true),
        avatar_url: None,
        last_text: Some("Tin thử".into()),
        last_ts: Some(86_400_000),
        unread_count: Some(1),
    };
    let row = crate::contacts::ContactView {
        contact: contact.clone(), pinned: false, filter_on: true, auto_on: false,
    };
    let mut panel_view = crate::contacts_cpui::PanelView::default();
    panel_view.selected = Some(crate::contacts::pin_identity(&contact));
    let mut panel = ContactPanel {
        panel: panel_view,
        view: crate::contacts::ContactsView { pinned: vec![], recent: vec![row] },
    };
    let mut context = static_context();
    let mut target = Offscreen::new_transparent(360., 720., 1.).unwrap();
    for _ in 0..3 { context.frame(&mut target, &mut panel); }
    if let Ok(dir) = std::env::var("TFD_W3_RENDER_DIR") {
        let snap = target.snapshot();
        let mut rgba = Vec::with_capacity(snap.pixels.len() * 4);
        for px in &snap.pixels { rgba.extend_from_slice(&[((px >> 16) & 255) as u8, ((px >> 8) & 255) as u8, (px & 255) as u8, 255]); }
        image::save_buffer(std::path::Path::new(&dir).join("tfd-w3-contact-button.png"), &rgba, snap.width, snap.height, image::ColorType::Rgba8).unwrap();
    }
    // Recent row body click: must dispatch ordinary Select only.
    context.input.pointer = Some((120., 190.));
    context.input.pressed = true;
    context.input.down = true;
    context.frame(&mut target, &mut panel);
    context.input.released = true;
    context.input.down = false;
    context.frame(&mut target, &mut panel);
    assert!(panel.panel.drain_actions().any(|a| matches!(a, crate::contacts_cpui::Action::Select(_))));
    assert!(!panel.panel.drain_actions().any(|a| matches!(a, crate::contacts_cpui::Action::SelectForFilter(_))));

    // Dedicated rendered “Lọc hội thoại” button dispatches its distinct action.
    context.input.pointer = Some((304., 181.));
    context.input.pressed = true;
    context.input.down = true;
    context.frame(&mut target, &mut panel);
    context.input.released = true;
    context.input.down = false;
    context.frame(&mut target, &mut panel);
    assert!(panel.panel.drain_actions().any(|a| matches!(a, crate::contacts_cpui::Action::SelectForFilter(_))));

    let path = std::env::temp_dir().join(format!("tfd-w3-ui-{}.env", std::process::id()));
    settings::save(&path, &Settings::default()).unwrap();
    let mut app = popup().0;
    app.env_path = Some(path.clone());
    // Dispatch the exact action through its production handler.
    app.select_contact_filter(contact.clone());
    assert!(app.popup_mgr.filter().enabled && app.popup_mgr.filter().selected);
    assert_eq!(app.popup_mgr.filter().conversation, contact.conversation_id);
    let restarted = settings::load(&path).unwrap().unwrap().toast_filter;
    assert!(restarted.enabled && restarted.selected && restarted.version == zrust_notify_cpui::cards::FILTER_SCHEMA_VERSION);
    assert_eq!(restarted.conversation, contact.conversation_id);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn toggleui_e_popup_gate_keeps_history_and_visible_pin_without_resurrection() {
    let mut app = popup().0;
    let deliver = |app: &NotifyApp, account: &str, id: &str| {
        let (ack, received) = mpsc::channel();
        app.deliver_message(app.epoch, Message::display_only(account, "r", "Room", "An", id, id, true, 1), ack);
        assert!(received.try_recv().unwrap().is_ok());
    };
    app.toggle_filter("a", "group:r");
    deliver(&app, "a", "first");
    assert!(app.popup_mgr.snapshot().is_empty());
    assert_eq!(app.popup_mgr.filtered_count(), 0);
    assert_eq!(app.popup_mgr.overflow(), 0);
    let contact = app.contacts.lock().unwrap().search("").pop().unwrap();
    deliver(&app, "b", "other");
    assert_eq!(app.popup_mgr.snapshot()[0].message.account, "b");
    app.bus.push(AppMsg::ContactFilter(app.epoch, contact));
    cpui::doctest::update(|control| app.update(control));
    assert_eq!(app.popup_mgr.snapshot().len(), 1);
    deliver(&app, "a", "second");
    let card = app.popup_mgr.snapshot().into_iter().find(|c| c.message.account == "a").unwrap();
    assert_eq!(card.messages.len(), 2);
    assert_eq!(card.messages[0].message_id, "first");
    app.popup_mgr.set_pinned(card.id, true);
    app.toggle_filter("a", "group:r");
    deliver(&app, "a", "third");
    let cards = app.popup_mgr.snapshot();
    assert!(cards[0].pinned && cards[0].id == card.id);
    assert_eq!(cards[0].messages.len(), 3);
    app.popup_mgr.dismiss(card.id);
    deliver(&app, "a", "fourth");
    assert!(app.popup_mgr.snapshot().iter().all(|c| c.message.account != "a"));
}

#[cfg(not(windows))]
#[test]
fn toggleui_e_contacts_filter_panel_locked_group_click_without_popup() {
    struct DirectoryPanel(NotifyApp);
    impl App for DirectoryPanel {
        fn ui(&mut self, ui: &mut Ui<'_>) { self.0.contacts_filter_ui(ui); }
    }
    let mut app = popup().0;
    let mut locked = Message::display_only("work", "r", "Vận hành", "An", "a", "1", true, 1);
    locked.interaction = Some(advisory(Some(false)));
    app.observe_contact(&Message::display_only("work", "d", "Minh", "Minh", "b", "2", false, 2));
    app.observe_contact(&locked);
    app.toggle_filter("work", "group:r");
    let mut panel = DirectoryPanel(app);
    let mut context = static_context();
    let mut target = Offscreen::new_transparent(440.0, 144.0, 1.0).unwrap();
    for _ in 0..4 { context.frame(&mut target, &mut panel); }
    save_render(&target, "toggleui-e-render-contacts-filter.bmp");
    let mut h = ToastHarness::with(ToastSetup::new().size(440, 144), panel);
    for _ in 0..4 { h.frame(); }
    h.get(ToastRole::Button, "Bật lọc");
    h.click(ToastRole::Button, "Tắt lọc");
    h.frame();
    assert!(!h.app.0.filter_prefs.enabled("work", "group:r"));
    assert!(!h.app.0.filter_prefs.enabled("work", "direct:d"));
    assert!(h.app.0.popup_mgr.snapshot().is_empty());
}

// ---- traycrash-a: tray "Danh bạ" must never kill the app ----
// The old Win32 contacts panel thread was removed (atom impl-b2b); the live
// panel is CPUI (`contacts_cpui.rs`) driven by `contacts_panel_state`.
// The loader invariants below still guard the shared Directory state:
// not connected / endpoint 404 / empty / with data never panic or hang.

#[cfg(not(windows))]
fn traycrash_app(epoch: u64) -> NotifyApp {
    let mut app = popup().0;
    app.epoch = epoch;
    app.account = "work".into();
    app
}

#[cfg(not(windows))]
#[test]
fn traycrash_tray_open_panel_not_connected_shows_error_and_stays_alive() {
    let mut app = traycrash_app(7);
    // Loader half: no session → must record NotConnected, not spin Loading.
    app.load_contacts_directory();
    let dir = app.contacts.lock().unwrap();
    assert_eq!(
        dir.load_state(),
        &zrust_notify_cpui::contacts::LoadState::Failed(
            zrust_notify_cpui::contacts::LoadErrorKind::NotConnected
        ),
        "chưa kết nối phải hiện trạng thái lỗi rõ, không treo Đang tải"
    );
    assert_eq!(dir.empty_kind(), Some(zrust_notify_cpui::contacts::EmptyKind::Failed(
        zrust_notify_cpui::contacts::LoadErrorKind::NotConnected
    )));
    assert!(dir.load_status_line().contains("Chưa kết nối"), "status: {}", dir.load_status_line());
    drop(dir);
    // Retry while still disconnected keeps the error state (no hang/panic).
    app.retry_contacts_directory();
    assert_eq!(
        app.contacts.lock().unwrap().load_state(),
        &zrust_notify_cpui::contacts::LoadState::Failed(
            zrust_notify_cpui::contacts::LoadErrorKind::NotConnected
        )
    );
}

#[cfg(not(windows))]
#[test]
fn traycrash_tray_open_panel_endpoint_404_shows_missing_and_keeps_rows() {
    let mut app = traycrash_app(7);
    app.observe_contact(&Message::display_only("work", "live", "Live", "An", "hi", "m1", true, 1));
    // Simulate the background loader hitting the not-yet-deployed endpoint.
    let gen = app.epoch;
    {
        let mut dir = app.contacts.lock().unwrap();
        assert!(dir.start_load(gen, "work"));
    }
    app.apply_contacts_page(gen, Err(zrust_notify_cpui::contacts::LoadFailure {
        kind: zrust_notify_cpui::contacts::LoadErrorKind::EndpointMissing,
        message: "HTTP 404".into(),
    }));
    let dir = app.contacts.lock().unwrap();
    assert_eq!(
        dir.load_state(),
        &zrust_notify_cpui::contacts::LoadState::Failed(
            zrust_notify_cpui::contacts::LoadErrorKind::EndpointMissing
        )
    );
    assert!(dir.load_status_line().contains("chưa có danh bạ"), "status: {}", dir.load_status_line());
    assert_eq!(dir.search("").len(), 1, "SSE row must survive the failed node load");
    // empty_kind() is only consulted by the panel when the view is empty;
    // with a live row the panel shows the row + PageFailed retry strip.
    assert_eq!(dir.empty_kind(), Some(zrust_notify_cpui::contacts::EmptyKind::Failed(
        zrust_notify_cpui::contacts::LoadErrorKind::EndpointMissing
    )));
    assert!(dir.page_failed() && dir.loaded_any(), "failed next page keeps rows + retry strip");
}

#[cfg(not(windows))]
#[test]
fn traycrash_tray_open_panel_empty_directory_is_not_an_error() {
    let mut app = traycrash_app(7);
    let gen = app.epoch;
    {
        let mut dir = app.contacts.lock().unwrap();
        assert!(dir.start_load(gen, "work"));
        assert!(dir.apply_page(gen, "work", zrust_notify_cpui::contacts::NodePage { items: vec![], next_cursor: None }));
    }
    let dir = app.contacts.lock().unwrap();
    assert_eq!(dir.load_state(), &zrust_notify_cpui::contacts::LoadState::Empty);
    assert_eq!(dir.empty_kind(), Some(zrust_notify_cpui::contacts::EmptyKind::TrulyEmpty));
    assert!(dir.search("").is_empty());
    assert!(!dir.page_failed(), "empty success is not a failure");
}

#[cfg(not(windows))]
#[test]
fn traycrash_tray_open_panel_repeated_opens_never_panic_or_leak() {
    let mut app = traycrash_app(7);
    // Seed data via the loader result path (avatar URL broken/missing must
    // fall back to initials in the real panel; headless asserts the row).
    let gen = app.epoch;
    {
        let mut dir = app.contacts.lock().unwrap();
        assert!(dir.start_load(gen, "work"));
        assert!(dir.apply_page(gen, "work", zrust_notify_cpui::contacts::NodePage {
            items: vec![zrust_notify_cpui::contacts::NodeConversation {
                conv_id: "dm1".into(),
                is_group: false,
                name: "Nguyễn Hoài An".into(),
                avatar_url: Some("https://invalid.invalid/avatar.png".into()),
                can_reply: None,
                last_text: Some("Xin chào".into()),
                last_ts: Some(1_700_000_000_000),
                unread_count: Some(2),
            }],
            next_cursor: None,
        }));
    }
    for _ in 0..10 {
        app.load_contacts_directory();
    }
    assert_eq!(app.contacts_panel_state.mode(), zrust_notify_cpui::contacts_panel_state::Mode::Closed);
    let dir = app.contacts.lock().unwrap();
    assert_eq!(dir.search("").len(), 1);
    assert_eq!(dir.search("")[0].avatar_url.as_deref(), Some("https://invalid.invalid/avatar.png"));
    assert_eq!(zrust_notify_cpui::contacts::initials("Nguyễn Hoài An", false), "NA", "avatar lỗi → initials");
}

#[cfg(not(windows))]
#[test]
fn traycrash_render_panel_endpoint_missing_error_state() {
    // Render evidence (traycrash-a): the owner-ca state — endpoint 404,
    // node chưa deploy conversations — must render a VISIBLE error pane,
    // not a blank window. Rendered through the real settings form
    // (MainForm): status carries the exact error copy the Win32 panel
    // shows for EndpointMissing ("Node chưa có danh bạ"), and the
    // directory state asserts the failed classification + empty body.
    struct PanelForm(NotifyApp);
    impl App for PanelForm {
        fn ui(&mut self, ui: &mut Ui<'_>) { self.0.main_ui(ui); }
    }
    let mut app = popup().0;
    app.account = "work".into();
    app.status = "Node chưa có danh bạ — bấm Thử lại để tải lại".into();
    {
        let mut d = app.contacts.lock().unwrap();
        assert!(d.start_load(app.epoch, "work"));
        assert!(d.fail_load(app.epoch, "work", zrust_notify_cpui::contacts::LoadErrorKind::EndpointMissing));
        assert_eq!(d.empty_kind(), Some(zrust_notify_cpui::contacts::EmptyKind::Failed(
            zrust_notify_cpui::contacts::LoadErrorKind::EndpointMissing
        )));
        // Shared body copy for EndpointMissing — pinned here so the render cannot drift.
        assert_eq!(d.load_status_line(), "Node chưa có danh bạ — bấm Thử lại để tải lại");
    }
    let mut panel = PanelForm(app);
    let mut context = static_context();
    let mut target = Offscreen::new_transparent(720.0, 1600.0, 1.0).unwrap();
    for _ in 0..3 { context.frame(&mut target, &mut panel); }
    save_render(&target, "traycrash-a-render-panel.png");
    let tree = context.accessibility();
    let labels: Vec<String> = tree.nodes.iter().flat_map(|(_, n)| [n.label(), n.value()]).flatten().map(|t| t.to_owned()).collect();
    assert!(
        labels.iter().any(|l| l.contains("Node chưa có danh bạ")),
        "error copy must render in the panel PNG: {labels:?}"
    );
    // Non-blank pixels: the form must actually paint (not a white canvas).
    let image = target.snapshot();
    let nonwhite = image.pixels.iter().filter(|&&p| (p & 0x00FF_FFFF) != 0x00FF_FFFF).count();
    assert!(nonwhite > 1000, "rendered panel must not be blank (nonwhite={nonwhite})");
}

#[test]
fn desktop_notification_pause_acknowledges_without_replaying_backlog() {
    let mut app = popup().0;
    app.notifications_enabled = false;
    let (ack, received) = mpsc::channel();
    app.deliver_message(app.epoch, message("muted"), ack);
    assert!(received.try_recv().unwrap().is_ok());
    assert!(app.popup_mgr.snapshot().is_empty());
    app.notifications_enabled = true;
    let (ack, received) = mpsc::channel();
    app.deliver_message(app.epoch, message("visible"), ack);
    assert!(received.try_recv().unwrap().is_ok());
    assert_eq!(app.popup_mgr.snapshot().len(), 1);
}

#[test]
fn desktop_shortcut_combinations_parse_and_are_distinct() {
    let summon = cpui::Shortcut::parse("ctrl-shift-space").unwrap();
    let toggle = cpui::Shortcut::parse("ctrl-shift-m").unwrap();
    assert_ne!(summon, toggle);
}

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
        desktop_tray: None,
        contacts: Arc::default(),
        contacts_view: Default::default(),
        contacts_bubble_view: Default::default(),
        bubble_positions: Default::default(),
        chat_history: Arc::new(zrust_notify_cpui::chat_history::ChatHistory::new()),
        chat_windows: Default::default(),
        chat_positions: Default::default(),
        chat_views: Default::default(),
        chat_rects: Default::default(),
        chat_can_reply: Default::default(),
        chat_last_msg: Default::default(),
        chat_store: zrust_notify_cpui::chat_persist::ChatStore::default_root()
            .map(zrust_notify_cpui::chat_persist::ChatStore::new),
        chat_save_local: Default::default(),
        chat_stats: Default::default(),
        chat_confirm_delete: Default::default(),
        bubble_tip_open: false,
        bubble_tip_want: false,
        bubble_hover_since: None,
        contacts_panel_state: Default::default(),
        contacts_state: Default::default(),
        contacts_state_path: None,
        contacts_slide: Default::default(),
        contacts_motion_enabled: true,
        contacts_deferred_window: None,
        contacts_open_check: false,
        contacts_pointer_seen: false,
        contacts_leave_since: None,
        instance: None,
        shortcuts: None,
        notifications_enabled: true,
        popup_mgr,
        conn,
        session: None,
        epoch: 0,
        interaction_queries: HashMap::new(),
        node_url: String::new(),
        token: String::new(),
        account: String::new(),
        thread: String::new(),
        trust_http: false,
        reaction_pickers: HashMap::new(),
        composer_open: HashSet::new(),
        composer_overlay_rects: HashMap::new(),
        message_rows: HashMap::new(),
        action_overlay_rects: HashMap::new(),
        picker_overlay_rects: HashMap::new(),
        react_button_rects: HashMap::new(),
        picker_panel_rects: HashMap::new(),
        picker_card_rects: HashMap::new(),
        history_viewports: HashMap::new(),
        react_hover_since: HashMap::new(),
        picker_hover: HashMap::new(),
        picker_left_at: HashMap::new(),
        hover_row: None,
        press_frozen_row: None,
        press_held: false,
        press_active: false,
        frame_hover_row: None,
        body_press: None,
        pending_body_expand: None,
        react_hover_lost: HashMap::new(),
        control_hover: HashMap::new(),
        monitor: String::new(),
        window_positions: Default::default(),
        window_monitor: String::new(),
        main_last_rect: None,
        auto_connect: false,
        auto_connect_epoch: None,
        env_path: None,
        worker: None,
        filter_prefs: Default::default(),
        filter_prefs_error: None,
        image_prefs: Default::default(),
        image_prefs_error: None,
        image_toggle_rects: HashMap::new(),
        earlier_image_rects: HashMap::new(),
        file_toggle_rects: HashMap::new(),
        file_downloads: FileDownloads::default(),
        settings_status: String::new(),
        status: String::new(),
        health: None,
        conn_tracker: ConnectionTracker::new(),
        node_metadata: Default::default(),
        node_outcome: None,
        node_checked_at_ms: None,
        detail_open: false,
        rechecking: false,
        recheck_error: None,
        login_panel: None,
        update_status: "Chưa kiểm tra cập nhật".to_string(),
        pending_update: None,
        editors: HashMap::new(),
        popup_open: true,
        popup_ready: false,
        alert_hovered: false,
        alert_hover_in: None,
        alert_hover_out: None,
        toasts: ToastStack::default(),
        popup_size: (0.0, 0.0),
        popup_pos: (0.0, 0.0),
        started: true,
        want_quit: false,
        tray_ready: false,
        demo_on_start: false,
        tray_mode: false,
        changelog_seen: String::new(),
        changelog_auto_done: false,
        changelog_scroll_pending: false,
        changelog_scroll_frames: 0,
    })
}

// Keep these tests under a shared filter: the whole app module exceeds the
// targeted-run budget. started=true in popup() avoids startup network checks.
#[test]
fn status_separation_startup_defaults() {
    let (status, update_status) = startup_statuses(None, None, || {
        panic!("tray hint must not be queried without a tray error")
    });
    assert_eq!(
        status,
        "Chưa kết nối. Token cần data.read + data.events + zalo.act."
    );
    assert_eq!(update_status, "Chưa kiểm tra cập nhật");
}

#[test]
fn status_separation_startup_cleanup_error_only_updates_update_status() {
    let (status, update_status) = startup_statuses(Some("cleanup fixture"), None, || {
        panic!("tray hint must not be queried without a tray error")
    });
    assert_eq!(
        status,
        "Chưa kết nối. Token cần data.read + data.events + zalo.act."
    );
    assert_eq!(
        update_status,
        "Không thể dọn bản cập nhật cũ: cleanup fixture"
    );
}

#[test]
fn status_separation_startup_tray_error_preserves_update_default() {
    let (status, update_status) = startup_statuses(None, Some("tray fixture"), || {
        "tray hint fixture".to_string()
    });
    assert_eq!(
        status,
        "App vẫn chạy nhưng không có biểu tượng khay (tray fixture). tray hint fixture"
    );
    assert_eq!(update_status, "Chưa kiểm tra cập nhật");
}

#[test]
fn status_separation_startup_cleanup_and_tray_errors_remain_independent() {
    let (status, update_status) =
        startup_statuses(Some("cleanup fixture"), Some("tray fixture"), || {
            "tray hint fixture".to_string()
        });
    assert_eq!(
        status,
        "App vẫn chạy nhưng không có biểu tượng khay (tray fixture). tray hint fixture"
    );
    assert_eq!(
        update_status,
        "Không thể dọn bản cập nhật cũ: cleanup fixture"
    );
}

#[test]
fn status_separation_update_events_preserve_connection_status() {
    let release = update::Release {
        tag_name: "v99.0.0".to_string(),
        assets: Vec::new(),
    };
    for (event, expected, clears_pending, quits) in [
        (
            UpdateEvent::Checking,
            "Đang kiểm tra cập nhật…",
            false,
            false,
        ),
        (
            UpdateEvent::Available("v99.0.0".to_string()),
            "Có bản cập nhật v99.0.0; bấm Cập nhật để cài.",
            false,
            false,
        ),
        (
            UpdateEvent::Downloading,
            "Đang tải bản cập nhật…",
            false,
            false,
        ),
        (
            UpdateEvent::Installing,
            "Đang cài cập nhật và chuẩn bị khởi động lại…",
            false,
            false,
        ),
        (
            UpdateEvent::RestartRequired,
            "Đã cài cập nhật; đang khởi động lại…",
            true,
            true,
        ),
        (
            UpdateEvent::NoUpdate,
            "Đã kiểm tra: app đang ở bản mới nhất.",
            true,
            false,
        ),
        (
            UpdateEvent::Error("fixture error".to_string()),
            "Cập nhật lỗi: fixture error",
            false,
            false,
        ),
    ] {
        let mut app = popup().0;
        app.status = "Đã kết nối — đang nhận tin nhắn…".to_string();
        assert_eq!(app.update_status, "Chưa kiểm tra cập nhật");
        app.pending_update = Some(release.clone());
        app.bus.push(AppMsg::Update(event));
        cpui::doctest::update(|control| app.update(control));
        assert_eq!(app.status, "Đã kết nối — đang nhận tin nhắn…");
        assert_eq!(app.update_status, expected);
        assert_eq!(app.pending_update.is_none(), clears_pending);
        assert_eq!(app.want_quit, quits);
    }

    let mut app = popup().0;
    app.status = "Kết nối dừng: fixture".to_string();
    app.update_status = "Có bản cập nhật v99.0.0; bấm Cập nhật để cài.".to_string();
    app.bus.push(AppMsg::UpdateReady(release.clone()));
    cpui::doctest::update(|control| app.update(control));
    assert_eq!(app.status, "Kết nối dừng: fixture");
    assert_eq!(
        app.update_status,
        "Có bản cập nhật v99.0.0; bấm Cập nhật để cài."
    );
    assert_eq!(app.pending_update, Some(release));
    assert!(!app.want_quit, "discovering a release must not install it");
}

#[test]
fn status_separation_connection_events_preserve_update_status() {
    let mut app = popup().0;
    app.epoch = 7;
    app.update_status = "Đang tải bản cập nhật…".to_string();
    for (msg, expected) in [
        (AppMsg::Status(7, "Đã kết nối".to_string()), "Đã kết nối"),
        (
            AppMsg::Status(6, "obsolete connection".to_string()),
            "Đã kết nối",
        ),
        (
            AppMsg::StatusLine("Thông báo kết nối".to_string()),
            "Thông báo kết nối",
        ),
        (
            AppMsg::RunEnded(6, Some(failure("STALE", "obsolete"))),
            "Thông báo kết nối",
        ),
    ] {
        app.bus.push(msg);
        cpui::doctest::update(|control| app.update(control));
        assert_eq!(app.status, expected);
        assert_eq!(app.update_status, "Đang tải bản cập nhật…");
    }
    app.bus.push(AppMsg::RunEnded(
        7,
        Some(failure("NO_CONN", "fixture disconnect")),
    ));
    cpui::doctest::update(|control| app.update(control));
    assert!(app.status.starts_with("Kết nối dừng: "));
    assert!(app.status.contains("fixture disconnect"));
    assert_eq!(app.update_status, "Đang tải bản cập nhật…");

    app.disconnect(true);
    assert_eq!(app.status, "Đã ngắt kết nối. Bấm Kết nối để kết nối lại.");
    assert_eq!(app.update_status, "Đang tải bản cập nhật…");
    // Empty-token validation exercises connect() without starting a session.
    app.connect();
    assert_eq!(app.status, "Nhập Bearer token để kết nối.");
    assert_eq!(app.update_status, "Đang tải bản cập nhật…");
}

fn static_context() -> Context {
    let mut theme = dark_theme();
    theme.motion = 0.0;
    Context::new(theme)
}

/// Let last-frame measurements and native size requests settle, as the real
/// window runner does. Keep the same Context so widget IDs/layout survive.
fn settle(app: &mut Popup, context: &mut Context) -> Offscreen {
    #[cfg(not(windows))]
    {
        app.0.monitor = winutil::OFFSCREEN_MONITOR.into();
    }
    // A click may already have emitted the resize request. Keep that native
    // window size when settling the next frames rather than reverting to 240.
    let mut size = if app.0.popup_size.0 > 0.0 {
        app.0.popup_size
    } else {
        (380.0, 240.0)
    };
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
    // filterui batches publish immutable PNGs: never let a later batch
    // overwrite an earlier batch's artifact (the filterui-c baseline was
    // overwritten this way in filterui-d; fixed in filterui-e). The
    // guard stays pinned to the batch that owns the live render test:
    // filterui-e allowed only filterui-e-*; filterui-f replaces it and
    // allows only filterui-f-* (earlier artifacts stay immutable).
    // filterui-g replaces it again: only filterui-g-* may be written.
    // unfit-b (supersedes unfit-a's test, which only compiled in the
    // Windows bin) adds unfit-b-* render artifacts via the Linux
    // toast_headless harness; unfit-a-* stays blocked like other
    // previous batches, never widened.
    if name.starts_with("filterui-") && !name.starts_with("filterui-g-") && !name.starts_with("unfit-a-") {
        panic!("render harness must not write previous-batch artifact {name}");
    }
    if name.starts_with("unfit-a-") {
        panic!("render harness must not write previous-batch artifact {name}");
    }
    let image = target.snapshot();
    let path = PathBuf::from(&dir).join(name);
    std::fs::create_dir_all(&dir).unwrap();
    if path.extension().is_some_and(|ext| ext == "png") {
        // PNG: RGBA, top-down, via the `image` crate (already a dep).
        let rgba: Vec<u8> = image.pixels.iter().flat_map(|&px| {
            let a = ((px >> 24) & 0xFF) as u8;
            let r = ((px >> 16) & 0xFF) as u8;
            let g = ((px >> 8) & 0xFF) as u8;
            let b = (px & 0xFF) as u8;
            // BGRA → RGBA
            [b, g, r, a]
        }).collect();
        let img = image::RgbaImage::from_vec(image.width, image.height, rgba).unwrap();
        img.save(&path).unwrap();
    } else {
        // BMP fallback (existing behaviour).
        let bytes = image.width * image.height * 4;
        let mut bmp = Vec::new();
        bmp.extend_from_slice(b"BM");
        bmp.extend_from_slice(&(54 + bytes).to_le_bytes());
        bmp.extend_from_slice(&[0; 4]);
        bmp.extend_from_slice(&54u32.to_le_bytes());
        bmp.extend_from_slice(&40u32.to_le_bytes());
        bmp.extend_from_slice(&(image.width as i32).to_le_bytes());
        bmp.extend_from_slice(&((-(image.height as i32))).to_le_bytes());
        bmp.extend_from_slice(&1u16.to_le_bytes());
        bmp.extend_from_slice(&32u16.to_le_bytes());
        bmp.extend_from_slice(&[0; 24]);
        for pixel in &image.pixels {
            bmp.extend_from_slice(&pixel.to_le_bytes());
        }
        std::fs::write(&path, bmp).unwrap();
    }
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
    for label in [">", "Trả lời", "Thu nhỏ"] {
        assert!(!tree.nodes.iter().any(|(_, n)| n.label() == Some(label)));
    }
    let demo = "Type a reply to test the popup input. This demo never sends a network request.";
    // Decision A exposes the painted, explicitly wrapped preview, not a hidden full value.
    let previews: Vec<_> = tree.nodes.iter().filter_map(|(_, n)| n.value())
        .filter(|value| value.starts_with("Type a reply"))
        .collect();
    assert_eq!(previews.len(), 2, "both compact cards need a message preview");
    for preview in previews {
        assert!(preview.lines().count() <= 3, "compact preview is too tall: {preview}");
        let text = preview.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(demo.starts_with(text.trim_end_matches("...")), "unexpected preview: {preview}");
    }
    assert_eq!(
        tree.nodes
            .iter()
            .filter(|(_, n)| n.value() == Some(demo))
            .count(),
        0,
        "compact cards must not expose a hidden full-message value"
    );
    let controls: Vec<_> = tree
        .nodes
        .iter()
        .filter(|(_, n)| n.label() == Some("✕"))
        .collect();
    assert_eq!(controls.len(), 2, "both cards need a visible close button");
    for (_, control) in controls {
        let bounds = control.bounds().unwrap();
        assert!(
            bounds.y0 >= 6.0 && bounds.y1 <= f64::from(app.0.popup_size.1 - 6.0),
            "close is clipped: {bounds:?}"
        );
    }
    println!(
        "two demos: {:?}, bright pixels upper={upper} lower={lower}",
        app.0.popup_size
    );
}

#[test]
fn dismiss_all_visibility_tracks_live_conversation_count() {
    let mut single = popup();
    single.0.popup_mgr.show_demo();
    let mut context = static_context();
    settle(&mut single, &mut context);
    assert!(!context
        .accessibility()
        .nodes
        .iter()
        .any(|(_, n)| n.label() == Some("Tắt hết")));

    let mut grouped = popup();
    grouped.0.popup_mgr.add(Message::display_only(
        "acct", "room", "Chat", "Alice", "first", "1", true, 0,
    ));
    grouped.0.popup_mgr.add(Message::display_only(
        "acct", "room", "Chat", "Bob", "second", "2", true, 1,
    ));
    assert_eq!(grouped.0.popup_mgr.snapshot().len(), 1);
    assert_eq!(grouped.0.popup_mgr.snapshot()[0].messages.len(), 2);
    let mut context = static_context();
    settle(&mut grouped, &mut context);
    assert!(!context
        .accessibility()
        .nodes
        .iter()
        .any(|(_, n)| n.label() == Some("Tắt hết")));

    let mut context = static_context();
    settle(&mut single, &mut context);
    let single_height = single.0.popup_size.1;
    let second = single.0.popup_mgr.show_demo();
    settle(&mut single, &mut context);
    assert!(context
        .accessibility()
        .nodes
        .iter()
        .any(|(_, n)| n.label() == Some("Tắt hết")));
    single.0.popup_mgr.dismiss(second);
    settle(&mut single, &mut context);
    assert!(!context
        .accessibility()
        .nodes
        .iter()
        .any(|(_, n)| n.label() == Some("Tắt hết")));
    assert_eq!(
        single.0.popup_size.1, single_height,
        "footer slot stays reserved"
    );

    let mut overflow_only = popup();
    let ids: Vec<_> = (0..6)
        .map(|_| overflow_only.0.popup_mgr.show_demo())
        .collect();
    for id in &ids[1..5] {
        overflow_only.0.popup_mgr.dismiss(*id);
    }
    assert_eq!(overflow_only.0.popup_mgr.snapshot().len(), 1);
    assert_eq!(overflow_only.0.popup_mgr.overflow(), 1);
    let mut context = static_context();
    settle(&mut overflow_only, &mut context);
    let tree = context.accessibility();
    assert!(tree
        .nodes
        .iter()
        .any(|(_, n)| n.label() == Some("+1 thẻ ngoài stack — mở app")));
    assert!(!tree.nodes.iter().any(|(_, n)| n.label() == Some("Tắt hết")));
}

#[test]
fn dismiss_all_keeps_sending_card_visible_and_preserves_its_draft_and_quote() {
    let mut app = popup();
    let mut sending = Message::display_only(
        "acct",
        "sending-room",
        "Chat",
        "Alice",
        "sending body",
        "sending",
        true,
        0,
    );
    sending.msg_id = "sending".into();
    sending.cli_msg_id = "client-sending".into();
    sending.owner_uid = "sender".into();
    sending.quote_content = sending.text.clone();
    sending.quote_msg_type = Some(1);
    sending.quote_ts = "1795970058546".into();
    let sending_id = app.0.popup_mgr.add(sending.clone());
    let mut quote_target = sending.clone();
    quote_target.message_id = "quote-target".into();
    quote_target.msg_id = "quote-target".into();
    quote_target.cli_msg_id = "client-quote-target".into();
    quote_target.text = "quoted body".into();
    quote_target.quote_content = quote_target.text.clone();
    assert_eq!(app.0.popup_mgr.add(quote_target.clone()), sending_id);
    let draft = "  preserve this draft  ";
    app.0.popup_mgr.set_draft(sending_id, draft);
    app.0.popup_mgr.set_quote_message(sending_id, &quote_target);
    assert!(app.0.popup_mgr.begin_send(sending_id).is_some());

    for (conversation, text, message_id) in [
        ("idle-room-a", "idle one", "idle-a"),
        ("idle-room-b", "idle two", "idle-b"),
    ] {
        app.0.popup_mgr.add(Message::display_only(
            "acct",
            conversation,
            "Chat",
            "Bob",
            text,
            message_id,
            false,
            0,
        ));
    }
    assert_eq!(app.0.popup_mgr.snapshot().len(), 3);

    let mut context = static_context();
    let mut target = settle(&mut app, &mut context);
    assert!(context
        .accessibility()
        .nodes
        .iter()
        .any(|(_, node)| node.label() == Some("Tắt hết")));
    click_label(&mut app, &mut context, &mut target, "Tắt hết");
    let _ = settle(&mut app, &mut context);

    let cards = app.0.popup_mgr.snapshot();
    assert_eq!(cards.len(), 1);
    assert_eq!(cards[0].id, sending_id);
    assert_eq!(cards[0].status, CardStatus::Sending);
    assert_eq!(cards[0].draft, draft);
    assert!(cards[0].quoted);
    assert_eq!(cards[0].quote_message(), &quote_target);
    assert_eq!(app.0.toasts.items.len(), 1);
    assert_eq!(app.0.toasts.items[0].card.id, sending_id);
    assert!(!context
        .accessibility()
        .nodes
        .iter()
        .any(|(_, node)| node.label() == Some("Tắt hết")));
    drop(target);
}

#[test]
fn dismiss_all_keeps_sending_card_through_send_success_and_119_failure() {
    for fail_send in [false, true] {
        let (started_tx, started_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        let release_rx = Mutex::new(release_rx);
        let reply: zrust_notify_cpui::cards::QuoteSendFunc = Arc::new(move |_, _, _, quoted| {
            assert!(quoted);
            started_tx.send(()).unwrap();
            release_rx
                .lock()
                .unwrap()
                .recv_timeout(Duration::from_secs(5))
                .unwrap();
            if fail_send {
                Err(failure(
                    "API_ERROR",
                    "API_ERROR: 119 nguyên văn\nDòng hai  ",
                ))
            } else {
                Ok(())
            }
        });
        let mgr = Arc::new(Manager::with_actions(Some(reply), None));
        mgr.set_defer_completion(true);
        let mut app = popup();
        app.0.popup_mgr = mgr.clone();

        let mut sending = Message::display_only(
            "acct",
            "sending-room",
            "Chat",
            "Alice",
            "sending body",
            "sending",
            false,
            0,
        );
        sending.msg_id = "sending".into();
        sending.cli_msg_id = "client-sending".into();
        sending.owner_uid = "sender".into();
        sending.quote_content = sending.text.clone();
        sending.quote_msg_type = Some(1);
        sending.quote_ts = "1795970058546".into();
        let sending_id = mgr.add(sending.clone());
        let mut quote_target = sending.clone();
        quote_target.message_id = "quote-target".into();
        quote_target.msg_id = "quote-target".into();
        quote_target.cli_msg_id = "client-quote-target".into();
        quote_target.text = "quoted body".into();
        quote_target.quote_content = quote_target.text.clone();
        assert_eq!(mgr.add(quote_target.clone()), sending_id);
        let draft = "  preserve this draft  ";
        mgr.set_draft(sending_id, draft);
        mgr.set_quote_message(sending_id, &quote_target);
        for (conversation, text, message_id) in [
            ("idle-room-a", "idle one", "idle-a"),
            ("idle-room-b", "idle two", "idle-b"),
        ] {
            mgr.add(Message::display_only(
                "acct",
                conversation,
                "Chat",
                "Bob",
                text,
                message_id,
                false,
                0,
            ));
        }
        app.0.toasts.sync(&mgr.snapshot(), Instant::now(), false);
        let mut context = static_context();
        let mut target = settle(&mut app, &mut context);
        open_popup_reply(&mut app, &mut context, &mut target, sending_id, 1);
        click_label(&mut app, &mut context, &mut target, ">");
        started_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        target = settle(&mut app, &mut context);
        click_label(&mut app, &mut context, &mut target, "Tắt hết");
        let _ = settle(&mut app, &mut context);

        let cards = mgr.snapshot();
        assert_eq!(cards.len(), 1);
        assert_eq!(cards[0].id, sending_id);
        assert_eq!(cards[0].status, CardStatus::Sending);
        assert_eq!(cards[0].draft, draft);
        assert!(cards[0].quoted);
        assert_eq!(cards[0].quote_message(), &quote_target);
        assert_eq!(app.0.toasts.items.len(), 1);

        release_tx.send(()).unwrap();
        let deadline = Instant::now() + Duration::from_secs(2);
        if fail_send {
            while mgr.snapshot()[0].status == CardStatus::Sending && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(1));
            }
            assert_eq!(mgr.snapshot()[0].status, CardStatus::Failed);
            target = settle(&mut app, &mut context);
            let card = &mgr.snapshot()[0];
            assert_eq!(card.draft, draft);
            assert!(card.quoted);
            assert_eq!(card.quote_message(), &quote_target);
            assert_eq!(card.err, "API_ERROR: 119 nguyên văn\nDòng hai  ");
            assert!(!app.0.composer_open.contains(&sending_id));
            open_popup_reply(&mut app, &mut context, &mut target, sending_id, 1);
            assert_static_text(&context.accessibility(), &card.err);
        } else {
            while mgr.snapshot()[0].status == CardStatus::Sending && Instant::now() < deadline {
                let _ = settle(&mut app, &mut context);
                std::thread::sleep(Duration::from_millis(1));
            }
            target = settle(&mut app, &mut context);
            let card = &mgr.snapshot()[0];
            assert_eq!(card.status, CardStatus::Succeeded);
            assert!(card.draft.is_empty());
            assert!(card.quoted);
            assert_eq!(card.quote_message(), &quote_target);
        }
        drop(target);
    }
}

#[test]
fn single_toast_keeps_the_same_desktop_anchor_when_dismiss_all_is_hidden() {
    for button_height in [32.0, 48.0] {
        let mut app = popup();
        app.0.popup_mgr.show_demo();
        let mut theme = dark_theme();
        theme.motion = 0.0;
        theme.control_height = button_height;
        let mut context = Context::new(theme);
        let desktop_bottom = |app: &Popup, target: &Offscreen| {
            let image = target.snapshot();
            let width = image.width as usize;
            let card_bottom = (0..image.height as usize)
                .rfind(|&y| image.pixels[y * width + width / 2] >> 24 > 200)
                .unwrap()
                + 1;
            (app.0.popup_pos.1 + card_bottom as f32, card_bottom)
        };
        let single = settle(&mut app, &mut context);
        let (single_bottom, card_bottom) = desktop_bottom(&app, &single);
        let image = single.snapshot();
        assert!(
            image.pixels[(card_bottom + 1) * image.width as usize..]
                .iter()
                .all(|pixel| pixel >> 24 == 0),
            "hidden footer must stay transparent"
        );

        let second = app.0.popup_mgr.show_demo();
        let multiple = settle(&mut app, &mut context);
        let (multiple_bottom, _) = desktop_bottom(&app, &multiple);
        assert!((single_bottom - multiple_bottom).abs() <= 1.0,
            "hiding Tắt hết moved the toast: single={single_bottom}, multiple={multiple_bottom}, control_height={button_height}");
        let work_bottom = winutil::work_area(&app.0.monitor).unwrap().3 as f32;
        let clearance = 6.0 + button_height + 6.0 + button_height * 1.5 + 42.0;
        assert!((single_bottom - (work_bottom - clearance)).abs() <= 1.0);

        app.0.popup_mgr.dismiss(second);
        let single_again = settle(&mut app, &mut context);
        let (restored_bottom, _) = desktop_bottom(&app, &single_again);
        assert!((single_bottom - restored_bottom).abs() <= 1.0);
        assert!(!context
            .accessibility()
            .nodes
            .iter()
            .any(|(_, n)| n.label() == Some("Tắt hết")));
    }
}

#[test]
fn dismiss_all_hides_while_the_second_card_is_exiting() {
    let start = Instant::now();
    let mut popup = popup();
    let exiting_id = popup.0.popup_mgr.show_demo();
    popup.0.popup_mgr.show_demo();
    popup
        .0
        .toasts
        .sync(&popup.0.popup_mgr.snapshot(), start, true);
    let mut app = TimedPopup {
        app: popup.0,
        now: start,
        motion: true,
    };
    let mut context = Context::new(dark_theme());
    let mut target = Offscreen::new_transparent(380.0, 600.0, 1.0).unwrap();
    for _ in 0..8 {
        timed_popup_frame(&mut app, &mut context, &mut target, start);
    }

    app.app.popup_mgr.dismiss(exiting_id);
    let leave = start + Duration::from_millis(50);
    timed_popup_frame(&mut app, &mut context, &mut target, leave);

    assert_eq!(app.app.popup_mgr.snapshot().len(), 1);
    assert!(app
        .app
        .toasts
        .items
        .iter()
        .any(|toast| toast.card.id == exiting_id && toast.exit.is_some()));
    assert!(!context
        .accessibility()
        .nodes
        .iter()
        .any(|(_, n)| n.label() == Some("Tắt hết")));
}

#[test]
fn dismiss_all_hide_releases_bulk_hover_and_restores_remaining_toast() {
    let start = Instant::now();
    let mut popup = popup();
    popup.0.popup_mgr.show_demo();
    popup.0.popup_mgr.show_demo();
    popup
        .0
        .toasts
        .sync(&popup.0.popup_mgr.snapshot(), start, true);
    let mut app = TimedPopup {
        app: popup.0,
        now: start,
        motion: true,
    };
    let mut context = Context::new(dark_theme());
    let mut target = Offscreen::new_transparent(380.0, 600.0, 1.0).unwrap();
    for _ in 0..8 {
        timed_popup_frame(&mut app, &mut context, &mut target, start);
    }
    let bounds = context
        .accessibility()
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
    for _ in 0..7 {
        timed_popup_frame(&mut app, &mut context, &mut target, start);
    }
    let id = app.app.popup_mgr.snapshot()[0].id;
    app.app.popup_mgr.dismiss(id);
    let leave = start + Duration::from_millis(50);
    timed_popup_frame(&mut app, &mut context, &mut target, leave);

    assert!(!context
        .accessibility()
        .nodes
        .iter()
        .any(|(_, n)| n.label() == Some("Tắt hết")));
    assert_eq!(
        app.app.toasts.restore_at(),
        Some(leave + toast::LEAVE_BRIGHT)
    );
    timed_popup_frame(
        &mut app,
        &mut context,
        &mut target,
        leave + toast::LEAVE_BRIGHT,
    );
    assert!(!app.app.toasts.highlighted());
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
    for label in ["+1 thẻ ngoài stack — mở app", "Tắt hết"] {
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
    assert!(popup_options(None, 1.0).transparent);
    assert!(!popup_options(None, 1.0).focused);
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
fn popup_creation_options_already_anchor_the_hidden_window() {
    for (bounds, scale, expected) in [
        ((0, 0, 1920, 1080), 1.0, (1540.0, 840.0)),
        ((0, 0, 1920, 1080), 1.25, (1156.0, 624.0)),
        ((-1920, -200, 0, 880), 2.0, (-380.0, 200.0)),
        ((1920, 100, 4480, 1540), 2.0, (1860.0, 530.0)),
        ((0, 0, 320, 200), 1.0, (0.0, 0.0)),
    ] {
        let options = popup_options(Some(bounds), scale);
        assert_eq!(options.position, Some(expected));
        assert!(options.transparent && options.click_through && options.always_on_top);
        assert!(!options.focused && !options.decorations && !options.resizable);
    }
    assert_eq!(popup_options(None, 1.0).position, None);
}

#[test]
fn first_popup_paint_waits_for_native_position_and_size() {
    for (scale, motion) in [(1.0, false), (1.25, true), (2.0, false)] {
        let mut app = popup();
        // The offscreen harness resolves a work area only for the opt-in fake
        // display; the real Windows helper falls back to the primary monitor.
        // This test checks native placement/click-through before the first paint.
        #[cfg(not(windows))]
        {
            app.0.monitor = winutil::OFFSCREEN_MONITOR.into();
        }
        app.0.popup_mgr.show_demo();
        let mut theme = dark_theme();
        theme.motion = if motion { 1.0 } else { 0.0 };
        let mut context = Context::new(theme);
        // Report the HWND's initial position, keeping native feedback delayed
        // even if CPUI builds the UI several times within a single frame.
        context.set_window_position(Some((160.0, 80.0)));
        let mut target = Offscreen::new_transparent(380.0, 240.0, scale).unwrap();
        let now = Instant::now();
        for frame in 0..3 {
            context.input.time = Some(now + Duration::from_millis(frame * 16));
            let output = context.frame(&mut target, &mut app);
            assert!(!output.focus_window);
            assert_eq!(output.click_through, Some(true));
            assert!(
                target
                    .snapshot()
                    .pixels
                    .iter()
                    .all(|pixel| pixel >> 24 == 0),
                "popup painted before native placement at scale {scale}, frame {frame}"
            );
        }
        assert!(app.0.popup_size.0 > 0.0);
        // Position alone is not enough: the old 240px surface would still move
        // its footer when the measured size is applied after presentation.
        context.set_window_position(Some(app.0.popup_pos));
        context.frame(&mut target, &mut app);
        assert!(target
            .snapshot()
            .pixels
            .iter()
            .all(|pixel| pixel >> 24 == 0));

        let mut painted = false;
        for frame in 3..12 {
            let size = app.0.popup_size;
            let pos = app.0.popup_pos;
            context.set_window_position(Some(pos));
            target = Offscreen::new_transparent(size.0, size.1, scale).unwrap();
            context.input.time = Some(now + Duration::from_millis(frame * 16));
            let output = context.frame(&mut target, &mut app);
            assert!(!output.focus_window);
            if target.snapshot().pixels.iter().any(|pixel| pixel >> 24 > 0) {
                assert_eq!(output.click_through, Some(false));
                let (_, expected) =
                    toast::geometry(winutil::work_area(&app.0.monitor).unwrap(), scale, size.1);
                assert!((pos.0 - expected.0).abs() <= 1.0 / scale);
                assert!((pos.1 - expected.1).abs() <= 1.0 / scale);
                painted = true;
                break;
            }
        }
        assert!(painted, "popup never appeared at scale {scale}");
        // Once shown, a new arrival/resize must not hide the existing stack.
        app.0.popup_mgr.show_demo();
        context.frame(&mut target, &mut app);
        assert!(target.snapshot().pixels.iter().any(|pixel| pixel >> 24 > 0));
    }
}

#[test]
fn reopened_popup_waits_for_placement_after_empty_stack_or_close() {
    for close_requested in [false, true] {
        let mut app = popup();
        app.0.popup_mgr.show_demo();
        settle(&mut app, &mut static_context());
        assert!(app.0.popup_ready);
        if close_requested {
            assert!(app.0.close_requested(popup_window()));
        } else {
            app.0.popup_mgr.clear();
            let mut target = Offscreen::new_transparent(380.0, 240.0, 1.0).unwrap();
            assert!(static_context().frame(&mut target, &mut app).close_window);
        }
        assert!(!app.0.popup_open);
        assert!(!app.0.popup_ready);
        app.0.popup_mgr.show_demo();
        cpui::doctest::update(|control| app.0.update(control));
        assert!(app.0.popup_open);
        assert!(!app.0.popup_ready);
        assert_eq!(app.0.popup_size, (0.0, 0.0));
        let id = app.0.popup_mgr.snapshot()[0].id;
        app.0.popup_mgr.set_draft(id, "giữ nháp khi chờ vị trí");
        let mut context = static_context();
        context.set_window_position(Some((-1600.0, 80.0)));
        let mut target = Offscreen::new_transparent(380.0, 240.0, 1.0).unwrap();
        context.frame(&mut target, &mut app);
        assert!(target
            .snapshot()
            .pixels
            .iter()
            .all(|pixel| pixel >> 24 == 0));
        for _ in 0..8 {
            context.set_window_position(Some(app.0.popup_pos));
            target =
                Offscreen::new_transparent(app.0.popup_size.0, app.0.popup_size.1, 1.0).unwrap();
            context.frame(&mut target, &mut app);
        }
        assert!(app.0.popup_ready);
        assert!(target.snapshot().pixels.iter().any(|pixel| pixel >> 24 > 0));
        assert_eq!(
            app.0.popup_mgr.snapshot()[0].draft,
            "giữ nháp khi chờ vị trí"
        );
    }
}

#[test]
fn toast_stack_leaves_button_scaled_clearance_without_moving_footer() {
    for button_height in [32.0, 48.0] {
        let mut app = popup();
        app.0.popup_mgr.show_demo();
        app.0.popup_mgr.show_demo();
        let mut theme = dark_theme();
        theme.motion = 0.0;
        theme.control_height = button_height;
        let mut context = Context::new(theme);
        let target = settle(&mut app, &mut context);
        let tree = context.accessibility();
        let footer = tree
            .nodes
            .iter()
            .find(|(_, n)| n.label() == Some("Tắt hết"))
            .unwrap()
            .1
            .bounds()
            .unwrap();
        assert_eq!(footer.y1 - footer.y0, f64::from(button_height));
        assert_eq!(footer.y1, f64::from(app.0.popup_size.1 - 6.0));
        let bounds = winutil::work_area(&app.0.monitor).unwrap();
        assert!(
            (f64::from(app.0.popup_pos.1) + footer.y1 - f64::from(bounds.3 - 6)).abs() <= 0.5,
            "footer moved away from its desktop anchor: {footer:?}"
        );
        let image = target.snapshot();
        let width = image.width as usize;
        let card_bottom = (0..image.height as usize)
            .rfind(|&y| image.pixels[y * width + width / 2] >> 24 > 200)
            .unwrap()
            + 1;
        assert!(
            (footer.y0 - card_bottom as f64 - (6.0 + f64::from(button_height) * 1.5 + 42.0))
                .abs()
                <= 1.0,
            "stack clearance does not follow button height: bottom={card_bottom}, footer={footer:?}"
        );
        assert!(
            image.pixels[(card_bottom + 16) * width..footer.y0 as usize * width]
                .iter()
                .all(|pixel| pixel >> 24 == 0)
        );
        save_render(
            &target,
            &format!("toast-stack-clearance-{button_height}.bmp"),
        );
    }
}

#[test]
fn geometry_anchors_to_the_last_work_area_pixel_at_every_scale() {
    for bounds in [
        (0, 0, 1920, 1080),
        (-1920, -200, 0, 880),
        (1920, 100, 4480, 1540),
    ] {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            for content_height in [1.0, 240.0, 3000.0] {
                let ((width, height), (x, y)) = toast::geometry(bounds, scale, content_height);
                assert!(((x + width) * scale - bounds.2 as f32).abs() <= 0.001);
                assert!(((y + height) * scale - bounds.3 as f32).abs() <= 0.001);
                assert!(x * scale >= bounds.0 as f32 - 0.001);
                assert!(y * scale >= bounds.1 as f32 - 0.001);
            }
        }
    }
}

#[test]
fn geometry_fits_content_without_a_seventy_percent_cap_or_blank_minimum() {
    let (size, pos) = toast::geometry((0, 0, 1920, 1080), 1.0, 900.0);
    assert_eq!(size, (380.0, 900.0));
    assert_eq!(pos, (1540.0, 180.0));
    assert_eq!(toast::geometry((0, 0, 1920, 1080), 1.0, 40.0).0 .1, 40.0);
    assert_eq!(
        toast::geometry((-1920, 0, 0, 1080), 1.0, 3000.0).0 .1,
        1080.0
    );
    let (size, pos) = toast::geometry((0, 0, 640, 480), 2.0, 900.0);
    assert_eq!(size, (320.0, 240.0));
    assert_eq!(pos, (0.0, 0.0));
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
        !multiline.0.toasts.items[0].expanded,
        "compact must remain collapsed"
    );
    let multiline_height = multiline.0.popup_size.1;
    assert!(
        multiline_height > short_height + 20.0 && multiline_height < short_height + 60.0,
        "only three measured lines should grow: short={short_height}, multiline={multiline_height}"
    );
    assert!(context
        .accessibility()
        .nodes
        .iter()
        .any(|(_, n)| n.value() == Some("a\nb\nc...")));
    assert_eq!(
        multiline.0.popup_mgr.snapshot()[0].message.text,
        "a\nb\nc\nd\ne\nf\ng\nh"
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
fn compact_idle_deadlines_restore_on_hover_and_hold_expanded_cards_bright() {
    let mgr = Manager::new(None);
    mgr.show_demo();
    let now = Instant::now();
    let mut stack = ToastStack::default();
    stack.sync(&mgr.snapshot(), now, false);
    let toast = &mut stack.items[0];
    let arrival_end = now + toast::ARRIVAL_BRIGHT;
    assert!(!toast.dimmed(arrival_end - Duration::from_millis(1)));
    assert!(toast.dimmed(arrival_end));

    toast.interact(true, false, arrival_end);
    assert!(toast.dim_at.is_none());
    assert!(!toast.dimmed(arrival_end + Duration::from_secs(60)));
    let leave = arrival_end + Duration::from_secs(1);
    toast.interact(false, false, leave);
    assert_eq!(toast.dim_at, Some(leave + toast::LEAVE_BRIGHT));
    toast.interact(false, false, leave + Duration::from_secs(1));
    assert!(!toast.dimmed(leave + toast::LEAVE_BRIGHT - Duration::from_millis(1)));
    assert!(toast.dimmed(leave + toast::LEAVE_BRIGHT));

    // Re-enter before the deadline, then start a fresh two seconds on leave.
    toast.interact(true, false, leave + Duration::from_secs(1));
    let leave_again = leave + Duration::from_secs(3);
    toast.interact(false, false, leave_again);
    assert!(!toast.dimmed(leave_again + Duration::from_secs(1)));
    assert!(toast.dimmed(leave_again + toast::LEAVE_BRIGHT));
    toast.expanded = true;
    toast.interact(false, false, leave_again);
    assert!(toast.dim_at.is_none());
    assert!(!toast.dimmed(leave_again + Duration::from_secs(60)));
    toast.expanded = false;
    toast.interact(false, false, leave_again);
    assert_eq!(toast.dim_at, Some(leave_again + toast::LEAVE_BRIGHT));
}

#[test]
fn arrivals_restart_only_their_toast_deadline_without_restarting_animation_or_drafts() {
    for motion in [false, true] {
        let mgr = Manager::new(None);
        let mut msg = Message::display_only("acct", "room", "Chat", "Alice", "body", "1", true, 0);
        let id = mgr.add(msg.clone());
        mgr.show_demo();
        let now = Instant::now();
        let mut stack = ToastStack::default();
        stack.sync(&mgr.snapshot(), now, motion);
        let deadline = stack.items[0].dim_at;
        let later = now + Duration::from_secs(8);
        mgr.set_draft(id, "keep draft");
        stack.sync(&mgr.snapshot(), later, motion);
        assert_eq!(stack.items[0].dim_at, deadline);
        assert!(stack.items.iter().all(|t| t.dimmed(later)));
        stack.items[0].compact_history_height = 42.0;
        msg.message_id = "2".into();
        assert_eq!(mgr.add(msg), id);
        stack.sync(&mgr.snapshot(), later, motion);
        assert!(!stack.items[0].dimmed(later));
        assert_eq!(stack.items[0].dim_at, Some(later + toast::ARRIVAL_BRIGHT));
        assert!(stack.items[0].dimmed(later + toast::ARRIVAL_BRIGHT));
        assert!(stack.items[1].dimmed(later));
        assert_eq!(stack.items[0].entered, now);
        assert_eq!(stack.items[0].card.draft, "keep draft");
        assert_eq!(stack.items[0].compact_history_height, 42.0);
        assert!(!stack.items[0].expanded);
    }
}

#[test]
fn idle_popup_paints_separate_surface_and_text_opacity_and_hover_restores_it() {
    let mut app = popup();
    app.0.popup_mgr.add(message("idle body"));
    let mut context = static_context();
    let mut target = settle(&mut app, &mut context);
    let size = app.0.popup_size;
    let image = target.snapshot();
    let normal_surface_alpha =
        image.pixels[12 * image.width as usize + image.width as usize / 2] >> 24;
    let tree = context.accessibility();
    let title = tree
        .nodes
        .iter()
        .find(|(_, n)| n.value() == Some("Thông báo"))
        .unwrap()
        .1
        .bounds()
        .unwrap();
    let close = tree
        .nodes
        .iter()
        .find(|(_, n)| n.label() == Some("✕"))
        .unwrap()
        .1
        .bounds()
        .unwrap();
    let output = context.frame(&mut target, &mut app);
    let wake = output.wake.expect("idle compact card needs a timed redraw");
    assert!(wake > Instant::now() + Duration::from_secs(6));
    assert!(!output.repaint, "deadline must not busy-loop frames");
    app.0.toasts.items[0].dim_at = Some(Instant::now() - Duration::from_secs(1));
    let output = context.frame(&mut target, &mut app);
    assert!(output.wake.is_none());
    let dim = target.snapshot();
    let surface = 12 * dim.width as usize + dim.width as usize / 2;
    assert_eq!(normal_surface_alpha, 255);
    let surface_alpha = dim.pixels[surface] >> 24;
    assert!(
        (25..=27).contains(&surface_alpha),
        "surface alpha={surface_alpha}"
    );
    let title_alpha = (title.y0.ceil() as usize..title.y1.floor() as usize)
        .flat_map(|y| {
            (title.x0.ceil() as usize..title.x1.floor() as usize)
                .map(move |x| y * dim.width as usize + x)
        })
        .map(|i| dim.pixels[i] >> 24)
        .max()
        .unwrap();
    // 50% text composited over a 10% surface gives 55% output alpha.
    assert!(
        (138..=142).contains(&title_alpha),
        "title alpha={title_alpha}"
    );
    assert_eq!(dim.pixels[0] >> 24, 0);
    assert_eq!(app.0.popup_size, (190.0, size.1));
    save_render(&target, "idle-dimmed-popup.bmp");

    // Hovering a child button must restore the entire card without expanding.
    context.input.pointer = Some((
        ((close.x0 + close.x1) / 2.0) as f32,
        ((close.y0 + close.y1) / 2.0) as f32,
    ));
    context.frame(&mut target, &mut app);
    assert!(app.0.toasts.items[0].dim_at.is_none());
    context.frame(&mut target, &mut app);
    assert_eq!(target.snapshot().pixels[surface] >> 24, 255);
    assert_eq!(app.0.popup_size, (380.0, size.1));
    assert!(!app.0.toasts.items[0].expanded);
    context.input.pointer = None;
    let output = context.frame(&mut target, &mut app);
    let at = app.0.toasts.items[0]
        .dim_at
        .expect("mouse leave arms dimming");
    assert!(at > Instant::now() + Duration::from_secs(1));
    assert!(at <= Instant::now() + toast::LEAVE_BRIGHT);
    assert!(output.wake.is_some());
    app.0.toasts.items[0].dim_at = Some(Instant::now() - Duration::from_secs(1));
    context.frame(&mut target, &mut app);
    assert_eq!(target.snapshot().pixels[surface] >> 24, surface_alpha);

    click_label(&mut app, &mut context, &mut target, "idle body");
    target = settle(&mut app, &mut context);
    assert!(app.0.toasts.items[0].expanded);
    context.input.pointer = None;
    context.frame(&mut target, &mut app);
    assert!(app.0.toasts.items[0].dim_at.is_none());
    assert_eq!(
        target.snapshot().pixels[12 * target.snapshot().width as usize + 190] >> 24,
        255
    );
    let id = app.0.toasts.items[0].card.id;
    open_popup_reply(&mut app, &mut context, &mut target, id, 0);
    context.input.text.push_str("draft stays clear");
    context.frame(&mut target, &mut app);
    assert_eq!(app.0.popup_mgr.snapshot()[0].draft, "draft stays clear");
    // RD-B: Escape dismisses only the composer; no floating text control.
    context.input.keys.push(cpui::Key::Escape);
    context.frame(&mut target, &mut app);
    target = settle(&mut app, &mut context);
    assert!(!app.0.composer_open.contains(&id));
    assert!(app.0.toasts.items[0].expanded);
    context.input.keys.push(cpui::Key::Escape);
    target = settle(&mut app, &mut context);
    context.input.pointer = None;
    let output = context.frame(&mut target, &mut app);
    assert!(!app.0.toasts.items[0].expanded);
    assert!(app.0.toasts.items[0].dim_at.is_some());
    assert!(output.wake.is_some());
    assert_eq!(app.0.popup_mgr.snapshot()[0].draft, "draft stays clear");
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

fn click_label(
    app: &mut Popup,
    context: &mut Context,
    target: &mut Offscreen,
    label: &str,
) -> [cpui::FrameOutput; 2] {
    let tree = context.accessibility();
    let bounds = tree
        .nodes
        .iter()
        .find(|(_, n)| n.label() == Some(label) || n.value() == Some(label))
        .unwrap_or_else(|| panic!(
            "missing {label}; hover={:?}; rows={:?}; history={:?}; actions={:?}; reaction_status={:?}",
            app.0.hover_row, app.0.message_rows, app.0.history_viewports,
            app.0.action_overlay_rects, app.0.popup_mgr.snapshot().iter()
                .map(|c| (c.id, c.react_status)).collect::<Vec<_>>()
        ))
        .1
        .bounds()
        .unwrap();
    context.input.pointer = Some((
        ((bounds.x0 + bounds.x1) / 2.0) as f32,
        ((bounds.y0 + bounds.y1) / 2.0) as f32,
    ));
    context.input.pressed = true;
    let pressed = context.frame(target, app);
    assert!(
        pressed.open_windows.is_empty(),
        "card controls cannot open another window"
    );
    context.input.released = true;
    let released = context.frame(target, app);
    assert!(
        released.open_windows.is_empty(),
        "card controls cannot open another window"
    );
    [pressed, released]
}

// Exercise the actual row action whenever a scenario needs an editable draft.
// Reading expansion alone deliberately cannot create or focus an input.
fn open_popup_reply(
    app: &mut Popup,
    context: &mut Context,
    target: &mut Offscreen,
    id: u64,
    index: usize,
) {
    let &(x, y, w, h) = app.0.message_rows.get(&(id, index)).expect("reply row");
    let &(_, vy, _, vh) = app.0.history_viewports.get(&id).expect("reply viewport");
    let top = y.max(vy);
    let bottom = (y + h).min(vy + vh);
    assert!(w > 0.0 && bottom > top, "reply row must intersect visible history");
    context.input.pointer = Some((x + 2.0, (top + bottom) / 2.0));
    for _ in 0..3 { context.frame(target, app); }
    click_label(app, context, target, "↶");
    // The normal-flow footer grows the native surface. Apply its size request
    // before targeting controls below the previously compact card's bottom.
    *target = settle(app, context);
    assert!(app.0.composer_open.contains(&id));
    let cards = app.0.popup_mgr.snapshot();
    let draft = &cards.iter().find(|card| card.id == id).expect("reply card").draft;
    assert!(context.accessibility().nodes.iter().any(|(_, node)| {
        node.role() == cpui::accesskit::Role::MultilineTextInput
            && if draft.is_empty() {
                node.placeholder() == Some("Trả lời…")
            } else {
                node.value() == Some(draft.as_str())
            }
    }), "reply must expose its native multiline editor and exact draft/placeholder");
}

#[test]
fn live_multiline_message_replays_paint_one_group_in_compact_and_expanded_toasts() {
    for expanded in [false, true] {
        let mut app = popup();
        let image = Message::display_only(
            "acct",
            "room",
            "Nội bộ PKD",
            "Mỹ Hạnh",
            "[Ảnh]",
            "image",
            true,
            0,
        );
        let id = app.0.popup_mgr.add(image.clone());
        let mut context = static_context();
        settle(&mut app, &mut context);
        app.0.toasts.items[0].expanded = expanded;
        app.0.popup_mgr.set_draft(id, "giữ nháp");
        app.0.editors.insert(id, "giữ nháp".into());
        let entered = app.0.toasts.items[0].entered;
        let text = "@Hữu Nam phiếu này bữa trước\nKế toán đã ra hóa đơn 8 kiện\nNhờ kho chỉnh lại còn 7 kiện";
        let msg = Message::display_only(
            "acct",
            "room",
            "Nội bộ PKD",
            "Mỹ Hạnh",
            text,
            "text",
            true,
            0,
        );
        assert_eq!(app.0.popup_mgr.add(msg.clone()), id);
        let mut target = settle(&mut app, &mut context);
        let size = app.0.popup_size;
        let pixels = target.snapshot().pixels.to_vec();
        let deadline = app.0.toasts.items[0].dim_at;
        let focus = context.accessibility().focus;
        let label = format!("Mỹ Hạnh: {text}");
        // An overlay reserves no text width: a three-line compact preview can
        // now equal the full message. Derive its exact expected value from the
        // retained text width, rather than requiring compact text to be cut.
        let fonts = cpui::FontSystem::new(&cpui::FontSet::default()).unwrap();
        let theme = dark_theme();
        let compact_label = toast::MessageBody::new(&msg).compact_lines(
            app.0.message_rows[&(id, 1)].2,
            &fonts,
            cpui::Font::ui(theme.font_size * theme.text_scale),
            3,
        ).text;
        let expected_label = if expanded { label.as_str() } else { compact_label.as_str() };
        for replay in [msg.clone(), image, msg.clone()] {
            assert_eq!(app.0.popup_mgr.add(replay), id);
            target = settle(&mut app, &mut context);
            let cards = app.0.popup_mgr.snapshot();
            assert_eq!(cards.len(), 1);
            assert_eq!(cards[0].message_count, 2);
            assert_eq!(cards[0].messages.len(), 2);
            assert_eq!(cards[0].message, msg);
            assert_eq!(app.0.toasts.items.len(), 1);
            assert_eq!(app.0.toasts.items[0].entered, entered);
            assert_eq!(app.0.toasts.items[0].dim_at, deadline);
            assert_eq!(app.0.toasts.items[0].expanded, expanded);
            assert_eq!(app.0.editors[&id], "giữ nháp");
            let tree = context.accessibility();
            assert_eq!(tree.focus, focus);
            assert_eq!(
                tree.nodes
                    .iter()
                    .filter(|(_, n)| n.value() == Some(expected_label))
                    .count(),
                1
            );
            if !expanded {
                assert_eq!(tree.nodes.iter().filter(|(_, n)| {
                    n.value().is_some_and(|value| value.starts_with("Mỹ Hạnh: @Hữu Nam"))
                }).count(), 1);
            }
            assert!(tree.nodes.iter().any(|(_, n)| n.value() == Some("2 tin")));
            assert_eq!(app.0.popup_size, size);
            assert_eq!(
                target.snapshot().pixels,
                pixels.as_slice(),
                "replay changed painted history"
            );
        }
        save_render(
            &target,
            if expanded {
                "live-replay-expanded.bmp"
            } else {
                "live-replay-compact.bmp"
            },
        );
        let mut genuinely_new = msg;
        genuinely_new.message_id = "another-text".into();
        app.0.popup_mgr.add(genuinely_new);
        settle(&mut app, &mut context);
        assert_eq!(app.0.popup_mgr.snapshot()[0].message_count, 3);
        assert_eq!(
            context
                .accessibility()
                .nodes
                .iter()
                .filter(|(_, n)| n.value() == Some(expected_label))
                .count(),
            2,
            "separate messages with the same text must remain separate"
        );
        if !expanded {
            assert_eq!(context.accessibility().nodes.iter().filter(|(_, n)| {
                n.value().is_some_and(|value| value.starts_with("Mỹ Hạnh: @Hữu Nam"))
            }).count(), 2, "separate messages must retain separate compact previews");
        }
    }
}

#[test]
fn rd_b_composer_footer_grows_beneath_unchanged_history_and_text() {
    // Keep the surface fixed. Only the footer/card may grow; the source
    // history and its text must not move, resize, or reflow.
    for width in [300.0, 380.0] {
        let mut app = popup();
        let first = Message::display_only(
            "acct", "room", "Group", "Alice",
            "first wrapped body with enough words to exercise the retained text width",
            "1", true, 0,
        );
        let id = app.0.popup_mgr.add(first);

        let mut context = static_context();
        let mut target = Offscreen::new_transparent(width, 720.0, 1.0).unwrap();
        for _ in 0..12 { context.frame(&mut target, &mut app); }
        let text_bounds = |context: &Context| {
            context.accessibility().nodes.iter().filter_map(|(_, node)| {
                let value = node.value()?;
                // Quote-chip text repeats the message but is footer content,
                // not a history label whose geometry must remain unchanged.
                (node.role() == cpui::accesskit::Role::Label
                    && value.starts_with("Alice: first wrapped body"))
                    .then(|| (value.to_owned(), node.bounds().unwrap()))
            }).collect::<Vec<_>>()
        };
        let baseline_text = text_bounds(&context);
        assert_eq!(baseline_text.len(), 1);
        let baseline_rows = app.0.message_rows.clone();
        let baseline_history = app.0.history_viewports.clone();
        let baseline_size = app.0.popup_size;
        let baseline_card = app.0.picker_card_rects[&id];
        hover_message_row(&mut app, &mut context, &mut target, id, 0);
        let row = app.0.message_rows[&(id, 0)];
        assert_eq!(app.0.popup_size, baseline_size);
        hover_label(&mut app, &mut context, &mut target, "↶");
        click_label(&mut app, &mut context, &mut target, "↶");
        assert!(context.accessibility().nodes.iter().any(|(_, node)| node.placeholder() == Some("Trả lời…")),
            "reply action should open the composer");
        for frame in 0..12 {
            context.frame(&mut target, &mut app);
            assert_eq!(text_bounds(&context), baseline_text, "composer moved text at width {width}, frame {frame}");
            assert_eq!(app.0.message_rows, baseline_rows, "composer moved rows at width {width}, frame {frame}");
            assert_eq!(app.0.history_viewports, baseline_history, "composer resized history at width {width}, frame {frame}");
            assert_eq!(app.0.popup_size.0, baseline_size.0, "composer changed popup width");
            assert!(app.0.picker_card_rects[&id].3 > baseline_card.3,
                "composer needs its own footer beneath history");
            let (_, hy, _, hh) = app.0.history_viewports[&id];
            let (_, fy, _, _) = app.0.composer_overlay_rects[&id];
            assert!(hy + hh <= fy + 1.0, "footer must never cover history");
            assert_eq!(app.0.message_rows[&(id, 0)], row);
        }
        context.input.text.push_str("footer draft");
        context.frame(&mut target, &mut app);
        assert_eq!(app.0.popup_mgr.snapshot().iter().find(|card| card.id == id).unwrap().draft, "footer draft");
    }
}

#[test]
fn body_click_reads_and_reply_updates_keep_composer_draft_focus_and_animation() {
    let mut app = popup();
    let mut msg =
        Message::display_only("acct", "room", "Group", "Alice", "first body", "1", true, 0);
    let id = app.0.popup_mgr.add(msg.clone());
    let mut context = static_context();
    let mut target = settle(&mut app, &mut context);
    let compact_height = app.0.popup_size.1;
    assert!(!app.0.toasts.items[0].expanded);
    let compact = context.accessibility();
    assert!(compact
        .nodes
        .iter()
        .any(|(_, n)| n.value() == Some("Alice: first body")));
    for label in [">", "Trả lời", "Thu nhỏ"] {
        assert!(!compact.nodes.iter().any(|(_, n)| n.label() == Some(label)));
    }
    click_label(&mut app, &mut context, &mut target, "Alice: first body");
    target = settle(&mut app, &mut context);
    assert!(app.0.toasts.items[0].expanded);
    assert!(!app.0.composer_open.contains(&id), "body click only opens reading");
    assert!(!context.accessibility().nodes.iter()
        .any(|(_, node)| node.placeholder() == Some("Trả lời…")));
    open_popup_reply(&mut app, &mut context, &mut target, id, 0);
    assert!(app.0.popup_size.1 > compact_height,
        "composer adds a footer without collapsing independent reading");
    let focus = context.accessibility().focus;
    context.input.text.push_str("nháp tiếng Việt");
    context.frame(&mut target, &mut app);
    assert_eq!(app.0.popup_mgr.snapshot()[0].draft, "nháp tiếng Việt");
    let entered = app.0.toasts.items[0].entered;
    msg.sender = "Bob".to_string();
    msg.text = "newest body".to_string();
    msg.message_id = "2".to_string();
    msg.timestamp = 1_700_000_000;
    assert_eq!(app.0.popup_mgr.add(msg), id);
    target = settle(&mut app, &mut context);
    assert_eq!(app.0.toasts.items.len(), 1);
    assert_eq!(app.0.toasts.items[0].entered, entered);
    assert_eq!(context.accessibility().focus, focus);
    assert_eq!(app.0.editors[&id], "nháp tiếng Việt");
    let tree = context.accessibility();
    let first = tree
        .nodes
        .iter()
        .position(|(_, n)| n.value() == Some("Alice: first body"))
        .unwrap();
    let second = tree
        .nodes
        .iter()
        .position(|(_, n)| n.value() == Some("Bob: newest body"))
        .unwrap();
    assert!(
        first < second,
        "expanded history must render both senders in receive order"
    );
    assert!(tree.nodes[first].1.bounds().unwrap().y1 <= tree.nodes[second].1.bounds().unwrap().y0);
    context.input.text.push('!');
    context.frame(&mut target, &mut app);
    assert_eq!(app.0.popup_mgr.snapshot()[0].draft, "nháp tiếng Việt!");
    // RD-B: Escape dismisses only the composer; no floating text control.
    context.input.keys.push(cpui::Key::Escape);
    context.frame(&mut target, &mut app);
    target = settle(&mut app, &mut context);
    assert!(!app.0.composer_open.contains(&id));
    assert!(app.0.toasts.items[0].expanded, "closing composer preserves reading");
    context.input.keys.push(cpui::Key::Escape);
    target = settle(&mut app, &mut context);
    assert!(!app.0.toasts.items[0].expanded);
    assert_eq!(app.0.editors[&id], "nháp tiếng Việt!");
    let compact = context.accessibility();
    for text in ["Alice: first body", "Bob: newest body"] {
        assert!(
            compact.nodes.iter().any(|(_, n)| n.value() == Some(text)),
            "collapsed grouped card lost {text}"
        );
    }
    assert!(!compact.nodes.iter().any(|(_, n)| n.label() == Some(">")));
    click_label(&mut app, &mut context, &mut target, "Bob: newest body");
    settle(&mut app, &mut context);
    assert!(app.0.toasts.items[0].expanded);
    assert_eq!(app.0.editors[&id], "nháp tiếng Việt!");
    let expanded = context.accessibility();
    assert!(expanded
        .nodes
        .iter()
        .any(|(_, n)| n.value() == Some("Alice: first body")));
}

#[test]
fn idle_one_line_preview_preserves_unicode_and_normal_three_line_mode() {
    struct Preview(toast::MessageBody, Option<usize>);
    impl App for Preview {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            self.0.render_lines(ui, self.1);
        }
    }
    let fonts = cpui::FontSystem::new(&cpui::FontSet::default()).unwrap();
    let theme = dark_theme();
    let font = cpui::Font::ui(theme.font_size);
    for text in [
        "one\ntwo\nthree\nfour".to_string(),
        "Tiếng Việt 👩‍💻 e\u{301} @Linh ".repeat(30),
        "漢字👩‍💻e\u{301}".repeat(50),
    ] {
        let msg = Message::display_only("", "", "", "Alice", &text, "", true, 0);
        let original = toast::MessageBody::new(&msg);
        for width in [84.0, 170.0, 348.0] {
            let preview = original.compact_lines(width, &fonts, font, 1);
            assert_eq!(preview.text.lines().count(), 1, "{}", preview.text);
            assert!(preview.text.ends_with("..."));
            let render = |clamp| {
                let mut app = Preview(preview.clone(), clamp);
                let mut context = static_context();
                let mut target = Offscreen::new_transparent(width, 100.0, 1.0).unwrap();
                for _ in 0..3 { context.frame(&mut target, &mut app); }
                target.snapshot().pixels.to_vec()
            };
            assert_eq!(render(Some(1)), render(None), "one-line preview rewrapped");
            assert_eq!(original.compact(width, &fonts, font).text.lines().count(), 3);
        }
        assert_eq!(msg.text, text);
    }
}

#[test]
fn toggleui_k_compact_images_keep_sender_and_cue_on_one_line() {
    for width in [190.0, 196.0, 208.0] {
        let mut app = popup();
        let mut id = 0;
        for index in 0..17 {
            let mut m = Message::display_only(
                "acct", "room", "Chat", "Bich Tuyền Lê", if index >= 12 { "[Ảnh]" } else { "Tin cũ" },
                &format!("m{index}"), true, 1,
            );
            if index >= 12 { m.media = Some(img_c_media()); }
            id = app.0.popup_mgr.add(m);
        }
        let mut context = static_context();
        let mut target = Offscreen::new_transparent(width, 400.0, 1.0).unwrap();
        for _ in 0..20 { context.frame(&mut target, &mut app); }
        let tree = context.accessibility();
        let bounds = |text: &str| tree.nodes.iter()
            .filter(|(_, n)| n.label().or(n.value()) == Some(text))
            .map(|(_, n)| n.bounds().unwrap()).collect::<Vec<_>>();
        let names = bounds("Bich Tuyền Lê: ");
        let arrows = bounds("↓");
        let markers = bounds("[Ảnh]");
        assert_eq!((names.len(), markers.len(), arrows.len()), (5, 5, 5));
        let cue = bounds("+12 tin cũ hơn ↑")[0];
        println!("width={width} name={:?} arrow={:?} cue={cue:?}", names[0], arrows[0]);
        assert!(cue.height() <= 22.0 && cue.y0 >= arrows[4].y1);
        assert!(bright_pixels(&target, cue.y0 as usize, cue.y1 as usize) > 20);
        assert!(bounds("✕")[0].x1 <= width as f64 - 6.0);
        // Regression (fix-b): the expand button joined the narrow header, so
        // pin → expand → close must stay ordered and inside the 190 px card.
        let header = |label: &str| tree.nodes.iter()
            .find(|(_, n)| n.label() == Some(label))
            .map(|(_, n)| n.bounds().unwrap())
            .unwrap_or_else(|| panic!("missing header {label}"));
        let pin = header("Ghim");
        let expand = header(zrust_notify_cpui::chatwindow::EXPAND_TOOLTIP);
        let close = bounds("✕")[0];
        assert!(pin.x0 >= 6.0 && pin.x1 <= expand.x0);
        assert!(expand.x1 <= close.x0);
        assert!(close.x1 <= width as f64 - 6.0);
        assert!(tree.nodes.iter().all(|(_, n)| n.value() != Some("17 tin")));
        for i in 0..5 {
            assert!(names[i].width() >= 80.0 && names[i].x1 <= markers[i].x0);
            assert!(bright_pixels(&target, names[i].y0 as usize, names[i].y1 as usize) > 200);
            assert_eq!(names[i].y0, markers[i].y0);
            assert_eq!(markers[i].y0, arrows[i].y0);
            assert_eq!(arrows[i].height(), markers[i].height());
            assert_eq!(app.0.message_rows[&(id, i + 12)].3, MESSAGE_LINE_HEIGHT);
        }
        hover_message_row(&mut app, &mut context, &mut target, id, 14);
        for label in ["☺", "↶"] {
            hover_label(&mut app, &mut context, &mut target, label);
            let actions = &app.0.action_overlay_rects[&(id, 14)];
            println!("{label} actions={actions:?}");
            assert_eq!(actions.len(), 2);
            for &(x, y, w, _) in actions {
                assert!(y >= app.0.history_viewports[&id].1);
                assert!(arrows.iter().all(|a| (x + w) as f64 <= a.x0));
            }
        }
    }
}

#[test]
fn toggleui_i_close_hover_has_one_cross_per_card_and_dismisses_only_its_card() {
    let mut app = popup();
    app.0.popup_mgr.show_demo();
    app.0.popup_mgr.show_demo();
    let mut context = static_context();
    let mut target = settle(&mut app, &mut context);
    hover_label(&mut app, &mut context, &mut target, "✕");
    let (px, py) = context.input.pointer.unwrap();
    let (&hovered, _) = app
        .0
        .picker_card_rects
        .iter()
        .find(|&(_, &(x, y, w, h))| px >= x && px < x + w && py >= y && py < y + h)
        .unwrap();
    // Let CPUI's tooltip open. Counting buttons alone misses a second painted ✕.
    std::thread::sleep(Duration::from_millis(250));
    for _ in 0..3 {
        context.frame(&mut target, &mut app);
    }
    let tree = context.accessibility();
    let labels = tree.nodes.iter().filter_map(|(_, n)| n.label().or(n.value()));
    assert_eq!(labels.clone().filter(|&s| s == "✕").count(), 2);
    assert_eq!(labels.filter(|&s| s == "Đóng thẻ").count(), 0);
    assert!(!tree.nodes.iter().any(|(_, n)| n.role() == cpui::accesskit::Role::Tooltip));
    assert!(app.0.action_overlay_rects.is_empty());
    click_label(&mut app, &mut context, &mut target, "✕");
    let remaining = app.0.popup_mgr.snapshot();
    assert_eq!(remaining.len(), 1);
    assert_ne!(remaining[0].id, hovered);
}

#[test]
fn compact_single_long_message_clamps_and_close_does_not_expand() {
    let mut app = popup();
    let long = "line\n".repeat(100);
    app.0.popup_mgr.add(message(&long));
    let mut context = static_context();
    let mut target = settle(&mut app, &mut context);
    let tree = context.accessibility();
    let body = tree
        .nodes
        .iter()
        .find(|(_, n)| n.value() == Some("line\nline\nline..."))
        .expect("compact single message needs a three-line preview and literal dots");
    let bounds = body.1.bounds().unwrap();
    assert!(
        bounds.y1 - bounds.y0 < 70.0,
        "preview is too tall: {bounds:?}"
    );
    assert!(
        !tree.nodes.iter().any(|(_, n)| n.label() == Some("Tắt hết")),
        "a single conversation must not show the bulk-dismiss button"
    );
    assert_eq!(app.0.popup_mgr.snapshot()[0].messages[0].text, long);
    for label in [">", "Trả lời", "Thu nhỏ"] {
        assert!(!tree.nodes.iter().any(|(_, n)| n.label() == Some(label)));
    }
    click_label(&mut app, &mut context, &mut target, "✕");
    assert!(app.0.popup_mgr.snapshot().is_empty());
    assert!(app.0.toasts.items.iter().all(|t| !t.expanded));
}

#[test]
fn reply_overlay_send_closes_composer_without_opening_other_windows() {
    let mut app = popup();
    let id = app.0.popup_mgr.show_demo();
    let mut context = static_context();
    let mut target = settle(&mut app, &mut context);
    // Compact accessibility contains the painted preview, including explicit wraps.
    let tree = context.accessibility();
    let preview = tree.nodes.iter().filter_map(|(_, n)| n.value())
        .find(|value| value.starts_with("Type a reply"))
        .expect("demo message preview")
        .to_owned();
    click_label(&mut app, &mut context, &mut target, &preview);
    target = settle(&mut app, &mut context);
    assert_static_text(
        &context.accessibility(),
        "Type a reply to test the popup input. This demo never sends a network request.",
    );
    assert!(!app.0.composer_open.contains(&id));
    open_popup_reply(&mut app, &mut context, &mut target, id, 0);
    context.input.text.push_str("demo reply");
    context.frame(&mut target, &mut app);
    assert_eq!(app.0.popup_mgr.snapshot()[0].draft, "demo reply");
    let before = app.0.popup_mgr.snapshot().remove(0);
    assert!(app.0.toasts.items[0].expanded);
    let popup_open = app.0.popup_open;
    for output in click_label(&mut app, &mut context, &mut target, ">") {
        assert!(output.open_windows.is_empty());
        assert!(!output.focus_window);
        assert!(!output.close_window && !output.request_close && !output.hide_window);
        assert!(!output.quit);
    }
    let cards = app.0.popup_mgr.snapshot();
    assert_eq!(cards.len(), 1, "ACT success retains the conversation");
    let card = &cards[0];
    assert_eq!(card.id, id);
    assert_eq!(card.status, CardStatus::Succeeded);
    assert!(card.draft.is_empty() && card.idem.is_empty() && card.err.is_empty());
    assert!(
        Arc::ptr_eq(&card.messages, &before.messages),
        "history is retained unchanged"
    );
    assert_eq!(card.message_count, before.message_count);
    assert_eq!(card.message.text, before.message.text);
    assert_eq!(app.0.editors.get(&id).map(String::as_str), Some(""));
    assert!(!app.0.composer_open.contains(&id));
    assert!(app.0.toasts.items[0].expanded, "send preserves independent reading");
    assert_eq!(app.0.popup_open, popup_open);
}

#[test]
fn reply_overlay_enter_failure_keeps_draft_for_explicit_reopen() {
    let mut app = popup();
    let id = app.0.popup_mgr.add(message("reply here"));
    let mut context = static_context();
    let mut target = settle(&mut app, &mut context);
    open_popup_reply(&mut app, &mut context, &mut target, id, 0);
    target = settle(&mut app, &mut context);
    context.input.text.push_str("draft");
    context.frame(&mut target, &mut app);
    context.input.keys.push(cpui::Key::Enter);
    context.frame(&mut target, &mut app);
    // The real app's send callback completes on a background thread.
    let deadline = Instant::now() + Duration::from_secs(2);
    while app.0.popup_mgr.snapshot()[0].status == CardStatus::Sending && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(app.0.popup_mgr.snapshot()[0].status, CardStatus::Failed);
    assert_eq!(app.0.popup_mgr.snapshot()[0].draft, "draft");
    target = settle(&mut app, &mut context);
    assert!(!app.0.toasts.items[0].expanded);
    assert!(!app.0.composer_open.contains(&id), "failure cannot auto-open an editor");
    open_popup_reply(&mut app, &mut context, &mut target, id, 0);
    assert_eq!(app.0.editors[&id], "draft");
    // A failed reply keeps its floating editor, but that editor must not
    // intercept the explicit close gesture (the only draft-discard action).
    let close = context.accessibility().nodes.iter()
        .find(|(_, node)| node.label() == Some("✕"))
        .and_then(|(_, node)| node.bounds())
        .expect("failed reply retains its close control");
    let close_center = (
        ((close.x0 + close.x1) / 2.0) as f32,
        ((close.y0 + close.y1) / 2.0) as f32,
    );
    let composer = app.0.composer_overlay_rects.get(&id).copied()
        .expect("failed reply retains its floating composer");
    assert!(
        !rect_contains(composer, close_center),
        "failed-reply composer must not cover close: close={close:?}, composer={composer:?}"
    );
    click_label(&mut app, &mut context, &mut target, "✕");
    assert!(app.0.popup_mgr.snapshot().is_empty());
}

#[test]
fn loading_icon_motion_uses_presentation_frames_and_is_static_without_motion() {
    for (millis, glyph) in [(0, "◴"), (100, "◷"), (200, "◶"), (300, "◵"), (400, "◴")] {
        assert_eq!(loading_glyph(Duration::from_millis(millis), true), glyph);
        assert_eq!(loading_glyph(Duration::from_millis(millis), false), "◴");
    }
}

#[test]
fn loading_icon_line_box_fits_the_first_line_inside_the_action_overlay() {
    struct LoadingIcon;
    impl App for LoadingIcon {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            // Match the production action cell, including its native centering.
            ui.column().w(CONTROL_HOVER_SIZE).h(CONTROL_HOVER_SIZE).center().children(|ui| {
                loading_icon(ui, Duration::ZERO, false);
            });
        }
    }
    let mut context = static_context();
    let mut target = Offscreen::new_transparent(100.0, 100.0, 1.0).unwrap();
    let mut app = LoadingIcon;
    for _ in 0..3 {
        context.frame(&mut target, &mut app);
    }
    let tree = context.accessibility();
    let spinner = tree.nodes.iter()
        .find(|(_, node)| node.value() == Some("◴"))
        .expect("loading helper must expose its real text node").1.bounds().unwrap();
    let first_line_top = (CONTROL_HOVER_SIZE - MESSAGE_LINE_HEIGHT) / 2.0;
    assert!((spinner.y0 - first_line_top as f64).abs() <= 0.5, "{spinner:?}");
    assert!((spinner.y1 - (first_line_top + MESSAGE_LINE_HEIGHT) as f64).abs() <= 0.5, "{spinner:?}");
}

#[test]
fn loading_send_sync_preserves_draft_without_opening_reading_or_focus() {
    let mgr = Manager::new(None);
    let id = mgr.add(message("body"));
    mgr.set_draft(id, "  exact draft  ");
    let now = Instant::now();
    let mut stack = ToastStack::default();
    stack.sync(&mgr.snapshot(), now, false);
    stack.items[0].expanded = true;
    assert!(mgr.begin_send(id).is_some());
    // A callback may finish before presentation can observe Sending.
    stack.items[0].expanded = false;
    mgr.send_failed(id, &failure("NETWORK", "raw network error  "));
    stack.sync(&mgr.snapshot(), now, false);
    assert!(!stack.items[0].expanded && !stack.items[0].focus_editor,
        "failure delivery must not open reading or focus an editor");
    assert_eq!(stack.items[0].card.draft, "  exact draft  ");
    assert_eq!(stack.items[0].card.err, "raw network error  ");
    // Later syncs must not force the error's reading state open either.
    stack.items[0].expanded = false;
    stack.sync(&mgr.snapshot(), now, false);
    assert!(!stack.items[0].expanded);
}

fn assert_loading_icon_without_sending_text(tree: &cpui::accesskit::TreeUpdate) {
    assert_static_text(tree, "◴");
    for (_, node) in &tree.nodes {
        for text in [node.value(), node.label()].into_iter().flatten() {
            assert!(
                !text.contains("Đang gửi"),
                "loading must be icon-only: {text}"
            );
        }
    }
    assert_eq!(
        tree.nodes
            .iter()
            .filter(|(_, n)| n.value() == Some("◴"))
            .count(),
        1
    );
}

#[test]
fn loading_send_closes_composer_and_explicit_reply_restores_exact_draft_quote_error() {
    for (code, error, quote_body) in [
        ("API_ERROR", "API_ERROR: 119 nguyên văn\nDòng hai  ", "quote body"),
        (
            "NOT_DELIVERED",
            "NOT_DELIVERED: chưa giao tin\nGiữ nguyên  ",
            "quote body\nsecond quote line",
        ),
    ] {
        let (started_tx, started_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        let release_rx = Mutex::new(release_rx);
        let reply: zrust_notify_cpui::cards::QuoteSendFunc = Arc::new(move |_, _, _, quoted| {
            assert!(quoted);
            started_tx.send(()).unwrap();
            release_rx
                .lock()
                .unwrap()
                .recv_timeout(Duration::from_secs(5))
                .unwrap();
            Err(failure(code, error))
        });
        let mgr = Arc::new(Manager::with_actions(Some(reply), None));
        let mut app = popup();
        app.0.popup_mgr = mgr.clone();
        // Exercise both one- and two-line history. Send status must fit the
        // existing viewport without reserving a 30px action lane or growing it.
        let mut original =
            Message::display_only("acct", "conv", "Chat", "Alice", quote_body, "1", false, 0);
        original.cli_msg_id = "cli-original".into();
        original.owner_uid = "sender".into();
        original.quote_msg_type = Some(1);
        original.quote_ts = "1795970058546".into();
        let id = mgr.add(original.clone());
        let draft = "  bản nháp\n  nguyên văn  ";
        mgr.set_draft(id, draft);
        mgr.set_quote_message(id, &original);
        app.0.toasts.sync(&mgr.snapshot(), Instant::now(), false);
        let mut context = static_context();
        let mut target = settle(&mut app, &mut context);
        open_popup_reply(&mut app, &mut context, &mut target, id, 0);
        let expanded_height = app.0.popup_size.1;
        let original_viewport = app.0.history_viewports[&id];
        click_label(&mut app, &mut context, &mut target, ">");
        assert!(
            !app.0.composer_open.contains(&id),
            "dispatch frame must close the composer"
        );
        started_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        target = settle(&mut app, &mut context);
        assert!(app.0.popup_size.1 < expanded_height,
            "hiding the normal-flow composer must remove its footer height");
        assert_eq!(app.0.history_viewports[&id], original_viewport,
            "hiding the composer must not resize or move the history");
        let &(x, y, w, h) = app.0.history_viewports.get(&id).unwrap();
        assert!(w > 0.0 && h > 0.0,
            "send status needs the measured history viewport, not an unregistered scroll response: {:?}",
            (x, y, w, h));
        let loading_tree = context.accessibility();
        assert_loading_icon_without_sending_text(&loading_tree);
        let spinner = loading_tree.nodes.iter()
            .find(|(_, node)| node.value() == Some("◴"))
            .unwrap().1.bounds().unwrap();
        assert!(spinner.x0 >= x as f64 && spinner.y0 >= y as f64
            && spinner.x1 <= (x + w) as f64 && spinner.y1 <= (y + h) as f64,
            "send indicator must stay inside existing history: {spinner:?}, {:?}",
            (x, y, w, h));
        assert!(!context
            .accessibility()
            .nodes
            .iter()
            .any(|(_, n)| n.placeholder() == Some("Trả lời…")));
        // Revisiting/hovering and attempting to open/dismiss cannot expose a
        // second send or discard the manager/editor buffers while in flight.
        click_label(&mut app, &mut context, &mut target, quote_body);
        assert!(!app.0.composer_open.contains(&id));
        assert!(app.0.toasts.items[0].expanded, "in-flight body click can still read");
        click_label(&mut app, &mut context, &mut target, "✕");
        assert_eq!(mgr.snapshot()[0].status, CardStatus::Sending);
        assert_eq!(mgr.snapshot()[0].draft, draft);
        assert_eq!(app.0.editors[&id], draft);
        assert!(mgr.begin_send(id).is_none());
        release_tx.send(()).unwrap();
        let deadline = Instant::now() + Duration::from_secs(2);
        while mgr.snapshot()[0].status == CardStatus::Sending && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(1));
        }
        target = settle(&mut app, &mut context);
        let card = mgr.snapshot().remove(0);
        assert_eq!(card.status, CardStatus::Failed);
        assert!(!app.0.composer_open.contains(&id));
        open_popup_reply(&mut app, &mut context, &mut target, id, 0);
        assert_eq!(card.draft, draft);
        assert_eq!(app.0.editors[&id], draft);
        assert!(card.quoted);
        assert_eq!(card.quote_message(), &original);
        assert_eq!(card.err, error);
        let tree = context.accessibility();
        assert_static_text(&tree, error);
        assert_static_text(&tree, &format!("Trích dẫn Alice: {}",
            quote_body.replace(['\r', '\n'], " ")));
        assert!(tree.nodes.iter().any(|(_, n)| n.label() == Some(">")));
        assert!(!tree.nodes.iter().any(|(_, n)| n.value() == Some("◴")));
    }
}

#[test]
fn loading_reaction_stays_on_its_row_without_collapsing_or_sending_text() {
    let (started_tx, started_rx) = std::sync::mpsc::channel();
    let (release_tx, release_rx) = std::sync::mpsc::channel();
    let release_rx = Mutex::new(release_rx);
    let react: zrust_notify_cpui::cards::ReactFunc = Arc::new(move |_, _, _| {
        started_tx.send(()).unwrap();
        release_rx
            .lock()
            .unwrap()
            .recv_timeout(Duration::from_secs(5))
            .unwrap();
        Ok(())
    });
    let mgr = Arc::new(Manager::with_actions(None, Some(react)));
    let mut app = popup();
    app.0.popup_mgr = mgr.clone();
    let first = Message::display_only("acct", "conv", "Chat", "Alice", "first", "1", false, 0);
    let mut second = first.clone();
    second.text = "second".into();
    second.message_id = "2".into();
    let id = mgr.add(first.clone());
    mgr.add(second);
    mgr.set_draft(id, "retained draft");
    app.0.toasts.sync(&mgr.snapshot(), Instant::now(), false);
    app.0.toasts.items[0].expanded = true;
    let mut context = static_context();
    settle(&mut app, &mut context);
    mgr.react_message(id, &first, "heart");
    started_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    settle(&mut app, &mut context);
    assert!(app.0.toasts.items[0].expanded);
    let tree = context.accessibility();
    assert_loading_icon_without_sending_text(&tree);
    let spinner = tree
        .nodes
        .iter()
        .find(|(_, n)| n.value() == Some("◴"))
        .unwrap()
        .1
        .bounds()
        .unwrap();
    let &(_, y, _, h) = app.0.message_rows.get(&(id, 0)).unwrap();
    assert!(spinner.y0 >= y as f64 && spinner.y1 <= (y + h) as f64 + 0.5);
    assert_eq!(mgr.snapshot()[0].draft, "retained draft");
    release_tx.send(()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(2);
    while mgr.snapshot()[0].react_status == CardStatus::Sending && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(1));
    }
    settle(&mut app, &mut context);
    assert_eq!(mgr.snapshot()[0].react_status, CardStatus::Succeeded);
    assert!(app.0.toasts.items[0].expanded);
    assert!(!context.accessibility().nodes.iter().any(|(_, n)| n
        .value()
        .is_some_and(|v| v == "◴" || v.contains("thành công"))));
}

#[test]
fn send_completion_waits_for_the_ui_buffer_and_preserves_a_same_frame_draft() {
    let (started_tx, started_rx) = std::sync::mpsc::channel();
    let (release_tx, release_rx) = std::sync::mpsc::channel();
    let release_rx = Mutex::new(release_rx);
    let send: zrust_notify_cpui::cards::SendFunc = Arc::new(move |_msg, _text, _idem| {
        started_tx.send(()).unwrap();
        release_rx.lock().unwrap().recv().unwrap();
        Ok(())
    });
    let mgr = Arc::new(Manager::new(Some(send)));
    mgr.set_defer_completion(true);
    let mut app = popup();
    app.0.popup_mgr = mgr.clone();
    let mut original = Message::display_only(
        "acct",
        "conv",
        "Conv",
        "Alice",
        "reply here",
        "1",
        false,
        0,
    );
    // The real reply action selects a quote. Its provenance must pass
    // begin_send's validation before the send callback can start.
    original.cli_msg_id = "cli-original".into();
    original.owner_uid = "sender".into();
    original.quote_msg_type = Some(1);
    original.quote_ts = "1795970058546".into();
    original.quote_content = original.text.clone();
    assert!(original.quote().is_ok(), "reply fixture needs a valid quote");
    let id = mgr.add(original.clone());
    mgr.set_draft(id, "original draft");
    app.0.toasts.sync(&mgr.snapshot(), Instant::now(), false);
    let mut context = static_context();
    let mut target = settle(&mut app, &mut context);
    open_popup_reply(&mut app, &mut context, &mut target, id, 0);
    assert_eq!(app.0.editors[&id], "original draft");
    let quoted = mgr.snapshot().remove(0);
    assert!(quoted.quoted, "reply must select the original message as a quote");
    assert_eq!(quoted.quote_message(), &original);
    click_label(&mut app, &mut context, &mut target, ">");
    started_rx
        .recv_timeout(Duration::from_secs(2))
        .expect("send callback did not start");
    assert_eq!(mgr.snapshot()[0].status, CardStatus::Sending);
    // The editor holds this text while the manager still has the sent draft.
    app.0
        .editors
        .insert(id, "typed in the same frame".to_string());
    assert_eq!(mgr.snapshot()[0].draft, "original draft");
    release_tx.send(()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(2);
    while !mgr.completion_pending(id) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(mgr.completion_pending(id), "success was not deferred");
    assert_eq!(mgr.snapshot()[0].draft, "original draft");
    settle(&mut app, &mut context);
    let cards = mgr.snapshot();
    assert_eq!(cards.len(), 1, "the UI-held draft must keep the card");
    assert_eq!(cards[0].draft, "typed in the same frame");
    assert_eq!(cards[0].status, CardStatus::Idle);
    assert_eq!(app.0.editors[&id], "typed in the same frame");
}

#[test]
fn compact_lists_every_message_body_reads_and_reply_adds_inputs() {
    let mut app = popup();
    let first = "tin 1\nfirst full line\nfirst final line";
    let second = "tin 2\nsecond full line\nsecond final line";
    for (index, text) in [first, second].iter().enumerate() {
        app.0.popup_mgr.add(Message::display_only(
            "acct",
            "room",
            "Chat",
            "Alice",
            text,
            &index.to_string(),
            false,
            0,
        ));
    }
    let mut context = static_context();
    let mut target = settle(&mut app, &mut context);
    let compact_height = app.0.popup_size.1;
    let tree = context.accessibility();
    assert_eq!(app.0.toasts.items.len(), 1);
    assert!(!app.0.toasts.items[0].expanded);
    let first_index = tree
        .nodes
        .iter()
        .position(|(_, n)| n.value() == Some(first))
        .expect("compact must show tin 1");
    let second_index = tree
        .nodes
        .iter()
        .position(|(_, n)| n.value() == Some(second))
        .expect("compact must show tin 2");
    let first_bounds = tree.nodes[first_index].1.bounds().unwrap();
    let second_bounds = tree.nodes[second_index].1.bounds().unwrap();
    assert!(first_index < second_index && first_bounds.y1 <= second_bounds.y0);
    assert!(
        first_bounds.y1 - first_bounds.y0 > 40.0 && second_bounds.y1 - second_bounds.y0 > 40.0,
        "compact messages must not be line-clamped: {first_bounds:?} {second_bounds:?}"
    );
    for label in [">", "Trả lời", "Thu nhỏ"] {
        assert!(
            !tree.nodes.iter().any(|(_, n)| n.label() == Some(label)),
            "compact card exposed {label}"
        );
    }
    assert!(!tree
        .nodes
        .iter()
        .any(|(_, n)| n.placeholder() == Some("Trả lời…")));
    let id = app.0.toasts.items[0].card.id;
    let compact_rows = app.0.message_rows.clone();
    let compact_viewports = app.0.history_viewports.clone();
    let compact_viewport = compact_viewports[&id];
    let compact_size = app.0.popup_size;
    // Isolate composer visibility from history expansion. Keep the same surface
    // and compact scroll state: the footer must not move either message,
    // even while its visibility is changing. No quote duplicates the labels here.
    app.0.composer_open.insert(id);
    for frame in 0..12 {
        context.frame(&mut target, &mut app);
        assert!(!app.0.toasts.items[0].expanded);
        let tree = context.accessibility();
        assert!(tree.nodes.iter().any(|(_, n)| n.placeholder() == Some("Trả lời…")));
        for (text, expected) in [(first, first_bounds), (second, second_bounds)] {
            let actual = tree.nodes.iter().find(|(_, n)| n.value() == Some(text))
                .expect("composer must retain the message").1.bounds().unwrap();
            assert_eq!(actual, expected, "composer moved {text} at frame {frame}");
        }
        assert_eq!(app.0.message_rows, compact_rows);
        assert_eq!(app.0.history_viewports, compact_viewports);
        assert_eq!(app.0.popup_size.0, compact_size.0);
        assert!(app.0.popup_size.1 >= compact_size.1,
            "footer growth cannot shrink the source history");
    }
    app.0.composer_open.remove(&id);
    target = settle(&mut app, &mut context);
    click_label(&mut app, &mut context, &mut target, first);
    target = settle(&mut app, &mut context);
    assert!(app.0.toasts.items[0].expanded);
    // Each preview retains three 22px lines, but both rows plus their gap
    // and action edges need 2 * 3 * 22 + 4 + 2 * 9 = 154px of history.
    // Compact caps that at 144px; expanding history restores the missing 10px.
    // The composer has been closed; only reading history is expanded here.
    assert_eq!(compact_height, 350.0);
    assert_eq!(app.0.popup_size.1, 360.0);
    let expanded_tree = context.accessibility();
    let expanded_viewport = app.0.history_viewports[&id];
    // Compare history content coordinates, not two different scroll positions.
    // Compact's 144px includes a 6px gap + native cue (19px on CI), leaving
    // viewport119: stick-to-end offset154-119=35. Expanded viewport154 has
    // offset0. Thus tin1 is y36 -> y71: 35 = (154-144) + 6 + 19, not composer
    // footprint. Measure viewport heights instead of hardcoding font metrics.
    let history_extent = 2.0 * 3.0 * MESSAGE_LINE_HEIGHT + HISTORY_ROW_GAP
        + 2.0 * HISTORY_ACTION_EDGE;
    for (text, expected) in [(first, first_bounds), (second, second_bounds)] {
        let actual = expanded_tree.nodes.iter()
            .find(|(_, node)| node.value() == Some(text))
            .expect("expanded history must retain the message")
            .1.bounds().unwrap();
        assert_eq!(actual.x0, expected.x0);
        assert_eq!(actual.x1, expected.x1);
        assert_eq!(actual.y1 - actual.y0, expected.y1 - expected.y0);
        let content_y = |y: f64, viewport: (f32, f32, f32, f32)| {
            y - f64::from(viewport.1)
                + f64::from((history_extent - viewport.3).max(0.0))
        };
        assert_eq!(content_y(actual.y0, expanded_viewport), content_y(expected.y0, compact_viewport),
            "history expansion changed content position of {text}");
    }
    assert!(!app.0.composer_open.contains(&id), "body expansion is read-only");
    open_popup_reply(&mut app, &mut context, &mut target, id, 0);
    let tree = context.accessibility();
    for text in [first, second] {
        assert!(
            tree.nodes.iter().any(|(_, n)| n.value() == Some(text)),
            "expanded card lost {text}"
        );
    }
    // Reading is open: its header must retain Thu nhỏ. Only the floating
    // composer control is removed (covered with reading closed in RD-B tests).
    for label in [">", "Thu nhỏ"] {
        assert!(
            tree.nodes.iter().any(|(_, n)| n.label() == Some(label)),
            "expanded card lacks {label}"
        );
    }
    context.input.text.push_str("nháp giữ lại");
    context.frame(&mut target, &mut app);
    assert_eq!(app.0.popup_mgr.snapshot()[0].draft, "nháp giữ lại");
    // RD-B: Escape dismisses only the composer; no floating text control.
    context.input.keys.push(cpui::Key::Escape);
    context.frame(&mut target, &mut app);
    target = settle(&mut app, &mut context);
    assert!(!app.0.composer_open.contains(&id));
    assert!(app.0.toasts.items[0].expanded);
    context.input.keys.push(cpui::Key::Escape);
    target = settle(&mut app, &mut context);
    assert!(!app.0.toasts.items[0].expanded);
    assert_eq!(
        app.0.editors[&app.0.popup_mgr.snapshot()[0].id],
        "nháp giữ lại"
    );
    let tree = context.accessibility();
    for text in [first, second] {
        assert!(
            tree.nodes.iter().any(|(_, n)| n.value() == Some(text)),
            "collapsed card lost {text}"
        );
    }
    for label in [">", "Trả lời", "Thu nhỏ"] {
        assert!(!tree.nodes.iter().any(|(_, n)| n.label() == Some(label)));
    }
    assert_eq!(app.0.popup_mgr.snapshot()[0].messages.len(), 2);
    click_label(&mut app, &mut context, &mut target, second);
    settle(&mut app, &mut context);
    assert!(app.0.toasts.items[0].expanded);
    assert!(context
        .accessibility()
        .nodes
        .iter()
        .any(|(_, n)| n.value() == Some(first)));
    assert_eq!(
        app.0.editors[&app.0.popup_mgr.snapshot()[0].id],
        "nháp giữ lại"
    );
}

#[test]
fn history_scroll_preserves_entries_in_compact_reading_and_reply_modes() {
    let mut app = popup();
    let long_first = format!(
        "tin 00\n{}end of first message",
        "full earlier line\n".repeat(80)
    );
    for index in 0..40 {
        let text = if index == 0 {
            long_first.clone()
        } else {
            format!("tin {index:02}")
        };
        app.0.popup_mgr.add(Message::display_only(
            "acct",
            "room",
            "Chat",
            "Alice",
            &text,
            &index.to_string(),
            false,
            0,
        ));
    }
    let mut context = static_context();
    let mut target = Offscreen::new_transparent(380.0, 360.0, 1.0).unwrap();
    for _ in 0..8 {
        context.frame(&mut target, &mut app);
    }
    assert!(!app.0.toasts.items[0].expanded);
    let visible = |context: &Context, text: &str| {
        context.accessibility().nodes.iter().any(|(_, node)| {
            node.value() == Some(text)
                && node.bounds().is_some_and(|b| b.y0 >= 6.0 && b.y1 <= 340.0)
        })
    };
    assert!(
        visible(&context, "tin 39"),
        "compact latest history must be at scroll end"
    );
    let tree = context.accessibility();
    assert!(!tree
        .nodes
        .iter()
        .any(|(_, n)| n.placeholder() == Some("Trả lời…")));
    assert!(!tree.nodes.iter().any(|(_, n)| n.label() == Some(">")));
    context.input.pointer = Some((100.0, 100.0));
    context.input.scroll = -100_000.0;
    for _ in 0..3 {
        context.frame(&mut target, &mut app);
    }
    // The parked pointer hover-opens the row under it; move it away so
    // the assertions below measure the closed compact previews.
    context.input.pointer = None;
    for _ in 0..2 {
        context.frame(&mut target, &mut app);
    }
    let tree = context.accessibility();
    let first = tree
        .nodes
        .iter()
        .find(|(_, n)| n.value() == Some("tin 00\nfull earlier line\nfull earlier line..."))
        .expect("the earlier entry must keep its compact preview in the rendered tree");
    let bounds = first.1.bounds().unwrap();
    assert!(
        bounds.y0 >= 6.0 && bounds.y0 < 300.0,
        "earliest compact history must be reachable by scrolling up: {bounds:?}"
    );
    assert!(
        bounds.y1 - bounds.y0 < 70.0,
        "compact earlier text must fit three rendered lines: {bounds:?}"
    );
    // Reading is per-message: open the long earlier entry itself, not just
    // the newest row. Expanding another row cannot reveal this full text.
    click_label(&mut app, &mut context, &mut target,
        "tin 00\nfull earlier line\nfull earlier line...");
    target = settle(&mut app, &mut context);
    let id = app.0.toasts.items[0].card.id;
    assert!(app.0.toasts.items[0].expanded);
    assert!(!app.0.composer_open.contains(&id));
    // Restore the pointer over the history: wheel scrolls route to the
    // area under the pointer, so the scroll back down needs it there.
    context.input.pointer = Some((100.0, 100.0));
    context.input.scroll_began = true;
    context.input.scroll = 100_000.0;
    for _ in 0..3 {
        context.frame(&mut target, &mut app);
    }
    assert!(visible(&context, "tin 39"));
    click_label(&mut app, &mut context, &mut target, "tin 39");
    target = settle(&mut app, &mut context);
    assert!(app.0.toasts.items[0].expanded);
    assert!(!app.0.composer_open.contains(&id));
    open_popup_reply(&mut app, &mut context, &mut target, id, 39);
    assert!(context
        .accessibility()
        .nodes
        .iter()
        .any(|(_, n)| n.label() == Some(">")));
    assert!(visible(&context, "tin 39"));
    // Route the wheel to the exposed history viewport, not the input. CPUI correctly
    // refuses wheel delivery to a history covered by a higher overlay layer.
    // Start over the exposed bottom strip of the actual history viewport.
    let id = app.0.toasts.items[0].card.id;
    let &(hx, hy, hw, hh) = app.0.history_viewports.get(&id).unwrap();
    assert!(hw > 0.0 && hh > 0.0, "history viewport must be measured");
    let scroll_pointer = (hx + hw / 2.0, hy + hh - 2.0);
    assert!(!rect_contains(app.0.composer_overlay_rects[&id], scroll_pointer),
        "expanded scroll gesture must start on exposed history");
    context.input.pointer = Some(scroll_pointer);
    // Expansion introduces the nested history. Begin a new wheel gesture so
    // CPUI does not retain the compact outer-stack gesture's target.
    context.input.scroll_began = true;
    context.input.scroll = -100_000.0;
    for _ in 0..3 {
        context.frame(&mut target, &mut app);
    }
    let tree = context.accessibility();
    let first = tree
        .nodes
        .iter()
        .find(|(_, n)| n.value() == Some(long_first.as_str()))
        .expect("expanded earlier entry must survive the input controls");
    assert!(first.1.bounds().unwrap().y0 >= 6.0,
        "expanded earliest history must be reachable: {:?}; viewport {:?}; composer {:?}",
        first.1.bounds(), app.0.history_viewports.get(&id), app.0.composer_overlay_rects.get(&id));
    context.input.scroll = 100_000.0;
    for _ in 0..3 {
        context.frame(&mut target, &mut app);
    }
    assert!(visible(&context, "tin 39"));
    assert_eq!(app.0.toasts.items.len(), 1);
    assert_eq!(app.0.popup_mgr.snapshot()[0].messages.len(), 40);
    assert_eq!(app.0.popup_mgr.overflow(), 0);
}

#[test]
fn sender_and_mentions_have_visible_emphasis_in_compact_and_expanded_history() {
    let mut app = popup();
    let text = "Chào @Nguyễn Thị An!";
    let fonts = cpui::FontSystem::new(&cpui::FontSet::default()).unwrap();
    let mut msg = Message::display_only("acct", "room", "Nhóm", "Alice", text, "1", true, 0);
    let start = text.find('@').unwrap();
    msg.mentions = vec![start..start + "@Nguyễn Thị An".len()];
    // Give history enough scrollable extent to expose the first typography
    // sample in both reading modes. RD-B additionally checks that the composer
    // lies below the history rather than covering its newest row.
    let id = app.0.popup_mgr.add(msg.clone());
    let mut expected_messages = vec![msg.clone()];
    for index in 2..=11 {
        let mut following = msg.clone();
        following.text = format!("following {index}");
        following.message_id = index.to_string();
        following.mentions.clear();
        app.0.popup_mgr.add(following.clone());
        expected_messages.push(following);
    }
    let mut context = static_context();
    let mut target = settle(&mut app, &mut context);
    for expanded in [false, true] {
        assert_eq!(app.0.toasts.items[0].expanded, expanded);
        let &(hx, hy, hw, hh) = app.0.history_viewports.get(&id).unwrap();
        assert!(hw > 0.0 && hh > 0.0, "history viewport must be measured");
        // Route a fresh wheel gesture through exposed history, not through
        // the higher composer layer. Scrolling changes no message geometry.
        let scroll_pointer = (hx + hw / 2.0, hy + hh - 2.0);
        if expanded {
            assert!(!rect_contains(app.0.composer_overlay_rects[&id], scroll_pointer),
                "typography scroll must start on exposed history");
        }
        context.input.pointer = Some(scroll_pointer);
        context.input.scroll_began = true;
        context.input.scroll = -100_000.0;
        for _ in 0..3 {
            context.frame(&mut target, &mut app);
        }
        context.input.pointer = None;
        for _ in 0..2 {
            context.frame(&mut target, &mut app);
        }
        let tree = context.accessibility();
        let node = tree
            .nodes
            .iter()
            .find(|(_, n)| n.value() == Some("Alice: Chào @Nguyễn Thị An!"))
            .unwrap();
        let bounds = node.1.bounds().unwrap();
        let image = target.snapshot();
        let &(hx, hy, hw, hh) = app.0.history_viewports.get(&id).unwrap();
        assert!(bounds.x0 >= hx as f64 && bounds.y0 >= hy as f64
            && bounds.x1 <= (hx + hw) as f64 && bounds.y1 <= (hy + hh) as f64,
            "typography sample must be fully inside visible history: {bounds:?}");
        assert!(bounds.x0 >= 0.0 && bounds.y0 >= 0.0
            && bounds.x1 <= image.width as f64
            && bounds.y1 <= image.height as f64,
            "typography sample must be fully inside the render target: {bounds:?}");
        if expanded {
            let &(x, y, w, h) = app.0.composer_overlay_rects.get(&id)
                .expect("explicit reply must retain its footer composer");
            assert!(bounds.x1 <= x as f64 || bounds.x0 >= (x + w) as f64
                || bounds.y1 <= y as f64 || bounds.y0 >= (y + h) as f64,
                "typography sample must not be occluded by composer: {bounds:?}, {:?}",
                (x, y, w, h));
        }
        let theme = dark_theme();
        let accent = image
            .pixels
            .iter()
            .enumerate()
            .filter(|(i, pixel)| {
                let x = (*i % image.width as usize) as f64;
                let y = (*i / image.width as usize) as f64;
                let r = (**pixel >> 16) & 255;
                let g = (**pixel >> 8) & 255;
                let b = **pixel & 255;
                x >= bounds.x0
                    && x < bounds.x1
                    && y >= bounds.y0
                    && y < bounds.y1
                    && g > r + 60
                    && b > r + 30
            })
            .count();
        assert!(
            accent > 40,
            "mention is not painted in the accent color: {accent}"
        );
        let font = cpui::Font::ui(theme.font_size).bold();
        let sender_right = bounds.x0 + fonts.measure(font, "Alice:") as f64;
        let sender_ink = image
            .pixels
            .iter()
            .enumerate()
            .filter(|(i, pixel)| {
                let x = (*i % image.width as usize) as f64;
                let y = (*i / image.width as usize) as f64;
                x >= bounds.x0
                    && x < sender_right
                    && y >= bounds.y0
                    && y < bounds.y1
                    && ((**pixel >> 16) & 255) > 210
                    && ((**pixel >> 8) & 255) > 210
                    && (**pixel & 255) > 210
            })
            .count();
        assert!(
            sender_ink > 20,
            "sender remains indistinguishable from muted body: {sender_ink}"
        );
        save_render(
            &target,
            if expanded {
                "sender-mentions-expanded.bmp"
            } else {
                "sender-mentions-compact.bmp"
            },
        );
        if !expanded {
            click_label(
                &mut app,
                &mut context,
                &mut target,
                "Alice: Chào @Nguyễn Thị An!",
            );
            target = settle(&mut app, &mut context);
            assert!(!app.0.composer_open.contains(&id));
            // Reading changes the retained scroll viewport and may anchor at
            // newest. Re-expose the typography source before replying to it.
            let (hx, hy, hw, hh) = app.0.history_viewports[&id];
            context.input.pointer = Some((hx + hw / 2.0, hy + hh - 2.0));
            context.input.scroll_began = true;
            context.input.scroll = -100_000.0;
            for _ in 0..3 { context.frame(&mut target, &mut app); }
            open_popup_reply(&mut app, &mut context, &mut target, id, 0);
            context.input.pointer = None;
            target = settle(&mut app, &mut context);
        }
    }
    assert_eq!(app.0.popup_mgr.snapshot()[0].messages.as_ref(), &expected_messages);
}

#[test]
fn styled_previews_measure_bold_names_and_preserve_highlights_across_wraps_and_cuts() {
    struct Preview(toast::MessageBody, bool);
    impl App for Preview {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            self.0.render(ui, !self.1);
        }
    }
    let fonts = cpui::FontSystem::new(&cpui::FontSet::default()).unwrap();
    let text = "👩‍💻 @Nguyễn Thị An và @e\u{301} ".repeat(30);
    let mut msg = Message::display_only("", "", "", "Người gửi", &text, "", true, 0);
    for (start, _) in text.match_indices("@Nguyễn") {
        msg.mentions.push(start..start + "@Nguyễn Thị An".len());
    }
    for (start, _) in text.match_indices("@e") {
        msg.mentions.push(start..start + "@e\u{301}".len());
    }
    for theme in [dark_theme(), Theme::light()] {
        let font = cpui::Font::ui(theme.font_size);
        for width in [120.0, 348.0] {
            let original = toast::MessageBody::new(&msg);
            let preview = original.compact(width, &fonts, font);
            assert_eq!(preview.text.lines().count(), 3, "{}", preview.text);
            assert!(preview.text.ends_with("..."));
            let render = |body: toast::MessageBody, clamp| {
                let mut app = Preview(body, clamp);
                let mut context = Context::new(theme);
                let mut target = Offscreen::new_transparent(width, 100.0, 1.0).unwrap();
                for _ in 0..3 {
                    context.frame(&mut target, &mut app);
                }
                target.snapshot().pixels.to_vec()
            };
            let clamped = render(preview.clone(), true);
            assert_eq!(
                clamped,
                render(preview.clone(), false),
                "bold text rewrapped or hid dots at width {width}: {}",
                preview.text
            );
            let mut without_dots = preview.clone();
            without_dots.text.truncate(preview.text.len() - 3);
            let without_dots = render(without_dots, true);
            let metrics = fonts.metrics(font);
            let advance = (theme.font_size * 1.5)
                .max((metrics.ascent + metrics.descent).ceil())
                .round();
            let third_row = (2.0 * advance) as usize * width as usize;
            assert_eq!(&clamped[..third_row], &without_dots[..third_row]);
            assert_ne!(
                &clamped[third_row..],
                &without_dots[third_row..],
                "literal dots must remain visible on line three"
            );
        }
    }
    assert_eq!(msg.text, text);
}

#[test]
fn compact_previews_measure_wrapped_unicode_per_message_and_only_mark_cuts() {
    struct Preview(String, bool);
    impl App for Preview {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            let label = ui.text(&self.0).muted().w_fill();
            if self.1 {
                label.line_clamp(3);
            }
        }
    }
    let render = |text: &str, width: f32, clamp: bool| {
        let mut app = Preview(text.to_string(), clamp);
        let mut context = static_context();
        let mut target = Offscreen::new_transparent(width, 100.0, 1.0).unwrap();
        for _ in 0..3 {
            context.frame(&mut target, &mut app);
        }
        target
    };
    let fonts = cpui::FontSystem::new(&cpui::FontSet::default()).unwrap();
    let font = cpui::Font::ui(dark_theme().font_size);
    for text in ["", "ngắn", "một\nhai\nba", "Tiếng Việt 👩‍💻 e\u{301}"] {
        assert_eq!(
            toast::MessageBody::new(&message(text))
                .compact(348.0, &fonts, font)
                .text,
            text
        );
    }
    let texts = [
        "Một đoạn tiếng Việt dài tự động xuống dòng 👩‍💻 e\u{301} ".repeat(80),
        "漢字👩‍💻e\u{301}".repeat(200),
        "x".repeat(2000),
        "một\nhai\nba\nbốn\nnăm".to_string(),
        format!("a \u{0301}{}", "x".repeat(200)),
    ];
    for width in [120.0, 348.0] {
        for text in &texts {
            let preview = toast::MessageBody::new(&message(text))
                .compact(width, &fonts, font)
                .text;
            assert_eq!(preview.lines().count(), 3, "{preview:?}");
            assert!(preview.ends_with("..."), "{preview:?}");
            assert!(!preview.contains('…'));
            if text.contains(" \u{0301}") {
                assert!(
                    preview.contains(" \u{0301}"),
                    "soft wrap split the space/combining-mark cluster: {preview:?}"
                );
            }
            let clamped = render(&preview, width, true);
            let unbounded = render(&preview, width, false);
            assert_eq!(
                clamped.snapshot().pixels,
                unbounded.snapshot().pixels,
                "native wrapping hid a fourth line or replaced the literal dots: {preview:?}"
            );
            let without_dots = render(&preview[..preview.len() - 3], width, true);
            let metrics = fonts.metrics(font);
            let advance = (dark_theme().font_size * 1.5)
                .max((metrics.ascent + metrics.descent).ceil())
                .round();
            let third_row = (2.0 * advance) as usize * width as usize;
            assert_eq!(
                &clamped.snapshot().pixels[..third_row],
                &without_dots.snapshot().pixels[..third_row],
                "dots changed the first two rendered lines"
            );
            assert_ne!(
                &clamped.snapshot().pixels[third_row..],
                &without_dots.snapshot().pixels[third_row..],
                "literal dots are not painted on rendered line three"
            );
            for line in preview.lines() {
                assert!(
                    fonts.measure(font, line) <= width + 0.5,
                    "line overflow: {line:?}"
                );
                assert!(!line.starts_with('\u{301}') && !line.starts_with('\u{200d}'));
                assert!(!line.ends_with('\u{200d}'));
            }
        }
    }
    let mut app = popup();
    for (index, text) in texts[..2].iter().enumerate() {
        app.0.popup_mgr.add(Message::display_only(
            "acct",
            "room",
            "Chat",
            "Alice",
            text,
            &index.to_string(),
            true,
            0,
        ));
    }
    let mut context = static_context();
    settle(&mut app, &mut context);
    let tree = context.accessibility();
    let previews: Vec<_> = tree
        .nodes
        .iter()
        .filter(|(_, n)| n.value().is_some_and(|s| s.starts_with("Alice:")))
        .collect();
    assert_eq!(
        previews.len(),
        2,
        "every grouped message needs its own preview"
    );
    for (_, node) in previews {
        assert!(node.value().unwrap().ends_with("..."));
        let bounds = node.bounds().unwrap();
        assert!(
            bounds.y1 - bounds.y0 < 70.0,
            "wrapped preview exceeds three lines: {bounds:?}"
        );
    }
    let cards = app.0.popup_mgr.snapshot();
    assert_eq!(cards[0].messages[0].text, texts[0]);
    assert_eq!(cards[0].messages[1].text, texts[1]);
}

#[test]
fn expanded_long_history_scrolls_inside_cap_without_displacing_next_toast_or_reply() {
    let mut app = popup();
    let long = format!(
        "đầu tin 👩‍💻\n{}cuối tin e\u{301}",
        "nội dung đầy đủ\n".repeat(100)
    );
    let first_id = app.0.popup_mgr.add(message(&long));
    app.0.popup_mgr.add(message("toast kế tiếp"));
    let mut context = static_context();
    let mut target = settle(&mut app, &mut context);
    let preview = context
        .accessibility()
        .nodes
        .iter()
        .find_map(|(_, n)| {
            n.value()
                .filter(|s| s.starts_with("đầu tin"))
                .map(str::to_string)
        })
        .unwrap();
    click_label(&mut app, &mut context, &mut target, &preview);
    target = settle(&mut app, &mut context);
    assert!(!app.0.composer_open.contains(&first_id));
    open_popup_reply(&mut app, &mut context, &mut target, first_id, 0);
    // The click left the pointer over the long message, which opens it
    // and inflates the history scroll offset; park the pointer away and
    // settle again so the measurements below start from the stable,
    // closed-preview layout.
    context.input.pointer = None;
    target = settle(&mut app, &mut context);
    let size = app.0.popup_size;
    assert!(
        size.1 < 650.0,
        "expanded body inflated popup measurement: {size:?}"
    );
    let bounds_of = |context: &Context, text: &str| {
        context
            .accessibility()
            .nodes
            .iter()
            .find(|(_, n)| n.value() == Some(text) || n.label() == Some(text))
            .unwrap()
            .1
            .bounds()
            .unwrap()
    };
    let next = bounds_of(&context, "toast kế tiếp");
    let send = bounds_of(&context, ">");
    assert!(next.y0 > send.y1 && next.y1 < f64::from(size.1));
    assert!(send.y0 > 0.0 && send.y1 < f64::from(size.1));
    let bottom = bounds_of(&context, &long);
    assert!(
        bottom.y1 - bottom.y0 > 1000.0,
        "expanded must retain all lines"
    );
    // Use the retained viewport, not the bottom of a long text node that
    // extends beneath the floating composer. Wheel must reach the inner scroll.
    let &(hx, hy, hw, hh) = app.0.history_viewports.get(&first_id).unwrap();
    assert!(hw > 0.0 && hh > 0.0, "history viewport must be measured");
    let scroll_pointer = (hx + hw / 2.0, hy + hh - 2.0);
    assert!(!rect_contains(app.0.composer_overlay_rects[&first_id], scroll_pointer),
        "expanded scroll gesture must start on exposed history");
    context.input.pointer = Some(scroll_pointer);
    context.input.scroll_began = true;
    context.input.scroll = -100_000.0;
    for _ in 0..3 {
        context.frame(&mut target, &mut app);
    }
    let top = bounds_of(&context, &long);
    assert!(
        top.y0 > bottom.y0 + 1000.0,
        "inner history did not scroll: {top:?} {bottom:?}"
    );
    assert!(top.y0 >= 6.0 && top.y0 < send.y0);
    assert_eq!(bounds_of(&context, "toast kế tiếp"), next);
    assert_eq!(bounds_of(&context, ">"), send);
    context.input.scroll_began = true;
    context.input.scroll = 100_000.0;
    for _ in 0..3 {
        context.frame(&mut target, &mut app);
    }
    // The pointer is parked inside the history over the long message,
    // which opens that row by design; move it away and settle so the
    // geometry comparisons below measure the closed-preview layout again.
    context.input.pointer = None;
    target = settle(&mut app, &mut context);
    assert!((bounds_of(&context, &long).y1 - bottom.y1).abs() < 1.0);
    assert_eq!(app.0.popup_size, size);
    assert_eq!(app.0.popup_mgr.snapshot()[0].messages[0].text, long);
    assert!(
        app.0
            .toasts
            .items
            .iter()
            .find(|t| t.card.id == first_id)
            .unwrap()
            .expanded
    );
    save_render(&target, "expanded-capped-history.bmp");
    context.input.text.push_str("nháp sau khi cuộn");
    context.frame(&mut target, &mut app);
    assert_eq!(app.0.popup_mgr.snapshot()[0].draft, "nháp sau khi cuộn");
    // RD-B: Escape dismisses only the composer; no floating text control.
    context.input.keys.push(cpui::Key::Escape);
    context.frame(&mut target, &mut app);
    settle(&mut app, &mut context);
    assert_eq!(app.0.editors[&first_id], "nháp sau khi cuộn");
    assert_eq!(app.0.popup_mgr.snapshot()[0].messages[0].text, long);
}

#[test]
fn compact_unread_history_starts_with_five_newest_and_scrolls_without_growing() {
    let mut app = popup();
    let add = |app: &mut Popup, index: usize| {
        app.0.popup_mgr.add(Message::display_only(
            "acct",
            "room",
            "Chat",
            "Alice",
            &format!("unread {index:02}"),
            &index.to_string(),
            false,
            0,
        ));
    };
    for index in 0..5 {
        add(&mut app, index);
    }
    let mut context = static_context();
    settle(&mut app, &mut context);
    let five_height = app.0.popup_size.1;
    let bounds_of = |context: &Context, text: &str| {
        context
            .accessibility()
            .nodes
            .iter()
            .find(|(_, n)| n.value() == Some(text) || n.label() == Some(text))
            .unwrap_or_else(|| panic!("missing {text}"))
            .1
            .bounds()
            .unwrap()
    };
    assert!(!context.accessibility().nodes.iter().any(|(_, n)| {
        n.value()
            .is_some_and(|s| s.to_lowercase().contains("cuộn lên"))
    }));
    let first = bounds_of(&context, "unread 00");
    let fifth = bounds_of(&context, "unread 04");
    let five_extent = fifth.y1 - first.y0;
    for index in 5..23 {
        add(&mut app, index);
    }
    let mut target = settle(&mut app, &mut context);
    let cue = "+18 tin cũ hơn — cuộn lên";
    let cue_bounds = bounds_of(&context, cue);
    let header = bounds_of(&context, "✕");
    let visible: Vec<_> = (0..23)
        .filter(|index| {
            let b = bounds_of(&context, &format!("unread {index:02}"));
            b.y0 >= header.y1 && b.y1 <= cue_bounds.y0
        })
        .collect();
    assert_eq!(
        visible,
        vec![18, 19, 20, 21, 22],
        "initial compact viewport"
    );
    let newest = bounds_of(&context, "unread 22");
    let oldest_visible = bounds_of(&context, "unread 18");
    assert!((newest.y1 - oldest_visible.y0 - five_extent).abs() < 1.0);
    assert!(
        (f64::from(app.0.popup_size.1 - five_height) - (cue_bounds.y1 - cue_bounds.y0 + 6.0)).abs()
            < 1.0,
        "only the older-message cue should grow a five-message card: five={five_height}, now={:?}, cue={cue_bounds:?}, extent={five_extent}",
        app.0.popup_size
    );
    let size = app.0.popup_size;
    let before_hover = target.snapshot().pixels.to_vec();
    context.input.pointer = Some((100.0, newest.y0 as f32));
    for _ in 0..3 {
        context.frame(&mut target, &mut app);
    }
    let hovered = target.snapshot();
    let scrollbar_x = 356..362;
    assert!(
        (oldest_visible.y0.ceil() as usize..newest.y1.floor() as usize).any(|y| scrollbar_x
            .clone()
            .any(|x| {
                let i = y * hovered.width as usize + x;
                before_hover[i] != hovered.pixels[i]
            })),
        "native scrollbar must paint on overflow/hover"
    );
    context.input.scroll_began = true;
    context.input.scroll = -100_000.0;
    for _ in 0..3 {
        context.frame(&mut target, &mut app);
    }
    let oldest = bounds_of(&context, "unread 00");
    assert!(oldest.y0 >= header.y1 && oldest.y1 < cue_bounds.y0);
    assert_eq!(app.0.popup_size, size);
    context.input.scroll_began = true;
    context.input.scroll = 100_000.0;
    for _ in 0..3 {
        context.frame(&mut target, &mut app);
    }
    // The pointer is still parked on the newest row from the scrollbar
    // check above, which hover-opens it; move it away and let the card
    // height animation finish so the geometry comparison below measures
    // the settled closed preview again.
    context.input.pointer = None;
    settle(&mut app, &mut context);
    assert_eq!(bounds_of(&context, "unread 22"), newest);
    add(&mut app, 23);
    settle(&mut app, &mut context);
    assert_eq!(app.0.popup_size, size);
    let latest = bounds_of(&context, "unread 23");
    assert!(latest.y0 >= header.y1 && latest.y1 <= cue_bounds.y0);
    assert_eq!(app.0.popup_mgr.snapshot()[0].messages.len(), 24);
    assert_eq!(app.0.popup_mgr.snapshot()[0].messages[0].text, "unread 00");
    assert_eq!(app.0.popup_mgr.overflow(), 0);
}

#[test]
fn compact_wrapped_history_is_capped_and_keeps_the_next_toast_visible() {
    let mut app = popup();
    let body = "long preview\nsecond line\nthird line\nfourth original line";
    for index in 0..23 {
        app.0.popup_mgr.add(Message::display_only(
            "acct",
            "room",
            "Chat",
            "Alice",
            body,
            &index.to_string(),
            false,
            0,
        ));
    }
    app.0.popup_mgr.add(message("next compact toast"));
    let mut context = static_context();
    let mut target = settle(&mut app, &mut context);
    assert!(
        app.0.popup_size.1 < 550.0,
        "compact history inflated the stack"
    );
    let bounds_of = |context: &Context, text: &str| {
        context
            .accessibility()
            .nodes
            .iter()
            .find(|(_, n)| n.value() == Some(text) || n.label() == Some(text))
            .unwrap()
            .1
            .bounds()
            .unwrap()
    };
    let next = bounds_of(&context, "next compact toast");
    let cue = bounds_of(&context, "+18 tin cũ hơn — cuộn lên");
    assert!(next.y0 > cue.y1 && next.y1 < f64::from(app.0.popup_size.1));
    let size = app.0.popup_size;
    context.input.pointer = Some((100.0, cue.y0 as f32 - 20.0));
    context.input.scroll_began = true;
    context.input.scroll = -100_000.0;
    for _ in 0..3 {
        context.frame(&mut target, &mut app);
    }
    assert_eq!(bounds_of(&context, "next compact toast"), next);
    assert_eq!(app.0.popup_size, size);
    let cards = app.0.popup_mgr.snapshot();
    assert_eq!(cards[0].messages.len(), 23);
    assert!(cards[0].messages.iter().all(|m| m.text == body));
}

// Exercise the real card renderer with a fake clock and an explicit motion
// preference, including on hosts where Windows animation is disabled.
struct AnimatedCards {
    app: NotifyApp,
    now: Instant,
    motion: bool,
    height: f32,
}

impl App for AnimatedCards {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let cards = self.app.popup_mgr.snapshot();
        self.app.toasts.sync(&cards, self.now, self.motion);
        let (_, content) = ui
            .column()
            .w_fill()
            .p(6.0)
            .gap(6.0)
            .children_with_response(|ui| {
                for card in &cards {
                    self.app
                        .card_ui(ui, card, 1.0, false, self.now, self.motion, None);
                }
            });
        self.height = content.rect().h;
    }
}

fn animated_frame(
    app: &mut AnimatedCards,
    context: &mut Context,
    target: &mut Offscreen,
    start: Instant,
    millis: u64,
) -> bool {
    app.now = start + Duration::from_millis(millis);
    context.input.time = Some(app.now);
    context.frame(target, app).repaint
}

// Attribute row controls to the card surface and editor controls to its
// footer composer. The footer may grow below unchanged source history.
// Another card is allowed to keep its own controls visible.
fn rendered_card_control_labels(context: &Context, app: &AnimatedCards, id: u64) -> Vec<String> {
    let &(x, y, w, h) = app.app.picker_card_rects.get(&id).expect("card surface");
    context.accessibility().nodes.iter().filter_map(|(_, node)| {
        let is_input = matches!(node.role(),
            cpui::accesskit::Role::TextInput | cpui::accesskit::Role::MultilineTextInput | cpui::accesskit::Role::PasswordInput);
        let label = node.label().unwrap_or("");
        if !is_input && ![">", "↶", "☺", "Trích dẫn", "Cảm xúc…",
            "❤️", "👍", "😆", "😮", "😢", "😡"].contains(&label) {
            return None;
        }
        let bounds = node.bounds().expect("control bounds");
        let center = (((bounds.x0 + bounds.x1) / 2.0) as f32,
            ((bounds.y0 + bounds.y1) / 2.0) as f32);
        let owned = if is_input || label == ">" {
            app.app.composer_overlay_rects.get(&id)
                .is_some_and(|rect| rect_contains(*rect, center))
        } else {
            rect_contains((x, y, w, h), center)
        };
        owned.then(|| if is_input { "composer".into() } else { label.into() })
    }).collect()
}

// Open through the renderer's real reply action, not a composer_open insertion.
fn open_animated_card_composer(
    app: &mut AnimatedCards,
    context: &mut Context,
    target: &mut Offscreen,
    start: Instant,
    millis: u64,
    id: u64,
) {
    let &(x, y, _, h) = app.app.message_rows.get(&(id, 0)).expect("message row");
    context.input.pointer = Some((x + 2.0, y + h / 2.0));
    for ms in (millis..=millis + 192).step_by(16) {
        animated_frame(app, context, target, start, ms);
    }
    let &(x, y, w, h) = app.app.picker_card_rects.get(&id).expect("card surface");
    let bounds = context.accessibility().nodes.iter().find_map(|(_, node)| {
        let bounds = node.bounds()?;
        let center = (((bounds.x0 + bounds.x1) / 2.0) as f32,
            ((bounds.y0 + bounds.y1) / 2.0) as f32);
        (node.label() == Some("↶") && rect_contains((x, y, w, h), center))
            .then_some(bounds)
    }).expect("allowed card reply action");
    context.input.pointer = Some((((bounds.x0 + bounds.x1) / 2.0) as f32,
        ((bounds.y0 + bounds.y1) / 2.0) as f32));
    context.input.pressed = true;
    animated_frame(app, context, target, start, millis + 208);
    context.input.released = true;
    animated_frame(app, context, target, start, millis + 224);
    for ms in (millis + 240..=millis + 432).step_by(16) {
        animated_frame(app, context, target, start, ms);
    }
    assert!(app.app.composer_open.contains(&id), "reply must open this card's composer");
    let controls = rendered_card_control_labels(context, app, id);
    for expected in ["composer", ">"] {
        assert!(controls.iter().any(|label| label == expected),
            "reply must render {expected}: {controls:?}");
    }
}

#[test]
fn locked_card_never_borrows_allowed_card_controls_during_two_second_leave_grace() {
    for locked_first in [false, true] {
        let start = Instant::now();
        let mut app = AnimatedCards { app: popup().0, now: start, motion: true, height: 0.0 };
        let allowed = Message::display_only("acct", "allowed", "Allowed A", "Alice",
            "allowed body", "a", true, 0);
        let mut locked = Message::display_only("acct", "locked", "Locked B", "Bob",
            "locked body", "b", true, 0);
        locked.interaction = Some(advisory(Some(false)));
        let (allowed_id, locked_id) = if locked_first {
            let b = app.app.popup_mgr.add(locked);
            (app.app.popup_mgr.add(allowed), b)
        } else {
            let a = app.app.popup_mgr.add(allowed);
            (a, app.app.popup_mgr.add(locked))
        };
        let mut context = Context::new(dark_theme());
        let mut target = Offscreen::new_transparent(380.0, 720.0, 1.0).unwrap();
        for _ in 0..8 { animated_frame(&mut app, &mut context, &mut target, start, 0); }
        // Reach idle first, then open A through its real reply action. Force
        // stale state on B too: a permission gate must dominate retained UI state.
        for ms in [7000, 7300] {
            animated_frame(&mut app, &mut context, &mut target, start, ms);
        }
        open_animated_card_composer(&mut app, &mut context, &mut target, start, 7350, allowed_id);
        for toast in &mut app.app.toasts.items { toast.expanded = true; }
        app.app.composer_open.insert(locked_id);
        for _ in 0..8 { animated_frame(&mut app, &mut context, &mut target, start, 7790); }
        let &(x, y, _, h) = app.app.message_rows.get(&(allowed_id, 0)).unwrap();
        context.input.pointer = Some((x + 2.0, y + h / 2.0));
        app.app.toasts.bulk_hover(true, start + Duration::from_millis(7800));
        for ms in (7800..=8200).step_by(16) {
            animated_frame(&mut app, &mut context, &mut target, start, ms);
        }
        let allowed_controls = rendered_card_control_labels(&context, &app, allowed_id);
        for expected in ["↶", "☺", "composer", ">"] {
            assert!(allowed_controls.iter().any(|label| label == expected),
                "positive control {expected}: {allowed_controls:?}");
        }
        assert!(rendered_card_control_labels(&context, &app, locked_id).is_empty());
        assert_static_text(&context.accessibility(), "Alice: allowed body");
        assert_static_text(&context.accessibility(), "Bob: locked body");
        context.input.pointer = None;
        app.app.toasts.bulk_hover(false, start + Duration::from_millis(8400));
        assert_eq!(app.app.toasts.restore_at(), Some(start + Duration::from_millis(10400)));
        for ms in [8400, 8900, 10399, 10400, 10700] {
            for _ in 0..4 { animated_frame(&mut app, &mut context, &mut target, start, ms); }
            assert_eq!(app.app.toasts.highlighted(), ms < 10400);
            let controls = rendered_card_control_labels(&context, &app, locked_id);
            assert!(controls.is_empty(),
                "locked B borrowed controls at {ms}ms, locked_first={locked_first}: {controls:?}");
            assert!(!app.app.composer_overlay_rects.contains_key(&locked_id));
            assert_static_text(&context.accessibility(), "Bob: locked body");
        }
    }
}

#[test]
fn late_same_id_advisory_readd_hides_real_renderer_controls_without_new_message() {
    let start = Instant::now();
    let mut app = AnimatedCards { app: popup().0, now: start, motion: true, height: 0.0 };
    let mut msg = Message::display_only("acct", "room", "Chat", "Alice",
        "late advisory body", "same-id", true, 0);
    let id = app.app.popup_mgr.add(msg.clone());
    app.app.popup_mgr.set_draft(id, "retained draft");
    let mut context = Context::new(dark_theme());
    let mut target = Offscreen::new_transparent(380.0, 600.0, 1.0).unwrap();
    for _ in 0..8 { animated_frame(&mut app, &mut context, &mut target, start, 0); }
    open_animated_card_composer(&mut app, &mut context, &mut target, start, 0, id);
    app.app.toasts.items[0].expanded = true;
    let &(x, y, _, h) = app.app.message_rows.get(&(id, 0)).unwrap();
    context.input.pointer = Some((x + 2.0, y + h / 2.0));
    for ms in (448..=832).step_by(16) {
        animated_frame(&mut app, &mut context, &mut target, start, ms);
    }
    let controls = rendered_card_control_labels(&context, &app, id);
    for expected in ["↶", "☺", "composer", ">"] {
        assert!(controls.iter().any(|label| label == expected),
            "unknown advisory must fail open: missing {expected} in {controls:?}");
    }
    assert_static_text(&context.accessibility(), "Alice: late advisory body");
    msg.interaction = Some(advisory(Some(false)));
    assert_eq!(app.app.popup_mgr.add(msg), id);
    for ms in (848..=1248).step_by(16) {
        animated_frame(&mut app, &mut context, &mut target, start, ms);
        let controls = rendered_card_control_labels(&context, &app, id);
        assert!(controls.is_empty(), "late advisory leaked controls at {ms}: {controls:?}");
        assert!(!app.app.composer_overlay_rects.contains_key(&id));
    }
    let cards = app.app.popup_mgr.snapshot();
    assert_eq!(cards.len(), 1);
    assert_eq!(cards[0].messages.len(), 1);
    assert_eq!(cards[0].message_count, 1);
    assert_eq!(cards[0].draft, "retained draft");
    assert_static_text(&context.accessibility(), "Alice: late advisory body");
}

#[test]
fn cr_b_cold_first_hidden_after_second_false_during_expanded_stack_leave_grace() {
    for expanded in [false, true] {
        let start = Instant::now();
        let mut app = AnimatedCards { app: popup().0, now: start, motion: true, height: 0.0 };
        let allowed = Message::display_only("acct", "other", "Other", "Alice",
            "allowed body", "other", true, 0);
        let first = Message::display_only("acct", "cold", "Cold", "Bob",
            "cold first body", "first", true, 0);
        let allowed_id = app.app.popup_mgr.add(allowed);
        let id = app.app.popup_mgr.add(first.clone());
        app.app.popup_mgr.set_draft(id, "retained cold draft");
        app.app.popup_mgr.set_quote_message(id, &first);
        let mut context = Context::new(dark_theme());
        let mut target = Offscreen::new_transparent(380.0, 900.0, 1.0).unwrap();
        for _ in 0..8 { animated_frame(&mut app, &mut context, &mut target, start, 0); }
        open_animated_card_composer(&mut app, &mut context, &mut target, start, 0, id);
        for toast in &mut app.app.toasts.items { toast.expanded = expanded; }
        for _ in 0..8 { animated_frame(&mut app, &mut context, &mut target, start, 448); }
        let controls = rendered_card_control_labels(&context, &app, id);
        for expected in ["composer", ">"] {
            assert!(controls.iter().any(|label| label == expected),
                "cold unknown must fail open: missing {expected} in {controls:?}");
        }
        context.input.pointer = None;
        app.app.toasts.bulk_hover(true, start + Duration::from_millis(500));
        app.app.toasts.bulk_hover(false, start + Duration::from_millis(600));
        let mut second = first.clone();
        second.message_id = "second".into();
        second.interaction = Some(advisory(Some(false)));
        app.app.popup_mgr.add(second);
        for ms in [600, 1000, 2599, 2600, 2900] {
            for _ in 0..8 { animated_frame(&mut app, &mut context, &mut target, start, ms); }
            assert!(rendered_card_control_labels(&context, &app, id).is_empty(),
                "conversation false leaked at {ms}, expanded={expanded}");
            assert!(!app.app.composer_overlay_rects.contains_key(&id));
            assert!(app.app.toasts.items.iter().find(|t| t.card.id == id).unwrap()
                .card.messages.iter().all(|msg| !msg.can_reply()));
        }
        let card = app.app.popup_mgr.snapshot().into_iter().find(|c| c.id == id).unwrap();
        assert_eq!(card.draft, "retained cold draft");
        assert_eq!(card.message_count, 2);
        assert!(app.app.popup_mgr.snapshot().iter().find(|c| c.id == allowed_id).unwrap()
            .message.can_reply());
    }
}

fn surface_alpha(target: &Offscreen) -> u32 {
    let image = target.snapshot();
    image.pixels[12 * image.width as usize + image.width as usize / 2] >> 24
}

#[test]
fn idle_one_line_starts_with_fade_and_width_at_seven_seconds_and_eases_height() {
    let start = Instant::now();
    let mut app = AnimatedCards { app: popup().0, now: start, motion: true, height: 0.0 };
    app.app.popup_mgr.add(message("one\ntwo\nthree\nfour"));
    let mut context = Context::new(dark_theme());
    let mut target = Offscreen::new_transparent(380.0, 600.0, 1.0).unwrap();
    for _ in 0..8 { animated_frame(&mut app, &mut context, &mut target, start, 0); }
    animated_frame(&mut app, &mut context, &mut target, start, 6999);
    assert_static_text(&context.accessibility(), "one\ntwo\nthree...");
    let full_height = app.app.toasts.items[0].visuals(app.now, true).1;
    // CPUI responses report the previous layout. Settle the new one-line
    // intrinsic endpoint at the deadline without advancing the animation clock.
    for _ in 0..4 { animated_frame(&mut app, &mut context, &mut target, start, 7000); }
    assert_static_text(&context.accessibility(), "one...");
    assert!(app.app.toasts.items[0].content_height < full_height,
        "one-line layout must establish a smaller height target at seven seconds");
    assert_eq!(app.app.toasts.items[0].visuals(app.now, true).1, full_height);
    assert_eq!(app.app.toasts.width_dim(), 0.0);
    animated_frame(&mut app, &mut context, &mut target, start, 7090);
    let halfway = app.app.toasts.items[0].visuals(app.now, true).1;
    assert!(halfway < full_height && halfway > app.app.toasts.items[0].content_height);
    assert!(app.app.toasts.width_dim() > 0.0 && app.app.toasts.width_dim() < 1.0);
    for _ in 0..4 { animated_frame(&mut app, &mut context, &mut target, start, 7300); }
    assert_static_text(&context.accessibility(), "one...");
    assert_eq!(app.app.toasts.width_dim(), 1.0);
    assert_eq!(app.app.toasts.items[0].visuals(app.now, true).1, app.app.toasts.items[0].content_height);
    app.app.toasts.items[0].interact(true, false, app.now);
    animated_frame(&mut app, &mut context, &mut target, start, 7316);
    assert_static_text(&context.accessibility(), "one\ntwo\nthree...");
    assert!(!app.app.toasts.items[0].expanded);
}

#[test]
fn idle_fade_interpolates_both_ways_reverses_on_hover_and_restores_on_arrival() {
    let start = Instant::now();
    let mut app = AnimatedCards {
        app: popup().0,
        now: start,
        motion: true,
        height: 0.0,
    };
    let mut msg = Message::display_only("acct", "room", "Chat", "Alice", "fade body", "1", true, 0);
    app.app.popup_mgr.add(msg.clone());
    let mut context = Context::new(dark_theme());
    let mut target = Offscreen::new_transparent(380.0, 600.0, 1.0).unwrap();
    for _ in 0..8 {
        animated_frame(&mut app, &mut context, &mut target, start, 0);
    }
    let height = app.height;
    assert_eq!(surface_alpha(&target), 255);
    animated_frame(&mut app, &mut context, &mut target, start, 6999);
    assert_eq!(surface_alpha(&target), 255);
    animated_frame(&mut app, &mut context, &mut target, start, 7000);
    animated_frame(&mut app, &mut context, &mut target, start, 7016);
    let fading = surface_alpha(&target);
    assert!((27..255).contains(&fading), "dimming snapped: {fading}");
    animated_frame(&mut app, &mut context, &mut target, start, 7032);
    let darker = surface_alpha(&target);
    assert!(darker < fading && darker > 26);

    let tree = context.accessibility();
    let close = tree
        .nodes
        .iter()
        .find(|(_, n)| n.label() == Some("✕"))
        .unwrap()
        .1
        .bounds()
        .unwrap();
    context.input.pointer = Some((
        ((close.x0 + close.x1) / 2.0) as f32,
        ((close.y0 + close.y1) / 2.0) as f32,
    ));
    animated_frame(&mut app, &mut context, &mut target, start, 7048);
    assert!(app.app.toasts.items[0].dim_at.is_none());
    let turning = surface_alpha(&target);
    animated_frame(&mut app, &mut context, &mut target, start, 7064);
    let restoring = surface_alpha(&target);
    assert!(
        restoring >= turning && restoring < 255,
        "hover snapped: {turning} -> {restoring}"
    );
    for ms in (7080..=7352).step_by(16) {
        animated_frame(&mut app, &mut context, &mut target, start, ms);
    }
    assert_eq!(surface_alpha(&target), 255);
    assert_eq!(app.height, height);
    assert!(!app.app.toasts.items[0].expanded);

    context.input.pointer = None;
    animated_frame(&mut app, &mut context, &mut target, start, 7368);
    assert_eq!(
        app.app.toasts.items[0].dim_at,
        Some(start + Duration::from_millis(9368))
    );
    animated_frame(&mut app, &mut context, &mut target, start, 9367);
    assert_eq!(surface_alpha(&target), 255);
    animated_frame(&mut app, &mut context, &mut target, start, 9368);
    for ms in (9384..=9656).step_by(16) {
        animated_frame(&mut app, &mut context, &mut target, start, ms);
    }
    assert!((25..=27).contains(&surface_alpha(&target)));
    assert!(
        !animated_frame(&mut app, &mut context, &mut target, start, 9672),
        "finished fade must stop repainting"
    );

    msg.message_id = "2".to_string();
    app.app.popup_mgr.add(msg);
    animated_frame(&mut app, &mut context, &mut target, start, 9688);
    animated_frame(&mut app, &mut context, &mut target, start, 9704);
    let incoming = surface_alpha(&target);
    assert!(
        (27..255).contains(&incoming),
        "incoming snapped: {incoming}"
    );
    for ms in (9720..=9992).step_by(16) {
        animated_frame(&mut app, &mut context, &mut target, start, ms);
    }
    assert_eq!(surface_alpha(&target), 255);
    assert_eq!(app.app.toasts.items[0].entered, start);
}

#[test]
fn card_height_animates_layout_reversals_and_keeps_following_toast_and_draft() {
    let start = Instant::now();
    let mut app = AnimatedCards {
        app: popup().0,
        now: start,
        motion: true,
        height: 0.0,
    };
    let msg = Message::display_only(
        "acct",
        "room",
        "Chat",
        "Alice",
        &"full line\n".repeat(80),
        "1",
        true,
        0,
    );
    let id = app.app.popup_mgr.add(msg);
    app.app.popup_mgr.add(message("following toast"));
    let mut context = Context::new(dark_theme());
    let mut target = Offscreen::new_transparent(380.0, 720.0, 1.0).unwrap();
    for _ in 0..8 {
        animated_frame(&mut app, &mut context, &mut target, start, 0);
    }
    let compact = app.height;
    let compact_card = app.app.toasts.items[0].content_height;
    let following_y = |context: &Context| {
        context
            .accessibility()
            .nodes
            .iter()
            .find(|(_, n)| n.value() == Some("following toast"))
            .unwrap()
            .1
            .bounds()
            .unwrap()
            .y0
    };
    let compact_next = following_y(&context);
    app.app.toasts.items[0].expanded = true;
    app.app.toasts.items[0].read_messages = app.app.popup_mgr.snapshot()[0].messages.to_vec();
    app.app.toasts.items[0].focus_editor = true;
    for ms in (16..=64).step_by(16) {
        animated_frame(&mut app, &mut context, &mut target, start, ms);
    }
    let opening = app.height;
    let opening_next = following_y(&context);
    let expanded_target = compact + app.app.toasts.items[0].content_height - compact_card;
    assert!(opening > compact && opening < expanded_target, "height snapped on expansion: compact={compact}, opening={opening}, target={expanded_target}");
    assert!(opening_next > compact_next);
    app.app.toasts.items[0].expanded = false;
    app.app.toasts.items[0].read_messages.clear();
    let mut closing = Vec::new();
    for ms in (80..=192).step_by(16) {
        animated_frame(&mut app, &mut context, &mut target, start, ms);
        closing.push(app.height);
    }
    assert!(
        closing.iter().any(|&h| h > compact + 0.5 && h < opening),
        "collapse did not pass through intermediate layout heights: {closing:?}"
    );
    assert!(
        (app.height - compact).abs() < 1.0,
        "collapse did not finish: {} vs {compact}",
        app.height
    );

    app.app.toasts.items[0].expanded = true;
    app.app.toasts.items[0].read_messages = app.app.popup_mgr.snapshot()[0].messages.to_vec();
    app.app.toasts.items[0].focus_editor = true;
    for ms in (208..=704).step_by(16) {
        animated_frame(&mut app, &mut context, &mut target, start, ms);
    }
    assert!(app.height > opening + 20.0);
    assert!((app.height - expanded_target).abs() < 1.0);
    assert!(
        (following_y(&context) - compact_next - f64::from(expanded_target - compact)).abs() < 1.0
    );
    // Reading and reply are separate layers. Seed the editor explicitly
    // here; real reply-action behavior has dedicated renderer tests.
    app.app.composer_open.insert(id);
    app.app.toasts.items[0].focus_editor = true;
    for _ in 0..8 {
        animated_frame(&mut app, &mut context, &mut target, start, 704);
    }
    let focus = context.accessibility().focus;
    context.input.text.push_str("animation draft");
    animated_frame(&mut app, &mut context, &mut target, start, 720);
    assert_eq!(app.app.popup_mgr.snapshot()[0].draft, "animation draft");
    let mut msg = Message::display_only(
        "acct",
        "room",
        "Chat",
        "Bob",
        "incoming during expansion",
        "2",
        true,
        0,
    );
    msg.timestamp = 1_700_000_000;
    assert_eq!(app.app.popup_mgr.add(msg), id);
    for ms in (736..=1104).step_by(16) {
        animated_frame(&mut app, &mut context, &mut target, start, ms);
    }
    assert_eq!(context.accessibility().focus, focus);
    assert_eq!(app.app.popup_mgr.snapshot()[0].draft, "animation draft");
    let expanded = app.height;
    let expanded_next = following_y(&context);
    app.app.toasts.items[0].expanded = false;
    app.app.toasts.items[0].read_messages.clear();
    for ms in (1120..=1184).step_by(16) {
        animated_frame(&mut app, &mut context, &mut target, start, ms);
    }
    assert!(app.height < expanded && app.height > compact + 20.0);
    assert!(following_y(&context) < expanded_next && following_y(&context) > compact_next);
    for ms in (1200..=1600).step_by(16) {
        animated_frame(&mut app, &mut context, &mut target, start, ms);
    }
    assert_eq!(app.app.editors[&id], "animation draft");
    assert_eq!(app.app.popup_mgr.snapshot()[0].messages.len(), 2);
    assert!(!animated_frame(
        &mut app,
        &mut context,
        &mut target,
        start,
        1616
    ));
}

#[test]
fn reduced_motion_snaps_card_fade_and_height_without_waiting_for_time() {
    for (motion, theme) in [
        (false, dark_theme()),
        (true, {
            let mut theme = dark_theme();
            theme.motion = 0.0;
            theme
        }),
    ] {
        let start = Instant::now();
        let mut app = AnimatedCards {
            app: popup().0,
            now: start,
            motion,
            height: 0.0,
        };
        app.app.popup_mgr.add(message(&"line\n".repeat(80)));
        let mut context = Context::new(theme);
        let mut target = Offscreen::new_transparent(380.0, 600.0, 1.0).unwrap();
        for _ in 0..8 {
            animated_frame(&mut app, &mut context, &mut target, start, 0);
        }
        let compact = app.height;
        animated_frame(&mut app, &mut context, &mut target, start, 7000);
        assert!((25..=27).contains(&surface_alpha(&target)));
        app.app.toasts.items[0].expanded = true;
        app.app.toasts.items[0].read_messages = app.app.popup_mgr.snapshot()[0].messages.to_vec();
        for _ in 0..8 {
            animated_frame(&mut app, &mut context, &mut target, start, 7000);
        }
        assert_eq!(surface_alpha(&target), 255);
        assert!(app.height > compact + 40.0);
        app.app.toasts.items[0].expanded = false;
        app.app.toasts.items[0].read_messages.clear();
        for _ in 0..8 {
            animated_frame(&mut app, &mut context, &mut target, start, 7000);
        }
        assert!((app.height - compact).abs() < 1.0);
        assert!(!animated_frame(
            &mut app,
            &mut context,
            &mut target,
            start,
            7000
        ));
    }
}

#[test]
fn transitions_after_long_idle_start_their_clock_at_retarget() {
    let mgr = Manager::new(None);
    let mut msg = Message::display_only("acct", "room", "Chat", "Alice", "idle", "1", true, 0);
    mgr.add(msg.clone());
    let start = Instant::now();
    let mut stack = ToastStack::default();
    stack.sync(&mgr.snapshot(), start, true);
    let toast = &mut stack.items[0];
    toast.content_height = 100.0;
    assert_eq!(toast.visuals(start, true), (0.0, 100.0, false));
    let deadline = start + toast::ARRIVAL_BRIGHT;
    // No frames at all between initial layout and the deadline.
    assert_eq!(toast.visuals(deadline, true), (0.0, 100.0, true));
    let fading = toast.visuals(deadline + Duration::from_millis(45), true);
    assert!(fading.0 > 0.0 && fading.0 < 1.0);
    let idle = start + Duration::from_secs(20);
    assert_eq!(toast.visuals(idle, true).0, 1.0);
    toast.content_height = 300.0;
    assert_eq!(toast.visuals(idle, true).1, 100.0);
    let growing = toast.visuals(idle + Duration::from_millis(45), true).1;
    assert!(growing > 100.0 && growing < 300.0);
    toast.visuals(start + Duration::from_secs(30), true);
    msg.message_id = "2".into();
    mgr.add(msg);
    let incoming = start + Duration::from_secs(60);
    stack.sync(&mgr.snapshot(), incoming, true);
    assert_eq!(stack.items[0].visuals(incoming, true).0, 1.0);
    let restoring = stack.items[0]
        .visuals(incoming + Duration::from_millis(45), true)
        .0;
    assert!(restoring > 0.0 && restoring < 1.0);
}

#[test]
fn bulk_hover_restores_each_deadline_and_expanded_state_after_two_seconds() {
    let mgr = Manager::new(None);
    for _ in 0..3 {
        mgr.show_demo();
    }
    let start = Instant::now();
    let mut stack = ToastStack::default();
    stack.sync(&mgr.snapshot(), start, false);
    stack.items[1].dim_at = Some(start + Duration::from_secs(1));
    stack.items[2].expanded = true;
    stack.items[2].interact(false, false, start);
    assert!(stack.bulk_hover(true, start + Duration::from_secs(3)));
    let deadlines: Vec<_> = stack.items.iter().map(|t| t.dim_at).collect();
    stack.sync(&mgr.snapshot(), start + Duration::from_secs(30), false);
    assert_eq!(
        stack.items.iter().map(|t| t.dim_at).collect::<Vec<_>>(),
        deadlines
    );
    assert_eq!(
        stack.time(start + Duration::from_secs(30)),
        start + Duration::from_secs(3)
    );
    assert!(stack.bulk_hover(false, start + Duration::from_secs(30)));
    assert_eq!(stack.restore_at(), Some(start + Duration::from_secs(32)));
    stack.sync(&mgr.snapshot(), start + Duration::from_millis(31999), false);
    assert!(stack.highlighted());
    stack.sync(&mgr.snapshot(), start + Duration::from_secs(32), false);
    assert!(!stack.highlighted());
    assert_eq!(stack.items[0].dim_at, Some(start + Duration::from_secs(36)));
    assert!(!stack.items[0].dimmed(start + Duration::from_millis(35999)));
    assert!(stack.items[0].dimmed(start + Duration::from_secs(36)));
    assert!(stack.items[1].dimmed(start + Duration::from_secs(32)));
    assert!(stack.items[2].expanded);
    assert!(stack.items[2].dim_at.is_none());
}

#[test]
fn bulk_hover_freezes_partial_fade_height_entry_and_exit_without_losing_their_phase() {
    let mgr = Manager::new(None);
    let id = mgr.show_demo();
    let entry_id = mgr.show_demo();
    let start = Instant::now();
    let mut stack = ToastStack::default();
    stack.sync(&mgr.snapshot(), start, true);
    let first = stack
        .items
        .iter_mut()
        .find(|toast| toast.card.id == id)
        .unwrap();
    first.content_height = 100.0;
    first.visuals(start, true);
    first.content_height = 300.0;
    first.dim_at = Some(start);
    mgr.dismiss(id);
    stack.sync(&mgr.snapshot(), start + Duration::from_millis(15), true);
    stack
        .items
        .iter_mut()
        .find(|toast| toast.card.id == id)
        .unwrap()
        .visuals(start + Duration::from_millis(15), true);
    let pause = start + Duration::from_millis(45);
    let before = stack
        .items
        .iter_mut()
        .find(|toast| toast.card.id == id)
        .unwrap()
        .visuals(pause, true);
    let entry = stack
        .items
        .iter()
        .find(|toast| toast.card.id == entry_id)
        .unwrap()
        .progress(pause, true);
    assert!(before.0 > 0.0 && before.0 < 1.0);
    assert!(before.1 > 100.0 && before.1 < 300.0);
    let exit = stack
        .items
        .iter()
        .find(|toast| toast.card.id == id)
        .unwrap()
        .progress(pause, true);
    assert!(exit > 0.0 && exit < 1.0);
    stack.bulk_hover(true, pause);
    stack.sync(&mgr.snapshot(), start + Duration::from_secs(10), true);
    let frozen = stack.time(start + Duration::from_secs(10));
    assert_eq!(
        stack
            .items
            .iter_mut()
            .find(|toast| toast.card.id == id)
            .unwrap()
            .visuals(frozen, true),
        before
    );
    assert_eq!(
        stack
            .items
            .iter()
            .find(|toast| toast.card.id == entry_id)
            .unwrap()
            .progress(frozen, true),
        entry
    );
    assert_eq!(
        stack
            .items
            .iter()
            .find(|toast| toast.card.id == id)
            .unwrap()
            .progress(frozen, true),
        exit
    );
    stack.bulk_hover(false, start + Duration::from_secs(10));
    let restored = start + Duration::from_secs(12);
    stack.sync(&mgr.snapshot(), restored, true);
    assert_eq!(
        stack
            .items
            .iter_mut()
            .find(|toast| toast.card.id == id)
            .unwrap()
            .visuals(restored, true),
        before
    );
    assert!(
        (stack
            .items
            .iter()
            .find(|toast| toast.card.id == id)
            .unwrap()
            .progress(restored, true)
            - exit)
            .abs()
            < 0.0001
    );
    assert!(
        (stack
            .items
            .iter()
            .find(|toast| toast.card.id == entry_id)
            .unwrap()
            .progress(restored, true)
            - entry)
            .abs()
            < 0.0001
    );
    let after = stack
        .items
        .iter_mut()
        .find(|toast| toast.card.id == id)
        .unwrap()
        .visuals(restored + Duration::from_millis(16), true);
    assert!(after.0 > before.0 && after.1 > before.1);
    stack.sync(&mgr.snapshot(), restored + toast::EXIT, true);
    assert_eq!(stack.items.len(), 1);
}

#[test]
fn bulk_hover_arrivals_start_seven_seconds_on_leave_and_reentry_preserves_remaining_time() {
    for motion in [false, true] {
        let mgr = Manager::new(None);
        let mut msg = Message::display_only("acct", "room", "Chat", "Alice", "one", "1", true, 0);
        let id = mgr.add(msg.clone());
        mgr.show_demo();
        let start = Instant::now();
        let mut stack = ToastStack::default();
        stack.sync(&mgr.snapshot(), start, motion);
        stack.items[0].expanded = true;
        stack.bulk_hover(true, start + Duration::from_secs(3));
        mgr.set_draft(id, "draft during bulk hover");
        msg.message_id = "2".into();
        assert_eq!(mgr.add(msg.clone()), id);
        let new_id = mgr.show_demo();
        stack.sync(&mgr.snapshot(), start + Duration::from_secs(20), motion);
        // Both update() and popup_ui() reconcile: repeated sync must not reset arrivals.
        stack.sync(&mgr.snapshot(), start + Duration::from_secs(30), motion);
        stack.bulk_hover(false, start + Duration::from_secs(40));
        stack.bulk_hover(true, start + Duration::from_secs(41));
        stack.sync(&mgr.snapshot(), start + Duration::from_secs(100), motion);
        stack.bulk_hover(false, start + Duration::from_secs(100));
        stack.sync(&mgr.snapshot(), start + Duration::from_secs(102), motion);
        assert!(!stack.highlighted());
        for id in [id, new_id] {
            let toast = stack.items.iter().find(|t| t.card.id == id).unwrap();
            assert_eq!(toast.dim_at, Some(start + Duration::from_secs(106)));
        }
        assert_eq!(stack.items[0].card.message_count, 2);
        assert_eq!(stack.items[0].card.messages.len(), 2);
        assert_eq!(stack.items[0].card.draft, "draft during bulk hover");
        assert!(stack.items[0].expanded);
        assert_eq!(
            stack.items[1].dim_at,
            Some(start + Duration::from_secs(106))
        );
        assert!(!stack.items[1].dimmed(start + Duration::from_millis(105999)));
        assert!(stack.items[1].dimmed(start + Duration::from_secs(106)));
        // A subsequent pause with an arrival during the grace period gets its own 7 seconds.
        stack.bulk_hover(true, start + Duration::from_secs(110));
        stack.bulk_hover(false, start + Duration::from_secs(120));
        let grace_id = mgr.show_demo();
        stack.sync(&mgr.snapshot(), start + Duration::from_secs(121), motion);
        stack.sync(&mgr.snapshot(), start + Duration::from_secs(122), motion);
        assert_eq!(
            stack
                .items
                .iter()
                .find(|t| t.card.id == grace_id)
                .unwrap()
                .dim_at,
            Some(start + Duration::from_secs(128))
        );
        mgr.clear();
        stack.bulk_hover(true, start + Duration::from_secs(130));
        stack.sync(&[], start + Duration::from_secs(140), motion);
        assert!(!stack.highlighted());
        stack.sync(&[], start + Duration::from_secs(140) + toast::EXIT, motion);
        assert!(stack.items.is_empty());
        mgr.show_demo();
        stack.sync(&mgr.snapshot(), start + Duration::from_secs(150), motion);
        assert_eq!(
            stack.items[0].dim_at,
            Some(start + Duration::from_secs(157))
        );
    }
}

#[test]
fn bulk_hover_respects_manager_cap_without_accumulating_new_frozen_exits() {
    let mgr = Manager::new(None);
    let ids: Vec<_> = (0..5).map(|_| mgr.show_demo()).collect();
    let start = Instant::now();
    let mut stack = ToastStack::default();
    stack.sync(&mgr.snapshot(), start, true);
    mgr.dismiss(ids[0]);
    stack.sync(&mgr.snapshot(), start + Duration::from_millis(10), true);
    mgr.show_demo();
    stack.sync(&mgr.snapshot(), start + Duration::from_millis(20), true);
    assert_eq!(stack.items.len(), 6);
    let pause = start + Duration::from_millis(30);
    let exit = stack
        .items
        .iter()
        .find(|toast| toast.card.id == ids[0])
        .unwrap()
        .progress(pause, true);
    stack.bulk_hover(true, pause);
    for i in 0..50 {
        mgr.show_demo();
        let now = start + Duration::from_secs(10 + i);
        let cards = mgr.snapshot();
        stack.sync(&cards, now, true);
        assert_eq!(cards.len(), 5);
        assert_eq!(
            stack.items.len(),
            6,
            "only the pre-pause exit may remain beside the 5 active cards"
        );
        let count_id = |id| stack.items.iter().filter(|toast| toast.card.id == id).count();
        assert_eq!(count_id(ids[0]), 1, "expected exactly one frozen exit");
        for card in &cards {
            assert_ne!(card.id, ids[0]);
            assert_eq!(
                count_id(card.id),
                1,
                "expected one active card for ID {}",
                card.id
            );
        }
        assert_eq!(
            stack
                .items
                .iter()
                .find(|toast| toast.card.id == ids[0])
                .unwrap()
                .progress(stack.time(now), true),
            exit
        );
        assert!(stack
            .items
            .iter()
            .filter(|toast| toast.card.id != ids[0])
            .all(|t| cards.iter().any(|c| c.id == t.card.id)));
    }
    assert_eq!(mgr.overflow(), 50);
    stack.bulk_hover(false, start + Duration::from_secs(100));
    let restore = start + Duration::from_secs(102);
    stack.sync(&mgr.snapshot(), restore, true);
    assert!(
        (stack
            .items
            .iter()
            .find(|toast| toast.card.id == ids[0])
            .unwrap()
            .progress(restore, true)
            - exit)
            .abs()
            < 0.0001
    );
    stack.sync(&mgr.snapshot(), restore + toast::EXIT, true);
    assert_eq!(stack.items.len(), 5);
}

struct TimedPopup {
    app: NotifyApp,
    now: Instant,
    motion: bool,
}

impl App for TimedPopup {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.app.popup_ui_at(ui, self.now, self.motion);
    }
}

fn timed_popup_frame(
    app: &mut TimedPopup,
    context: &mut Context,
    target: &mut Offscreen,
    now: Instant,
) -> (bool, Option<Instant>, bool) {
    app.now = now;
    context.input.time = Some(now);
    let old_position = app.app.popup_pos;
    let output = context.frame(target, app);
    // Model a stationary desktop pointer when the right/bottom-anchored popup
    // moves on resize. Keeping local coordinates would move it off the button.
    if let Some((x, y)) = context.input.pointer.as_mut() {
        *x += old_position.0 - app.app.popup_pos.0;
        *y += old_position.1 - app.app.popup_pos.1;
    }
    if let Some(size) = output.window_size {
        *target = Offscreen::new_transparent(size.0, size.1, 1.0).unwrap();
    }
    (output.repaint, output.wake, output.close_window)
}

#[test]
fn dismiss_all_hover_paints_every_toast_bright_then_restores_and_does_not_busy_loop() {
    for motion in [false, true] {
        let start = Instant::now();
        let mut app = TimedPopup {
            app: popup().0,
            now: start,
            motion,
        };
        // The offscreen harness resolves a work area only for the opt-in
        // fake display; the real Windows helper falls back to the primary
        // monitor. This test checks the dimmed/hover width resize.
        #[cfg(not(windows))]
        {
            app.app.monitor = winutil::OFFSCREEN_MONITOR.into();
        }
        app.app.popup_mgr.add(message("bulk body"));
        app.app.popup_mgr.add(message("second bulk body"));
        let mut context = Context::new(dark_theme());
        let mut target = Offscreen::new_transparent(380.0, 600.0, 1.0).unwrap();
        for _ in 0..8 {
            timed_popup_frame(&mut app, &mut context, &mut target, start);
        }
        for ms in (7000..=7400).step_by(16) {
            timed_popup_frame(
                &mut app,
                &mut context,
                &mut target,
                start + Duration::from_millis(ms),
            );
        }
        let (dim_width, dim_height, dim_pixels) = {
            let image = target.snapshot();
            (
                image.width as usize,
                image.height as usize,
                image.pixels.to_vec(),
            )
        };
        assert!((25..=27).contains(&surface_alpha(&target)));
        let bounds = context
            .accessibility()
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
        for ms in (7500..=8000).step_by(16) {
            timed_popup_frame(
                &mut app,
                &mut context,
                &mut target,
                start + Duration::from_millis(ms),
            );
        }
        assert!(app.app.toasts.highlighted());
        let bright = target.snapshot();
        assert_eq!(dim_width, 190);
        assert_eq!(bright.width, 380);
        let mut card_rows = 0;
        let x = dim_width / 2;
        for y in 0..dim_height.min(bright.height as usize) {
            let dim_pixel = y * dim_width + x;
            // The snapshots have different strides after width restoration;
            // compare the same distance from their anchored right edge.
            let bright_pixel = y * bright.width as usize + bright.width as usize - dim_width + x;
            if (25..=27).contains(&(dim_pixels[dim_pixel] >> 24))
                && bright.pixels[bright_pixel] >> 24 == 255
            {
                card_rows += 1;
            }
        }
        assert!(
            card_rows > 50,
            "both dimmed card surfaces must become fully bright"
        );
        let paused = timed_popup_frame(
            &mut app,
            &mut context,
            &mut target,
            start + Duration::from_secs(20),
        );
        assert!(
            !paused.0 && paused.1.is_none(),
            "bulk hover must sleep after settling"
        );
        context.input.pointer = None;
        timed_popup_frame(
            &mut app,
            &mut context,
            &mut target,
            start + Duration::from_secs(21),
        );
        // CPUI's button hover animation advances on frame deltas, not repeated
        // frames at one timestamp; let that animation settle before checking idle.
        for ms in (21016..=21500).step_by(16) {
            timed_popup_frame(
                &mut app,
                &mut context,
                &mut target,
                start + Duration::from_millis(ms),
            );
        }
        timed_popup_frame(
            &mut app,
            &mut context,
            &mut target,
            start + Duration::from_millis(22999),
        );
        assert_eq!(surface_alpha(&target), 255);
        let wake = timed_popup_frame(
            &mut app,
            &mut context,
            &mut target,
            start + Duration::from_millis(22999),
        );
        assert!(!wake.0);
        assert!(wake.1.is_some(), "grace period must schedule the restore");
        timed_popup_frame(
            &mut app,
            &mut context,
            &mut target,
            start + Duration::from_secs(23),
        );
        // The restore shrinks the native window. The offscreen replacement is
        // blank until the following frame paints into its new allocation.
        timed_popup_frame(
            &mut app,
            &mut context,
            &mut target,
            start + Duration::from_secs(23),
        );
        assert!((25..=27).contains(&surface_alpha(&target)));
        assert!(!app.app.toasts.highlighted());
        for _ in 0..3 {
            timed_popup_frame(
                &mut app,
                &mut context,
                &mut target,
                start + Duration::from_secs(24),
            );
        }
        assert!(
            !timed_popup_frame(
                &mut app,
                &mut context,
                &mut target,
                start + Duration::from_secs(25)
            )
            .0
        );
        save_render(&target, "bulk-hover-restored.bmp");
    }
}

#[test]
fn popup_close_discards_bulk_pause_and_accepts_a_fresh_stack() {
    let mut app = popup();
    app.0.popup_mgr.show_demo();
    let now = Instant::now();
    app.0.toasts.sync(&app.0.popup_mgr.snapshot(), now, false);
    app.0.toasts.bulk_hover(true, now);
    assert!(app.0.close_requested(popup_window()));
    assert!(!app.0.toasts.highlighted());
    assert!(app.0.toasts.items.is_empty());
    app.0.popup_mgr.show_demo();
    app.0.toasts.sync(&app.0.popup_mgr.snapshot(), now, false);
    assert_eq!(
        app.0.toasts.items[0].dim_at,
        Some(now + toast::ARRIVAL_BRIGHT)
    );
}

struct MainForm(NotifyApp);
impl App for MainForm {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.0.main_ui(ui);
    }
}

#[test]
fn main_ui_has_only_connection_inputs_without_reply_controls_even_with_popup_message() {
    const FILTER_KEYWORD: &str = "filter-keyword-fixture";
    const FILTER_CONVERSATION: &str = "filter-conversation-fixture";
    const FILTER_ACCOUNT: &str = "filter-account-fixture";

    for with_message in [false, true] {
        let mut popup = popup();
        popup
            .0
            .popup_mgr
            .set_filter(zrust_notify_cpui::cards::ToastFilter {
                version: zrust_notify_cpui::cards::FILTER_SCHEMA_VERSION,
                enabled: false,
                keyword: FILTER_KEYWORD.into(),
                conversation: FILTER_CONVERSATION.into(),
                account: FILTER_ACCOUNT.into(),
                selected: false,
                selected_group: None,
                selected_name: String::new(),
            });
        let id = if with_message {
            let id = popup.0.popup_mgr.show_demo();
            popup.0.popup_mgr.set_draft(id, "popup-only draft");
            let mut context = static_context();
            settle(&mut popup, &mut context);
            Some(id)
        } else {
            None
        };
        let mut app = MainForm(popup.0);
        app.0.node_url = "https://connection-fixture.invalid".into();
        app.0.token = "connection-token-fixture".into();
        app.0.account = "connection-account-fixture".into();
        app.0.thread = "connection-thread-fixture".into();
        let mut context = static_context();
        let mut target = Offscreen::new_transparent(720.0, 1600.0, 1.0).unwrap();
        for _ in 0..3 {
            context.frame(&mut target, &mut app);
        }
        let tree = context.accessibility();
        let inputs: Vec<_> = tree
            .nodes
            .iter()
            .filter(|(_, node)| {
                matches!(
                    node.role(),
                    cpui::accesskit::Role::TextInput
                        | cpui::accesskit::Role::MultilineTextInput
                        | cpui::accesskit::Role::PasswordInput
                )
            })
            .map(|(_, node)| node)
            .collect();
        assert_eq!(
            inputs.len(),
            7,
            "three toast-filter and four connection inputs remain"
        );
        assert_eq!(
            inputs
                .iter()
                .filter(|node| node.role() == cpui::accesskit::Role::PasswordInput)
                .count(),
            1,
            "exactly the connection token is a password input"
        );
        assert_eq!(
            inputs
                .iter()
                .filter(|node| node.role() == cpui::accesskit::Role::TextInput)
                .count(),
            6,
            "filter and non-secret connection fields remain ordinary inputs"
        );
        for expected in [
            FILTER_KEYWORD,
            FILTER_CONVERSATION,
            FILTER_ACCOUNT,
            app.0.node_url.as_str(),
            app.0.account.as_str(),
            app.0.thread.as_str(),
        ] {
            assert_eq!(
                inputs
                    .iter()
                    .filter(|node| node.value() == Some(expected))
                    .count(),
                1,
                "expected exactly one main-window input for {expected:?}"
            );
        }
        assert!(
            inputs
                .iter()
                .all(|node| node.value() != Some(app.0.token.as_str())),
            "connection token value must not be exposed in accessibility"
        );
        for (_, node) in &tree.nodes {
            for text in [node.label(), node.value()].into_iter().flatten() {
                assert!(
                    !text.starts_with("Trả lời nhóm")
                        && !text.starts_with("Trích dẫn ")
                        && ![
                            "Gửi",
                            "Gửi lại",
                            "Gửi trả lời",
                            "Gửi lại trả lời",
                            "Trích dẫn",
                            "Huỷ trích dẫn",
                            "Nhập trả lời và Enter để gửi",
                            "Trả lời…",
                            "popup-only draft",
                        ]
                        .contains(&text),
                    "unexpected main-window reply control: {text:?}"
                );
            }
        }
        if let Some(id) = id {
            let entries = app.0.popup_mgr.snapshot();
            assert_eq!(entries.len(), 1);
            assert_eq!(entries[0].id, id);
            assert_eq!(entries[0].draft, "popup-only draft");
            assert!(!app.0.toasts.items.is_empty());
        }
    }
}

#[test]
fn main_form_has_settings_controls_without_reply_or_history() {
    let mut app = MainForm(popup().0);
    let mut context = static_context();
    let mut target = Offscreen::new_transparent(720.0, 760.0, 1.0).unwrap();
    for _ in 0..3 {
        context.frame(&mut target, &mut app);
    }
    let tree = context.accessibility();
    let labels: Vec<_> = tree
        .nodes
        .iter()
        .filter_map(|(_, node)| node.label())
        .collect();
    for label in [
        "Lưu .env",
        "Nạp .env",
        "Kết nối",
        "Ngắt kết nối",
        "Thử thông báo",
        "Ẩn vào khay",
        "Chuyển màn hình thông báo",
    ] {
        assert!(labels.contains(&label), "missing form control: {label}");
    }
    assert!(tree
        .nodes
        .iter()
        .any(|(_, node)| node.label() == Some(crate::APP_TITLE)));
    assert!(!labels.iter().any(|label| label.contains("Tin gần đây")));
    assert!(!labels.contains(&"Gửi trả lời"));
    assert!(
        app.0.conn.lock().unwrap().is_none(),
        "rendering must not connect"
    );
}

/// Render the settings (main UI) before/after the @pin fix so the
/// owner can visually compare. Before: @pin in keyword, English probe
/// status. After: chip "Chỉ hội thoại", empty keyword, Vietnamese status.
#[test]
fn settings_render_before_after_pinfix() {
    // BEFORE: legacy .env shape — @pin in keyword, English status.
    {
        let mut app = MainForm(popup().0);
        app.0.popup_mgr.set_filter(zrust_notify_cpui::cards::ToastFilter {
            version: zrust_notify_cpui::cards::FILTER_SCHEMA_VERSION,
            enabled: false,
            keyword: r#"@pin:[1,"huunam","7416825031546633502",true]"#.into(),
            conversation: "7416825031546633502".into(),
            account: "huunam".into(),
            selected: false,
                selected_group: None,
                selected_name: String::new(),
        });
        app.0.status = "Node status still disagrees with the event stream.".into();
        let mut context = static_context();
        let mut target = Offscreen::new_transparent(720.0, 1600.0, 1.0).unwrap();
        for _ in 0..3 { context.frame(&mut target, &mut app); }
        // filterui-g: previous-batch artifact is immutable; do not rewrite it here.
    }
    // AFTER: new selector — chip "Chỉ hội thoại", empty keyword, Vietnamese status.
    {
        let mut app = MainForm(popup().0);
        app.0.popup_mgr.set_filter(zrust_notify_cpui::cards::ToastFilter {
            version: zrust_notify_cpui::cards::FILTER_SCHEMA_VERSION,
            enabled: false,
            keyword: String::new(),
            conversation: "7416825031546633502".into(),
            account: "huunam".into(),
            selected: true,
                selected_group: None,
                selected_name: String::new(),
        });
        app.0.status = zrust_notify_cpui::engine::Session::PROBE_RESYNC_NOTICE.into();
        let mut context = static_context();
        let mut target = Offscreen::new_transparent(720.0, 1600.0, 1.0).unwrap();
        for _ in 0..3 { context.frame(&mut target, &mut app); }
        // filterui-g: previous-batch artifact is immutable; do not rewrite it here.
    }
}

/// Render the settings (main UI) before/after the filterui-c chip fix.
/// Before: raw ID chip with no name/kind label (filterui-b verdict
/// state, enabled so the chip shows). After: picked name first, ID
/// second, group label, empty keyword, Vietnamese silent-stream status.
#[test]
fn tfd_w3_real_checkbox_and_clear_click_persist_restart() {
    let path = std::env::temp_dir().join(format!("tfd-w3-checkbox-{}.env", std::process::id()));
    settings::save(&path, &Settings::default()).unwrap();
    let mut app = MainForm(popup().0);
    app.0.env_path = Some(path.clone());
    let mut selected_but_off = zrust_notify_cpui::cards::ToastFilter::for_contact(
        "huunam", "3806282590532374561", true, "Nhà Nè Nha");
    selected_but_off.enabled = false;
    app.0.popup_mgr.set_filter(selected_but_off);
    let mut context = static_context();
    let mut target = Offscreen::new_transparent(720., 1600., 1.).unwrap();
    for _ in 0..3 { context.frame(&mut target, &mut app); }
    let click = |label: &str, context: &mut Context, target: &mut Offscreen, app: &mut MainForm| {
        let tree = context.accessibility();
        let r = tree.nodes.iter().find(|(_, n)| n.label() == Some(label) || n.value() == Some(label))
            .unwrap_or_else(|| panic!("control {label} missing; labels={:?}", tree.nodes.iter().map(|(_, n)| (n.role(), n.label(), n.value())).collect::<Vec<_>>()))
            .1.bounds().unwrap();
        context.input.pointer = Some((((r.x0+r.x1)/2.) as f32, ((r.y0+r.y1)/2.) as f32));
        context.input.pressed = true; context.input.down = true; context.frame(target, app);
        context.input.released = true; context.input.down = false; context.frame(target, app);
    };
    click("Lọc thông báo", &mut context, &mut target, &mut app);
    assert!(app.0.popup_mgr.filter().enabled, "real checkbox click arms filter");
    assert!(settings::load(&path).unwrap().unwrap().toast_filter.enabled, "checkbox click persists immediately");
    let restarted = settings::load(&path).unwrap().unwrap().toast_filter;
    assert!(restarted.enabled, "checkbox survives restart");
    click("Xoá", &mut context, &mut target, &mut app);
    assert!(!app.0.popup_mgr.filter().enabled && !app.0.popup_mgr.filter().selected);
    assert!(!settings::load(&path).unwrap().unwrap().toast_filter.enabled, "clear click persists");
    let after_clear_restart = settings::load(&path).unwrap().unwrap().toast_filter;
    assert!(!after_clear_restart.enabled && !after_clear_restart.selected, "clear does not return after restart");
    std::fs::remove_file(path).unwrap();
}

#[test]
fn settings_render_before_after_chipname() {
    // BEFORE: filterui-b state — chip "Chỉ hội thoại: <ID> — <account>"
    // with no conversation name and no nhóm/cá nhân label.
    {
        let mut app = MainForm(popup().0);
        app.0.popup_mgr.set_filter(zrust_notify_cpui::cards::ToastFilter {
            version: zrust_notify_cpui::cards::FILTER_SCHEMA_VERSION,
            enabled: true,
            keyword: String::new(),
            conversation: "7416825031546633502".into(),
            account: "huunam".into(),
            selected: true,
            selected_group: Some(true),
            selected_name: String::new(),
        });
        app.0.status = "The event stream went silent — reconnecting.".into();
        let mut context = static_context();
        let mut target = Offscreen::new_transparent(720.0, 1600.0, 1.0).unwrap();
        for _ in 0..3 { context.frame(&mut target, &mut app); }
        // filterui-g: previous-batch artifact is immutable; do not rewrite it here.
    }
    // AFTER: name first, ID second, kind label, empty keyword,
    // Vietnamese silent-stream status line.
    {
        let mut app = MainForm(popup().0);
        app.0.popup_mgr.set_filter(zrust_notify_cpui::cards::ToastFilter {
            version: zrust_notify_cpui::cards::FILTER_SCHEMA_VERSION,
            enabled: true,
            keyword: String::new(),
            conversation: "7416825031546633502".into(),
            account: "huunam".into(),
            selected: true,
            selected_group: Some(true),
            selected_name: "Nhóm gia đình".into(),
        });
        app.0.status = zrust_notify_cpui::engine::STATUS_STREAM_SILENT.into();
        let mut context = static_context();
        let mut target = Offscreen::new_transparent(720.0, 1600.0, 1.0).unwrap();
        for _ in 0..3 { context.frame(&mut target, &mut app); }
        // filterui-g: previous-batch artifact is immutable; do not rewrite it here.
    }
}

/// filterui-g (supersedes filterui-f): same ONE vertical column at
/// 720px and the same paired short inputs, but the owner flagged the
/// dead right half of the Connection/Update/Display cards (buttons and
/// status hugging the left edge). Cards now spread buttons over the
/// full width (w_fill rows, three-across in Display), merge related
/// controls onto shared rows (HTTP checkbox + .env buttons; Connect/
/// Disconnect/QR in one row; filter checkbox + filtered-count pushed
/// right with a spacer), and status lines truncate full-width with a
/// tooltip. Geometry asserts below pin the full-width button rows.
/// filterui-f (supersedes filterui-d/e): the settings window is ONE
/// vertical column (cards stacked top-to-bottom: Danh ba, Loc, Ket noi,
/// Cap nhat, Hien thi) at 720px wide; "two columns" means short inputs
/// paired two-per-row (keyword+account in the filter card;
/// account+conversation in the connection card), while long inputs
/// (node URL, bearer token) take the full row. Renders filter-on (chip
/// visible) and filter-off at the real window width 720, asserting the
/// short label set is present, removed long explainer strings are gone,
/// sections stack vertically (Ket noi below Loc), and each paired row
/// really sits side by side on one horizontal line.
#[test]
fn settings_render_unfit_b_statuses() {
    for (status, name) in [
        ("Kết nối dừng: Node báo bus chưa đạt (unfit) — Đồng bộ vệ tinh (satellite_in_sync), vệ tinh cloud-bussync, tài khoản huunam: lag 37325440 bytes. Cần chủ node xử lý các mục fail trên rồi kết nối lại.", "unfit-b-render-unfit.png"),
        ("Node báo tình trạng luồng tin đang suy giảm — Đồng bộ vệ tinh (satellite_in_sync), vệ tinh cloud-bussync: lag 120 bytes. Đã kết nối tới luồng tin của node.", "unfit-b-render-degraded.png"),
    ] {
        let mut app = MainForm(popup().0);
        app.0.status = status.into();
        let mut context = static_context();
        let mut target = Offscreen::new_transparent(720.0, 1600.0, 1.0).unwrap();
        for _ in 0..3 { context.frame(&mut target, &mut app); }
        save_render(&target, name);
        let tree = context.accessibility();
        let labels: Vec<String> = tree.nodes.iter().flat_map(|(_, n)| [n.label(), n.value()]).flatten().map(|t| t.to_owned()).collect();
        assert!(labels.iter().any(|l| l.contains("satellite_in_sync")), "status check name missing in {name}: {labels:?}");
    }
}

#[test]
fn settings_render_degraded_a_grouped_status() {
    // ATOM DEGRADED-A real case: 19 failed (CDN SIZE_MISMATCH sample)
    // + 6 buffered (TOO_LARGE sample), listed by group with each
    // group's own sample, joined after the connection status.
    let status = "Node báo tình trạng luồng tin đang suy giảm — failed: media_cdn_failed: SIZE_MISMATCH expected=102400 got=90112 ref=img-1 (19 mục); buffered: media_buffered: TOO_LARGE size=52428800 limit=33554432 ref=img-2 (6 mục). Đã kết nối tới luồng tin của node.";
    let mut app = MainForm(popup().0);
    app.0.status = status.into();
    let mut context = static_context();
    let mut target = Offscreen::new_transparent(720.0, 1600.0, 1.0).unwrap();
    for _ in 0..3 { context.frame(&mut target, &mut app); }
    save_render(&target, "degraded-a-render-degraded.png");
    let tree = context.accessibility();
    let labels: Vec<String> = tree.nodes.iter().flat_map(|(_, n)| [n.label(), n.value()]).flatten().map(|t| t.to_owned()).collect();
    assert!(labels.iter().any(|l| l.contains("SIZE_MISMATCH")), "failed CDN sample missing: {labels:?}");
    assert!(labels.iter().any(|l| l.contains("TOO_LARGE")), "buffered sample missing: {labels:?}");
}

#[test]
fn settings_render_filterui_g_fullwidth() {
    for (enabled, name) in [(true, "filterui-g-render-filter-on.png"), (false, "filterui-g-render-filter-off.png")] {
        let mut app = MainForm(popup().0);
        app.0.popup_mgr.set_filter(zrust_notify_cpui::cards::ToastFilter {
            version: zrust_notify_cpui::cards::FILTER_SCHEMA_VERSION,
            enabled,
            keyword: String::new(),
            conversation: "7416825031546633502".into(),
            account: "huunam".into(),
            selected: enabled,
            selected_group: Some(true),
            selected_name: "Nhóm gia đình".into(),
        });
        app.0.status = zrust_notify_cpui::engine::STATUS_STREAM_SILENT.into();
        let mut context = static_context();
        let mut target = Offscreen::new_transparent(720.0, 1600.0, 1.0).unwrap();
        for _ in 0..3 { context.frame(&mut target, &mut app); }
        save_render(&target, name);
        let tree = context.accessibility();
        let labels: Vec<String> = tree.nodes.iter().flat_map(|(_, n)| [n.label(), n.value()]).flatten().map(|t| t.to_owned()).collect();
        let labels_ref: Vec<&str> = labels.iter().map(|s| s.as_str()).collect();
        for want in ["Kết nối", "Lọc thông báo", "Cập nhật", "Hiển thị", "Từ khóa", "Hội thoại/nhóm", "Tài khoản", "Địa chỉ node", "Bearer token", "Account ID", "Conversation ID", "Cho phép HTTP riêng", "Quét QR", "Chuyển màn hình thông báo"] {
            assert!(labels_ref.contains(&want), "missing short label {want:?} in {name}");
        }
        for banned in ["khớp tất cả các ô dưới", "Chat qua popup riêng tự vẽ", "Nạp: chọn file .env. Lưu/khởi động", "Token lưu dạng văn bản thuần.", "Đóng cửa sổ để chạy nền. Menu khay", "Khởi động sẽ tự kết nối ẩn nếu .env"] {
            assert!(!labels_ref.iter().any(|l| l.contains(banned)), "removed explainer still visible: {banned:?}");
        }
        // Geometry asserts use the INPUT nodes themselves: muted label
        // texts expose no a11y bounds in CPUI, while each text_input
        // node carries real bounds. Filter pair: keyword input (empty,
        // x<360) left of the account input holding "huunam" on the same
        // row band. Connection pair: the two empty inputs of the paired
        // Account ID / Conversation ID row (document order: node url,
        // token, then this pair, then the filter conversation field is
        // in the earlier card) sit side by side on one row band.
        let value_bounds = |want: &str| tree.nodes.iter().filter(|(_, node)| node.value() == Some(want)).find_map(|(_, node)| node.bounds());
        let bounds = |want: &str| tree.nodes.iter().filter(|(_, node)| node.label() == Some(want)).find_map(|(_, node)| node.bounds());
        // One vertical column: Kết nối heading sits BELOW the Lọc line.
        if let (Some(loc), Some(kn)) = (bounds("Lọc thông báo"), bounds("Kết nối")) {
            assert!(kn.y0 >= loc.y1 - 1.0, "sections not stacked vertically: Loc {loc:?} vs Ket noi {kn:?}");
        } else {
            panic!("missing bounds for vertical-stack check");
        }
        // Filter pair geometry: account input "huunam" is the right half
        // (x0 > 300) and its row band starts above the full-width
        // conversation input holding the long ID, which spans the card.
        let account_b = value_bounds("huunam").expect("filter account input bounds");
        let conversation_b = value_bounds("7416825031546633502").expect("filter conversation input bounds");
        assert!(account_b.x0 > 300.0, "filter pair not side by side: account input should be right half, got {account_b:?}");
        assert!(account_b.y1 < conversation_b.y0, "filter pair row should sit above full-width conversation row: account {account_b:?} vs conversation {conversation_b:?}");
        assert!(conversation_b.x1 - conversation_b.x0 > 600.0, "conversation input should be full width, got {conversation_b:?}");
        // Connection pair geometry: empty inputs with bounds in the
        // Kết nối card region (below the Kết nối heading), in document
        // order [node-url, token, account, conversation]. The paired
        // account/conversation inputs share one row band side by side.
        let kn_y = bounds("Kết nối").expect("Ket noi heading bounds").y0;
        let mut below: Vec<cpui::accesskit::Rect> = tree.nodes.iter()
            .filter_map(|(_, node)| node.bounds())
            .filter(|b| b.y0 > kn_y && b.y1 - b.y0 >= 28.0 && b.y1 - b.y0 <= 40.0 && b.x1 - b.x0 > 240.0)
            .collect();
        below.sort_by(|a, b| a.y0.partial_cmp(&b.y0).unwrap().then(a.x0.partial_cmp(&b.x0).unwrap()));
        assert!(below.len() >= 4, "connection inputs below heading not found: {below:?}");
        let (node_input, token_input, conn_account, conn_conversation) = (below[0], below[1], below[2], below[3]);
        assert!(conn_account.x1 < conn_conversation.x0, "connection pair not side by side: account {conn_account:?} vs conversation {conn_conversation:?}");
        assert!((conn_account.y0 - conn_conversation.y0).abs() < 2.0, "connection pair not on same row: account {conn_account:?} vs conversation {conn_conversation:?}");
        assert!(node_input.x1 - node_input.x0 > 600.0 && token_input.x1 - token_input.x0 > 600.0, "node/token inputs should be full width: node {node_input:?} token {token_input:?}");
        // filterui-g full-width geometry: every button row must reach the
        // card right edge (dead-space fix). Buttons carry a11y bounds;
        // assert each group spans >480px and its last button ends at the
        // right edge (>650), and the Lưu/Nạp pair shares one row band.
        // Heading nodes share labels with buttons ("Cập nhật", "Kết nối"):
        // the button node is the widest bounds carrying the label.
        let wide = |want: &str| tree.nodes.iter().filter(|(_, node)| node.label() == Some(want)).filter_map(|(_, node)| node.bounds()).max_by(|a, b| (a.x1 - a.x0).partial_cmp(&(b.x1 - b.x0)).unwrap());
        let btn = |want: &str| wide(want).unwrap_or_else(|| panic!("missing button bounds {want}"));
        let group_right = |names: &[&str]| -> f64 {
            let bs: Vec<_> = names.iter().filter_map(|n| wide(n)).collect();
            assert_eq!(bs.len(), names.len(), "button bounds missing in {names:?}: {bs:?}");
            let x0 = bs.iter().map(|b| b.x0).fold(f64::INFINITY, f64::min);
            let x1 = bs.iter().map(|b| b.x1).fold(0.0f64, f64::max);
            assert!(x1 - x0 > 480.0, "button row {names:?} does not spread full width: x0={x0} x1={x1}");
            assert!(x1 > 650.0, "button row {names:?} must reach right edge, got x1={x1}");
            x1
        };
        group_right(&["Kết nối", "Ngắt kết nối", "Quét QR"]);
        group_right(&["Kiểm tra cập nhật", "Cập nhật", "Nhật ký thay đổi"]);
        group_right(&["Chuyển màn hình thông báo", "Thử thông báo", "Ẩn vào khay"]);
        let save_b = btn("Lưu .env");
        let load_b = btn("Nạp .env");
        let http_b = btn("Cho phép HTTP riêng");
        assert!((save_b.y0 - load_b.y0).abs() < 2.0, "env buttons not on one row: {save_b:?} vs {load_b:?}");
        assert!(http_b.y1 <= save_b.y1 + 2.0 && http_b.y0 >= save_b.y0 - 20.0, "HTTP checkbox should share the env-button row band: http {http_b:?} save {save_b:?}");
        assert!(load_b.x1 > 650.0, "env buttons must reach right edge: {load_b:?}");
        // Display's three buttons share one row band.
        let disp_b = btn("Thử thông báo");
        assert!((btn("Chuyển màn hình thông báo").y0 - disp_b.y0).abs() < 2.0, "display buttons not on one row");
        assert!((btn("Ẩn vào khay").y0 - disp_b.y0).abs() < 2.0, "display buttons not on one row");
        if enabled {
            assert!(labels_ref.iter().any(|l| l.contains("Nhóm gia đình")), "chip name missing when selected");
            assert!(labels_ref.contains(&"Xoá"), "chip Xoa button missing");
        }
        assert!(labels_ref.iter().any(|l| l.contains("tin bị lọc")), "filtered count line missing");
    }
}

#[test]
fn form_load_errors_leave_current_values_unchanged_and_never_connect() {
    let mut app = popup().0;
    app.token = "synthetic-test-only".to_string();
    app.account = "keep-account".to_string();
    let before = app.form_settings();
    app.load_settings();
    assert!(app.form_settings() == before);
    assert!(!app.settings_status.contains("synthetic-test-only"));
    app.env_path = Some(std::env::temp_dir()); // a directory cannot be a dotenv file
    app.load_settings();
    assert!(app.form_settings() == before);
    assert!(app.session.is_none());
}

#[test]
fn form_save_and_explicit_reload_roundtrip_without_connecting() {
    let dir = std::env::temp_dir().join(format!(
        "zrust-form-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&dir).unwrap();
    let mut app = popup().0;
    app.env_path = Some(dir.join(".env"));
    app.token = "synthetic-test-only".to_string();
    app.trust_http = true;
    let before = app.form_settings();
    app.save_settings();
    assert!(app.settings_status.starts_with("Đã lưu"));
    app.apply_settings(Settings::default());
    app.load_settings();
    assert!(app.form_settings() == before);
    assert!(app.session.is_none());
    assert!(app.conn.lock().unwrap().is_none());
    assert!(!app.settings_status.contains("synthetic-test-only"));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn form_picker_loads_selected_file_and_preserves_form_on_cancel_or_errors() {
    let dir = std::env::temp_dir().join(format!(
        "zrust-form-picker-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&dir).unwrap();
    let selected = dir.join("cấu hình đã chọn.env");
    let default_path = dir.join(".env");
    let mut app = MainForm(popup().0);
    app.0.env_path = Some(default_path.clone());
    app.0.token = "synthetic-current-token".to_string();
    app.0.account = "keep-account".to_string();
    let before = app.0.form_settings();
    let mut context = static_context();
    let mut target = Offscreen::new_transparent(720.0, 900.0, 1.0).unwrap();
    for _ in 0..3 {
        context.frame(&mut target, &mut app);
    }
    let tree = context.accessibility();
    let bounds = tree
        .nodes
        .iter()
        .find(|(_, n)| n.label() == Some("Nạp .env"))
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
    let output = context.frame(&mut target, &mut app);
    let (id, dialog) = output.file_dialog.expect("Nạp must open the native picker");
    assert_eq!(dialog.kind, cpui::FileDialogKind::OpenFile);
    assert_eq!(dialog.directory.as_deref(), Some(dir.as_path()));
    assert!(dialog.filters.is_empty(), "dotfiles must be selectable");
    assert!(app.0.form_settings() == before);

    // No result while waiting, then an empty selection (CPUI cancellation).
    app.0.settings_status = "prior picker status".to_string();
    context.frame(&mut target, &mut app);
    assert_eq!(app.0.settings_status, "prior picker status");
    assert!(app.0.form_settings() == before);
    context.input.file_dialog = Some((id.clone(), Vec::new()));
    context.frame(&mut target, &mut app);
    assert!(app.0.form_settings() == before);
    assert!(app.0.settings_status.contains("Chưa chọn"));

    context.input.file_dialog_unavailable = Some(id.clone());
    context.frame(&mut target, &mut app);
    assert!(app.0.settings_status.contains("Không thể mở hộp thoại"));
    assert!(!app.0.settings_status.contains("synthetic-current-token"));
    assert!(app.0.form_settings() == before);
    assert_eq!(app.0.env_path.as_ref(), Some(&default_path));
    assert!(app.0.session.is_none());
    assert!(app.0.conn.lock().unwrap().is_none());
    assert_eq!(app.0.epoch, 0);

    context.input.file_dialog = Some((id.clone(), vec![selected.clone(), default_path.clone()]));
    context.frame(&mut target, &mut app);
    assert!(app.0.settings_status.contains("Chưa chọn"));
    assert!(app.0.form_settings() == before);

    // A selected file may disappear, be unreadable, or fail parsing.
    for path in [&selected, &dir] {
        context.input.file_dialog = Some((id.clone(), vec![path.clone()]));
        context.frame(&mut target, &mut app);
        assert!(app.0.form_settings() == before);
        assert!(!app.0.settings_status.contains("Đã nạp"));
    }
    for input in [
        b"ZRUST_NOTIFY_NODE_URL=https://changed.test\nZRUST_NOTIFY_TOKEN=\"synthetic-private-value"
            .as_slice(),
        b"\xff\xfe".as_slice(),
    ] {
        std::fs::write(&selected, input).unwrap();
        context.input.file_dialog = Some((id.clone(), vec![selected.clone()]));
        context.frame(&mut target, &mut app);
        assert!(app.0.form_settings() == before);
        assert!(!app.0.settings_status.contains("synthetic-private-value"));
        assert!(!app.0.settings_status.contains("Đã nạp"));
    }

    let chosen = Settings {
        node_url: "https://example.test/selected".to_string(),
        token: "synthetic-selected-token".to_string(),
        account: String::new(),
        thread: "selected-conversation".to_string(),
        trust_http: true,
        monitor: r"\\.\DISPLAY2".to_string(),
        ..Settings::default()
    };
    std::fs::remove_file(&selected).unwrap();
    settings::save(&selected, &chosen).unwrap();
    let selected_bytes = std::fs::read(&selected).unwrap();
    context.input.file_dialog = Some((id, vec![selected.clone()]));
    context.frame(&mut target, &mut app);
    assert!(app.0.form_settings() == chosen);
    assert!(app.0.settings_status.starts_with("Đã nạp"));
    assert!(!app.0.settings_status.contains("synthetic-selected-token"));
    assert!(app.0.session.is_none());
    assert!(app.0.conn.lock().unwrap().is_none());
    assert_eq!(app.0.epoch, 0, "loading must not reconnect");
    assert_eq!(app.0.env_path.as_ref(), Some(&default_path));
    assert!(!default_path.exists(), "import must not save implicitly");
    app.0.save_settings();
    assert!(settings::load(&default_path).unwrap().unwrap() == chosen);
    assert_eq!(std::fs::read(&selected).unwrap(), selected_bytes);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn startup_settings_arm_only_complete_saved_credentials_and_keep_demo_offline() {
    let dir = std::env::temp_dir().join(format!(
        "zrust-startup-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join(".env");
    let mut app = popup().0;
    app.env_path = Some(path.clone());
    app.token = "synthetic-previous-token".to_string();
    app.load_startup_settings();
    assert!(
        !app.auto_connect,
        "missing file must not use previous form credentials"
    );
    for (node_url, token, expected) in [
        ("http://127.0.0.1:8790", "", false),
        ("", "synthetic-test-only", false),
        ("   ", "synthetic-test-only", false),
        ("http://127.0.0.1:8790", "  ", false),
        ("http://127.0.0.1:8790", "synthetic-test-only", true),
    ] {
        let settings = Settings {
            node_url: node_url.to_string(),
            token: token.to_string(),
            ..Settings::default()
        };
        settings::save(&path, &settings).unwrap();
        let before = std::fs::read(&path).unwrap();
        app.load_startup_settings();
        assert_eq!(app.auto_connect, expected);
        assert!(app.form_settings() == settings);
        assert!(app.session.is_none(), "loading waits for the startup hook");
        assert_eq!(
            std::fs::read(&path).unwrap(),
            before,
            "startup must not save implicitly"
        );
    }
    app.demo_on_start = true;
    app.load_startup_settings();
    assert!(!app.auto_connect);
    assert!(app.start());
    assert!(app.session.is_none());
    assert_eq!(app.popup_mgr.snapshot().len(), 1);
    app.demo_on_start = false;
    std::fs::write(&path, "ZRUST_NOTIFY_TOKEN=\"synthetic-broken").unwrap();
    let before = app.form_settings();
    app.load_startup_settings();
    assert!(!app.auto_connect);
    assert!(app.form_settings() == before);
    assert!(!app.settings_status.contains("synthetic-broken"));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn startup_window_policy_keeps_successful_attempt_hidden_and_reveals_invalid_config() {
    let mut app = popup().0;
    app.tray_ready = true;
    assert!(
        app.start(),
        "normal launch without saved credentials opens the form"
    );
    app.tray_mode = true;
    assert!(
        !app.start(),
        "explicit --tray still works without credentials"
    );
    app.tray_ready = false;
    assert!(app.start(), "tray failure must leave an accessible window");
    for tray_ready in [false, true] {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        app.node_url = format!("http://{}", listener.local_addr().unwrap());
        app.token = "synthetic-startup-only".to_string();
        app.tray_ready = tray_ready;
        app.auto_connect = true;
        assert_eq!(app.start(), !tray_ready);
        assert!(app.session.is_some());
        assert_eq!(app.auto_connect_epoch, Some(app.epoch));
        assert!(!app.auto_connect, "attempt is consumed once");
        app.disconnect(false);
        assert!(app.auto_connect_epoch.is_none());
        assert!(app.conn.lock().unwrap().is_none());
    }
    app.node_url = "invalid-node-url".to_string();
    app.tray_ready = true;
    app.auto_connect = true;
    assert!(
        app.start(),
        "validation failure shows the form even with --tray"
    );
    assert!(app.session.is_none());
    assert!(app.auto_connect_epoch.is_none());
}

#[test]
fn tdh_w1_generic_status_line_must_not_mark_live_chat_disconnected() {
    let mut app = popup().0;
    app.epoch = 1;
    assert!(!app.session_status(1, zrust_notify_cpui::engine::STATUS_CONNECTED.to_string()));
    assert!(app.status_live_connected());

    // This is the current AppMsg::StatusLine branch's effect (a download or
    // unrelated UI notice): it overwrites the same string chat_ui_at parses.
    app.status = "Đã lưu tệp vào Downloads".to_string();
    assert!(
        app.status_live_connected(),
        "a generic status line must not replace the live SSE state shown in chat"
    );
}

#[test]
fn startup_success_notice_waits_for_current_sse_and_fires_only_once() {
    let mut app = popup().0;
    app.tray_ready = true;
    app.epoch = 7;
    app.auto_connect_epoch = Some(7);
    app.status = "unchanged".to_string();
    assert!(!app.session_status(6, "Đã kết nối tới luồng tin của node.".to_string()));
    assert_eq!(app.status, "unchanged");
    assert_eq!(app.auto_connect_epoch, Some(7));
    assert!(!app.session_status(
        7,
        "Đã kết nối — node sẵn sàng. Đang nhận tin nhắn…".to_string()
    ));
    assert!(!app.session_status(7, "Đang kết nối tới luồng tin của node…".to_string()));
    assert_eq!(app.auto_connect_epoch, Some(7));
    assert!(app.session_status(7, "Đã kết nối tới luồng tin của node.".to_string()));
    assert!(app.auto_connect_epoch.is_none());
    assert!(
        !app.session_status(7, "Đã kết nối tới luồng tin của node.".to_string()),
        "reconnect must not repeat the startup balloon"
    );
    app.auto_connect_epoch = Some(7);
    app.tray_ready = false;
    assert!(!app.session_status(7, "Đã kết nối tới luồng tin của node.".to_string()));
    assert!(app.auto_connect_epoch.is_none());
    app.auto_connect_epoch = Some(7);
    app.disconnect(false);
    assert!(!app.session_status(7, "Đã kết nối tới luồng tin của node.".to_string()));
    assert!(app.auto_connect_epoch.is_none());
}

#[test]
fn switching_monitor_preserves_live_cards_editors_and_presentation() {
    let mut app = popup().0;
    let id = app.popup_mgr.show_demo();
    app.popup_mgr.set_draft(id, "keep draft");
    app.editors.insert(id, "keep UI buffer".to_string());
    app.toasts
        .sync(&app.popup_mgr.snapshot(), Instant::now(), false);
    app.toasts.items[0].expanded = true;
    let entered = app.toasts.items[0].entered;
    let displays = winutil::monitors();
    let next = winutil::next_monitor(&displays, &app.monitor)
        .unwrap()
        .device
        .clone();
    app.next_monitor();
    assert_eq!(app.monitor, next);
    assert_eq!(app.popup_mgr.snapshot()[0].id, id);
    assert_eq!(app.popup_mgr.snapshot()[0].draft, "keep draft");
    assert_eq!(app.editors[&id], "keep UI buffer");
    assert!(app.toasts.items[0].expanded);
    assert_eq!(app.toasts.items[0].entered, entered);
    assert!(app.popup_open);
    assert_eq!(app.form_settings().monitor, next);
}

#[test]
fn startup_failure_reveals_form_and_stale_or_manual_failures_do_not() {
    let mut app = popup().0;
    app.epoch = 9;
    app.auto_connect_epoch = Some(9);
    app.popup_mgr.show_demo();
    assert!(!app.session_ended(8, Some(failure("AUTH", "stale error"))));
    assert_eq!(app.auto_connect_epoch, Some(9));
    assert_eq!(app.popup_mgr.snapshot().len(), 1);
    assert!(app.session_ended(9, Some(failure("AUTH", "synthetic auth failure"))));
    assert!(app.auto_connect_epoch.is_none());
    assert!(app.session.is_none());
    assert!(app.conn.lock().unwrap().is_none());
    assert!(app.popup_mgr.snapshot().is_empty());
    assert!(app.status.contains("synthetic auth failure"));
    assert!(!app.session_status(9, zrust_notify_cpui::engine::STATUS_CONNECTED.to_string()));
    assert!(
        !app.session_ended(9, None),
        "manual/previously announced sessions stay in tray"
    );
}

#[test]
fn alert_forces_full_popup_width() {
    let mut app = popup();
    // Empty card stack: the stack's own dim fold yields 1.0
    // (half width) — the squeeze from the owner's screenshot.
    assert_eq!(app.0.popup_dim(), 1.0);
    app.0.on_health(
        0,
        HealthUpdate {
            account: "huunam".to_string(),
            state: "down".to_string(),
            since: 1796815162000,
            attempt: 3,
            last_error: "WS_READ: peer closed".to_string(),
            downtime_ms: None,
        },
    );
    // A visible alert never dims: full 380px width.
    assert_eq!(app.0.popup_dim(), 0.0);
}

#[test]
fn session_end_and_reconnect_drive_link_alerts() {
    let mut app = popup();
    // The run dies on an auth refusal: red link alert, no card.
    app.0
        .session_ended(0, Some(failure("UNAUTHORIZED", "bad token")));
    let a = app
        .0
        .popup_mgr
        .alert(wall_now_ms())
        .expect("auth refusal raises the alert");
    assert_eq!(a.kind, AlertKind::AuthDenied);
    assert!(app.0.popup_mgr.snapshot().is_empty());

    // A working stream clears the link slot entirely.
    app.0
        .session_status(0, zrust_notify_cpui::engine::STATUS_CONNECTED.to_string());
    assert!(app.0.popup_mgr.alert(wall_now_ms()).is_none());

    // The stream drops into the engine's reconnect loop.
    app.0.session_status(
        0,
        zrust_notify_cpui::engine::STATUS_RECONNECTING.to_string(),
    );
    assert_eq!(
        app.0.popup_mgr.alert(wall_now_ms()).unwrap().kind,
        AlertKind::LinkDown
    );

    // The run then gives up on a plain network failure: the
    // link alert stands (session_ended re-raises it after its
    // clear()).
    app.0.session_ended(0, Some(failure("NO_CONN", "node down")));
    assert_eq!(
        app.0.popup_mgr.alert(wall_now_ms()).unwrap().kind,
        AlertKind::LinkDown
    );

    // A clean end (the user disconnecting) raises nothing.
    app.0.session_ended(0, None);
    assert!(app.0.popup_mgr.alert(wall_now_ms()).is_none());
}

#[test]
fn repeated_reconnecting_keeps_the_first_start_and_the_snooze() {
    let mut app = popup();
    let reconnecting = zrust_notify_cpui::engine::STATUS_RECONNECTING.to_string();
    app.0.session_status(0, reconnecting.clone());
    let first = app
        .0
        .popup_mgr
        .alert(wall_now_ms())
        .expect("first reconnect raises the link alert");
    assert_eq!(first.kind, AlertKind::LinkDown);
    // The user puts the alert away; the engine keeps cycling.
    app.0.popup_mgr.snooze_alert(first.since);
    app.0.session_status(0, reconnecting);
    // Still hidden (the refresh kept the snooze) and, once the
    // snooze lapses, the alert still carries the FIRST outage
    // start, not the latest retry's.
    assert!(app.0.popup_mgr.alert(first.since + 1).is_none());
    let after = app
        .0
        .popup_mgr
        .alert(first.since + zrust_notify_cpui::cards::ALERT_SNOOZE_MS + 1)
        .expect("alert returns after the snooze");
    assert_eq!(after.since, first.since);
}

#[test]
fn linkdown_clears_on_degraded_connected_and_health_up() {
    // Owner 2026-12-16 14:06: the LinkDown banner stayed above live
    // 14:05/14:06 message cards. Two recovery signals were missed:
    // (a) the engine prefixes STATUS_CONNECTED with the degraded
    // warning, so the string never equals the constant the app
    // compares against; (b) health `up` only re-decides the health
    // slot and leaves the link slot untouched.
    let mut app = popup();
    app.0.session_status(
        0,
        zrust_notify_cpui::engine::STATUS_RECONNECTING.to_string(),
    );
    assert_eq!(
        app.0.popup_mgr.alert(wall_now_ms()).unwrap().kind,
        AlertKind::LinkDown
    );
    // Exact engine output after a reconnect when the cached
    // preflight verdict is `degraded`
    // (src/engine/mod.rs effective_status in run_inner).
    let degraded_connected = format!(
        "Node báo tình trạng luồng tin đang suy giảm — failed: SIZE_MISMATCH (19 mục). {}",
        zrust_notify_cpui::engine::STATUS_CONNECTED
    );
    app.0.session_status(0, degraded_connected);
    assert!(
        app.0.popup_mgr.alert(wall_now_ms()).is_none(),
        "degraded-prefixed STATUS_CONNECTED must clear the link slot"
    );
    // Health `up` also proves the path is alive: raise LinkDown
    // again, then an `up` snapshot must clear it even when no
    // connected status was matched.
    app.0.session_status(
        0,
        zrust_notify_cpui::engine::STATUS_RECONNECTING.to_string(),
    );
    assert_eq!(
        app.0.popup_mgr.alert(wall_now_ms()).unwrap().kind,
        AlertKind::LinkDown
    );
    app.0.on_health(
        0,
        HealthUpdate {
            account: "huunam".to_string(),
            state: "up".to_string(),
            since: wall_now_ms(),
            attempt: 0,
            last_error: String::new(),
            downtime_ms: None,
        },
    );
    assert!(
        app.0.popup_mgr.alert(wall_now_ms()).is_none(),
        "health up must clear the link slot"
    );

    // An incoming message on the current epoch is the strongest
    // proof of life: it must clear the banner too. A stale-epoch
    // delivery acks but clears nothing.
    app.0.session_status(
        0,
        zrust_notify_cpui::engine::STATUS_RECONNECTING.to_string(),
    );
    assert_eq!(
        app.0.popup_mgr.alert(wall_now_ms()).unwrap().kind,
        AlertKind::LinkDown
    );
    let (ack, received) = mpsc::channel();
    app.0.deliver_message(
        99,
        Message::display_only("huunam", "room", "Room", "An", "stale", "stale-1", true, 1),
        ack,
    );
    assert!(received.try_recv().unwrap().is_ok());
    assert_eq!(
        app.0.popup_mgr.alert(wall_now_ms()).unwrap().kind,
        AlertKind::LinkDown,
        "stale-epoch traffic must not clear the new session alert"
    );
    let (ack, received) = mpsc::channel();
    app.0.deliver_message(
        0,
        Message::display_only("huunam", "room", "Room", "An", "live", "live-1", true, 1),
        ack,
    );
    assert!(received.try_recv().unwrap().is_ok());
    assert!(
        app.0.popup_mgr.alert(wall_now_ms()).is_none(),
        "incoming message on the current epoch must clear the link slot"
    );
}

#[test]
fn login_updates_drive_the_panel() {
    let mut app = popup();
    let upd = |phase: &str| zrust_notify_cpui::engine::LoginUpdate {
        account: "huunam".into(),
        phase: phase.into(),
        qr_png_b64: None,
        expires_at_ms: None,
        attempt: 0,
        error: None,
    };
    // A QR arrives: the panel opens in the qr phase and keeps
    // the code + expiry for the countdown.
    let mut qr = upd("qr");
    qr.qr_png_b64 = Some("iVBORw0KGgo=".into());
    qr.expires_at_ms = Some(1796815262000i64);
    qr.attempt = 2;
    app.0.on_login(0, qr);
    let p = app.0.login_panel.as_ref().expect("panel opens");
    assert_eq!(p.phase, "qr");
    assert_eq!(p.qr_b64.as_deref(), Some("iVBORw0KGgo="));
    assert_eq!(p.expires_at_ms, Some(1796815262000i64));
    assert_eq!(p.attempt, 2);
    // Scanned keeps the panel; success clears the code.
    app.0.on_login(0, upd("scanned"));
    assert_eq!(app.0.login_panel.as_ref().unwrap().phase, "scanned");
    app.0.on_login(0, upd("success"));
    let p = app.0.login_panel.as_ref().unwrap();
    assert_eq!(p.phase, "success");
    assert!(p.qr_b64.is_none());
    // A stale epoch is ignored entirely.
    app.0.login_panel = None;
    app.0.on_login(99, upd("qr"));
    assert!(app.0.login_panel.is_none());
}

#[test]
fn heartbeat_alpha_beats_twice_then_rests() {
    // Strong beat at ~100 ms into the cycle.
    assert!(heartbeat_alpha(100) > 0.95);
    // Softer second beat at ~320 ms.
    let second = heartbeat_alpha(320);
    assert!(second > 0.7 && second < 0.95, "second beat: {second}");
    // Rest phase: dim but never invisible.
    let rest = heartbeat_alpha(700);
    assert!(rest >= 0.25 && rest < 0.4, "rest: {rest}");
    // The cycle repeats and negative times are safe.
    assert!(heartbeat_alpha(1300) > 0.95);
    assert!(heartbeat_alpha(-1100) > 0.95);
}

#[test]
fn health_down_raises_alert_and_up_shows_recovery() {
    let mut app = popup();
    let down = HealthUpdate {
        account: "huunam".to_string(),
        state: "down".to_string(),
        since: 1796815162000,
        attempt: 3,
        last_error: "WS_READ: peer closed".to_string(),
        downtime_ms: None,
    };
    // A stale epoch must not touch the UI.
    app.0.on_health(99, down.clone());
    assert!(app.0.popup_mgr.alert(wall_now_ms()).is_none());
    assert!(app.0.health_line().is_empty());

    app.0.on_health(0, down);
    // The alert is NOT a card: the card stack stays empty.
    assert!(app.0.popup_mgr.snapshot().is_empty());
    let a = app
        .0
        .popup_mgr
        .alert(wall_now_ms())
        .expect("down raises the standalone alert");
    assert_eq!(a.kind, AlertKind::Down);
    assert_eq!(a.attempt, 3);
    assert_eq!(a.last_error, "WS_READ: peer closed");
    assert!(app.0.health_line().contains("KHÔNG KẾT NỐI"));

    let up = HealthUpdate {
        account: "huunam".to_string(),
        state: "up".to_string(),
        since: 1796819982000,
        attempt: 0,
        last_error: String::new(),
        downtime_ms: Some(4820000),
    };
    app.0.on_health(0, up);
    let a = app
        .0
        .popup_mgr
        .alert(wall_now_ms())
        .expect("up swaps the alert for the recovery notice");
    assert_eq!(a.kind, AlertKind::Recovered);
    assert_eq!(a.downtime_ms, Some(4820000));
    assert!(app.0.health_line().contains("đã kết nối"));

    // needs_login: same alert slot, but the kind must say the
    // session is over (not "reconnecting"), and the status line
    // must ask for a re-login.
    let nl = HealthUpdate {
        account: "huunam".to_string(),
        state: "needs_login".to_string(),
        since: 1796820000000,
        attempt: 3,
        last_error: "decode_error: Engine".to_string(),
        downtime_ms: None,
    };
    app.0.on_health(0, nl);
    let a = app
        .0
        .popup_mgr
        .alert(wall_now_ms())
        .expect("needs_login raises the standalone alert");
    assert_eq!(a.kind, AlertKind::NeedsLogin);
    assert!(app.0.health_line().contains("HẾT HẠN"));
}

#[test]
fn changelog_auto_show_once_logic_and_persist() {
    // seen missing/old -> should show; after mark, in-memory seen=current.
    let dir = std::env::temp_dir().join(format!("changelog-seen-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(".env");
    let mut app = popup().0;
    app.env_path = Some(path.clone());
    app.changelog_seen = String::new();
    assert!(zrust_notify_cpui::changelog::should_auto_show(&app.changelog_seen, env!("CARGO_PKG_VERSION")));
    app.mark_changelog_seen();
    assert_eq!(app.changelog_seen, env!("CARGO_PKG_VERSION"));
    assert_eq!(settings::load(&path).unwrap().unwrap().changelog_seen_version, env!("CARGO_PKG_VERSION"));
    assert!(!zrust_notify_cpui::changelog::should_auto_show(&app.changelog_seen, env!("CARGO_PKG_VERSION")));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn settings_render_changelog_a_button_and_panel() {
    // (a) Settings: third button same row in Cập nhật card.
    {
        let mut app = MainForm(popup().0);
        let mut context = static_context();
        let mut target = Offscreen::new_transparent(720.0, 1600.0, 1.0).unwrap();
        for _ in 0..3 { context.frame(&mut target, &mut app); }
        save_render(&target, "changelog-a-render-settings.png");
        let tree = context.accessibility();
        let labels: Vec<String> = tree.nodes.iter().flat_map(|(_, n)| [n.label(), n.value()]).flatten().map(|s| s.to_owned()).collect();
        assert!(labels.iter().any(|l| l == "Nhật ký thay đổi"), "button missing: {labels:?}");
        // "Cập nhật" also labels the card heading; the button node is the
        // widest bounds carrying the label (heading height varies by font).
        let bounds = |want: &str| tree.nodes.iter().filter(|(_, n)| n.label() == Some(want)).filter_map(|(_, n)| n.bounds()).max_by(|a, b| (a.x1 - a.x0).partial_cmp(&(b.x1 - b.x0)).unwrap());
        let (b1, b2, b3) = (bounds("Kiểm tra cập nhật").expect("check btn"), bounds("Cập nhật").expect("update btn"), bounds("Nhật ký thay đổi").expect("changelog btn"));
        // Same row band, left-to-right order.
        assert!((b1.y0 - b3.y0).abs() < 2.0 && (b2.y0 - b3.y0).abs() < 2.0, "not same row: {b1:?} {b2:?} {b3:?}");
        assert!(b1.x0 < b2.x0 && b2.x0 < b3.x0, "order wrong: {b1:?} {b2:?} {b3:?}");
        assert!(b3.x1 > 500.0, "third button not full-width row: {b3:?}");
    }
    // (b) Panel UI directly.
    {
        let mut app = popup().0;
        app.changelog_scroll_pending = true;
        struct ChangelogForm(NotifyApp);
        impl App for ChangelogForm {
            fn ui(&mut self, ui: &mut Ui<'_>) { self.0.changelog_ui(ui); }
        }
        let mut form = ChangelogForm(app);
        let mut context = static_context();
        let mut target = Offscreen::new_transparent(720.0, 900.0, 1.0).unwrap();
        for _ in 0..12 { context.frame(&mut target, &mut form); }
        save_render(&target, "changelog-a-render-panel.png");
        let tree = context.accessibility();
        let labels: Vec<String> = tree.nodes.iter().flat_map(|(_, n)| [n.label(), n.value()]).flatten().map(|s| s.to_owned()).collect();
        assert!(labels.iter().any(|l| l.contains("Nhật ký thay đổi")), "title missing: {labels:?}");
        assert!(labels.iter().any(|l| l.contains("Phiên bản hiện tại")), "current label missing: {labels:?}");
        assert!(labels.iter().any(|l| l.contains(env!("CARGO_PKG_VERSION"))), "current version missing: {labels:?}");
        assert!(labels.iter().any(|l| l == "×"), "close button missing: {labels:?}");
        assert!(!labels.iter().any(|l| l.contains("**")), "markdown remains: {labels:?}");
    }
}

#[cfg(not(windows))]
#[path = "click_g3_render.rs"]
mod click_g3_render;

#[cfg(not(windows))]
#[path = "contacts_b1_tests.rs"]
mod contacts_b1_tests;
#[cfg(not(windows))]
#[path = "contacts_b2a_tests.rs"]
mod contacts_b2a_tests;
#[cfg(not(windows))]
#[path = "contacts_b2b_tests.rs"]
mod contacts_b2b_tests;
#[cfg(not(windows))]
#[path = "contacts_cache_tests.rs"]
mod contacts_cache_tests;

// ---- click-b: dead panel buttons (LB_GETITEMRECT + retry + M1) ----
// Pure zone/gate decisions are pinned in src/contacts_click.rs tests;
// below drive the app half headlessly (stub panel, no Win32).

#[cfg(not(windows))]
fn clickb_contact(app: &NotifyApp) -> zrust_notify_cpui::contacts::Contact {
    app.contacts.lock().unwrap().search("")[0].clone()
}

#[cfg(not(windows))]
fn clickb_app_with_sse(ep: u64) -> NotifyApp {
    let mut app = traycrash_app(ep);
    app.observe_contact(&zrust_notify_cpui::engine::Message::display_only(
        "work", "live", "Live", "An", "hi", "m1", true, 1,
    ));
    app
}

/// Bound-session headless app (click-c3): retry/loading assertions are
/// about the loader path, which only runs when a session exists — the
/// real production app always has one here. `Session::new` does no
/// network I/O; the background loader thread pushes into the bus and
/// the extra retry message carries the same generation (stale-guarded).
#[cfg(not(windows))]
fn clickb_app_bound(ep: u64) -> NotifyApp {
    let mut app = clickb_app_with_sse(ep);
    let dir = std::env::temp_dir().join(format!("clickb-sess-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let session = zrust_notify_cpui::engine::Session::new(
        zrust_notify_cpui::engine::Options {
            node_url: "http://127.0.0.1:1".into(),
            token: "synthetic".into(),
            account: "work".into(),
            thread: String::new(),
            trust_private_http: false,
            client_id: String::new(),
        },
        &dir,
    )
    .expect("session");
    app.bind_test_session(std::sync::Arc::new(session));
    app
}

#[cfg(not(windows))]
#[test]
fn clickb_retry_sse_rows_no_cursor_reloads_first_page_keeping_rows() {
    let mut app = clickb_app_bound(7);
    // First page failed before any cursor existed (ca owner).
    assert!(app.contacts.lock().unwrap().start_load(7, "work"));
    app.apply_contacts_page(7, Err(zrust_notify_cpui::contacts::LoadFailure {
        kind: zrust_notify_cpui::contacts::LoadErrorKind::EndpointMissing,
        message: "HTTP 404".into(),
    }));
    {
        let dir = app.contacts.lock().unwrap();
        assert!(dir.loaded_any() && !dir.has_more() && dir.page_failed(),
            "precondition: SSE rows, no cursor, Failed");
    }
    app.retry_contacts_directory();
    let dir = app.contacts.lock().unwrap();
    assert!(dir.is_loading(), "retry must observably start loading (was silent no-op)");
    assert_eq!(dir.load_state(), &zrust_notify_cpui::contacts::LoadState::Loading);
    assert_eq!(dir.search("").len(), 1, "SSE row stays during reload");
    drop(dir);
    // Loading -> failure keeps the row as PageFailed.
    app.apply_contacts_page(7, Err(zrust_notify_cpui::contacts::LoadFailure {
        kind: zrust_notify_cpui::contacts::LoadErrorKind::Network,
        message: "down".into(),
    }));
    let dir = app.contacts.lock().unwrap();
    assert!(dir.page_failed());
    assert_eq!(dir.search("").len(), 1);
}

#[cfg(not(windows))]
#[test]
fn clickb_retry_sse_then_success_sets_cursor_loaded() {
    let mut app = clickb_app_bound(7);
    app.retry_contacts_directory();
    assert!(app.contacts.lock().unwrap().is_loading());
    let page = zrust_notify_cpui::contacts::NodePage::parse(&serde_json::json!({
        "items": [{"conv_id": "n1", "name": "Node One", "thread": "user"}],
        "next_cursor": "c2"
    })).unwrap();
    app.apply_contacts_page(7, Ok(page));
    let dir = app.contacts.lock().unwrap();
    assert_eq!(dir.load_state(), &zrust_notify_cpui::contacts::LoadState::Loaded);
    assert_eq!(dir.next_cursor(), Some("c2"));
    assert_eq!(dir.search("").len(), 2, "SSE row + node row, no duplicate");
}

#[cfg(not(windows))]
#[test]
fn clickb_retry_empty_loads_first_page() {
    let mut app = traycrash_app(7);
    app.retry_contacts_directory();
    let dir = app.contacts.lock().unwrap();
    assert_eq!(dir.load_state(),
        &zrust_notify_cpui::contacts::LoadState::Failed(
            zrust_notify_cpui::contacts::LoadErrorKind::NotConnected));
}

#[cfg(not(windows))]
#[test]
fn clickb_retry_with_cursor_goes_next_page_without_clearing() {
    let mut app = clickb_app_bound(7);
    assert!(app.contacts.lock().unwrap().start_load(7, "work"));
    let page = zrust_notify_cpui::contacts::NodePage::parse(&serde_json::json!({
        "items": [{"conv_id": "n1", "name": "Node One", "thread": "user"}],
        "next_cursor": "c2"
    })).unwrap();
    app.apply_contacts_page(7, Ok(page));
    // Bound session with a cursor: retry resumes with the NEXT page, which
    // starts an observable load and keeps the cursor/rows. The synthetic
    // node at 127.0.0.1:1 is unreachable, so the loader thread replies with
    // a failed page: state must leave `Loaded`, never clear a row, and keep
    // the cursor (a failed next page is retryable from where it stopped).
    app.retry_contacts_directory();
    {
        let dir = app.contacts.lock().unwrap();
        assert!(dir.is_loading(), "retry with cursor must start the next page load");
        assert_eq!(dir.next_cursor(), Some("c2"), "retry with cursor keeps the cursor");
        assert_eq!(dir.search("").len(), 2, "SSE row + node row survive the retry start");
    }
    // Drain the background loader's reply (it cannot reach the synthetic
    // node, so it delivers a failed page). Pump the bus until the directory
    // leaves `Loading` or the deadline passes; this mirrors the real
    // `update()` loop consuming `ContactsPage` without blocking on a waker.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        // Bus is a FIFO; read all pending messages synchronously without
        // blocking on a waker (the background loader thread pushes its
        // reply via `push`).
        let msgs: Vec<AppMsg> = app.bus.drain();
        for msg in msgs {
            if let AppMsg::ContactsPage(gen, res) = msg {
                app.apply_contacts_page(gen, res);
            }
        }
        let failed = app.contacts.lock().unwrap().page_failed();
        if failed {
            break;
        }
        if std::time::Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let dir = app.contacts.lock().unwrap();
    assert!(dir.page_failed(), "failed next page must land in a Failed state");
    assert_eq!(dir.next_cursor(), Some("c2"), "a failed next page keeps the cursor");
    assert_eq!(dir.search("").len(), 2, "no row cleared by the failed next page");
}

#[cfg(not(windows))]
#[test]
fn clickb_toggle_pin_filter_auto_both_ways() {
    let mut app = clickb_app_with_sse(7);
    let path = std::env::temp_dir().join(format!("clickb-{}.env", std::process::id()));
    let mut saved = Settings::default();
    saved.token = "synthetic".into();
    settings::save(&path, &saved).unwrap();
    app.env_path = Some(path.clone());
    let c = clickb_contact(&app);
    let key = c.popup_key();
    let ident = zrust_notify_cpui::contacts::pin_identity(&c);
    use crate::contacts_panel_state::ToggleKind as TK;
    // Pin both ways.
    app.bus.push(AppMsg::ContactToggle(app.epoch, c.clone(), TK::Pin));
    cpui::doctest::update(|control| app.update(control));
    assert!(app.popup_mgr.pinned_conversations().contains(&ident), "pin on");
    app.bus.push(AppMsg::ContactToggle(app.epoch, c.clone(), TK::Pin));
    cpui::doctest::update(|control| app.update(control));
    assert!(!app.popup_mgr.pinned_conversations().contains(&ident), "pin off");
    // Filter both ways.
    assert!(!app.filter_prefs.enabled("work", &key));
    app.bus.push(AppMsg::ContactToggle(app.epoch, c.clone(), TK::Filter));
    cpui::doctest::update(|control| app.update(control));
    assert!(app.filter_prefs.enabled("work", &key), "filter on");
    app.bus.push(AppMsg::ContactToggle(app.epoch, c.clone(), TK::Filter));
    cpui::doctest::update(|control| app.update(control));
    assert!(!app.filter_prefs.enabled("work", &key), "filter off");
    // Auto-image both ways.
    assert!(!app.image_prefs.enabled("work", &key));
    app.bus.push(AppMsg::ContactToggle(app.epoch, c.clone(), TK::AutoImage));
    cpui::doctest::update(|control| app.update(control));
    assert!(app.image_prefs.enabled("work", &key), "auto on");
    app.bus.push(AppMsg::ContactToggle(app.epoch, c.clone(), TK::AutoImage));
    cpui::doctest::update(|control| app.update(control));
    assert!(!app.image_prefs.enabled("work", &key), "auto off");
    std::fs::remove_file(path).unwrap();
}

#[cfg(not(windows))]
#[test]
fn clickb_selected_does_not_arm_filter() {
    let mut app = clickb_app_with_sse(7);
    let path = std::env::temp_dir().join(format!("clickbs-{}.env", std::process::id()));
    let mut saved = Settings::default();
    saved.token = "synthetic".into();
    settings::save(&path, &saved).unwrap();
    app.env_path = Some(path.clone());
    let c = clickb_contact(&app);
    app.bus.push(AppMsg::ContactSelected(app.epoch, c));
    cpui::doctest::update(|control| app.update(control));
    assert_eq!(app.popup_mgr.filter(), zrust_notify_cpui::cards::ToastFilter::default());
    assert!(!app.popup_mgr.filter().enabled && !app.popup_mgr.filter().selected);
    assert_eq!(
        settings::load(&path).unwrap().unwrap().toast_filter,
        zrust_notify_cpui::cards::ToastFilter::default()
    );
    std::fs::remove_file(path).unwrap();
}


// ---------------------------------------------------------------------------
// react-b: merged hover zone (react button + full picker shell + corridor).

fn react_b_messages(count: usize) -> (Popup, u64, Vec<Message>) {
    let mut app = popup();
    let messages: Vec<Message> = (0..count)
        .map(|i| {
            let mut m = Message::display_only(
                "acct",
                "room",
                "Nhóm React B",
                "Alice",
                &format!("row body {i}"),
                &format!("rb-{i}"),
                true,
                i as i64,
            );
            m.interaction = Some(advisory(Some(true)));
            m
        })
        .collect();
    let mut id = 0;
    for m in &messages {
        id = app.0.popup_mgr.add(m.clone());
    }
    (app, id, messages)
}

fn react_b_frame_at(
    app: &mut Popup,
    context: &mut Context,
    target: &mut Offscreen,
    point: (f32, f32),
    frames: usize,
) {
    context.input.pointer = Some(point);
    for _ in 0..frames {
        context.frame(target, app);
    }
}

fn react_b_label_bounds(context: &Context) -> Vec<(String, cpui::accesskit::Rect)> {
    context
        .accessibility()
        .nodes
        .iter()
        .filter_map(|(_, n)| {
            let value = n.value().or(n.label())?;
            (n.role() == cpui::accesskit::Role::Label
                && (value.contains("row body") || value == "Nhóm React B"))
                .then(|| (value.to_owned(), n.bounds().unwrap()))
        })
        .collect()
}

fn react_b_snapshot_state(app: &Popup, id: u64) -> (Vec<(u64, usize, (f32, f32, f32, f32))>, (f32, f32, f32, f32), (f32, f32)) {
    let mut rows: Vec<_> = app
        .0
        .message_rows
        .iter()
        .filter(|((rid, _), _)| *rid == id)
        .map(|((rid, idx), rect)| (*rid, *idx, *rect))
        .collect();
    rows.sort_by_key(|(_, idx, _)| *idx);
    (rows, app.0.history_viewports[&id], app.0.popup_size)
}

#[test]
fn react_b_picker_zone_geometry_covers_button_shell_gaps_corridor_and_unit_edges() {
    let react = (100.0_f32, 100.0_f32, 30.0_f32, 30.0_f32);
    // (picker rect, gap midpoint y, shell top, shell bottom): below and above placements.
    for (picker, gap_y, shell_top, shell_bottom) in [
        ((60.0_f32, 134.0_f32, 200.0_f32, 30.0_f32), 132.0_f32, 134.0_f32, 164.0_f32),
        ((60.0_f32, 66.0_f32, 200.0_f32, 30.0_f32), 98.0_f32, 66.0_f32, 96.0_f32),
    ] {
        // centre of the react button
        assert!(picker_zone_contains(react, picker, (115.0, 115.0)));
        // four corners of the 200x30 picker shell, including the outer cells
        for (px, py) in [
            (60.0, shell_top),
            (259.5, shell_top),
            (60.0, shell_bottom - 0.5),
            (259.5, shell_bottom - 0.5),
        ] {
            assert!(picker_zone_contains(react, picker, (px, py)), "shell corner {px},{py}");
        }
        // midpoint of the 4px gap and both ends of the 8px corridor band
        assert!(picker_zone_contains(react, picker, (115.0, gap_y)));
        assert!(picker_zone_contains(react, picker, (60.0, gap_y)));
        assert!(picker_zone_contains(react, picker, (129.5, gap_y)));
        // 1px outside the corridor on the left = not contained
        assert!(!picker_zone_contains(react, picker, (59.0, gap_y)));
        // x never opens past [picker.x, react.right] onto the neighbouring row text
        assert!(!picker_zone_contains(react, picker, (131.0, gap_y)));
        assert!(!picker_zone_contains(react, picker, (10.0, gap_y)));
        // the five 4px gaps between the six 30px cells belong to the zone
        let cell = picker_cell_width(picker.2);
        assert!((cell - 30.0).abs() < 0.001);
        for i in 0..5 {
            let gx = picker.0 + (i as f32 + 1.0) * cell + i as f32 * PICKER_GAP + PICKER_GAP / 2.0;
            assert!(
                picker_zone_contains(react, picker, (gx, shell_top + PICKER_HEIGHT / 2.0)),
                "cell gap {i}"
            );
            // cell centres stay inside as well
            let cx = picker.0 + i as f32 * (cell + PICKER_GAP) + cell / 2.0;
            assert!(picker_zone_contains(react, picker, (cx, shell_top + PICKER_HEIGHT / 2.0)));
        }
        // 1px outside the shell left/right/bottom
        assert!(!picker_zone_contains(react, picker, (59.0, shell_top + 15.0)));
        assert!(!picker_zone_contains(react, picker, (260.0, shell_top + 15.0)));
        assert!(!picker_zone_contains(react, picker, (150.0, shell_bottom)));
        // 1px outside the shell top (outside react/corridor too)
        assert!(!picker_zone_contains(react, picker, (150.0, shell_top - 0.5)));
    }
    // 1px above the corridor band (outside react + shell) when picker is below
    assert!(!picker_zone_contains(react, (60.0, 134.0, 200.0, 30.0), (70.0, 127.0)));
    // 1px below the corridor band (outside react + shell) when picker is above
    assert!(!picker_zone_contains(react, (60.0, 66.0, 200.0, 30.0), (70.0, 102.0)));
    // 1px above the react button (picker below) and 1px above the shell (picker above)
    assert!(!picker_zone_contains(react, (60.0, 134.0, 200.0, 30.0), (115.0, 99.0)));
    assert!(!picker_zone_contains(react, (60.0, 66.0, 200.0, 30.0), (115.0, 65.0)));
    // the shipped constants are untouched
    assert_eq!(
        (PICKER_WIDTH, PICKER_HEIGHT, PICKER_GAP, PICKER_SAFE_INSET, PICKER_CELL_COUNT),
        (200.0, 30.0, 4.0, 8.0, 6)
    );
    assert_eq!(PICKER_BRIDGE, 8.0);
    assert_eq!((REACTION_HOVER_DWELL.as_millis(), PICKER_CLOSE_GRACE.as_millis()), (500, 300));
}

#[test]
fn react_b_hover_zone_keeps_picker_from_button_through_covered_row_into_picker_cells() {
    let (mut app, id, messages) = react_b_messages(3);
    let mut context = static_context();
    let mut target = settle(&mut app, &mut context);
    for i in 0..3 {
        assert!(app.0.message_rows.contains_key(&(id, i)), "row {i} missing");
    }
    let normal_rows = react_b_snapshot_state(&app, id);
    let normal_card = app.0.picker_card_rects[&id];
    let normal_text = react_b_label_bounds(&context);
    assert!(!normal_text.is_empty());

    hover_message_row(&mut app, &mut context, &mut target, id, 0);
    dwell_open_picker(&mut app, &mut context, &mut target, id, 0);
    assert_eq!(app.0.reaction_pickers.get(&id), Some(&messages[0]));
    let react = app.0.react_button_rects[&(id, 0)];
    let picker = app.0.picker_panel_rects[&(id, 0)];
    let below = picker.1 >= react.1 + react.3;
    if !below {
        assert!(picker.1 + picker.3 <= react.1, "picker must sit below or above the button");
    }
    // the 4px gap (react button -> picker) lies in the next row's hover lane
    let gap_y = if below {
        (react.1 + react.3 + picker.1) / 2.0
    } else {
        (picker.1 + picker.3 + react.1) / 2.0
    };
    let corridor_span = react.0 + react.2 - picker.0;
    assert!(corridor_span > 0.0);
    let corridor_x = picker.0 + corridor_span / 2.0;
    let gap_point = (corridor_x, gap_y);
    assert!(picker_zone_contains(react, picker, gap_point));
    // a different row of the same card owns the pointer at this gap through its
    // own hover lane (the bug scenario): the merged zone overrides that.
    let other_row_lane_owner = (0..3).find(|index| {
        *index != 0
            && app
                .0
                .message_rows
                .get(&(id, *index))
                .is_some_and(|rect| message_row_hovered(*rect, Some(gap_point), true))
    });
    assert!(other_row_lane_owner.is_some(), "gap must cross a neighbouring row lane");

    let cell = picker_cell_width(picker.2);
    let mut path: Vec<(f32, f32)> = vec![
        (react.0 + react.2 / 2.0, react.1 + react.3 / 2.0),
        (corridor_x, if below { react.1 + react.3 - 1.0 } else { react.1 + 1.0 }),
        (corridor_x, if below { react.1 + react.3 + 0.5 } else { picker.1 + picker.3 - 0.5 }),
        gap_point,
        (corridor_x, if below { picker.1 - 0.5 } else { picker.1 + picker.3 + 0.5 }),
        (corridor_x, picker.1 + PICKER_HEIGHT / 2.0),
    ];
    for i in 0..5 {
        let gx = picker.0 + (i as f32 + 1.0) * cell + i as f32 * PICKER_GAP + PICKER_GAP / 2.0;
        path.push((gx, picker.1 + PICKER_HEIGHT / 2.0));
    }
    for i in 0..6 {
        let cx = picker.0 + i as f32 * (cell + PICKER_GAP) + cell / 2.0;
        path.push((cx, picker.1 + PICKER_HEIGHT / 2.0));
    }
    for point in path {
        react_b_frame_at(&mut app, &mut context, &mut target, point, 2);
        assert_eq!(
            app.0.reaction_pickers.get(&id),
            Some(&messages[0]),
            "picker must stay open at {point:?} (react={react:?} picker={picker:?})"
        );
        let cells = &app.0.picker_overlay_rects[&(id, 0)];
        assert_eq!(cells.len(), REACTION_PICKER_ICONS.len());
        assert_eq!(app.0.picker_panel_rects[&(id, 0)], picker);
        // no reflow: message rows/history/popup/card/text bounds stay identical
        assert_eq!(react_b_snapshot_state(&app, id), normal_rows, "geometry reflowed at {point:?}");
        assert_eq!(app.0.picker_card_rects[&id], normal_card);
        assert_eq!(react_b_label_bounds(&context), normal_text);
        assert!(!app.0.toasts.items[0].expanded, "picker must not expand the toast");
        assert!(!app.0.composer_open.contains(&id));
        // overlay stays strictly in BODY below the header
        let image = target.snapshot();
        let body = overlay_body_bounds(
            normal_card,
            normal_rows.1,
            (image.width as f32, image.height as f32),
        )
        .expect("body bounds");
        assert!(body.1 > normal_card.1, "header sits above body");
        for rect in [react, picker] {
            assert!(rect.0 >= body.0 && rect.0 + rect.2 <= body.0 + body.2 + 0.01);
            assert!(rect.1 >= body.1 && rect.1 + rect.3 <= body.1 + body.3 + 0.01);
        }
    }
    // click the heart cell: reacts to row 0's message only, closes picker,
    // never opens the composer or expands the toast.
    click_label(&mut app, &mut context, &mut target, reaction_glyph("heart"));
    assert!(!app.0.reaction_pickers.contains_key(&id));
    assert!(app.0.picker_overlay_rects.get(&(id, 0)).is_none());
    assert!(app.0.picker_panel_rects.get(&(id, 0)).is_none());
    let card = app.0.popup_mgr.snapshot().remove(0);
    assert_eq!(card.reaction_for(&messages[0]).expect("row 0 reaction").icon, "heart");
    assert!(card.reaction_for(&messages[1]).is_none());
    assert!(card.reaction_for(&messages[2]).is_none());
    assert!(!app.0.composer_open.contains(&id));
    assert!(!app.0.toasts.items[0].expanded);
    assert_eq!(app.0.message_rows.get(&(id, 0)), normal_rows.0.iter().find(|(_, idx, _)| *idx == 0).map(|(_, _, r)| r));
    assert_eq!(app.0.history_viewports[&id], normal_rows.1);
    assert_eq!(app.0.popup_size, normal_rows.2);
}

#[test]
fn react_b_leave_zone_grace_reentry_cancels_and_other_row_is_not_instant() {
    let (mut app, id, messages) = react_b_messages(3);
    let mut context = static_context();
    let mut target = settle(&mut app, &mut context);
    hover_message_row(&mut app, &mut context, &mut target, id, 0);
    dwell_open_picker(&mut app, &mut context, &mut target, id, 0);
    assert_eq!(app.0.reaction_pickers.get(&id), Some(&messages[0]));
    let react = app.0.react_button_rects[&(id, 0)];
    let picker = app.0.picker_panel_rects[&(id, 0)];
    let gap_y = if picker.1 >= react.1 + react.3 {
        (react.1 + react.3 + picker.1) / 2.0
    } else {
        (picker.1 + picker.3 + react.1) / 2.0
    };
    let in_zone = ((picker.0 + react.0 + react.2) / 2.0, gap_y);
    assert!(picker_zone_contains(react, picker, in_zone));
    // Outside point: another row's text, far left (not in corridor/button/shell).
    let other = app.0.message_rows[&(id, 1)];
    let outside = (other.0 + 2.0, other.1 + other.3 / 2.0);
    assert!(!picker_zone_contains(react, picker, outside));

    // Entering another row outside the zone must NOT close the picker at once:
    // the single 300ms grace starts instead.
    react_b_frame_at(&mut app, &mut context, &mut target, outside, 1);
    assert_eq!(app.0.reaction_pickers.get(&id), Some(&messages[0]), "other row closed picker instantly");
    assert!(app.0.picker_left_at.contains_key(&(id, 0)), "grace timer did not start");
    // Still open inside the grace window.
    context.frame(&mut target, &mut app);
    assert_eq!(app.0.reaction_pickers.get(&id), Some(&messages[0]));

    // Re-entering the merged zone within 300ms cancels the pending close.
    react_b_frame_at(&mut app, &mut context, &mut target, in_zone, 2);
    assert!(!app.0.picker_left_at.contains_key(&(id, 0)), "re-entry did not cancel grace");
    assert_eq!(app.0.reaction_pickers.get(&id), Some(&messages[0]));

    // Leave again; before 300ms still open, after 300ms closes.
    react_b_frame_at(&mut app, &mut context, &mut target, outside, 1);
    assert!(app.0.picker_left_at.contains_key(&(id, 0)));
    assert_eq!(app.0.reaction_pickers.get(&id), Some(&messages[0]));
    app.0.picker_left_at.insert(
        (id, 0),
        Instant::now() - PICKER_CLOSE_GRACE - Duration::from_millis(100),
    );
    context.frame(&mut target, &mut app);
    assert!(!app.0.reaction_pickers.contains_key(&id), "picker must close after grace");
    assert!(app.0.picker_overlay_rects.get(&(id, 0)).is_none());
    assert!(app.0.picker_panel_rects.get(&(id, 0)).is_none());
    // A closed picker cannot be clicked open by a stale pill.
    assert!(!app.0.toasts.items[0].expanded);
}

#[test]
fn react_b_all_six_reactions_clickable_on_grouped_card() {
    let (mut app, id, messages) = react_b_messages(3);
    let mut context = static_context();
    let mut target = settle(&mut app, &mut context);
    for icon in REACTION_PICKER_ICONS {
        // Wait for the previous reaction to leave Sending (popup has no session;
        // the callback fails fast, which is enough to make the card not busy).
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            let card = &app.0.popup_mgr.snapshot()[0];
            if card.status != CardStatus::Sending && card.react_status != CardStatus::Sending {
                break;
            }
            context.frame(&mut target, &mut app);
            std::thread::sleep(Duration::from_millis(1));
        }
        target = settle(&mut app, &mut context);
        hover_message_row(&mut app, &mut context, &mut target, id, 0);
        dwell_open_picker(&mut app, &mut context, &mut target, id, 0);
        assert_eq!(app.0.reaction_pickers.get(&id), Some(&messages[0]));
        assert_eq!(app.0.picker_overlay_rects[&(id, 0)].len(), REACTION_PICKER_ICONS.len());
        click_label(&mut app, &mut context, &mut target, reaction_glyph(icon));
        let card = app.0.popup_mgr.snapshot().remove(0);
        assert_eq!(
            card.reaction_for(&messages[0]).expect("row 0 reaction missing").icon,
            icon
        );
        assert!(card.reaction_for(&messages[1]).is_none());
        assert!(card.reaction_for(&messages[2]).is_none());
        assert!(!app.0.reaction_pickers.contains_key(&id), "picker must close after {icon}");
        assert!(!app.0.composer_open.contains(&id), "react must not open composer ({icon})");
        assert!(!app.0.toasts.items[0].expanded, "react must not expand ({icon})");
    }
}

#[test]
fn react_b_locked_group_hides_actions_and_manager_guard_rejects_react() {
    let (mut app, id, messages) = react_b_messages(2);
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
    assert!(!tree.nodes.iter().any(|(_, n)| n.label() == Some("☺")), "locked row shows react");
    assert!(!tree.nodes.iter().any(|(_, n)| n.label() == Some("↶")), "locked row shows reply");
    // Even forcing a picker target/dwell on the locked row cannot open it.
    app.0.reaction_pickers.insert(locked_id, locked.clone());
    app.0.react_hover_since.insert(
        (locked_id, 0),
        Instant::now() - REACTION_HOVER_DWELL - Duration::from_millis(100),
    );
    context.frame(&mut target, &mut app);
    context.frame(&mut target, &mut app);
    assert!(!app.0.reaction_pickers.contains_key(&locked_id));
    assert!(app.0.picker_overlay_rects.get(&(locked_id, 0)).is_none());
    assert!(app.0.picker_panel_rects.get(&(locked_id, 0)).is_none());
    assert!(app.0.toasts.items.iter().all(|t| !t.expanded));
    // Direct manager call bypassing the UI is rejected by the can_reply guard.
    let before = app.0.popup_mgr.snapshot();
    assert!(before.iter().find(|c| c.id == locked_id).unwrap().reactions.is_empty());
    app.0.popup_mgr.react_message(locked_id, &locked, "heart");
    let after = app.0.popup_mgr.snapshot();
    let card = after.iter().find(|c| c.id == locked_id).unwrap();
    assert!(card.reactions.is_empty(), "guarded react_message must not react to locked message");
    assert_ne!(card.react_status, CardStatus::Sending);
    assert!(card.react_message.is_none());
    // Allowed card still reacts through the same manager path.
    app.0.popup_mgr.react_message(id, &messages[0], "heart");
    let allowed = app.0.popup_mgr.snapshot();
    let card = allowed.iter().find(|c| c.id == id).unwrap();
    assert_eq!(card.reaction_for(&messages[0]).unwrap().icon, "heart");
}

#[test]
fn react_c_frame5_picker_grace_hides_other_row_hover_actions_then_restores() {
    let (mut app, id, messages) = react_b_messages(3);
    let mut context = static_context();
    let mut target = settle(&mut app, &mut context);
    hover_message_row(&mut app, &mut context, &mut target, id, 0);
    dwell_open_picker(&mut app, &mut context, &mut target, id, 0);
    assert_eq!(app.0.reaction_pickers.get(&id), Some(&messages[0]));
    assert_eq!(app.0.picker_overlay_rects[&(id, 0)].len(), 6);
    let react = app.0.react_button_rects[&(id, 0)];
    let picker = app.0.picker_panel_rects[&(id, 0)];
    let other = app.0.message_rows[&(id, 2)];
    let outside = (other.0 + 2.0, other.1 + other.3 / 2.0);
    assert!(!picker_zone_contains(react, picker, outside), "row 2 text must be outside the merged zone");

    // Frame 5: cursor left the zone onto row 2 text (<300ms grace).
    react_b_frame_at(&mut app, &mut context, &mut target, outside, 1);
    assert_eq!(app.0.reaction_pickers.get(&id), Some(&messages[0]), "grace must keep the picker open");
    assert!(app.0.picker_left_at.contains_key(&(id, 0)), "grace timer must be running");
    assert_eq!(app.0.picker_overlay_rects.get(&(id, 0)).map(Vec::len), Some(6), "all six picker cells stay rendered");
    assert!(app.0.picker_panel_rects.contains_key(&(id, 0)), "picker shell stays retained");
    // Render-model: row 2 is hovered but its hover action overlay is not drawn/retained.
    assert!(
        app.0.action_overlay_rects.get(&(id, 2)).is_none(),
        "row 2 hover action rects leaked under an open picker: {:?}",
        app.0.action_overlay_rects
    );
    assert!(
        app.0.action_overlay_rects.get(&(id, 0)).is_none(),
        "owner row 0 is not hovered, so its actions stay hidden"
    );
    let tree = context.accessibility();
    for label in ["☺", "↶"] {
        assert!(
            !tree.nodes.iter().any(|(_, n)| n.label() == Some(label)),
            "frame 5 render model must not expose {label} while the picker is open in grace"
        );
    }
    // Still inside the grace window on the next frame: unchanged.
    context.frame(&mut target, &mut app);
    assert_eq!(app.0.reaction_pickers.get(&id), Some(&messages[0]));
    assert!(app.0.action_overlay_rects.get(&(id, 2)).is_none());
    let tree = context.accessibility();
    assert!(!tree.nodes.iter().any(|(_, n)| n.label() == Some("☺")));

    // Frame 6: grace expires (>300ms) -> picker closes and row 2 hover actions return.
    app.0.picker_left_at.insert(
        (id, 0),
        Instant::now() - PICKER_CLOSE_GRACE - Duration::from_millis(100),
    );
    for _ in 0..4 {
        context.frame(&mut target, &mut app);
    }
    assert!(!app.0.reaction_pickers.contains_key(&id), "picker must close after grace");
    assert!(app.0.picker_overlay_rects.get(&(id, 0)).is_none());
    assert!(app.0.picker_panel_rects.get(&(id, 0)).is_none());
    let rects = app.0.action_overlay_rects.get(&(id, 2)).expect("row 2 hover action rects must return after grace");
    assert_eq!(rects.len(), 2, "row 2 must expose react + reply buttons again: {rects:?}");
    let tree = context.accessibility();
    for label in ["☺", "↶"] {
        assert!(
            tree.nodes.iter().any(|(_, n)| n.label() == Some(label)),
            "frame 6 render model must expose {label} on hovered row 2"
        );
    }
}

#[test]
fn react_b_picker_flips_above_near_bottom_and_stays_clickable() {
    let (mut app, id, messages) = react_b_messages(5);
    let mut context = static_context();
    let mut target = settle(&mut app, &mut context);
    for i in 0..5 {
        assert!(app.0.message_rows.contains_key(&(id, i)), "row {i} missing");
    }
    let target_index = 4;
    hover_message_row(&mut app, &mut context, &mut target, id, target_index);
    dwell_open_picker(&mut app, &mut context, &mut target, id, target_index);
    assert_eq!(app.0.reaction_pickers.get(&id), Some(&messages[target_index]));
    let react = app.0.react_button_rects[&(id, target_index)];
    let picker = app.0.picker_panel_rects[&(id, target_index)];
    assert!(
        picker.1 + picker.3 <= react.1,
        "near the bottom the picker must flip above: react={react:?} picker={picker:?}"
    );
    let gap_y = (picker.1 + picker.3 + react.1) / 2.0;
    let corridor = ((picker.0 + react.0 + react.2) / 2.0, gap_y);
    assert!(picker_zone_contains(react, picker, corridor));
    react_b_frame_at(&mut app, &mut context, &mut target, corridor, 2);
    assert_eq!(app.0.reaction_pickers.get(&id), Some(&messages[target_index]));
    assert_eq!(app.0.picker_overlay_rects[&(id, target_index)].len(), 6);
    // move into the first cell (heart) and click it
    let first_cell = (picker.0 + 15.0, picker.1 + 15.0);
    react_b_frame_at(&mut app, &mut context, &mut target, first_cell, 2);
    assert_eq!(app.0.reaction_pickers.get(&id), Some(&messages[target_index]));
    click_label(&mut app, &mut context, &mut target, reaction_glyph("heart"));
    let card = app.0.popup_mgr.snapshot().remove(0);
    assert_eq!(card.reaction_for(&messages[target_index]).expect("row 4 reaction").icon, "heart");
    for (i, m) in messages.iter().enumerate() {
        if i != target_index {
            assert!(card.reaction_for(m).is_none(), "wrong message row {i} reacted");
        }
    }
    assert!(!app.0.reaction_pickers.contains_key(&id));
    assert!(!app.0.composer_open.contains(&id));
}

#[test]
fn ui_ack_stall_does_not_block_reader_reconnect_after_socket_close() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    struct StallServer {
        url: String,
        sse_connections: Arc<AtomicUsize>,
        stop: Arc<AtomicBool>,
        worker: Option<std::thread::JoinHandle<()>>,
    }

    impl StallServer {
        fn start() -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            listener.set_nonblocking(true).unwrap();
            let url = format!("http://{}", listener.local_addr().unwrap());
            let sse_connections = Arc::new(AtomicUsize::new(0));
            let stop = Arc::new(AtomicBool::new(false));
            let count = sse_connections.clone();
            let done = stop.clone();
            let worker = std::thread::spawn(move || {
                while !done.load(Ordering::SeqCst) {
                    match listener.accept() {
                        Ok((mut stream, _)) => {
                            let count = count.clone();
                            std::thread::spawn(move || {
                                let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                                let mut request = Vec::new();
                                let mut byte = [0u8; 1];
                                while !request.ends_with(b"\r\n\r\n") {
                                    match stream.read(&mut byte) {
                                        Ok(1) => request.push(byte[0]),
                                        _ => break,
                                    }
                                }
                                let first = String::from_utf8_lossy(&request)
                                    .lines()
                                    .next()
                                    .unwrap_or("")
                                    .to_string();
                                if first.starts_with("GET /v1/bus/status") {
                                    let body = r#"{"ok":true,"data":{"format":"zrust-bus-manifest/1","contracts":{"envelope":1,"cursor":"packaged/1"},"verdict":"fit"}}"#;
                                    let response = format!(
                                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                                        body.len(),
                                        body
                                    );
                                    let _ = stream.write_all(response.as_bytes());
                                    let _ = stream.flush();
                                } else if first.starts_with("GET /v1/events") {
                                    count.fetch_add(1, Ordering::SeqCst);
                                    let event = serde_json::json!({
                                        "v": 1, "account": "work", "type": "message", "tier": "A",
                                        "ts": 1700000000000i64, "origin": "live",
                                        "thread": {"conv_id": "stall-conv", "name": "Stall"},
                                        "payload": {"thread": "group", "is_self": false,
                                            "msg": {"msgId": "stall-msg", "dName": "Sender", "uidFrom": "sender-id", "content": "hello"}}
                                    })
                                    .to_string();
                                    let frame = format!("id: stall-red\ndata: {event}\n\n");
                                    let response = format!(
                                        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked\r\n\r\n{:x}\r\n{}\r\n0\r\n\r\n",
                                        frame.len(),
                                        frame
                                    );
                                    let _ = stream.write_all(response.as_bytes());
                                    let _ = stream.flush();
                                }
                            });
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            std::thread::sleep(Duration::from_millis(5));
                        }
                        Err(_) => break,
                    }
                }
            });
            Self { url, sse_connections, stop, worker: Some(worker) }
        }
    }

    impl Drop for StallServer {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::SeqCst);
            if let Some(worker) = self.worker.take() {
                let _ = worker.join();
            }
        }
    }

    let server = StallServer::start();
    let mut app = popup().0;
    app.node_url = server.url.clone();
    app.token = "synthetic-ui-stall-token".into();
    app.account = "work".into();
    app.connect();
    // Deliberately never pump the UI update loop: the first Arrived message
    // stays unacknowledged, like a hung/slow CPUI thread.
    let deadline = Instant::now() + Duration::from_secs(6);
    while Instant::now() < deadline && server.sse_connections.load(Ordering::SeqCst) < 2 {
        std::thread::sleep(Duration::from_millis(20));
    }
    let reconnected = server.sse_connections.load(Ordering::SeqCst) >= 2;
    let cursor_uncommitted = app.session.as_ref().is_some_and(|s| s.cursor().is_empty());
    // Unblock the baseline callback before asserting so the failed red run
    // does not strand its reader thread.
    app.disconnect(false);
    for msg in app.bus.drain() {
        if let AppMsg::Arrived(_, _, ack) = msg {
            let _ = ack.send(Ok(()));
        }
    }
    assert!(
        reconnected,
        "reader stayed blocked on the unacknowledged UI callback; SSE connections = {}",
        server.sse_connections.load(Ordering::SeqCst)
    );
    assert!(cursor_uncommitted, "timed-out UI ACK must not commit the SSE cursor");
}

#[test]
fn ui_arrival_queue_overflow_is_bounded_and_counted() {
    let bus = Bus::new();
    for _ in 0..ARRIVED_QUEUE_CAPACITY {
        bus.push_arrived(1, Message::display_only("a", "c", "C", "S", "hello", "", false, 1))
            .expect("queue slot available");
    }
    let error = bus
        .push_arrived(1, Message::display_only("a", "c", "C", "S", "overflow", "", false, 2))
        .expect_err("full arrival queue must reject without dropping silently");
    assert_eq!(error.code, "DELIVERY_QUEUE_FULL");
    assert_eq!(bus.arrival_overflows.load(std::sync::atomic::Ordering::Relaxed), 1);
    assert_eq!(
        bus.inbox.lock().unwrap().iter().filter(|msg| matches!(msg, AppMsg::Arrived(..))).count(),
        ARRIVED_QUEUE_CAPACITY
    );
}

use std::sync::atomic::{AtomicBool, Ordering};

struct LifecycleServer {
    url: String,
    events: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
    worker: Option<std::thread::JoinHandle<()>>,
}

impl LifecycleServer {
    fn start() -> Self {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::sync::atomic::AtomicUsize;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let events = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let next_id = Arc::new(AtomicUsize::new(1));
        let ev = events.clone();
        let done = stop.clone();
        let seq = next_id.clone();
        let worker = std::thread::spawn(move || {
            while !done.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let ev = ev.clone();
                        let done = done.clone();
                        let n = seq.fetch_add(1, Ordering::SeqCst);
                        std::thread::spawn(move || {
                            let _ = stream.set_read_timeout(Some(Duration::from_millis(150)));
                            let mut request = Vec::new();
                            let mut byte = [0u8; 1];
                            while !request.ends_with(b"\r\n\r\n") {
                                match stream.read(&mut byte) {
                                    Ok(1) => request.push(byte[0]),
                                    _ => return,
                                }
                            }
                            let head = String::from_utf8_lossy(&request);
                            let first = head.lines().next().unwrap_or("");
                            if first.starts_with("GET /v1/bus/status") {
                                let body = r#"{"ok":true,"data":{"format":"zrust-bus-manifest/1","contracts":{"envelope":1,"cursor":"packaged/1"},"verdict":"fit"}}"#;
                                let response = format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", body.len(), body);
                                let _ = stream.write_all(response.as_bytes());
                                let _ = stream.flush();
                                return;
                            }
                            if !first.starts_with("GET /v1/events") {
                                return;
                            }
                            let client_id = head.lines().find_map(|line| {
                                let (k, v) = line.split_once(':')?;
                                k.eq_ignore_ascii_case("x-client-id").then(|| v.trim().to_string())
                            }).unwrap_or_default();
                            let tag = format!("{}#{}", client_id, n);
                            ev.lock().unwrap().push(format!("open:{tag}"));
                            let response = b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked\r\n\r\n8\r\n: ping\r\n\r\n";
                            let _ = stream.write_all(response);
                            let _ = stream.flush();
                            let mut buf = [0u8; 32];
                            loop {
                                match stream.read(&mut buf) {
                                    Ok(0) => {
                                        ev.lock().unwrap().push(format!("fin:{tag}"));
                                        break;
                                    }
                                    Ok(_) => {}
                                    Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {
                                        if done.load(Ordering::SeqCst) { break; }
                                    }
                                    Err(_) => {
                                        ev.lock().unwrap().push(format!("fin:{tag}"));
                                        break;
                                    }
                                }
                            }
                        });
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        Self { url, events, stop, worker: Some(worker) }
    }

    fn snapshot(&self) -> Vec<String> { self.events.lock().unwrap().clone() }

    fn wait_for(&self, pred: impl Fn(&[String]) -> bool, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            if pred(&self.snapshot()) { return true; }
            std::thread::sleep(Duration::from_millis(5));
        }
        pred(&self.snapshot())
    }
}

impl Drop for LifecycleServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = std::net::TcpStream::connect(self.url.trim_start_matches("http://"));
        if let Some(w) = self.worker.take() { let _ = w.join(); }
    }
}

fn lifecycle_app(server: &LifecycleServer, dir: &Path) -> NotifyApp {
    std::fs::create_dir_all(dir).unwrap();
    let mut app = popup().0;
    app.env_path = Some(dir.join(".env"));
    app.node_url = server.url.clone();
    app.token = "synthetic-lifecycle-token".into();
    app.account = "work".into();
    app
}

#[test]
fn intentional_close_and_update_send_fin_within_two_seconds_and_never_reconnect() {
    let temp = std::env::temp_dir().join(format!("tsw-w2c-close-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&temp);
    let server = LifecycleServer::start();
    let mut app = lifecycle_app(&server, &temp);
    app.connect();
    assert!(server.wait_for(|e| e.iter().any(|x| x.starts_with("open:")), Duration::from_secs(3)));
    let session = app.session.clone().expect("session");
    let started = Instant::now();
    app.disconnect(false);
    assert!(started.elapsed() <= Duration::from_secs(2), "close waited {:?}", started.elapsed());
    assert!(server.wait_for(|e| e.iter().any(|x| x.starts_with("fin:")), Duration::from_secs(2)));
    // Idempotent double close (app path + session path).
    app.disconnect(false);
    session.close();
    session.close();
    std::thread::sleep(Duration::from_millis(450));
    let events = server.snapshot();
    assert_eq!(events.iter().filter(|x| x.starts_with("open:")).count(), 1, "reconnected after close: {events:?}");
    assert_eq!(events.iter().filter(|x| x.starts_with("fin:")).count(), 1, "duplicate FIN/close: {events:?}");

    // Update/restart path uses the same intentional close before process quit.
    let server2 = LifecycleServer::start();
    let temp2 = std::env::temp_dir().join(format!("tsw-w2c-update-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&temp2);
    let mut app2 = lifecycle_app(&server2, &temp2);
    app2.started = true;
    app2.connect();
    assert!(server2.wait_for(|e| e.iter().any(|x| x.starts_with("open:")), Duration::from_secs(3)));
    app2.bus.push(AppMsg::Update(UpdateEvent::RestartRequired));
    let started = Instant::now();
    cpui::doctest::update(|control| app2.update(control));
    assert!(started.elapsed() <= Duration::from_secs(2), "update close waited {:?}", started.elapsed());
    assert!(server2.wait_for(|e| e.iter().any(|x| x.starts_with("fin:")), Duration::from_secs(2)));
    std::thread::sleep(Duration::from_millis(450));
    assert_eq!(server2.snapshot().iter().filter(|x| x.starts_with("open:")).count(), 1, "reconnected after update close");
    let _ = std::fs::remove_dir_all(&temp);
    let _ = std::fs::remove_dir_all(&temp2);
}

#[test]
fn client_id_is_persistent_per_machine_account_and_old_stream_closes_before_new_generation() {
    let temp = std::env::temp_dir().join(format!("tsw-w2c-client-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&temp);
    std::fs::create_dir_all(&temp).unwrap();
    let env_path = temp.join(".env");
    let id = zrust_notify_cpui::settings::client_id_for(&env_path, "work").unwrap();
    assert!(id.starts_with("toast-") && id.len() > 32);
    assert_eq!(id, zrust_notify_cpui::settings::client_id_for(&env_path, "work").unwrap());
    assert_ne!(id, zrust_notify_cpui::settings::client_id_for(&env_path, "other").unwrap());

    let server = LifecycleServer::start();
    let mut app = lifecycle_app(&server, &temp);
    app.connect();
    assert!(server.wait_for(|e| e.iter().any(|x| x.starts_with("open:")), Duration::from_secs(3)));
    let first = app.session.clone().unwrap();
    let first_epoch = app.epoch;
    let first_open = server.snapshot().into_iter().find(|x| x.starts_with("open:")).unwrap();
    assert_eq!(first_open, format!("open:{id}#{}", first_open.rsplit_once('#').unwrap().1));

    // Opening a replacement stream closes the old one first and bumps generation.
    app.connect();
    assert!(first.is_closed(), "old session must be intentionally closed");
    assert!(app.epoch > first_epoch, "generation must advance");
    let current_epoch = app.epoch;
    assert!(server.wait_for(|e| e.iter().filter(|x| x.starts_with("open:")).count() >= 2, Duration::from_secs(3)));
    let events = server.snapshot();
    let fin_pos = events.iter().position(|x| x == &format!("fin:{id}#{}", first_open.rsplit_once('#').unwrap().1)).expect("first stream FIN");
    let second_open_pos = events.iter().enumerate().filter(|(_, x)| x.starts_with("open:")).nth(1).unwrap().0;
    assert!(fin_pos < second_open_pos, "old stream must close before new open: {events:?}");
    // A stale generation cannot update UI/status. Wait for the new stream's
    // connected status first so no legitimately queued current status races us.
    let connected_deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let mut saw_connected = false;
        for msg in app.bus.drain() {
            match msg {
                AppMsg::Arrived(_, _, ack) => { let _ = ack.send(Ok(())); }
                AppMsg::Status(e, s) if e == current_epoch && s.ends_with(zrust_notify_cpui::engine::STATUS_CONNECTED) => {
                    saw_connected = true;
                }
                _ => {}
            }
        }
        if saw_connected || Instant::now() >= connected_deadline { break; }
        std::thread::sleep(Duration::from_millis(5));
    }
    app.status = "current".into();
    app.bus.push(AppMsg::Status(first_epoch, "stale".into()));
    cpui::doctest::update(|control| app.update(control));
    assert_eq!(app.status, "current");
    assert_eq!(app.epoch, current_epoch);
    app.disconnect(false);

    // Simulated restart: a fresh app over the same config/account sends the same id.
    let mut restarted = lifecycle_app(&server, &temp);
    restarted.connect();
    assert!(server.wait_for(|e| e.iter().filter(|x| x.starts_with("open:")).count() >= 3, Duration::from_secs(3)));
    let opens: Vec<String> = server.snapshot().into_iter().filter(|x| x.starts_with("open:")).collect();
    assert!(opens.last().unwrap().starts_with(&format!("open:{id}#")), "restart id mismatch: {opens:?}");
    restarted.disconnect(false);
    let _ = std::fs::remove_dir_all(&temp);
}

#[cfg(not(windows))]
#[path = "unfit_c_tests.rs"]
mod unfit_c_tests;

// ---- tfd-w2: real CPUI render of 3 filter states (default OFF / owner ON / cleared) ----
struct TfdStripFx {
    text: String,
    w: u32,
    h: u32,
    size: f32,
    color: u32,
    bold: bool,
}
impl cpui::App for TfdStripFx {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let (w, h) = (self.w, self.h);
        let (text, size, color, bold) = (self.text.clone(), self.size, self.color, self.bold);
        ui.canvas(w as i32, h as i32).paint(|p| {
            p.rect(cpui::Rect::new(0., 0., w as f32, h as f32), cpui::Color::hex(0x0b0d0f));
            let f = if bold { cpui::Font::ui(size).bold() } else { cpui::Font::ui(size) };
            p.text(f, (8., 5.), &text, cpui::Color::hex(color));
        });
    }
}

fn tfd_strip(text: &str, w: u32, h: u32, size: f32, color: u32, bold: bool) -> (Vec<u32>, u32, u32) {
    let mut context = static_context();
    let mut target = Offscreen::new_transparent(w as f32, h as f32, 1.0).unwrap();
    let mut fx = TfdStripFx { text: text.into(), w, h, size, color, bold };
    for _ in 0..2 { context.frame(&mut target, &mut fx); }
    let s = target.snapshot();
    (s.pixels.to_vec(), s.width, s.height)
}

fn tfd_render_contacts_panel() -> (Vec<u32>, u32, u32) {
    struct ContactPanel {
        panel: crate::contacts_cpui::PanelView,
        view: crate::contacts::ContactsView,
    }
    impl App for ContactPanel {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            self.panel.ui(ui, &self.view, 1, 86_400_000 + 36_000_000);
        }
    }
    let contact = crate::contacts::Contact {
        account: "huunam".into(),
        conversation_id: "3806282590532374561".into(),
        name: "Nhà Nè Nha".into(),
        is_group: true,
        can_reply: Some(true),
        avatar_url: None,
        last_text: Some("Tin thử".into()),
        last_ts: Some(86_400_000),
        unread_count: Some(1),
    };
    let row = crate::contacts::ContactView {
        contact: contact.clone(), pinned: false, filter_on: true, auto_on: false,
    };
    let mut panel = ContactPanel {
        panel: crate::contacts_cpui::PanelView::default(),
        view: crate::contacts::ContactsView { pinned: vec![], recent: vec![row] },
    };
    panel.panel.selected = Some(crate::contacts::pin_identity(&contact));
    let mut context = static_context();
    let mut target = Offscreen::new_transparent(360., 720., 1.).unwrap();
    for _ in 0..3 { context.frame(&mut target, &mut panel); }
    let snap = target.snapshot();
    (snap.pixels.to_vec(), snap.width, snap.height)
}

fn tfd_owner_filter_via_explicit_cpui_click() -> zrust_notify_cpui::cards::ToastFilter {
    struct SelectContact {
        panel: crate::contacts_cpui::PanelView,
        view: crate::contacts::ContactsView,
    }
    impl App for SelectContact {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            self.panel.ui(ui, &self.view, 1, 86_400_000 + 36_000_000);
        }
    }
    let contact = crate::contacts::Contact {
        account: "huunam".into(),
        conversation_id: "3806282590532374561".into(),
        name: "Nhà Nè Nha".into(),
        is_group: true,
        can_reply: Some(true),
        avatar_url: None,
        last_text: Some("Tin thử".into()),
        last_ts: Some(86_400_000),
        unread_count: Some(1),
    };
    let row = crate::contacts::ContactView {
        contact: contact.clone(), pinned: false, filter_on: true, auto_on: false,
    };
    let mut panel = SelectContact {
        panel: crate::contacts_cpui::PanelView::default(),
        view: crate::contacts::ContactsView { pinned: vec![], recent: vec![row] },
    };
    let mut context = static_context();
    let mut target = Offscreen::new_transparent(360., 720., 1.).unwrap();
    for _ in 0..3 { context.frame(&mut target, &mut panel); }
    // Real press/release gesture in the production CPUI hit target at row-right.
    context.input.pointer = Some((304., 181.));
    context.input.pressed = true;
    context.input.down = true;
    context.frame(&mut target, &mut panel);
    context.input.released = true;
    context.input.down = false;
    context.frame(&mut target, &mut panel);
    assert!(panel.panel.drain_actions().any(|a|
        matches!(a, crate::contacts_cpui::Action::SelectForFilter(_))));
    let mut app = popup().0;
    app.select_contact_filter(contact);
    let filter = app.popup_mgr.filter();
    assert!(filter.enabled && filter.selected);
    assert_eq!(filter.conversation, "3806282590532374561");
    println!("OWNER PATH: real CPUI Lọc hội thoại press/release -> production select_contact_filter -> selected enabled render");
    filter
}

fn tfd_cleared_filter_via_real_xoa_click() -> zrust_notify_cpui::cards::ToastFilter {
    let mut app = MainForm(popup().0);
    app.0.popup_mgr.set_filter(tfd_owner_filter_via_explicit_cpui_click());
    let mut context = static_context();
    let mut target = Offscreen::new_transparent(720., 1050., 1.).unwrap();
    for _ in 0..3 { context.frame(&mut target, &mut app); }
    let tree = context.accessibility();
    let bounds = tree.nodes.iter().find(|(_, node)| node.label() == Some("Xoá"))
        .and_then(|(_, node)| node.bounds()).expect("real Xoá button bounds");
    context.input.pointer = Some((((bounds.x0 + bounds.x1) / 2.) as f32, ((bounds.y0 + bounds.y1) / 2.) as f32));
    context.input.pressed = true;
    context.input.down = true;
    context.frame(&mut target, &mut app);
    context.input.released = true;
    context.input.down = false;
    context.frame(&mut target, &mut app);
    let filter = app.0.popup_mgr.filter();
    assert_eq!(filter, zrust_notify_cpui::cards::ToastFilter::default(), "real Xoá must return to default OFF");
    println!("CLEAR PATH: real MainForm Xoá press/release -> default OFF tile state");
    filter
}

fn tfd_render_state(filter: zrust_notify_cpui::cards::ToastFilter, dir: &std::path::Path) -> (Vec<u32>, u32, u32) {
    let mut app = MainForm(popup().0);
    app.0.status = zrust_notify_cpui::engine::STATUS_CONNECTED.into();
    app.0.popup_mgr.add(Message::display_only("huunam", "3806282590532374561", "Nhà Nè Nha", "Nhung", "one", "m1", true, 1));
    app.0.popup_mgr.add(Message::display_only("huunam", "other-conversation", "Khác", "An", "two", "m2", true, 2));
    app.0.popup_mgr.set_filter(filter);
    let _ = dir;
    let mut context = static_context();
    let mut target = Offscreen::new_transparent(720.0, 1050.0, 1.0).unwrap();
    for _ in 0..3 { context.frame(&mut target, &mut app); }
    let tree = context.accessibility();
    let labels: Vec<String> = tree.nodes.iter().flat_map(|(_, n)| [n.label(), n.value()]).flatten().map(|t| t.to_owned()).collect();
    assert!(labels.iter().any(|l| l == "Lọc thông báo"), "filter checkbox label missing");
    let has_chip = labels.iter().any(|l| l.contains("Chỉ hội thoại:"));
    let expected_chip = app.0.popup_mgr.filter().selected;
    assert_eq!(has_chip, expected_chip, "chip visibility must match filter.selected");
    let filter = app.0.popup_mgr.filter();
    assert_eq!(labels.iter().any(|l| l == "Xoá"), expected_chip, "clear visibility must match selected state");
    let count_label = format!("{} tin bị lọc", if filter.enabled { 1 } else { 0 });
    assert!(labels.contains(&count_label), "wrong filtered-count label: {labels:?}");
    if expected_chip {
        assert!(labels.iter().any(|l| l.starts_with("Chỉ hội thoại: Nhà Nè Nha")), "full named chip missing");
    }
    for (_, node) in &tree.nodes {
        if [node.label(), node.value()].into_iter().flatten().any(|s|
            s == "Xoá" || s == "Lọc thông báo" || s.contains("Chỉ hội thoại:") || s.ends_with("tin bị lọc")) {
            if let Some(r) = node.bounds() {
                assert!(r.x0 >= 0. && r.y0 >= 0. && r.x1 <= 720. && r.y1 <= 1050., "filter UI bounds outside tile: {r:?}");
                println!("filter enabled={} selected={}: {:?} {:?} bounds={r:?}", filter.enabled, filter.selected, node.label(), node.value());
            }
        }
    }
    let s = target.snapshot();
    (s.pixels.to_vec(), s.width, s.height)
}

#[test]
fn tfd_w5_contacts_unread_badge_clears_explicit_filter_button_geometry() {
    use crate::contacts_cpui::{filter_button_rect, unread_badge_rect, Action};

    for row_y in [0.0, 169.0, 294.0, 648.0] {
        for unread in [1, 9, 10, 999] {
            let badge = unread_badge_rect(row_y, unread);
            let button = filter_button_rect(row_y);
            let intersects = badge.x < button.x + button.w
                && badge.x + badge.w > button.x
                && badge.y < button.y + button.h
                && badge.y + badge.h > button.y;
            assert!(!intersects, "unread={unread} badge={badge:?} button={button:?}");
            assert_eq!((button.w, button.h), (76.0, 32.0));
            assert!(button.h >= 32.0, "dedicated hit target must remain desktop-sized");
        }
    }
    // Keep explicit action identity distinct from row selection.
    let key = "contact".to_owned();
    assert_ne!(Action::Select(key.clone()), Action::SelectForFilter(key));
}

#[test]
fn tfd_w2_render_three_states_2400() {
    let Ok(dir) = std::env::var("TFD_W2_RENDER_DIR") else { return; };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();

    // 1) default OFF after update/startup: no filter, 0 filtered.
    let default_off = zrust_notify_cpui::cards::ToastFilter::default();
    let off = tfd_render_state(default_off.clone(), &dir);

    // 2) owner explicitly enables exact-conversation filter: 1 filtered, chip + Xoá.
    let owner_on = tfd_owner_filter_via_explicit_cpui_click();
    let on = tfd_render_state(owner_on.clone(), &dir);

    // 3) after Xoá: clear_selected returns to default OFF, 0 filtered, no chip.
    let cleared = tfd_cleared_filter_via_real_xoa_click();
    assert_eq!(cleared, default_off);
    let clr = tfd_render_state(cleared, &dir);
    assert_eq!(off.0, clr.0, "cleared state must render identically to default OFF (no reflow)");
    assert_ne!(off.0, on.0, "owner ON state must visibly differ (checked + chip + count)");

    let cw = 2400u32;
    let ch = 1960u32;
    let mut rgba = vec![0u8; (cw * ch * 4) as usize];
    for px in rgba.chunks_exact_mut(4) { px.copy_from_slice(&[0x0b, 0x0d, 0x0f, 0xff]); }
    let put_strip = |rgba: &mut Vec<u8>, p: &(Vec<u32>, u32, u32), x: u32, y: u32| {
        for yy in 0..p.2 {
            for xx in 0..p.1 {
                let px = p.0[(yy * p.1 + xx) as usize];
                let i = (((y + yy) * cw + (x + xx)) * 4) as usize;
                rgba[i] = ((px >> 16) & 255) as u8;
                rgba[i + 1] = ((px >> 8) & 255) as u8;
                rgba[i + 2] = (px & 255) as u8;
                rgba[i + 3] = 255;
            }
        }
    };
    put_strip(&mut rgba, &tfd_strip(
        "Zalo Toast tfd-w4 — mặc định TẮT lọc: 3 trạng thái thật từ CPUI MainForm (720×1050, Noto Sans 1×) · v0.1.45 chưa bump · GUI Windows thật NOT_VERIFIED",
        2370, 28, 13., 0x79f1d9, true,
    ), 15, 10);
    let captions = [
        ("1) MẶC ĐỊNH TẮT sau update — checkbox trống, 0 tin bị lọc, không chip, 2 hội thoại hiện", 0x79f1d9),
        ("2) OWNER BẬT — checkbox tick, chip Nhà Nè Nha + Xoá, 1 tin bị lọc (owner chủ động)", 0xfde68a),
        ("3) ĐÃ XOÁ — về giống hệt mặc định TẮT, 0 tin bị lọc, persist sạch sau restart", 0xb0b7bf),
    ];
    for (i, (cap, color)) in captions.iter().enumerate() {
        put_strip(&mut rgba, &tfd_strip(cap, 720, 26, 11.5, *color, true), 60 + i as u32 * 780, 54);
    }
    let tiles = [&off, &on, &clr];
    for (i, tile) in tiles.iter().enumerate() {
        let x = 60 + i as u32 * 780;
        let y = 88u32;
        for yy in 0..tile.2 {
            for xx in 0..tile.1 {
                let px = tile.0[(yy * tile.1 + xx) as usize];
                let i = (((y + yy) * cw + (x + xx)) * 4) as usize;
                rgba[i] = ((px >> 16) & 255) as u8;
                rgba[i + 1] = ((px >> 8) & 255) as u8;
                rgba[i + 2] = (px & 255) as u8;
                rgba[i + 3] = 255;
            }
        }
    }
    // The actual production Contacts CPUI panel is rendered separately below tile 2.
    // It is deliberately not composited over the owner-enabled MainForm.
    put_strip(&mut rgba, &tfd_strip(
        "THAO TÁC OWNER: Danh bạ riêng — nút Lọc hội thoại, không che tile 2",
        720, 26, 11.5, 0x79f1d9, true,
    ), 840, 1140);
    let panel = tfd_render_contacts_panel();
    for yy in 0..panel.2 {
        for xx in 0..panel.1 {
            let px = panel.0[(yy * panel.1 + xx) as usize];
            let i = (((1180 + yy) * cw + (840 + xx)) * 4) as usize;
            rgba[i] = ((px >> 16) & 255) as u8;
            rgba[i + 1] = ((px >> 8) & 255) as u8;
            rgba[i + 2] = (px & 255) as u8;
            rgba[i + 3] = 255;
        }
    }
    let img = image::RgbaImage::from_vec(cw, ch, rgba).unwrap();
    let path = dir.join("tfd-render-2400.png");
    img.save(&path).unwrap();
    println!("wrote {} {}x{}", path.display(), cw, ch);
}
