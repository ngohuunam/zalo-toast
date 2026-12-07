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

fn manifest(verdict: &str) -> String {
    format!(
        "{{\"ok\":true,\"data\":{{\"format\":\"zrust-bus-manifest/1\",\"contracts\":{{\"envelope\":1,\"cursor\":\"packaged/1\"}},\"verdict\":\"{}\"}}}}",
        verdict
    )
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

fn test_session(node_url: &str, dir: &Path) -> Session {
    test_session_opts(
        Options {
            node_url: node_url.to_string(),
            token: TOKEN.to_string(),
            account: String::new(),
            thread: String::new(),
            trust_private_http: false,
        },
        dir,
    )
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
        ("unfit", manifest("unfit"), "UNFIT"),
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
        let s = test_session(&format!("{}/prefix", server.url), &dir);
        let mut on_msg = |_m: Message| -> Result<(), Error> { Ok(()) };
        let err = s.run(&mut on_msg, None).expect_err("run must fail");
        error_code(&err, code);
        assert_eq!(calls.load(Ordering::SeqCst), 1, "case {}", name);
        s.close();
    }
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
                assert_eq!(rec.query("types"), Some("message".to_string()));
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
    s.run(&mut on_msg, Some(&on_status)).expect("run");
    assert_eq!(preflights.load(Ordering::SeqCst), 1);
    assert!(
        statuses.lock().unwrap().join(" ").contains("degraded"),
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
        let s = test_session(&format!("{}/prefix", server.url), &dir);
        let mut on_msg = |_m: Message| -> Result<(), Error> { Ok(()) };
        let err = s.run(&mut on_msg, None).expect_err("run must fail");
        assert!(
            !err.to_string().contains(TOKEN),
            "raw error exposed for status {}",
            status
        );
        assert_eq!(calls.load(Ordering::SeqCst), 1, "status {}", status);
        assert_eq!(dest_hits.load(Ordering::SeqCst), 0, "redirect followed");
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
    s.run(&mut on_msg, Some(&no_status)).expect("run");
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
    s2.run(&mut on_msg2, Some(&no_status)).expect("run2");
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
    let err = s.run(&mut failing, None).expect_err("run must fail");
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
    s2.run(&mut ok, None).expect("run2");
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
    let err = s.run(&mut on_msg, None).expect_err("run must fail");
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
    s.run(&mut on_msg, None).expect("run");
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
    *s.verdict.lock().unwrap() = Some("fit".to_string());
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
        *s.verdict.lock().unwrap() = Some("fit".to_string());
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
    // Part 1: every connection drops immediately -> bounded retries.
    let server = start_server(Arc::new(move |_rec: &Recorded, _s: &mut TcpStream| {}));
    let dir = temp_dir("backoff");
    let s = test_session(&server.url, &dir);
    *s.verdict.lock().unwrap() = Some("fit".to_string());
    let delays: Arc<Mutex<Vec<Duration>>> = Arc::new(Mutex::new(Vec::new()));
    let dl = delays.clone();
    *s.wait_fn.lock().unwrap() = Box::new(move |_closed: &AtomicBool, d: Duration| {
        dl.lock().unwrap().push(d);
        Ok(())
    });
    let mut on_msg = |_m: Message| -> Result<(), Error> { Ok(()) };
    let err = s
        .run(&mut on_msg, None)
        .expect_err("run must hit the limit");
    error_code(&err, "RECONNECT_LIMIT");
    let deadline = Instant::now() + Duration::from_secs(5);
    while server.accepts.load(Ordering::SeqCst) < 9 && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(server.accepts.load(Ordering::SeqCst), 9, "attempts");
    assert_eq!(
        *delays.lock().unwrap(),
        vec![
            Duration::from_secs(1),
            Duration::from_secs(2),
            Duration::from_secs(4),
            Duration::from_secs(8),
            Duration::from_secs(16),
            Duration::from_secs(30),
            Duration::from_secs(30),
            Duration::from_secs(30),
        ]
    );
    // Cancelled before start: a clean Ok.
    s.cancel_run();
    let mut on_msg = |_m: Message| -> Result<(), Error> { Ok(()) };
    s.run(&mut on_msg, None).expect("cancelled run is Ok");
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
    *s2.verdict.lock().unwrap() = Some("fit".to_string());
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
    s2.run(&mut on_msg, None).expect("stability run");
    assert_eq!(
        *delays2.lock().unwrap(),
        vec![
            Duration::from_secs(1),
            Duration::from_secs(1),
            Duration::from_secs(2)
        ]
    );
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
        let _ = done_tx.send(sc.run(&mut on_msg, None));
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
    let legacy_ns = hash_fields(&["https://legacy.test/", TOKEN, "", "", "types=message"]);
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
        .handle_frame(&format!("echo-{}", TOKEN), b"{}", &mut on_msg, &no_status)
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
        s.handle_frame("cursor-1", data.as_bytes(), &mut on_msg, &no_status)
            .unwrap_or_else(|e| panic!("case {}: {:?}", name, e));
        let g = got.lock().unwrap();
        assert_eq!(g.len(), 1, "case {}", name);
        assert_eq!(g[0].text, want, "case {}", name);
        s.close();
    }
}
