//! SSE stream reader and frame handling, ported from the Go build's
//! events.go. The reader buffers bytes until complete lines, so UTF-8
//! code points may span reads; a partial frame at EOF is never
//! acknowledged; both CR and LF are line terminators.

use std::time::{Duration, Instant};

use serde_json::Value;

use super::http::{BodySource, FlowErr};
use super::{failure, Error, HealthUpdate, Interaction, LoginUpdate, Message, Session, MAX_FRAME};

/// How a receive pass ended, in the Go build's terms: EOF and network
/// failures are reconnectable, a fatal `Error` is not.
pub enum RecvErr {
    Eof,
    Network,
    Cancelled,
    Fatal(Error),
    /// The stream delivered NOTHING for the whole silence window
    /// (the node's keepalive comments arrive at least every ~15s,
    /// so total silence means the connection died without closing:
    /// a half-open socket, a hung peer). Reconnectable — the
    /// client-side dead-man's switch of the self-check design.
    Silent,
    /// The status probe found the node's ground-truth health
    /// diverging from what this stream delivered and ordered a
    /// resubscribe, whose snapshot replay re-syncs the app.
    Resync,
    /// The receive watchdog's manifest poll found a real block: the
    /// reader stops and the session goes back to blocked + backoff
    /// (the blocking error itself is held by the watchdog).
    Blocked,
}

/// Total stream silence tolerated before the stream is declared
/// dead. The node sends an SSE keepalive comment after ~15s idle
/// (zrust serve), so 45s is three missed heartbeats.
pub const SILENCE_LIMIT: Duration = Duration::from_secs(45);

/// A source of body bytes for the SSE reader: the HTTP body in
/// production, a scripted byte slice in tests.
pub trait FrameSource {
    fn next_chunk(&mut self, out: &mut [u8]) -> Result<usize, RecvErr>;
}

impl FrameSource for BodySource {
    fn next_chunk(&mut self, out: &mut [u8]) -> Result<usize, RecvErr> {
        // The events stream lives until the peer ends it or the
        // session closes (which the pump reports as Cancelled) —
        // but NOT forever in silence: the pump deadline is the
        // dead-man's switch. A healthy stream delivers a keepalive
        // at least every ~15s; SILENCE_LIMIT of nothing at all
        // means the connection is dead without having closed, and
        // waiting for TCP to notice could take hours.
        let deadline = Instant::now() + SILENCE_LIMIT;
        match self.pump(deadline, out) {
            Ok(n) => Ok(n),
            Err(FlowErr::Eof) => Err(RecvErr::Eof),
            Err(FlowErr::Cancelled) => Err(RecvErr::Cancelled),
            Err(FlowErr::Deadline) => Err(RecvErr::Silent),
            Err(_) => Err(RecvErr::Network),
        }
    }
}

struct ByteReader<'a> {
    body: &'a mut dyn FrameSource,
    chunk: [u8; 16 << 10],
    pos: usize,
    end: usize,
}

impl ByteReader<'_> {
    fn next(&mut self) -> Result<u8, RecvErr> {
        loop {
            if self.pos < self.end {
                let b = self.chunk[self.pos];
                self.pos += 1;
                return Ok(b);
            }
            match self.body.next_chunk(&mut self.chunk) {
                Ok(n) => {
                    self.pos = 0;
                    self.end = n;
                }
                Err(e) => return Err(e),
            }
        }
    }
}

/// Read frames until EOF, a transport failure, or a dispatch error.
/// The dispatch callback receives the frame's id (the resume cursor)
/// and its raw data bytes.
pub fn read_sse(
    body: &mut dyn FrameSource,
    dispatch: &mut dyn FnMut(&str, &[u8]) -> Result<(), Error>,
) -> RecvErr {
    let mut reader = ByteReader {
        body,
        chunk: [0u8; 16 << 10],
        pos: 0,
        end: 0,
    };
    let mut line: Vec<u8> = Vec::new();
    let mut data: Vec<u8> = Vec::new();
    let mut id = String::new();
    let mut has_data = false;
    let mut first = true;
    let mut after_cr = false;
    let mut size: usize = 0;

    // Process one complete line; returns Err on a fatal dispatch error.
    macro_rules! process {
        () => {{
            let mut fatal: Option<Error> = None;
            if first {
                if line.starts_with(&[0xef, 0xbb, 0xbf]) {
                    line.drain(..3);
                }
                first = false;
            }
            if line.is_empty() {
                if has_data {
                    if let Err(e) = dispatch(&id, &data) {
                        fatal = Some(e);
                    }
                }
                data.clear();
                id.clear();
                has_data = false;
                size = 0;
            } else if line[0] != b':' {
                let (name, mut value): (&[u8], &[u8]) = match line.iter().position(|&c| c == b':') {
                    Some(i) => (&line[..i], &line[i + 1..]),
                    None => (&line[..], &[]),
                };
                if value.first() == Some(&b' ') {
                    value = &value[1..];
                }
                match name {
                    b"id" => {
                        if !value.contains(&0) {
                            id = String::from_utf8_lossy(value).into_owned();
                        }
                    }
                    b"data" => {
                        if has_data {
                            data.push(b'\n');
                        }
                        data.extend_from_slice(value);
                        has_data = true;
                    }
                    _ => {}
                }
            }
            fatal
        }};
    }

    loop {
        let b = match reader.next() {
            Ok(b) => b,
            Err(e) => return e,
        };
        if after_cr {
            after_cr = false;
            if b == b'\n' {
                continue;
            }
        }
        if b == b'\r' || b == b'\n' {
            if let Some(e) = process!() {
                return RecvErr::Fatal(e);
            }
            line.clear();
            after_cr = b == b'\r';
            continue;
        }
        size += 1;
        if size > MAX_FRAME {
            return RecvErr::Fatal(failure(
                "FRAME_TOO_LARGE",
                "The node sent an oversized event. Reconnect after checking the node.",
            ));
        }
        line.push(b);
    }
}

pub fn valid_cursor(s: &str) -> bool {
    s.len() <= super::MAX_CURSOR && s.bytes().all(|b| (32..=126).contains(&b))
}

fn string_field(m: &Value, key: &str) -> String {
    m.get(key)
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string()
}

fn id_field(m: &Value, key: &str) -> String {
    let s = string_field(m, key);
    if !s.is_empty() {
        return s;
    }
    if let Some(n) = m.get(key).and_then(|v| v.as_number()) {
        let s = n.to_string();
        if !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit()) {
            return s;
        }
    }
    String::new()
}

fn mention_ranges(msg: &Value, text: &str) -> Vec<std::ops::Range<usize>> {
    let Some(mentions) = msg.get("mentions").and_then(Value::as_array) else {
        return Vec::new();
    };
    // Zalo positions count UTF-16 units. A position inside a surrogate pair is
    // invalid; never use wire offsets directly to slice a UTF-8 Rust string.
    let mut units = 0;
    let mut boundaries = vec![(0, 0)];
    for (byte, c) in text.char_indices() {
        units += c.len_utf16();
        boundaries.push((units, byte + c.len_utf8()));
    }
    let mut ranges: Vec<_> = mentions
        .iter()
        .filter_map(|mention| {
            let pos = usize::try_from(mention.get("pos")?.as_u64()?).ok()?;
            let len = usize::try_from(mention.get("len")?.as_u64()?).ok()?;
            let end = pos.checked_add(len)?;
            let start = boundaries
                .binary_search_by_key(&pos, |&(unit, _)| unit)
                .ok()?;
            let end = boundaries
                .binary_search_by_key(&end, |&(unit, _)| unit)
                .ok()?;
            let range = boundaries[start].1..boundaries[end].1;
            (len > 1 && text.get(range.clone())?.starts_with('@')).then_some(range)
        })
        .collect();
    ranges.sort_unstable_by_key(|r| (r.start, r.end));
    let mut end = 0;
    ranges.retain(|range| {
        if range.start < end {
            return false;
        }
        end = range.end;
        true
    });
    ranges
}

impl Session {
    /// Handle one SSE frame. Mirrors the Go build's handleFrame step by
    /// step, including which failures are fatal (no acknowledgement) and
    /// which frames are skipped but acknowledged.
    pub(crate) fn handle_frame(
        &self,
        cursor: &str,
        data: &[u8],
        on_message: &mut dyn FnMut(Message) -> Result<(), Error>,
        status: &dyn Fn(&str),
        on_health: &dyn Fn(HealthUpdate),
        on_login: &dyn Fn(LoginUpdate),
    ) -> Result<(), Error> {
        if !valid_cursor(cursor) || cursor.contains(self.opts.token.as_str()) {
            return Err(failure(
                "CURSOR",
                "The node supplied an unsafe resume cursor. No progress was saved.",
            ));
        }
        let text = match std::str::from_utf8(data) {
            Ok(t) => t,
            Err(_) => {
                status("Skipped a malformed event.");
                return self.acknowledge(cursor, "");
            }
        };
        let env: Value = match serde_json::from_str(text) {
            Ok(v) => v,
            Err(_) => {
                status("Skipped a malformed event.");
                return self.acknowledge(cursor, "");
            }
        };
        if !env.is_object() {
            status("Skipped a malformed event.");
            return self.acknowledge(cursor, "");
        }
        // Never acknowledge a resync request until recovery has
        // actually completed.
        if string_field(&env, "type") == "resync" {
            return Err(failure(
                "RESYNC_REQUIRED",
                "The node requires history recovery. Progress was not advanced; reconnect after recovery or choose a fresh state directory.",
            ));
        }
        // Delivery negotiation is not a canonical event and has no resume ID.
        // Even an unexpected ID must never acknowledge or persist this control.
        if string_field(&env, "type") == "bus.provide" {
            let granted = env
                .get("granted")
                .and_then(Value::as_array)
                .is_some_and(|names| {
                    names
                        .iter()
                        .any(|name| name.as_str() == Some("interaction"))
                });
            self.interaction_granted
                .store(granted, super::Ordering::SeqCst);
            return Ok(());
        }
        let version = env.get("v").and_then(|v| v.as_i64());
        let timestamp = env.get("ts").and_then(|v| v.as_i64());
        if version != Some(1) || timestamp.is_none() {
            status("Skipped an unsupported event envelope.");
            return self.acknowledge(cursor, "");
        }
        let timestamp = timestamp.unwrap();
        let account = string_field(&env, "account");
        let kind = string_field(&env, "type");
        let tier = string_field(&env, "tier");
        let origin = string_field(&env, "origin");
        if account.is_empty()
            || kind.is_empty()
            || (tier != "A" && tier != "B")
            || (origin != "live" && origin != "backlog" && origin != "sync")
        {
            status("Skipped an unsupported event envelope.");
            return self.acknowledge(cursor, "");
        }
        if kind == "health" {
            // Connection health is published by the node itself
            // (zrust CONNECTION-HEALTH): a state transition of the
            // account's Zalo connection, not a chat message. Parse
            // it leniently like every other frame class: malformed
            // payloads are skipped but acknowledged.
            let payload = env.get("payload").cloned().unwrap_or(Value::Null);
            let state = string_field(&payload, "state");
            if state != "down" && state != "up" && state != "needs_login" {
                status("Skipped a malformed health event.");
                return self.acknowledge(cursor, "");
            }
            let update = HealthUpdate {
                account: account.clone(),
                state,
                since: payload.get("since").and_then(|v| v.as_i64()).unwrap_or(0),
                attempt: payload.get("attempt").and_then(|v| v.as_u64()).unwrap_or(0) as u32,
                last_error: string_field(&payload, "last_error"),
                downtime_ms: payload.get("downtime_ms").and_then(|v| v.as_i64()),
            };
            // Record every delivered health state: the status
            // probe cross-checks the node's ground truth against
            // exactly this record.
            *self.last_health.lock().unwrap() = Some(update.clone());
            on_health(update);
            return self.acknowledge(cursor, "");
        }
        if kind == "login_progress" {
            // QR-login progress from the login session running
            // inside serve (zrust QR-LOGIN-SPEED §2A): the QR
            // image travels inline in the `qr` phase. Parse
            // leniently like health: malformed payloads are
            // skipped but acknowledged.
            let payload = env.get("payload").cloned().unwrap_or(Value::Null);
            let phase = string_field(&payload, "phase");
            if !matches!(
                phase.as_str(),
                "qr" | "scanned" | "confirmed" | "expired" | "success" | "error"
            ) {
                status("Skipped a malformed login event.");
                return self.acknowledge(cursor, "");
            }
            on_login(LoginUpdate {
                account: account.clone(),
                phase,
                qr_png_b64: payload
                    .get("qr_png_b64")
                    .and_then(|v| v.as_str())
                    .map(str::to_string),
                expires_at_ms: payload.get("expires_at_ms").and_then(|v| v.as_i64()),
                attempt: payload.get("attempt").and_then(|v| v.as_u64()).unwrap_or(0) as u32,
                error: payload
                    .get("error")
                    .and_then(|v| v.as_str())
                    .map(str::to_string),
            });
            return self.acknowledge(cursor, "");
        }
        if kind != "message" {
            return self.acknowledge(cursor, "");
        }
        let thread = env.get("thread").cloned().unwrap_or(Value::Null);
        let payload = env.get("payload").cloned().unwrap_or(Value::Null);
        let msg = payload.get("msg").cloned().unwrap_or(Value::Null);
        if !thread.is_object() || !payload.is_object() || !msg.is_object() {
            status("Skipped a malformed message.");
            return self.acknowledge(cursor, "");
        }
        let self_flag = match payload.get("is_self") {
            Some(Value::Bool(b)) => *b,
            _ => {
                status("Skipped a message without its direction.");
                return self.acknowledge(cursor, "");
            }
        };
        if self_flag {
            return self.acknowledge(cursor, "");
        }
        let route = string_field(&payload, "thread");
        if route != "group" && route != "user" {
            status("Skipped a message with an unknown reply address type.");
            return self.acknowledge(cursor, "");
        }
        let conversation = string_field(&thread, "conv_id");
        let mid = id_field(&msg, "msgId");
        if conversation.is_empty() || mid.is_empty() {
            status("Skipped a message without its identity.");
            return self.acknowledge(cursor, "");
        }
        if !self.opts.account.is_empty() && account != self.opts.account {
            return Err(failure(
                "SCOPE",
                "The node sent an event outside the requested account. Progress was not advanced.",
            ));
        }
        if cursor.is_empty() {
            return Err(failure(
                "CURSOR",
                "The node sent a message without a resume cursor. Progress was not saved.",
            ));
        }
        let key = super::hash_fields(&[account.as_str(), conversation.as_str(), mid.as_str()]);
        let exists = {
            let st = self.state.lock().unwrap();
            st.seen.contains(&key)
        };
        // Deliver explicit, granted advisory replays as metadata, not arrivals.
        let replay_advisory = self.interaction_granted.load(super::Ordering::SeqCst)
            && env
                .get("extra")
                .and_then(|v| v.get("interaction"))
                .and_then(|v| v.get("can_reply"))
                .and_then(Value::as_bool)
                .is_some();
        if exists && !replay_advisory {
            return self.acknowledge(cursor, "");
        }
        let mut text = string_field(&msg, "content");
        if text.is_empty() {
            if let Some(content) = msg.get("content") {
                if content.is_object() {
                    text = string_field(content, "caption");
                }
            }
        }
        if text.is_empty() {
            text = media_label(&msg);
        }
        text = guard_legacy_call_text(&text);
        let mut sender = string_field(&msg, "dName");
        if sender.is_empty() {
            sender = id_field(&msg, "uidFrom");
        }
        let mut name = string_field(&thread, "name");
        if name.is_empty() || (route != "group" && name == conversation && !sender.is_empty()) {
            name = if route != "group" && !sender.is_empty() {
                sender.clone()
            } else {
                conversation.clone()
            };
        }
        let mentions = mention_ranges(&msg, &text);
        let mut message = Message::incoming(
            account.clone(),
            conversation.clone(),
            name,
            route == "group",
            sender,
            text,
            mid,
            timestamp,
            route,
            account,
            conversation,
            self.namespace.clone(),
        );
        if self.interaction_granted.load(super::Ordering::SeqCst) {
            if let Some(advisory) = env
                .get("extra")
                .and_then(|extra| extra.get("interaction"))
                .filter(|advisory| advisory.is_object())
            {
                message.interaction = Some(Interaction {
                    can_reply: advisory.get("can_reply").and_then(Value::as_bool),
                    reason: string_field(advisory, "reason"),
                    basis: string_field(advisory, "basis"),
                });
            }
        }
        // Preserve original wire metadata, never display labels or envelope ts.
        message.cli_msg_id = id_field(&msg, "cliMsgId");
        message.owner_uid = id_field(&msg, "uidFrom");
        message.quote_ts = id_field(&msg, "ts");
        message.quote_content = string_field(&msg, "content");
        message.quote_ttl = msg.get("ttl").and_then(Value::as_i64).unwrap_or(0);
        if string_field(&msg, "msgType") == "webchat"
            && msg.get("content").is_some_and(Value::is_string)
            && (msg.get("ttl").is_none() || msg.get("ttl").and_then(Value::as_i64).is_some())
        {
            message.quote_msg_type = Some(1);
        }
        message.mentions = mentions;
        message.media = parse_media(&env, &payload, &msg);
        message.attachment = parse_attachment(&env, &payload, &msg);
        message.advisory_update_only = exists;
        if let Err(err) = on_message(message) {
            if matches!(err.code.as_str(), "DELIVERY_TIMEOUT" | "DELIVERY_QUEUE_FULL") {
                return Err(err);
            }
            return Err(failure(
                "DELIVERY",
                "The notification could not be handled. Its position was not saved and it can be replayed.",
            ));
        }
        self.acknowledge(cursor, &key)
    }
}

// Any file/video/voice/ecard/unknown content object with a non-empty href is
// downloadable. Images keep the Media path (and their own button) so a photo
// never grows a second download button. Links, stickers, polls, locations and
// plain text are excluded; missing href means NOT_WIRED (no button).
fn parse_attachment(env: &Value, payload: &Value, msg: &Value) -> Option<super::Attachment> {
    let media = env
        .get("media")
        .or_else(|| payload.get("media"))
        .or_else(|| msg.get("media"));
    let source = media.or_else(|| msg.get("content"))?;
    if !source.is_object() {
        return None;
    }
    let msg_type = string_field(msg, "msgType");
    let kind = string_field(source, "kind");
    let excluded = matches!(
        msg_type.as_str(),
        "chat.photo" | "chat.gif" | "share.link" | "chat.link" | "chat.sticker"
            | "group.poll" | "chat.location" | "chat.text" | "webchat"
    ) || matches!(
        kind.as_str(),
        "image" | "photo" | "gif" | "chat.photo" | "chat.gif"
    );
    if excluded {
        return None;
    }
    let accepted = matches!(
        msg_type.as_str(),
        "share.file" | "chat.video" | "chat.voice" | "chat.ecard"
    ) || matches!(
        kind.as_str(),
        "file" | "document" | "attachment" | "video" | "voice" | "audio"
    ) || (source == msg.get("content").unwrap_or(&Value::Null)
        && !msg_type.is_empty()
        && msg_type != "chat.text");
    if !accepted {
        return None;
    }
    let href = string_field(source, "href");
    if href.is_empty() {
        return None;
    }
    let title = string_field(source, "title").trim().to_string();
    Some(super::Attachment { href, title })
}

// The normalized record puts media on the envelope/payload; older live frames
// carry the same href/thumb/params in msg.content. Do not treat file/video URLs
// as images merely because they have an href.
fn parse_media(env: &Value, payload: &Value, msg: &Value) -> Option<super::Media> {
    let media = env
        .get("media")
        .or_else(|| payload.get("media"))
        .or_else(|| msg.get("media"));
    let source = media.or_else(|| msg.get("content"))?;
    let kind = string_field(source, "kind");
    let photo = matches!(
        string_field(msg, "msgType").as_str(),
        "chat.photo" | "chat.gif"
    ) || matches!(
        kind.as_str(),
        "image" | "photo" | "gif" | "chat.photo" | "chat.gif"
    );
    if !source.is_object() || !photo {
        return None;
    }
    let href = string_field(source, "href");
    let thumb = string_field(source, "thumb");
    if href.is_empty() && thumb.is_empty() {
        return None;
    }
    let params = match source.get("params") {
        Some(Value::String(raw)) => serde_json::from_str(raw).unwrap_or(Value::Null),
        Some(value) => value.clone(),
        None => Value::Null,
    };
    let dimension = |name: &str| {
        source
            .get(name)
            .or_else(|| params.get(name))
            .and_then(Value::as_u64)
            .and_then(|n| u32::try_from(n).ok())
            .unwrap_or(0)
    };
    Some(super::Media {
        href,
        thumb,
        width: dimension("width"),
        height: dimension("height"),
    })
}

#[cfg(test)]
mod media_pipeline_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn envelope_media_preserves_urls_and_parsed_dimensions() {
        let env = json!({"media":{"kind":"image","href":"https://cdn.test/a?sig=x", "thumb":"https://cdn.test/t", "params":{"width":640,"height":480}}});
        let result = parse_media(&env, &Value::Null, &json!({})).unwrap();
        assert_eq!((result.width, result.height), (640, 480));
        assert_eq!(result.href, "https://cdn.test/a?sig=x");
        assert_eq!(result.thumb, "https://cdn.test/t");
    }

    #[test]
    fn legacy_photo_content_supports_string_params() {
        let msg = json!({"msgType":"chat.photo","content":{"href":"https://cdn.test/a","params":"{\"width\":123,\"height\":456}"}});
        let media = parse_media(&Value::Null, &Value::Null, &msg).unwrap();
        assert_eq!((media.width, media.height), (123, 456));
        assert_eq!(media.thumb, "");
    }

    #[test]
    fn files_and_text_are_not_decoded_as_images() {
        for kind in ["share.file", "chat.video", "webchat"] {
            assert!(parse_media(
                &Value::Null,
                &Value::Null,
                &json!({"msgType":kind,"content":{"href":"https://cdn.test/a"}})
            )
            .is_none());
        }
    }

    #[test]
    fn attachment_accepts_every_file_kind_with_href() {
        // Real share.file fixture shape: PDF, doc/xls, zip/rar, unknown extension.
        for title in [
            "Bang_ke_lam_san_tong_hop_khong_ky_moc.pdf",
            "hop_dong.docx",
            "bang_luong.xlsx",
            "archive.zip",
            "rar-file.rar",
            "no_extension_file",
            "",
        ] {
            let msg = json!({"msgType":"share.file","content":{"href":"https://cdn.test/f","title":title}});
            let att = parse_attachment(&Value::Null, &Value::Null, &msg).unwrap();
            assert_eq!(att.href, "https://cdn.test/f");
            assert_eq!(att.title, title);
            assert!(parse_media(&Value::Null, &Value::Null, &msg).is_none());
        }
        for msg_type in ["chat.video", "chat.voice", "chat.ecard", "chat.unknown", "chat.future"] {
            let msg = json!({"msgType":msg_type,"content":{"href":"https://cdn.test/f","title":"clip"}});
            let att = parse_attachment(&Value::Null, &Value::Null, &msg).unwrap();
            assert_eq!((att.href.as_str(), att.title.as_str()), ("https://cdn.test/f", "clip"));
        }
        // Normalized media.kind paths (file/document/attachment/video/voice/audio).
        for kind in ["file", "document", "attachment", "video", "voice", "audio"] {
            let payload = json!({"media":{"kind":kind,"href":"https://cdn.test/f","title":"tien-trinh"}});
            let att = parse_attachment(&Value::Null, &payload, &json!({"msgType":kind})).unwrap();
            assert_eq!(att.title, "tien-trinh", "{kind}");
        }
        // Envelope media wins as the source, title trimmed.
        let env = json!({"media":{"kind":"file","href":"https://cdn.test/f","title":"  a.pdf  "}});
        let att = parse_attachment(&env, &Value::Null, &json!({"msgType":"share.file"})).unwrap();
        assert_eq!(att.title, "a.pdf");
    }

    #[test]
    fn attachment_excludes_images_links_stickers_polls_location_text_and_empty_href() {
        for msg_type in [
            "chat.photo", "chat.gif", "share.link", "chat.link", "chat.sticker",
            "group.poll", "chat.location", "chat.text", "webchat",
        ] {
            let msg = json!({"msgType":msg_type,"content":{"href":"https://cdn.test/f","title":"x"}});
            assert!(parse_attachment(&Value::Null, &Value::Null, &msg).is_none(), "{msg_type}");
        }
        for kind in ["image", "photo", "gif", "chat.photo", "chat.gif"] {
            let payload = json!({"media":{"kind":kind,"href":"https://cdn.test/f"}});
            assert!(parse_attachment(&Value::Null, &payload, &json!({"msgType":"share.other"})).is_none(), "{kind}");
        }
        for href in [json!(""), json!(null), json!(42), json!(["https://cdn.test/f"])] {
            let msg = json!({"msgType":"share.file","content":{"href":href,"title":"a.pdf"}});
            assert!(parse_attachment(&Value::Null, &Value::Null, &msg).is_none(), "{href}");
        }
        // String content (plain text) and non-object content: no attachment.
        let text = json!({"msgType":"chat.text","content":"hello"});
        assert!(parse_attachment(&Value::Null, &Value::Null, &text).is_none());
        let missing = json!({"msgType":"share.file","content":{"title":"a.pdf"}});
        assert!(parse_attachment(&Value::Null, &Value::Null, &missing).is_none());
    }

    #[test]
    fn malformed_dimensions_remain_unknown_without_losing_errorable_url() {
        let payload = json!({"media":{"kind":"photo","href":"http://bad.test/a", "width":-1,"height":4294967296u64}});
        let media = parse_media(&Value::Null, &payload, &json!({})).unwrap();
        assert_eq!((media.width, media.height), (0, 0));
        assert_eq!(media.href, "http://bad.test/a");
    }
}

/// Derive a display label for a message whose content carries no text
/// or caption (photos, files, stickers, ...), so neither the popup nor
/// the recent-messages list ever shows an empty body for a media
/// message. A real text or caption always wins; this runs only when
/// both are empty.
const LEGACY_CALL_PLACEHOLDER: &str = "sendBubbleMessage";
const NEUTRAL_CALL_LABEL: &str = "Cuộc gọi";

/// Older nodes/records stored the internal placeholder `sendBubbleMessage`
/// as the call message text. Never show that identifier to the user.
/// Only an exact (trimmed, ASCII case-insensitive) match is rewritten so
/// real sentences containing the substring are preserved.
pub fn guard_legacy_call_text(text: &str) -> String {
    if text.trim().eq_ignore_ascii_case(LEGACY_CALL_PLACEHOLDER) {
        NEUTRAL_CALL_LABEL.to_string()
    } else {
        text.to_string()
    }
}

fn parse_content_params(content: &Value) -> Value {
    match content.get("params") {
        Some(Value::String(raw)) => serde_json::from_str(raw).unwrap_or(Value::Null),
        Some(value) => value.clone(),
        None => Value::Null,
    }
}

fn duration_seconds(params: &Value) -> Option<u64> {
    match params.get("duration") {
        Some(Value::Number(n)) => n
            .as_u64()
            .or_else(|| n.as_i64().filter(|v| *v > 0).map(|v| v as u64)),
        Some(Value::String(s)) => s.trim().parse::<u64>().ok(),
        _ => None,
    }
    .filter(|d| *d > 0)
}

fn recommended_call_label(content: &Value) -> String {
    let action = string_field(content, "action");
    if action == "recommened.misscall" {
        return "Cuộc gọi nhỡ".to_string();
    }
    if action != "recommened.calltime" {
        return NEUTRAL_CALL_LABEL.to_string();
    }
    let description = string_field(content, "description").trim().to_string();
    let base = if description.is_empty() {
        NEUTRAL_CALL_LABEL.to_string()
    } else {
        description
    };
    let params = parse_content_params(content);
    let Some(duration) = duration_seconds(&params) else {
        return base;
    };
    if duration < 60 {
        format!("{base} · {duration} giây")
    } else {
        format!("{base} · {} phút {:02} giây", duration / 60, duration % 60)
    }
}

pub fn media_label(msg: &Value) -> String {
    let msg_type = string_field(msg, "msgType");
    if msg_type == "chat.recommended" {
        return match msg.get("content").filter(|v| v.is_object()) {
            Some(content) => recommended_call_label(content),
            None => NEUTRAL_CALL_LABEL.to_string(),
        };
    }
    let mut title = String::new();
    if let Some(content) = msg.get("content") {
        if content.is_object() {
            title = string_field(content, "title");
        }
    }
    if msg_type == "share.file" {
        if !title.is_empty() {
            return format!("[File] {}", title);
        }
        return "[File]".to_string();
    }
    if !title.is_empty() {
        return guard_legacy_call_text(&title);
    }
    match msg_type.as_str() {
        "chat.photo" => "[Ảnh]".to_string(),
        "chat.video" => "[Video]".to_string(),
        "chat.gif" => "[GIF]".to_string(),
        "chat.voice" => "[Tin nhắn thoại]".to_string(),
        "chat.sticker" => "[Sticker]".to_string(),
        "chat.location" => "[Vị trí]".to_string(),
        "share.link" | "chat.link" => "[Liên kết]".to_string(),
        "group.poll" => "[Bình chọn]".to_string(),
        _ => "[Đính kèm]".to_string(),
    }
}
