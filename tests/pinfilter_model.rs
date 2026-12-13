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
    m.set_filter(ToastFilter { enabled: true, keyword: "HELLO".into(), conversation: "ROOM TARGET".into(), account: "ONE".into() });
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
        enabled: true, keyword: "Việt \" \\ $ #\n".into(), conversation: "room".into(), account: "a".into()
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
