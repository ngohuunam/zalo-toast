//! Offline updater regressions; never request GitHub or download assets.
use super::*;
use std::io::{Read, Write};
use std::net::TcpListener;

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
