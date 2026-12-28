//! Engine RAM lịch sử chat (chặng A — chưa UI, chưa persist đĩa).
//!
//! State per `(account, conv_id)`: danh sách tin trong RAM sắp cũ→mới,
//! dedupe theo `msg_id` (rỗng thì `cli_msg_id`), merge trang history
//! (node trả mới→cũ) và merge tin SSE (giữ quote SSE khi bản history
//! không có quote), trạng thái loading/loaded/error+retry, exhausted
//! (trang < limit hoặc 0 tin mới sau dedupe), cursor `before` = ts cũ
//! nhất, draft và bộ đếm unread / new-since-scroll.
//!
//! HTTP đi đúng đường `engine::Session` hiện có (token/session/base URL,
//! `Session::fetch_history` gọi `request_json`), không dựng client mới.

use std::collections::HashMap;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::engine::{
    guard_legacy_call_text, Error as EngineError, Message as EngineMessage, Session,
};

/// Số tin mỗi trang history (khớp SPEC §2: mở tải 100 tin gần nhất).
pub const HISTORY_PAGE_LIMIT: usize = 100;

#[derive(Clone, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Quote {
    pub msg_type: Option<i64>,
    pub ts: String,
    pub content: String,
    pub ttl: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryMedia {
    pub href: String,
    pub thumb: String,
    pub width: u32,
    pub height: u32,
}

/// Một tin trong lịch sử RAM. Các khóa theo record `/v1/history` của
/// node (`msg_id`, `cli_msg_id`, `ts`, `text`, `sender_name`, `from_uid`,
/// `is_self`, `is_group`, `msg_type`, `media{}`, `deleted`, `is_action`,
/// `source`) cộng `quote` chỉ có từ SSE (ZB-09).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HistoryMessage {
    pub msg_id: String,
    pub cli_msg_id: String,
    pub ts: i64,
    pub text: String,
    pub sender_name: String,
    pub from_uid: String,
    pub is_self: bool,
    pub is_group: bool,
    pub msg_type: String,
    pub media: Option<HistoryMedia>,
    pub deleted: bool,
    pub is_action: bool,
    pub source: String,
    pub quote: Option<Quote>,
}

impl HistoryMessage {
    /// Khóa dedupe: `msg_id`, rỗng thì `cli_msg_id`; cả hai rỗng thì không
    /// gộp (không được gộp nhầm hai tin khác nhau vì cùng khóa rỗng).
    pub fn dedupe_key(&self) -> Option<&str> {
        if !self.msg_id.is_empty() {
            Some(&self.msg_id)
        } else if !self.cli_msg_id.is_empty() {
            Some(&self.cli_msg_id)
        } else {
            None
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryError {
    pub status: u16,
    pub code: String,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum HistoryStatus {
    Idle,
    Loading,
    Loaded,
    Error(HistoryError),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Attempt {
    Initial,
    More,
}

#[derive(Clone, Debug)]
pub struct ConversationHistory {
    pub messages: Vec<HistoryMessage>,
    pub status: HistoryStatus,
    pub loading_more: bool,
    pub exhausted: bool,
    pub loaded_once: bool,
    pub draft: String,
    pub unread: usize,
    pub new_since_scroll: usize,
    attempt: Attempt,
}

impl Default for ConversationHistory {
    fn default() -> Self {
        Self {
            messages: Vec::new(),
            status: HistoryStatus::Idle,
            loading_more: false,
            exhausted: false,
            loaded_once: false,
            draft: String::new(),
            unread: 0,
            new_since_scroll: 0,
            attempt: Attempt::Initial,
        }
    }
}

impl ConversationHistory {
    /// Một request in-flight/hội thoại (trang đầu hoặc trang thêm).
    pub fn is_loading(&self) -> bool {
        self.status == HistoryStatus::Loading || self.loading_more
    }

    /// Cursor `before` cho trang kế = ts tin cũ nhất hiện có.
    pub fn cursor_before(&self) -> Option<i64> {
        self.messages.iter().map(|m| m.ts).min()
    }

    pub fn is_exhausted(&self) -> bool {
        self.exhausted
    }

    pub fn error(&self) -> Option<&HistoryError> {
        match &self.status {
            HistoryStatus::Error(e) => Some(e),
            _ => None,
        }
    }
}

type ConvKey = (String, String);

/// Store RAM nhiều hội thoại. Khóa ngoài giữ Mutex; HTTP chạy ngoài khóa
/// để lời gọi thứ hai thấy ngay trạng thái đang tải và không mở request
/// trùng.
#[derive(Default)]
pub struct ChatHistory {
    inner: Mutex<HashMap<ConvKey, ConversationHistory>>,
}

impl ChatHistory {
    pub fn new() -> Self {
        Self::default()
    }

    /// Chặng C: nạp sẵn tin từ file local (đọc ngay khi bật Lưu local, xem
    /// được offline) rồi để `open()` fetch bù từ node và khử trùng msg_id.
    /// Không đè RAM đã có (mở lại sau Thu về toast giữ nguyên).
    pub fn preload(&self, account: &str, conv_id: &str, mut messages: Vec<HistoryMessage>) {
        if messages.is_empty() {
            return;
        }
        let mut map = self.inner.lock().unwrap();
        let conv = map.entry(key(account, conv_id)).or_default();
        if conv.loaded_once || !conv.messages.is_empty() {
            return;
        }
        messages.sort_by_key(|m| m.ts);
        conv.messages = messages;
        conv.status = HistoryStatus::Loaded;
        conv.loaded_once = false;
        conv.exhausted = false;
    }

    /// Seed tin RAM đang có (toast/cards/SSE chưa mở cửa sổ) vào lịch sử
    /// hội thoại trước khi fetch bù. Khử trùng theo msg_id/cli_msg_id, không
    /// đếm unread. Nếu chưa nạp trang đầu, đặt Loading (khi sắp fetch) hoặc
    /// Loaded (offline) để UI phân biệt với rỗng thật.
    pub fn seed_ram(
        &self,
        account: &str,
        conv_id: &str,
        messages: Vec<HistoryMessage>,
        fetching: bool,
    ) -> usize {
        if messages.is_empty() {
            return 0;
        }
        let mut map = self.inner.lock().unwrap();
        let conv = map.entry(key(account, conv_id)).or_default();
        let added = merge_history_page(&mut conv.messages, messages);
        if added > 0 {
            conv.messages.sort_by_key(|m| m.ts);
        }
        if conv.status == HistoryStatus::Idle && !conv.messages.is_empty() {
            // Keep the cache fetchable: `open()` must transition to Loading
            // and issue the initial request rather than treating a seed as an
            // already-in-flight request.
            let _ = fetching;
            conv.status = HistoryStatus::Loaded;
        }
        added
    }

    /// Mở hội thoại: trang đầu `GET /v1/history?account=&thread=&limit=100`.
    /// No-op nếu đang tải hoặc đã tải xong (cache RAM; mở lại không fetch).
    pub fn open(&self, session: &Session, account: &str, conv_id: &str) {
        let key = key(account, conv_id);
        {
            let mut map = self.inner.lock().unwrap();
            let conv = map.entry(key.clone()).or_default();
            if conv.is_loading() || (conv.loaded_once && conv.status == HistoryStatus::Loaded) {
                return;
            }
            conv.status = HistoryStatus::Loading;
            conv.loading_more = false;
            conv.attempt = Attempt::Initial;
        }
        let result = session.fetch_history(conv_id, None, HISTORY_PAGE_LIMIT);
        let mut map = self.inner.lock().unwrap();
        let conv = map.entry(key).or_default();
        apply_initial_result(conv, result);
    }

    /// Tải thêm một trang cũ hơn với `before = ts cũ nhất`. No-op khi đang
    /// tải, chưa có state, đã exhausted hoặc chưa tải trang đầu.
    pub fn load_more(&self, session: &Session, account: &str, conv_id: &str) {
        let key = key(account, conv_id);
        let before = {
            let mut map = self.inner.lock().unwrap();
            let Some(conv) = map.get_mut(&key) else {
                return;
            };
            if conv.is_loading() || conv.exhausted || conv.messages.is_empty() {
                return;
            }
            let Some(before) = conv.cursor_before() else {
                return;
            };
            conv.loading_more = true;
            conv.attempt = Attempt::More;
            before
        };
        let result = session.fetch_history(conv_id, Some(before), HISTORY_PAGE_LIMIT);
        let mut map = self.inner.lock().unwrap();
        if let Some(conv) = map.get_mut(&key) {
            apply_more_result(conv, result);
        }
    }

    /// Thử lại đúng thao tác vừa lỗi (trang đầu hoặc trang thêm), giữ
    /// nguyên RAM đã có; no-op nếu đang tải hoặc không ở trạng thái Error.
    pub fn retry(&self, session: &Session, account: &str, conv_id: &str) {
        let key = key(account, conv_id);
        let (attempt, before) = {
            let mut map = self.inner.lock().unwrap();
            let Some(conv) = map.get_mut(&key) else {
                return;
            };
            if conv.is_loading() || !matches!(conv.status, HistoryStatus::Error(_)) {
                return;
            }
            match conv.attempt {
                Attempt::Initial => {
                    conv.status = HistoryStatus::Loading;
                    conv.loading_more = false;
                    (Attempt::Initial, None)
                }
                Attempt::More => match conv.cursor_before() {
                    Some(before) => {
                        conv.status = HistoryStatus::Loaded;
                        conv.loading_more = true;
                        (Attempt::More, Some(before))
                    }
                    None => {
                        conv.attempt = Attempt::Initial;
                        conv.status = HistoryStatus::Loading;
                        conv.loading_more = false;
                        (Attempt::Initial, None)
                    }
                },
            }
        };
        let result = session.fetch_history(conv_id, before, HISTORY_PAGE_LIMIT);
        let mut map = self.inner.lock().unwrap();
        if let Some(conv) = map.get_mut(&key) {
            match attempt {
                Attempt::Initial => apply_initial_result(conv, result),
                Attempt::More => apply_more_result(conv, result),
            }
        }
    }

    /// Merge một tin SSE (đã parse bởi engine) vào state của hội thoại.
    /// Trùng khóa dedupe thì không nhân đôi; quote SSE được giữ/đè lên bản
    /// history không quote. Tin mới đếm unread + new-since-scroll.
    pub fn apply_sse(&self, account: &str, conv_id: &str, message: &EngineMessage) -> bool {
        self.apply_sse_message(account, conv_id, message_from_sse(message))
    }

    /// Biến thể nhận thẳng [`HistoryMessage`] (UI/dữ liệu đã chuẩn hóa).
    pub fn apply_sse_message(
        &self,
        account: &str,
        conv_id: &str,
        message: HistoryMessage,
    ) -> bool {
        let mut map = self.inner.lock().unwrap();
        let conv = map.entry(key(account, conv_id)).or_default();
        let is_self = message.is_self;
        let added = merge_one(&mut conv.messages, message);
        if added {
            // `merge_one` đã gộp theo khóa nên tin trùng không tới đây.
            conv.messages.sort_by_key(|m| m.ts);
            if !is_self {
                conv.unread += 1;
                conv.new_since_scroll += 1;
            }
        }
        added
    }

    /// Giữ draft trong state của hội thoại.
    pub fn set_draft(&self, account: &str, conv_id: &str, draft: impl Into<String>) {
        let mut map = self.inner.lock().unwrap();
        map.entry(key(account, conv_id)).or_default().draft = draft.into();
    }

    /// Người dùng đã cuộn xuống đáy: xóa badge unread / tin mới.
    pub fn mark_scrolled_to_bottom(&self, account: &str, conv_id: &str) {
        let mut map = self.inner.lock().unwrap();
        if let Some(conv) = map.get_mut(&key(account, conv_id)) {
            conv.unread = 0;
            conv.new_since_scroll = 0;
        }
    }

    /// Ảnh chụp state để UI đọc (clone; store vẫn giữ RAM).
    pub fn snapshot(&self, account: &str, conv_id: &str) -> ConversationHistory {
        self.inner
            .lock()
            .unwrap()
            .get(&key(account, conv_id))
            .cloned()
            .unwrap_or_default()
    }

    pub fn draft(&self, account: &str, conv_id: &str) -> String {
        self.inner
            .lock()
            .unwrap()
            .get(&key(account, conv_id))
            .map(|c| c.draft.clone())
            .unwrap_or_default()
    }

    /// Giải phóng RAM một hội thoại (chặng B dùng cho Tắt hẳn).
    pub fn remove(&self, account: &str, conv_id: &str) {
        self.inner.lock().unwrap().remove(&key(account, conv_id));
    }
}

fn key(account: &str, conv_id: &str) -> ConvKey {
    (account.to_string(), conv_id.to_string())
}

fn apply_initial_result(
    conv: &mut ConversationHistory,
    result: Result<Value, EngineError>,
) {
    match result {
        Ok(data) => match parse_history_page(&data) {
            Ok(page) => {
                let page_len = page.len();
                let added = merge_history_page(&mut conv.messages, page);
                conv.messages.sort_by_key(|m| m.ts);
                conv.exhausted = page_len < HISTORY_PAGE_LIMIT || added == 0;
                conv.status = HistoryStatus::Loaded;
                conv.loaded_once = true;
                conv.loading_more = false;
                conv.attempt = Attempt::Initial;
            }
            Err(message) => {
                conv.status = HistoryStatus::Error(HistoryError {
                    status: 0,
                    code: "PROTOCOL".to_string(),
                    message,
                });
                conv.loading_more = false;
            }
        },
        Err(error) => {
            conv.status = HistoryStatus::Error(history_error(&error));
            conv.loading_more = false;
        }
    }
}

fn apply_more_result(conv: &mut ConversationHistory, result: Result<Value, EngineError>) {
    match result {
        Ok(data) => match parse_history_page(&data) {
            Ok(page) => {
                let page_len = page.len();
                let added = merge_history_page(&mut conv.messages, page);
                conv.messages.sort_by_key(|m| m.ts);
                conv.exhausted = page_len < HISTORY_PAGE_LIMIT || added == 0;
                conv.status = HistoryStatus::Loaded;
                conv.loaded_once = true;
                conv.loading_more = false;
            }
            Err(message) => {
                conv.status = HistoryStatus::Error(HistoryError {
                    status: 0,
                    code: "PROTOCOL".to_string(),
                    message,
                });
                conv.loading_more = false;
            }
        },
        Err(error) => {
            conv.status = HistoryStatus::Error(history_error(&error));
            conv.loading_more = false;
        }
    }
}

fn history_error(error: &EngineError) -> HistoryError {
    HistoryError {
        status: error.status,
        code: error.code.clone(),
        message: error.message().to_string(),
    }
}

/// Chuyển tin engine (toast/SSE) sang record lịch sử để seed RAM.
pub fn history_message_from_engine(message: &EngineMessage) -> HistoryMessage {
    message_from_sse(message)
}

fn message_from_sse(message: &EngineMessage) -> HistoryMessage {
    let quote = if message.quote_msg_type.is_some() || !message.quote_content.is_empty() {
        Some(Quote {
            msg_type: message.quote_msg_type,
            ts: message.quote_ts.clone(),
            content: message.quote_content.clone(),
            ttl: message.quote_ttl,
        })
    } else {
        None
    };
    HistoryMessage {
        msg_id: if message.msg_id.is_empty() {
            message.message_id.clone()
        } else {
            message.msg_id.clone()
        },
        cli_msg_id: message.cli_msg_id.clone(),
        ts: message.timestamp,
        text: message.text.clone(),
        sender_name: message.sender.clone(),
        from_uid: message.owner_uid.clone(),
        is_self: false,
        is_group: message.is_group,
        msg_type: String::new(),
        media: message.media.as_ref().map(|m| HistoryMedia {
            href: m.href.clone(),
            thumb: m.thumb.clone(),
            width: m.width,
            height: m.height,
        }),
        deleted: false,
        is_action: false,
        source: "sse".to_string(),
        quote,
    }
}

/// Merge một trang history (node trả mới→cũ) vào list cũ→mới; trả số tin
/// mới thêm (không tính tin trùng khóa).
fn merge_history_page(messages: &mut Vec<HistoryMessage>, page: Vec<HistoryMessage>) -> usize {
    let mut added = 0;
    for message in page {
        if merge_one(messages, message) {
            added += 1;
        }
    }
    added
}

/// Merge một tin theo khóa dedupe. Trùng khóa thì cập nhật tại chỗ, giữ
/// quote cũ nếu bản mới không có quote (history thiếu quote không được
/// xóa quote đã ghép từ SSE). Trả true nếu là tin mới.
fn merge_one(messages: &mut Vec<HistoryMessage>, incoming: HistoryMessage) -> bool {
    if let Some(key) = incoming.dedupe_key().map(str::to_string) {
        if let Some(existing) = messages
            .iter_mut()
            .find(|m| m.dedupe_key() == Some(key.as_str()))
        {
            let mut merged = incoming;
            if merged.quote.is_none() {
                merged.quote = existing.quote.clone();
            }
            *existing = merged;
            return false;
        }
    }
    messages.push(incoming);
    true
}

fn parse_history_page(data: &Value) -> Result<Vec<HistoryMessage>, String> {
    let array = if let Some(a) = data.as_array() {
        a
    } else if let Some(a) = data.get("messages").and_then(Value::as_array) {
        a
    } else if let Some(a) = data.get("history").and_then(Value::as_array) {
        a
    } else if let Some(a) = data.get("items").and_then(Value::as_array) {
        a
    } else {
        return Err("The history response is missing its messages array.".to_string());
    };
    Ok(array.iter().filter_map(parse_history_message).collect())
}

fn parse_history_message(value: &Value) -> Option<HistoryMessage> {
    let obj = value.as_object()?;
    let text = string_field(obj.get("text"))
        .or_else(|| string_field(obj.get("content")))
        .unwrap_or_default();
    let text = guard_legacy_call_text(&text);
    let sender_name = string_field(obj.get("sender_name"))
        .or_else(|| string_field(obj.get("sender")))
        .unwrap_or_default();
    let from_uid = id_field(obj.get("from_uid"))
        .or_else(|| id_field(obj.get("uidFrom")))
        .unwrap_or_default();
    let ts = obj
        .get("ts")
        .and_then(|v| {
            v.as_i64()
                .or_else(|| v.as_f64().map(|f| f as i64))
                .or_else(|| v.as_str().and_then(|s| s.trim().parse::<i64>().ok()))
        })
        .unwrap_or(0);
    let media = obj.get("media").and_then(parse_media);
    let quote = obj.get("quote").and_then(parse_quote);
    Some(HistoryMessage {
        msg_id: id_field(obj.get("msg_id")).unwrap_or_default(),
        cli_msg_id: id_field(obj.get("cli_msg_id")).unwrap_or_default(),
        ts,
        text,
        sender_name,
        from_uid,
        is_self: obj.get("is_self").and_then(Value::as_bool).unwrap_or(false),
        is_group: obj
            .get("is_group")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        msg_type: id_field(obj.get("msg_type")).unwrap_or_default(),
        media,
        deleted: obj
            .get("deleted")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        is_action: obj
            .get("is_action")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        source: string_field(obj.get("source")).unwrap_or_default(),
        quote,
    })
}

fn parse_media(value: &Value) -> Option<HistoryMedia> {
    let obj = value.as_object()?;
    let href = string_field(obj.get("href"))
        .or_else(|| string_field(obj.get("url")))
        .unwrap_or_default();
    let thumb = string_field(obj.get("thumb"))
        .or_else(|| string_field(obj.get("thumb_url")))
        .unwrap_or_default();
    let width = obj
        .get("width")
        .and_then(|v| v.as_u64())
        .unwrap_or(0)
        .min(u32::MAX as u64) as u32;
    let height = obj
        .get("height")
        .and_then(|v| v.as_u64())
        .unwrap_or(0)
        .min(u32::MAX as u64) as u32;
    if href.is_empty() && thumb.is_empty() && width == 0 && height == 0 {
        return None;
    }
    Some(HistoryMedia {
        href,
        thumb,
        width,
        height,
    })
}

fn parse_quote(value: &Value) -> Option<Quote> {
    let obj = value.as_object()?;
    let content = guard_legacy_call_text(&string_field(obj.get("content")).unwrap_or_default());
    let ts = id_field(obj.get("ts")).unwrap_or_default();
    let msg_type = obj.get("msg_type").and_then(|v| {
        v.as_i64()
            .or_else(|| v.as_str().and_then(|s| s.trim().parse::<i64>().ok()))
    });
    let ttl = obj.get("ttl").and_then(Value::as_i64).unwrap_or(0);
    if content.is_empty() && ts.is_empty() && msg_type.is_none() && ttl == 0 {
        return None;
    }
    Some(Quote {
        msg_type,
        ts,
        content,
        ttl,
    })
}

fn string_field(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn id_field(value: Option<&Value>) -> Option<String> {
    let value = value?;
    if let Some(s) = value.as_str() {
        return (!s.is_empty()).then(|| s.to_string());
    }
    if let Some(n) = value.as_i64() {
        return Some(n.to_string());
    }
    if let Some(n) = value.as_u64() {
        return Some(n.to_string());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::{Arc, Condvar, Mutex};
    use std::time::{Duration, Instant};

    fn ok_envelope(body: &str) -> String {
        format!(r#"{{"ok":true,"data":{body}}}"#)
    }

    fn page_body(items: &[(&str, i64, &str)]) -> String {
        let messages: Vec<String> = items
            .iter()
            .map(|(id, ts, text)| {
                format!(
                    r#"{{"msg_id":"{id}","cli_msg_id":"cli-{id}","ts":{ts},"text":"{text}","sender_name":"An","from_uid":"u1","is_self":false,"is_group":false,"msg_type":"text","media":{{}},"deleted":false,"is_action":false,"source":"history"}}"#
                )
            })
            .collect();
        ok_envelope(&format!(r#"{{"messages":[{}]}}"#, messages.join(",")))
    }

    /// Trang 100 tin hợp lệ (đủ limit nên chưa exhausted), ts tăng dần
    /// start..start+99; node trả mới→cũ.
    fn big_page_body(start: i64) -> String {
        let mut items = Vec::new();
        for i in (0..100).rev() {
            items.push((format!("m{}", start + i), start + i, format!("tin {}", start + i)));
        }
        let messages: Vec<String> = items
            .iter()
            .map(|(id, ts, text)| {
                format!(
                    r#"{{"msg_id":"{id}","cli_msg_id":"cli-{id}","ts":{ts},"text":"{text}","sender_name":"An","from_uid":"u1","is_self":false,"is_group":false,"msg_type":"text","media":{{}},"deleted":false,"is_action":false,"source":"history"}}"#
                )
            })
            .collect();
        ok_envelope(&format!(r#"{{"messages":[{}]}}"#, messages.join(",")))
    }

    fn make_session(url: &str) -> (Session, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "chat-history-a-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let session = Session::new(
            crate::engine::Options {
                node_url: url.to_string(),
                token: "synthetic".into(),
                account: "work".into(),
                thread: String::new(),
                trust_private_http: false,
            client_id: String::new(),
            },
            &dir,
        )
        .expect("session");
        (session, dir)
    }

    struct FixtureServer {
        url: String,
        hits: Arc<AtomicUsize>,
        requests: Arc<Mutex<Vec<String>>>,
        stop: Arc<AtomicBool>,
        join: Option<std::thread::JoinHandle<()>>,
    }

    impl FixtureServer {
        fn start(replies: Vec<(u16, String)>) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let addr = listener.local_addr().unwrap();
            let hits = Arc::new(AtomicUsize::new(0));
            let requests = Arc::new(Mutex::new(Vec::new()));
            let queue = Arc::new(Mutex::new(VecDeque::from(replies)));
            let stop = Arc::new(AtomicBool::new(false));
            let h = hits.clone();
            let reqs = requests.clone();
            let q = queue.clone();
            let st = stop.clone();
            let join = std::thread::spawn(move || {
                for stream in listener.incoming() {
                    if st.load(Ordering::SeqCst) {
                        break;
                    }
                    let Ok(mut s) = stream else { continue };
                    let mut buf = [0u8; 8192];
                    let n = s.read(&mut buf).unwrap_or(0);
                    if n == 0 {
                        continue;
                    }
                    let req = String::from_utf8_lossy(&buf[..n]).into_owned();
                    let first = req.lines().next().unwrap_or("").to_string();
                    if !first.starts_with("GET ") {
                        continue;
                    }
                    h.fetch_add(1, Ordering::SeqCst);
                    reqs.lock().unwrap().push(req);
                    let (code, body) = q.lock().unwrap().pop_front().unwrap_or_else(|| {
                        (
                            500,
                            r#"{"ok":false,"error":{"code":"INTERNAL","message":"no reply queued"}}"#
                                .to_string(),
                        )
                    });
                    let reason = match code {
                        200 => "OK",
                        404 => "Not Found",
                        500 => "Internal Server Error",
                        _ => "Error",
                    };
                    let resp = format!(
                        "HTTP/1.1 {code} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = s.write_all(resp.as_bytes());
                    let _ = s.flush();
                }
            });
            Self {
                url: format!("http://{addr}"),
                hits,
                requests,
                stop,
                join: Some(join),
            }
        }

        fn hits(&self) -> usize {
            self.hits.load(Ordering::SeqCst)
        }

        fn request_at(&self, idx: usize) -> String {
            self.requests.lock().unwrap()[idx].clone()
        }
    }

    impl Drop for FixtureServer {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::SeqCst);
            let _ = std::net::TcpStream::connect(self.url.trim_start_matches("http://"));
            if let Some(j) = self.join.take() {
                let _ = j.join();
            }
        }
    }

    /// Server chặn từng request cho tới khi test thả, để thử đúng lúc
    /// một request đang in-flight.
    struct BlockingServer {
        url: String,
        hits: Arc<AtomicUsize>,
        arrived: Arc<(Mutex<usize>, Condvar)>,
        released: Arc<(Mutex<bool>, Condvar)>,
        stop: Arc<AtomicBool>,
        join: Option<std::thread::JoinHandle<()>>,
    }

    impl BlockingServer {
        fn start() -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let addr = listener.local_addr().unwrap();
            let hits = Arc::new(AtomicUsize::new(0));
            let arrived = Arc::new((Mutex::new(0usize), Condvar::new()));
            let released = Arc::new((Mutex::new(false), Condvar::new()));
            let stop = Arc::new(AtomicBool::new(false));
            let h = hits.clone();
            let arr = arrived.clone();
            let rel = released.clone();
            let st = stop.clone();
            let join = std::thread::spawn(move || {
                for stream in listener.incoming() {
                    if st.load(Ordering::SeqCst) {
                        break;
                    }
                    let Ok(mut s) = stream else { continue };
                    let mut buf = [0u8; 8192];
                    let n = s.read(&mut buf).unwrap_or(0);
                    if n == 0 {
                        continue;
                    }
                    let req = String::from_utf8_lossy(&buf[..n]).into_owned();
                    let first = req.lines().next().unwrap_or("").to_string();
                    if !first.starts_with("GET ") {
                        continue;
                    }
                    h.fetch_add(1, Ordering::SeqCst);
                    {
                        let (lock, cv) = &*arr;
                        let mut count = lock.lock().unwrap();
                        *count += 1;
                        cv.notify_all();
                    }
                    {
                        let (lock, cv) = &*rel;
                        let mut open = lock.lock().unwrap();
                        while !*open {
                            open = cv.wait(open).unwrap();
                        }
                    }
                    let is_more = first.contains("before=101");
                    let body = if is_more {
                        page_body(&[("m101", 101, "biên"), ("m100", 100, "cũ 100"), ("m99", 99, "cũ 99")])
                    } else {
                        big_page_body(101)
                    };
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = s.write_all(resp.as_bytes());
                    let _ = s.flush();
                }
            });
            Self {
                url: format!("http://{addr}"),
                hits,
                arrived,
                released,
                stop,
                join: Some(join),
            }
        }

        fn hits(&self) -> usize {
            self.hits.load(Ordering::SeqCst)
        }

        fn block_next(&self) {
            let (lock, cv) = &*self.arrived;
            *lock.lock().unwrap() = 0;
            let (rlock, _) = &*self.released;
            *rlock.lock().unwrap() = false;
            let _ = cv;
        }

        fn wait_arrived(&self, count: usize) -> bool {
            let (lock, cv) = &*self.arrived;
            let deadline = Instant::now() + Duration::from_secs(5);
            let mut current = lock.lock().unwrap();
            while *current < count {
                let left = deadline.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    return false;
                }
                let (guard, timeout) = cv.wait_timeout(current, left).unwrap();
                current = guard;
                if timeout.timed_out() && *current < count {
                    return false;
                }
            }
            true
        }

        fn release(&self) {
            let (lock, cv) = &*self.released;
            *lock.lock().unwrap() = true;
            cv.notify_all();
        }
    }

    impl Drop for BlockingServer {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::SeqCst);
            self.release();
            let _ = std::net::TcpStream::connect(self.url.trim_start_matches("http://"));
            if let Some(j) = self.join.take() {
                let _ = j.join();
            }
        }
    }

    /// (a) open = đúng 1 GET limit=100, parse + sort cũ→mới.
    #[test]
    fn history_a_open_one_get_limit_100_parses_sorted_old_to_new() {
        let body = page_body(&[("m3", 300, "ba"), ("m2", 200, "hai"), ("m1", 100, "một")]);
        let server = FixtureServer::start(vec![(200, body)]);
        let (session, _dir) = make_session(&server.url);
        let store = ChatHistory::new();
        store.open(&session, "work", "conv1");
        assert_eq!(server.hits(), 1, "open = đúng 1 GET");
        let req = server.request_at(0);
        assert!(req.starts_with("GET /v1/history?"), "request: {req}");
        assert!(req.contains("account=work"), "request: {req}");
        assert!(req.contains("thread=conv1"), "request: {req}");
        assert!(req.contains("limit=100"), "request: {req}");
        assert!(!req.contains("before="), "open không có before: {req}");
        assert!(req.contains("Authorization: Bearer synthetic"), "token hiện có");
        let snap = store.snapshot("work", "conv1");
        assert_eq!(snap.status, HistoryStatus::Loaded);
        let texts: Vec<_> = snap.messages.iter().map(|m| m.text.as_str()).collect();
        assert_eq!(texts, vec!["một", "hai", "ba"], "sort cũ→mới");
        assert_eq!(snap.messages[0].ts, 100);
        assert_eq!(snap.messages[0].cli_msg_id, "cli-m1");
        assert_eq!(snap.messages[0].sender_name, "An");
        assert!(!snap.messages[0].is_self);
        assert_eq!(snap.cursor_before(), Some(100));
        assert!(snap.exhausted, "trang 3 < 100 tin => exhausted");
        assert!(snap.loaded_once);
        assert!(!snap.is_loading());
        // Mở lại khi đã loaded: cache RAM, không fetch thêm.
        store.open(&session, "work", "conv1");
        assert_eq!(server.hits(), 1, "open lại không fetch");
    }

    /// (b) load_more = +1 GET before=ts cũ nhất, tin biên trùng bị dedupe.
    #[test]
    fn history_b_load_more_uses_oldest_cursor_and_dedupes_boundary() {
        let first = big_page_body(101); // 100 tin ts 101..=200
        let second = page_body(&[
            ("m101", 101, "biên lặp"),
            ("m100", 100, "cũ 100"),
            ("m99", 99, "cũ 99"),
        ]);
        let server = FixtureServer::start(vec![(200, first), (200, second)]);
        let (session, _dir) = make_session(&server.url);
        let store = ChatHistory::new();
        store.open(&session, "work", "conv1");
        assert_eq!(server.hits(), 1);
        let snap = store.snapshot("work", "conv1");
        assert_eq!(snap.messages.len(), 100);
        assert!(!snap.exhausted, "đủ 100 tin => còn trang");
        assert_eq!(snap.cursor_before(), Some(101));

        store.load_more(&session, "work", "conv1");
        assert_eq!(server.hits(), 2, "load_more = +1 GET");
        let req = server.request_at(1);
        assert!(req.starts_with("GET /v1/history?"), "request: {req}");
        assert!(req.contains("before=101"), "before = ts cũ nhất: {req}");
        assert!(req.contains("limit=100"), "request: {req}");
        let snap = store.snapshot("work", "conv1");
        assert_eq!(snap.status, HistoryStatus::Loaded);
        assert_eq!(snap.messages.len(), 102, "tin biên trùng bị dedupe");
        assert_eq!(
            snap.messages.iter().filter(|m| m.msg_id == "m101").count(),
            1,
            "chỉ một m101"
        );
        assert_eq!(snap.messages.first().unwrap().ts, 99);
        assert_eq!(snap.messages.last().unwrap().ts, 200);
        let ts: Vec<_> = snap.messages.iter().map(|m| m.ts).collect();
        let mut sorted = ts.clone();
        sorted.sort();
        assert_eq!(ts, sorted, "vẫn cũ→mới");
        assert!(snap.exhausted, "trang 3 < 100 => exhausted");
        // Hết trang: load_more nữa = 0 HTTP.
        store.load_more(&session, "work", "conv1");
        assert_eq!(server.hits(), 2, "exhausted không fetch thêm");
    }

    /// (c) SSE merge trùng msg_id không nhân đôi, quote SSE được giữ.
    #[test]
    fn history_c_sse_merge_dedupes_and_keeps_quote() {
        let body = page_body(&[("m1", 100, "history không quote")]);
        let server = FixtureServer::start(vec![(200, body)]);
        let (session, _dir) = make_session(&server.url);
        let store = ChatHistory::new();
        store.open(&session, "work", "conv1");
        assert_eq!(store.snapshot("work", "conv1").messages.len(), 1);

        // SSE trùng msg_id m1 nhưng có quote: không nhân đôi, quote thắng.
        let mut sse = EngineMessage::display_only("work", "conv1", "conv1", "An", "history không quote", "m1", false, 100);
        sse.quote_msg_type = Some(1);
        sse.quote_ts = "99".into();
        sse.quote_content = "tin gốc".into();
        sse.quote_ttl = 7;
        assert!(!store.apply_sse("work", "conv1", &sse), "trùng msg_id");
        let snap = store.snapshot("work", "conv1");
        assert_eq!(snap.messages.len(), 1, "không nhân đôi");
        let quote = snap.messages[0].quote.as_ref().expect("quote SSE được giữ");
        assert_eq!(quote.content, "tin gốc");
        assert_eq!(quote.ts, "99");
        assert_eq!(quote.msg_type, Some(1));
        assert_eq!(snap.unread, 0, "tin trùng không đếm unread");
        assert_eq!(snap.new_since_scroll, 0);

        // SSE mới: thêm 1 tin, đếm unread/new-since-scroll.
        let mut fresh = EngineMessage::display_only("work", "conv1", "conv1", "An", "mới", "m2", false, 200);
        fresh.quote_msg_type = Some(1);
        fresh.quote_content = "được quote".into();
        assert!(store.apply_sse("work", "conv1", &fresh));
        assert!(!store.apply_sse("work", "conv1", &fresh), "gửi lặp cùng SSE");
        let snap = store.snapshot("work", "conv1");
        assert_eq!(snap.messages.len(), 2, "dedupe SSE");
        assert_eq!(snap.messages[1].msg_id, "m2");
        assert_eq!(snap.messages[1].quote.as_ref().unwrap().content, "được quote");
        assert_eq!(snap.unread, 1);
        assert_eq!(snap.new_since_scroll, 1);
        store.mark_scrolled_to_bottom("work", "conv1");
        assert_eq!(store.snapshot("work", "conv1").unread, 0);
        assert_eq!(store.snapshot("work", "conv1").new_since_scroll, 0);

        // Merge đè bản history không quote lên tin đã có quote SSE: quote còn.
        let mut list = snap.messages.clone();
        let history_no_quote = HistoryMessage {
            quote: None,
            text: "bản history đè".into(),
            ..list[1].clone()
        };
        assert_eq!(merge_history_page(&mut list, vec![history_no_quote]), 0);
        assert_eq!(list.len(), 2);
        assert_eq!(
            list[1].quote.as_ref().map(|q| q.content.as_str()),
            Some("được quote"),
            "history không quote không xóa quote SSE"
        );
        // Draft giữ trong state.
        store.set_draft("work", "conv1", "nháp đang gõ");
        assert_eq!(store.draft("work", "conv1"), "nháp đang gõ");
        assert_eq!(store.snapshot("work", "conv1").draft, "nháp đang gõ");
    }

    /// (d) lỗi 404/500 giữ RAM + retry fetch lại đúng 1.
    #[test]
    fn history_d_errors_keep_ram_and_retry_fetches_exactly_once() {
        let not_found = r#"{"ok":false,"error":{"code":"NOT_FOUND","message":"no history"}}"#
            .to_string();
        let internal = r#"{"ok":false,"error":{"code":"INTERNAL","message":"synthetic 500"}}"#
            .to_string();
        let first = big_page_body(101);
        let older = page_body(&[("m100", 100, "cũ 100"), ("m99", 99, "cũ 99")]);
        let server = FixtureServer::start(vec![
            (404, not_found),
            (200, page_body(&[("m1", 100, "một")])),
            (200, first),
            (500, internal.clone()),
            (200, older.clone()),
        ]);
        let (session, _dir) = make_session(&server.url);
        let store = ChatHistory::new();

        // Lỗi 404 khi mở: state Error, không bịa dữ liệu.
        store.open(&session, "work", "conv1");
        assert_eq!(server.hits(), 1);
        let snap = store.snapshot("work", "conv1");
        assert!(matches!(snap.status, HistoryStatus::Error(_)));
        assert_eq!(snap.messages.len(), 0, "không bịa dữ liệu");
        assert_eq!(snap.error().unwrap().status, 404);

        // Retry: đúng 1 GET, nạp trang đầu.
        store.retry(&session, "work", "conv1");
        assert_eq!(server.hits(), 2, "retry fetch lại đúng 1");
        let snap = store.snapshot("work", "conv1");
        assert_eq!(snap.status, HistoryStatus::Loaded);
        assert_eq!(snap.messages.len(), 1);
        assert_eq!(snap.messages[0].text, "một");

        // Lỗi 500 khi load_more: giữ nguyên RAM 100 tin đã có.
        let store2 = ChatHistory::new();
        let server2 = FixtureServer::start(vec![
            (200, big_page_body(101)),
            (500, internal.clone()),
            (200, older.clone()),
        ]);
        let (session2, _dir2) = make_session(&server2.url);
        store2.open(&session2, "work", "conv2");
        assert_eq!(server2.hits(), 1);
        store2.load_more(&session2, "work", "conv2");
        assert_eq!(server2.hits(), 2);
        let snap = store2.snapshot("work", "conv2");
        assert!(matches!(snap.status, HistoryStatus::Error(_)));
        assert_eq!(snap.error().unwrap().status, 500);
        assert_eq!(snap.messages.len(), 100, "RAM cũ còn nguyên");
        assert!(!snap.is_loading());

        // Retry trang thêm: +1 GET before=101, dedupe tin biên.
        store2.retry(&session2, "work", "conv2");
        assert_eq!(server2.hits(), 3, "retry fetch lại đúng 1");
        let req = server2.request_at(2);
        assert!(req.contains("before=101"), "retry trang thêm giữ cursor: {req}");
        let snap = store2.snapshot("work", "conv2");
        assert_eq!(snap.status, HistoryStatus::Loaded);
        assert_eq!(snap.messages.len(), 102);
    }

    /// (e) đang loading gọi open/load_more không thêm HTTP.
    #[test]
    fn history_e_open_and_load_more_while_loading_add_no_http() {
        let server = BlockingServer::start();
        let (session, _dir) = make_session(&server.url);
        let store = ChatHistory::new();

        // Phase 1: trang đầu đang in-flight.
        std::thread::scope(|scope| {
            scope.spawn(|| store.open(&session, "work", "conv1"));
            assert!(server.wait_arrived(1), "request đầu đã tới server");
            assert_eq!(server.hits(), 1);
            assert!(store.snapshot("work", "conv1").is_loading());
            store.open(&session, "work", "conv1");
            store.load_more(&session, "work", "conv1");
            assert_eq!(server.hits(), 1, "đang loading: open/load_more 0 HTTP");
            server.release();
        });
        let snap = store.snapshot("work", "conv1");
        assert_eq!(snap.status, HistoryStatus::Loaded);
        assert_eq!(snap.messages.len(), 100);
        assert_eq!(server.hits(), 1);

        // Phase 2: load_more đang in-flight.
        server.block_next();
        std::thread::scope(|scope| {
            scope.spawn(|| store.load_more(&session, "work", "conv1"));
            assert!(server.wait_arrived(1), "request load_more đã tới server");
            assert_eq!(server.hits(), 2);
            assert!(store.snapshot("work", "conv1").is_loading());
            store.open(&session, "work", "conv1");
            store.load_more(&session, "work", "conv1");
            assert_eq!(server.hits(), 2, "đang loading: open/load_more 0 HTTP");
            server.release();
        });
        let snap = store.snapshot("work", "conv1");
        assert_eq!(snap.status, HistoryStatus::Loaded);
        assert_eq!(snap.messages.len(), 102);
        assert_eq!(server.hits(), 2);
    }

    fn seeded(id: &str, ts: i64, text: &str) -> HistoryMessage {
        HistoryMessage {
            msg_id: id.into(),
            cli_msg_id: String::new(),
            ts,
            text: text.into(),
            sender_name: "An".into(),
            from_uid: "u1".into(),
            is_self: false,
            is_group: false,
            msg_type: "text".into(),
            media: None,
            deleted: false,
            is_action: false,
            source: "sse".into(),
            quote: None,
        }
    }

    /// Seed RAM giữ nguyên khi history lỗi/rỗng; không có seed thì lỗi là Error,
    /// không bị nuốt thành Empty.
    #[test]
    fn seed_ram_survives_history_error_and_empty_page() {
        let server = FixtureServer::start(vec![
            (404, r#"{"ok":false,"error":{"code":"NOT_FOUND","message":"no history"}}"#.into()),
            (200, ok_envelope(r#"{"messages":[]}"#)),
        ]);
        let (session, _dir) = make_session(&server.url);
        let store = ChatHistory::new();
        let seeded_msgs = vec![
            seeded("ram1", 1_000, "tin toast 1"),
            seeded("ram2", 2_000, "tin toast 2"),
        ];
        assert_eq!(store.seed_ram("work", "conv1", seeded_msgs.clone(), true), 2);
        let before = store.snapshot("work", "conv1");
        assert_eq!(before.status, HistoryStatus::Loaded);
        assert!(!before.loaded_once, "seed must still allow initial history fetch");
        assert_eq!(before.messages.len(), 2);
        assert_eq!(store.seed_ram("work", "conv1", seeded_msgs, true), 0, "dedupe seed");

        store.open(&session, "work", "conv1");
        let failed = store.snapshot("work", "conv1");
        assert!(matches!(failed.status, HistoryStatus::Error(_)));
        assert_eq!(failed.error().unwrap().status, 404);
        assert_eq!(failed.messages.len(), 2, "lỗi history giữ tin seed");
        assert_eq!(failed.messages[0].text, "tin toast 1");

        store.retry(&session, "work", "conv1");
        let empty_ok = store.snapshot("work", "conv1");
        assert_eq!(empty_ok.status, HistoryStatus::Loaded);
        assert_eq!(empty_ok.messages.len(), 2, "page rỗng giữ tin seed");

        // Không seed: 404 phải là Error, không rơi về Empty/Loaded.
        let server2 = FixtureServer::start(vec![(
            404,
            r#"{"ok":false,"error":{"code":"NOT_FOUND","message":"no history"}}"#.into(),
        )]);
        let (session2, _dir2) = make_session(&server2.url);
        let bare = ChatHistory::new();
        bare.open(&session2, "work", "conv2");
        let snap = bare.snapshot("work", "conv2");
        assert!(matches!(snap.status, HistoryStatus::Error(_)));
        assert!(snap.messages.is_empty());
    }

    /// exhausted khi trang đủ limit nhưng 0 tin mới sau dedupe.
    #[test]
    fn history_exhausted_on_zero_new_after_dedupe() {
        let first = big_page_body(101);
        let duplicate_page = big_page_body(101);
        let server = FixtureServer::start(vec![(200, first), (200, duplicate_page)]);
        let (session, _dir) = make_session(&server.url);
        let store = ChatHistory::new();
        store.open(&session, "work", "conv1");
        assert!(!store.snapshot("work", "conv1").exhausted);
        store.load_more(&session, "work", "conv1");
        assert_eq!(server.hits(), 2);
        let snap = store.snapshot("work", "conv1");
        assert_eq!(snap.messages.len(), 100, "0 tin mới sau dedupe");
        assert!(snap.exhausted, "0 tin mới => exhausted");
        store.load_more(&session, "work", "conv1");
        assert_eq!(server.hits(), 2, "exhausted không fetch thêm");
    }

    #[test]
    fn legacy_raw_call_placeholder_in_history_and_quote_is_guarded() {
        let page = parse_history_page(&serde_json::json!({
            "messages": [
                {"msg_id": "old", "ts": 1, "text": " sendBubbleMessage ", "msg_type": "chat.recommended",
                 "quote": {"content": "sendBubbleMessage", "ts": "1", "msg_type": 0, "ttl": 0}},
                {"msg_id": "new", "ts": 2, "text": "Cuộc gọi", "msg_type": "chat.recommended"},
                {"msg_id": "miss", "ts": 3, "text": "Cuộc gọi nhỡ", "msg_type": "chat.recommended"},
                {"msg_id": "real", "ts": 4, "text": "sendBubbleMessage extra", "msg_type": "chat.text"}
            ]
        }))
        .unwrap();
        assert_eq!(page[0].text, "Cuộc gọi");
        assert_eq!(page[0].quote.as_ref().unwrap().content, "Cuộc gọi");
        assert_eq!(page[1].text, "Cuộc gọi");
        assert_eq!(page[2].text, "Cuộc gọi nhỡ");
        assert_eq!(page[3].text, "sendBubbleMessage extra", "substring must not be rewritten");
    }
}
