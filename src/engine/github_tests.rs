//! Offline updater regressions; never request GitHub or download assets.
// UP-A framing evidence is retained in results; UP-B characterizes its timeouts.

/// The peer remains open until the body reader returns, not a fixed sleep.
/// Incomplete-frame characterizations use a short direct body deadline so
/// updater retries cannot turn these fixtures into long-running tests.
fn up_a_fixture(raw: &'static str, keep_open: bool, use_updater: bool) -> Result<Vec<u8>, Error> {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (release, wait) = std::sync::mpsc::channel();
    let server = std::thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let mut request = Vec::new();
        let mut byte = [0];
        while !request.ends_with(b"\r\n\r\n") {
            assert_eq!(socket.read(&mut byte).unwrap(), 1);
            request.push(byte[0]);
        }
        socket.write_all(raw.as_bytes()).unwrap();
        socket.flush().unwrap();
        if keep_open {
            // Safety bound also handles an unexpected panic in the client.
            let _ = wait.recv_timeout(Duration::from_secs(40));
        }
    });
    let base = http::Base {
        tls: false,
        authority: format!("127.0.0.1:{port}"),
        host: "127.0.0.1".into(),
        port,
        path_prefix: "/".into(),
    };
    let started = Instant::now();
    let client = Client::github();
    let result = if use_updater {
        github_get_with(
            "/up-a-fixture?sig=synthetic-secret",
            1024,
            |_, target, headers| client.execute(&base, "GET", target, headers, &[]),
        )
        .map(|(_, body)| body)
    } else {
        client
            .execute(&base, "GET", "/up-a-fixture?sig=synthetic-secret", &[], &[])
            .and_then(|mut exchange| {
                http::read_full(
                    &mut exchange.body,
                    Instant::now() + Duration::from_millis(750),
                    1024,
                )
            })
    };
    let elapsed = started.elapsed();
    let _ = release.send(());
    server.join().unwrap();
    eprintln!("UP_A fixture keep_open={keep_open} updater_30s={use_updater} elapsed={elapsed:?} result={result:?}");
    result
}

#[test]
fn up_a_chunked_complete_keep_alive() {
    let result = up_a_fixture("HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: keep-alive\r\n\r\n3\r\nabc\r\n0\r\n\r\n", true, true);
    assert_eq!(result.unwrap(), b"abc");
}

#[test]
fn up_a_content_length_complete_keep_alive() {
    let result = up_a_fixture(
        "HTTP/1.1 200 OK\r\nContent-Length: 3\r\nConnection: keep-alive\r\n\r\nabc",
        true,
        true,
    );
    assert_eq!(result.unwrap(), b"abc");
}

#[test]
fn up_a_connection_close_complete() {
    let result = up_a_fixture(
        "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\nabc",
        false,
        true,
    );
    assert_eq!(result.unwrap(), b"abc");
}

/// Parse a safe numeric diagnostic without depending on punctuation around it.
fn diagnostic_number(message: &str, label: &str) -> u64 {
    let suffix = message
        .split_once(label)
        .unwrap_or_else(|| panic!("missing {label}: {message}"))
        .1;
    let digits: String = suffix.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits
        .parse()
        .unwrap_or_else(|_| panic!("invalid {label}: {message}"))
}

fn assert_body_timeout(error: &Error, framing: &str, received: u64, remaining: Option<u64>) {
    assert_eq!(error.code, "UPDATE_TRANSPORT");
    assert!(error.transient, "{error:?}");
    assert!(error.message.contains("read/body (TimedOut)"), "{error:?}");
    assert!(
        error.message.contains(&format!("framing={framing}")),
        "{error:?}"
    );
    assert_eq!(diagnostic_number(&error.message, "received="), received);
    if let Some(remaining) = remaining {
        assert_eq!(diagnostic_number(&error.message, "missing="), remaining);
    } else {
        assert!(!error.message.contains("remaining="), "{error:?}");
    }
    assert!(
        diagnostic_number(&error.message, "elapsed_ms=") > 0,
        "{error:?}"
    );
    for private in [
        "abc",
        "up-a-fixture",
        "synthetic-secret",
        "127.0.0.1",
        "http://",
        "https://",
    ] {
        assert!(
            !error.message.contains(private),
            "unsafe diagnostic: {error:?}"
        );
    }
}

#[test]
fn up_a_chunked_missing_zero_keep_alive_times_out() {
    let error = up_a_fixture("HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: keep-alive\r\n\r\n3\r\nabc\r\n", true, false).unwrap_err();
    assert_body_timeout(&error, "chunked", 3, None);
}

#[test]
fn up_a_content_length_short_keep_alive_times_out() {
    let error = up_a_fixture(
        "HTTP/1.1 200 OK\r\nContent-Length: 4\r\nConnection: keep-alive\r\n\r\nabc",
        true,
        false,
    )
    .unwrap_err();
    assert_body_timeout(&error, "content-length", 3, Some(1));
}

#[test]
fn up_a_no_framing_keep_alive_times_out() {
    let error = up_a_fixture(
        "HTTP/1.1 200 OK\r\nConnection: keep-alive\r\n\r\nabc",
        true,
        false,
    )
    .unwrap_err();
    assert_body_timeout(&error, "till-eof", 3, None);
}
use super::*;
use std::io::{Read, Write};
use std::net::TcpListener;

/// Send body fragments across actual socket-poll boundaries, retaining the
/// socket until the reader finishes. Release interrupts all fixture delays.
fn up_b_fragment_fixture(
    head: &'static str,
    fragments: Vec<&'static [u8]>,
    gap: Duration,
    budget: Duration,
) -> (Result<Vec<u8>, Error>, Duration) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (release, wait) = std::sync::mpsc::channel();
    let server = std::thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        socket.set_nodelay(true).unwrap();
        let mut request = Vec::new();
        let mut byte = [0];
        while !request.ends_with(b"\r\n\r\n") {
            assert_eq!(socket.read(&mut byte).unwrap(), 1);
            request.push(byte[0]);
        }
        socket.write_all(head.as_bytes()).unwrap();
        for fragment in fragments {
            if socket.write_all(fragment).is_err() {
                return;
            }
            match wait.recv_timeout(gap) {
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                _ => return,
            }
        }
        let _ = wait.recv_timeout(Duration::from_secs(5));
    });
    let client = Client::github();
    let mut exchange = client
        .execute(
            &http::Base {
                tls: false,
                authority: format!("127.0.0.1:{port}"),
                host: "127.0.0.1".into(),
                port,
                path_prefix: "/".into(),
            },
            "GET",
            "/up-a-fixture?sig=synthetic-secret",
            &[],
            &[],
        )
        .unwrap();
    let started = Instant::now();
    let result = http::read_full(&mut exchange.body, started + budget, 1024);
    let elapsed = started.elapsed();
    let _ = release.send(());
    server.join().unwrap();
    (result, elapsed)
}

#[test]
fn up_b_fragmented_delayed_chunked_with_trailer_keep_alive() {
    // Split a size line, payload, CRLF and trailer; each pause exceeds POLL.
    let (result, elapsed) = up_b_fragment_fixture(
        "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: keep-alive\r\n\r\n",
        vec![
            b"3;safe-extension=yes\r",
            b"\na",
            b"bc\r",
            b"\n0\r\nX-Safe: ok\r",
            b"\n\r\n",
        ],
        Duration::from_millis(275),
        Duration::from_secs(3),
    );
    assert_eq!(result.unwrap(), b"abc");
    assert!(elapsed < Duration::from_secs(3), "{elapsed:?}");
}

#[test]
fn up_b_slow_drip_progress_does_not_extend_body_deadline() {
    let (result, elapsed) = up_b_fragment_fixture(
        "HTTP/1.1 200 OK\r\nContent-Length: 100\r\nConnection: keep-alive\r\n\r\n",
        vec![b"x"; 100],
        Duration::from_millis(20),
        Duration::from_millis(200),
    );
    let error = result.unwrap_err();
    let received = diagnostic_number(&error.message, "received=");
    assert!(received > 0 && received < 100, "{error:?}");
    assert_body_timeout(&error, "content-length", received, Some(100 - received));
    // An old reader finishes only after ~2s of continuous successful reads.
    // Allow scheduling slack, but not the full drip or an unbounded stall.
    assert!(
        elapsed < Duration::from_secs(1),
        "deadline exceeded: {elapsed:?}"
    );
}

fn reply(raw: &str) -> Exchange {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let raw = raw.to_owned();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let mut request = Vec::new();
        let mut byte = [0];
        while !request.ends_with(b"\r\n\r\n") {
            if stream.read(&mut byte).unwrap_or(0) == 0 {
                break;
            }
            request.push(byte[0]);
        }
        stream.write_all(raw.as_bytes()).unwrap();
    });
    let exchange = Client::github()
        .execute(
            &http::Base {
                tls: false,
                authority: format!("127.0.0.1:{port}"),
                host: "127.0.0.1".into(),
                port,
                path_prefix: "/".into(),
            },
            "GET",
            "/fixture",
            &[],
            &[],
        )
        .unwrap();
    server.join().unwrap();
    exchange
}

#[test]
fn github_status_precedes_broken_or_oversized_body() {
    for status in [403, 404, 500] {
        for framing in [
            "Content-Length: 999999999",
            "Transfer-Encoding: chunked",
            "Content-Length: invalid",
        ] {
            let result = github_get_with("/release", 1, |_, _, _| {
                Ok(reply(&format!(
                    "HTTP/1.1 {status} Test\r\n{framing}\r\n\r\ninvalid-chunk\r\n"
                )))
            })
            .unwrap();
            assert_eq!(result, (status, Vec::new()));
        }
    }
}

#[test]
fn github_asset_redirect_precedes_body_and_preserves_success() {
    let mut calls = 0;
    let result = github_get_with("https://github.com/o/r/releases/download/v1/asset", 8, |base, target, headers| {
        calls += 1;
        assert!(headers.iter().any(|(k, v)| *k == "User-Agent" && !v.is_empty()));
        assert!(!headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("authorization")));
        if calls == 1 {
            assert_eq!(base.host, "github.com");
            Ok(reply("HTTP/1.1 302 Found\r\nLocation: https://release-assets.githubusercontent.com/asset?sig=synthetic-secret\r\nContent-Length: 999999999\r\n\r\n"))
        } else {
            assert_eq!(base.host, "release-assets.githubusercontent.com");
            assert_eq!(target, "/asset?sig=synthetic-secret");
            Ok(reply("HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\nabc"))
        }
    }).unwrap();
    assert_eq!(calls, 2);
    assert_eq!(result, (200, b"abc".to_vec()));
}

#[test]
fn github_relative_redirect_and_missing_location() {
    let mut calls = 0;
    let result = github_get_with("https://github.com/start", 8, |base, target, _| {
        calls += 1;
        if calls == 1 {
            Ok(reply(
                "HTTP/1.1 307 Redirect\r\nLocation: /next\r\nContent-Length: invalid\r\n\r\n",
            ))
        } else {
            assert_eq!(base.host, "github.com");
            assert_eq!(target, "/next");
            Ok(reply("HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n"))
        }
    })
    .unwrap();
    assert_eq!(result.0, 200);
    let error = github_get_with("/start", 1, |_, _, _| {
        Ok(reply("HTTP/1.1 302 Found\r\n\r\n"))
    })
    .unwrap_err();
    assert_eq!(error.code, "UPDATE_REDIRECT");
}

#[test]
fn github_redirect_policy_and_hop_limit_do_not_leak_urls() {
    for location in [
        "https://evil.invalid/secret",
        "http://github.com/secret",
        "//evil.invalid/secret",
    ] {
        let mut calls = 0;
        let error = github_get_with("/start", 1, |_, _, _| {
            calls += 1;
            Ok(reply(&format!(
                "HTTP/1.1 302 Found\r\nLocation: {location}\r\n\r\n"
            )))
        })
        .unwrap_err();
        assert_eq!(calls, 1);
        assert_eq!(error.code, "UPDATE_URL");
        assert!(!error.to_string().contains("secret"));
    }
    let mut calls = 0;
    let error = github_get_with("/start", 1, |_, _, _| {
        calls += 1;
        Ok(reply("HTTP/1.1 302 Found\r\nLocation: /start\r\n\r\n"))
    })
    .unwrap_err();
    assert_eq!(calls, 4);
    assert_eq!(error.code, "UPDATE_REDIRECT");
}

#[test]
fn github_success_size_and_body_failure_keep_github_context() {
    let error = github_get_with("/asset?sig=synthetic-secret", 1, |_, _, _| {
        Ok(reply("HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\nabc"))
    })
    .unwrap_err();
    assert_eq!(error.code, "UPDATE_SIZE");
    let error = github_get_with("/asset?sig=synthetic-secret", 8, |_, _, _| {
        Ok(reply("HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\na"))
    })
    .unwrap_err();
    assert_eq!(error.code, "UPDATE_TRANSPORT");
    assert!(error.message.contains("GitHub") && error.message.contains("read/body"));
    assert!(!error.message.contains("synthetic-secret") && !error.message.contains("node"));
}

#[test]
fn github_transport_keeps_connect_kind_without_changing_node_error() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    let base = http::Base {
        tls: false,
        authority: format!("127.0.0.1:{port}"),
        host: "127.0.0.1".into(),
        port,
        path_prefix: "/".into(),
    };
    let error = Client::github()
        .execute(&base, "GET", "/?secret=synthetic-secret", &[], &[])
        .err()
        .unwrap();
    assert_eq!(error.code, "UPDATE_TRANSPORT");
    assert!(error
        .message
        .contains("GitHub: TCP/connect (ConnectionRefused)"));
    assert!(!error.message.contains("synthetic-secret"));
    let error = Client::new()
        .execute(&base, "GET", "/", &[], &[])
        .err()
        .unwrap();
    assert_eq!(error.message, network_error().message);
    assert!(error.message.contains("node"));
}

#[test]
fn github_tls_handshake_failure_has_real_stage_and_kind() {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let mut hello = [0u8; 4096];
        let _ = stream.read(&mut hello);
        let _ = stream.write_all(b"HTTP/1.1 200 Not TLS\r\n\r\n");
    });
    let error = Client::github()
        .execute(
            &http::Base {
                tls: true,
                authority: format!("localhost:{port}"),
                host: "localhost".into(),
                port,
                path_prefix: "/".into(),
            },
            "GET",
            "/?sig=synthetic-secret",
            &[],
            &[],
        )
        .err()
        .unwrap();
    server.join().unwrap();
    assert_eq!(error.code, "UPDATE_TRANSPORT");
    assert!(
        error
            .message
            .contains("GitHub: TLS/handshake (InvalidData)"),
        "{}",
        error.message
    );
    assert!(!error.message.contains("synthetic-secret") && !error.message.contains("node"));
}

// Every attempt opens a fresh TCP connection; partial peers remain open.
fn retry_fixture(responses: Vec<&'static str>) -> (Result<(u16, Vec<u8>), Error>, usize) {
    let mut attempts = 0;
    let mut peers = Vec::new();
    let result = github_get_with_budgets(
        "/fixture?sig=synthetic-secret",
        1024,
        Duration::from_millis(40),
        Instant::now() + Duration::from_secs(3),
        |_, _, _| {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let port = listener.local_addr().unwrap().port();
            let raw = responses[attempts];
            attempts += 1;
            let (release, wait) = std::sync::mpsc::channel();
            let server = std::thread::spawn(move || {
                let (mut peer, _) = listener.accept().unwrap();
                peer.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
                let mut request = Vec::new();
                let mut byte = [0];
                while !request.ends_with(b"\r\n\r\n") {
                    if peer.read(&mut byte).unwrap_or(0) == 0 {
                        return;
                    }
                    request.push(byte[0]);
                }
                peer.write_all(raw.as_bytes()).unwrap();
                let _ = wait.recv_timeout(Duration::from_secs(4));
            });
            peers.push((release, server));
            Client::github().execute(
                &http::Base {
                    tls: false,
                    authority: format!("127.0.0.1:{port}"),
                    host: "127.0.0.1".into(),
                    port,
                    path_prefix: "/".into(),
                },
                "GET",
                "/fixture",
                &[],
                &[],
            )
        },
    );
    for (release, server) in peers {
        let _ = release.send(());
        server.join().unwrap();
    }
    (result, attempts)
}

#[test]
fn up_b_retry_first_partial_then_second_complete() {
    let (result, attempts) = retry_fixture(vec![
        "HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\nabc",
        "HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\nxyz",
    ]);
    assert_eq!(result.unwrap(), (200, b"xyz".to_vec()));
    assert_eq!(attempts, 2);
}

#[test]
fn up_b_retry_both_partial_stop_after_two_attempts() {
    let started = Instant::now();
    let (result, attempts) =
        retry_fixture(vec!["HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\nabc"; 2]);
    assert_body_timeout(&result.unwrap_err(), "content-length", 3, Some(1));
    assert_eq!(attempts, 2);
    assert!(started.elapsed() < Duration::from_secs(2));
}

#[test]
fn up_b_non_retryable_status_and_parse() {
    let (result, attempts) = retry_fixture(vec![
        "HTTP/1.1 503 Unavailable\r\nContent-Length: 8\r\n\r\n",
    ]);
    assert_eq!(result.unwrap().0, 503);
    assert_eq!(attempts, 1);
    let (result, attempts) = retry_fixture(vec![
        "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\ninvalid\r\n",
    ]);
    assert!(result.unwrap_err().message.contains("InvalidData"));
    assert_eq!(attempts, 1);
}

#[test]
fn up_b_expired_operation_does_not_start_attempt() {
    let mut attempts = 0;
    let result = github_get_with_budgets(
        "/fixture",
        100,
        Duration::from_secs(30),
        Instant::now(),
        |_, _, _| {
            attempts += 1;
            unreachable!()
        },
    );
    assert!(result.unwrap_err().message.contains("operation (TimedOut)"));
    assert_eq!(attempts, 0);
}

#[test]
fn up_b_operation_cap_clamps_body_and_prevents_retry() {
    let mut attempts = 0;
    let started = Instant::now();
    let result = github_get_with_budgets(
        "/fixture",
        1024,
        Duration::from_secs(30),
        started + Duration::from_millis(30),
        |_, _, _| {
            attempts += 1;
            // A complete response is already buffered, but deadline must still
            // be checked before successful progress (no sleeping network needed).
            let exchange = reply("HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\nabc");
            std::thread::sleep(Duration::from_millis(40));
            Ok(exchange)
        },
    );
    assert_body_timeout(&result.unwrap_err(), "content-length", 0, Some(3));
    assert_eq!(attempts, 1);
    assert!(started.elapsed() < Duration::from_secs(1));
}

// Unlike UP-B's held-open peers, each reply below closes immediately after
// writing. A body EOF must be distinguished from a deadline or invalid framing.
fn up_c_closed_retry_fixture(responses: [&str; 2]) -> (Result<(u16, Vec<u8>), Error>, usize) {
    let mut attempts = 0;
    let result = github_get_with_budgets(
        "/up-c-fixture?sig=synthetic-secret",
        1024,
        Duration::from_millis(250),
        Instant::now() + Duration::from_secs(3),
        |_, _, _| {
            assert!(attempts < responses.len(), "more than one body retry");
            let raw = responses[attempts];
            attempts += 1;
            // reply creates a fresh localhost connection and joins the peer;
            // the complete supplied response is followed by a real socket EOF.
            Ok(reply(raw))
        },
    );
    (result, attempts)
}

// Second failures deliberately have a different decoded length. Telemetry must
// describe only the final attempt, never accumulated payload from both peers.
fn up_c_truncated_cases() -> [(&'static str, &'static str, &'static str, &'static str); 4] {
    [
        (
            "content-length",
            "HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\nabc",
            "HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\npq",
            "3",
        ),
        (
            "chunked",
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n",
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n2\r\npq\r\n",
            "unknown",
        ),
        (
            "chunked",
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n4\r\nabc",
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n4\r\npq",
            "unknown",
        ),
        (
            "chunked",
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r",
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n2\r\npq\r",
            "unknown",
        ),
    ]
}

#[test]
fn up_c_early_close_then_complete_retries_without_mixing_payload() {
    for (framing, first, _, _) in up_c_truncated_cases() {
        let complete = if framing == "content-length" {
            "HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\nxyz"
        } else {
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nxyz\r\n0\r\n\r\n"
        };
        let (result, attempts) = up_c_closed_retry_fixture([first, complete]);
        assert_eq!(attempts, 2, "framing={framing}");
        assert_eq!(result.unwrap(), (200, b"xyz".to_vec()));
    }
}

#[test]
fn up_c_both_early_close_stop_after_two_with_safe_final_telemetry() {
    for (framing, first, second, missing) in up_c_truncated_cases() {
        let (result, attempts) = up_c_closed_retry_fixture([first, second]);
        assert_eq!(attempts, 2, "framing={framing}");
        let error = result.unwrap_err();
        assert_eq!(error.code, "UPDATE_TRANSPORT");
        assert!(error.transient, "{error:?}");
        assert!(
            error
                .message
                .starts_with("Cannot reach GitHub: read/body (UnexpectedEof)."),
            "{error:?}"
        );
        assert!(
            error.message.contains(&format!("framing={framing};")),
            "{error:?}"
        );
        assert_eq!(diagnostic_number(&error.message, "received="), 2);
        assert!(
            error.message.contains(&format!("missing={missing};")),
            "{error:?}"
        );
        // Immediate EOF can legitimately take zero milliseconds.
        let _ = diagnostic_number(&error.message, "elapsed_ms=");
        for private in [
            "abc",
            "pq",
            "xyz",
            "up-c-fixture",
            "synthetic-secret",
            "sig=",
            "127.0.0.1",
            "http://",
            "https://",
        ] {
            assert!(
                !error.message.contains(private),
                "unsafe diagnostic: {error:?}"
            );
        }
    }
}

#[test]
fn up_c_known_invalid_chunk_terminator_is_not_retried_on_close() {
    for terminator in ["X", "\rX"] {
        let raw =
            format!("HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc{terminator}");
        let mut attempts = 0;
        let error = github_get_with("/fixture", 1024, |_, _, _| {
            attempts += 1;
            assert_eq!(attempts, 1, "invalid framing must not consume retry");
            Ok(reply(&raw))
        })
        .unwrap_err();
        assert!(
            error.message.contains("read/body (InvalidData)"),
            "{error:?}"
        );
        assert_eq!(attempts, 1);
    }
}

#[test]
fn up_c_execute_stage_failures_never_consume_body_retry() {
    for stage in ["TCP/connect", "read/head", "TLS/handshake", "TLS/read"] {
        let mut attempts = 0;
        let error = github_get_with("/fixture", 1024, |_, _, _| {
            attempts += 1;
            Err(http::transport_error(
                true,
                stage,
                std::io::ErrorKind::UnexpectedEof,
            ))
        })
        .unwrap_err();
        assert_eq!(attempts, 1, "{stage}");
        assert!(error.message.contains(stage));
    }
}

#[test]
fn github_target_rejects_request_injection_without_leaking_target() {
    for target in ["/x\r\nsecret", "/x secret", "/x#secret"] {
        let error = github_get_with(target, 1, |_, _, _| {
            panic!("invalid target reached transport")
        })
        .unwrap_err();
        assert_eq!(error.code, "UPDATE_URL");
        assert!(!error.message.contains("secret"));
    }
}
