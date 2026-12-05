//! Ported scenarios from the Go build's Popups/popups_test.go.

use super::*;
use crate::engine::failure;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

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
