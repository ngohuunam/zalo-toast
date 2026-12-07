//! Ported scenarios from the Go build's Popups/popups_test.go.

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
    m.react(id, "heart");
    wait_until(
        || m.snapshot()[0].react_status == Status::Succeeded,
        "allowed reaction",
    );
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
        "conv",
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
fn fields_restricted_reply_guards_keep_draft_and_allow_reaction_without_thread_cache() {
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
    wait_until(
        || m.snapshot()[0].react_status == Status::Succeeded,
        "restricted reaction",
    );
    assert_eq!(reactions.load(Ordering::SeqCst), 1);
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
