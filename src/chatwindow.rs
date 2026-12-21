//! Chặng B1 — cửa sổ chat CPUI: state thuần (không GUI) cho nhiều cửa sổ,
//! thu về toast / tắt hẳn, logic scroll + badge "tin mới ↓", phân cách ngày,
//! gom tin cùng người gửi và nhớ vị trí/kích thước cửa sổ theo monitor.
//!
//! UI vẽ ở `chatwindow_cpui` (CPUI); module này không phụ thuộc cpui nên
//! test headless chạy trên Linux bằng `cargo test --offline --lib chatwindow::`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::chat_history::{ChatHistory, ConversationHistory, HistoryMessage, HistoryStatus};
pub use crate::conn_status::StreamLink;
use crate::winpos::WorkArea;

/// Kích thước mặc định của cửa sổ chat (logical px, SPEC §2).
pub const DEFAULT_WIDTH: f32 = 720.0;
pub const DEFAULT_HEIGHT: f32 = 860.0;
pub const MIN_WIDTH: f32 = 480.0;
pub const MIN_HEIGHT: f32 = 520.0;
/// Ngưỡng "gần đuôi" (px) coi như đang ở đáy.
pub const BOTTOM_EPS: f32 = 4.0;
/// Ngưỡng "gần đầu" (px) để gọi load_more thêm 100 tin.
pub const TOP_TRIGGER: f32 = 60.0;
/// Gom tin cùng người gửi nếu cách nhau ≤ 5 phút trong cùng ngày.
pub const GROUP_GAP_MS: i64 = 5 * 60 * 1000;
/// Giây lệch múi giờ Việt Nam cho nhãn ngày.
const VN_OFFSET_SECS: i64 = 7 * 3600;

/// Chặng C: tooltip nút Lưu local — nói rõ lưu văn bản trần trên máy này.
pub const SAVE_LOCAL_TOOLTIP: &str = "Lưu dạng văn bản trên máy này — không cloud/telemetry";
/// Placeholder composer (gửi thật = chặng B2).
pub const COMPOSER_PLACEHOLDER: &str = "Nhập tin nhắn... (Enter gửi · Shift+Enter xuống dòng)";
pub const EMPTY_TEXT: &str = "Chưa có tin nhắn";
pub const OFFLINE_BANNER: &str = "Mất kết nối node — vẫn xem lịch sử trong RAM";
pub const NEW_BADGE_TEXT: &str = "tin mới ↓";
pub const EXPAND_TOOLTIP: &str = "Mở cửa sổ chat";

// ---------------------------------------------------------------------------
// Nhớ vị trí/kích thước theo monitor (settings .env + winpos clamp)

/// Rect cửa sổ chat (logical px, số nguyên như winpos): x/y = góc trên-trái
/// ngoài, w/h = nội dung.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl ChatRect {
    pub fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }
    pub fn from_saved(s: crate::winpos::SavedWindow) -> Self {
        Self::new(s.x, s.y, s.w, s.h)
    }
    pub fn xf(self) -> f32 { self.x as f32 }
    pub fn yf(self) -> f32 { self.y as f32 }
    pub fn wf(self) -> f32 { self.w as f32 }
    pub fn hf(self) -> f32 { self.h as f32 }
}

/// Bản đồ monitor device → rect cửa sổ chat đã nhớ. Thiếu/hỏng thì rơi về
/// mặc định 720×860 canh giữa work area, không đụng cấu hình khác.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatPositions {
    #[serde(default)]
    pub by_monitor: BTreeMap<String, ChatRect>,
}

impl ChatPositions {
    /// Lưu rect cho monitor (host ghi .env khi đóng cửa sổ).
    pub fn remember(&mut self, monitor: &str, rect: ChatRect) {
        self.by_monitor.insert(monitor.to_string(), rect);
    }

    pub fn get(&self, monitor: &str) -> Option<ChatRect> {
        self.by_monitor.get(monitor).copied()
    }

    /// Rect khởi tạo: mặc định 720×860 canh giữa work area; có bản nhớ thì
    /// clamp lại vào work area hiện tại (đổi monitor / taskbar / scale).
    pub fn restore(&self, monitor: &str, work: WorkArea) -> ChatRect {
        let desired = self.get(monitor).unwrap_or_else(|| default_rect(work));
        clamp_rect(work, desired)
    }
}

/// Mặc định 720×860 canh giữa work area, không vượt quá work area.
pub fn default_rect(work: WorkArea) -> ChatRect {
    let (l, t, r, b) = work;
    let ww = (r - l).max(0);
    let wh = (b - t).max(0);
    let w = (DEFAULT_WIDTH as i32).min(ww.max(MIN_WIDTH as i32));
    let h = (DEFAULT_HEIGHT as i32).min(wh.max(MIN_HEIGHT as i32));
    ChatRect::new(l + ((ww - w) / 2).max(0), t + ((wh - h) / 2).max(0), w, h)
}

/// Clamp 4 phía vào work area + sàn kích thước tối thiểu.
pub fn clamp_rect(work: WorkArea, rect: ChatRect) -> ChatRect {
    let (l, t, r, b) = work;
    let ww = (r - l).max(0);
    let wh = (b - t).max(0);
    let min_w = (MIN_WIDTH as i32).min(ww.max(1));
    let min_h = (MIN_HEIGHT as i32).min(wh.max(1));
    let w = rect.w.max(min_w).min(ww.max(min_w));
    let h = rect.h.max(min_h).min(wh.max(min_h));
    let x = rect.x.max(l).min((r - w).max(l));
    let y = rect.y.max(t).min((b - h).max(t));
    ChatRect::new(x, y, w, h)
}

// ---------------------------------------------------------------------------
// Registry nhiều cửa sổ: mỗi hội thoại tối đa 1 cửa sổ

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowKey {
    pub account: String,
    pub conv_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenWindow {
    pub key: WindowKey,
    pub title: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExpandOutcome {
    /// Chưa có cửa sổ: mở mới (host gọi ChatHistory::open lần đầu).
    OpenNew,
    /// Đã có cửa sổ: đưa cửa sổ cũ lên trước + focus, không mở trùng.
    FocusExisting,
}

#[derive(Clone, Debug, Default)]
pub struct ChatWindows {
    windows: BTreeMap<(String, String), OpenWindow>,
}

impl ChatWindows {
    pub fn new() -> Self {
        Self::default()
    }

    /// Bấm nút phóng trên toast. Trả về OpenNew/FocusExisting; cửa sổ được
    /// ghi vào registry ngay cả khi OpenNew (host mở CPUI window sau đó).
    pub fn expand(&mut self, account: &str, conv_id: &str, title: &str) -> ExpandOutcome {
        let k = (account.to_string(), conv_id.to_string());
        if let Some(win) = self.windows.get_mut(&k) {
            if !title.is_empty() {
                win.title = title.to_string();
            }
            return ExpandOutcome::FocusExisting;
        }
        self.windows.insert(
            k,
            OpenWindow {
                key: WindowKey {
                    account: account.to_string(),
                    conv_id: conv_id.to_string(),
                },
                title: title.to_string(),
            },
        );
        ExpandOutcome::OpenNew
    }

    /// Hội thoại đang có cửa sổ mở → toast không nhảy nữa (SPEC §2).
    pub fn has_window(&self, account: &str, conv_id: &str) -> bool {
        self.windows
            .contains_key(&(account.to_string(), conv_id.to_string()))
    }

    /// Thu về toast: đóng cửa sổ, KHÔNG đụng RAM lịch sử/draft (ChatHistory).
    /// Trả về true nếu có cửa sổ bị thu.
    pub fn minimize(&mut self, account: &str, conv_id: &str) -> bool {
        self.windows
            .remove(&(account.to_string(), conv_id.to_string()))
            .is_some()
    }

    /// Tắt hẳn (✕): đóng cửa sổ + giải phóng RAM engine của hội thoại.
    pub fn close_hard(&mut self, history: &ChatHistory, account: &str, conv_id: &str) -> bool {
        let existed = self
            .windows
            .remove(&(account.to_string(), conv_id.to_string()))
            .is_some();
        history.remove(account, conv_id);
        existed
    }

    /// Host nhận close_requested từ OS (Alt+F4): coi như thu về toast, giữ RAM.
    pub fn os_close(&mut self, account: &str, conv_id: &str) -> bool {
        self.minimize(account, conv_id)
    }

    pub fn get(&self, account: &str, conv_id: &str) -> Option<&OpenWindow> {
        self.windows
            .get(&(account.to_string(), conv_id.to_string()))
    }

    pub fn len(&self) -> usize {
        self.windows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.windows.is_empty()
    }

    /// Danh sách (account, conv_id) đang mở — host map sang cửa sổ CPUI.
    pub fn keys(&self) -> Vec<(String, String)> {
        self.windows.keys().cloned().collect()
    }

    pub fn titles(&self) -> Vec<String> {
        self.windows.values().map(|w| w.title.clone()).collect()
    }
}

// ---------------------------------------------------------------------------
// Logic scroll + badge "tin mới ↓" + load_more (thuần, test headless)

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScrollState {
    /// Offset từ đầu danh sách (px), 0 = trên cùng.
    pub offset: f32,
    pub content_h: f32,
    pub viewport_h: f32,
    /// Số tin SSE mới chưa được thấy vì đang cuộn trên.
    pub pending_new: usize,
}

impl ScrollState {
    pub fn max_offset(&self) -> f32 {
        (self.content_h - self.viewport_h).max(0.0)
    }

    pub fn at_bottom(&self) -> bool {
        self.offset >= self.max_offset() - BOTTOM_EPS
    }

    /// Cập nhật số đo sau khi render (hoặc sau khi nạp thêm trang cũ).
    /// `appended_new` = số tin SSE mới vừa chèn cuối kể từ lần trước.
    /// - Đang ở đáy: tiếp tục bám đáy (không nhảy scroll khỏi tin mới).
    /// - Đang cuộn trên: giữ nguyên offset, cộng dồn badge.
    pub fn on_metrics(&mut self, content_h: f32, viewport_h: f32, appended_new: usize) {
        let was_bottom = self.at_bottom() || self.offset == 0.0 && self.content_h == 0.0;
        self.content_h = content_h;
        self.viewport_h = viewport_h;
        if was_bottom {
            self.offset = self.max_offset();
            self.pending_new = 0;
        } else {
            self.offset = self.offset.min(self.max_offset());
            self.pending_new = self.pending_new.saturating_add(appended_new);
        }
    }

    /// Người dùng cuộn tới offset mới (đã cộng delta). Chạm đáy thì xoá badge.
    pub fn scroll_to(&mut self, offset: f32) {
        self.offset = offset.max(0.0).min(self.max_offset());
        if self.at_bottom() {
            self.pending_new = 0;
        }
    }

    pub fn scroll_by(&mut self, delta: f32) {
        self.scroll_to(self.offset + delta);
    }

    /// Bấm badge "tin mới ↓" hoặc cuộn xuống đáy: về đáy + xoá badge.
    pub fn jump_to_bottom(&mut self) {
        self.offset = self.max_offset();
        self.pending_new = 0;
    }

    pub fn show_new_badge(&self) -> bool {
        self.pending_new > 0 && !self.at_bottom()
    }

    pub fn badge_label(&self) -> String {
        if self.pending_new > 1 {
            format!("{} tin mới ↓", self.pending_new)
        } else {
            NEW_BADGE_TEXT.to_string()
        }
    }

    /// Cuộn lên gần đầu → gọi load_more (100/lần) nếu còn và không đang tải.
    pub fn wants_load_more(&self, exhausted: bool, loading_more: bool) -> bool {
        !exhausted && !loading_more && self.offset <= TOP_TRIGGER
    }

    /// Giữ vị trí đọc khi trang cũ được chèn lên đầu: cộng bù chiều cao đã chèn.
    pub fn preserve_after_prepend(&mut self, added_h: f32) {
        self.offset = (self.offset + added_h.max(0.0)).min(self.max_offset());
    }
}

// ---------------------------------------------------------------------------
// Phân cách ngày + gom tin cùng người gửi

/// Ngày dương lịch (theo giờ VN) dạng số ngày kể từ epoch, để so sánh ngày.
pub fn vn_day_index(ts_ms: i64) -> i64 {
    let secs = ts_ms.div_euclid(1000) + VN_OFFSET_SECS;
    secs.div_euclid(86_400)
}

/// Nhãn ngày: "Hôm nay", "Hôm qua" hoặc "dd/mm/yyyy".
pub fn day_label(ts_ms: i64, now_ms: i64) -> String {
    let day = vn_day_index(ts_ms);
    let today = vn_day_index(now_ms);
    if day == today {
        "Hôm nay".to_string()
    } else if day == today - 1 {
        "Hôm qua".to_string()
    } else {
        let secs = ts_ms.div_euclid(1000) + VN_OFFSET_SECS;
        let (y, m, d) = civil_from_days(day);
        let _ = secs;
        format!("{d:02}/{m:02}/{y:04}")
    }
}

/// Howard Hinnant civil_from_days.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// Một dòng trong danh sách tin đã dàn trang (thuần, không GUI).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ListRow {
    /// Phân cách ngày; `index` = vị trí tin đầu tiên của ngày đó.
    Day { label: String, index: usize },
    Message {
        index: usize,
        /// Tin đầu tiên của cụm cùng người gửi → hiện tên người gửi.
        group_first: bool,
        /// Nhãn người gửi (rỗng khi không phải group_first).
        sender: String,
    },
}

/// Dựng danh sách dòng: phân cách ngày + gom tin liền kề cùng người gửi
/// (cùng ngày, cách nhau ≤ GROUP_GAP_MS).
pub fn build_rows(messages: &[HistoryMessage], now_ms: i64) -> Vec<ListRow> {
    let mut rows = Vec::with_capacity(messages.len() + 4);
    let mut last_day: Option<i64> = None;
    let mut prev_sender: Option<String> = None;
    let mut prev_ts: i64 = 0;
    for (i, m) in messages.iter().enumerate() {
        let day = vn_day_index(m.ts);
        if last_day != Some(day) {
            rows.push(ListRow::Day {
                label: day_label(m.ts, now_ms),
                index: i,
            });
            last_day = Some(day);
            prev_sender = None;
        }
        let same_sender = prev_sender.as_deref() == Some(m.sender_key());
        let close_enough = m.ts.saturating_sub(prev_ts) <= GROUP_GAP_MS;
        let group_first = !(same_sender && close_enough);
        rows.push(ListRow::Message {
            index: i,
            group_first,
            sender: if group_first {
                if m.is_self {
                    "Tôi".to_string()
                } else if m.sender_name.is_empty() {
                    "Người gửi".to_string()
                } else {
                    m.sender_name.clone()
                }
            } else {
                String::new()
            },
        });
        prev_sender = Some(m.sender_key().to_string());
        prev_ts = m.ts;
    }
    rows
}

trait SenderKey {
    fn sender_key(&self) -> &str;
}

impl SenderKey for HistoryMessage {
    fn sender_key(&self) -> &str {
        if self.is_self {
            // Tin của mình gom theo "self" dù from_uid rỗng.
            "__self__"
        } else if !self.from_uid.is_empty() {
            &self.from_uid
        } else {
            &self.sender_name
        }
    }
}

// ---------------------------------------------------------------------------
// View model cho UI

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChatUiState {
    /// Chưa tải xong trang đầu và chưa có tin → skeleton 5 dòng.
    Loading,
    /// Đã tải xong nhưng rỗng.
    Empty,
    /// Lỗi node (trang đầu) và chưa có tin trong RAM → lỗi + Thử lại.
    Error(String),
    /// Có tin trong RAM (kể cả đang lỗi mạng/đang tải thêm) → vẫn vẽ list.
    Ready,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChatMediaDownloadState {
    Loading,
    Failed(String),
    Disabled(String),
}

#[derive(Clone, Debug)]
pub struct ChatVm {
    pub account: String,
    pub conv_id: String,
    pub title: String,
    /// Kept for existing bool callers; stays in sync with `link.is_connected()`.
    pub connected: bool,
    /// Fine-grained stream state from `conn_status::StreamLink` (connected vs
    /// silent stream vs reconnecting/backoff vs generic offline).
    pub link: StreamLink,
    pub status: HistoryStatus,
    pub messages: Vec<HistoryMessage>,
    pub loading_more: bool,
    pub exhausted: bool,
    pub draft: String,
    /// Toggle Lưu local đã persist trong settings (chặng C, từng hội thoại).
    pub save_local: bool,
    /// false → icon khóa cạnh tên + dòng lý do (composer ẩn ở B2).
    pub can_reply: bool,
    /// Chặng C: số tin + byte file đã lưu local (menu cửa sổ).
    pub stored_messages: usize,
    pub stored_bytes: u64,
    /// Chặng C: đang hiện hộp hỏi "Xóa luôn dữ liệu đã lưu?".
    pub show_delete_confirm: bool,
    /// In-flight or failed file download presentation, keyed by message index.
    pub media_downloads: std::collections::HashMap<usize, ChatMediaDownloadState>,
}

impl ChatVm {
    pub fn from_history(
        account: &str,
        conv_id: &str,
        title: &str,
        snap: &ConversationHistory,
        connected: bool,
        save_local: bool,
        can_reply: bool,
    ) -> Self {
        Self {
            account: account.to_string(),
            conv_id: conv_id.to_string(),
            title: title.to_string(),
            connected,
            link: if connected { StreamLink::Connected } else { StreamLink::Offline },
            status: snap.status.clone(),
            messages: snap.messages.clone(),
            loading_more: snap.loading_more,
            exhausted: snap.exhausted,
            draft: snap.draft.clone(),
            save_local,
            can_reply,
            stored_messages: 0,
            stored_bytes: 0,
            show_delete_confirm: false,
            media_downloads: std::collections::HashMap::new(),
        }
    }

    /// Builder tsw-w3c: đặt trạng thái luồng chi tiết (đã nối / im lặng /
    /// nối lại / mất nối) từ `conn_status::StreamLink`; đồng bộ `connected`.
    pub fn with_link_state(mut self, link: StreamLink) -> Self {
        self.link = link;
        self.connected = link.is_connected();
        self
    }

    /// Builder chặng C: dung lượng/số tin đã lưu cho menu cửa sổ.
    pub fn with_storage(mut self, messages: usize, bytes: u64) -> Self {
        self.stored_messages = messages;
        self.stored_bytes = bytes;
        self
    }

    /// Builder chặng C: bật hộp hỏi xóa dữ liệu đã lưu.
    pub fn with_delete_confirm(mut self, show: bool) -> Self {
        self.show_delete_confirm = show;
        self
    }

    pub fn with_media_downloads(
        mut self,
        states: std::collections::HashMap<usize, ChatMediaDownloadState>,
    ) -> Self {
        self.media_downloads = states;
        self
    }

    pub fn error_text(&self) -> Option<String> {
        match &self.status {
            HistoryStatus::Error(e) => Some(error_line(e)),
            _ => None,
        }
    }

    /// Danh sách đã có tin RAM (seed) nhưng trang history vẫn đang tải:
    /// giữ tin đang có và hiện chỉ báo tải riêng, không rơi về "Chưa có tin nhắn".
    pub fn loading_with_messages(&self) -> bool {
        !self.messages.is_empty() && self.status == HistoryStatus::Loading
    }

    pub fn ui_state(&self) -> ChatUiState {
        if !self.messages.is_empty() {
            return ChatUiState::Ready;
        }
        match &self.status {
            HistoryStatus::Idle | HistoryStatus::Loading => ChatUiState::Loading,
            HistoryStatus::Loaded => ChatUiState::Empty,
            HistoryStatus::Error(e) => ChatUiState::Error(error_line(e)),
        }
    }

    /// Tin mới chèn cuối (sau khi merge SSE) → thuần cho logic scroll.
    pub fn appended_since(&self, prev_len: usize) -> usize {
        self.messages.len().saturating_sub(prev_len)
    }
}

fn error_line(e: &crate::chat_history::HistoryError) -> String {
    if e.message.is_empty() {
        format!("Không tải được tin từ node (HTTP {})", e.status)
    } else {
        format!("Không tải được tin từ node (HTTP {}): {}", e.status, e.message)
    }
}

/// Tiêu đề cửa sổ CPUI theo hội thoại.
pub fn window_name(account: &str, conv_id: &str) -> String {
    // Ổn định, không đụng tên cửa sổ khác ("toast-*", "contacts-*").
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in account.bytes().chain([0u8]).chain(conv_id.bytes()) {
        h ^= b as u64;
        h = h.wrapping_mul(0x100_0000_01b3);
    }
    format!("chat-{h:016x}")
}

// ---------------------------------------------------------------------------
// Chặng B2 — composer thật, react/reply, media, khóa

/// Icon react (glyph hiển thị, tên gửi engine) — picker ngang.
pub const REACT_ICONS: &[(&str, &str)] = &[
    ("❤", "heart"),
    ("👍", "like"),
    ("😂", "haha"),
    ("😮", "wow"),
    ("😢", "cry"),
    ("😡", "angry"),
];
pub const PICKER_ITEM: f32 = 32.0;
pub const PICKER_GAP: f32 = 6.0;
/// Dòng lý do khi can_reply=false (nhóm khóa / 1-1 chặn): composer ẩn.
pub const LOCK_REASON: &str = "Hội thoại bị khóa — chỉ xem lịch sử và tải file";
pub const SENDING_LABEL: &str = "Đang gửi…";
pub const RETRY_SEND_LABEL: &str = "Gửi lại";
pub const QUOTE_LANE_PREFIX: &str = "Đang trả lời";
pub const QUOTE_CANCEL_LABEL: &str = "× Hủy";
pub const MISSING_IMAGE_TEXT: &str = "Ảnh thiếu liên kết — không tải được";
pub const MISSING_FILE_TEXT: &str = "Tệp thiếu liên kết — không tải được";

/// Tin được chọn để trích dẫn trong composer (reply-quote).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReplyTarget {
    pub index: usize,
    pub msg_id: String,
    pub sender: String,
    pub excerpt: String,
}

/// Rút gọn một dòng cho quote/tiền xem.
pub fn preview_excerpt(text: &str, max_chars: usize) -> String {
    let flat = text.replace(['\r', '\n'], " ");
    let t = flat.trim();
    if t.chars().count() <= max_chars {
        t.to_string()
    } else {
        let mut s: String = t.chars().take(max_chars).collect();
        s.push('…');
        s
    }
}

/// Dựng ReplyTarget từ tin trong list (None nếu index ngoài range).
pub fn reply_target_for(messages: &[HistoryMessage], index: usize) -> Option<ReplyTarget> {
    let m = messages.get(index)?;
    let sender = if m.is_self {
        "Tôi".to_string()
    } else if m.sender_name.is_empty() {
        "Người gửi".to_string()
    } else {
        m.sender_name.clone()
    };
    let body = if !m.text.is_empty() {
        m.text.clone()
    } else if m.media.is_some() {
        "[Ảnh/Tệp]".to_string()
    } else {
        "(trống)".to_string()
    };
    Some(ReplyTarget {
        index,
        msg_id: m.msg_id.clone(),
        sender,
        excerpt: preview_excerpt(&body, 80),
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EnterResult {
    /// Shift+Enter: đã chèn '\n' vào draft.
    Newline,
    /// Enter: gửi text đã trim.
    Submit(String),
    /// Enter với draft rỗng/trắng: không gửi.
    Empty,
}

/// Enter gửi, Shift+Enter xuống dòng (SPEC §2). Không gửi tin rỗng.
pub fn composer_enter(draft: &mut String, shift: bool) -> EnterResult {
    if shift {
        draft.push('\n');
        return EnterResult::Newline;
    }
    let text = draft.trim().to_string();
    if text.is_empty() {
        return EnterResult::Empty;
    }
    *draft = text.clone();
    EnterResult::Submit(text)
}

/// Gõ text vào draft: bỏ ký tự điều khiển lạ, '\n' thành xuống dòng.
pub fn composer_push_text(draft: &mut String, typed: &str) {
    for ch in typed.chars() {
        if ch == '\r' {
            continue;
        }
        if ch == '\n' || !ch.is_control() {
            draft.push(ch);
        }
    }
}

pub fn composer_backspace(draft: &mut String) {
    draft.pop();
}

fn fnv_hex(input: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in input.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100_0000_01b3);
    }
    format!("{h:016x}")
}

/// Khóa idem ổn định cho một thao tác (retry dùng lại đúng key cũ).
pub fn stable_idem(prefix: &str, account: &str, conv: &str, tail: &str) -> String {
    format!("{prefix}-{}", fnv_hex(&format!("{account}|{conv}|{tail}")))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SendState {
    Sending,
    Failed(String),
    Sent,
}

/// Một tin gửi đi trong cửa sổ chat. `idem` giữ nguyên khi gửi lại.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outgoing {
    pub cli_msg_id: String,
    pub idem: String,
    pub text: String,
    pub quote: Option<ReplyTarget>,
    pub state: SendState,
}

/// State composer thuần (test headless): draft, quote, tin đang gửi/lỗi.
/// Không bao giờ tự xếp hàng lại khi lỗi: chỉ chuyển Failed + giữ draft, người
/// dùng bấm "Gửi lại" mới gửi (cùng idem).
#[derive(Clone, Debug, Default)]
pub struct ComposerState {
    pub draft: String,
    pub reply: Option<ReplyTarget>,
    pub outgoing: Vec<Outgoing>,
    seq: u64,
}

impl ComposerState {
    pub fn sync_draft(&mut self, draft: &str) {
        if self.draft != draft {
            self.draft = draft.to_string();
        }
    }

    /// Gửi draft hiện tại: tạo Outgoing Sending (idem mới), xoá draft, tiêu thụ
    /// quote đang chọn. Draft rỗng/trắng → None (không gửi).
    pub fn submit(&mut self, account: &str, conv: &str) -> Option<Outgoing> {
        let text = self.draft.trim().to_string();
        if text.is_empty() {
            return None;
        }
        self.seq += 1;
        let cli_msg_id = format!("chat-{}-{}", self.seq, fnv_hex(&format!("{account}|{conv}|{text}")));
        let idem = stable_idem("chat-send", account, conv, &cli_msg_id);
        let item = Outgoing {
            cli_msg_id,
            idem,
            text,
            quote: self.reply.take(),
            state: SendState::Sending,
        };
        self.draft.clear();
        self.outgoing.push(item.clone());
        Some(item)
    }

    /// Gửi lỗi: Failed(reason) + khôi phục draft nếu draft đang trống (giữ draft
    /// để người dùng sửa/gửi lại). Không tự xếp hàng lại.
    pub fn fail(&mut self, cli_msg_id: &str, reason: &str) -> bool {
        let Some(it) = self
            .outgoing
            .iter_mut()
            .find(|o| o.cli_msg_id == cli_msg_id && o.state == SendState::Sending)
        else {
            return false;
        };
        it.state = SendState::Failed(reason.to_string());
        if self.draft.trim().is_empty() {
            self.draft = it.text.clone();
        }
        true
    }

    /// Bấm "Gửi lại": Failed → Sending, GIỮ NGUYÊN idem cũ.
    pub fn retry(&mut self, cli_msg_id: &str) -> Option<Outgoing> {
        let it = self.outgoing.iter_mut().find(|o| o.cli_msg_id == cli_msg_id)?;
        if !matches!(it.state, SendState::Failed(_)) {
            return None;
        }
        it.state = SendState::Sending;
        let retry = it.clone();
        if self.draft.trim() == retry.text.trim() {
            self.draft.clear();
        }
        Some(retry)
    }

    pub fn succeed(&mut self, cli_msg_id: &str) -> bool {
        let Some(it) = self.outgoing.iter_mut().find(|o| o.cli_msg_id == cli_msg_id) else {
            return false;
        };
        it.state = SendState::Sent;
        true
    }

    pub fn clear_sent(&mut self) {
        self.outgoing.retain(|o| o.state != SendState::Sent);
    }

    pub fn failed(&self) -> Option<&Outgoing> {
        self.outgoing
            .iter()
            .find(|o| matches!(o.state, SendState::Failed(_)))
    }

    pub fn sending(&self) -> Option<&Outgoing> {
        self.outgoing.iter().find(|o| o.state == SendState::Sending)
    }

    pub fn get(&self, cli_msg_id: &str) -> Option<&Outgoing> {
        self.outgoing.iter().find(|o| o.cli_msg_id == cli_msg_id)
    }

    /// can_reply=false (nhóm khóa / 1-1 chặn) → composer ẩn hoàn toàn.
    pub fn composer_visible(&self, can_reply: bool) -> bool {
        can_reply
    }
}

/// Slot trong picker react: hit rect tại (x, y), kích thước w×h.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PickerSlot {
    pub icon_index: usize,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl PickerSlot {
    pub fn contains(&self, p: (f32, f32)) -> bool {
        p.0 >= self.x && p.0 < self.x + self.w && p.1 >= self.y && p.1 < self.y + self.h
    }
}

/// Picker react ngang đặt TRÊN action row của tin, kẹp trong cửa sổ; không
/// chồng lên nhau, không chồng lên action row (tránh lỗi kiểu react-c).
/// anchor_x/anchor_y = góc trên-trái action row (toạ độ cửa sổ).
pub fn picker_slots(anchor_x: f32, anchor_y: f32, window_w: f32, count: usize) -> Vec<PickerSlot> {
    let n = count.min(REACT_ICONS.len());
    if n == 0 {
        return Vec::new();
    }
    let total = n as f32 * PICKER_ITEM + (n.saturating_sub(1)) as f32 * PICKER_GAP;
    let margin = 8.0;
    let max_x = (window_w - margin - total).max(margin);
    let x0 = anchor_x.clamp(margin, max_x);
    let mut y = anchor_y - PICKER_ITEM - 6.0;
    if y < margin {
        // Không đủ chỗ phía trên: đặt dưới action row.
        y = anchor_y + 28.0 + 6.0;
    }
    (0..n)
        .map(|i| PickerSlot {
            icon_index: i,
            x: x0 + i as f32 * (PICKER_ITEM + PICKER_GAP),
            y,
            w: PICKER_ITEM,
            h: PICKER_ITEM,
        })
        .collect()
}

/// State hover/react/reply thuần cho một tin.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MessageHover {
    pub hovered: Option<usize>,
    pub picker_for: Option<usize>,
    pub reply_index: Option<usize>,
}

impl MessageHover {
    pub fn hover(&mut self, index: Option<usize>) {
        if self.hovered != index {
            self.hovered = index;
        }
    }

    pub fn open_picker(&mut self, index: usize) {
        self.picker_for = Some(index);
        self.hovered = Some(index);
    }

    pub fn close_picker(&mut self) {
        self.picker_for = None;
    }

    /// Chọn icon trong picker → (index tin, tên icon gửi engine). Picker đóng.
    pub fn choose_react(&mut self, icon_index: usize) -> Option<(usize, &'static str)> {
        let index = self.picker_for.take()?;
        let (_, name) = REACT_ICONS.get(icon_index)?;
        Some((index, *name))
    }

    /// Chọn reply-quote cho tin đang hover → index; picker đóng.
    pub fn choose_reply(&mut self) -> Option<usize> {
        self.picker_for = None;
        let idx = self.hovered?;
        self.reply_index = Some(idx);
        Some(idx)
    }

    pub fn cancel_reply(&mut self) {
        self.reply_index = None;
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MediaKind {
    Image,
    File,
    /// Thiếu href/không rõ loại: hiển thị trạng thái rõ, không crash.
    Missing(String),
}

pub fn is_image_type(t: &str) -> bool {
    matches!(
        t.to_ascii_lowercase().as_str(),
        "image" | "photo" | "picture" | "img"
    )
}

fn is_file_type(t: &str) -> bool {
    matches!(
        t.to_ascii_lowercase().as_str(),
        "file" | "video" | "voice" | "attachment" | "audio" | "document"
    )
}

/// Phân loại media của tin: ảnh (thumbnail bấm xem lớn + tải), file (tải mọi
/// loại), hoặc Missing khi thiếu href. None = tin text thường.
pub fn classify_media(m: &HistoryMessage) -> Option<MediaKind> {
    let img = is_image_type(&m.msg_type);
    let file = is_file_type(&m.msg_type);
    match &m.media {
        Some(media) => {
            if media.href.trim().is_empty() && media.thumb.trim().is_empty() {
                Some(MediaKind::Missing(if img || !file {
                    MISSING_IMAGE_TEXT
                } else {
                    MISSING_FILE_TEXT
                }
                .to_string()))
            } else if img {
                Some(MediaKind::Image)
            } else {
                Some(MediaKind::File)
            }
        }
        None if img => Some(MediaKind::Missing(MISSING_IMAGE_TEXT.to_string())),
        None if file => Some(MediaKind::Missing(MISSING_FILE_TEXT.to_string())),
        None => None,
    }
}

/// Tên tệp gợi ý để tải: ưu tiên text tin (nếu ngắn) rồi đoạn cuối href.
pub fn media_title(m: &HistoryMessage) -> String {
    let from_href = m
        .media
        .as_ref()
        .map(|md| {
            let raw = if md.href.trim().is_empty() { md.thumb.as_str() } else { md.href.as_str() };
            let no_q = raw.split(['?', '#']).next().unwrap_or(raw);
            no_q.rsplit('/').next().unwrap_or("").to_string()
        })
        .unwrap_or_default();
    if !from_href.is_empty() {
        return from_href;
    }
    let t = m.text.trim();
    if !t.is_empty() && t.chars().count() <= 80 {
        t.to_string()
    } else if is_image_type(&m.msg_type) {
        "anh".to_string()
    } else {
        "tai-lieu".to_string()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MediaAction {
    OpenImage { href: String, width: u32, height: u32 },
    Download { href: String, title: String },
}

/// Ảnh có href → mở viewer (dùng lại image_viewer); file/ảnh thiếu href → None.
pub fn image_view_command(m: &HistoryMessage) -> Option<MediaAction> {
    if classify_media(m) != Some(MediaKind::Image) {
        return None;
    }
    let media = m.media.as_ref()?;
    let href = if !media.href.trim().is_empty() { media.href.trim() } else { media.thumb.trim() };
    if href.is_empty() {
        return None;
    }
    Some(MediaAction::OpenImage {
        href: href.to_string(),
        width: media.width,
        height: media.height,
    })
}

/// Nút tải: ảnh + file mọi loại có href; thiếu href → None (UI hiện Missing).
pub fn download_command(m: &HistoryMessage) -> Option<MediaAction> {
    match classify_media(m)? {
        MediaKind::Image | MediaKind::File => {}
        MediaKind::Missing(_) => return None,
    }
    let media = m.media.as_ref()?;
    let href = if !media.href.trim().is_empty() { media.href.trim() } else { media.thumb.trim() };
    if href.is_empty() {
        return None;
    }
    Some(MediaAction::Download {
        href: href.to_string(),
        title: media_title(m),
    })
}

/// Kích thước cửa sổ viewer dự kiến cho ảnh (dùng lại image_viewer::window_size;
/// thiếu width/height → 640×480 như viewer).
pub fn image_viewer_plan(m: &HistoryMessage, viewport: (f32, f32)) -> Option<(f32, f32)> {
    let MediaAction::OpenImage { width, height, .. } = image_view_command(m)? else {
        return None;
    };
    let dims = if width > 0 && height > 0 {
        (width as f32, height as f32)
    } else {
        (640.0, 480.0)
    };
    Some(crate::image_viewer::window_size(dims, viewport))
}

// ---------------------------------------------------------------------------
// Test headless (thuần, không GUI): state mở cửa sổ, thu/tắt RAM, scroll/badge

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat_history::{HistoryError, HistoryMessage};

    fn msg(id: &str, ts: i64, from: &str, name: &str, text: &str, is_self: bool) -> HistoryMessage {
        HistoryMessage {
            msg_id: id.to_string(),
            cli_msg_id: String::new(),
            ts,
            text: text.to_string(),
            sender_name: name.to_string(),
            from_uid: from.to_string(),
            is_self,
            is_group: true,
            msg_type: "text".to_string(),
            media: None,
            deleted: false,
            is_action: false,
            source: "history".to_string(),
            quote: None,
        }
    }

    fn snap(status: HistoryStatus, messages: Vec<HistoryMessage>) -> ConversationHistory {
        let mut c = ConversationHistory::default();
        c.status = status;
        c.messages = messages;
        c
    }

    #[test]
    fn b1_open_window_state_one_window_per_conversation_focus_existing() {
        let mut reg = ChatWindows::new();
        assert_eq!(reg.expand("acc", "conv1", "Nhà Nhung"), ExpandOutcome::OpenNew);
        assert!(reg.has_window("acc", "conv1"));
        assert_eq!(reg.len(), 1);
        // Bấm phóng lại cùng hội thoại → focus cửa sổ cũ, không mở trùng.
        assert_eq!(reg.expand("acc", "conv1", "Nhà Nhung"), ExpandOutcome::FocusExisting);
        assert_eq!(reg.len(), 1);
        // Hội thoại khác mở song song được.
        assert_eq!(reg.expand("acc", "conv2", "Minh Thư"), ExpandOutcome::OpenNew);
        assert_eq!(reg.len(), 2);
        // Cùng conv_id nhưng khác account vẫn là cửa sổ riêng.
        assert_eq!(reg.expand("acc2", "conv1", "Nhà Nhung"), ExpandOutcome::OpenNew);
        assert_eq!(reg.len(), 3);
        assert!(reg.has_window("acc", "conv2"));
        // Tên cửa sổ CPUI ổn định & khác nhau theo hội thoại.
        assert_ne!(window_name("acc", "conv1"), window_name("acc", "conv2"));
        assert_eq!(window_name("acc", "conv1"), window_name("acc", "conv1"));
        assert!(window_name("acc", "conv1").starts_with("chat-"));
        // Không còn cửa sổ → toast hoạt động lại.
        assert!(reg.minimize("acc", "conv1"));
        assert!(!reg.has_window("acc", "conv1"));
        assert!(!reg.minimize("acc", "conv1"));
    }

    #[test]
    fn b1_minimize_keeps_ram_close_hard_removes_ram() {
        let history = ChatHistory::new();
        history.set_draft("acc", "conv1", "draft còn giữ");
        let m = msg("m1", 1_000, "u1", "Nhung", "xin chào", false);
        assert!(history.apply_sse_message("acc", "conv1", m.clone()));

        let mut reg = ChatWindows::new();
        assert_eq!(reg.expand("acc", "conv1", "Nhà Nhung"), ExpandOutcome::OpenNew);

        // Thu về toast: đóng cửa sổ, RAM lịch sử + draft còn nguyên → mở lại
        // tức thì (cache A, không tải lại).
        assert!(reg.minimize("acc", "conv1"));
        assert!(!reg.has_window("acc", "conv1"));
        let s = history.snapshot("acc", "conv1");
        assert_eq!(s.messages.len(), 1);
        assert_eq!(s.messages[0].text, "xin chào");
        assert_eq!(history.draft("acc", "conv1"), "draft còn giữ");
        // Mở lại: cửa sổ mới nhưng dữ liệu vẫn còn RAM.
        assert_eq!(reg.expand("acc", "conv1", "Nhà Nhung"), ExpandOutcome::OpenNew);
        assert_eq!(history.snapshot("acc", "conv1").messages.len(), 1);

        // Tắt hẳn: đóng + remove RAM engine.
        assert!(reg.close_hard(&history, "acc", "conv1"));
        assert!(!reg.has_window("acc", "conv1"));
        let s = history.snapshot("acc", "conv1");
        assert!(s.messages.is_empty());
        assert!(s.draft.is_empty());
        assert_eq!(s.status, HistoryStatus::Idle);
    }

    #[test]
    fn b1_os_close_behaves_like_minimize_and_keeps_ram() {
        let history = ChatHistory::new();
        history.set_draft("acc", "c", "giữ");
        let mut reg = ChatWindows::new();
        reg.expand("acc", "c", "X");
        assert!(reg.os_close("acc", "c"));
        assert!(!reg.has_window("acc", "c"));
        assert_eq!(history.draft("acc", "c"), "giữ");
    }

    #[test]
    fn b1_scroll_badge_and_load_more_logic() {
        let mut s = ScrollState::default();
        // Mở ở đuôi: content 2000, viewport 700 → offset = 1300.
        s.on_metrics(2000.0, 700.0, 0);
        assert_eq!(s.offset, 1300.0);
        assert!(s.at_bottom());
        assert!(!s.show_new_badge());
        // Tin mới tới khi đang ở đáy: bám đáy, không badge.
        s.on_metrics(2100.0, 700.0, 1);
        assert_eq!(s.offset, 1400.0);
        assert!(!s.show_new_badge());
        // Người dùng cuộn lên: offset giữ nguyên; tin mới tới → badge, không nhảy scroll.
        s.scroll_to(600.0);
        assert!(!s.at_bottom());
        s.on_metrics(2300.0, 700.0, 2);
        assert_eq!(s.offset, 600.0, "scroll không được nhảy khi tin SSE mới chèn cuối");
        assert!(s.show_new_badge());
        assert_eq!(s.badge_label(), "2 tin mới ↓");
        s.on_metrics(2300.0, 700.0, 1);
        assert_eq!(s.pending_new, 3);
        assert_eq!(s.badge_label(), "3 tin mới ↓");
        // Bấm badge = xuống đáy, xoá badge.
        s.jump_to_bottom();
        assert_eq!(s.offset, 1600.0);
        assert!(!s.show_new_badge());
        assert_eq!(s.pending_new, 0);
        // Cuộn lên đủ gần đầu → wants_load_more; đang tải/exhausted thì không.
        s.scroll_to(40.0);
        assert!(s.wants_load_more(false, false));
        assert!(!s.wants_load_more(false, true));
        assert!(!s.wants_load_more(true, false));
        s.scroll_to(61.0);
        assert!(!s.wants_load_more(false, false));
        // Trang cũ chèn lên đầu (+300px): giữ vị trí đọc.
        s.scroll_to(40.0);
        s.preserve_after_prepend(300.0);
        assert_eq!(s.offset, 340.0);
        assert!(!s.at_bottom());
        // Nếu đang ở đáy khi trang cũ chèn lên đầu (content tăng 300px):
        // vẫn bám đáy, offset không vượt max_offset.
        s.jump_to_bottom();
        s.on_metrics(2600.0, 700.0, 0);
        s.preserve_after_prepend(300.0);
        assert_eq!(s.offset, 1900.0);
        assert!(s.offset <= s.max_offset());
        // Cuộn xuống chạm đáy → clear badge.
        s.scroll_by(10_000.0);
        assert!(s.at_bottom());
        assert_eq!(s.pending_new, 0);
    }

    #[test]
    fn b1_day_separator_and_sender_grouping() {
        // now = 2026-12-20 04:00 UTC = 11:00 VN 20/12.
        let now = 1_797_739_200_000i64;
        let day = 86_400_000i64;
        let msgs = vec![
            msg("a", now - 2 * day, "u1", "Nhung", "hôm kia", false),
            msg("b", now - day + 60_000, "u1", "Nhung", "hôm qua", false),
            msg("c", now - 3_600_000, "u1", "Nhung", "nay 1", false),
            msg("d", now - 3_540_000, "u1", "Nhung", "nay 2 (cùng cụm)", false),
            msg("e", now - 3_530_000, "me", "", "Ok chị", true),
            msg("f", now - 3_400_000, "u2", "Minh", "khác người", false),
            msg("g", now - 3_000_000, "u1", "Nhung", "quay lại sau 5p", false),
        ];
        let rows = build_rows(&msgs, now);
        let days: Vec<_> = rows
            .iter()
            .filter_map(|r| match r {
                ListRow::Day { label, index } => Some((label.clone(), *index)),
                _ => None,
            })
            .collect();
        assert_eq!(days.len(), 3);
        assert_eq!(days[0].0, day_label(now - 2 * day, now));
        assert_eq!(days[1].0, "Hôm qua");
        assert_eq!(days[1].1, 1);
        assert_eq!(days[2].0, "Hôm nay");
        assert_eq!(days[2].1, 2);
        let msg_rows: Vec<(usize, bool, String)> = rows
            .iter()
            .filter_map(|r| match r {
                ListRow::Message { index, group_first, sender } => {
                    Some((*index, *group_first, sender.clone()))
                }
                _ => None,
            })
            .collect();
        assert_eq!(msg_rows.len(), 7);
        // c và d cùng người gửi, cách 1 phút → d không phải đầu cụm.
        assert_eq!(msg_rows[2], (2, true, "Nhung".to_string()));
        assert_eq!(msg_rows[3], (3, false, String::new()));
        // e là mình → đầu cụm "Tôi".
        assert_eq!(msg_rows[4], (4, true, "Tôi".to_string()));
        // f người khác → đầu cụm.
        assert_eq!(msg_rows[5], (5, true, "Minh".to_string()));
        // g quay lại Nhung sau f → đầu cụm mới.
        assert_eq!(msg_rows[6], (6, true, "Nhung".to_string()));
        // Tin cùng người nhưng cách > 5 phút → cụm mới.
        let far = vec![msg("x", now - 600_000, "u1", "Nhung", "1", false), msg("y", now - 100_000, "u1", "Nhung", "2", false)];
        let rows = build_rows(&far, now);
        assert!(matches!(rows[1], ListRow::Message { group_first: true, .. }));
        assert!(matches!(rows[2], ListRow::Message { group_first: true, .. }));
    }

    #[test]
    fn b1_ui_states_loading_empty_error_ready() {
        // Loading: chưa có tin, status Loading → skeleton.
        let vm = ChatVm::from_history("a", "c", "T", &snap(HistoryStatus::Loading, vec![]), true, false, true);
        assert_eq!(vm.ui_state(), ChatUiState::Loading);
        // Idle cũng là loading skeleton lần đầu.
        let vm = ChatVm::from_history("a", "c", "T", &snap(HistoryStatus::Idle, vec![]), true, false, true);
        assert_eq!(vm.ui_state(), ChatUiState::Loading);
        // Loaded rỗng → "Chưa có tin nhắn".
        let vm = ChatVm::from_history("a", "c", "T", &snap(HistoryStatus::Loaded, vec![]), true, false, true);
        assert_eq!(vm.ui_state(), ChatUiState::Empty);
        // Lỗi node, chưa có RAM → Error + Thử lại.
        let err = HistoryError { status: 404, code: "not_found".into(), message: "404".into() };
        let vm = ChatVm::from_history("a", "c", "T", &snap(HistoryStatus::Error(err.clone()), vec![]), true, false, true);
        assert!(matches!(vm.ui_state(), ChatUiState::Error(_)));
        assert!(vm.error_text().unwrap().contains("404"));
        // Lỗi node nhưng còn RAM → vẫn Ready (vẫn xem lịch sử).
        let vm = ChatVm::from_history(
            "a", "c", "T",
            &snap(HistoryStatus::Error(err), vec![msg("m", 1, "u", "N", "ram", false)]),
            false, false, true,
        );
        assert_eq!(vm.ui_state(), ChatUiState::Ready);
        assert!(vm.error_text().is_some());
        assert!(!vm.connected);
        // appended_since dùng cho badge.
        assert_eq!(vm.appended_since(0), 1);
        assert_eq!(vm.appended_since(1), 0);
    }

    #[test]
    fn b1_positions_default_720x860_and_clamped_per_monitor() {
        let work = (0, 0, 1920, 1040);
        let pos = ChatPositions::default();
        let r = pos.restore("DISPLAY1", work);
        assert_eq!((r.w, r.h), (DEFAULT_WIDTH as i32, DEFAULT_HEIGHT as i32));
        // Canh giữa work area.
        assert_eq!(r.x, (1920 - 720) / 2);
        assert_eq!(r.y, (1040 - 860) / 2);

        let mut pos = ChatPositions::default();
        pos.remember("DISPLAY1", ChatRect::new(100, 80, 800, 700));
        let r = pos.restore("DISPLAY1", work);
        assert_eq!(r, ChatRect::new(100, 80, 800, 700));

        // Monitor khác: không có bản nhớ → mặc định canh giữa theo work area đó.
        let r2 = pos.restore("DISPLAY2", (1920, 0, 3840, 1080));
        assert_eq!((r2.w, r2.h), (720, 860));
        assert_eq!(r2.x, 1920 + 600);

        // Cửa sổ nhớ nằm ngoài work area (đổi monitor/scale) → clamp 4 phía.
        pos.remember("DISPLAY1", ChatRect::new(5000, -300, 400, 200));
        let r = pos.restore("DISPLAY1", work);
        assert_eq!(r.w, MIN_WIDTH as i32);
        assert_eq!(r.h, MIN_HEIGHT as i32);
        assert!(r.x + r.w <= 1920 && r.x >= 0);
        assert!(r.y >= 0 && r.y + r.h <= 1040);

        // Work area nhỏ hơn kích thước tối thiểu: vẫn nằm trong work area.
        let small = (0, 0, 320, 400);
        let r = clamp_rect(small, ChatRect::new(100, 100, 720, 860));
        assert_eq!((r.x, r.y, r.w, r.h), (0, 0, 320, 400));

        // Serde round-trip (settings .env).
        let json = serde_json::to_string(&pos).unwrap();
        let back: ChatPositions = serde_json::from_str(&json).unwrap();
        assert_eq!(back, pos);
    }

    #[test]
    fn b1_day_label_formats_today_yesterday_and_date() {
        let now = 1_797_739_200_000i64; // 2026-12-20 11:00 VN
        assert_eq!(day_label(now - 60_000, now), "Hôm nay");
        assert_eq!(day_label(now - 86_400_000, now), "Hôm qua");
        assert_eq!(day_label(now - 2 * 86_400_000, now), "18/12/2026");
    }

    // ---------------- B2: composer/react/reply/media/khóa ----------------

    fn media_msg(id: &str, typ: &str, href: &str, thumb: &str, w: u32, h: u32) -> HistoryMessage {
        let mut m = msg(id, 1_000, "u1", "Nhung", "", false);
        m.msg_type = typ.to_string();
        m.media = Some(crate::chat_history::HistoryMedia {
            href: href.to_string(),
            thumb: thumb.to_string(),
            width: w,
            height: h,
        });
        m
    }

    #[test]
    fn b2_composer_enter_shift_enter_draft_sync_and_backspace() {
        let mut draft = String::new();
        composer_push_text(&mut draft, "dòng 1");
        assert_eq!(composer_enter(&mut draft, true), EnterResult::Newline);
        assert_eq!(draft, "dòng 1\n");
        composer_push_text(&mut draft, "dòng 2");
        assert_eq!(draft, "dòng 1\ndòng 2");
        composer_backspace(&mut draft);
        assert_eq!(draft, "dòng 1\ndòng ");
        // Enter gửi: trim text, draft sau đó do submit() xoá.
        let mut d2 = "  xin chào  ".to_string();
        assert_eq!(composer_enter(&mut d2, false), EnterResult::Submit("xin chào".into()));
        assert_eq!(d2, "xin chào");
        // Enter khi rỗng/trắng không gửi.
        let mut blank = "   \n ".to_string();
        assert_eq!(composer_enter(&mut blank, false), EnterResult::Empty);
        // Draft giữ trong engine khi thu về toast rồi mở lại.
        let history = ChatHistory::new();
        let mut cs = ComposerState::default();
        composer_push_text(&mut cs.draft, "draft đang gõ");
        history.set_draft("acc", "conv1", cs.draft.clone());
        let mut reg = ChatWindows::new();
        reg.expand("acc", "conv1", "Nhà Nhung");
        assert!(reg.minimize("acc", "conv1"));
        let snap = history.snapshot("acc", "conv1");
        assert_eq!(snap.draft, "draft đang gõ");
        // Mở lại: view mới sync lại draft từ engine.
        let mut reopened = ComposerState::default();
        reopened.sync_draft(&snap.draft);
        assert_eq!(reopened.draft, "draft đang gõ");
    }

    #[test]
    fn b2_sending_failed_retry_keeps_idem_and_draft_no_silent_queue() {
        let mut cs = ComposerState::default();
        cs.draft = "  Gửi lại giúp em  ".to_string();
        let item = cs.submit("acc", "conv1").expect("gửi draft non-empty");
        assert_eq!(item.text, "Gửi lại giúp em");
        assert_eq!(item.state, SendState::Sending);
        assert!(cs.draft.is_empty(), "submit xoá draft sau khi tạo tin Sending");
        assert!(item.idem.starts_with("chat-send-"));
        let cli = item.cli_msg_id.clone();
        let idem = item.idem.clone();

        // Lỗi gửi: Failed + giữ draft (khôi phục), KHÔNG tự xếp hàng lại.
        assert!(cs.fail(&cli, "mất kết nối"));
        let failed = cs.failed().expect("tin Failed");
        assert_eq!(failed.state, SendState::Failed("mất kết nối".into()));
        assert_eq!(cs.draft, "Gửi lại giúp em", "draft phải được giữ khi gửi lỗi");
        assert!(cs.sending().is_none(), "không xếp hàng âm thầm khi lỗi");
        // fail lần nữa không đổi gì (chỉ Sending mới fail).
        assert!(!cs.fail(&cli, "lần 2"));

        // Bấm Gửi lại: cùng cli, cùng idem, trở lại Sending.
        let retry = cs.retry(&cli).expect("retry Failed");
        assert_eq!(retry.idem, idem, "retry phải giữ nguyên idem");
        assert_eq!(retry.cli_msg_id, cli);
        assert_eq!(retry.state, SendState::Sending);
        assert!(cs.draft.is_empty(), "retry hợp lệ xoá draft vì đã gửi lại");
        // Thành công → Sent; dọn tin Sent.
        assert!(cs.succeed(&cli));
        assert_eq!(cs.get(&cli).unwrap().state, SendState::Sent);
        cs.clear_sent();
        assert!(cs.outgoing.is_empty());

        // Draft rỗng: submit không tạo tin.
        let mut empty = ComposerState::default();
        empty.draft = "   ".into();
        assert!(empty.submit("acc", "conv1").is_none());
        // Retry chỉ dành cho Failed.
        let mut c2 = ComposerState::default();
        c2.draft = "x".into();
        let it = c2.submit("acc", "conv1").unwrap();
        assert!(c2.retry(&it.cli_msg_id).is_none(), "không retry tin đang Sending");
    }

    #[test]
    fn b2_hover_react_reply_state_picker_no_overlap_and_clamped() {
        // Picker 6 icon trong cửa sổ 720: không chồng nhau, không chồng action row, kẹp biên.
        for anchor_x in [20.0, 300.0, 690.0, -50.0] {
            let anchor_y = 200.0;
            let slots = picker_slots(anchor_x, anchor_y, 720.0, REACT_ICONS.len());
            assert_eq!(slots.len(), REACT_ICONS.len());
            for (i, s) in slots.iter().enumerate() {
                assert!(s.x >= 8.0 && s.x + s.w <= 720.0 - 8.0 + 0.01, "picker kẹp trong cửa sổ");
                assert!(s.y + s.h <= anchor_y - 0.01, "picker không đè lên action row phía dưới");
                if i > 0 {
                    let prev = &slots[i - 1];
                    assert!(prev.x + prev.w + PICKER_GAP - 0.01 <= s.x, "slot không chồng nhau");
                }
            }
            // Điểm giữa mỗi slot chỉ thuộc đúng slot đó (hit-test rõ ràng).
            for s in &slots {
                let mid = (s.x + s.w / 2.0, s.y + s.h / 2.0);
                assert!(s.contains(mid));
                assert_eq!(slots.iter().filter(|o| o.contains(mid)).count(), 1);
            }
        }
        // Sát mép trên: đủ chỗ phía trên thì đặt trên action row.
        let near_top = picker_slots(0.0, 20.0, 720.0, 6);
        assert!(near_top[0].y >= 8.0);
        assert!(near_top[0].y + near_top[0].h <= 20.0 + 0.01 || near_top[0].y >= 20.0 + 28.0);

        // Hover → mở picker → chọn icon react; chọn reply → reply target; hủy.
        let mut h = MessageHover::default();
        h.hover(Some(2));
        assert_eq!(h.hovered, Some(2));
        h.open_picker(2);
        assert_eq!(h.picker_for, Some(2));
        let (idx, icon) = h.choose_react(0).expect("chọn heart");
        assert_eq!((idx, icon), (2, "heart"));
        assert_eq!(h.picker_for, None, "picker đóng sau khi chọn");
        assert_eq!(h.choose_react(1), None, "không chọn được khi picker đóng");
        assert_eq!(h.choose_reply(), Some(2));
        assert_eq!(h.reply_index, Some(2));
        h.cancel_reply();
        assert_eq!(h.reply_index, None);
        // Reply target lấy từ tin history.
        let m = msg("m2", 1_000, "u1", "Nhung", "Tin gốc cần trích dẫn", false);
        let target = reply_target_for(&[m], 0).unwrap();
        assert_eq!(target.sender, "Nhung");
        assert_eq!(target.excerpt, "Tin gốc cần trích dẫn");
        assert!(reply_target_for(&[], 0).is_none());
    }

    #[test]
    fn b2_media_image_file_missing_and_viewer_plan_reuses_image_viewer() {
        // Ảnh có href: xem lớn + tải.
        let img = media_msg("i1", "image", "https://cdn.example/anh.jpg", "https://cdn.example/anh-thumb.jpg", 1600, 900);
        assert_eq!(classify_media(&img), Some(MediaKind::Image));
        assert_eq!(
            image_view_command(&img),
            Some(MediaAction::OpenImage {
                href: "https://cdn.example/anh.jpg".into(),
                width: 1600,
                height: 900
            })
        );
        assert_eq!(
            download_command(&img),
            Some(MediaAction::Download {
                href: "https://cdn.example/anh.jpg".into(),
                title: "anh.jpg".into()
            })
        );
        // Viewer plan dùng lại image_viewer::window_size.
        let plan = image_viewer_plan(&img, (1920.0, 1040.0)).unwrap();
        assert_eq!(plan, crate::image_viewer::window_size((1600.0, 900.0), (1920.0, 1040.0)));

        // File mọi loại: nút tải, không mở viewer ảnh.
        let file = media_msg("f1", "file", "https://cdn.example/bao-cao.pdf", "", 0, 0);
        assert_eq!(classify_media(&file), Some(MediaKind::File));
        assert!(image_view_command(&file).is_none());
        assert_eq!(
            download_command(&file),
            Some(MediaAction::Download {
                href: "https://cdn.example/bao-cao.pdf".into(),
                title: "bao-cao.pdf".into()
            })
        );
        // Thiếu href: trạng thái rõ, không có lệnh tải/mở → không crash.
        let missing_img = media_msg("i2", "image", "", "", 0, 0);
        assert_eq!(classify_media(&missing_img), Some(MediaKind::Missing(MISSING_IMAGE_TEXT.into())));
        assert!(image_view_command(&missing_img).is_none());
        assert!(download_command(&missing_img).is_none());
        assert!(image_viewer_plan(&missing_img, (1920.0, 1040.0)).is_none());
        let missing_file = media_msg("f2", "file", "   ", "", 0, 0);
        assert_eq!(classify_media(&missing_file), Some(MediaKind::Missing(MISSING_FILE_TEXT.into())));
        assert!(download_command(&missing_file).is_none());
        // Message type image nhưng media None: Missing, không crash.
        let mut bare = msg("i3", 1_000, "u1", "Nhung", "", false);
        bare.msg_type = "image".into();
        assert_eq!(classify_media(&bare), Some(MediaKind::Missing(MISSING_IMAGE_TEXT.into())));
        // Text thường: None.
        let text_only = msg("t1", 1_000, "u1", "Nhung", "xin chào", false);
        assert_eq!(classify_media(&text_only), None);
        assert!(classify_media(&text_only).is_none());
    }

    #[test]
    fn b2_lock_hides_composer_and_quote_shows_in_message() {
        let cs = ComposerState::default();
        assert!(cs.composer_visible(true));
        assert!(!cs.composer_visible(false), "can_reply=false ẩn composer");
        assert!(LOCK_REASON.contains("khóa")); 
        // Tin có quote từ SSE: quote giữ trong HistoryMessage để UI vẽ trong bóng bóng.
        let mut m = msg("q1", 2_000, "u1", "Nhung", "Trả lời em nhé", false);
        m.quote = Some(crate::chat_history::Quote {
            msg_type: Some(1),
            ts: "1900".into(),
            content: "Tin gốc từ SSE".into(),
            ttl: 7,
        });
        let mut c = ConversationHistory::default();
        c.messages = vec![m];
        let vm = ChatVm::from_history("a", "c", "Nhóm Dự án", &c, true, false, false);
        let ready = vm.ui_state();
        assert_eq!(ready, ChatUiState::Ready, "khóa vẫn xem lịch sử");
        assert!(vm.messages[0].quote.as_ref().unwrap().content.contains("Tin gốc"));
        assert!(!vm.can_reply);
    }

    #[test]
    fn tsw_w3c_chat_vm_distinguishes_connected_silent_reconnecting() {
        use crate::conn_status::StreamLink;
        use crate::engine::{STATUS_CONNECTED, STATUS_RECONNECTING, STATUS_STREAM_SILENT};
        let c = snap(HistoryStatus::Loaded, vec![]);
        let connected = ChatVm::from_history("a", "c", "T", &c, true, false, true);
        let silent = ChatVm::from_history("a", "c", "T", &c, false, false, true)
            .with_link_state(StreamLink::from_engine_status(STATUS_STREAM_SILENT));
        let reconnecting = ChatVm::from_history("a", "c", "T", &c, false, false, true)
            .with_link_state(StreamLink::from_engine_status(STATUS_RECONNECTING));
        let offline = ChatVm::from_history("a", "c", "T", &c, false, false, true);
        assert_eq!(connected.link, StreamLink::Connected);
        assert_eq!(silent.link, StreamLink::StreamSilent);
        assert_eq!(reconnecting.link, StreamLink::Reconnecting);
        assert_eq!(offline.link, StreamLink::Offline);
        assert_ne!(connected.link, silent.link);
        assert_ne!(silent.link, reconnecting.link);
        assert_ne!(connected.link, reconnecting.link);
        assert_eq!(connected.link.header_label(), "đã nối");
        assert_eq!(silent.link.header_label(), "im lặng");
        assert_eq!(reconnecting.link.header_label(), "nối lại");
        assert!(connected.link.banner_text().is_none());
        assert_ne!(silent.link.banner_text(), reconnecting.link.banner_text());
        assert_ne!(silent.link.banner_text(), offline.link.banner_text());
        assert!(connected.connected);
        assert!(!silent.connected && !reconnecting.connected);
        // Same engine status classification used by the ConnectionTracker.
        let mut t = crate::conn_status::ConnectionTracker::new();
        assert!(t.apply_status(STATUS_STREAM_SILENT));
        assert_eq!(t.stream_link(), StreamLink::StreamSilent);
        assert!(t.apply_status(STATUS_RECONNECTING));
        assert_eq!(t.stream_link(), StreamLink::Reconnecting);
        assert!(t.apply_status(STATUS_CONNECTED));
        assert_eq!(t.stream_link(), StreamLink::Connected);
        assert_eq!(StreamLink::Connected, t.stream_link());
    }
}
