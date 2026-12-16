use zrust_notify_cpui::{cards::{Manager, ToastFilter, MAX_CARDS}, engine::Message, settings::{self, Settings}};

fn msg(account: &str, room: &str, text: &str) -> Message {
    Message::display_only(account, room, &format!("Room {room}"), "Sender", text, "", true, 1)
}
fn filter(keyword: &str) -> ToastFilter {
    ToastFilter { enabled: true, keyword: keyword.into(), ..Default::default() }
}

#[test]
fn pins_above_regular_preserve_order_and_survive_regular_cap() {
    let m = Manager::new(None);
    m.add(msg("a", "regular", "hello"));
    let pin = m.add(msg("a", "pin", "hello"));
    m.set_pinned(pin, true);
    m.set_draft(pin, "keep draft");
    for n in 0..10 { m.add(msg("a", &format!("r{n}"), "hello")); }
    let cards = m.snapshot();
    assert_eq!(cards.len(), MAX_CARDS + 1);
    assert_eq!(cards[0].id, pin);
    assert!(cards[0].pinned);
    assert_eq!(cards[0].draft, "keep draft");
    assert_eq!(m.overflow(), 6);
}
#[test]
fn pinned_conversation_updates_and_unpins() {
    let m = Manager::new(None);
    let id = m.add(msg("a", "pin", "one"));
    m.set_pinned(id, true);
    assert_eq!(m.add(msg("a", "pin", "two")), id);
    assert_eq!(m.snapshot()[0].message_count, 2);
    m.set_pinned(id, false);
    assert!(!m.snapshot()[0].pinned);
    assert!(m.pinned_conversations().is_empty());
}
#[test]
fn pins_restore_after_clear_dismiss_and_restart() {
    let m = Manager::new(None);
    let id = m.add(msg("a", "pin", "one"));
    m.set_pinned(id, true);
    let keys = m.pinned_conversations();
    m.dismiss(id);
    assert!(m.snapshot().is_empty());
    m.add(msg("a", "pin", "two"));
    assert!(m.snapshot()[0].pinned);
    m.clear();
    m.add(msg("a", "pin", "three"));
    assert!(m.snapshot()[0].pinned);
    let restored = Manager::new(None);
    restored.set_pinned_conversations(keys);
    restored.add(msg("a", "pin", "four"));
    assert!(restored.snapshot()[0].pinned);
}
#[test]
fn pin_identity_isolated_by_account_and_group_and_delimiter_safe() {
    let m = Manager::new(None);
    let id = m.add(msg("a:[]", "room\"", "one"));
    m.set_pinned(id, true);
    m.add(msg("other", "room\"", "two"));
    let mut direct = msg("a:[]", "room\"", "three");
    direct.is_group = false;
    m.add(direct);
    assert_eq!(m.snapshot().iter().filter(|c| c.pinned).count(), 1);
    m.set_pinned_conversations(vec!["invalid".into()]);
    assert!(m.snapshot().iter().all(|c| !c.pinned));
}
#[test]
fn keyword_filter_is_case_insensitive_trimmed_and_restores_draft() {
    let m = Manager::new(None);
    let hidden = m.add(msg("a", "one", "not matching"));
    m.set_draft(hidden, "keep me");
    let visible = m.add(msg("a", "two", "Tiếng Việt HELLO"));
    m.set_filter(filter(" hello "));
    assert_eq!(m.snapshot()[0].id, visible);
    assert_eq!(m.filtered_count(), 1);
    m.set_filter(ToastFilter::default());
    assert_eq!(m.filtered_count(), 0);
    assert_eq!(m.snapshot()[0].draft, "keep me");
}
#[test]
fn conversation_matches_name_or_id_and_account_combines_with_keyword() {
    let m = Manager::new(None);
    m.add(msg("account-one", "target", "hello"));
    m.add(msg("account-two", "target", "hello"));
    m.add(msg("account-one", "other", "hello"));
    m.set_filter(ToastFilter { enabled: true, keyword: "HELLO".into(), conversation: "ROOM TARGET".into(), account: "ONE".into(), selected: false, selected_group: None, selected_name: String::new() });
    assert_eq!(m.snapshot().len(), 1);
    assert_eq!(m.filtered_count(), 2);
    let mut f = m.filter(); f.conversation = "target".into(); m.set_filter(f);
    assert_eq!(m.snapshot().len(), 1);
}
#[test]
fn hidden_arrivals_are_retained_counted_and_do_not_evict_visible_or_pinned() {
    let m = Manager::new(None);
    let id = m.add(msg("a", "pin", "hello")); m.set_pinned(id, true);
    m.set_filter(filter("hello"));
    for n in 0..9 { m.add(msg("a", &format!("hidden{n}"), "hidden")); }
    assert_eq!(m.snapshot().len(), 1);
    assert_eq!(m.filtered_count(), 9);
    assert_eq!(m.overflow(), 0);
    m.set_filter(ToastFilter::default());
    assert_eq!(m.snapshot().len(), MAX_CARDS + 1);
    assert_eq!(m.snapshot()[0].id, id);
    assert_eq!(m.overflow(), 4);
    let mut restored = Vec::new();
    loop {
        let batch: Vec<_> = m.snapshot().into_iter().filter(|card| !card.pinned).collect();
        if batch.is_empty() { break; }
        for card in batch {
            restored.push(card.message.conversation_id);
            m.dismiss(card.id);
        }
    }
    restored.sort();
    restored.dedup();
    assert_eq!(restored.len(), 9);
    assert_eq!(m.overflow(), 0);
}
#[test]
fn hidden_card_can_become_visible_on_new_message_without_losing_history() {
    let m = Manager::new(None);
    m.set_filter(filter("yes"));
    let id = m.add(msg("a", "room", "no"));
    assert_eq!(m.filtered_count(), 1);
    assert_eq!(m.add(msg("a", "room", "yes")), id);
    assert_eq!(m.filtered_count(), 1);
    assert_eq!(m.snapshot()[0].messages.len(), 1);
    assert_eq!(m.snapshot()[0].messages[0].text, "yes");
    assert_eq!(m.snapshot()[0].message_count, 2);
    m.set_filter(ToastFilter::default());
    assert_eq!(m.snapshot()[0].messages.len(), 2);
}

#[test]
fn keyword_projects_history_even_when_latest_does_not_match() {
    let m = Manager::new(None);
    let id = m.add(msg("a", "room", "YES older"));
    m.add(msg("a", "room", "hidden latest"));
    m.set_draft(id, "draft");
    m.set_filter(filter("yes"));
    let cards = m.snapshot();
    assert_eq!(cards.len(), 1);
    assert_eq!(cards[0].messages.len(), 1);
    assert_eq!(cards[0].messages[0].text, "YES older");
    assert_eq!(cards[0].message.text, "hidden latest", "reply provenance is not projected");
    assert_eq!(cards[0].message_count, 2, "arrival signal must remain stable");
    assert_eq!(cards[0].draft, "draft");
    assert_eq!(m.filtered_count(), 1);
    m.set_filter(ToastFilter::default());
    assert_eq!(m.snapshot()[0].messages.len(), 2);
}

#[test]
fn filtered_count_counts_rows_in_mixed_and_fully_hidden_cards() {
    let m = Manager::new(None);
    m.add(msg("a", "mixed", "yes"));
    m.add(msg("a", "mixed", "no one"));
    m.add(msg("a", "mixed", "no two"));
    m.add(msg("a", "hidden", "no three"));
    m.add(msg("a", "hidden", "no four"));
    m.set_filter(filter("yes"));
    assert_eq!(m.snapshot().len(), 1);
    assert_eq!(m.snapshot()[0].messages.len(), 1);
    assert_eq!(m.filtered_count(), 4);
    m.set_filter(filter("missing"));
    assert_eq!(m.filtered_count(), 5);
    m.set_filter(ToastFilter::default());
    assert_eq!(m.filtered_count(), 0);
    assert_eq!(m.snapshot().iter().map(|card| card.messages.len()).sum::<usize>(), 5);
}

#[test]
fn restored_overflow_survives_arrivals_and_can_be_selected_by_filter() {
    let m = Manager::new(None);
    m.set_filter(filter("visible"));
    let oldest = m.add(msg("a", "oldest", "hidden keep"));
    m.set_draft(oldest, "preserved");
    for n in 0..8 { m.add(msg("a", &format!("hidden{n}"), "hidden")); }
    m.set_filter(ToastFilter::default());
    assert_eq!(m.snapshot().len(), MAX_CARDS);
    assert_eq!(m.overflow(), 4);
    m.add(msg("a", "fresh", "fresh"));
    assert_eq!(m.snapshot().len(), MAX_CARDS);
    assert_eq!(m.overflow(), 5);
    m.set_filter(filter("keep"));
    assert_eq!(m.snapshot()[0].id, oldest);
    assert_eq!(m.snapshot()[0].draft, "preserved");
    assert_eq!(m.filtered_count(), 9);
    m.set_filter(ToastFilter::default());
    let mut ids = std::collections::BTreeSet::new();
    while let Some(card) = m.snapshot().first().cloned() {
        ids.insert(card.id);
        m.dismiss(card.id);
    }
    assert_eq!(ids.len(), 10);
    assert_eq!(m.overflow(), 0);
}

#[test]
fn partially_hidden_history_is_retained_when_card_exits_regular_stack() {
    let m = Manager::new(None);
    let id = m.add(msg("a", "mixed", "yes"));
    m.add(msg("a", "mixed", "hidden"));
    m.set_filter(filter("yes"));
    for n in 0..MAX_CARDS { m.add(msg("a", &format!("new{n}"), "yes")); }
    assert_eq!(m.snapshot().len(), MAX_CARDS);
    assert_eq!(m.filtered_count(), 1);
    assert_eq!(m.overflow(), 1);
    m.set_filter(filter("hidden"));
    assert_eq!(m.snapshot()[0].id, id);
    assert_eq!(m.snapshot()[0].messages[0].text, "hidden");
    m.set_filter(ToastFilter::default());
    for card in m.snapshot() { m.dismiss(card.id); }
    let restored = m.snapshot();
    assert_eq!(restored.len(), 1);
    assert_eq!(restored[0].id, id);
    assert_eq!(restored[0].messages.len(), 2);
}
#[test]
fn pin_does_not_bypass_filter() {
    let m = Manager::new(None);
    let id = m.add(msg("a", "room", "hidden")); m.set_pinned(id, true);
    m.set_filter(filter("visible"));
    assert!(m.snapshot().is_empty()); assert_eq!(m.filtered_count(), 1);
    m.set_filter(ToastFilter::default()); assert!(m.snapshot()[0].pinned);
}
#[test]
fn settings_pins_filter_roundtrip_and_preserve_unrelated_lines() {
    let m = Manager::new(None);
    let id = m.add(msg("a\"\\", "room", "hello")); m.set_pinned(id, true);
    let s = Settings { pinned_conversations: m.pinned_conversations(), toast_filter: ToastFilter {
        enabled: true, keyword: "Việt \" \\ $ #\n".into(), conversation: "room".into(), account: "a".into(),
        selected: false,
                selected_group: None,
                selected_name: String::new(),
    }, ..Default::default() };
    let dir = std::env::temp_dir().join(format!("pinfilter-model-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap(); let path = dir.join(".env");
    std::fs::write(&path, "# keep\nOTHER=keep\n").unwrap();
    settings::save(&path, &s).unwrap();
    assert!(settings::load(&path).unwrap().unwrap() == s);
    assert!(std::fs::read_to_string(&path).unwrap().starts_with("# keep\nOTHER=keep\n"));
    for invalid in ["ZRUST_NOTIFY_TOAST_FILTER='bad'", "ZRUST_NOTIFY_PINNED_CONVERSATIONS='{}'"] {
        std::fs::write(&path, invalid).unwrap();
        assert!(settings::load(&path).is_err());
        assert!(settings::save(&path, &s).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), invalid);
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn legacy_pin_keyword_loads_as_selected_selector_with_empty_keyword() {
    // Old .env wrote @pin:<JSON> into the keyword slot. Loading must
    // restore it to the `selected` selector and clear the keyword so
    // the UI never shows the internal pin code.
    let legacy_filter = ToastFilter {
        enabled: true,
        keyword: r#"@pin:[1,"work","room",true]"#.into(),
        conversation: "room".into(),
        account: "work".into(),
        ..Default::default()
    };
    let restored = legacy_filter.clone().from_legacy();
    assert!(restored.selected, "legacy @pin must arm the exact selector");
    assert_eq!(restored.keyword, "", "@pin code must not leak into the keyword slot");
    assert_eq!(restored.conversation, "room");
    assert_eq!(restored.account, "work");
    assert_eq!(restored.selected_group, Some(true), "legacy @pin keeps the group discriminator");
    assert_eq!(restored.selected_kind_label(), Some("nhóm"));
    assert_eq!(restored.selected_name, "", "legacy @pin carries no display name");
    assert_eq!(
        restored.selected_chip_label(),
        "Chỉ hội thoại: room (nhóm · room — work)",
        "legacy chip shows the ID first plus the group label"
    );

    // A fresh .env written after the fix never contains @pin in keyword.
    // selected is #[serde(skip)], so it must be restored in memory by
    // from_legacy, not by the .env itself.
    let m = Manager::new(None);
    let m_id = m.add(msg("work", "room", "hello"));
    let filter = ToastFilter::for_contact("work", "room", true, "Room room");
    assert!(!filter.keyword.starts_with("@pin:"), "for_contact must not write @pin into keyword");
    m.set_filter(filter.clone());
    assert_eq!(m.snapshot().len(), 1);
    assert_eq!(m.snapshot()[0].id, m_id);
    // Simulate what apply_settings does: serialize the current filter,
    // re-parse, and run from_legacy (which is a no-op for new filters).
    let json = serde_json::to_string(&m.filter()).unwrap();
    let reloaded: ToastFilter = serde_json::from_str(&json).unwrap();
    assert!(reloaded.from_legacy().selected, "new selector must survive a JSON roundtrip");
    let settings = Settings { toast_filter: m.filter(), ..Default::default() };
    let dir = std::env::temp_dir().join(format!("pinfilter-legacy-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(".env");
    settings::save(&path, &settings).unwrap();
    let loaded = settings::load(&path).unwrap().unwrap();
    assert_eq!(loaded.toast_filter.selected, true);
    assert_eq!(loaded.toast_filter.selected_name, "Room room", "the picked name survives the settings roundtrip");
    assert!(!loaded.toast_filter.keyword.starts_with("@pin:"), "saved .env must not contain @pin in keyword");
    assert!(!std::fs::read_to_string(&path).unwrap().contains("@pin:"), "saved .env text never contains @pin");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn selecting_a_contact_does_not_touch_the_keyword_field() {
    let m = Manager::new(None);
    let id = m.add(msg("work", "room", "matching text"));
    m.add(msg("work", "other", "matching text"));
    // User typed a manual keyword first.
    let mut filter = ToastFilter {
        enabled: true,
        keyword: "matching".into(),
        ..Default::default()
    };
    m.set_filter(filter.clone());
    assert_eq!(m.snapshot().len(), 2);
    // Now the user picks a contact: keyword must survive, selector arms.
    filter = ToastFilter::for_contact("work", "room", true, "Room room");
    filter.keyword = "matching".into(); // user's own text preserved
    m.set_filter(filter.clone());
    assert_eq!(filter.keyword, "matching", "picking a contact must not touch the user's keyword");
    assert_eq!(filter.selected_name, "Room room", "the contact name is stored in its own field");
    assert_eq!(filter.selected_kind_label(), Some("nhóm"));
    let visible: Vec<_> = m.snapshot().iter().map(|c| c.message.conversation_id.clone()).collect();
    assert_eq!(visible, vec!["room"], "exact selector narrows to the picked conversation");
    assert_eq!(m.filtered_count(), 1);
    _ = id;
}

#[test]
fn clear_selected_restores_substring_mode() {
    let m = Manager::new(None);
    m.add(msg("work", "room", "hello world"));
    m.add(msg("work", "room2", "hello world"));
    let filter = ToastFilter::for_contact("work", "room", true, "Room room");
    m.set_filter(filter.clone());
    assert_eq!(m.snapshot().len(), 1);
    let cleared = filter.clear_selected();
    assert!(!cleared.selected);
    assert!(cleared.conversation.is_empty());
    assert!(cleared.account.is_empty());
    assert!(cleared.selected_name.is_empty(), "clearing the selector must drop the stored name");
    assert_eq!(cleared.selected_kind_label(), None, "clearing the selector must drop the kind label");
    m.set_filter(cleared);
    assert_eq!(m.snapshot().len(), 2, "clearing the selector must restore substring (no-dimension) mode");
}

#[test]
fn chip_shows_picked_name_first_then_id_and_kind() {
    // Picking a named contact: name is primary, ID secondary, kind
    // label present, keyword untouched (empty here, no @pin).
    let named = ToastFilter::for_contact("huunam", "7416825031546633502", true, "Nhóm gia đình");
    assert_eq!(named.keyword, "");
    assert_eq!(named.selected_name, "Nhóm gia đình");
    assert_eq!(named.selected_kind_label(), Some("nhóm"));
    assert_eq!(
        named.selected_chip_label(),
        "Chỉ hội thoại: Nhóm gia đình (nhóm · ID 7416825031546633502 — huunam)"
    );
    // Direct (non-group) pick: "cá nhân" label.
    let direct = ToastFilter::for_contact("huunam", "dm-42", false, "Ánh");
    assert_eq!(direct.selected_kind_label(), Some("cá nhân"));
    assert_eq!(
        direct.selected_chip_label(),
        "Chỉ hội thoại: Ánh (cá nhân · ID dm-42 — huunam)"
    );
    // Name equal to the ID (directory fallback) must not repeat.
    let same = ToastFilter::for_contact("huunam", "7416825031546633502", true, "7416825031546633502");
    assert_eq!(
        same.selected_chip_label(),
        "Chỉ hội thoại: 7416825031546633502 (nhóm · 7416825031546633502 — huunam)"
    );
    // Substring mode has no kind label.
    assert_eq!(ToastFilter::default().selected_kind_label(), None);
}
