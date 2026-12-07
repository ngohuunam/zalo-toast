//! Ported scenarios from the Go build's Popups/popups_test.go.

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
fn on_change_fires_on_mutations() {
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
