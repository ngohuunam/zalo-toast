//! Ported scenarios from the Go build's Core/session_test.go. The Go
//! tests swapped transports and used httptest; here a small raw TCP
//! fake server plays the node, which also exercises the hand-written
//! HTTP client (chunked and content-length framing included).

use super::sse::{read_sse, FrameSource, RecvErr};
use super::state::{DEDUP_LIMIT, MAX_STATE_BYTES};
use super::*;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

pub const TOKEN: &str = "synthetic-test-only-bearer-72fc8990";
const PRIVATE_TEXT: &str = "synthetic-chat-content-not-for-disk";

fn act_event(route: &str) -> Value {
    let mut event: Value = serde_json::from_str(&event_json(
        "account/a",
        "peer-42",
        "8543350418287",
        route,
        "live",
        false,
        "original text",
    ))
    .unwrap();
    event["payload"]["msg"]["cliMsgId"] = Value::String("9007199254740993".into());
    event["payload"]["msg"]["msgType"] = Value::String("webchat".into());
    event["payload"]["msg"]["ts"] = Value::String("1795970058546".into());
    event["payload"]["msg"]["ttl"] = Value::from(123);
    event
}

#[test]
fn sse_personal_missing_thread_name_uses_sender_for_contacts_search() {
    let session = test_session("http://127.0.0.1:1", &temp_dir("contacts-sse-name"));
    let mut event: Value = serde_json::from_str(&event_json(
        "work", "user-42", "m1", "user", "live", false, "hello",
    ))
    .unwrap();
    event["thread"]["name"] = Value::String("user-42".into());
    event["payload"]["msg"]["dName"] = Value::String("Duyên Nguyễn".into());

    let message = act_message(&session, event);
    assert_eq!(message.conversation_name, "Duyên Nguyễn");
    let mut directory = crate::contacts::Directory::default();
    directory.observe(&message);
    assert_eq!(directory.search("duyên nguyễn")[0].name, "Duyên Nguyễn");
    session.close();
}

fn act_message(session: &Session, event: Value) -> Message {
    let mut received = None;
    session
        .handle_frame(
            "act-cursor",
            &serde_json::to_vec(&event).unwrap(),
            &mut |m| {
                received = Some(m);
                Ok(())
            },
            &no_status,
            &no_health,
            &no_login,
        )
        .unwrap();
    received.expect("incoming action target")
}

#[test]
fn cr3_query_two_cold_messages_locks_first_without_new_arrival() {
    let server = start_server(Arc::new(|rec, stream| {
        assert!(rec.path().ends_with("/interaction-state"));
        let body: Value = serde_json::from_slice(&rec.body).unwrap();
        assert_eq!(body["group"], "peer-42");
        respond_json(
            stream,
            200,
            r#"{"ok":true,"data":{"can_reply":false,"reason":"group_locked","basis":"group_state"}}"#,
        );
    }));
    let s = test_session(&server.url, &temp_dir("cr3-two-cold"));
    let first = act_message(&s, act_event("group"));
    let mut second = first.clone();
    second.message_id = "second".into();
    second.msg_id = "second".into();
    let manager = crate::cards::Manager::new(None);
    let id = manager.add(first.clone());
    manager.add(second);
    manager.set_quote_message(id, &first);
    manager.set_draft(id, "retained composer draft");
    let cursor = s.cursor();
    let metadata = s.interaction_state(&first).unwrap();
    assert!(metadata.advisory_update_only);
    manager.add(metadata);
    let card = manager.snapshot().remove(0);
    assert_eq!(card.message_count, 2);
    assert_eq!(card.messages.len(), 2);
    assert!(
        !card.messages[0].can_reply(),
        "hover first must have no reply action"
    );
    assert!(!card.message.can_reply());
    assert!(
        !card.quote_message().can_reply(),
        "composer target must close"
    );
    assert!(manager.begin_send(id).is_none());
    assert_eq!(card.draft, "retained composer draft");
    assert_eq!(s.cursor(), cursor);
}

#[test]
fn act_sse_preserves_original_metadata_and_precision() {
    let s = test_session("http://127.0.0.1:1", &temp_dir("act-metadata"));
    let mut e = act_event("group");
    e["payload"]["msg"]["cliMsgId"] = serde_json::json!(9007199254740993u64);
    let m = act_message(&s, e);
    assert_eq!(m.msg_id, "8543350418287");
    assert_eq!(m.message_id, m.msg_id);
    assert_eq!(m.cli_msg_id, "9007199254740993");
    assert_eq!(m.owner_uid, "sender-id");
    assert_eq!(
        m.quote().unwrap(),
        serde_json::json!({"msg_id":"8543350418287", "cli_msg_id":"9007199254740993", "owner_uid":"sender-id", "msg_type":1, "ts":"1795970058546", "content":"original text", "ttl":123})
    );
}

#[test]
fn act_group_reply_payload_preserves_quote_and_unicode_scalar_mention() {
    let server = start_server(Arc::new(|rec, stream| {
        if rec.path().ends_with("/status") {
            respond_json(stream, 200, &manifest("fit"));
        } else {
            respond_json(
                stream,
                200,
                r#"{"ok":true,"data":{"response":{"msgId":"reply"}}}"#,
            );
        }
    }));
    let s = test_session(&server.url, &temp_dir("group-reply-mention"));
    let mut m = act_message(&s, act_event("group"));
    m.sender = "Nguyễn Thị An 👩‍💻".into();
    let mention_name = format!("@{}", m.sender);
    let text = format!("{} phản hồi 😀", mention_name);
    s.send_reply_quoted_with_mention(&m, &text, "group-mention-key", &mention_name)
        .unwrap();

    let requests = server.requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    let body: Value = serde_json::from_slice(&requests[1].body).unwrap();
    assert_eq!(body["group"], "peer-42");
    assert_eq!(body["text"], text);
    assert_eq!(body["idem"], "group-mention-key");
    assert_eq!(body["quote"], m.quote().unwrap());
    assert_eq!(
        body["mentions"],
        serde_json::json!([{
            "uid": m.owner_uid,
            "pos": 0,
            "len": mention_name.chars().count()
        }])
    );
    assert_ne!(
        mention_name.chars().count(),
        mention_name.encode_utf16().count(),
        "fixture must distinguish Unicode scalars from UTF-16 units"
    );
}

#[test]
fn act_group_self_reply_mentions_trusted_self_owner_uid() {
    let server = start_server(Arc::new(|rec, stream| {
        if rec.path().ends_with("/status") {
            respond_json(stream, 200, &manifest("fit"));
        } else {
            respond_json(
                stream,
                200,
                r#"{"ok":true,"data":{"response":{"msgId":"reply"}}}"#,
            );
        }
    }));
    let s = test_session(&server.url, &temp_dir("self-reply-mention"));
    let mut m = act_message(&s, act_event("group"));
    m.owner_uid = "trusted-self-uid".into();
    m.sender = "Mình".into();
    let mention_name = format!("@{}", m.sender);
    let text = format!("{} nội dung trả lời", mention_name);
    s.send_reply_quoted_with_mention(&m, &text, "self-mention-key", &mention_name)
        .unwrap();

    let requests = server.requests.lock().unwrap();
    let body: Value = serde_json::from_slice(&requests[1].body).unwrap();
    assert_eq!(body["quote"]["owner_uid"], "trusted-self-uid");
    assert_eq!(
        body["mentions"],
        serde_json::json!([{
            "uid": "trusted-self-uid",
            "pos": 0,
            "len": mention_name.chars().count()
        }])
    );
}

#[test]
fn act_group_reply_mention_rejects_false_permission_before_http() {
    let server = start_server(Arc::new(|_, _| {
        panic!("blocked replies must not reach HTTP")
    }));
    let s = test_session(&server.url, &temp_dir("reply-blocked-mention"));
    let mut m = act_message(&s, act_event("group"));
    m.interaction = Some(Interaction {
        can_reply: Some(false),
        reason: "fixture".into(),
        basis: "fixture".into(),
    });
    let name = format!("@{}", m.sender);
    let err = s
        .send_reply_quoted_with_mention(&m, &format!("{} reply", name), "blocked-key", &name)
        .unwrap_err();
    error_code(&err, "REPLY_BLOCKED");
    assert!(server.requests.lock().unwrap().is_empty());
}

#[test]
fn act_request_shapes_both_destinations_and_deduped_success() {
    for route in ["group", "user"] {
        let server = start_server(Arc::new(|rec, stream| {
            if rec.path().ends_with("/status") {
                respond_json(stream, 200, &manifest("fit"));
            } else {
                respond_json(
                    stream,
                    200,
                    r#"{"ok":true,"data":{"deduped":true,"response":null}}"#,
                );
            }
        }));
        let s = test_session(&format!("{}/prefix", server.url), &temp_dir("act-shape"));
        let m = act_message(&s, act_event(route));
        s.react(&m, "HeArT", None, "react-key").unwrap();
        s.react(&m, "/-heart", Some(5), "raw-key").unwrap();
        s.send_reply_quoted(&m, "reply text", "quote-key").unwrap();
        s.send_reply(&m, "plain text", "plain-key").unwrap();
        let requests = server.requests.lock().unwrap();
        assert_eq!(requests.len(), 5);
        let destination = if route == "group" { "group" } else { "to" };
        let other = if route == "group" { "to" } else { "group" };
        for (i, rec) in requests.iter().skip(1).enumerate() {
            assert_eq!(rec.method, "POST");
            assert_eq!(
                rec.path(),
                if i < 2 {
                    "/prefix/v1/accounts/account%2Fa/react"
                } else {
                    "/prefix/v1/accounts/account%2Fa/send"
                }
            );
            assert_eq!(
                rec.header("Authorization"),
                Some(format!("Bearer {}", TOKEN).as_str())
            );
            assert_eq!(rec.header("Content-Type"), Some("application/json"));
            let b: Value = serde_json::from_slice(&rec.body).unwrap();
            assert_eq!(b[destination], "peer-42");
            assert!(b.get(other).is_none());
            assert!(b.get("group_name").is_none() && b.get("to_name").is_none());
            if route == "user" {
                assert!(b.get("mentions").is_none(), "1:1 replies must not mention");
            }
            if i < 2 {
                let mut expected = serde_json::json!({"msg_id":m.msg_id, "cli_msg_id":m.cli_msg_id, "icon":if i == 0 {"HeArT"} else {"/-heart"}, "source":6, "idem":if i == 0 {"react-key"} else {"raw-key"}});
                expected[destination] = Value::String("peer-42".into());
                if i == 1 {
                    expected["rtype"] = Value::from(5);
                }
                assert_eq!(b, expected);
            } else if i == 2 {
                assert_eq!(b["quote"], m.quote().unwrap());
                assert_eq!(b["text"], "reply text");
                assert_eq!(b["idem"], "quote-key");
                assert_eq!(b.as_object().unwrap().len(), 4);
            } else {
                assert!(b.get("quote").is_none());
            }
        }
    }
}

#[test]
fn act_send_known_non_delivery_is_not_success_and_never_retries() {
    for quoted in [false, true] {
        for deduped in [false, true] {
            let server = start_server(Arc::new(move |_, stream| {
                let body = serde_json::json!({"ok":true,"data":{
                    "deduped":deduped,"response":{"msgId":"0"}
                }});
                respond_json(stream, 200, &body.to_string());
            }));
            let s = test_session(&server.url, &temp_dir("act-nondelivery"));
            *s.verdict.lock().unwrap() = Some(fit_outcome());
            let m = act_message(&s, act_event("group"));
            let result = if quoted {
                s.send_reply_quoted(&m, "keep draft", "same-operation")
            } else {
                s.send_reply(&m, "keep draft", "same-operation")
            };
            let err = result.expect_err("msgId 0 must not complete successfully");
            error_code(&err, "NOT_DELIVERED");
            assert!(!err.transient);
            assert_eq!(server.requests.lock().unwrap().len(), 1, "no auto-retry");
        }
    }
}

#[test]
fn act_send_opaque_and_deduped_responses_remain_accepted() {
    for data in [
        serde_json::json!({"client_id":"legacy"}),
        serde_json::json!({"response":null,"deduped":true}),
        serde_json::json!({"response":"opaque upstream"}),
        serde_json::json!({"response":[1, "opaque"]}),
        serde_json::json!({"response":{"future_field":true}}),
        serde_json::json!({"response":{"msgId":"8570664644182"}}),
        serde_json::json!({"deduped":true,"response":{"msgId":"8570664644182"}}),
        // Do not search unrelated metadata or parse opaque strings as JSON.
        serde_json::json!({"resolved":{"msgId":"0"},"response":{"quote":{"msgId":"0"}}}),
        serde_json::json!({"response":"{\"msgId\":\"0\"}"}),
    ] {
        let server = start_server(Arc::new(move |_, stream| {
            let body = serde_json::json!({"ok":true,"data":data});
            respond_json(stream, 200, &body.to_string());
        }));
        let s = test_session(&server.url, &temp_dir("act-accepted"));
        *s.verdict.lock().unwrap() = Some(fit_outcome());
        let m = act_message(&s, act_event("user"));
        s.send_reply_quoted(&m, "quoted", "quoted-operation")
            .unwrap();
        s.send_reply(&m, "plain", "plain-operation").unwrap();
        assert_eq!(server.requests.lock().unwrap().len(), 2);
    }
}

#[test]
fn act_missing_ids_and_invalid_reaction_inputs_rejected_locally() {
    let server = start_server(Arc::new(|_, _| {
        panic!("invalid actions must not reach HTTP")
    }));
    let s = test_session(&server.url, &temp_dir("act-invalid"));
    let original = act_message(&s, act_event("group"));
    for field in ["msg", "cli"] {
        for invalid in ["", " ", "+1", "-1", "1.0", "１２", "9223372036854775808"] {
            let mut m = original.clone();
            if field == "msg" {
                m.msg_id = invalid.into();
            } else {
                m.cli_msg_id = invalid.into();
            }
            error_code(&s.react(&m, "heart", None, "key").unwrap_err(), "REACT");
            if invalid.trim().is_empty() {
                error_code(
                    &s.send_reply_quoted(&m, "reply", "key").unwrap_err(),
                    "QUOTE",
                );
            }
        }
    }
    for (icon, rtype, key) in [
        ("", Some(5), "key"),
        ("unknown", None, "key"),
        ("heart", None, " "),
    ] {
        error_code(&s.react(&original, icon, rtype, key).unwrap_err(), "REACT");
    }
    assert!(server.requests.lock().unwrap().is_empty());
}

#[test]
fn act_quote_metadata_is_truthful_not_display_fallbacks() {
    for (key, value) in [
        ("msgType", serde_json::json!("chat.photo")),
        ("msgType", Value::Null),
        (
            "content",
            serde_json::json!({"caption":"caption must not become original text"}),
        ),
        ("uidFrom", serde_json::json!("0")),
        ("uidFrom", serde_json::json!("peer-42")),
        ("uidFrom", Value::Null),
        ("ts", Value::Null),
        ("ts", serde_json::json!("not-a-timestamp")),
        ("ttl", Value::Null),
    ] {
        let s = test_session("http://127.0.0.1:1", &temp_dir("act-truth"));
        let mut e = act_event("group");
        e["payload"]["msg"][key] = value;
        let m = act_message(&s, e);
        error_code(
            &s.send_reply_quoted(&m, "reply", "key").unwrap_err(),
            "QUOTE",
        );
    }
    let s = test_session("http://127.0.0.1:1", &temp_dir("act-opaque"));
    let mut e = act_event("user");
    e["payload"]["msg"]["msgId"] = serde_json::json!("opaque-id");
    let m = act_message(&s, e);
    assert_eq!(m.quote().unwrap()["msg_id"], "opaque-id");
}

#[test]
fn act_provenance_tampering_and_display_only_are_rejected() {
    let s = test_session("http://127.0.0.1:1", &temp_dir("act-provenance"));
    let original = act_message(&s, act_event("group"));
    for which in 0..5 {
        let mut m = original.clone();
        match which {
            0 => m.account = "other".into(),
            1 => m.conversation_id = "other".into(),
            2 => m.is_group = false,
            3 => m.namespace = "other".into(),
            _ => m = Message::display_only("a", "c", "n", "s", "t", "1", false, 0),
        }
        error_code(&s.react(&m, "heart", None, "key").unwrap_err(), "ADDRESS");
        error_code(
            &s.send_reply_quoted(&m, "text", "key").unwrap_err(),
            "ADDRESS",
        );
    }
}

#[test]
fn act_uncertain_requests_are_not_automatically_retried() {
    for action in ["react", "quote"] {
        for drop_response in [false, true] {
            let calls = Arc::new(AtomicUsize::new(0));
            let count = calls.clone();
            let server = start_server(Arc::new(move |_, stream| {
                if count.fetch_add(1, Ordering::SeqCst) == 0 {
                    if !drop_response {
                        respond_json(stream, 502, r#"{"ok":false,"error":{"code":"SEND_FAIL"}}"#);
                    }
                } else {
                    respond_json(stream, 200, r#"{"ok":true,"data":{"deduped":true}}"#);
                }
            }));
            let s = test_session(&server.url, &temp_dir("act-uncertain"));
            *s.verdict.lock().unwrap() = Some(fit_outcome());
            let m = act_message(&s, act_event("user"));
            let send = || {
                if action == "react" {
                    s.react(&m, "heart", None, "retained-key")
                } else {
                    s.send_reply_quoted(&m, "reply", "retained-key")
                }
            };
            assert!(send().unwrap_err().transient);
            assert_eq!(calls.load(Ordering::SeqCst), 1);
            send().unwrap(); // deliberate manual retry, same payload and key
            let requests = server.requests.lock().unwrap();
            assert_eq!(requests.len(), 2);
            assert_eq!(requests[0].body, requests[1].body);
        }
    }
}

// ---------- delivery fields and node refusal fixtures ----------

fn provide(session: &Session, granted: Value) {
    let control =
        serde_json::json!({"type":"bus.provide", "granted":granted, "unknown":["future"]});
    session
        .handle_frame(
            "",
            &serde_json::to_vec(&control).unwrap(),
            &mut |_| panic!("control delivered as message"),
            &|_| panic!("control warning"),
            &no_health,
            &no_login,
        )
        .unwrap();
}

#[test]
fn fields_control_preserves_cursor_seen_and_replay_bytes() {
    let s = test_session("https://example.test/prefix", &temp_dir("fields-control"));
    s.acknowledge("saved-cursor", &hash_fields(&["existing"]))
        .unwrap();
    let bytes = std::fs::read(s.state_path()).unwrap();
    for id in ["", "unexpected-control-id"] {
        s.handle_frame(
            id,
            br#"{"type":"bus.provide","granted":["interaction"],"unknown":["future"]}"#,
            &mut |_| panic!("control callback"),
            &|_| panic!("unsupported control"),
            &no_health,
            &no_login,
        )
        .unwrap();
        assert_eq!(s.cursor(), "saved-cursor");
        assert_eq!(s.seen_len(), 1);
        assert_eq!(std::fs::read(s.state_path()).unwrap(), bytes);
    }
    let m = act_message(&s, act_event("group"));
    assert!(m.can_reply());
    assert_eq!(s.cursor(), "act-cursor");
    assert_eq!(s.seen_len(), 2);
    assert!(Message::display_only("a", "c", "n", "s", "t", "m", false, 0).can_reply());
}

#[test]
fn cr_b_advisory_cache_does_not_cross_node_namespace_or_route() {
    let s = test_session("https://example.test", &temp_dir("cr-b-isolation"));
    let base = act_message(&s, act_event("group"));
    let manager = crate::cards::Manager::new(None);
    let mut other_node = base.clone();
    other_node.namespace.push_str("-other-node");
    let mut other_route = base.clone();
    other_route.route_conversation.push_str("-other-route");
    manager.add(base.clone());
    manager.add(other_node);
    manager.add(other_route);
    let mut locked = base;
    locked.interaction = Some(Interaction {
        can_reply: Some(false),
        reason: String::new(),
        basis: String::new(),
    });
    manager.add(locked);
    let cards = manager.snapshot();
    assert_eq!(cards.len(), 3);
    assert!(!cards[0].message.can_reply());
    assert!(cards[1..].iter().all(|card| card.message.can_reply()));
}

#[test]
fn cr_a_replayed_explicit_advisory_reaches_existing_card_without_new_arrival() {
    let s = test_session("https://example.test", &temp_dir("cr-a-replay"));
    provide(&s, serde_json::json!(["interaction"]));
    let manager = crate::cards::Manager::new(None);
    let mut event = act_event("group");
    let mut deliveries = 0;
    for locked in [false, true] {
        if locked {
            event["extra"] = serde_json::json!({"interaction":{"can_reply":false}});
        }
        s.handle_frame(
            "cr-a-cursor",
            &serde_json::to_vec(&event).unwrap(),
            &mut |message| {
                deliveries += 1;
                manager.add(message);
                Ok(())
            },
            &no_status,
            &no_health,
            &no_login,
        )
        .unwrap();
    }
    assert_eq!(
        deliveries, 2,
        "explicit late advisory must reach existing message"
    );
    let cards = manager.snapshot();
    assert_eq!(cards.len(), 1);
    assert_eq!(cards[0].message_count, 1);
    assert!(!cards[0].messages[0].can_reply());
    assert_eq!(s.seen_len(), 1);
}

#[test]
fn fields_grant_required_and_malformed_negotiation_fails_open() {
    for granted in [
        None,
        Some(Value::Null),
        Some(serde_json::json!([])),
        Some(serde_json::json!(["future"])),
        Some(serde_json::json!("interaction")),
        Some(serde_json::json!([false, {"interaction":true}, "Interaction"])),
    ] {
        let s = test_session("https://example.test", &temp_dir("fields-no-grant"));
        if let Some(granted) = granted {
            provide(&s, granted);
        }
        let mut event = act_event("group");
        event["extra"] = serde_json::json!({"interaction":{"can_reply":false}});
        let m = act_message(&s, event);
        assert!(m.can_reply());
        assert_eq!(m.interaction, None);
    }
    let s = test_session("https://example.test", &temp_dir("fields-missing-grant"));
    provide(&s, serde_json::json!(["interaction"]));
    s.handle_frame(
        "",
        br#"{"type":"bus.provide","unknown":["interaction"]}"#,
        &mut |_| panic!("control callback"),
        &no_status,
        &no_health,
        &no_login,
    )
    .unwrap();
    assert!(!s.interaction_granted.load(Ordering::SeqCst));
}

#[test]
fn fields_exact_false_and_opaque_diagnostics_are_message_local() {
    for reason in [
        "group_locked",
        "not_member",
        "counterpart_blocked",
        "future reason",
    ] {
        let s = test_session("https://example.test", &temp_dir("fields-false"));
        provide(&s, serde_json::json!(["future", "interaction"]));
        let mut event = act_event("group");
        event["extra"] = serde_json::json!({"interaction":{"can_reply":false, "reason":reason,
            "basis":"  opaque future basis!  ", "future":true}});
        let m = act_message(&s, event);
        assert!(!m.can_reply());
        assert_eq!(
            m.interaction,
            Some(Interaction {
                can_reply: Some(false),
                reason: reason.into(),
                basis: "  opaque future basis!  ".into()
            })
        );
        let mut next = act_event("group");
        next["payload"]["msg"]["msgId"] = serde_json::json!("next-message");
        let next = act_message(&s, next);
        assert!(next.can_reply(), "no per-thread inheritance");
        assert_eq!(next.interaction, None);
    }
}

#[test]
fn fields_extra_fail_open_matrix_and_payload_extra_ignored() {
    for extra in [
        None,
        Some(Value::Null),
        Some(serde_json::json!({})),
        Some(serde_json::json!(false)),
        Some(serde_json::json!([])),
        Some(serde_json::json!("bad")),
        Some(serde_json::json!({"interaction":null})),
        Some(serde_json::json!({"interaction":[]})),
        Some(serde_json::json!({"interaction":false})),
        Some(serde_json::json!({"interaction":"bad"})),
        Some(serde_json::json!({"interaction":{}})),
        Some(serde_json::json!({"interaction":{"reason":"group_locked"}})),
        Some(serde_json::json!({"interaction":{"can_reply":null}})),
        Some(serde_json::json!({"interaction":{"can_reply":"false"}})),
        Some(serde_json::json!({"interaction":{"can_reply":0}})),
        Some(serde_json::json!({"interaction":{"can_reply":true}})),
    ] {
        let s = test_session("https://example.test", &temp_dir("fields-open"));
        provide(&s, serde_json::json!(["interaction"]));
        let mut event = act_event("group");
        if let Some(extra) = extra {
            event["extra"] = extra;
        }
        event["payload"]["extra"] = serde_json::json!({"interaction":{"can_reply":false}});
        assert!(act_message(&s, event).can_reply());
    }
    for advisory in [
        serde_json::json!({"can_reply":false}),
        serde_json::json!({"can_reply":false,"reason":false,"basis":123}),
    ] {
        let s = test_session("https://example.test", &temp_dir("fields-bad-diagnostics"));
        provide(&s, serde_json::json!(["interaction"]));
        let mut event = act_event("group");
        event["extra"] = serde_json::json!({"interaction":advisory});
        let m = act_message(&s, event);
        assert!(!m.can_reply());
        let hint = m.interaction.unwrap();
        assert_eq!((hint.reason.as_str(), hint.basis.as_str()), ("", ""));
    }
}

#[test]
fn fields_non_message_cannot_update_advisory_or_thread_policy() {
    let s = test_session("https://example.test", &temp_dir("fields-not-message"));
    provide(&s, serde_json::json!(["interaction"]));
    let mut control = act_event("group");
    control["type"] = serde_json::json!("update_setting");
    control["extra"] = serde_json::json!({"interaction":{"can_reply":false}});
    s.handle_frame(
        "control",
        &serde_json::to_vec(&control).unwrap(),
        &mut |_| panic!("non-message callback"),
        &no_status,
        &no_health,
        &no_login,
    )
    .unwrap();
    assert!(act_message(&s, act_event("group")).can_reply());
}

#[test]
fn fields_receive_query_reconnect_resets_grant_and_preserves_resume_namespace() {
    let calls = Arc::new(AtomicUsize::new(0));
    let count = calls.clone();
    let server = start_server(Arc::new(move |rec, stream| {
        let n = count.fetch_add(1, Ordering::SeqCst);
        assert_eq!(rec.path(), "/prefix/v1/events");
        assert_eq!(
            rec.query("types").as_deref(),
            Some("message,health,login_progress")
        );
        assert_eq!(rec.query("provide").as_deref(), Some("interaction"));
        assert_eq!(rec.query("account").as_deref(), Some("account/a"));
        assert_eq!(rec.query("thread").as_deref(), Some("peer-42"));
        assert!(!rec.target.contains(TOKEN));
        assert_eq!(
            rec.header("Authorization"),
            Some(format!("Bearer {}", TOKEN).as_str())
        );
        assert_eq!(
            rec.header("Last-Event-ID"),
            Some(if n == 0 { "saved" } else { "first" })
        );
        sse_headers(stream, "text/event-stream");
        if n == 0 {
            write_chunk(stream, b"data: {\"type\":\"bus.provide\",\"granted\":[\"interaction\"],\"unknown\":[]}\n\n");
        }
        let mut event = act_event("group");
        event["payload"]["msg"]["msgId"] = serde_json::json!(format!("message-{n}"));
        event["extra"] = serde_json::json!({"interaction":{"can_reply":false}});
        write_chunk(
            stream,
            frame(if n == 0 { "first" } else { "second" }, &event.to_string()).as_bytes(),
        );
        end_chunks(stream);
    }));
    let s = test_session_opts(
        Options {
            node_url: format!("{}/prefix", server.url),
            token: TOKEN.into(),
            account: "account/a".into(),
            thread: "peer-42".into(),
            trust_private_http: false,
            client_id: String::new(),
        },
        &temp_dir("fields-reconnect"),
    );
    let expected = hash_fields(&[
        &format!("{}/prefix/", server.url),
        TOKEN,
        "account/a",
        "peer-42",
        "types=message,health,login_progress",
    ]);
    assert_eq!(s.namespace(), expected);
    s.acknowledge("saved", &hash_fields(&["saved-message"]))
        .unwrap();
    let mut received = Vec::new();
    for _ in 0..2 {
        assert!(matches!(
            s.receive(
                &s.client,
                &mut |m| {
                    received.push(m);
                    Ok(())
                },
                &no_status,
                &no_health,
                &no_login,
                &mut || {}
            ),
            ReceiveOutcome::Retryable
        ));
    }
    assert_eq!(received.len(), 2);
    assert!(!received[0].can_reply());
    assert!(received[1].can_reply());
    assert_eq!(received[1].interaction, None);
    assert_eq!(s.cursor(), "second");
    assert_eq!(s.seen_len(), 3);
    let restarted = Session::new(s.opts.clone(), s.state_path().parent().unwrap()).unwrap();
    assert_eq!(restarted.state_path(), s.state_path());
    assert_eq!(restarted.cursor(), "second");
    assert!(!restarted.interaction_granted.load(Ordering::SeqCst));
}

#[test]
fn fields_refusal_and_119_http_and_ok_false_are_verbatim_without_auto_retry() {
    // Synthetic fixture sentences, not claims about an actual live upstream 119.
    for status in [200, 201, 403, 502] {
        for (code, reason, message) in [
            (
                "SEND_PREFLIGHT",
                "group_locked",
                "  Nhóm chỉ cho phép chủ/phó nhóm gửi tin!  ",
            ),
            (
                "SEND_PREFLIGHT",
                "not_member",
                "Tài khoản không còn là thành viên nhóm.",
            ),
            ("SEND_BLOCKED", "", "Từ chối theo chính sách — giữ nguyên!"),
            (
                "API_ERROR",
                "",
                "119 Câu fixture: không thể gửi tin lúc này!",
            ),
            ("119", "", "Câu fixture tương thích: bị chặn."),
        ] {
            if (status == 403 && matches!(code, "API_ERROR" | "119"))
                || (status == 502 && !matches!(code, "API_ERROR" | "119"))
            {
                continue;
            }
            for quoted in [false, true] {
                let body = serde_json::json!({"ok":false,"error":{"code":code,"reason":reason,"message":message,"hint":"do not display hint"}}).to_string();
                let server = start_server(Arc::new(move |_, stream| {
                    respond_json(stream, status, &body)
                }));
                let s = test_session(&server.url, &temp_dir("fields-refusal"));
                *s.verdict.lock().unwrap() = Some(fit_outcome());
                let m = act_message(&s, act_event("group"));
                let original = m.clone();
                let send = || {
                    if quoted {
                        s.send_reply_quoted(&m, "original draft", "same-idem")
                    } else {
                        s.send_reply(&m, "original draft", "same-idem")
                    }
                };
                let err = send().unwrap_err();
                error_code(
                    &err,
                    if matches!(code, "API_ERROR" | "119") {
                        "API_ERROR"
                    } else {
                        code
                    },
                );
                assert_eq!(err.status, status);
                assert_eq!(err.message(), message);
                assert_eq!(err.to_string(), message);
                assert!(!err.transient);
                assert_eq!(server.requests.lock().unwrap().len(), 1);
                assert_eq!(m, original, "refusal cannot mutate advisory or message");
                send().unwrap_err(); // explicit resend remains possible, same operation
                let requests = server.requests.lock().unwrap();
                assert_eq!(requests.len(), 2);
                assert_eq!(requests[0].body, requests[1].body);
                let payload: Value = serde_json::from_slice(&requests[0].body).unwrap();
                assert_eq!(payload["text"], "original draft");
                assert_eq!(payload["idem"], "same-idem");
            }
        }
    }
}

#[test]
fn fields_119_negative_tokens_keep_existing_transient_retry_contract() {
    for (code, message) in [
        ("API_ERROR", "1190 blocked"),
        ("API_ERROR", "1119 blocked"),
        ("API_ERROR", "120 mentions 119"),
        ("API_ERROR", "prose mentioning 119"),
        ("API_ERROR", "API_ERROR: 119: blocked"),
        ("API_ERROR", "119: blocked"),
        ("API_ERROR", " 119 blocked"),
        ("1190", "119 blocked"),
        ("UNKNOWN", "119 blocked"),
    ] {
        let body =
            serde_json::json!({"ok":false,"error":{"code":code,"message":message}}).to_string();
        let server = start_server(Arc::new(move |_, stream| respond_json(stream, 502, &body)));
        let s = test_session(&server.url, &temp_dir("fields-negative-119"));
        *s.verdict.lock().unwrap() = Some(fit_outcome());
        let m = act_message(&s, act_event("user"));
        let err = s.send_reply(&m, "draft", "same-idem").unwrap_err();
        error_code(&err, "NODE_UNAVAILABLE");
        assert!(err.transient);
        assert_ne!(err.message(), message);
        let requests = server.requests.lock().unwrap();
        assert_eq!(requests.len(), MAX_SEND_ATTEMPTS);
        assert!(requests.iter().all(|r| r.body == requests[0].body));
    }
    let err = envelope_error(
        502,
        &serde_json::json!({"error":{"code":"API_ERROR","message":"119"}}),
    );
    assert!(!err.transient);
    assert_eq!(err.message(), "119");
}

#[test]
fn fields_malformed_or_unrecognized_errors_retain_safe_fallbacks() {
    for detail in [
        Value::Null,
        serde_json::json!({}),
        serde_json::json!({"code":"SEND_PREFLIGHT","reason":"group_locked"}),
        serde_json::json!({"code":"SEND_PREFLIGHT","reason":"not_member","message":42}),
        serde_json::json!({"code":"SEND_PREFLIGHT","reason":"future","message":TOKEN}),
        serde_json::json!({"code":"UNKNOWN","message":TOKEN}),
        serde_json::json!({"code":TOKEN,"message":TOKEN}),
        serde_json::json!({"code":"SEND_BLOCKED","message":null}),
        serde_json::json!({"code":"API_ERROR","message":119}),
    ] {
        for status in [200, 403, 502] {
            let err = envelope_error(status, &serde_json::json!({"error":detail}));
            assert!(!err.message().contains(TOKEN));
            assert_ne!(err.code, "SEND_PREFLIGHT");
            assert_ne!(err.code, "API_ERROR");
        }
    }
    for (status, code, reason, message) in [
        (401, "API_ERROR", "", "119 blocked"),
        (503, "API_ERROR", "", "119 blocked"),
        (502, "SEND_PREFLIGHT", "group_locked", "refusal"),
        (400, "SEND_BLOCKED", "", "refusal"),
    ] {
        let env = serde_json::json!({"error":{"code":code,"reason":reason,"message":message}});
        assert_ne!(
            envelope_error(status, &env).message(),
            message,
            "status-qualified override"
        );
    }
}

fn manifest_fitness(verdict: &str, fitness_json: &str) -> String {
    format!(
        "{{\"ok\":true,\"data\":{{\"format\":\"zrust-bus-manifest/1\",\"contracts\":{{\"envelope\":1,\"cursor\":\"packaged/1\"}},\"verdict\":\"{}\",\"fitness\":{}}}}}",
        verdict, fitness_json
    )
}

fn manifest(verdict: &str) -> String {
    format!(
        "{{\"ok\":true,\"data\":{{\"format\":\"zrust-bus-manifest/1\",\"contracts\":{{\"envelope\":1,\"cursor\":\"packaged/1\"}},\"verdict\":\"{}\"}}}}",
        verdict
    )
}

fn fit_outcome() -> PreflightOutcome {
    PreflightOutcome {
        verdict: "fit".to_string(),
        issues: Vec::new(),
        warning: None,
        node_version: None,
    }
}

#[test]
fn manifest_version_is_read_only_optional_string_data() {
    for body in [r#"{}"#, r#"{"node":{"version":7}}"#, r#"{"node":{"version":""}}"#, r#"{"node":{"version":"  "}}"#] {
        let value: serde_json::Value = serde_json::from_str(body).unwrap();
        let version = super::manifest_node_version(&value);
        assert!(crate::node_metadata::usable_version(version.as_deref()).is_none());
    }
    let value = serde_json::json!({"node":{"version":"0.28.0"}});
    assert_eq!(super::manifest_node_version(&value).as_deref(), Some("0.28.0"));
}

fn event_json(
    account: &str,
    conv: &str,
    id: &str,
    route: &str,
    origin: &str,
    is_self: bool,
    text: &str,
) -> String {
    serde_json::json!({
        "v": 1, "account": account, "type": "message", "tier": "A",
        "ts": 1700000000000i64, "origin": origin,
        "thread": {"conv_id": conv, "name": "same-display-name"},
        "payload": {"thread": route, "is_self": is_self,
            "msg": {"msgId": id, "dName": "Sender", "uidFrom": "sender-id", "content": text}}
    })
    .to_string()
}

fn frame(cursor: &str, data: &str) -> String {
    format!("id: {}\ndata: {}\n\n", cursor, data)
}

// ---------- FIELDS regression fixtures ----------

#[test]
fn fields_error_allowlist_exact_messages_and_token_boundaries() {
    for status in [200, 403] {
        for (code, reason) in [
            ("SEND_PREFLIGHT", "group_locked"),
            ("SEND_PREFLIGHT", "not_member"),
            ("SEND_BLOCKED", "future_reason"),
        ] {
            let message = "  Nhóm từ chối gửi — nguyên văn.\n";
            let env = serde_json::json!({"ok":false,"error":{
                "code":code,"reason":reason,"message":message}});
            let e = envelope_error(status, &env);
            assert_eq!(e.message(), message);
            assert_eq!(e.code, code);
            assert_eq!(e.status, status);
            assert!(!e.transient);
        }
    }
    // The node wrapper uses a literal space, not arbitrary token whitespace.
    for message in ["119", "119 Câu fixture có dấu"] {
        let env = serde_json::json!({"error":{"code":"API_ERROR","message":message}});
        let e = envelope_error(502, &env);
        assert_eq!(e.message(), message, "exact 119 token: {message:?}");
        assert_eq!(e.code, "API_ERROR");
        assert!(!e.transient);
    }
    for (status, code, message) in [
        (502, "API_ERROR", "1190 not 119"),
        (502, "API_ERROR", "1119 not 119"),
        (502, "API_ERROR", "120 mentions 119"),
        (502, "API_ERROR", " 119 not a leading token"),
        (502, "API_ERROR", "119\tCâu fixture"),
        (502, "API_ERROR", "119\nCâu fixture"),
        (500, "API_ERROR", "119 wrong HTTP status"),
        (502, "UNKNOWN", "119 secret body"),
    ] {
        let env = serde_json::json!({"error":{"code":code,"message":message}});
        let e = envelope_error(status, &env);
        assert_ne!(e.message(), message);
        assert_eq!(e.transient, (500..=599).contains(&status));
    }
    for message in [
        Value::Null,
        serde_json::json!(4),
        serde_json::json!(""),
        serde_json::json!(" \n\t"),
    ] {
        for code in ["SEND_PREFLIGHT", "SEND_BLOCKED"] {
            let e = envelope_error(
                403,
                &serde_json::json!({"error":{
                "code":code,"reason":"group_locked","message":message}}),
            );
            assert!(!e.message().trim().is_empty(), "meaningful fallback");
            assert!(!e.transient);
        }
    }
}

#[test]
fn fields_http_refusals_stop_and_explicit_retry_reuses_payload() {
    for quoted in [false, true] {
        for (status, code, reason, message) in [
            (
                403,
                "SEND_PREFLIGHT",
                "group_locked",
                "Nhóm chỉ cho phép chủ/phó nhóm gửi tin",
            ),
            (
                403,
                "SEND_PREFLIGHT",
                "not_member",
                "Tài khoản không còn là thành viên nhóm",
            ),
            (403, "SEND_BLOCKED", "", "  Chính sách từ chối nguyên văn  "),
            (
                200,
                "SEND_PREFLIGHT",
                "not_member",
                "Từ chối trong ok=false",
            ),
            (200, "SEND_BLOCKED", "", "Bị chặn trong ok=false"),
            (
                502,
                "API_ERROR",
                "",
                "119 Câu fixture tổng hợp, không phải Zalo live",
            ),
        ] {
            let server = start_server(Arc::new(move |_, stream| {
                respond_json(
                    stream,
                    status,
                    &serde_json::json!({"ok":false,"error":{
                    "code":code,"reason":reason,"message":message}})
                    .to_string(),
                );
            }));
            let s = test_session(&server.url, &temp_dir("fields-refusal"));
            *s.verdict.lock().unwrap() = Some(fit_outcome());
            let m = act_message(&s, act_event("group"));
            let send = || {
                if quoted {
                    s.send_reply_quoted(&m, "retained draft", "retained-idem")
                } else {
                    s.send_reply(&m, "retained draft", "retained-idem")
                }
            };
            let e = send().unwrap_err();
            assert_eq!(e.message(), message);
            assert_eq!(e.code, code);
            assert_eq!(e.status, status);
            assert!(!e.transient);
            assert_eq!(server.requests.lock().unwrap().len(), 1, "no auto retry");
            send().unwrap_err(); // explicit user retry
            let reqs = server.requests.lock().unwrap();
            assert_eq!(reqs.len(), 2);
            assert_eq!(reqs[0].body, reqs[1].body);
            let body: Value = serde_json::from_slice(&reqs[1].body).unwrap();
            assert_eq!(body["text"], "retained draft");
            assert_eq!(body["idem"], "retained-idem");
            assert_eq!(body.get("quote").is_some(), quoted);
        }
    }
}

// ---------- fake server ----------

#[derive(Clone, Debug)]
#[allow(dead_code)] // `method` is recorded for debugging failing tests
struct Recorded {
    method: String,
    target: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Recorded {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
    fn path(&self) -> &str {
        self.target.split('?').next().unwrap_or("")
    }
    fn query(&self, key: &str) -> Option<String> {
        let q = self.target.split('?').nth(1)?;
        for pair in q.split('&') {
            let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
            if query_unescape(k) == key {
                return Some(query_unescape(v));
            }
        }
        None
    }
}

fn query_unescape(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < bytes.len() => {
                let h = (bytes[i + 1] as char).to_digit(16);
                let l = (bytes[i + 2] as char).to_digit(16);
                if let (Some(h), Some(l)) = (h, l) {
                    out.push((h * 16 + l) as u8);
                    i += 2;
                } else {
                    out.push(bytes[i]);
                }
            }
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

type Handler = Arc<dyn Fn(&Recorded, &mut TcpStream) + Send + Sync>;

struct TestServer {
    url: String,
    requests: Arc<Mutex<Vec<Recorded>>>,
    accepts: Arc<AtomicUsize>,
}

fn read_request(stream: &mut TcpStream) -> Option<Recorded> {
    let mut buf: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 8192];
    let head_end;
    loop {
        if let Some(pos) = find_subslice(&buf, b"\r\n\r\n") {
            head_end = pos + 4;
            break;
        }
        match stream.read(&mut chunk) {
            Ok(0) => return None,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
            Err(_) => return None,
        }
        if buf.len() > 1 << 20 {
            return None;
        }
    }
    let head = String::from_utf8_lossy(&buf[..head_end]).into_owned();
    let mut lines = head.lines();
    let start = lines.next()?;
    let mut parts = start.splitn(3, ' ');
    let method = parts.next()?.to_string();
    let target = parts.next()?.to_string();
    let mut headers = Vec::new();
    let mut content_length = 0usize;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            let (k, v) = (k.trim().to_string(), v.trim().to_string());
            if k.eq_ignore_ascii_case("content-length") {
                content_length = v.parse().unwrap_or(0);
            }
            headers.push((k, v));
        }
    }
    let mut body = buf[head_end..].to_vec();
    while body.len() < content_length {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => body.extend_from_slice(&chunk[..n]),
            Err(_) => break,
        }
    }
    body.truncate(content_length);
    Some(Recorded {
        method,
        target,
        headers,
        body,
    })
}

fn find_subslice(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

fn start_server(handler: Handler) -> TestServer {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let requests: Arc<Mutex<Vec<Recorded>>> = Arc::new(Mutex::new(Vec::new()));
    let accepts = Arc::new(AtomicUsize::new(0));
    let reqs = requests.clone();
    let acc = accepts.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            match stream {
                Ok(mut s) => {
                    acc.fetch_add(1, Ordering::SeqCst);
                    let h = handler.clone();
                    let rq = reqs.clone();
                    std::thread::spawn(move || {
                        let _ = s.set_read_timeout(Some(Duration::from_secs(10)));
                        if let Some(rec) = read_request(&mut s) {
                            rq.lock().unwrap().push(rec.clone());
                            h(&rec, &mut s);
                        }
                    });
                }
                Err(_) => break,
            }
        }
    });
    TestServer {
        url: format!("http://127.0.0.1:{}", port),
        requests,
        accepts,
    }
}

fn write_all(stream: &mut TcpStream, data: &[u8]) {
    let _ = stream.write_all(data);
    let _ = stream.flush();
}

fn respond(stream: &mut TcpStream, status: u16, headers: &[(&str, &str)], body: &[u8]) {
    let mut head = format!("HTTP/1.1 {} X\r\n", status);
    for (k, v) in headers {
        head.push_str(&format!("{}: {}\r\n", k, v));
    }
    head.push_str(&format!("Content-Length: {}\r\n\r\n", body.len()));
    write_all(stream, head.as_bytes());
    write_all(stream, body);
}

fn respond_json(stream: &mut TcpStream, status: u16, body: &str) {
    respond(
        stream,
        status,
        &[("Content-Type", "application/json")],
        body.as_bytes(),
    );
}

fn sse_headers(stream: &mut TcpStream, content_type: &str) {
    write_all(
        stream,
        format!(
            "HTTP/1.1 200 OK\r\nContent-Type: {}\r\nTransfer-Encoding: chunked\r\n\r\n",
            content_type
        )
        .as_bytes(),
    );
}

fn write_chunk(stream: &mut TcpStream, data: &[u8]) {
    write_all(stream, format!("{:x}\r\n", data.len()).as_bytes());
    write_all(stream, data);
    write_all(stream, b"\r\n");
}

fn end_chunks(stream: &mut TcpStream) {
    write_all(stream, b"0\r\n\r\n");
}

// ---------- session helpers ----------

static DIR_SEQ: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(tag: &str) -> PathBuf {
    let n = DIR_SEQ.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "zrust-notify-cpui-test-{}-{}-{}",
        std::process::id(),
        tag,
        n
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn fetch_conversations_paginates_and_maps_404_to_endpoint_missing() {
    let handler: Handler = Arc::new(|rec: &Recorded, s: &mut TcpStream| {
        if rec.target.contains("cursor=c2") {
            respond_json(
                s,
                200,
                r#"{"ok":true,"data":{"items":[{"conv_id":"b","thread":"group","name":"B"}],"next_cursor":null}}"#,
            );
        } else if rec.target.contains("/conversations") {
            respond_json(
                s,
                200,
                r#"{"ok":true,"data":{"items":[{"conv_id":"a","thread":"user","name":"A","avatar_url":null,"can_reply":null,"last_message":null,"unread_count":null}],"next_cursor":"c2"}}"#,
            );
        } else {
            respond_json(
                s,
                404,
                r#"{"ok":false,"error":{"code":"NOT_FOUND","message":"nope"}}"#,
            );
        }
    });
    let server = start_server(handler);
    let dir = temp_dir("contacts-fetch");
    let s = test_session_opts(
        Options {
            node_url: server.url.clone(),
            token: TOKEN.to_string(),
            account: "work".into(),
            thread: String::new(),
            trust_private_http: false,
            client_id: String::new(),
        },
        &dir,
    );

    let p1 = s.fetch_conversations(None).expect("page 1");
    assert_eq!(p1.items.len(), 1);
    assert_eq!(p1.items[0].conv_id, "a");
    assert_eq!(p1.items[0].can_reply, None);
    assert_eq!(p1.next_cursor.as_deref(), Some("c2"));

    let p2 = s.fetch_conversations(Some("c2")).expect("page 2");
    assert_eq!(p2.items[0].conv_id, "b");
    assert_eq!(p2.next_cursor, None);

    let reqs = server.requests.lock().unwrap();
    assert!(
        reqs[0]
            .target
            .contains("/v1/accounts/work/conversations?limit=100"),
        "first page target: {}",
        reqs[0].target
    );
    assert!(
        !reqs[0].target.contains("cursor="),
        "first page must omit cursor: {}",
        reqs[0].target
    );
    assert!(
        reqs[1].target.contains("cursor=c2&limit=100"),
        "sorted query: {}",
        reqs[1].target
    );
    assert!(reqs
        .iter()
        .all(|r| r.header("Authorization") == Some(format!("Bearer {TOKEN}").as_str())));
    drop(reqs);

    // 404 -> engine error carries the status; classify -> EndpointMissing.
    let missing: Handler = Arc::new(|_rec: &Recorded, s: &mut TcpStream| {
        respond_json(
            s,
            404,
            r#"{"ok":false,"error":{"code":"NOT_FOUND","message":"nope"}}"#,
        );
    });
    let server2 = start_server(missing);
    let s2 = test_session_opts(
        Options {
            node_url: server2.url.clone(),
            token: TOKEN.to_string(),
            account: "work".into(),
            thread: String::new(),
            trust_private_http: false,
            client_id: String::new(),
        },
        &temp_dir("contacts-fetch-404"),
    );
    let err = s2.fetch_conversations(None).expect_err("404 must error");
    assert_eq!(err.status, 404);
    assert_eq!(
        crate::contacts::classify_fetch_error(err.status, &err.code, err.transient),
        crate::contacts::LoadErrorKind::EndpointMissing
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn fetch_conversations_falls_back_to_legacy_route_on_404_and_501() {
    for status in [404u16, 501u16] {
        let handler: Handler = Arc::new(move |rec: &Recorded, s: &mut TcpStream| {
            if rec.target.contains("/v1/accounts/") {
                respond_json(
                    s,
                    status,
                    r#"{"ok":false,"error":{"code":"NOT_FOUND","message":"route không tồn tại"}}"#,
                );
            } else if rec.target.contains("/v1/conversations?account=work") {
                respond_json(
                    s,
                    200,
                    r#"{"ok":true,"data":{"conversations":[
                        {"conv_id":"g1","is_group":true,"last_text":"Xin chào","last_ts":1797656504874,"num_msg":12,"title":"Nhóm Dự án"},
                        {"conv_id":"u1","is_group":false,"last_text":"","last_ts":1797656000000,"num_msg":3,"title":"Lan Ngọc"}
                    ]}}"#,
                );
            } else {
                respond_json(s, 500, r#"{"ok":false,"error":{"code":"BAD","message":"unexpected"}}"#);
            }
        });
        let server = start_server(handler);
        let s = test_session_opts(
            Options {
                node_url: server.url.clone(),
                token: TOKEN.to_string(),
                account: "work".into(),
                thread: String::new(),
                trust_private_http: false,
            client_id: String::new(),
            },
            &temp_dir("contacts-fallback"),
        );
        let p = s.fetch_conversations(None).expect("legacy fallback page");
        assert_eq!(p.next_cursor, None);
        assert_eq!(p.items.len(), 2);
        assert_eq!(p.items[0].name, "Nhóm Dự án");
        assert!(p.items[0].is_group);
        assert_eq!(p.items[0].last_text.as_deref(), Some("Xin chào"));
        assert_eq!(p.items[0].last_ts, Some(1797656504874));
        assert_eq!(p.items[0].can_reply, None);
        assert_eq!(p.items[0].avatar_url, None);
        assert_eq!(p.items[0].unread_count, None);
        assert_eq!(p.items[1].conv_id, "u1");
        assert_eq!(p.items[1].name, "Lan Ngọc");
        let reqs = server.requests.lock().unwrap();
        assert_eq!(reqs.len(), 2, "new route tried first, then legacy once");
        assert!(reqs[0].target.contains("/v1/accounts/work/conversations"), "{}", reqs[0].target);
        assert!(
            reqs[1].target.contains("/v1/conversations?account=work"),
            "legacy target: {}",
            reqs[1].target
        );
        assert!(reqs
            .iter()
            .all(|r| r.header("Authorization") == Some(format!("Bearer {TOKEN}").as_str())));
    }
    // Both routes missing -> the error still surfaces as 404 (EndpointMissing).
    let both_missing: Handler = Arc::new(|_rec: &Recorded, s: &mut TcpStream| {
        respond_json(
            s,
            404,
            r#"{"ok":false,"error":{"code":"NOT_FOUND","message":"route không tồn tại"}}"#,
        );
    });
    let server = start_server(both_missing);
    let s = test_session_opts(
        Options {
            node_url: server.url.clone(),
            token: TOKEN.to_string(),
            account: "work".into(),
            thread: String::new(),
            trust_private_http: false,
            client_id: String::new(),
        },
        &temp_dir("contacts-fallback-404"),
    );
    let err = s.fetch_conversations(None).expect_err("both routes 404 must error");
    assert_eq!(err.status, 404);
    assert_eq!(
        crate::contacts::classify_fetch_error(err.status, &err.code, err.transient),
        crate::contacts::LoadErrorKind::EndpointMissing
    );
    let reqs = server.requests.lock().unwrap();
    assert_eq!(reqs.len(), 2, "new route, then legacy fallback");
    drop(reqs);
}

fn test_session(node_url: &str, dir: &Path) -> Session {
    test_session_opts(
        Options {
            node_url: node_url.to_string(),
            token: TOKEN.to_string(),
            account: String::new(),
            thread: String::new(),
            trust_private_http: false,
            client_id: String::new(),
        },
        dir,
    )
}

/// Drive `run` on a node that is expected to really block: capture the
/// blocked status message and cancel the run there (the retry itself is
/// covered by the backoff tests). Returns the captured statuses.
fn run_until_blocked(s: &Arc<Session>) -> Vec<String> {
    let statuses: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let st = statuses.clone();
    let sc = s.clone();
    let on_status = move |v: &str| {
        st.lock().unwrap().push(v.to_string());
        sc.cancel_run();
    };
    let mut on_msg = |_m: Message| -> Result<(), Error> { Ok(()) };
    s.run(&mut on_msg, Some(&on_status), None, None)
        .expect("blocked node keeps retrying in the background; run ends on cancel");
    let out = statuses.lock().unwrap().clone();
    out
}

fn test_session_opts(opts: Options, dir: &Path) -> Session {
    let s = Session::new(opts, dir).expect("session");
    *s.wait_fn.lock().unwrap() = Box::new(|closed: &AtomicBool, _d: Duration| {
        if closed.load(Ordering::SeqCst) {
            Err(())
        } else {
            Ok(())
        }
    });
    *s.jitter_fn.lock().unwrap() = Box::new(|d| d);
    s
}

fn error_code(err: &Error, want: &str) {
    assert_eq!(err.code, want, "error={:?}", err);
    assert!(
        !err.to_string().contains(TOKEN),
        "token exposed in error: {}",
        err
    );
}

fn no_status(_: &str) {}

fn no_health(_: HealthUpdate) {}

fn no_login(_: LoginUpdate) {}

// ---------- tests ----------

#[test]
fn url_trust_and_token_validation() {
    let cases: Vec<(&str, bool, bool)> = vec![
        ("https://example.test/a/prefix", false, true),
        ("http://127.0.0.1:8790/prefix", false, true),
        ("http://[::1]:8790/", false, true),
        ("http://localhost:8790", false, true),
        ("http://192.168.10.3:8790", false, false),
        ("http://192.168.10.3:8790", true, true),
        ("http://8.8.8.8", true, false),
        ("http://node.example.test", false, false),
        ("http://100.100.10.2:8790", false, false),
        ("http://100.100.10.2:8790", true, true),
        ("ftp://localhost", false, false),
        ("https://user:pass@example.test", false, false),
        ("https://example.test?token=x", false, false),
        ("https://example.test?", false, false),
        ("https://example.test#", false, false),
        ("https://example.test/#secret", false, false),
        ("https://example.test:bad", false, false),
        ("https://", false, false),
    ];
    for (url, trust, ok) in cases {
        let dir = temp_dir("url");
        let res = Session::new(
            Options {
                node_url: url.to_string(),
                token: TOKEN.to_string(),
                trust_private_http: trust,
            client_id: String::new(),
                ..Default::default()
            },
            &dir,
        );
        assert_eq!(
            res.is_ok(),
            ok,
            "url={} trust={} err={:?}",
            url,
            trust,
            res.err()
        );
        if let Ok(s) = res {
            s.close();
        }
    }
    for token in ["", "has spaces", "line\nbreak", "tab\t"] {
        let dir = temp_dir("tok");
        let err = Session::new(
            Options {
                node_url: "https://example.test".to_string(),
                token: token.to_string(),
                ..Default::default()
            },
            &dir,
        )
        .err()
        .expect("token must be rejected");
        error_code(&err, "CONFIG");
    }
}

#[test]
fn preflight_mandatory_and_contract_failures() {
    let cases: Vec<(&str, String, &str)> = vec![
        ("unknown", manifest("future"), "INCOMPATIBLE"),
        (
            "wrong-format",
            manifest("fit").replace("zrust-bus-manifest/1", "old"),
            "INCOMPATIBLE",
        ),
        (
            "wrong-envelope",
            manifest("fit").replace("\"envelope\":1", "\"envelope\":2"),
            "INCOMPATIBLE",
        ),
        (
            "numeric-cursor",
            manifest("fit").replace("packaged/1", "numeric"),
            "INCOMPATIBLE",
        ),
        ("bad-json", "{bad".to_string(), "PROTOCOL"),
        ("missing-envelope", "{\"data\":{}}".to_string(), "PROTOCOL"),
    ];
    for (name, body, code) in cases {
        let calls = Arc::new(AtomicUsize::new(0));
        let c = calls.clone();
        let b = body.clone();
        let server = start_server(Arc::new(move |rec: &Recorded, stream: &mut TcpStream| {
            c.fetch_add(1, Ordering::SeqCst);
            assert_eq!(rec.path(), "/prefix/v1/bus/status", "case {}", name);
            respond_json(stream, 200, &b);
        }));
        let dir = temp_dir("pre");
        let s = Arc::new(test_session(&format!("{}/prefix", server.url), &dir));
        let statuses = run_until_blocked(&s);
        assert_eq!(
            calls.load(Ordering::SeqCst),
            1,
            "case {name}: one preflight, no SSE, no retry before the backoff wait"
        );
        assert_eq!(statuses.len(), 1, "case {name}: blocked status reported once");
        // Failed preflights are never cached: the re-fetch proves the code
        // and that the blocked status carries the exact preflight message.
        let err = s
            .preflight_outcome()
            .expect_err("blocked manifest must error");
        error_code(&err, code);
        assert_eq!(statuses[0], err.message(), "case {name}");
        s.close();
    }
}

#[test]
fn unfit_satellite_in_sync_fail_connects_and_events_flow() {
    let body = manifest_fitness("unfit", r#"[{"check":"satellite_in_sync","status":"fail","satellite":"cloud-bussync","account":"huunam","detail":"lag 37325440 bytes"}]"#);
    let server = start_server(Arc::new(move |rec: &Recorded, stream: &mut TcpStream| {
        match rec.path() {
            "/v1/bus/status" | "/prefix/v1/bus/status" => respond_json(stream, 200, &body),
            _ => {
                sse_headers(stream, "text/event-stream; charset=utf-8");
                write_chunk(stream, frame("c1", &event_json("acc", "g", "m", "group", "backlog", false, "hello")).as_bytes());
                end_chunks(stream);
            }
        }
    }));
    let dir = temp_dir("unfit1");
    let s = Arc::new(test_session(&server.url, &dir));
    let outcome = s.preflight_outcome().expect("unfit satellite fail must not block");
    assert_eq!(outcome.verdict, "unfit");
    assert!(outcome.blocking().is_empty());
    assert_eq!(outcome.warnings().len(), 1);
    let statuses: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let st = statuses.clone();
    let on_status = move |v: &str| st.lock().unwrap().push(v.to_string());
    let received = Arc::new(AtomicUsize::new(0));
    let rc = received.clone();
    let sc = s.clone();
    let mut on_msg = move |_m: Message| -> Result<(), Error> {
        rc.fetch_add(1, Ordering::SeqCst);
        sc.cancel_run();
        Ok(())
    };
    s.run(&mut on_msg, Some(&on_status), None, None)
        .expect("unfit satellite_in_sync fail must still connect");
    assert_eq!(received.load(Ordering::SeqCst), 1, "SSE event must flow");
    let joined = statuses.lock().unwrap().join(" | ");
    assert!(joined.contains("satellite_in_sync"), "{joined}");
    assert!(joined.contains("cloud-bussync"), "{joined}");
    assert!(joined.contains("huunam"), "{joined}");
    assert!(joined.contains("lag 37325440 bytes"), "{joined}");
    assert!(joined.contains("Đồng bộ vệ tinh"), "{joined}");
    assert!(!joined.contains("unfit bus. Ask"), "{joined}");
    assert!(!joined.contains("The node reports"), "{joined}");
    s.close();
}

#[test]
fn unfit_unknown_warning_summary_lists_heaviest_and_real_count() {
    let fit = (0..5).map(|i| format!(r#"{{"check":"check_{}","status":"fail","detail":"d{}"}}"#, i, i)).collect::<Vec<_>>().join(",");
    let body = manifest_fitness("unfit", &format!("[{fit}]"));
    let server = start_server(Arc::new(move |rec: &Recorded, stream: &mut TcpStream| {
        match rec.path() {
            "/v1/bus/status" | "/prefix/v1/bus/status" => respond_json(stream, 200, &body),
            _ => {
                sse_headers(stream, "text/event-stream; charset=utf-8");
                write_chunk(stream, frame("c1", &event_json("acc", "g", "m", "group", "backlog", false, "hello")).as_bytes());
                end_chunks(stream);
            }
        }
    }));
    let dir = temp_dir("unfit2");
    let s = Arc::new(test_session(&server.url, &dir));
    let outcome = s.preflight_outcome().expect("unknown fail checks are fail-open warnings");
    assert_eq!(outcome.verdict, "unfit");
    assert!(outcome.blocking().is_empty());
    assert_eq!(outcome.warnings().len(), 5);
    for i in 0..5 {
        let issue = outcome.issues.iter().find(|x| x.check == format!("check_{i}")).expect("full list keeps every check");
        assert_eq!(issue.detail, format!("d{i}"), "original detail kept verbatim");
        assert_eq!(issue.status, "fail");
        assert_eq!(issue.severity, IssueSeverity::Warning);
    }
    let statuses: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let st = statuses.clone();
    let on_status = move |v: &str| st.lock().unwrap().push(v.to_string());
    let sc = s.clone();
    let mut on_msg = move |_m: Message| -> Result<(), Error> {
        sc.cancel_run();
        Ok(())
    };
    s.run(&mut on_msg, Some(&on_status), None, None).expect("warnings must not block");
    let joined = statuses.lock().unwrap().join(" | ");
    assert!(joined.contains("check_0"), "{joined}");
    assert!(!joined.contains("check_3"), "summary lists only the heaviest: {joined}");
    assert!(joined.contains("(và 4 mục nữa)."), "real remaining count: {joined}");
    s.close();
}

#[test]
fn unfit_without_fitness_is_generic_vietnamese_and_connects() {
    let body = manifest("unfit");
    let server = start_server(Arc::new(move |rec: &Recorded, stream: &mut TcpStream| {
        match rec.path() {
            "/v1/bus/status" | "/prefix/v1/bus/status" => respond_json(stream, 200, &body),
            _ => {
                sse_headers(stream, "text/event-stream; charset=utf-8");
                write_chunk(stream, frame("c1", &event_json("acc", "g", "m", "group", "backlog", false, "hello")).as_bytes());
                end_chunks(stream);
            }
        }
    }));
    let dir = temp_dir("unfit3");
    let s = Arc::new(test_session(&server.url, &dir));
    let statuses: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let st = statuses.clone();
    let on_status = move |v: &str| st.lock().unwrap().push(v.to_string());
    let sc = s.clone();
    let mut on_msg = move |_m: Message| -> Result<(), Error> {
        sc.cancel_run();
        Ok(())
    };
    s.run(&mut on_msg, Some(&on_status), None, None)
        .expect("unfit without blocking issues must connect");
    let joined = statuses.lock().unwrap().join(" | ");
    assert!(joined.contains("không kèm chi tiết"), "{joined}");
    assert!(!joined.contains("Ask the node owner"), "{joined}");
    s.close();
}

#[test]
fn unknown_verdict_message_is_vietnamese() {
    let body = manifest("future");
    let server = start_server(std::sync::Arc::new(move |_rec: &Recorded, stream: &mut TcpStream| {
        respond_json(stream, 200, &body);
    }));
    let dir = temp_dir("unfit4");
    let s = Arc::new(test_session(&server.url, &dir));
    let statuses = run_until_blocked(&s);
    assert_eq!(statuses.len(), 1, "{statuses:?}");
    let err = s.preflight_outcome().expect_err("unknown verdict must fail");
    error_code(&err, "INCOMPATIBLE");
    let m = err.message().to_string();
    assert!(m.contains("không nhận diện được: future"), "{m}");
    assert!(!m.contains("unknown bus fitness"), "{m}");
    assert_eq!(statuses[0], m, "blocked status carries the preflight text");
    s.close();
}

#[test]
fn fitness_classification_table_covers_every_check() {
    use IssueSeverity::*;
    let table: &[(&str, &str, IssueSeverity)] = &[
        ("envelope_supported", "fail", Blocking),
        ("envelope_supported", "warn", Warning),
        ("satellite_in_sync", "warn", Warning),
        ("satellite_in_sync", "fail", Warning),
        ("promote_backlog", "warn", Warning),
        ("promote_backlog", "fail", Warning),
        ("log_size", "warn", Warning),
        ("log_size", "fail", Warning),
        ("guard_log_active", "warn", Warning),
        ("guard_log_active", "fail", Warning),
        ("cursor_valid", "warn", Warning),
        ("cursor_valid", "fail", Warning),
        ("account_live", "warn", Info),
        ("account_live", "fail", Info),
        ("auth_mode", "warn", Info),
        ("auth_mode", "fail", Info),
        ("legacy_break_glass", "warn", Info),
        ("legacy_break_glass", "fail", Info),
        ("future_new_check", "warn", Warning),
        ("future_new_check", "fail", Warning),
        ("custom_auth_gate", "warn", Blocking),
        ("custom_auth_gate", "fail", Blocking),
        ("my_envelope_probe", "fail", Blocking),
        ("bus_contract_v9", "warn", Blocking),
    ];
    for &(check, status, expected) in table {
        assert_eq!(classify_check(check, status), expected, "{check}/{status}");
    }
    // Issue keeps the node's original fields verbatim + Vietnamese name.
    let item = serde_json::json!({
        "check": "satellite_in_sync",
        "status": "fail",
        "satellite": "media-vault",
        "account": "huunam",
        "detail": "lag 1798577 bytes"
    });
    let issue = classify_fitness_entry(&item).expect("non-ok entry classified");
    assert_eq!(issue.severity, Warning);
    assert_eq!(issue.check, "satellite_in_sync");
    assert_eq!(issue.status, "fail");
    assert_eq!(issue.detail, "lag 1798577 bytes");
    assert_eq!(issue.satellite.as_deref(), Some("media-vault"));
    assert_eq!(issue.account.as_deref(), Some("huunam"));
    assert_eq!(issue.name_vi, "Đồng bộ vệ tinh");
    // ok entries are not issues.
    assert!(classify_fitness_entry(&serde_json::json!({"check": "log_size", "status": "ok"})).is_none());
}

#[test]
fn envelope_supported_fail_blocks_without_sse() {
    let body = manifest_fitness("unfit", r#"[{"check":"envelope_supported","status":"fail","detail":"envelope v1 unreadable"}]"#);
    let calls = Arc::new(AtomicUsize::new(0));
    let c = calls.clone();
    let server = start_server(Arc::new(move |rec: &Recorded, stream: &mut TcpStream| {
        c.fetch_add(1, Ordering::SeqCst);
        assert_eq!(rec.path(), "/v1/bus/status");
        respond_json(stream, 200, &body);
    }));
    let s = Arc::new(test_session(&server.url, &temp_dir("envfail")));
    let statuses = run_until_blocked(&s);
    assert_eq!(calls.load(Ordering::SeqCst), 1, "blocked preflight must not open SSE");
    assert_eq!(statuses.len(), 1, "{statuses:?}");
    let err = s.preflight_outcome().expect_err("envelope fail must block");
    error_code(&err, "UNFIT");
    let m = err.message().to_string();
    assert!(m.contains("Blocking"), "{m}");
    assert!(m.contains("envelope_supported"), "{m}");
    assert!(m.contains("envelope v1 unreadable"), "{m}");
    assert_eq!(statuses[0], m);
    s.close();
}

#[test]
fn unknown_check_containing_auth_blocks() {
    let body = manifest_fitness("unfit", r#"[{"check":"future_auth_probe","status":"fail","detail":"token boundary changed"}]"#);
    let calls = Arc::new(AtomicUsize::new(0));
    let c = calls.clone();
    let server = start_server(Arc::new(move |rec: &Recorded, stream: &mut TcpStream| {
        c.fetch_add(1, Ordering::SeqCst);
        assert_eq!(rec.path(), "/v1/bus/status");
        respond_json(stream, 200, &body);
    }));
    let s = Arc::new(test_session(&server.url, &temp_dir("authunknown")));
    let statuses = run_until_blocked(&s);
    assert_eq!(calls.load(Ordering::SeqCst), 1, "blocked preflight must not open SSE");
    assert_eq!(statuses.len(), 1, "{statuses:?}");
    let err = s.preflight_outcome().expect_err("auth-named unknown check must block");
    error_code(&err, "UNFIT");
    let m = err.message().to_string();
    assert!(m.contains("Blocking"), "{m}");
    assert!(m.contains("future_auth_probe"), "{m}");
    assert!(m.contains("token boundary changed"), "{m}");
    assert_eq!(statuses[0], m);
    s.close();
}

#[test]
fn unknown_check_fail_open_connects_and_events_flow() {
    let body = manifest_fitness("unfit", r#"[{"check":"future_new_check","status":"fail","detail":"node added new check"}]"#);
    let server = start_server(Arc::new(move |rec: &Recorded, stream: &mut TcpStream| {
        match rec.path() {
            "/v1/bus/status" | "/prefix/v1/bus/status" => respond_json(stream, 200, &body),
            _ => {
                sse_headers(stream, "text/event-stream; charset=utf-8");
                write_chunk(stream, frame("c1", &event_json("acc", "g", "m", "group", "backlog", false, "hello")).as_bytes());
                end_chunks(stream);
            }
        }
    }));
    let s = Arc::new(test_session(&server.url, &temp_dir("unknowncheck")));
    let statuses: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let st = statuses.clone();
    let on_status = move |v: &str| st.lock().unwrap().push(v.to_string());
    let received = Arc::new(AtomicUsize::new(0));
    let rc = received.clone();
    let sc = s.clone();
    let mut on_msg = move |_m: Message| -> Result<(), Error> {
        rc.fetch_add(1, Ordering::SeqCst);
        sc.cancel_run();
        Ok(())
    };
    s.run(&mut on_msg, Some(&on_status), None, None).expect("unknown check is fail-open warning");
    assert_eq!(received.load(Ordering::SeqCst), 1, "SSE event must flow");
    let joined = statuses.lock().unwrap().join(" | ");
    assert!(joined.contains("future_new_check"), "{joined}");
    assert!(joined.contains("node added new check"), "{joined}");
    s.close();
}

#[test]
fn merge_multiple_warnings_heavy_cursor_outranks_and_keeps_all_details() {
    let data = serde_json::json!({"fitness": [
        {"check": "satellite_in_sync", "status": "fail", "satellite": "media-vault", "detail": "lag 1798577 bytes"},
        {"check": "log_size", "status": "warn", "detail": "log 150MB"},
        {"check": "cursor_valid", "status": "fail", "satellite": "cloud-bussync", "detail": "cursor 900 > eof 800"},
    ]});
    let issues = classify_fitness(&data);
    assert_eq!(issues.len(), 3);
    let summary = warning_summary(&issues).expect("warnings");
    assert_eq!(
        summary,
        "Node báo tình trạng luồng tin đang suy giảm — Con trỏ hợp lệ (cursor_valid), vệ tinh cloud-bussync: cursor 900 > eof 800 (và 2 mục nữa)."
    );
    // Full list keeps every original detail untouched.
    assert_eq!(issues[0].detail, "lag 1798577 bytes");
    assert_eq!(issues[1].detail, "log 150MB");
    assert_eq!(issues[2].detail, "cursor 900 > eof 800");
    // Single warning: no "(và ... nữa)" suffix.
    let single = warning_summary(&issues[..1]);
    assert_eq!(
        single.as_deref(),
        Some("Node báo tình trạng luồng tin đang suy giảm — Đồng bộ vệ tinh (satellite_in_sync), vệ tinh media-vault: lag 1798577 bytes.")
    );
}

#[test]
fn info_only_connects_without_warning() {
    let body = manifest_fitness(
        "unfit",
        r#"[{"check":"account_live","status":"fail","detail":"session offline"},{"check":"auth_mode","status":"warn","detail":"compat mode"},{"check":"legacy_break_glass","status":"warn","detail":"glass enabled"}]"#,
    );
    let server = start_server(Arc::new(move |rec: &Recorded, stream: &mut TcpStream| {
        match rec.path() {
            "/v1/bus/status" | "/prefix/v1/bus/status" => respond_json(stream, 200, &body),
            _ => {
                sse_headers(stream, "text/event-stream; charset=utf-8");
                write_chunk(stream, frame("c1", &event_json("acc", "g", "m", "group", "backlog", false, "hello")).as_bytes());
                end_chunks(stream);
            }
        }
    }));
    let s = Arc::new(test_session(&server.url, &temp_dir("infoonly")));
    let outcome = s.preflight_outcome().expect("info-only must not block");
    assert!(outcome.warnings().is_empty());
    assert!(outcome.blocking().is_empty());
    assert_eq!(outcome.info().len(), 3);
    assert!(outcome.warning.is_none(), "info-only must not raise a banner warning");
    assert_eq!(outcome.info()[0].detail, "session offline");
    assert_eq!(outcome.info()[1].status, "warn");
    let statuses: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let st = statuses.clone();
    let on_status = move |v: &str| st.lock().unwrap().push(v.to_string());
    let received = Arc::new(AtomicUsize::new(0));
    let rc = received.clone();
    let sc = s.clone();
    let mut on_msg = move |_m: Message| -> Result<(), Error> {
        rc.fetch_add(1, Ordering::SeqCst);
        sc.cancel_run();
        Ok(())
    };
    s.run(&mut on_msg, Some(&on_status), None, None).expect("info-only must connect");
    assert_eq!(received.load(Ordering::SeqCst), 1, "SSE event must flow");
    let joined = statuses.lock().unwrap().join(" | ");
    assert!(!joined.contains("suy giảm"), "no warning banner text: {joined}");
    assert!(!joined.contains("unfit"), "no warning banner text: {joined}");
    assert!(joined.contains(STATUS_CONNECTED), "plain connected status: {joined}");
    s.close();
}

#[test]
fn degraded_warn_stays_visible_in_statuses_and_events_flow() {
    let body = manifest_fitness("degraded", r#"[{"check":"satellite_in_sync","status":"warn","satellite":"cloud-bussync","detail":"lag 120 bytes"},{"check":"log_size","status":"warn","detail":"log lon"}]"#);
    let server = start_server(std::sync::Arc::new(move |rec: &Recorded, stream: &mut TcpStream| {
        match rec.path() {
            "/v1/bus/status" | "/prefix/v1/bus/status" => respond_json(stream, 200, &body),
            _ => {
                sse_headers(stream, "text/event-stream; charset=utf-8");
                write_chunk(stream, frame("c1", &event_json("acc", "g", "m", "group", "backlog", false, "hello")).as_bytes());
                end_chunks(stream);
            }
        }
    }));
    let dir = temp_dir("degwarn");
    let s = std::sync::Arc::new(test_session(&server.url, &dir));
    let statuses: std::sync::Arc<std::sync::Mutex<Vec<String>>> = Default::default();
    let st = statuses.clone();
    let on_status = move |v: &str| st.lock().unwrap().push(v.to_string());
    let sc = s.clone();
    let mut on_msg = move |_m: Message| -> Result<(), Error> { sc.cancel_run(); Ok(()) };
    s.run(&mut on_msg, Some(&on_status), None, None).expect("degraded must connect");
    let joined = statuses.lock().unwrap().join(" | ");
    assert!(joined.contains("satellite_in_sync"), "warn check missing: {joined}");
    assert!(joined.contains("cloud-bussync"), "warn satellite missing: {joined}");
    assert!(joined.contains("lag 120 bytes"), "warn detail missing: {joined}");
    assert!(joined.contains("và 1 cảnh báo nữa)."), "warn count missing: {joined}");
    // The LAST connecting/connected statuses also carry the warning
    // (not overwritten away by STATUS_CONNECTING/CONNECTED alone).
    let last = statuses.lock().unwrap().iter().rev().find(|x| x.contains("kết nối") || x.contains("kết nối tới")).cloned().unwrap_or_default();
    assert!(last.contains("satellite_in_sync"), "final status lost warning: {joined}");
    s.close();
}

#[test]
fn degraded_groups_failed_cdn_and_buffered_samples_separately() {
    // Real case 2026-12-16: 19 failed are CDN load errors
    // (SIZE_MISMATCH / HTTP 400 / HTTP 404 / transport), 6 buffered
    // carry the TOO_LARGE sample. The warning must pair each group
    // with its OWN sample; TOO_LARGE must never read as the failed
    // group's sample.
    let cdn = [
        "SIZE_MISMATCH expected=102400 got=90112 ref=img-1",
        "HTTP 400 ref=img-2",
        "HTTP 404 ref=img-3",
        "transport error: connection reset by peer ref=img-4",
    ];
    let mut fitness: Vec<Value> = (0..19)
        .map(|i| {
            serde_json::json!({"check": "media_cdn_failed", "status": "warn",
                   "detail": cdn[i % cdn.len()]})
        })
        .collect();
    fitness.extend((0..6).map(|i| {
        if i == 0 {
            serde_json::json!({"check": "media_buffered", "status": "warn",
                   "detail": "TOO_LARGE size=52428800 limit=33554432 ref=img-2"})
        } else {
            serde_json::json!({"check": "media_buffered", "status": "warn",
                   "detail": format!("TOO_LARGE ref=img-b{i}")})
        }
    }));
    // Buffered first in the array on purpose: output order must not
    // let the buffered sample lead or leak into the failed group.
    fitness.rotate_left(19);
    let data = serde_json::json!({"fitness": fitness});
    let warning = degraded_warning(&data).expect("warn entries");
    assert_eq!(
        warning,
        "Node báo tình trạng luồng tin đang suy giảm — failed: media_cdn_failed: SIZE_MISMATCH expected=102400 got=90112 ref=img-1 (19 mục); buffered: media_buffered: TOO_LARGE size=52428800 limit=33554432 ref=img-2 (6 mục)."
    );
    let (failed_part, buffered_part) = warning.split_once("; buffered:").unwrap();
    assert!(failed_part.contains("SIZE_MISMATCH"), "{warning}");
    assert!(!failed_part.contains("TOO_LARGE"), "buffered sample leaked into failed group: {warning}");
    assert!(buffered_part.contains("TOO_LARGE"), "{warning}");
}

#[test]
fn degraded_group_without_own_sample_shows_count_only() {
    let data = serde_json::json!({"fitness": [
        {"check": "media_cdn_failed", "status": "warn"},
        {"check": "media_cdn_failed", "status": "warn"},
        {"check": "media_buffered", "status": "warn", "detail": "TOO_LARGE ref=img-2"},
    ]});
    let warning = degraded_warning(&data).expect("warn entries");
    assert_eq!(
        warning,
        "Node báo tình trạng luồng tin đang suy giảm — failed (2 mục, chưa có mẫu riêng); buffered: media_buffered: TOO_LARGE ref=img-2 (1 mục)."
    );
}

#[test]
fn degraded_without_group_keeps_original_wording_verbatim() {
    let data = serde_json::json!({"fitness": [
        {"check": "satellite_in_sync", "status": "warn", "satellite": "cloud-bussync", "detail": "lag 120 bytes"},
        {"check": "log_size", "status": "warn", "detail": "log lon"},
    ]});
    assert_eq!(
        degraded_warning(&data).as_deref(),
        Some("Node báo tình trạng luồng tin đang suy giảm — Đồng bộ vệ tinh (satellite_in_sync), vệ tinh cloud-bussync: lag 120 bytes (và 1 cảnh báo nữa).")
    );
}
#[test]
fn degraded_preflight_cached_and_prefix_preserved() {
    let preflights = Arc::new(AtomicUsize::new(0));
    let pf = preflights.clone();
    let server = start_server(Arc::new(move |rec: &Recorded, stream: &mut TcpStream| {
        assert_eq!(
            rec.header("Authorization"),
            Some(format!("Bearer {}", TOKEN).as_str())
        );
        assert!(!rec.target.contains(TOKEN), "token leaked into URL");
        assert_eq!(rec.header("Cookie"), None);
        match rec.path() {
            "/prefix/v1/bus/status" => {
                pf.fetch_add(1, Ordering::SeqCst);
                respond_json(stream, 200, &manifest("degraded"));
            }
            "/prefix/v1/events" => {
                assert_eq!(rec.query("account"), Some("a/b".to_string()));
                assert_eq!(rec.query("thread"), Some("name & value".to_string()));
                assert_eq!(
                    rec.query("types"),
                    Some("message,health,login_progress".to_string())
                );
                sse_headers(stream, "text/event-stream; charset=utf-8");
                write_chunk(
                    stream,
                    frame(
                        "opaque-good-1",
                        &event_json("a/b", "g", "m", "group", "backlog", false, "hello"),
                    )
                    .as_bytes(),
                );
                end_chunks(stream);
            }
            other => panic!("wrong prefix path {}", other),
        }
    }));
    let dir = temp_dir("deg");
    let s = Arc::new(test_session_opts(
        Options {
            node_url: format!("{}/prefix", server.url),
            token: TOKEN.to_string(),
            account: "a/b".to_string(),
            thread: "name & value".to_string(),
            trust_private_http: false,
            client_id: String::new(),
        },
        &dir,
    ));
    let verdict = s.preflight().expect("preflight");
    assert_eq!(verdict, "degraded");
    let statuses: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let st = statuses.clone();
    let on_status = move |v: &str| st.lock().unwrap().push(v.to_string());
    let sc = s.clone();
    let mut on_msg = move |_m: Message| -> Result<(), Error> {
        sc.cancel_run();
        Ok(())
    };
    s.run(&mut on_msg, Some(&on_status), None, None)
        .expect("run");
    assert_eq!(preflights.load(Ordering::SeqCst), 1);
    assert!(
        statuses.lock().unwrap().join(" ").contains("suy giảm"),
        "degraded status missing: {:?}",
        statuses.lock().unwrap()
    );
    s.close();
}

#[test]
fn auth_permanent_and_redirect_do_not_retry() {
    for status in [401u16, 403, 400, 404, 429, 501, 302] {
        let dest_hits = Arc::new(AtomicUsize::new(0));
        let dh = dest_hits.clone();
        let dest = start_server(Arc::new(move |_rec: &Recorded, _s: &mut TcpStream| {
            dh.fetch_add(1, Ordering::SeqCst);
        }));
        let calls = Arc::new(AtomicUsize::new(0));
        let c = calls.clone();
        let dest_url = dest.url.clone();
        let server = start_server(Arc::new(move |_rec: &Recorded, stream: &mut TcpStream| {
            c.fetch_add(1, Ordering::SeqCst);
            let body = format!(
                "{{\"ok\":false,\"error\":{{\"code\":\"{}\",\"message\":\"{}\"}}}}",
                TOKEN, TOKEN
            );
            respond(
                stream,
                status,
                &[
                    ("Location", &dest_url),
                    ("Content-Type", "application/json"),
                ],
                body.as_bytes(),
            );
        }));
        let dir = temp_dir("auth");
        let s = Arc::new(test_session(&format!("{}/prefix", server.url), &dir));
        // Blocked states now retry in the background: record the scheduled
        // wait, capture the blocked status and cancel before a second try.
        let waits: Arc<Mutex<Vec<Duration>>> = Arc::new(Mutex::new(Vec::new()));
        let ws = waits.clone();
        *s.wait_fn.lock().unwrap() = Box::new(move |_: &AtomicBool, d: Duration| {
            ws.lock().unwrap().push(d);
            Ok(())
        });
        let statuses = run_until_blocked(&s);
        assert_eq!(statuses.len(), 1, "status {status}: {statuses:?}");
        assert!(
            !statuses[0].contains(TOKEN),
            "raw error exposed for status {}",
            status
        );
        assert_eq!(calls.load(Ordering::SeqCst), 1, "status {}", status);
        assert_eq!(dest_hits.load(Ordering::SeqCst), 0, "redirect followed");
        let want = if matches!(status, 401 | 403) { 60 } else { 5 };
        assert_eq!(
            *waits.lock().unwrap(),
            vec![Duration::from_secs(want)],
            "status {status}: blocked backoff"
        );
        s.close();
    }
}

#[test]
fn streaming_invalid_unknown_self_backlog_and_restart() {
    let dir = temp_dir("stream");
    let connections = Arc::new(AtomicUsize::new(0));
    let resumed: Arc<Mutex<String>> = Arc::new(Mutex::new(String::new()));
    let conn = connections.clone();
    let res = resumed.clone();
    let first = [
        ": ping\r\n\r\n".to_string(),
        frame("opaque-1", "{malformed"),
        frame(
            "opaque-2",
            "{\"v\":1,\"account\":\"a\",\"type\":\"future\",\"tier\":\"B\",\"ts\":4,\"origin\":\"sync\",\"thread\":null,\"payload\":{}}",
        ),
        frame("opaque-3", &event_json("a", "g", "self", "group", "live", true, PRIVATE_TEXT)),
        frame("opaque-4", &event_json("a", "g", "bad-route", "future", "live", false, PRIVATE_TEXT)),
        frame("opaque-5", &event_json("a", "g", "m1", "group", "backlog", false, "Xin chào 👋")),
        frame("opaque-6", &event_json("a", "g", "m1", "group", "backlog", false, "Xin chào 👋")),
        frame("opaque-7", &event_json("b", "g", "m1", "user", "sync", false, PRIVATE_TEXT)),
    ]
    .concat();
    let server = start_server(Arc::new(move |rec: &Recorded, stream: &mut TcpStream| {
        if rec.path() == "/prefix/v1/bus/status" {
            respond_json(stream, 200, &manifest("fit"));
            return;
        }
        let n = conn.fetch_add(1, Ordering::SeqCst) + 1;
        sse_headers(stream, "text/event-stream");
        if n == 1 {
            // Drip the payload in small chunks, splitting frames and
            // multi-byte UTF-8 at arbitrary points.
            let bytes = first.as_bytes();
            let mut i = 0;
            while i < bytes.len() {
                let end = (i + 7).min(bytes.len());
                write_chunk(stream, &bytes[i..end]);
                i = end;
            }
            return; // close without the terminal chunk: EOF
        }
        *res.lock().unwrap() = rec.header("Last-Event-ID").unwrap_or("").to_string();
        write_chunk(
            stream,
            frame(
                "opaque-8",
                &event_json("a", "g", "m1", "group", "backlog", false, "Xin chào 👋"),
            )
            .as_bytes(),
        );
        write_chunk(
            stream,
            frame(
                "opaque-9",
                &event_json("b", "g", "m2", "user", "sync", false, PRIVATE_TEXT),
            )
            .as_bytes(),
        );
        end_chunks(stream);
    }));
    let s = Arc::new(test_session(&format!("{}/prefix", server.url), &dir));
    let messages: Arc<Mutex<Vec<Message>>> = Arc::new(Mutex::new(Vec::new()));
    let ms = messages.clone();
    let sc = s.clone();
    let mut on_msg = move |m: Message| -> Result<(), Error> {
        let mut g = ms.lock().unwrap();
        g.push(m);
        if g.len() == 2 {
            sc.cancel_run();
        }
        Ok(())
    };
    s.run(&mut on_msg, Some(&no_status), None, None)
        .expect("run");
    {
        let g = messages.lock().unwrap();
        assert_eq!(g.len(), 2, "messages: {:?}", *g);
        assert_eq!(g[0].text, "Xin chào 👋");
        assert!(g[0].is_group);
        assert_eq!(g[1].account, "b");
        assert!(!g[1].is_group);
    }
    s.close();
    // Second session over the same state dir: only m2 is new.
    let s2 = Arc::new(test_session(&format!("{}/prefix", server.url), &dir));
    let count = Arc::new(AtomicUsize::new(0));
    let ct = count.clone();
    let s2c = s2.clone();
    let mut on_msg2 = move |m: Message| -> Result<(), Error> {
        ct.fetch_add(1, Ordering::SeqCst);
        assert_eq!(m.message_id, "m2", "duplicate replayed");
        s2c.cancel_run();
        Ok(())
    };
    s2.run(&mut on_msg2, Some(&no_status), None, None)
        .expect("run2");
    assert_eq!(resumed.lock().unwrap().as_str(), "opaque-7");
    assert_eq!(count.load(Ordering::SeqCst), 1);
    s2.close();
    // Exactly one state artifact, free of secrets.
    let entries: Vec<_> = std::fs::read_dir(&dir).unwrap().collect();
    assert_eq!(entries.len(), 1, "state artifacts in {:?}", dir);
    for e in entries {
        let e = e.unwrap();
        let content = std::fs::read_to_string(e.path()).unwrap();
        for secret in [
            TOKEN,
            PRIVATE_TEXT,
            "Xin chào",
            "same-display-name",
            "sender-id",
        ] {
            assert!(
                !content.contains(secret) && !e.file_name().to_string_lossy().contains(secret),
                "sensitive value persisted: {}",
                secret
            );
        }
    }
}

#[test]
fn callback_failure_leaves_frame_replayable() {
    let dir = temp_dir("cb");
    let resumed: Arc<Mutex<String>> = Arc::new(Mutex::new(String::new()));
    let res = resumed.clone();
    let server = start_server(Arc::new(move |rec: &Recorded, stream: &mut TcpStream| {
        if rec.path() == "/prefix/v1/bus/status" {
            respond_json(stream, 200, &manifest("fit"));
            return;
        }
        *res.lock().unwrap() = rec.header("Last-Event-ID").unwrap_or("").to_string();
        sse_headers(stream, "text/event-stream");
        let payload = frame(
            "initial",
            "{\"v\":1,\"account\":\"a\",\"type\":\"future\",\"tier\":\"B\",\"ts\":1,\"origin\":\"live\"}",
        ) + &frame("unacked", &event_json("a", "g", "m", "group", "live", false, PRIVATE_TEXT));
        write_chunk(stream, payload.as_bytes());
        end_chunks(stream);
    }));
    let s = test_session(&format!("{}/prefix", server.url), &dir);
    let mut failing = |_m: Message| -> Result<(), Error> { Err(failure("TEST", TOKEN)) };
    let err = s
        .run(&mut failing, None, None, None)
        .expect_err("run must fail");
    error_code(&err, "DELIVERY");
    assert_eq!(s.cursor(), "initial");
    assert_eq!(s.seen_len(), 0);
    s.close();
    let s2 = Arc::new(test_session(&format!("{}/prefix", server.url), &dir));
    let s2c = s2.clone();
    let mut ok = move |_m: Message| -> Result<(), Error> {
        s2c.cancel_run();
        Ok(())
    };
    s2.run(&mut ok, None, None, None).expect("run2");
    assert_eq!(resumed.lock().unwrap().as_str(), "initial");
    assert_eq!(s2.cursor(), "unacked");
    assert_eq!(s2.seen_len(), 1);
    s2.close();
}

struct SliceSource {
    data: Vec<u8>,
    pos: usize,
    step: usize,
}

impl FrameSource for SliceSource {
    fn next_chunk(&mut self, out: &mut [u8]) -> Result<usize, RecvErr> {
        if self.pos >= self.data.len() {
            return Err(RecvErr::Eof);
        }
        let n = self.step.min(self.data.len() - self.pos).min(out.len());
        out[..n].copy_from_slice(&self.data[self.pos..self.pos + n]);
        self.pos += n;
        Ok(n)
    }
}

#[test]
fn sse_line_variants_and_incomplete_frame() {
    let data = "\u{feff}: ping\r\rid: α\rdata: bad\r\nid: safe\rdata: second\r\r".to_string()
        + "id: partial\ndata: unfinished";
    let mut source = SliceSource {
        data: data.into_bytes(),
        pos: 0,
        step: 1,
    };
    let mut seen: Vec<(String, String)> = Vec::new();
    let mut dispatch = |id: &str, data: &[u8]| -> Result<(), Error> {
        seen.push((id.to_string(), String::from_utf8_lossy(data).into_owned()));
        Ok(())
    };
    let result = read_sse(&mut source, &mut dispatch);
    assert!(matches!(result, RecvErr::Eof), "expected EOF");
    assert_eq!(seen, vec![("safe".to_string(), "bad\nsecond".to_string())]);
}

#[test]
fn resync_stops_without_advancing() {
    let server = start_server(Arc::new(move |rec: &Recorded, stream: &mut TcpStream| {
        if rec.path() == "/prefix/v1/bus/status" {
            respond_json(stream, 200, &manifest("fit"));
            return;
        }
        sse_headers(stream, "text/event-stream");
        let payload = frame(
            "before",
            "{\"v\":1,\"account\":\"a\",\"type\":\"future\",\"tier\":\"B\",\"ts\":1,\"origin\":\"live\"}",
        ) + &frame("resync-new", "{\"type\":\"resync\",\"payload\":{\"cursor\":\"new\"}}");
        write_chunk(stream, payload.as_bytes());
        end_chunks(stream);
    }));
    let dir = temp_dir("resync");
    let s = test_session(&format!("{}/prefix", server.url), &dir);
    let mut on_msg = |_m: Message| -> Result<(), Error> { Ok(()) };
    let err = s
        .run(&mut on_msg, None, None, None)
        .expect_err("run must fail");
    error_code(&err, "RESYNC_REQUIRED");
    assert_eq!(s.cursor(), "before");
    s.close();
}

#[test]
fn exact_reply_routing_idempotency_and_provenance() {
    let requests: Arc<Mutex<Vec<Recorded>>> = Arc::new(Mutex::new(Vec::new()));
    let rq = requests.clone();
    let server = start_server(Arc::new(
        move |rec: &Recorded, stream: &mut TcpStream| match rec.path() {
            "/prefix/v1/bus/status" => respond_json(stream, 200, &manifest("fit")),
            "/prefix/v1/events" => {
                sse_headers(stream, "text/event-stream");
                let payload = frame(
                    "one",
                    &event_json("account/one", "exact-g", "m1", "group", "live", false, "hi"),
                ) + &frame(
                    "two",
                    &event_json(
                        "account-two",
                        "exact-user",
                        "m2",
                        "user",
                        "live",
                        false,
                        "hi",
                    ),
                );
                write_chunk(stream, payload.as_bytes());
                end_chunks(stream);
            }
            _ => {
                let attempt = {
                    let mut g = rq.lock().unwrap();
                    g.push(rec.clone());
                    g.len()
                };
                if attempt == 1 {
                    respond_json(
                        stream,
                        502,
                        "{\"ok\":false,\"error\":{\"code\":\"TEMP\",\"message\":\"secret\"}}",
                    );
                    return;
                }
                respond_json(stream, 200, "{\"ok\":true,\"data\":{\"client_id\":\"ok\"}}");
            }
        },
    ));
    let dir = temp_dir("reply");
    let s = Arc::new(test_session(&format!("{}/prefix", server.url), &dir));
    let messages: Arc<Mutex<Vec<Message>>> = Arc::new(Mutex::new(Vec::new()));
    let ms = messages.clone();
    let sc = s.clone();
    let mut on_msg = move |m: Message| -> Result<(), Error> {
        let mut g = ms.lock().unwrap();
        g.push(m);
        if g.len() == 2 {
            sc.cancel_run();
        }
        Ok(())
    };
    s.run(&mut on_msg, None, None, None).expect("run");
    let msgs = messages.lock().unwrap().clone();
    assert_eq!(msgs.len(), 2);
    s.send_reply(&msgs[0], "reply", "same-operation")
        .expect("send 1");
    s.send_reply(&msgs[1], "reply-dm", "next-operation")
        .expect("send 2");
    {
        let g = requests.lock().unwrap();
        assert_eq!(g.len(), 3, "send requests: {}", g.len());
        assert_eq!(g[0].body, g[1].body, "retry must reuse the same body");
        let b0: Value = serde_json::from_slice(&g[0].body).unwrap();
        let b2: Value = serde_json::from_slice(&g[2].body).unwrap();
        assert_eq!(b0.get("group").and_then(|v| v.as_str()), Some("exact-g"));
        assert!(b0.get("to").is_none());
        assert_eq!(b2.get("to").and_then(|v| v.as_str()), Some("exact-user"));
        assert!(b2.get("group").is_none());
        assert!(b0.get("group_name").is_none());
        assert_eq!(g[0].path(), "/prefix/v1/accounts/account%2Fone/send");
        assert_eq!(g[2].path(), "/prefix/v1/accounts/account-two/send");
    }
    let mut changed = msgs[0].clone();
    changed.conversation_id = "imposter".to_string();
    // conversation_id is a display field; the provenance check must
    // catch the mismatch against route_conversation.
    error_code(
        &s.send_reply(&changed, "reply", "x").err().unwrap(),
        "ADDRESS",
    );
    let mut changed = msgs[0].clone();
    changed.is_group = false;
    error_code(
        &s.send_reply(&changed, "reply", "x").err().unwrap(),
        "ADDRESS",
    );
    let reconstructed = Message::display_only(
        &msgs[0].account,
        &msgs[0].conversation_id,
        "",
        "",
        "",
        "",
        true,
        0,
    );
    error_code(
        &s.send_reply(&reconstructed, "reply", "x").err().unwrap(),
        "ADDRESS",
    );
    assert_eq!(
        requests.lock().unwrap().len(),
        3,
        "invalid address reached server"
    );
    s.close();
}

#[test]
fn send_network_retry_same_operation_and_bounded() {
    // The handler records the request, then drops the connection
    // without a response: a transient network failure per attempt.
    let server = start_server(Arc::new(move |_rec: &Recorded, _s: &mut TcpStream| {}));
    let dir = temp_dir("sendnet");
    let s = test_session(&server.url, &dir);
    *s.verdict.lock().unwrap() = Some(fit_outcome());
    let m = Message::incoming(
        "a".to_string(),
        "u".to_string(),
        "Name".to_string(),
        false,
        "Sender".to_string(),
        "hi".to_string(),
        "m1".to_string(),
        0,
        "user".to_string(),
        "a".to_string(),
        "u".to_string(),
        s.namespace.clone(),
    );
    let err = s
        .send_reply(&m, "reply", "same-idem")
        .expect_err("send must fail");
    error_code(&err, "NETWORK");
    assert!(err.transient);
    // Wait for all four attempts to land.
    let deadline = Instant::now() + Duration::from_secs(5);
    while server.requests.lock().unwrap().len() < MAX_SEND_ATTEMPTS && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    let g = server.requests.lock().unwrap();
    assert_eq!(g.len(), MAX_SEND_ATTEMPTS, "attempts");
    for r in g.iter() {
        assert_eq!(r.body, g[0].body, "retry changed the body");
    }
    drop(g);
    s.close();
}

#[test]
fn send_permanent_and_cancellation() {
    for status in [400u16, 401, 403, 404, 409, 429, 501] {
        let calls = Arc::new(AtomicUsize::new(0));
        let c = calls.clone();
        let server = start_server(Arc::new(move |_rec: &Recorded, stream: &mut TcpStream| {
            c.fetch_add(1, Ordering::SeqCst);
            let body = format!(
                "{{\"ok\":false,\"error\":{{\"code\":\"UNTRUSTED\",\"message\":\"{}\"}}}}",
                TOKEN
            );
            respond_json(stream, status, &body);
        }));
        let dir = temp_dir("sendperm");
        let s = test_session(&server.url, &dir);
        *s.verdict.lock().unwrap() = Some(fit_outcome());
        let m = Message::incoming(
            "a".to_string(),
            "u".to_string(),
            "Name".to_string(),
            false,
            "Sender".to_string(),
            "hi".to_string(),
            "m1".to_string(),
            0,
            "user".to_string(),
            "a".to_string(),
            "u".to_string(),
            s.namespace.clone(),
        );
        let err = s
            .send_reply(&m, "reply", "operation")
            .expect_err("send must fail");
        assert!(!err.transient, "status {} gave transient {:?}", status, err);
        assert_eq!(calls.load(Ordering::SeqCst), 1, "status {}", status);
        s.close();
        let err = s
            .send_reply(&m, "reply", "operation")
            .expect_err("cancelled send");
        assert!(err.is_cancelled(), "expected cancellation, got {:?}", err);
    }
}

#[test]
fn backoff_bound_stability_and_cancel() {
    // Part 1: immediate drops retry beyond the former eight-retry limit,
    // with bounded jittered delays, until the fake wait observes cancellation.
    let server = start_server(Arc::new(move |_rec: &Recorded, _s: &mut TcpStream| {}));
    let dir = temp_dir("backoff");
    let s = test_session(&server.url, &dir);
    *s.verdict.lock().unwrap() = Some(fit_outcome());
    let delays: Arc<Mutex<Vec<Duration>>> = Arc::new(Mutex::new(Vec::new()));
    let dl = delays.clone();
    *s.wait_fn.lock().unwrap() = Box::new(move |cancelled: &AtomicBool, d: Duration| {
        let mut delays = dl.lock().unwrap();
        delays.push(d);
        if delays.len() == 12 {
            cancelled.store(true, Ordering::SeqCst);
        }
        if cancelled.load(Ordering::SeqCst) {
            Err(())
        } else {
            Ok(())
        }
    });
    let mut on_msg = |_m: Message| -> Result<(), Error> { Ok(()) };
    s.run(&mut on_msg, None, None, None)
        .expect("cancelled retries are Ok");
    assert_eq!(server.accepts.load(Ordering::SeqCst), 12, "attempts");
    let recorded = delays.lock().unwrap();
    assert_eq!(recorded.len(), 12);
    for (attempt, &delay) in recorded.iter().enumerate() {
        let base = Duration::from_secs((1u64 << attempt.min(5)).min(30));
        assert!(
            delay >= base && delay <= (base + base / 4).min(Duration::from_secs(30)),
            "attempt {attempt}: delay {delay:?} outside jitter/cap bounds"
        );
    }
    drop(recorded);
    // Cancelled before start: a clean Ok.
    s.cancel_run();
    let mut on_msg = |_m: Message| -> Result<(), Error> { Ok(()) };
    s.run(&mut on_msg, None, None, None)
        .expect("cancelled run is Ok");
    s.close();

    // Part 2: a 60 s-stable connection resets the backoff.
    let clock = Arc::new(Mutex::new(Instant::now()));
    let events_seen = Arc::new(AtomicUsize::new(0));
    let ck = clock.clone();
    let es = events_seen.clone();
    let server2 = start_server(Arc::new(move |rec: &Recorded, stream: &mut TcpStream| {
        if rec.path() == "/v1/bus/status" {
            respond_json(stream, 200, &manifest("fit"));
            return;
        }
        let n = es.fetch_add(1, Ordering::SeqCst) + 1;
        if n == 2 {
            // A connection that stays up 60 s of session time, then
            // EOF. The headers go out first so the client stamps its
            // connect time before the fake clock advances.
            sse_headers(stream, "text/event-stream");
            std::thread::sleep(Duration::from_millis(50));
            *ck.lock().unwrap() += Duration::from_secs(60);
            end_chunks(stream);
        }
        // n == 1 and n == 3 drop immediately.
    }));
    let dir2 = temp_dir("backoff2");
    let s2 = Arc::new(test_session(&server2.url, &dir2));
    *s2.verdict.lock().unwrap() = Some(fit_outcome());
    let ck2 = clock.clone();
    *s2.now_fn.lock().unwrap() = Box::new(move || *ck2.lock().unwrap());
    let delays2: Arc<Mutex<Vec<Duration>>> = Arc::new(Mutex::new(Vec::new()));
    let dl2 = delays2.clone();
    let s2w = s2.clone();
    *s2.wait_fn.lock().unwrap() = Box::new(move |_closed: &AtomicBool, d: Duration| {
        let mut g = dl2.lock().unwrap();
        g.push(d);
        if g.len() == 3 {
            drop(g);
            s2w.close();
            return Err(());
        }
        Ok(())
    });
    let mut on_msg = |_m: Message| -> Result<(), Error> { Ok(()) };
    s2.run(&mut on_msg, None, None, None)
        .expect("stability run");
    let recorded = delays2.lock().unwrap();
    assert_eq!(recorded.len(), 3);
    for (&delay, seconds) in recorded.iter().zip([1, 1, 2]) {
        let base = Duration::from_secs(seconds);
        assert!(
            delay >= base && delay <= base + base / 4,
            "stable reset: delay {delay:?} outside jitter bounds for {base:?}"
        );
    }
    drop(recorded);
    s2.close();
}

#[test]
fn cancel_active_stream_and_close() {
    let (ready_tx, ready_rx) = std::sync::mpsc::channel::<()>();
    let ready = Arc::new(Mutex::new(Some(ready_tx)));
    let rd = ready.clone();
    let server = start_server(Arc::new(move |rec: &Recorded, stream: &mut TcpStream| {
        if rec.path() == "/prefix/v1/bus/status" {
            respond_json(stream, 200, &manifest("fit"));
            return;
        }
        sse_headers(stream, "text/event-stream");
        if let Some(tx) = rd.lock().unwrap().take() {
            let _ = tx.send(());
        }
        // Hold the stream open until the client goes away.
        let mut byte = [0u8; 1];
        let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
        loop {
            match stream.read(&mut byte) {
                Ok(0) | Err(_) => break,
                Ok(_) => continue,
            }
        }
    }));
    let dir = temp_dir("cancel");
    let s = Arc::new(test_session(&format!("{}/prefix", server.url), &dir));
    let (done_tx, done_rx) = std::sync::mpsc::channel::<Result<(), Error>>();
    let sc = s.clone();
    std::thread::spawn(move || {
        let mut on_msg = |_m: Message| -> Result<(), Error> { Ok(()) };
        let _ = done_tx.send(sc.run(&mut on_msg, None, None, None));
    });
    ready_rx
        .recv_timeout(Duration::from_secs(3))
        .expect("stream not ready");
    s.close();
    s.close();
    let result = done_rx
        .recv_timeout(Duration::from_secs(3))
        .expect("Close did not cancel Run");
    assert!(result.is_ok(), "run result: {:?}", result.err());
    let err = s.preflight().expect_err("preflight after close");
    error_code(&err, "CLOSED");
}

#[test]
fn state_namespaces_and_corruption() {
    let dir = temp_dir("state");
    let a = test_session("https://example.test/prefix", &dir);
    a.acknowledge("opaque-good", &hash_fields(&["a", "c", "m"]))
        .expect("ack");
    for opts in [
        Options {
            node_url: "https://other.test/prefix".to_string(),
            token: TOKEN.to_string(),
            ..Default::default()
        },
        Options {
            node_url: "https://example.test/prefix".to_string(),
            token: format!("{}-other", TOKEN),
            ..Default::default()
        },
        Options {
            node_url: "https://example.test/prefix".to_string(),
            token: TOKEN.to_string(),
            account: "a".to_string(),
            ..Default::default()
        },
        Options {
            node_url: "https://example.test/other".to_string(),
            token: TOKEN.to_string(),
            ..Default::default()
        },
    ] {
        let b = Session::new(opts, &dir).expect("session b");
        assert_eq!(b.cursor(), "", "namespace collision");
        assert_ne!(a.state_path(), b.state_path());
        b.close();
    }
    std::fs::write(
        a.state_path(),
        "{\"version\":1,\"cursor\":\"ok\",\"seen\":{\"bad-key\":{}}}",
    )
    .unwrap();
    let err = Session::new(a_opts(), &dir).err().expect("corrupt state");
    error_code(&err, "STATE");
    a.close();
}

fn a_opts() -> Options {
    Options {
        node_url: "https://example.test/prefix".to_string(),
        token: TOKEN.to_string(),
        ..Default::default()
    }
}

#[test]
fn dedup_window_and_legacy_migration() {
    let dir = temp_dir("dedup");
    let s = test_session("https://example.test", &dir);
    {
        let mut st = s.state.lock().unwrap();
        for i in 0..DEDUP_LIMIT {
            let key = hash_fields(&[&i.to_string()]);
            st.seen.insert(key.clone());
            st.order.push(key);
        }
    }
    for i in DEDUP_LIMIT..DEDUP_LIMIT + 2 {
        s.acknowledge(&format!("c-{}", i), &hash_fields(&[&i.to_string()]))
            .expect("ack");
    }
    {
        let st = s.state.lock().unwrap();
        assert_eq!(st.seen.len(), DEDUP_LIMIT);
        assert_eq!(st.cursor, format!("c-{}", DEDUP_LIMIT + 1));
        assert!(!st.seen.contains(&hash_fields(&["0"])), "old key retained");
    }
    let size = std::fs::metadata(s.state_path()).unwrap().len();
    assert!(size <= MAX_STATE_BYTES as u64, "state too large: {}", size);
    s.close();

    // Legacy v1 migration with deterministic trimming.
    let legacy_ns = hash_fields(&[
        "https://legacy.test/",
        TOKEN,
        "",
        "",
        "types=message,health,login_progress",
    ]);
    let legacy_path = dir.join(format!("{}.json", legacy_ns));
    let mut seen = serde_json::Map::new();
    for i in 0..DEDUP_LIMIT + 10 {
        seen.insert(
            hash_fields(&[&i.to_string()]),
            Value::Object(serde_json::Map::new()),
        );
    }
    let doc = serde_json::json!({"version": 1, "cursor": "legacy-cursor", "seen": seen});
    std::fs::write(&legacy_path, serde_json::to_vec(&doc).unwrap()).unwrap();
    let migrated = test_session("https://legacy.test", &dir);
    {
        let st = migrated.state.lock().unwrap();
        assert_eq!(st.seen.len(), DEDUP_LIMIT);
        assert_eq!(st.order.len(), DEDUP_LIMIT);
        assert_eq!(st.cursor, "legacy-cursor");
    }
    migrated.acknowledge("legacy-next", "").expect("ack");
    let written: Value = serde_json::from_slice(&std::fs::read(&legacy_path).unwrap()).unwrap();
    assert_eq!(written.get("version").and_then(|v| v.as_u64()), Some(2));
    assert_eq!(
        written
            .get("order")
            .and_then(|v| v.as_array())
            .map(|a| a.len()),
        Some(DEDUP_LIMIT)
    );
    migrated.close();
}

#[test]
fn unsafe_cursor_no_persist_and_oversized_frame() {
    let dir = temp_dir("cursor");
    let s = test_session("https://example.test", &dir);
    let mut on_msg = |_m: Message| -> Result<(), Error> { Ok(()) };
    let err = s
        .handle_frame(
            &format!("echo-{}", TOKEN),
            b"{}",
            &mut on_msg,
            &no_status,
            &no_health,
            &no_login,
        )
        .expect_err("unsafe cursor");
    error_code(&err, "CURSOR");
    assert!(!s.state_path().exists(), "unsafe cursor created state");
    s.close();

    let mut source = SliceSource {
        data: format!("data: {}", "x".repeat(MAX_FRAME + 1)).into_bytes(),
        pos: 0,
        step: 8192,
    };
    let mut dispatch = |_id: &str, _data: &[u8]| -> Result<(), Error> { Ok(()) };
    match read_sse(&mut source, &mut dispatch) {
        RecvErr::Fatal(e) => error_code(&e, "FRAME_TOO_LARGE"),
        _ => panic!("expected FRAME_TOO_LARGE"),
    }
}

fn media_event(msg_type: &str, content: Value) -> String {
    serde_json::json!({
        "v": 1, "account": "a", "type": "message", "tier": "A",
        "ts": 1700000000000i64, "origin": "live",
        "thread": {"conv_id": "g", "name": "Thread"},
        "payload": {"thread": "group", "is_self": false,
            "msg": {"msgId": "m1", "dName": "Sender", "uidFrom": "sender-id",
                    "msgType": msg_type, "content": content}}
    })
    .to_string()
}

#[test]
fn incoming_mentions_preserve_multiword_names_and_validate_utf16_boundaries() {
    let text = "😀 @Nguyễn Thị An + @All + @A😀B";
    let names = ["@Nguyễn Thị An", "@All", "@A😀B"];
    let expected: Vec<_> = names
        .iter()
        .map(|name| {
            let start = text.find(name).unwrap();
            start..start + name.len()
        })
        .collect();
    let span = |range: &std::ops::Range<usize>| {
        serde_json::json!({
            "uid": "synthetic-user", "type": 0,
            "pos": text[..range.start].encode_utf16().count(),
            "len": text[range.clone()].encode_utf16().count()
        })
    };
    let last_pos = text[..expected[2].start].encode_utf16().count();
    let mut event: Value = serde_json::from_str(&event_json(
        "acct", "room", "one", "group", "live", false, text,
    ))
    .unwrap();
    event["payload"]["msg"]["mentions"] = serde_json::json!([
        span(&expected[2]), span(&expected[0]), span(&expected[1]), span(&expected[0]),
        {"pos": 1, "len": 1},
        {"pos": last_pos, "len": 3},
        {"pos": last_pos, "len": 1000},
        {"pos": -1, "len": 4},
        {"pos": "3", "len": 4},
        {"pos": 3.5, "len": 4},
        {"pos": u64::MAX, "len": 2},
        {"pos": 3, "len": u64::MAX},
        {"pos": 3, "len": 0},
        null
    ]);
    let dir = temp_dir("mentions");
    let s = test_session("https://example.test", &dir);
    let got = Arc::new(Mutex::new(Vec::new()));
    let received = got.clone();
    let mut on_msg = move |m: Message| -> Result<(), Error> {
        received.lock().unwrap().push(m);
        Ok(())
    };
    s.handle_frame(
        "mention-cursor",
        event.to_string().as_bytes(),
        &mut on_msg,
        &no_status,
        &no_health,
        &no_login,
    )
    .unwrap();
    {
        let messages = got.lock().unwrap();
        assert_eq!(
            messages.len(),
            1,
            "malformed spans must not drop the message"
        );
        assert_eq!(messages[0].text, text);
        assert_eq!(messages[0].mentions, expected);
        for (range, name) in messages[0].mentions.iter().zip(names) {
            assert_eq!(&messages[0].text[range.clone()], name);
        }
    }
    event["payload"]["msg"]["msgId"] = serde_json::json!("two");
    event["payload"]["msg"]["mentions"] = serde_json::json!({"pos": 3, "len": 4});
    s.handle_frame(
        "mention-cursor-2",
        event.to_string().as_bytes(),
        &mut on_msg,
        &no_status,
        &no_health,
        &no_login,
    )
    .unwrap();
    assert!(got.lock().unwrap()[1].mentions.is_empty());
    s.close();
}

#[test]
fn media_message_labels() {
    // Content objects mirror the real wire shapes: share.file /
    // chat.photo / chat.voice share the {action, childnumber,
    // description, href, params, thumb, title, type} key set;
    // chat.sticker carries only {catId, id, type}.
    let share = |title: &str| {
        serde_json::json!({
            "action": "share", "childnumber": 0, "description": "",
            "href": "https://example.test/media", "params": "{}",
            "thumb": "https://example.test/thumb", "title": title, "type": 0
        })
    };
    let cases: Vec<(&str, &str, Value, &str)> = vec![
        (
            "file with title",
            "share.file",
            share("Bang_ke_lam_san_tong_hop_khong_ky_moc.pdf"),
            "[File] Bang_ke_lam_san_tong_hop_khong_ky_moc.pdf",
        ),
        ("file without title", "share.file", share(""), "[File]"),
        ("photo", "chat.photo", share(""), "[Ảnh]"),
        ("video", "chat.video", share(""), "[Video]"),
        ("voice", "chat.voice", share(""), "[Tin nhắn thoại]"),
        (
            "sticker",
            "chat.sticker",
            serde_json::json!({"catId": 1, "id": 2, "type": 1}),
            "[Sticker]",
        ),
        (
            "ecard title wins",
            "chat.ecard",
            share("John Doe"),
            "John Doe",
        ),
        (
            "poll",
            "group.poll",
            serde_json::json!({"action": "", "childnumber": 0, "description": "", "href": "",
                "params": "{\"question\":\"Đi đâu cuối tuần?\"}", "thumb": "", "title": "", "type": 0}),
            "[Bình chọn]",
        ),
        (
            "unknown type empty text",
            "chat.unknown",
            serde_json::json!({}),
            "[Đính kèm]",
        ),
        (
            "photo caption wins",
            "chat.photo",
            serde_json::json!({"caption": "Ảnh chụp màn hình", "href": "https://example.test/media", "title": ""}),
            "Ảnh chụp màn hình",
        ),
        (
            "plain text unchanged",
            "chat.text",
            Value::String("Xin chào 👋".to_string()),
            "Xin chào 👋",
        ),
    ];
    for (name, msg_type, content, want) in cases {
        let dir = temp_dir("media");
        let s = test_session("https://example.test", &dir);
        let got: Arc<Mutex<Vec<Message>>> = Arc::new(Mutex::new(Vec::new()));
        let g = got.clone();
        let mut on_msg = move |m: Message| -> Result<(), Error> {
            g.lock().unwrap().push(m);
            Ok(())
        };
        let data = media_event(msg_type, content);
        s.handle_frame(
            "cursor-1",
            data.as_bytes(),
            &mut on_msg,
            &no_status,
            &no_health,
            &no_login,
        )
        .unwrap_or_else(|e| panic!("case {}: {:?}", name, e));
        let g = got.lock().unwrap();
        assert_eq!(g.len(), 1, "case {}", name);
        assert_eq!(g[0].text, want, "case {}", name);
        s.close();
    }
}

#[test]
fn recommended_call_messages_never_show_internal_title() {
    let recommended = |action: &str, description: &str, params: Value| {
        serde_json::json!({
            "msgType": "chat.recommended",
            "content": {
                "action": action, "description": description,
                "params": params, "title": "sendBubbleMessage", "type": 0
            }
        })
    };
    let calltime = recommended(
        "recommened.calltime",
        "Cuộc gọi",
        Value::String(r#"{"callId":"c1","duration":15,"isCaller":0,"calltype":0,"isEnableCallback":0}"#.into()),
    );
    let label = media_label(&calltime);
    assert_eq!(label, "Cuộc gọi · 15 giây");
    assert!(!label.contains("sendBubbleMessage"));
    assert_eq!(
        media_label(&recommended(
            "recommened.calltime",
            "Cuộc gọi",
            serde_json::json!({"duration": 15})
        )),
        "Cuộc gọi · 15 giây"
    );
    assert_eq!(
        media_label(&recommended(
            "recommened.calltime",
            "Cuộc gọi",
            serde_json::json!({"duration": 75})
        )),
        "Cuộc gọi · 1 phút 15 giây"
    );
    assert_eq!(
        media_label(&recommended(
            "recommened.calltime",
            "Cuộc gọi",
            serde_json::json!({"duration": 60})
        )),
        "Cuộc gọi · 1 phút 00 giây"
    );
    assert_eq!(
        media_label(&recommended(
            "recommened.calltime",
            "Cuộc gọi",
            serde_json::json!({"duration": 0})
        )),
        "Cuộc gọi"
    );
    assert_eq!(
        media_label(&recommended(
            "recommened.calltime",
            "",
            Value::Null
        )),
        "Cuộc gọi"
    );
    assert_eq!(
        media_label(&recommended(
            "recommened.misscall",
            "Cuộc gọi nhỡ",
            serde_json::json!({"duration": 15})
        )),
        "Cuộc gọi nhỡ"
    );
    assert_eq!(
        media_label(&recommended(
            "recommened.unknown",
            "Cuộc gọi",
            Value::Null
        )),
        "Cuộc gọi"
    );
}

#[test]
fn health_frames_dispatch_to_health_callback_not_message() {
    let s = test_session("https://example.test", &temp_dir("health-dispatch"));
    let got = std::cell::RefCell::new(Vec::new());
    let down = serde_json::json!({
        "v": 1, "type": "health", "tier": "B", "origin": "live",
        "account": "huunam", "thread": null, "ts": 1796815162000i64,
        "payload": {"event": "health", "account": "huunam", "state": "down",
                    "since": 1796815162000i64, "attempt": 3,
                    "last_error": "WS_READ: peer closed"}
    });
    s.handle_frame(
        "h1",
        &serde_json::to_vec(&down).unwrap(),
        &mut |_| panic!("health delivered as message"),
        &no_status,
        &|h| got.borrow_mut().push(h),
        &no_login,
    )
    .unwrap();
    assert_eq!(got.borrow().len(), 1);
    assert_eq!(got.borrow()[0].account, "huunam");
    assert_eq!(got.borrow()[0].state, "down");
    assert_eq!(got.borrow()[0].attempt, 3);
    assert_eq!(got.borrow()[0].last_error, "WS_READ: peer closed");
    assert_eq!(got.borrow()[0].since, 1796815162000i64);

    let up = serde_json::json!({
        "v": 1, "type": "health", "tier": "B", "origin": "live",
        "account": "huunam", "thread": null, "ts": 1796819982000i64,
        "payload": {"event": "health", "account": "huunam", "state": "up",
                    "since": 1796819982000i64, "downtime_ms": 4820000i64}
    });
    s.handle_frame(
        "h2",
        &serde_json::to_vec(&up).unwrap(),
        &mut |_| panic!("health delivered as message"),
        &no_status,
        &|h| got.borrow_mut().push(h),
        &no_login,
    )
    .unwrap();
    assert_eq!(got.borrow().len(), 2);
    assert_eq!(got.borrow()[1].state, "up");
    assert_eq!(got.borrow()[1].downtime_ms, Some(4820000));

    // needs_login (session dead for good) dispatches too.
    let nl = serde_json::json!({
        "v": 1, "type": "health", "tier": "B", "origin": "live",
        "account": "huunam", "thread": null, "ts": 1796819990000i64,
        "payload": {"event": "health", "account": "huunam", "state": "needs_login",
                    "since": 1796819990000i64, "attempt": 3,
                    "last_error": "decode_error: Engine"}
    });
    s.handle_frame(
        "h2b",
        &serde_json::to_vec(&nl).unwrap(),
        &mut |_| panic!("health delivered as message"),
        &no_status,
        &|h| got.borrow_mut().push(h),
        &no_login,
    )
    .unwrap();
    assert_eq!(got.borrow().len(), 3);
    assert_eq!(got.borrow()[2].state, "needs_login");

    // Malformed health payload: skipped (no callback) but acknowledged.
    let bad = serde_json::json!({
        "v": 1, "type": "health", "tier": "B", "origin": "live",
        "account": "huunam", "thread": null, "ts": 1796819983000i64,
        "payload": {"event": "health", "state": "sideways"}
    });
    s.handle_frame(
        "h3",
        &serde_json::to_vec(&bad).unwrap(),
        &mut |_| panic!("health delivered as message"),
        &no_status,
        &|h| got.borrow_mut().push(h),
        &no_login,
    )
    .unwrap();
    assert_eq!(got.borrow().len(), 3);
    s.close();
}

#[test]
fn login_frames_dispatch_to_login_callback_not_message() {
    let s = test_session("https://example.test", &temp_dir("login-dispatch"));
    let got = std::cell::RefCell::new(Vec::new());
    let qr = serde_json::json!({
        "v": 1, "type": "login_progress", "tier": "B", "origin": "live",
        "account": "huunam", "thread": null, "ts": 1796815162000i64,
        "payload": {"event": "login_progress", "account": "huunam", "phase": "qr",
                    "attempt": 1, "expires_at_ms": 1796815262000i64,
                    "qr_png_b64": "iVBORw0KGgo="}
    });
    s.handle_frame(
        "l1",
        &serde_json::to_vec(&qr).unwrap(),
        &mut |_| panic!("login delivered as message"),
        &no_status,
        &no_health,
        &|l| got.borrow_mut().push(l),
    )
    .unwrap();
    assert_eq!(got.borrow().len(), 1);
    assert_eq!(got.borrow()[0].phase, "qr");
    assert_eq!(got.borrow()[0].qr_png_b64.as_deref(), Some("iVBORw0KGgo="));
    assert_eq!(got.borrow()[0].expires_at_ms, Some(1796815262000i64));
    assert_eq!(got.borrow()[0].attempt, 1);

    // Unknown phase: skipped but acknowledged.
    let bad = serde_json::json!({
        "v": 1, "type": "login_progress", "tier": "B", "origin": "live",
        "account": "huunam", "thread": null, "ts": 1796815163000i64,
        "payload": {"event": "login_progress", "phase": "teleported"}
    });
    s.handle_frame(
        "l2",
        &serde_json::to_vec(&bad).unwrap(),
        &mut |_| panic!("login delivered as message"),
        &no_status,
        &no_health,
        &|l| got.borrow_mut().push(l),
    )
    .unwrap();
    assert_eq!(got.borrow().len(), 1);
    s.close();
}

#[test]
fn silent_stream_propagates_as_silent() {
    struct SilentSource;
    impl FrameSource for SilentSource {
        fn next_chunk(&mut self, _out: &mut [u8]) -> Result<usize, RecvErr> {
            Err(RecvErr::Silent)
        }
    }
    let mut source = SilentSource;
    let mut dispatch = |_: &str, _: &[u8]| -> Result<(), Error> { Ok(()) };
    assert!(matches!(
        read_sse(&mut source, &mut dispatch),
        RecvErr::Silent
    ));
}

#[test]
fn silent_sse_over_45s_emits_silent_status_then_reconnects() {
    let server = start_server(Arc::new(|rec, stream| {
        if rec.path() == "/v1/bus/status" {
            respond_json(stream, 200, &manifest("fit"));
        } else {
            assert_eq!(rec.path(), "/v1/events");
            sse_headers(stream, "text/event-stream");
            // Keep a valid SSE socket open without any body bytes. The real
            // transport watchdog must expire after its 45s production budget.
            std::thread::sleep(Duration::from_secs(46));
        }
    }));
    let s = Arc::new(test_session(&server.url, &temp_dir("silent-sse-45")));
    let statuses = Arc::new(Mutex::new(Vec::<String>::new()));
    let got = statuses.clone();
    let stop = s.clone();
    let on_status = move |line: &str| {
        got.lock().unwrap().push(line.to_string());
        if line == STATUS_RECONNECTING {
            stop.cancel_run();
        }
    };
    let mut on_message = |_message: Message| -> Result<(), Error> { Ok(()) };
    s.run(&mut on_message, Some(&on_status), None, None).unwrap();
    let statuses = statuses.lock().unwrap();
    assert!(statuses.iter().any(|line| line == STATUS_STREAM_SILENT),
        "missing 45s silence status: {statuses:?}");
    assert!(statuses.iter().any(|line| line == STATUS_RECONNECTING),
        "silent stream did not enter reconnect path: {statuses:?}");
    s.close();
}

#[test]
fn silent_stream_status_is_vietnamese_and_says_reconnecting() {
    assert_eq!(
        super::STATUS_STREAM_SILENT,
        "Luồng sự kiện đã im lặng — app đang kết nối lại."
    );
    // The whole user-facing status family speaks Vietnamese.
    for line in [
        super::STATUS_CONNECTED,
        super::STATUS_RECONNECTING,
        super::STATUS_CONNECTING,
        super::Session::PROBE_RESYNC_NOTICE,
        super::Session::PROBE_STILL_RESYNC_NOTICE,
        super::Session::PROBE_CHECK_FAILING_NOTICE,
        super::Session::PROBE_HEALTHY_CLEAR,
    ] {
        assert!(line.is_ascii()
            || line.contains('—')
            || line.chars().any(|c| c > '\u{00ff}'),
            "status line must be Vietnamese: {line}");
        assert!(!line.starts_with("The ")
            && !line.starts_with("Connected")
            && !line.starts_with("Connecting")
            && !line.starts_with("Connection interrupted"),
            "status family must not keep English copy: {line}");
    }
}

#[test]
fn probe_divergence_forces_resync_until_snapshot_converges() {
    let events_calls = Arc::new(AtomicUsize::new(0));
    let status_calls = Arc::new(AtomicUsize::new(0));
    let ec = events_calls.clone();
    let sc = status_calls.clone();
    let server = start_server(Arc::new(move |rec, stream| match rec.path() {
        "/v1/bus/status" => {
            sc.fetch_add(1, Ordering::SeqCst);
            respond_json(stream, 200, "{\"ok\":true,\"data\":{\"format\":\"zrust-bus-manifest/1\",\"contracts\":{\"envelope\":1,\"cursor\":\"packaged/1\"},\"verdict\":\"fit\",\"accounts\":[{\"id\":\"a/b\",\"connection\":{\"state\":\"down\",\"since\":5000,\"attempt\":3,\"last_error\":\"boom\"}}]}}");
        }
        "/v1/events" => {
            let n = ec.fetch_add(1, Ordering::SeqCst);
            sse_headers(stream, "text/event-stream");
            if n >= 2 {
                let health = serde_json::json!({
                    "v": 1, "type": "health", "tier": "B", "origin": "live",
                    "account": "a/b", "thread": null, "ts": 6000i64,
                    "payload": {"event": "health", "account": "a/b", "state": "down",
                                "since": 5000i64, "attempt": 3, "last_error": "boom"}
                });
                write_chunk(stream, frame("h1", &health.to_string()).as_bytes());
            } else {
                write_chunk(stream, b": ping\n\n");
            }
            end_chunks(stream);
        }
        other => panic!("unexpected path {other}"),
    }));
    let mut s = test_session_opts(
        Options {
            node_url: server.url.clone(),
            token: TOKEN.to_string(),
            account: "a/b".into(),
            thread: String::new(),
            trust_private_http: false,
            client_id: String::new(),
        },
        &temp_dir("probe-resync"),
    );
    s.probe_interval = std::time::Duration::ZERO;
    let statuses = std::cell::RefCell::new(Vec::new());
    let healths = std::cell::RefCell::new(Vec::new());
    let status = |t: &str| statuses.borrow_mut().push(t.to_string());
    let on_health = |h: HealthUpdate| healths.borrow_mut().push(h);
    // Two receive passes die on the probe's resync order (the
    // anti-churn cap is 2); the third pass is allowed to flow,
    // the snapshot health frame lands, and the record converges.
    for _ in 0..3 {
        let outcome = s.receive(
            &s.client,
            &mut |_| Ok(()),
            &status,
            &on_health,
            &no_login,
            &mut || {},
        );
        assert!(matches!(outcome, super::ReceiveOutcome::Retryable));
    }
    assert_eq!(healths.borrow().len(), 1);
    assert_eq!(healths.borrow()[0].state, "down");
    assert_eq!(healths.borrow()[0].since, 5000);
    assert!(statuses
        .borrow()
        .iter()
        .any(|t| t.contains("Trạng thái node chưa khớp luồng sự kiện")
            || t.contains("Trạng thái node đã khớp lại")));
    assert!(status_calls.load(Ordering::SeqCst) >= 3);
    s.close();
}

#[test]
fn blocked_backoff_schedule_poll_cadence_and_auth_classification() {
    // SPEC §5 blocked retry: 5s → 15s → 30s → 60s ceiling.
    let seq: Vec<u64> = (0..7).map(|i| blocked_backoff(i, false).as_secs()).collect();
    assert_eq!(seq, vec![5, 15, 30, 60, 60, 60, 60]);
    // Auth 401/403: fixed 60s at every attempt.
    for i in 0..5 {
        assert_eq!(blocked_backoff(i, true), Duration::from_secs(60));
    }
    assert_eq!(BLOCKED_BACKOFF_SECS, [5, 15, 30, 60]);
    assert_eq!(AUTH_BACKOFF_SECS, 60);
    // Poll cadence 60s, 3 consecutive transient failures before LinkDown.
    assert_eq!(WARNING_POLL_INTERVAL, Duration::from_secs(60));
    assert_eq!(POLL_FAILURE_LIMIT, 3);
    // Auth refusal detection (status 401/403 or the classified codes).
    assert!(is_auth_error(&classified_error(401, "")));
    assert!(is_auth_error(&classified_error(403, "")));
    assert!(!is_auth_error(&classified_error(503, "")));
    assert!(!is_auth_error(&failure("UNFIT", "envelope_supported")));
    assert!(!is_auth_error(&failure("INCOMPATIBLE", "format")));
    // Self-heal log line names the verdict and the green state.
    let line = warning_cleared_log("fit");
    assert!(line.contains("verdict=fit"), "{line}");
    assert!(line.contains("tự xanh"), "{line}");
}

#[test]
fn recheck_now_polls_manifest_immediately_and_never_opens_second_sse() {
    use std::sync::atomic::AtomicUsize;
    let warn_body = manifest_fitness(
        "unfit",
        r#"[{"check":"satellite_in_sync","status":"fail","satellite":"cloud-bussync","detail":"lag 4096 bytes"}]"#,
    );
    let fit_body = manifest_fitness("fit", "[]");
    let current = Arc::new(Mutex::new(warn_body));
    let manifests = Arc::new(AtomicUsize::new(0));
    let sse_conns = Arc::new(AtomicUsize::new(0));
    let cbody = current.clone();
    let mhits = manifests.clone();
    let sse = sse_conns.clone();
    let server = start_server(Arc::new(move |rec: &Recorded, stream: &mut TcpStream| {
        match rec.path() {
            "/v1/bus/status" => {
                mhits.fetch_add(1, Ordering::SeqCst);
                let body = cbody.lock().unwrap().clone();
                respond_json(stream, 200, &body);
            }
            _ => {
                sse.fetch_add(1, Ordering::SeqCst);
                sse_headers(stream, "text/event-stream; charset=utf-8");
                std::thread::sleep(Duration::from_millis(1200));
                end_chunks(stream);
            }
        }
    }));
    let s = Arc::new(test_session(&server.url, &temp_dir("recheck")));
    let statuses: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let st = statuses.clone();
    let on_status = move |v: &str| st.lock().unwrap().push(v.to_string());
    let sc = s.clone();
    let mut on_msg = move |_m: Message| -> Result<(), Error> {
        sc.cancel_run();
        Ok(())
    };
    let sr = s.clone();
    let run = std::thread::spawn(move || {
        sr.run(&mut on_msg, Some(&on_status), None, None)
    });
    let deadline = Instant::now() + Duration::from_secs(3);
    while !statuses
        .lock()
        .unwrap()
        .iter()
        .any(|s| s.ends_with(STATUS_CONNECTED))
    {
        assert!(Instant::now() < deadline, "no live status: {:?}", statuses.lock().unwrap());
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(sse_conns.load(Ordering::SeqCst), 1, "one SSE stream live");
    let before = s.node_snapshot().expect("preflight snapshot");
    assert!(before.outcome.warning.is_some());
    assert!(before.outcome.warnings().len() == 1);
    let manifests_before = manifests.load(Ordering::SeqCst);

    // A failed immediate re-check keeps the previous good snapshot/warning.
    *current.lock().unwrap() = "not json".to_string();
    let err = s.recheck_now().expect_err("bad manifest must surface error");
    assert_eq!(err.code, "PROTOCOL");
    let kept = s.node_snapshot().expect("previous snapshot kept");
    assert_eq!(kept, before, "error must not drop last good warning");
    assert_eq!(manifests.load(Ordering::SeqCst), manifests_before + 1);

    // A fit immediate re-check refreshes the snapshot and clears the warning
    // without opening another SSE stream.
    *current.lock().unwrap() = fit_body;
    let snap = s.recheck_now().expect("fit recheck");
    assert!(snap.outcome.warning.is_none());
    assert!(snap.outcome.warnings().is_empty());
    assert!(snap.checked_at_ms >= before.checked_at_ms);
    assert_eq!(snap, s.node_snapshot().expect("snapshot updated"));
    assert_eq!(manifests.load(Ordering::SeqCst), manifests_before + 2);
    assert_eq!(sse_conns.load(Ordering::SeqCst), 1, "recheck never opens second SSE");
    assert_eq!(s.has_warning(), false);
    s.cancel_run();
    s.close();
    let _ = run.join();
}

#[test]
fn client_id_header_sent_and_intentional_close_finishes_within_two_seconds_without_reconnect() {
    let sse_opens = Arc::new(AtomicUsize::new(0));
    let (tx, rx) = std::sync::mpsc::channel::<(String, Instant)>();
    let opens = sse_opens.clone();
    let server = start_server(Arc::new(move |rec: &Recorded, stream: &mut TcpStream| {
        if rec.path() == "/v1/bus/status" {
            respond_json(stream, 200, &manifest("fit"));
            return;
        }
        opens.fetch_add(1, Ordering::SeqCst);
        let id = rec.header("X-Client-Id").unwrap_or("").to_string();
        sse_headers(stream, "text/event-stream");
        write_chunk(stream, b": ping\n\n");
        let mut buf = [0u8; 32];
        loop {
            match stream.read(&mut buf) {
                Ok(0) => {
                    let _ = tx.send((id, Instant::now()));
                    break;
                }
                Ok(_) => {}
                Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
                Err(_) => {
                    let _ = tx.send((id, Instant::now()));
                    break;
                }
            }
        }
    }));
    let mut s = test_session_opts(
        Options {
            node_url: server.url.clone(),
            token: TOKEN.to_string(),
            account: "work".into(),
            thread: String::new(),
            trust_private_http: false,
            client_id: "toast-engine-fixture".into(),
        },
        &temp_dir("client-id-close"),
    );
    s.probe_interval = Duration::from_secs(3600);
    let statuses: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let st = statuses.clone();
    let on_status = move |v: &str| st.lock().unwrap().push(v.to_string());
    let sc = Arc::new(s);
    let sc2 = sc.clone();
    let (done_tx, done_rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut on_msg = |_m: Message| -> Result<(), Error> { Ok(()) };
        let result = sc2.run(&mut on_msg, Some(&on_status), None, None);
        let _ = done_tx.send(result);
    });
    let deadline = Instant::now() + Duration::from_secs(3);
    while sse_opens.load(Ordering::SeqCst) == 0
        || !statuses.lock().unwrap().iter().any(|v| v.ends_with(STATUS_CONNECTED))
    {
        assert!(Instant::now() < deadline, "SSE did not open: {:?}", statuses.lock().unwrap());
        std::thread::sleep(Duration::from_millis(10));
    }
    let started = Instant::now();
    sc.close();
    let (id, fin_at) = rx.recv_timeout(Duration::from_secs(2)).expect("node must see FIN within 2s");
    let run_done = done_rx.recv_timeout(Duration::from_secs(2)).expect("reader must stop within 2s");
    assert!(run_done.is_ok(), "intentional close must end cleanly: {run_done:?}");
    assert!(fin_at.duration_since(started) <= Duration::from_secs(2));
    assert_eq!(id, "toast-engine-fixture");
    sc.close(); // idempotent
    std::thread::sleep(Duration::from_millis(350));
    assert_eq!(sse_opens.load(Ordering::SeqCst), 1, "no reconnect after intentional close");
}
