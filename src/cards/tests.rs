//! Ported scenarios from the Go build's Popups/popups_test.go.

fn row_message(id: &str) -> Message {
    let mut msg = test_message("rows");
    msg.message_id = id.into();
    msg.msg_id = id.into();
    msg.cli_msg_id = format!("cli-{id}");
    msg.owner_uid = format!("sender-{id}");
    msg.sender = format!("Sender {id}");
    msg.text = format!("body {id}");
    msg.quote_content = msg.text.clone();
    msg.quote_msg_type = Some(1);
    msg.quote_ts = "1795970058546".into();
    msg
}

#[test]
fn cr_b_cold_first_false_next_updates_history_targets_and_future_unknown() {
    let m = Manager::new(None);
    let first = row_message("cold-first");
    let id = m.add(first.clone());
    m.set_draft(id, "keep exact draft");
    m.set_quote_message(id, &first);
    assert!(m.snapshot()[0].message.can_reply());
    let before = m.snapshot().remove(0);
    let mut next = row_message("warm-false");
    next.interaction = Some(interaction(Some(false)));
    assert_eq!(m.add(next), id);
    let card = m.snapshot().remove(0);
    assert!(!card.messages[0].can_reply(), "cold first must inherit conversation false");
    assert!(!card.quote_message().can_reply());
    assert_eq!(card.draft, before.draft);
    assert_eq!(card.draft_revision, before.draft_revision);
    assert_eq!(card.message_count, 2);
    assert!(m.begin_send(id).is_none());
    m.add(row_message("future-unknown"));
    let card = m.snapshot().remove(0);
    assert!(card.messages.iter().all(|msg| !msg.can_reply()));
    assert!(!card.message.can_reply());
    assert_eq!(card.message_count, 3);
    assert_eq!(card.draft, before.draft);
}

#[test]
fn cr_b_false_isolated_by_account_conversation_and_kind_unknown_fails_open() {
    let m = Manager::new(None);
    for (account, room, group) in [("acct", "a", true), ("acct", "b", true),
        ("other", "a", true), ("acct", "a", false)] {
        m.add(conversation_message(account, room, group, "Sender"));
    }
    assert!(m.snapshot().iter().all(|c| c.message.can_reply()));
    let mut locked = conversation_message("acct", "a", true, "Sender");
    locked.message_id = "false-next".into();
    locked.interaction = Some(interaction(Some(false)));
    m.add(locked);
    let cards = m.snapshot();
    assert!(cards[0].messages.iter().all(|msg| !msg.can_reply()));
    assert!(cards[1..].iter().all(|c| c.messages.iter().all(Message::can_reply)));
}

#[test]
fn cr_b_metadata_replay_keeps_count_draft_and_dismissal_but_seeds_future() {
    let m = Manager::new(None);
    let first = row_message("replayed");
    let id = m.add(first.clone());
    m.set_draft(id, "retained");
    let mut update = first;
    update.advisory_update_only = true;
    update.interaction = Some(interaction(Some(false)));
    m.add(update.clone());
    let card = m.snapshot().remove(0);
    assert_eq!(card.message_count, 1);
    assert_eq!(card.draft, "retained");
    assert!(!card.message.can_reply());
    m.dismiss(id);
    assert_eq!(m.add(update), 0);
    assert!(m.snapshot().is_empty());
    m.add(row_message("new-after-dismiss"));
    assert!(!m.snapshot()[0].message.can_reply(), "dismiss must retain session cache");
    m.clear();
    m.add(row_message("new-session"));
    assert!(m.snapshot()[0].message.can_reply(), "disconnect clear resets cache");
}

#[test]
fn cr_b_missing_row_metadata_refreshes_retained_card_without_arrival_or_resurrection() {
    let m = Manager::new(None);
    let first = row_message("retained");
    let id = m.add(first.clone());
    m.set_draft(id, "retained draft");
    let changes = Arc::new(AtomicU64::new(0));
    let counter = changes.clone();
    m.set_on_change(Arc::new(move || { counter.fetch_add(1, Ordering::SeqCst); }));
    let mut update = row_message("dismissed-row");
    update.advisory_update_only = true;
    update.interaction = Some(interaction(Some(false)));
    assert_eq!(m.add(update), 0);
    let card = m.snapshot().remove(0);
    assert!(!card.message.can_reply());
    assert_eq!(card.message.message_id, first.message_id);
    assert_eq!(card.message_count, 1);
    assert_eq!(card.messages.len(), 1);
    assert_eq!(card.draft, "retained draft");
    assert_eq!(changes.load(Ordering::SeqCst), 1, "metadata must repaint existing toast");
    m.dismiss_all_except_sending(|_| {});
    assert!(m.snapshot().is_empty());
    m.add(row_message("after-bulk-dismiss"));
    assert!(!m.snapshot()[0].message.can_reply());
}

#[test]
fn cr_a_late_advisory_updates_existing_message_without_arrival_or_draft_loss() {
    let m = Manager::new(None);
    let mut msg = row_message("late");
    let id = m.add(msg.clone());
    m.set_draft(id, "keep draft");
    m.set_quote_message(id, &msg);
    assert!(m.snapshot()[0].message.can_reply());
    msg.interaction = Some(interaction(Some(false)));
    assert_eq!(m.add(msg), id);
    let card = m.snapshot().remove(0);
    assert_eq!(card.message_count, 1);
    assert_eq!(card.messages.len(), 1);
    assert_eq!(card.draft, "keep draft");
    assert!(!card.message.can_reply(), "late explicit false must update latest snapshot");
    assert!(!card.messages[0].can_reply(), "late explicit false must update history");
    assert!(!card.quote_message().can_reply(), "pinned composer target must update");
    assert!(m.begin_send(id).is_none());
}

#[test]
fn cr_a_advisory_replay_preserves_identity_and_does_not_resurrect_dismissed_cards() {
    let m = Manager::new(None);
    let first = row_message("first-advisory");
    let id = m.add(first.clone());
    let second = row_message("second-advisory");
    m.add(second.clone());
    let mut update = first.clone();
    update.interaction = Some(interaction(Some(false)));
    update.advisory_update_only = true;
    update.text = "must not overwrite content".into();
    assert_eq!(m.add(update.clone()), id);
    let card = m.snapshot().remove(0);
    assert!(!card.messages[0].can_reply());
    assert_eq!(card.messages[0].text, first.text);
    // CR-B extends the false to other retained rows of this conversation.
    assert!(!card.messages[1].can_reply());
    assert!(!card.message.can_reply());
    assert_eq!(card.message_count, 2);
    // Missing advisory in an ordinary duplicate must not erase known false.
    m.add(first);
    assert!(!m.snapshot()[0].messages[0].can_reply());
    m.dismiss(id);
    assert_eq!(m.add(update.clone()), 0);
    assert!(m.snapshot().is_empty());
    let other_id = m.add(second);
    assert_eq!(m.add(update), 0, "same conversation but missing row stays dismissed");
    assert_eq!(m.snapshot()[0].id, other_id);
    assert_eq!(m.snapshot()[0].message_count, 1);
}

#[test]
fn row_quote_target_survives_arrivals_preserves_draft_and_changes_retry_identity() {
    let m = Manager::new(None);
    let first = row_message("first");
    let second = row_message("second");
    let id = m.add(first.clone());
    m.add(second.clone());
    assert_eq!(m.snapshot()[0].quote_message(), &second);
    m.set_draft(id, "  keep exact\ndraft  ");
    m.set_quote_message(id, &first);
    let before = m.snapshot().remove(0);
    assert!(before.quoted);
    assert_eq!(before.quote_message(), &first);
    let (sent, _, first_key) = m.begin_send(id).unwrap();
    assert_eq!(sent, first);
    m.send_failed(id, &failure("NETWORK", "uncertain"));
    assert!(m.snapshot()[0].is_reply_retry());
    m.add(row_message("third"));
    assert_eq!(m.snapshot()[0].quote_message(), &first);
    assert_eq!(m.begin_send(id).unwrap().2, first_key);
    m.send_failed(id, &failure("NETWORK", "uncertain"));
    m.set_quote_message(id, &second);
    let after = m.snapshot().remove(0);
    assert!(!after.is_reply_retry());
    assert_eq!(after.draft, before.draft);
    assert_eq!(after.draft_revision, before.draft_revision);
    assert_eq!(after.attempted_draft, before.draft);
    let (sent, _, second_key) = m.begin_send(id).unwrap();
    assert_eq!(sent, second);
    assert_ne!(second_key, first_key);
}

#[test]
fn row_quote_callback_receives_selected_message_and_all_quote_fields() {
    let (tx, rx) = std::sync::mpsc::channel();
    let reply: QuoteSendFunc = Arc::new(move |msg, text, _, quoted| {
        tx.send((msg, text, quoted)).unwrap();
        Err(failure("API_ERROR", "119 fixture"))
    });
    let m = Arc::new(Manager::with_actions(Some(reply), None));
    let mut selected = row_message("selected");
    selected.quote_ttl = 120;
    let id = m.add(selected.clone());
    m.add(row_message("latest"));
    m.set_draft(id, "reply");
    m.set_quote_message(id, &selected);
    m.send(id);
    let (sent, text, quoted) = rx.recv_timeout(Duration::from_secs(2)).unwrap();
    assert!(quoted);
    assert_eq!(text, "reply");
    assert_eq!(sent, selected);
    assert_eq!(sent.quote().unwrap(), selected.quote().unwrap());
    wait_until(
        || m.snapshot()[0].status == Status::Failed,
        "row quote failure",
    );
    assert_eq!(m.snapshot()[0].quote_message(), &selected);
    assert_eq!(m.snapshot()[0].draft, "reply");
}

#[test]
fn row_quote_permissions_use_target_and_reject_foreign_or_modified_messages() {
    let m = Manager::new(None);
    let allowed = row_message("allowed");
    let mut locked = row_message("locked");
    locked.interaction = Some(interaction(Some(false)));
    let id = m.add(allowed.clone());
    m.add(locked.clone());
    m.set_draft(id, "retained");
    m.set_quote_message(id, &locked);
    assert!(!m.snapshot()[0].quoted);
    assert!(m.begin_send(id).is_none());
    let mut forged = locked.clone();
    forged.interaction = None;
    m.set_quote_message(id, &forged);
    assert!(!m.snapshot()[0].quoted);
    m.set_quote_message(id, &row_message("foreign"));
    assert!(!m.snapshot()[0].quoted);
    m.set_quote_message(id, &allowed);
    m.set_quote_message(id, &locked);
    // CR-B: an old unknown row cannot bypass the conversation's explicit false.
    assert!(!m.snapshot()[0].quoted);
    assert!(!m.snapshot()[0].quote_message().can_reply());
    assert!(m.begin_send(id).is_none());
    assert_eq!(m.snapshot()[0].draft, "retained");
}

#[test]
fn row_reactions_keep_target_keys_and_inflight_state_separate() {
    let (started_tx, started_rx) = std::sync::mpsc::channel();
    let (finish_tx, finish_rx) = std::sync::mpsc::channel();
    let gate = Mutex::new(finish_rx);
    let react: ReactFunc = Arc::new(move |msg, icon, idem| {
        started_tx.send((msg, icon, idem)).unwrap();
        gate.lock().unwrap().recv().unwrap();
        Err(failure("NETWORK", "uncertain"))
    });
    let m = Arc::new(Manager::with_actions(None, Some(react)));
    let first = row_message("first");
    let second = row_message("second");
    let id = m.add(first.clone());
    m.add(second.clone());
    m.set_draft(id, "draft");
    let mut keys = Vec::new();
    for target in [&first, &second, &first] {
        m.react_message(id, target, "heart");
        let (sent, icon, key) = started_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(&sent, target);
        assert_eq!(icon, "heart");
        keys.push(key);
        let c = m.snapshot().remove(0);
        assert_eq!(c.react_message.as_ref(), Some(target));
        assert_eq!(c.reaction_for(target).unwrap().status, Status::Sending);
        assert!(m.begin_send(id).is_none());
        m.react_message(id, &second, "like");
        m.set_quote_message(id, &second);
        assert!(!m.snapshot()[0].quoted);
        assert!(started_rx.try_recv().is_err());
        m.add(row_message("arrival"));
        assert_eq!(m.snapshot()[0].react_message.as_ref(), Some(target));
        finish_tx.send(()).unwrap();
        wait_until(
            || m.snapshot()[0].react_status == Status::Failed,
            "row reaction failure",
        );
        assert_eq!(
            m.snapshot()[0].reaction_for(target).unwrap().err,
            "uncertain"
        );
    }
    assert_ne!(keys[0], keys[1]);
    assert_eq!(keys[0], keys[2]);
    let c = m.snapshot().remove(0);
    assert_eq!(c.reaction_for(&first).unwrap().status, Status::Failed);
    assert_eq!(c.reaction_for(&second).unwrap().status, Status::Failed);
    assert_eq!(c.draft, "draft");
}

fn conversation_message(account: &str, conversation: &str, group: bool, sender: &str) -> Message {
    Message::display_only(
        account,
        conversation,
        "Same label",
        sender,
        "latest",
        "new",
        group,
        1,
    )
}

#[test]
fn conversation_updates_keep_id_draft_and_send_state_without_overflow() {
    let m = Manager::new(None);
    let id = m.add(test_message("a"));
    m.set_draft(id, "nháp");
    let (_, _, idem) = m.begin_send(id).unwrap();
    m.send_failed(id, &failure("TEST", "retry"));
    for i in 0..MAX_CARDS - 1 {
        m.add(test_message(&i.to_string()));
    }
    let mut latest = test_message("a");
    latest.text = "newest body".to_string();
    latest.message_id = "new-id".to_string();
    assert_eq!(m.add(latest.clone()), id);
    let cards = m.snapshot();
    assert_eq!(cards.len(), MAX_CARDS);
    assert_eq!(m.overflow(), 0);
    assert_eq!(cards[0].id, id);
    assert_eq!(cards[0].message, latest);
    assert_eq!(cards[0].messages.as_slice(), [test_message("a"), latest]);
    assert_eq!(cards[0].message_count, 2);
    assert_eq!(cards[0].draft, "nháp");
    assert_eq!(cards[0].status, Status::Failed);
    assert_eq!(cards[0].idem, idem);
    assert_eq!(cards[0].err, "retry");
    m.dismiss(id);
    assert_ne!(m.add(test_message("a")), id);
}

#[test]
fn groups_coalesce_different_senders_but_accounts_conversations_and_types_are_isolated() {
    let m = Manager::new(None);
    let group = m.add(conversation_message("a", "room", true, "Alice"));
    let mut next = conversation_message("a", "room", true, "Bob");
    next.message_id = "bob-message".into();
    assert_eq!(m.add(next), group);
    assert_ne!(
        m.add(conversation_message("a", "room", false, "Alice")),
        group
    );
    assert_ne!(
        m.add(conversation_message("b", "room", true, "Alice")),
        group
    );
    assert_ne!(
        m.add(conversation_message("a", "other", true, "Alice")),
        group
    );
    assert_eq!(m.snapshot().len(), 4);
    assert_eq!(m.snapshot()[0].message.sender, "Bob");
    assert_eq!(
        m.snapshot()[0]
            .messages
            .iter()
            .map(|msg| msg.sender.as_str())
            .collect::<Vec<_>>(),
        vec!["Alice", "Bob"]
    );
    for card in m.snapshot().iter().skip(1) {
        assert_eq!(
            card.messages.len(),
            1,
            "isolated card cannot inherit group history"
        );
    }
}

#[test]
fn cards_from_different_session_provenance_never_coalesce() {
    let m = Manager::new(None);
    let incoming = |namespace: &str| {
        Message::incoming(
            "acct".into(),
            "room".into(),
            "Group".into(),
            true,
            "Alice".into(),
            "body".into(),
            "id".into(),
            0,
            "group".into(),
            "acct".into(),
            "room".into(),
            namespace.into(),
        )
    };
    let id = m.add(incoming("session-a"));
    assert_eq!(m.add(incoming("session-a")), id);
    assert_ne!(m.add(incoming("session-b")), id);
    assert_ne!(
        m.add(conversation_message("acct", "room", true, "Alice")),
        id
    );
}

#[test]
fn missing_identity_and_demo_cards_are_not_coalesced() {
    let m = Manager::new(None);
    assert_ne!(m.show_demo(), m.show_demo());
    for (account, conversation) in [("", "room"), ("a", "")] {
        assert_ne!(
            m.add(conversation_message(account, conversation, false, "Alice")),
            m.add(conversation_message(account, conversation, false, "Alice"))
        );
    }
}

#[test]
fn send_completion_keeps_new_arrival_and_edited_draft_then_uses_fresh_idem() {
    let m = Manager::new(None);
    let id = m.add(test_message("a"));
    m.set_draft(id, "first reply");
    let (_, _, old_idem) = m.begin_send(id).unwrap();
    let mut next = test_message("a");
    next.message_id = "next".into();
    assert_eq!(m.add(next), id);
    assert_eq!(m.snapshot()[0].status, Status::Sending);
    assert!(m.begin_send(id).is_none());
    m.set_draft(id, "next draft");
    m.send_succeeded(id);
    assert_eq!(m.snapshot()[0].status, Status::Idle);
    assert_eq!(m.snapshot()[0].draft, "next draft");
    assert_eq!(m.snapshot()[0].message_count, 2);
    let (_, _, new_idem) = m.begin_send(id).unwrap();
    assert_ne!(old_idem, new_idem);
    m.set_draft(id, "edited while sending");
    m.send_succeeded(id);
    assert_eq!(m.snapshot()[0].draft, "edited while sending");
}

#[test]
fn asynchronous_send_cannot_remove_a_message_arriving_in_flight() {
    let (started_tx, started_rx) = std::sync::mpsc::channel();
    let (finish_tx, finish_rx) = std::sync::mpsc::channel();
    let finish_rx = Mutex::new(finish_rx);
    let send: SendFunc = Arc::new(move |msg, _, _| {
        started_tx.send(msg).unwrap();
        finish_rx.lock().unwrap().recv().unwrap();
        Ok(())
    });
    let m = Arc::new(Manager::new(Some(send)));
    let id = m.add(test_message("a"));
    m.set_draft(id, "reply");
    m.send(id);
    let original = started_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    assert_eq!(original.message_id, "a");
    let mut latest = test_message("a");
    latest.message_id = "later".to_string();
    assert_eq!(m.add(latest), id);
    finish_tx.send(()).unwrap();
    wait_until(
        || {
            m.snapshot()
                .first()
                .is_some_and(|c| c.status == Status::Idle)
        },
        "new card retained",
    );
    let retained = m.snapshot();
    assert_eq!(retained[0].message.message_id, "later");
    assert_eq!(
        retained[0]
            .messages
            .iter()
            .map(|msg| msg.message_id.as_str())
            .collect::<Vec<_>>(),
        vec!["a", "later"]
    );
    assert_eq!(retained[0].draft, "reply");
}

#[test]
fn replayed_message_ids_do_not_append_or_replace_newer_history_and_send_state() {
    let m = Manager::new(None);
    let changes = Arc::new(AtomicUsize::new(0));
    let changed = changes.clone();
    m.set_on_change(Arc::new(move || {
        changed.fetch_add(1, Ordering::SeqCst);
    }));
    let first = test_message("room");
    let id = m.add(first.clone());
    let mut latest = first.clone();
    latest.message_id = "newer".into();
    latest.text = "@Hữu Nam\nKế toán đã ra hóa đơn 8 kiện\nNhờ kho chỉnh lại còn 7 kiện".into();
    m.add(latest.clone());
    m.set_draft(id, "keep draft");
    let (_, _, idem) = m.begin_send(id).unwrap();
    let before = m.snapshot().remove(0);
    let changed_before = changes.load(Ordering::SeqCst);
    for replay in [latest.clone(), first.clone(), latest.clone()] {
        assert_eq!(m.add(replay), id);
        let card = m.snapshot().remove(0);
        assert_eq!(
            card.message_count, 2,
            "replay must not become another entry"
        );
        assert_eq!(card.messages.as_slice(), [first.clone(), latest.clone()]);
        assert!(Arc::ptr_eq(&card.messages, &before.messages));
        assert_eq!(
            card.message, latest,
            "old replay must not change reply provenance"
        );
        assert_eq!(card.status, Status::Sending);
        assert_eq!(card.draft, "keep draft");
        assert_eq!(card.idem, idem);
        assert_eq!(m.overflow(), 0);
    }
    assert_eq!(changes.load(Ordering::SeqCst), changed_before);
    m.send_succeeded(id);
    assert!(
        m.snapshot().is_empty(),
        "replays cannot keep an answered card alive"
    );
}

#[test]
fn cr_c_repeated_advisory_preserves_history_identity_and_change_count() {
    let m = Manager::new(None);
    let changes = Arc::new(AtomicUsize::new(0));
    let changed = changes.clone();
    m.set_on_change(Arc::new(move || { changed.fetch_add(1, Ordering::SeqCst); }));
    let first = test_message("room");
    let id = m.add(first.clone());
    let before = m.snapshot().remove(0);
    let changed_before = changes.load(Ordering::SeqCst);
    let mut update = first.clone();
    update.interaction = Some(interaction(Some(false)));
    assert_eq!(m.add(update.clone()), id);
    let locked = m.snapshot().remove(0);
    assert!(!Arc::ptr_eq(&locked.messages, &before.messages));
    assert!(!locked.messages[0].can_reply());
    assert_eq!(changes.load(Ordering::SeqCst), changed_before + 1);
    let changed_locked = changes.load(Ordering::SeqCst);
    for replay in [update, first] {
        assert_eq!(m.add(replay), id);
        let after = m.snapshot().remove(0);
        assert!(Arc::ptr_eq(&after.messages, &locked.messages));
        assert_eq!(after.message_count, 1);
        assert_eq!(after.message, locked.message);
        assert_eq!(changes.load(Ordering::SeqCst), changed_locked);
    }
}

#[test]
fn concurrent_replays_append_one_message_but_distinct_or_missing_ids_are_kept() {
    let m = Arc::new(Manager::new(None));
    let msg = test_message("room");
    let workers: Vec<_> = (0..8)
        .map(|_| {
            let m = m.clone();
            let msg = msg.clone();
            std::thread::spawn(move || m.add(msg))
        })
        .collect();
    let ids: Vec<_> = workers.into_iter().map(|w| w.join().unwrap()).collect();
    assert!(ids.iter().all(|id| *id == ids[0]));
    assert_eq!(m.snapshot()[0].message_count, 1);
    let mut next = msg.clone();
    next.message_id = "next".into();
    assert_eq!(m.add(next), ids[0]);
    let mut unidentified = msg;
    unidentified.message_id.clear();
    for _ in 0..2 {
        assert_eq!(m.add(unidentified.clone()), ids[0]);
    }
    let cards = m.snapshot();
    assert_eq!(cards[0].message_count, 4);
    assert_eq!(cards[0].messages.len(), 4);
    assert!(cards[0]
        .messages
        .iter()
        .all(|msg| msg.text == unidentified.text));
}

#[test]
fn active_history_keeps_every_arrival_in_receive_order_without_a_message_cap() {
    let m = Manager::new(None);
    let mut expected = Vec::new();
    let mut id = 0;
    for index in 0..512 {
        let mut msg = test_message("room");
        msg.message_id = index.to_string();
        msg.text = format!("tin {index}\nfull body");
        msg.timestamp = 512 - index; // arrival order, not server timestamp order
        expected.push(msg.clone());
        let added = m.add(msg);
        if index == 0 {
            id = added;
        }
        assert_eq!(added, id);
    }
    let mut snapshot = m.snapshot();
    assert_eq!(snapshot.len(), 1);
    assert_eq!(snapshot[0].messages.as_slice(), expected.as_slice());
    assert!(
        Arc::ptr_eq(&snapshot[0].messages, &m.snapshot()[0].messages),
        "frame snapshots must share retained history, not deep-clone it"
    );
    assert_eq!(snapshot[0].message, *expected.last().unwrap());
    assert_eq!(snapshot[0].message_count, 512);
    assert_eq!(m.overflow(), 0);
    Arc::make_mut(&mut snapshot[0].messages).clear();
    assert_eq!(
        m.snapshot()[0].messages.len(),
        512,
        "snapshots cannot mutate owned history"
    );
    m.dismiss(id);
    let fresh = m.add(test_message("room"));
    assert_ne!(fresh, id);
    assert_eq!(m.snapshot()[0].messages.as_slice(), [test_message("room")]);
}

#[test]
fn history_isolates_each_private_reply_route_component() {
    let m = Manager::new(None);
    let incoming = |route: &str, account: &str, conversation: &str| {
        Message::incoming(
            "acct".into(),
            "room".into(),
            "Group".into(),
            true,
            "Alice".into(),
            "body".into(),
            "id".into(),
            0,
            route.into(),
            account.into(),
            conversation.into(),
            "session".into(),
        )
    };
    let first = incoming("group", "acct", "room");
    let id = m.add(first.clone());
    for msg in [
        incoming("user", "acct", "room"),
        incoming("group", "other", "room"),
        incoming("group", "acct", "other"),
    ] {
        assert_ne!(m.add(msg), id);
    }
    let mut next = first;
    next.message_id = "next".into();
    assert_eq!(m.add(next), id);
    let cards = m.snapshot();
    assert_eq!(cards[0].messages.len(), 2);
    assert!(cards[1..].iter().all(|c| c.messages.len() == 1));
}

#[test]
fn send_failure_and_retry_keep_history_and_use_latest_provenance() {
    let m = Manager::new(None);
    let first = test_message("a");
    let id = m.add(first.clone());
    m.set_draft(id, "reply");
    let (sent, _, idem) = m.begin_send(id).unwrap();
    let mut second = first.clone();
    second.text = "tin 2".into();
    second.message_id = "2".into();
    m.add(second.clone());
    assert_eq!(sent, first);
    m.send_failed(id, &failure("NETWORK", "retry"));
    assert_eq!(
        m.snapshot()[0].messages.as_slice(),
        [first.clone(), second.clone()]
    );
    let (retry, _, retry_idem) = m.begin_send(id).unwrap();
    assert_eq!(retry, second);
    assert_eq!(retry_idem, idem);
    m.send_succeeded(id);
    assert!(m.snapshot().is_empty());
}

use super::*;
use crate::engine::failure;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

fn interaction(can_reply: Option<bool>) -> crate::engine::Interaction {
    crate::engine::Interaction {
        can_reply,
        reason: "unknown-advisory-reason".into(),
        basis: "future-basis".into(),
    }
}

#[test]
fn forbidden_card_rejects_send_without_losing_state_or_caching_group_policy() {
    let calls = Arc::new(AtomicUsize::new(0));
    let count = calls.clone();
    let reply: QuoteSendFunc = Arc::new(move |_, _, _, _| {
        count.fetch_add(1, Ordering::SeqCst);
        Ok(())
    });
    let react: ReactFunc = Arc::new(|_, _, _| Ok(()));
    let m = Arc::new(Manager::with_actions(Some(reply), Some(react)));
    let mut msg = test_message("locked");
    msg.interaction = Some(interaction(Some(false)));
    let id = m.add(msg);
    m.set_draft(id, "  retained\nnháp  ");
    // Simulate a stale callback/previous attempt while permission is false.
    {
        let mut g = m.inner.lock().unwrap();
        let card = &mut g.cards[0];
        card.idem = "existing-key".into();
        card.quoted = true;
        card.err = "original server error".into();
    }
    m.send(id);
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    let c = &m.snapshot()[0];
    assert_eq!(c.status, Status::Failed);
    assert_eq!(c.draft, "  retained\nnháp  ");
    assert_eq!(c.idem, "existing-key");
    assert_eq!(c.err, "original server error");
    assert!(c.quoted);
    m.set_quote(id, false);
    m.set_quote(id, true);
    assert!(!m.snapshot()[0].quoted);
    // Locked group (can_reply=false) hides react/reply; the react-b manager
    // guard drops the call before any reaction state or callback is created.
    m.react(id, "heart");
    assert!(
        m.snapshot()[0].reactions.is_empty(),
        "locked card must not start a reaction"
    );
    assert_ne!(m.snapshot()[0].react_status, Status::Sending);
    // Same conversation, absent advisory: no cached ban.
    let allowed = m.add(test_message("allowed"));
    m.set_draft(allowed, "reply");
    m.send(allowed);
    wait_until(
        || m.snapshot()[1].status == Status::Succeeded,
        "allowed reply",
    );
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[test]
fn reply_defaults_open_unless_explicit_false() {
    for advisory in [
        None,
        Some(interaction(None)),
        Some(interaction(Some(true))),
        Some(interaction(Some(false))),
    ] {
        let m = Manager::new(None);
        let mut msg = test_message("matrix");
        let allowed = advisory
            .as_ref()
            .map_or(true, |i| i.can_reply != Some(false));
        msg.interaction = advisory;
        let id = m.add(msg);
        m.set_draft(id, "draft");
        assert_eq!(m.begin_send(id).is_some(), allowed);
        assert_eq!(m.snapshot()[0].draft, "draft");
    }
}

#[test]
fn popup_119_callback_retains_exact_draft_quote_error_and_manual_retry_key() {
    // Synthetic server message, not a claim about production Zalo wording.
    const ERROR: &str = "API_ERROR: 119 Không gửi được tin.\nGiữ nguyên dòng tiếng Việt  ";
    let attempts = Arc::new(Mutex::new(Vec::new()));
    let captured = attempts.clone();
    let reply: QuoteSendFunc = Arc::new(move |_, text, idem, quoted| {
        captured.lock().unwrap().push((text, idem, quoted));
        Err(failure("API_ERROR", ERROR))
    });
    let m = Arc::new(Manager::with_actions(Some(reply), None));
    let mut msg = test_message("original");
    msg.cli_msg_id = "cli-original".into();
    msg.owner_uid = "sender".into();
    msg.quote_msg_type = Some(1);
    msg.quote_ts = "1795970058546".into();
    let id = m.add(msg);
    let draft = "  nháp nguyên văn\n  dòng hai  ";
    m.set_draft(id, draft);
    m.set_quote(id, true);
    m.send(id);
    wait_until(|| m.snapshot()[0].status == Status::Failed, "119 failure");
    let first = m.snapshot()[0].clone();
    assert_eq!(first.draft, draft);
    assert_eq!(first.err, ERROR);
    assert!(first.is_reply_retry());
    assert!(first.quoted);
    assert!(
        first.message.can_reply(),
        "119 cannot become a policy cache"
    );
    assert_eq!(attempts.lock().unwrap().len(), 1);
    m.send(id); // Explicit user retry only.
    wait_until(|| m.snapshot()[0].status == Status::Failed, "119 retry");
    assert_eq!(m.snapshot()[0].draft, draft);
    assert_eq!(m.snapshot()[0].idem, first.idem);
    let attempts = attempts.lock().unwrap();
    assert_eq!(attempts.len(), 2);
    assert_eq!(attempts[0], attempts[1]);
    assert!(attempts[1].2);
    drop(attempts);
    m.set_draft(id, "edited payload");
    assert!(!m.snapshot()[0].is_reply_retry());
    m.set_draft(id, draft);
    m.set_quote(id, false);
    assert!(!m.snapshot()[0].is_reply_retry());
}

fn test_message(id: &str) -> Message {
    Message::display_only(
        "acct",
        &format!("conv-{id}"),
        "Conv",
        "Sender",
        &format!("hello {}", id),
        id,
        false,
        0,
    )
}

fn wait_until<F: Fn() -> bool>(f: F, what: &str) {
    for _ in 0..200 {
        if f() {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("timed out waiting for {}", what);
}

#[test]
fn add_snapshot_order_and_ids() {
    let m = Manager::new(None);
    let id1 = m.add(test_message("1"));
    let id2 = m.add(test_message("2"));
    assert!(id1 != 0 && id2 != 0 && id1 != id2, "ids: {} {}", id1, id2);
    let cards = m.snapshot();
    assert_eq!(cards.len(), 2);
    assert_eq!(cards[0].message.message_id, "1");
    assert_eq!(cards[1].message.message_id, "2");
    assert_eq!(cards[0].status, Status::Idle);
    assert_eq!(cards[0].draft, "");
}

#[test]
fn cap_drops_oldest_and_counts_overflow() {
    let m = Manager::new(None);
    for i in 0..MAX_CARDS + 3 {
        let id = ((b'a' + i as u8) as char).to_string();
        m.add(test_message(&id));
    }
    let cards = m.snapshot();
    assert_eq!(cards.len(), MAX_CARDS);
    assert_eq!(m.overflow(), 3);
    // The three oldest (a, b, c) are gone; the newest is last.
    assert_eq!(cards[0].message.message_id, "d");
    assert_eq!(cards[MAX_CARDS - 1].message.message_id, "h");
}

#[test]
fn dismiss_removes_only_that_card() {
    let m = Manager::new(None);
    let a = m.add(test_message("a"));
    let b = m.add(test_message("b"));
    m.dismiss(a);
    let cards = m.snapshot();
    assert_eq!(cards.len(), 1);
    assert_eq!(cards[0].id, b);
    m.dismiss(9999); // unknown id: no-op, no panic
    assert_eq!(m.snapshot().len(), 1);
}

#[test]
fn draft_survives_unrelated_ops() {
    let m = Manager::new(None);
    let a = m.add(test_message("a"));
    m.set_draft(a, "nháp quan trọng");
    m.add(test_message("b"));
    let b_id = m.snapshot()[1].id;
    m.dismiss(b_id);
    let cards = m.snapshot();
    assert_eq!(cards.len(), 1);
    assert_eq!(cards[0].draft, "nháp quan trọng");
}

#[test]
fn begin_send_idem_discipline() {
    let m = Manager::new(None);
    let id = m.add(test_message("x"));
    m.set_draft(id, "  trả lời một  ");
    let (msg, text, idem1) = m.begin_send(id).expect("begin");
    assert_eq!(text, "trả lời một");
    assert!(!idem1.is_empty());
    assert_eq!(msg.message_id, "x");
    assert_eq!(m.snapshot()[0].status, Status::Sending);
    // A second begin_send while sending is refused.
    assert!(m.begin_send(id).is_none());
    // Failure keeps draft + idem; retrying the same text reuses it.
    m.send_failed(id, &failure("TEST", "boom"));
    let card = &m.snapshot()[0];
    assert_eq!(card.status, Status::Failed);
    assert_eq!(card.draft, "  trả lời một  ");
    assert_eq!(card.idem, idem1);
    assert_eq!(card.err, "boom");
    let (_, _, idem2) = m.begin_send(id).expect("retry begin");
    assert_eq!(idem2, idem1, "retry must reuse the idem");
    m.send_failed(id, &failure("TEST", "boom2"));
    // Editing the text mints a new idem.
    m.set_draft(id, "trả lời hai");
    let (_, _, idem3) = m.begin_send(id).expect("edited begin");
    assert!(
        !idem3.is_empty() && idem3 != idem1,
        "edited text needs a fresh idem"
    );
}

#[test]
fn begin_send_empty_draft() {
    let m = Manager::new(None);
    let id = m.add(test_message("x"));
    assert!(m.begin_send(id).is_none());
    assert!(
        !m.snapshot()[0].err.is_empty(),
        "empty draft left no explanation"
    );
}

#[test]
fn send_succeeded_removes_card() {
    let m = Manager::new(None);
    let id = m.add(test_message("x"));
    m.set_draft(id, "ok");
    assert!(m.begin_send(id).is_some());
    m.send_succeeded(id);
    assert_eq!(m.snapshot().len(), 0);
    // Late completion for a dropped card is a no-op.
    m.send_succeeded(id);
    m.send_failed(id, &failure("TEST", "late"));
}

#[test]
fn send_delivers_through_callback() {
    let calls = Arc::new(AtomicUsize::new(0));
    let c = calls.clone();
    let send: SendFunc = Arc::new(move |msg: Message, text: String, idem: String| {
        c.fetch_add(1, Ordering::SeqCst);
        assert_eq!(text, "nội dung");
        assert!(!idem.is_empty());
        assert_eq!(msg.message_id, "x");
        Ok(())
    });
    let m = Arc::new(Manager::new(Some(send)));
    let id = m.add(test_message("x"));
    m.set_draft(id, "nội dung");
    m.send(id);
    wait_until(|| m.snapshot().is_empty(), "card removal after send");
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[test]
fn send_failure_keeps_card_and_draft() {
    let send: SendFunc = Arc::new(|_msg: Message, _text: String, _idem: String| {
        Err(failure("NETWORK", "node unreachable"))
    });
    let m = Arc::new(Manager::new(Some(send)));
    let id = m.add(test_message("x"));
    m.set_draft(id, "giữ lại");
    m.send(id);
    wait_until(
        || {
            let cards = m.snapshot();
            cards.len() == 1 && cards[0].status == Status::Failed
        },
        "failed state",
    );
    let cards = m.snapshot();
    assert_eq!(cards[0].draft, "giữ lại");
    assert!(
        cards[0].err.contains("node unreachable"),
        "err: {}",
        cards[0].err
    );
}

#[test]
fn demo_send_never_touches_network() {
    let calls = Arc::new(AtomicUsize::new(0));
    let c = calls.clone();
    let send: SendFunc = Arc::new(move |_msg: Message, _text: String, _idem: String| {
        c.fetch_add(1, Ordering::SeqCst);
        Ok(())
    });
    let m = Arc::new(Manager::new(Some(send)));
    let id = m.show_demo();
    let cards = m.snapshot();
    assert_eq!(cards.len(), 1);
    assert!(cards[0].demo);
    m.set_draft(id, "thử");
    m.send(id);
    assert_eq!(
        calls.load(Ordering::SeqCst),
        0,
        "demo send reached the network"
    );
    assert_eq!(
        m.snapshot().len(),
        0,
        "demo card not removed after local send"
    );
}

#[test]
fn dismiss_all_except_sending_keeps_shared_and_sending_only_images() {
    let m = Manager::new(None);
    let shared = "https://example.org/shared";
    let private = "https://example.org/sending";
    let dismissed = "https://example.org/dismissed";
    let image = |mut msg: Message, href: &str, thumb: &str| {
        msg.media = Some(crate::engine::Media {
            href: href.into(),
            thumb: thumb.into(),
            width: 0,
            height: 0,
        });
        msg
    };
    // The older Sending row owns the shared URL via the href fallback.
    let id = m.add(image(row_message("older"), shared, ""));
    assert_eq!(m.add(image(row_message("newer"), private, "")), id);
    m.set_draft(id, "reply");
    m.begin_send(id).unwrap();
    m.add(image(test_message("other"), "https://example.org/full", shared));
    m.add(image(test_message("gone"), dismissed, ""));

    let mut cancelled = None;
    m.dismiss_all_except_sending(|urls| {
        assert!(matches!(m.inner.try_lock(), Err(std::sync::TryLockError::WouldBlock)));
        cancelled = Some(urls.clone());
    });
    assert_eq!(cancelled, Some(HashSet::from([dismissed.to_owned()])));
    let cards = m.snapshot();
    assert_eq!(cards.len(), 1);
    assert_eq!(cards[0].status, Status::Sending);
    let retained: Vec<_> = cards[0].messages.iter()
        .map(|msg| msg.media.as_ref().unwrap().thumbnail_url())
        .collect();
    assert_eq!(retained, [shared, private]);
}

#[test]
fn dismiss_all_except_sending_preserves_draft_quote_and_resets_overflow() {
    let m = Manager::new(None);
    for key in ["idle-a", "idle-b", "idle-c", "idle-d"] {
        m.add(test_message(key));
    }

    let sending_message = row_message("sending");
    let sending_id = m.add(sending_message.clone());
    let quote_target = row_message("quote-target");
    assert_eq!(m.add(quote_target.clone()), sending_id);
    let draft = "  giữ bản nháp\nnguyên văn  ";
    m.set_draft(sending_id, draft);
    m.set_quote_message(sending_id, &quote_target);
    assert_eq!(
        m.begin_send(sending_id).unwrap().1,
        "giữ bản nháp\nnguyên văn"
    );

    // Overflow is still reset as it was for the old bulk clear.
    m.add(test_message("overflow"));
    assert_eq!(m.overflow(), 1);
    m.dismiss_all_except_sending(|_| {});

    let cards = m.snapshot();
    assert_eq!(cards.len(), 1);
    assert_eq!(cards[0].id, sending_id);
    assert_eq!(cards[0].status, Status::Sending);
    assert_eq!(cards[0].draft, draft);
    assert!(cards[0].quoted);
    assert_eq!(cards[0].quote_message(), &quote_target);
    assert_eq!(m.overflow(), 0);
}

#[test]
fn dismiss_all_except_sending_without_sending_clears_every_card() {
    let m = Manager::new(None);
    for index in 0..=MAX_CARDS {
        m.add(test_message(&index.to_string()));
    }
    assert_eq!(m.overflow(), 1);
    m.dismiss_all_except_sending(|_| {});
    assert!(m.snapshot().is_empty());
    assert_eq!(m.overflow(), 0);
}

#[test]
fn clear_and_close() {
    let m = Manager::new(None);
    m.add(test_message("a"));
    m.add(test_message("b"));
    m.clear();
    assert_eq!(m.snapshot().len(), 0);
    assert_eq!(m.overflow(), 0);
    m.add(test_message("c"));
    m.close();
    assert_eq!(m.snapshot().len(), 0);
    assert_eq!(m.add(test_message("d")), 0, "add after close succeeded");
}

#[test]
fn quoted_missing_ids_fail_before_callback_and_preserve_draft() {
    let called = Arc::new(AtomicUsize::new(0));
    let count = called.clone();
    let reply: QuoteSendFunc = Arc::new(move |_, _, _, _| {
        count.fetch_add(1, Ordering::SeqCst);
        Ok(())
    });
    let m = Arc::new(Manager::with_actions(Some(reply), None));
    let id = m.add(test_message("x"));
    m.set_draft(id, "retained");
    m.set_quote(id, true);
    m.send(id);
    assert_eq!(called.load(Ordering::SeqCst), 0);
    let c = &m.snapshot()[0];
    assert_eq!(c.status, Status::Failed);
    assert_eq!(c.draft, "retained");
    assert!(c.quoted);
    assert!(!c.err.is_empty());
}

#[test]
fn quote_payload_change_gets_new_idem() {
    let m = Manager::new(None);
    let id = m.show_demo();
    m.set_draft(id, "reply");
    let first = m.begin_send(id).unwrap().2;
    m.send_failed(id, &failure("TEST", "uncertain"));
    m.set_quote(id, true);
    let second = m.begin_send(id).unwrap().2;
    assert_ne!(first, second);
    m.send_failed(id, &failure("TEST", "uncertain"));
    assert_eq!(m.begin_send(id).unwrap().2, second);
}

#[test]
fn quoted_known_non_delivery_keeps_popup_draft_quote_and_failed_state() {
    let calls = Arc::new(AtomicUsize::new(0));
    let captured = calls.clone();
    let callback: QuoteSendFunc = Arc::new(move |_, _, _, quoted| {
        assert!(quoted);
        captured.fetch_add(1, Ordering::SeqCst);
        crate::engine::send_completion(&serde_json::json!({"response":{"msgId":"0"}}))
    });
    let m = Arc::new(Manager::with_actions(Some(callback), None));
    let mut msg = test_message("original");
    msg.cli_msg_id = "client-original".into();
    msg.owner_uid = "sender".into();
    msg.quote_msg_type = Some(1);
    msg.quote_ts = "1795970058546".into();
    let id = m.add(msg);
    m.set_draft(id, "  keep quoted draft  ");
    m.set_quote(id, true);
    assert!(m.snapshot()[0].quoted);
    m.send(id);
    wait_until(
        || m.snapshot()[0].status == Status::Failed,
        "known non-delivery",
    );
    let card = &m.snapshot()[0];
    assert_eq!(card.draft, "  keep quoted draft  ");
    assert!(card.quoted);
    assert!(!card.idem.is_empty());
    assert!(card.err.contains("msgId \"0\""));
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[test]
fn act_reply_success_keeps_visible_state_and_newer_draft() {
    let (tx, rx) = std::sync::mpsc::channel();
    let gate = Arc::new(Mutex::new(rx));
    let callback: QuoteSendFunc = Arc::new(move |_, _, _, quoted| {
        assert!(!quoted);
        gate.lock().unwrap().recv().unwrap();
        Ok(())
    });
    let m = Arc::new(Manager::with_actions(Some(callback), None));
    let id = m.add(test_message("1"));
    m.set_draft(id, "first");
    m.send(id);
    assert_eq!(m.snapshot()[0].status, Status::Sending);
    m.set_draft(id, "newer");
    tx.send(()).unwrap();
    wait_until(
        || m.snapshot()[0].status == Status::Succeeded,
        "reply accepted",
    );
    assert_eq!(m.snapshot()[0].draft, "newer");
    assert!(m.snapshot()[0].idem.is_empty());
}

#[test]
fn reactions_retry_same_key_change_payload_and_serialize_with_reply() {
    let keys = Arc::new(Mutex::new(Vec::new()));
    let captured = keys.clone();
    let (tx, rx) = std::sync::mpsc::channel();
    let gate = Arc::new(Mutex::new(rx));
    let react: ReactFunc = Arc::new(move |_, icon, idem| {
        captured.lock().unwrap().push((icon, idem));
        gate.lock().unwrap().recv().unwrap();
        Err(failure("NETWORK", "uncertain"))
    });
    let m = Arc::new(Manager::with_actions(None, Some(react)));
    let id = m.add(test_message("1"));
    m.set_draft(id, "reply draft");
    m.react(id, "heart");
    wait_until(|| keys.lock().unwrap().len() == 1, "first reaction");
    let first = m.snapshot()[0].react_idem.clone();
    m.react(id, "like");
    assert!(m.begin_send(id).is_none());
    tx.send(()).unwrap();
    wait_until(
        || m.snapshot()[0].react_status == Status::Failed,
        "reaction failure",
    );
    assert_eq!(m.snapshot()[0].draft, "reply draft");
    assert_eq!(m.snapshot()[0].react_err, "uncertain");
    m.react(id, "heart");
    wait_until(|| keys.lock().unwrap().len() == 2, "reaction retry");
    assert_eq!(m.snapshot()[0].react_idem, first);
    tx.send(()).unwrap();
    wait_until(
        || m.snapshot()[0].react_status == Status::Failed,
        "retry failure",
    );
    m.react(id, "like");
    wait_until(|| keys.lock().unwrap().len() == 3, "edited reaction");
    assert_ne!(m.snapshot()[0].react_idem, first);
    tx.send(()).unwrap();
    wait_until(
        || m.snapshot()[0].react_status == Status::Failed,
        "edited failure",
    );
}

#[test]
fn reaction_success_is_visible_and_demo_never_calls_transport() {
    let count = Arc::new(AtomicUsize::new(0));
    let captured = count.clone();
    let react: ReactFunc = Arc::new(move |_, _, _| {
        captured.fetch_add(1, Ordering::SeqCst);
        Ok(())
    });
    let m = Arc::new(Manager::with_actions(None, Some(react)));
    let id = m.show_demo();
    m.react(id, "pray");
    wait_until(
        || m.snapshot()[0].react_status == Status::Succeeded,
        "demo reaction",
    );
    assert_eq!(count.load(Ordering::SeqCst), 0);
    let id = m.add(test_message("2"));
    m.react(id, "thanks");
    wait_until(
        || m.snapshot()[1].react_status == Status::Succeeded,
        "reaction accepted",
    );
    assert_eq!(count.load(Ordering::SeqCst), 1);
    assert_eq!(REACTION_ICONS.len(), 17);
}

#[test]
fn reply_completion_preserves_edited_back_and_whitespace_drafts() {
    for replacement in ["first", " first "] {
        let (tx, rx) = std::sync::mpsc::channel();
        let gate = Arc::new(Mutex::new(rx));
        let callback: QuoteSendFunc = Arc::new(move |_, _, _, _| {
            gate.lock().unwrap().recv().unwrap();
            Ok(())
        });
        let m = Arc::new(Manager::with_actions(Some(callback), None));
        let id = m.add(test_message("1"));
        m.set_draft(id, "first");
        m.send(id);
        m.set_draft(id, "newer");
        m.set_draft(id, replacement);
        tx.send(()).unwrap();
        wait_until(
            || m.snapshot()[0].status == Status::Succeeded,
            "reply completion",
        );
        assert_eq!(m.snapshot()[0].draft, replacement);
    }
}

#[test]
fn fields_restricted_reply_guards_keep_draft_and_reject_reaction_without_thread_cache() {
    let replies = Arc::new(AtomicUsize::new(0));
    let captured = replies.clone();
    let reply: QuoteSendFunc = Arc::new(move |_, _, _, _| {
        captured.fetch_add(1, Ordering::SeqCst);
        Ok(())
    });
    let reactions = Arc::new(AtomicUsize::new(0));
    let captured = reactions.clone();
    let react: ReactFunc = Arc::new(move |_, _, _| {
        captured.fetch_add(1, Ordering::SeqCst);
        Ok(())
    });
    let m = Arc::new(Manager::with_actions(Some(reply), Some(react)));
    let mut restricted = test_message("restricted");
    restricted.interaction = Some(crate::engine::Interaction {
        can_reply: Some(false),
        reason: "future_reason".into(),
        basis: "fixture".into(),
    });
    let id = m.add(restricted);
    m.set_draft(id, "  retained draft  ");
    m.set_quote(id, true);
    m.send(id);
    assert!(m.begin_send(id).is_none());
    let c = m.snapshot()[0].clone();
    assert_eq!(c.draft, "  retained draft  ");
    assert!(!c.quoted);
    assert!(c.idem.is_empty());
    assert_eq!(replies.load(Ordering::SeqCst), 0);
    m.react(id, "heart");
    // Locked group (can_reply=false): react-b guard drops the call — no
    // callback, no reaction state, and no cached ban for the thread.
    assert_eq!(reactions.load(Ordering::SeqCst), 0);
    assert!(m.snapshot()[0].reactions.is_empty());
    assert_ne!(m.snapshot()[0].react_status, Status::Sending);
    assert_eq!(m.snapshot()[0].draft, c.draft);
    let next = m.add(test_message("same-thread-no-extra"));
    m.set_draft(next, "legacy reply");
    m.send(next);
    wait_until(
        || m.snapshot()[1].status == Status::Succeeded,
        "legacy reply",
    );
    assert_eq!(replies.load(Ordering::SeqCst), 1);
    assert!(!m.snapshot()[0].message.can_reply());
}

#[test]
fn fields_119_callback_keeps_draft_quote_idem_and_explicit_retry() {
    const ERROR: &str = "119 Không thể gửi tin nhắn (fixture)";
    for quoted in [false, true] {
        let calls = Arc::new(Mutex::new(Vec::new()));
        let captured = calls.clone();
        let reply: QuoteSendFunc = Arc::new(move |msg, text, idem, quote| {
            captured.lock().unwrap().push((msg, text, idem, quote));
            Err(failure("API_ERROR", ERROR))
        });
        let m = Arc::new(Manager::with_actions(Some(reply), None));
        let mut msg = test_message("original");
        msg.cli_msg_id = "client-original".into();
        msg.owner_uid = "sender".into();
        msg.quote_msg_type = Some(1);
        msg.quote_ts = "1795970058546".into();
        let id = m.add(msg);
        m.set_draft(id, "  giữ bản nháp  ");
        m.set_quote(id, quoted);
        m.send(id);
        wait_until(|| m.snapshot()[0].status == Status::Failed, "119 callback");
        let first = m.snapshot()[0].clone();
        assert_eq!(first.err, ERROR);
        assert_eq!(first.draft, "  giữ bản nháp  ");
        assert_eq!(first.quoted, quoted);
        assert!(!first.idem.is_empty());
        assert!(
            first.message.can_reply(),
            "119 must not cache a restriction"
        );
        assert_eq!(calls.lock().unwrap().len(), 1, "no automatic UI retry");
        m.send(id);
        wait_until(
            || m.snapshot()[0].status == Status::Failed,
            "119 explicit retry",
        );
        assert_eq!(calls.lock().unwrap().len(), 2);
        {
            let attempts = calls.lock().unwrap();
            assert_eq!(attempts[0], attempts[1]);
        }
        assert_eq!(m.snapshot()[0].idem, first.idem);
        m.set_draft(id, "edited");
        m.send(id);
        wait_until(
            || m.snapshot()[0].status == Status::Failed,
            "119 edited retry",
        );
        assert_ne!(m.snapshot()[0].idem, first.idem);
        let edited_key = m.snapshot()[0].idem.clone();
        m.set_quote(id, !quoted);
        m.send(id);
        wait_until(
            || m.snapshot()[0].status == Status::Failed,
            "119 quote edit",
        );
        assert_ne!(m.snapshot()[0].idem, edited_key);
    }
}

// Exercise the production constructor and callback path, not legacy send_succeeded.
// Edits happen after acknowledgement, as an editor buffer persisted in that UI frame.
fn assert_deferred_act_completion(edits: &[&str], expected: &str) {
    let attempts = Arc::new(Mutex::new(Vec::new()));
    let captured = attempts.clone();
    let reply: QuoteSendFunc = Arc::new(move |msg, text, idem, quoted| {
        captured.lock().unwrap().push((msg, text, idem, quoted));
        Ok(())
    });
    let react: ReactFunc = Arc::new(|_, _, _| Ok(()));
    let m = Arc::new(Manager::with_actions(Some(reply), Some(react)));
    m.set_defer_completion(true);
    let first = test_message("deferred");
    let id = m.add(first.clone());
    let mut second = first.clone();
    second.message_id = "second".into();
    assert_eq!(m.add(second.clone()), id);
    m.react(id, "heart");
    wait_until(
        || m.snapshot()[0].react_status == Status::Succeeded,
        "reaction before deferred reply",
    );
    let reaction = m.snapshot().remove(0);
    m.set_draft(id, "first");
    m.resolve_completion(id); // No pending callback: reconciliation is a no-op.
    assert_eq!(m.snapshot()[0].status, Status::Idle);
    m.send(id);
    wait_until(
        || m.snapshot()[0].completion_pending,
        "ACT callback awaiting editor reconciliation",
    );
    let pending = m.snapshot().remove(0);
    assert_eq!(pending.status, Status::Sending);
    assert_eq!(pending.draft, "first");
    assert!(!pending.idem.is_empty());
    assert_eq!(pending.draft_revision, pending.attempted_revision);
    assert!(
        m.begin_send(id).is_none(),
        "pending success still locks sends"
    );
    {
        let attempts = attempts.lock().unwrap();
        assert_eq!(attempts.len(), 1);
        assert_eq!(attempts[0].0, second);
        assert_eq!(attempts[0].1, "first");
        assert_eq!(attempts[0].2, pending.idem);
        assert!(!attempts[0].3);
    }
    // A grouped arrival while success is pending must also survive reconciliation.
    let mut third = second.clone();
    third.message_id = "third".into();
    assert_eq!(m.add(third.clone()), id);
    for edit in edits {
        m.set_draft(id, edit);
    }
    let persisted = m.snapshot().remove(0);
    assert_eq!(persisted.status, Status::Sending);
    assert!(
        persisted.completion_pending,
        "set_draft cannot finalize success"
    );
    if expected.is_empty() {
        assert_eq!(persisted.draft_revision, pending.attempted_revision);
        assert_eq!(persisted.draft, "first");
    } else {
        assert_ne!(persisted.draft_revision, pending.attempted_revision);
        assert_eq!(persisted.draft, expected);
    }
    m.resolve_completion(id);
    let cards = m.snapshot();
    assert_eq!(cards.len(), 1, "ACT success retains the card");
    let done = &cards[0];
    assert_eq!(done.id, id);
    assert_eq!(done.status, Status::Succeeded);
    assert!(!done.completion_pending);
    assert_eq!(done.draft, expected);
    assert!(done.idem.is_empty());
    assert!(done.err.is_empty());
    assert_eq!(done.message, third);
    assert_eq!(done.message_count, 3);
    assert_eq!(done.messages.as_slice(), [first, second, third]);
    assert_eq!(done.react_status, reaction.react_status);
    assert_eq!(done.react_icon, reaction.react_icon);
    assert_eq!(done.react_err, reaction.react_err);
    assert_eq!(done.react_idem, reaction.react_idem);
    // Repeated resolution cannot clear a draft composed after success.
    m.set_draft(id, "after success");
    m.resolve_completion(id);
    assert_eq!(m.snapshot()[0].draft, "after success");
    assert_eq!(m.snapshot()[0].status, Status::Succeeded);
    assert_eq!(attempts.lock().unwrap().len(), 1);
}

#[test]
fn deferred_act_completion_clears_only_unchanged_draft_and_retains_history_reaction() {
    assert_deferred_act_completion(&["first"], "");
}

#[test]
fn deferred_act_completion_preserves_same_frame_newer_draft() {
    assert_deferred_act_completion(&["newer draft"], "newer draft");
}

#[test]
fn deferred_act_completion_preserves_edit_away_and_back_revision() {
    assert_deferred_act_completion(&["edited away", "first"], "first");
}

#[test]
fn on_change_fires_on_mutations() {
    // Existing callback coverage follows the completion regression above.
    let n = Arc::new(AtomicUsize::new(0));
    let nc = n.clone();
    let m = Manager::new(None);
    m.set_on_change(Arc::new(move || {
        nc.fetch_add(1, Ordering::SeqCst);
    }));
    let id = m.add(test_message("a"));
    m.set_draft(id, "x"); // draft-only change does not repaint by itself
    let base = n.load(Ordering::SeqCst);
    m.dismiss(id);
    assert!(
        n.load(Ordering::SeqCst) > base,
        "OnChange did not fire on dismiss"
    );
}

fn down_alert(attempt: u32) -> Alert {
    Alert {
        account: "huunam".to_string(),
        kind: AlertKind::Down,
        since: 1_000_000,
        attempt,
        last_error: "WS_READ: peer closed".to_string(),
        downtime_ms: None,
        snoozed_until_ms: 0,
        expires_ms: 0,
    }
}

#[test]
fn alert_is_not_a_card_and_never_consumes_card_quota() {
    let m = Manager::new(None);
    m.set_alert(down_alert(3));
    // No card is created and the card cap is untouched: a full
    // stack of messages still fits alongside the alert.
    assert!(m.snapshot().is_empty());
    for i in 0..MAX_CARDS {
        m.add(test_message(&i.to_string()));
    }
    assert_eq!(m.snapshot().len(), MAX_CARDS);
    let a = m.alert(1_000_500).expect("alert must be visible");
    assert_eq!(a.kind, AlertKind::Down);
    assert_eq!(a.attempt, 3);

    // Bulk dismiss clears cards but never the alert.
    m.dismiss_all_except_sending(|_| {});
    assert!(m.snapshot().is_empty());
    assert!(m.alert(1_000_600).is_some());

    // Message flow cannot evict it either: it is not in the stack.
    for i in 0..MAX_CARDS + 2 {
        m.add(test_message(&format!("x{i}")));
    }
    assert!(m.alert(1_000_700).is_some());

    m.clear_alerts(false);
    assert!(m.alert(1_000_800).is_none());
}

#[test]
fn alert_refresh_updates_in_place_and_keeps_an_active_snooze() {
    let m = Manager::new(None);
    m.set_alert(down_alert(3));
    m.snooze_alert(2_000_000);
    assert!(m.alert(2_000_100).is_none(), "snoozed alert is hidden");
    // A refresh of the SAME outage (same account/kind/since)
    // updates the attempt but must not un-hide the alert.
    m.set_alert(down_alert(4));
    assert!(m.alert(2_000_200).is_none());
    // Once the snooze lapses the alert returns, refreshed.
    let a = m
        .alert(2_000_000 + ALERT_SNOOZE_MS + 1)
        .expect("alert returns after the snooze");
    assert_eq!(a.attempt, 4);
    // A NEW outage (different since) is a fresh alert: no snooze.
    let mut newer = down_alert(1);
    newer.since = 9_000_000;
    m.set_alert(newer);
    assert!(m.alert(9_000_100).is_some());
}

#[test]
fn link_alerts_outrank_health_alerts_and_snooze_hits_the_visible_one() {
    let m = Manager::new(None);
    m.set_alert(down_alert(3));
    let mut link = down_alert(0);
    link.kind = AlertKind::LinkDown;
    m.set_alert(link);
    // Both families live: the link alert wins — a dead link
    // masks whatever the node last said about its Zalo health.
    assert_eq!(m.alert(1_000_100).unwrap().kind, AlertKind::LinkDown);
    // Snooze hides the VISIBLE alert; the health alert
    // underneath becomes visible.
    m.snooze_alert(1_000_200);
    assert_eq!(m.alert(1_000_300).unwrap().kind, AlertKind::Down);
    // An auth refusal replaces the link slot and outranks both.
    let mut auth = down_alert(0);
    auth.kind = AlertKind::AuthDenied;
    m.set_alert(auth);
    assert_eq!(m.alert(1_000_400).unwrap().kind, AlertKind::AuthDenied);
    // Clearing the link family leaves the health alert standing.
    m.clear_alerts(true);
    assert_eq!(m.alert(1_000_500).unwrap().kind, AlertKind::Down);
    m.clear_alerts(false);
    assert!(m.alert(1_000_600).is_none());
}

#[test]
fn recovered_alert_expires_and_clear_drops_the_alert() {
    let m = Manager::new(None);
    let mut rec = down_alert(0);
    rec.kind = AlertKind::Recovered;
    rec.downtime_ms = Some(4_820_000);
    rec.expires_ms = 5_000_000;
    m.set_alert(rec);
    assert_eq!(m.alert(4_999_999).unwrap().kind, AlertKind::Recovered);
    assert!(m.alert(5_000_000).is_none(), "recovery notice expires");
    // Snoozing a recovery notice is a no-op (it expires instead).
    m.set_alert(down_alert(2));
    m.clear();
    assert!(m.alert(1_000_100).is_none(), "clear() drops the alert");
}
