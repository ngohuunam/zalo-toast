//! Session-local conversations observed on the node's incoming message stream,
//! plus the full node-backed directory loaded on demand (contacts-f).
//!
//! Two sources merge into one list, keyed by
//! `(account, conversation_id, is_group)` ("thread"):
//! - the SSE stream (`observe`), bounded to the most recent
//!   [`MAX_RECENT`] rows — kept for the legacy SSE-only behavior;
//! - node pages (`GET /v1/accounts/{account}/conversations`, see
//!   [`NodePage`]), unbounded, loaded when the contacts panel opens.
//! SSE rows sort first (most recent activity = "Gần đây"); node-only
//! rows follow in fetch order. Loading never emits a toast.

use crate::cards::ToastFilter;
use crate::engine::{guard_legacy_call_text, ConversationKey, Message};
use serde_json::Value;
use std::collections::{HashSet, VecDeque};

const MAX_RECENT: usize = 256;

#[derive(Clone, Debug)]
pub struct Contact {
    pub account: String,
    pub conversation_id: String,
    pub name: String,
    pub is_group: bool,
    pub can_reply: Option<bool>,
    pub avatar_url: Option<String>,
    pub last_text: Option<String>,
    pub last_ts: Option<i64>,
    pub unread_count: Option<u32>,
}

impl Contact {
    pub fn popup_key(&self) -> String {
        let kind = if self.is_group { "group" } else { "direct" };
        format!("{kind}:{}", self.conversation_id)
    }

    pub fn label(&self) -> String {
        let kind = if self.is_group { "Nhóm" } else { "Cá nhân" };
        let lock = match self.can_reply {
            Some(false) => "Đã khóa trả lời · ",
            Some(true) => "Có thể trả lời · ",
            None => "",
        };
        // A native LISTBOX takes a single NUL-terminated line. Keep the actual
        // identifiers unchanged for selection, even if their display is cleaned.
        format!("{lock}{kind} · {} · {}", self.name, self.account).replace(
            |c: char| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'),
            " ",
        )
    }

    /// Select the exact local conversation without creating a pin or reply target.
    pub fn filter(&self) -> ToastFilter {
        ToastFilter::for_contact(&self.account, &self.conversation_id, self.is_group, &self.name)
    }
}

fn contact_key(c: &Contact) -> (String, String, bool) {
    (c.account.clone(), c.conversation_id.clone(), c.is_group)
}

// ---- Panel B view model (atom contacts-g) ----
// Pure helpers shared by the Win32 owner-draw panel and the fresh PNG
// renders, so panel geometry and the rendered evidence cannot drift.

/// Fixed panel-B geometry (logical px). The PNG renders use these same
/// constants; the result report quotes them.
pub const PANEL_LAYOUT_WIDTH: i32 = 360;
pub const AVATAR_SIZE: i32 = 40;
pub const PIN_CARD_HEIGHT: i32 = 120;
/// Pin-card text anchoring (local y, card-local): name at 48 (15px bold),
/// last-preview at 68 (11px small, ends ~79). Icons anchor to the card
/// bottom (`PIN_CARD_HEIGHT - ICON_SIZE - 8` = 86), leaving a >=6px clear
/// gap between the preview glyphs and the icon row at any preview length
/// (contacts-h fix for the contacts-g monitor finding: previously the
/// preview at y+74 overlapped the icon row starting at y+74).
pub const PIN_NAME_Y: i32 = 48;
pub const PIN_LAST_Y: i32 = 68;
pub const ROW_HEIGHT: i32 = 64;
pub const ICON_SIZE: i32 = 26;

/// Stable display identity for a pin-card / row toggle: the same JSON
/// `(1, account, conversation_id, is_group)` key the toast manager
/// persists for pinned conversations, so panel pins and toast pins agree.
pub fn pin_identity(contact: &Contact) -> String {
    serde_json::to_string(&(1u8, contact.account.clone(), contact.conversation_id.clone(), contact.is_group))
        .unwrap_or_default()
}

/// Up to two initials for the fallback avatar: first letters of the
/// first (and last, when present) word of the display name; a group
/// falls back to its first letter. Never empty — an unnamed row shows
/// the first character of its idupper-cased, or "?".
pub fn initials(name: &str, is_group: bool) -> String {
    let words: Vec<&str> = name.split_whitespace().collect();
    let first = words.first().and_then(|w| w.chars().next());
    match first {
        None => "?".into(),
        Some(f) if is_group => f.to_uppercase().collect(),
        Some(f) => {
            let mut out: String = f.to_uppercase().collect();
            if words.len() > 1 {
                if let Some(l) = words[words.len() - 1].chars().next() {
                    out.extend(l.to_uppercase());
                }
            }
            out
        }
    }
}

/// Deterministic muted avatar background (index into [`AVATAR_COLORS`])
/// from the conversation key, so the same row keeps its color.
pub fn avatar_color_index(account: &str, conversation_id: &str, is_group: bool) -> usize {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in account.bytes().chain(conversation_id.bytes()).chain(std::iter::once(is_group as u8)) {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x100_0000_01b3);
    }
    (hash % AVATAR_COLORS.len() as u64) as usize
}

/// Muted per-contact avatar backgrounds (RGB) from the B mockup palette.
pub const AVATAR_COLORS: [(u8, u8, u8); 7] = [
    (0x6C, 0x5B, 0x8F),
    (0x1F, 0x4D, 0x4A),
    (0x7A, 0x40, 0x48),
    (0x3A, 0x4A, 0x6B),
    (0x8A, 0x6D, 0x3B),
    (0x5E, 0x4A, 0x7A),
    (0x4A, 0x6B, 0x35),
];

/// Single-line ellipsis to at most `max_chars` chars (never splits a
/// char). Strings that fit are returned unchanged.
pub fn ellipsize(text: &str, max_chars: usize) -> String {
    let clean: String = text
        .chars()
        .map(|c| if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') { ' ' } else { c })
        .collect();
    if max_chars == 0 {
        return String::new();
    }
    if clean.chars().count() <= max_chars {
        return clean;
    }
    if max_chars == 1 {
        return "…".into();
    }
    let kept: String = clean.chars().take(max_chars - 1).collect();
    format!("{kept}…")
}

/// "HH:MM" for a same-day timestamp (`ts` in epoch ms, as sent by the
/// node), an empty string when unknown. Pure UTC here; the panel passes
/// local-adjusted millis. Far-past dates render as the day count.
pub fn format_time_label(ts_ms: Option<i64>, now_ms: i64) -> String {
    let Some(ts) = ts_ms else { return String::new() };
    let day = 86_400_000i64;
    let days = (now_ms - ts).div_euclid(day);
    if days <= 0 {
        let tod = ts.rem_euclid(day);
        format!("{:02}:{:02}", tod / 3_600_000, (tod % 3_600_000) / 60_000)
    } else if days == 1 {
        "Hôm qua".into()
    } else {
        format!("{days} ngày")
    }
}

/// One conversation row as the panel renders it. `pinned` rows go to
/// the floating card strip; the rest form "Gần đây".
#[derive(Clone, Debug)]
pub struct ContactView {
    pub contact: Contact,
    pub pinned: bool,
    pub filter_on: bool,
    pub auto_on: bool,
}

/// Split the merged, searched list into pinned cards + recent rows.
/// Search filtering happens in [`Directory::search`] first, so both
/// sections honor the query.
impl PartialEq for ContactView {
    fn eq(&self, other: &Self) -> bool {
        self.pinned == other.pinned && self.filter_on == other.filter_on && self.auto_on == other.auto_on
            && self.contact.account == other.contact.account
            && self.contact.conversation_id == other.contact.conversation_id
            && self.contact.is_group == other.contact.is_group
            && self.contact.name == other.contact.name
            && self.contact.can_reply == other.contact.can_reply
            && self.contact.avatar_url == other.contact.avatar_url
            && self.contact.last_text == other.contact.last_text
            && self.contact.last_ts == other.contact.last_ts
            && self.contact.unread_count == other.contact.unread_count
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ContactsView {
    pub pinned: Vec<ContactView>,
    pub recent: Vec<ContactView>,
}

/// What the panel body shows when there is nothing to list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EmptyKind {
    /// First load still in flight.
    Loading,
    /// Loaded successfully, zero conversations (mockup-empty copy).
    TrulyEmpty,
    /// Fetch failed with no rows to show; 404 keeps its own wording.
    Failed(LoadErrorKind),
}

/// One conversation row from the node endpoint. Every field except
/// `conv_id`/`thread`/`name` may be null or missing on the wire.
#[derive(Clone, Debug, PartialEq)]
pub struct NodeConversation {
    pub conv_id: String,
    pub is_group: bool,
    pub name: String,
    pub avatar_url: Option<String>,
    pub can_reply: Option<bool>,
    pub last_text: Option<String>,
    pub last_ts: Option<i64>,
    pub unread_count: Option<u32>,
}

/// One page of `GET /v1/accounts/{account}/conversations?limit=100&cursor=…`.
/// `next_cursor = None` means the last page.
#[derive(Clone, Debug, PartialEq)]
pub struct NodePage {
    pub items: Vec<NodeConversation>,
    pub next_cursor: Option<String>,
}

impl NodePage {
    /// Parse the envelope `data` object. Rows with a missing id or an
    /// unknown `thread` are skipped; a structurally wrong page is an error.
    pub fn parse(data: &Value) -> Result<NodePage, String> {
        let items = data
            .get("items")
            .and_then(|v| v.as_array())
            .ok_or_else(|| "conversations page has no items array".to_string())?;
        let next_cursor = match data.get("next_cursor") {
            None | Some(Value::Null) => None,
            Some(Value::String(s)) if !s.is_empty() => Some(s.clone()),
            Some(Value::String(_)) => None,
            Some(_) => return Err("conversations page next_cursor is not a string".into()),
        };
        let mut out = Vec::with_capacity(items.len());
        for item in items {
            let Some(conv_id) = item.get("conv_id").and_then(|v| v.as_str()) else {
                continue;
            };
            if conv_id.trim().is_empty() {
                continue;
            }
            let is_group = match item.get("thread").and_then(|v| v.as_str()) {
                Some("user") => false,
                Some("group") => true,
                _ => continue,
            };
            let name = item
                .get("name")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|n| !n.is_empty())
                .unwrap_or(conv_id)
                .to_string();
            let last = item.get("last_message").filter(|v| !v.is_null());
            out.push(NodeConversation {
                conv_id: conv_id.to_string(),
                is_group,
                name,
                avatar_url: item
                    .get("avatar_url")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string),
                // Null stays None: node data never grants reply by itself.
                can_reply: item.get("can_reply").and_then(|v| v.as_bool()),
                last_text: last
                    .and_then(|m| m.get("text"))
                    .and_then(|v| v.as_str())
                    .map(guard_legacy_call_text),
                last_ts: last.and_then(|m| match m.get("ts") {
                    Some(Value::Number(n)) => n.as_i64().or_else(|| n.as_u64().map(|u| u as i64)),
                    Some(Value::String(s)) => s.trim().parse::<i64>().ok(),
                    _ => None,
                }),
                unread_count: item.get("unread_count").and_then(|v| {
                    v.as_u64()
                        .or_else(|| v.as_i64().filter(|n| *n >= 0).map(|n| n as u64))
                        .and_then(|n| u32::try_from(n).ok())
                }),
            });
        }
        Ok(NodePage {
            items: out,
            next_cursor,
        })
    }

    /// Parse the legacy directory route `GET /v1/conversations?account={account}`
    /// (pre-pagination shape, one un-paginated page):
    /// `data.conversations[] = {conv_id, is_group, last_text, last_ts, title}`.
    /// Maps onto the same [`NodeConversation`] model: `title -> name`,
    /// `is_group -> is_group`, `last_text/last_ts -> last_message`;
    /// `can_reply`/`avatar_url`/`unread_count` stay `None` (never invented).
    /// `next_cursor = None` because the legacy route has no pagination.
    pub fn parse_legacy(data: &Value) -> Result<NodePage, String> {
        let rows = data
            .get("conversations")
            .and_then(|v| v.as_array())
            .ok_or_else(|| "legacy conversations list has no conversations array".to_string())?;
        let mut out = Vec::with_capacity(rows.len());
        for item in rows {
            let Some(conv_id) = item.get("conv_id").and_then(|v| v.as_str()) else {
                continue;
            };
            if conv_id.trim().is_empty() {
                continue;
            }
            let is_group = item.get("is_group").and_then(|v| v.as_bool()).unwrap_or(false);
            let name = item
                .get("title")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|n| !n.is_empty())
                .unwrap_or(conv_id)
                .to_string();
            let last_text = item
                .get("last_text")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .map(guard_legacy_call_text);
            let last_ts = item.get("last_ts").and_then(|v| match v {
                Value::Number(n) => n.as_i64().or_else(|| n.as_u64().map(|u| u as i64)),
                Value::String(s) => s.trim().parse::<i64>().ok(),
                _ => None,
            });
            out.push(NodeConversation {
                conv_id: conv_id.to_string(),
                is_group,
                name,
                // Legacy rows carry no advisory/avatar/unread: unknown stays None.
                avatar_url: None,
                can_reply: None,
                last_text,
                last_ts,
                unread_count: None,
            });
        }
        Ok(NodePage {
            items: out,
            next_cursor: None,
        })
    }
}

/// Why a node-directory fetch failed. `EndpointMissing` (HTTP 404/501)
/// is kept distinct from every other failure so the UI can say the node
/// has no such endpoint yet instead of showing an empty directory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoadErrorKind {
    EndpointMissing,
    NotConnected,
    Network,
    Other { status: u16, code: String },
}

/// Map an engine fetch error onto [`LoadErrorKind`].
pub fn classify_fetch_error(status: u16, code: &str, transient: bool) -> LoadErrorKind {
    if status == 404 || status == 501 || code == "NOT_SUPPORTED" {
        return LoadErrorKind::EndpointMissing;
    }
    if code == "CLOSED" {
        return LoadErrorKind::NotConnected;
    }
    if status == 0 && (transient || code == "NETWORK" || code == "UPDATE_TRANSPORT") {
        return LoadErrorKind::Network;
    }
    LoadErrorKind::Other {
        status,
        code: code.to_string(),
    }
}

/// A failed page fetch carried across threads: the classified kind for
/// the load state, plus the human-readable engine message for logs.
#[derive(Clone, Debug, PartialEq)]
pub struct LoadFailure {
    pub kind: LoadErrorKind,
    pub message: String,
}

/// Fetch every page of the node directory through `fetch` (one page per
/// call, `None` cursor first) and hand each page to `deliver`. Stops at
/// the first error; the error is delivered once via `deliver_err`.
/// Never emits a toast — delivery is the caller's bus.
pub fn fetch_all_pages(
    mut fetch: impl FnMut(Option<&str>) -> Result<NodePage, LoadFailure>,
    mut deliver: impl FnMut(NodePage),
    mut deliver_err: impl FnMut(LoadFailure),
) {
    let mut cursor: Option<String> = None;
    loop {
        match fetch(cursor.as_deref()) {
            Ok(page) => {
                let done = page.next_cursor.is_none();
                cursor = page.next_cursor.clone();
                deliver(page);
                if done {
                    break;
                }
            }
            Err(failure) => {
                deliver_err(failure);
                break;
            }
        }
    }
}

/// Explicit load state for the UI (atom g renders it; contacts-f only
/// guarantees the transitions plus a one-line status text).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoadState {
    NotLoaded,
    Loading,
    Loaded,
    /// Fetch succeeded and the node returned zero conversations.
    /// Distinct from `Failed`: an empty directory is not an error.
    Empty,
    Failed(LoadErrorKind),
}

/// cache-b TTL: a successfully loaded directory stays fresh for 7 minutes.
/// SSE already pushes new traffic live, so reopening within this window must
/// not refetch the node directory at all.
pub const CONTACTS_STALE_TTL_MS: i64 = 420_000;

fn wall_now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[derive(Default)]
pub struct Directory {
    recent: VecDeque<(ConversationKey, Contact)>,
    locked: HashSet<ConversationKey>,
    /// Full node-backed rows in fetch order; not bounded by MAX_RECENT.
    node_rows: Vec<Contact>,
    load_state: LoadState,
    loading: bool,
    generation: u64,
    load_account: String,
    next_cursor: Option<String>,
    /// Wall-clock ms of the last successful `apply_page` (Loaded or Empty).
    /// `None` until the first page ever succeeds.
    last_success_ms: Option<i64>,
    /// True when the current/last load was a keep-rows first-page reload
    /// (background refresh or retry with rows): UI labels it "Đang làm mới…"
    /// / "Lỗi làm mới" instead of "Đang tải thêm…" / "Lỗi tải trang".
    refreshing: bool,
}

impl Default for LoadState {
    fn default() -> Self {
        LoadState::NotLoaded
    }
}

impl Directory {
    // ---- SSE observation (existing behavior, plus node-row sync) ----

    pub fn observe(&mut self, msg: &Message) {
        if msg.account.trim().is_empty() || msg.conversation_id.trim().is_empty() {
            return;
        }
        let Some(key) = msg.conversation_key() else {
            return;
        };
        let position = self.recent.iter().position(|(k, _)| k == &key);
        let advisory = msg.interaction.as_ref().and_then(|i| i.can_reply);
        match advisory {
            Some(false) => {
                self.locked.insert(key.clone());
            }
            Some(true) => {
                self.locked.remove(&key);
            }
            None => {}
        }
        if let Some(index) = position {
            let contact = &mut self.recent[index].1;
            if let Some(can_reply) = advisory {
                contact.can_reply = Some(can_reply);
            } else if self.locked.contains(&key) {
                contact.can_reply = Some(false);
            }
        }
        // Replays only refresh metadata. Never promote or resurrect a row.
        if msg.advisory_update_only {
            return;
        }
        // Seed a brand-new SSE row from the node unread baseline so the
        // increment below stacks on the node's count.
        let node_unread = self
            .node_rows
            .iter()
            .find(|row| {
                row.account == msg.account
                    && row.conversation_id == msg.conversation_id
                    && row.is_group == msg.is_group
            })
            .and_then(|row| row.unread_count);
        let mut contact = position
            .and_then(|i| self.recent.remove(i))
            .map(|(_, c)| c)
            .unwrap_or_else(|| Contact {
                account: msg.account.clone(),
                conversation_id: msg.conversation_id.clone(),
                name: msg.conversation_id.clone(),
                is_group: msg.is_group,
                can_reply: advisory.or_else(|| self.locked.contains(&key).then_some(false)),
                avatar_url: None,
                last_text: None,
                last_ts: None,
                unread_count: node_unread,
            });
        let name = msg.conversation_name.trim();
        if !name.is_empty() {
            contact.name = name.to_owned();
        } else if !msg.is_group && !msg.sender.trim().is_empty() {
            contact.name = msg.sender.trim().to_owned();
        }
        if !msg.text.trim().is_empty() {
            contact.last_text = Some(msg.text.clone());
        }
        if msg.timestamp != 0 {
            contact.last_ts = Some(msg.timestamp);
        }
        contact.unread_count = Some(contact.unread_count.unwrap_or(0).saturating_add(1));
        // Keep a matching node row in sync so it stays correct even after
        // the bounded SSE list evicts it.
        if let Some(row) = self.node_rows.iter_mut().find(|row| {
            row.account == msg.account
                && row.conversation_id == msg.conversation_id
                && row.is_group == msg.is_group
        }) {
            row.name = contact.name.clone();
            row.can_reply = contact.can_reply;
            row.last_text = contact.last_text.clone();
            row.last_ts = contact.last_ts;
            row.unread_count = contact.unread_count;
        }
        self.recent.push_front((key, contact));
        self.recent.truncate(MAX_RECENT);
    }

    // ---- Node directory loading (pagination + load state) ----

    pub fn load_state(&self) -> &LoadState {
        &self.load_state
    }

    pub fn is_loading(&self) -> bool {
        self.loading
    }

    /// Wall-clock ms of the last successful page apply (None = never loaded).
    pub fn last_success_ms(&self) -> Option<i64> {
        self.last_success_ms
    }

    /// Test/host seam: override the success timestamp so staleness can be
    /// exercised with an injected clock without waiting 7 minutes.
    pub fn set_last_success_ms(&mut self, ms: Option<i64>) {
        self.last_success_ms = ms;
    }

    /// True when the directory has no successful load or is at/over TTL.
    pub fn is_stale(&self, now_ms: i64, ttl_ms: i64) -> bool {
        match self.last_success_ms {
            Some(ts) => now_ms.saturating_sub(ts) >= ttl_ms,
            None => true,
        }
    }

    /// True while the current or last first-page reload kept rows
    /// (background refresh, retry with rows).
    pub fn refreshing(&self) -> bool {
        self.refreshing
    }

    pub fn has_more(&self) -> bool {
        self.next_cursor.is_some()
    }

    pub fn next_cursor(&self) -> Option<&str> {
        self.next_cursor.as_deref()
    }

    /// One-line Vietnamese status for the panel header / atom g.
    pub fn load_status_line(&self) -> String {
        match &self.load_state {
            LoadState::NotLoaded => String::new(),
            LoadState::Loading => "Đang tải danh bạ…".into(),
            LoadState::Loaded => String::new(),
            LoadState::Empty => "Danh bạ trống".into(),
            LoadState::Failed(kind) => {
                // Rows already on screen (SSE recent or node pages): never tell
                // the user the node has no directory while a list is visible.
                let shown = self.search("").len();
                if shown > 0 {
                    return format!(
                        "{shown} hội thoại — chưa tải đủ · Thử lại"
                    );
                }
                match kind {
                    LoadErrorKind::EndpointMissing => {
                        "Node chưa có danh bạ — bấm Thử lại để tải lại".into()
                    }
                    LoadErrorKind::NotConnected => "Chưa kết nối node".into(),
                    LoadErrorKind::Network => {
                        "Không tới được node — bấm Thử lại để tải lại".into()
                    }
                    LoadErrorKind::Other { .. } => {
                        "Lỗi tải danh bạ — bấm Thử lại để tải lại".into()
                    }
                }
            }
        }
    }

    fn begin(&mut self, generation: u64, account: &str) {
        self.generation = generation;
        self.load_account = account.to_string();
        self.loading = true;
        self.load_state = LoadState::Loading;
    }

    /// Start a fresh load from the first page. Returns false when a load
    /// is already in flight (no duplicate page requests).
    pub fn start_load(&mut self, generation: u64, account: &str) -> bool {
        if self.loading {
            return false;
        }
        self.node_rows.clear();
        self.next_cursor = None;
        self.refreshing = false;
        self.begin(generation, account);
        true
    }

    /// Start a first-page reload that KEEPS already-loaded rows
    /// (SSE `recent` and node rows) on screen while the fetch runs.
    /// Used by retry when rows exist but no page ever succeeded
    /// (`next_cursor == None`, so next-page is impossible): the rows
    /// stay visible, and `apply_page` dedupes re-fetched rows against
    /// the retained node rows, so nothing multiplies. Returns false
    /// when a load is already in flight.
    pub fn start_reload_first_page(&mut self, generation: u64, account: &str) -> bool {
        if self.loading {
            return false;
        }
        self.next_cursor = None;
        self.refreshing = true;
        self.begin(generation, account);
        true
    }

    /// Start loading the next page (scroll-to-load-more for atom g).
    /// Returns false while loading or when there is no next page.
    pub fn start_next_page(&mut self, generation: u64, account: &str) -> bool {
        if self.loading || !self.has_more() {
            return false;
        }
        self.refreshing = false;
        self.begin(generation, account);
        true
    }

    fn fresh(&self, generation: u64, account: &str) -> bool {
        self.loading && generation == self.generation && account == self.load_account
    }

    /// Generation stamped by the last `begin()` (click-c3) — retained
    /// after the load finishes, because the page for that load may still
    /// travel through the bus when `apply_page` runs. The loader
    /// thread must echo THIS value back in `AppMsg::ContactsPage`,
    /// because the app's epoch may have advanced past the value the
    /// caller passed in (e.g. a session bound after the load started).
    pub fn load_generation(&self) -> u64 {
        self.generation
    }

    /// No-session retry (click-c3): a fresh, empty directory has no
    /// in-flight load to be fresh against, so stamp the failure on the
    /// current directory state without a generation check. Keeps the
    /// retry contract "chưa kết nối node" observable and never enters
    /// a Loading state that has no loader thread to finish it.
    pub fn mark_not_connected(&mut self, _generation: u64, account: &str) -> bool {
        self.load_account = account.to_string();
        self.load_state = LoadState::Failed(LoadErrorKind::NotConnected);
        true
    }

    /// Apply a fetched page. Stale responses (older generation or a
    /// different account than the in-flight load) are dropped.
    /// Duplicate keys across/within pages keep the first row, so
    /// re-applied pages never duplicate a conversation.
    pub fn apply_page(&mut self, generation: u64, account: &str, page: NodePage) -> bool {
        self.apply_page_at(generation, account, page, wall_now_ms())
    }

    /// Apply a fetched page with an explicit wall clock (ms since epoch) so
    /// tests can inject time. Same freshness/dedupe contract as `apply_page`.
    pub fn apply_page_at(
        &mut self,
        generation: u64,
        account: &str,
        page: NodePage,
        now_ms: i64,
    ) -> bool {
        if !self.fresh(generation, account) {
            return false;
        }
        for item in page.items {
            let contact = Contact {
                account: account.to_string(),
                conversation_id: item.conv_id,
                name: item.name,
                is_group: item.is_group,
                can_reply: item.can_reply,
                avatar_url: item.avatar_url,
                last_text: item.last_text,
                last_ts: item.last_ts,
                unread_count: item.unread_count,
            };
            if !self
                .node_rows
                .iter()
                .any(|row| contact_key(row) == contact_key(&contact))
            {
                self.node_rows.push(contact);
            }
        }
        self.next_cursor = page.next_cursor;
        self.loading = false;
        self.refreshing = false;
        self.last_success_ms = Some(now_ms);
        self.load_state = if self.node_rows.is_empty() && self.next_cursor.is_none() {
            LoadState::Empty
        } else {
            LoadState::Loaded
        };
        true
    }

    /// Record a failed fetch. Already-loaded rows are kept; the UI can
    /// retry from the first page via [`Directory::start_load`].
    pub fn fail_load(&mut self, generation: u64, account: &str, kind: LoadErrorKind) -> bool {
        if !self.fresh(generation, account) {
            return false;
        }
        self.loading = false;
        self.load_state = LoadState::Failed(kind);
        true
    }

    // ---- Merged view ----

    /// SSE rows first (newest activity first), then node-only rows in
    /// fetch order. On a key collision the SSE row wins for
    /// name/last-message/unread/can-reply; node fills gaps (avatar,
    /// can-reply when SSE has no advisory, real name when SSE only has
    /// the conversation id). Node `can_reply = None` is never turned
    /// into a grant.
    fn merged(&self) -> Vec<Contact> {
        let mut out: Vec<Contact> = Vec::with_capacity(self.recent.len() + self.node_rows.len());
        let mut seen: HashSet<(String, String, bool)> = HashSet::new();
        for (_, contact) in &self.recent {
            let key = contact_key(contact);
            seen.insert(key.clone());
            let mut merged = contact.clone();
            if let Some(node) = self.node_rows.iter().find(|row| contact_key(row) == key) {
                if merged.name == merged.conversation_id && node.name != node.conversation_id {
                    merged.name = node.name.clone();
                }
                if merged.can_reply.is_none() {
                    merged.can_reply = node.can_reply;
                }
                if merged.avatar_url.is_none() {
                    merged.avatar_url = node.avatar_url.clone();
                }
                if merged.last_text.is_none() {
                    merged.last_text = node.last_text.clone();
                    merged.last_ts = merged.last_ts.or(node.last_ts);
                }
                if merged.unread_count.is_none() {
                    merged.unread_count = node.unread_count;
                }
            }
            out.push(merged);
        }
        for row in &self.node_rows {
            if seen.insert(contact_key(row)) {
                out.push(row.clone());
            }
        }
        out
    }

    pub fn search(&self, query: &str) -> Vec<Contact> {
        let query = query.trim().to_lowercase();
        self.merged()
            .into_iter()
            .filter(|contact| {
                query.is_empty()
                    || contact.label().to_lowercase().contains(&query)
                    || contact.name.to_lowercase().contains(&query)
                    || contact.conversation_id.to_lowercase().contains(&query)
            })
            .collect()
    }

    /// Panel-B view of the searched list: pinned conversations float
    /// to the card strip (`pinned_keys` are [`pin_identity`] keys),
    /// everything else stays in merged order under "Gần đây".
    pub fn view(&self, query: &str, pinned_keys: &HashSet<String>, filters: &dyn Fn(&Contact) -> (bool, bool)) -> ContactsView {
        let mut view = ContactsView::default();
        for contact in self.search(query) {
            let (filter_on, auto_on) = filters(&contact);
            let pinned = pinned_keys.contains(&pin_identity(&contact));
            let row = ContactView { contact, pinned, filter_on, auto_on };
            if row.pinned { view.pinned.push(row); } else { view.recent.push(row); }
        }
        view
    }

    /// Empty-body classification for the panel: only consulted when
    /// the searched list is empty.
    pub fn empty_kind(&self) -> Option<EmptyKind> {
        match &self.load_state {
            LoadState::Loading => Some(EmptyKind::Loading),
            LoadState::Empty | LoadState::Loaded => Some(EmptyKind::TrulyEmpty),
            LoadState::Failed(kind) => Some(EmptyKind::Failed(kind.clone())),
            LoadState::NotLoaded => Some(EmptyKind::Loading),
        }
    }

    /// True when a page fetch failed. Rows already loaded stay valid
    /// (atom g: a failed next page never clears the existing list;
    /// the panel shows a retry strip instead of the empty state).
    pub fn page_failed(&self) -> bool {
        matches!(self.load_state, LoadState::Failed(_))
    }

    /// True once any page (node or SSE) has produced a row.
    pub fn loaded_any(&self) -> bool {
        !self.node_rows.is_empty() || !self.recent.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{cards::Manager, engine::Interaction};

    fn message(account: &str, id: &str, name: &str, group: bool) -> Message {
        Message::display_only(account, id, name, "Ánh", "private body", "m1", group, 1)
    }

    fn page(json: serde_json::Value) -> NodePage {
        NodePage::parse(&json).expect("fixture page must parse")
    }

    #[test]
    fn search_uses_observed_metadata_and_never_names_a_group_after_its_sender() {
        let mut dir = Directory::default();
        dir.observe(&message("", "room", "Demo", false));
        dir.observe(&message("work", " ", "Demo", false));
        assert!(dir.search("").is_empty());
        dir.observe(&message("work", "dm7", "", false));
        dir.observe(&message("home", "g8", "", true));
        assert_eq!(dir.search(" ánh ").len(), 1);
        assert_eq!(dir.search("NHÓM")[0].name, "g8");
        assert_eq!(dir.search("WORK")[0].name, "Ánh");
        dir.observe(&message("home", "g8", "Hà Nội\nA\0B\u{2028}C", true));
        assert_eq!(dir.search("hÀ nỘi")[0].conversation_id, "g8");
        assert_eq!(dir.search("G8")[0].label(), "Nhóm · Hà Nội A B C · home");
        assert!(dir.search("private body").is_empty());
    }

    #[test]
    fn advisory_replay_only_locks_the_matching_row_in_place() {
        let mut dir = Directory::default();
        let mut group = message("work", "room", "Team", true);
        dir.observe(&group);
        dir.observe(&message("work", "room", "Direct", false));
        dir.observe(&message("home", "room", "Other", true));
        group.advisory_update_only = true;
        group.conversation_name = "Stale".into();
        group.interaction = Some(Interaction {
            can_reply: Some(false),
            reason: String::new(),
            basis: String::new(),
        });
        dir.observe(&group);
        let rows = dir.search("");
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].can_reply, None);
        assert_eq!(rows[1].can_reply, None);
        assert_eq!(rows[2].name, "Team");
        assert!(rows[2].label().contains("khóa trả lời"));
        group.advisory_update_only = false;
        group.interaction = None;
        group.conversation_name = "Renamed".into();
        dir.observe(&group);
        let rows = dir.search("");
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].name, "Renamed");
        assert_eq!(rows[0].can_reply, Some(false));
    }

    #[test]
    fn explicit_lock_survives_eviction_until_explicit_unlock() {
        let mut dir = Directory::default();
        let mut group = message("work", "locked-room", "Team", true);
        group.interaction = Some(Interaction {
            can_reply: Some(false),
            reason: String::new(),
            basis: String::new(),
        });
        dir.observe(&group);
        for i in 0..MAX_RECENT {
            dir.observe(&message("work", &format!("filler-{i}"), "Room", true));
        }
        assert!(dir
            .search("")
            .iter()
            .all(|row| row.conversation_id != "locked-room"));

        let returned = message("work", "locked-room", "Team", true);
        dir.observe(&returned);
        let row = dir
            .search("")
            .into_iter()
            .find(|row| row.conversation_id == "locked-room")
            .unwrap();
        assert_eq!(row.can_reply, Some(false));
        assert!(row.label().contains("Đã khóa trả lời"));

        let mut unlock = returned.clone();
        unlock.interaction = Some(Interaction {
            can_reply: Some(true),
            reason: String::new(),
            basis: String::new(),
        });
        dir.observe(&unlock);
        assert_eq!(dir.search("")[0].can_reply, Some(true));
        for i in 0..MAX_RECENT {
            dir.observe(&message("work", &format!("later-{i}"), "Room", true));
        }
        dir.observe(&returned);
        let row = dir
            .search("")
            .into_iter()
            .find(|row| row.conversation_id == "locked-room")
            .unwrap();
        assert_eq!(row.can_reply, None);
        assert!(!row.label().contains("Đã khóa trả lời"));
    }

    #[test]
    fn recent_is_bounded_and_replay_cannot_resurrect_evicted_rows() {
        let mut dir = Directory::default();
        for i in 0..=MAX_RECENT {
            dir.observe(&message("work", &i.to_string(), "Room", true));
        }
        let mut replay = message("work", "0", "Evicted", true);
        replay.advisory_update_only = true;
        dir.observe(&replay);
        let rows = dir.search("");
        assert_eq!(rows.len(), MAX_RECENT);
        assert_eq!(rows.last().unwrap().conversation_id, "1");
        assert!(dir.search("Evicted").is_empty());
    }

    #[test]
    fn selection_filters_production_cards_by_account_and_id_without_losing_history() {
        let mut dir = Directory::default();
        let manager = Manager::new(None);
        let selected = message("work", "room", "Team", true);
        dir.observe(&selected);
        let id = manager.add(selected);
        manager.add(message("work2", "room", "Team", true));
        manager.add(message("work", "room2", "Team", true));
        manager.add(message("work", "room", "Direct", false));
        manager.add(message("work", "other", "ROOM", true));
        let mut filter = dir.search("Team")[0].filter();
        assert_eq!(filter.account, "work");
        assert_eq!(filter.conversation, "room");
        assert!(filter.selected, "picking a contact arms the exact selector");
        assert_eq!(filter.keyword, "", "selector must not leak @pin into the keyword slot");
        assert_eq!(filter.selected_name, "Team", "picking a contact keeps its display name");
        assert_eq!(filter.selected_kind_label(), Some("nhóm"));
        assert_eq!(
            filter.selected_chip_label(),
            "Chỉ hội thoại: Team (nhóm · ID room — work)"
        );
        manager.set_filter(filter.clone());
        let visible = manager.snapshot();
        assert_eq!(visible.len(), 1);
        assert_eq!(visible[0].id, id);
        assert_eq!(manager.filtered_count(), 4);

        // Clearing the selector restores substring mode: all 5 cards
        // are visible again because keyword/conversation/account are empty.
        let cleared = filter.clone().clear_selected();
        assert!(!cleared.selected);
        assert!(cleared.selected_name.is_empty(), "clear drops the stored name");
        manager.set_filter(cleared.clone());
        assert_eq!(manager.snapshot().len(), 5);
        // Manual keyword in substring mode matches case-insensitively.
        let mut manual = cleared;
        manual.keyword = " PrIvAtE ".into();
        manager.set_filter(manual);
        assert_eq!(manager.snapshot().len(), 5);
        manager.set_filter(ToastFilter::default());
        assert_eq!(manager.snapshot().len(), 5);
    }

    // ---- contacts-f: node pages, pagination, merge ----

    #[test]
    fn node_pagination_follows_cursor_dedupes_and_keeps_nulls() {
        let mut dir = Directory::default();
        assert_eq!(dir.load_state(), &LoadState::NotLoaded);
        assert!(!dir.has_more());
        assert!(dir.start_load(7, "work"));
        // A second start while in flight must not double-fetch.
        assert!(!dir.start_load(7, "work"));
        assert!(!dir.start_next_page(7, "work"));

        let p1 = page(serde_json::json!({
            "items": [
                {"conv_id": "dm1", "thread": "user", "name": "Ánh",
                 "avatar_url": null, "can_reply": null,
                 "last_message": null, "unread_count": null},
                {"conv_id": "g1", "thread": "group", "name": "Team",
                 "avatar_url": "https://x.test/a.png", "can_reply": false,
                 "last_message": {"text": "hello", "ts": 42}, "unread_count": 3}
            ],
            "next_cursor": "c2"
        }));
        assert!(dir.apply_page(7, "work", p1));
        assert_eq!(dir.load_state(), &LoadState::Loaded);
        assert!(dir.has_more());
        assert_eq!(dir.next_cursor(), Some("c2"));

        assert!(dir.start_next_page(7, "work"));
        assert!(!dir.start_next_page(7, "work"));
        // Page 2 overlaps g1 (must not duplicate) and adds g2.
        let p2 = page(serde_json::json!({
            "items": [
                {"conv_id": "g1", "thread": "group", "name": "Team dup"},
                {"conv_id": "g2", "thread": "group", "name": "Club",
                 "last_message": {"text": "later", "ts": "99"}}
            ],
            "next_cursor": null
        }));
        assert!(dir.apply_page(7, "work", p2));
        assert!(!dir.has_more());
        assert!(!dir.start_next_page(7, "work"));

        let rows = dir.search("");
        assert_eq!(rows.len(), 3);
        let dm1 = rows.iter().find(|r| r.conversation_id == "dm1").unwrap();
        assert_eq!(dm1.avatar_url, None);
        assert_eq!(dm1.can_reply, None);
        assert_eq!(dm1.last_text, None);
        assert_eq!(dm1.last_ts, None);
        assert_eq!(dm1.unread_count, None);
        let g1 = rows.iter().find(|r| r.conversation_id == "g1").unwrap();
        assert_eq!(g1.name, "Team");
        assert_eq!(g1.avatar_url.as_deref(), Some("https://x.test/a.png"));
        assert_eq!(g1.can_reply, Some(false));
        assert_eq!(g1.last_text.as_deref(), Some("hello"));
        assert_eq!(g1.last_ts, Some(42));
        assert_eq!(g1.unread_count, Some(3));
        let g2 = rows.iter().find(|r| r.conversation_id == "g2").unwrap();
        assert_eq!(g2.last_ts, Some(99));
        // Search spans the whole loaded directory, case-insensitive.
        assert_eq!(dir.search("CLUB").len(), 1);
        assert_eq!(dir.search("g1").len(), 1);
    }

    #[test]
    fn node_page_skips_malformed_rows_and_requires_items() {
        assert!(NodePage::parse(&serde_json::json!({"next_cursor": null})).is_err());
        let p = page(serde_json::json!({
            "items": [
                {"thread": "user", "name": "no id"},
                {"conv_id": "x", "thread": "channel", "name": "bad thread"},
                {"conv_id": "ok", "thread": "user"}
            ]
        }));
        assert_eq!(p.items.len(), 1);
        assert_eq!(p.items[0].conv_id, "ok");
        assert_eq!(p.items[0].name, "ok");
        assert_eq!(p.next_cursor, None);
    }

    #[test]
    fn sse_merge_wins_without_duplicating_and_keeps_sse_only_rows() {
        let mut dir = Directory::default();
        assert!(dir.start_load(1, "work"));
        assert!(dir.apply_page(
            1,
            "work",
            page(serde_json::json!({
                "items": [
                    {"conv_id": "dm1", "thread": "user", "name": "Ánh",
                     "avatar_url": "https://x.test/me.png",
                     "last_message": {"text": "old", "ts": 1}, "unread_count": 5},
                    {"conv_id": "g1", "thread": "group", "name": "Team"}
                ],
                "next_cursor": null
            }))
        ));
        let mut fresh = message("work", "dm1", "", false);
        fresh.text = "brand new".into();
        fresh.timestamp = 100;
        dir.observe(&fresh);
        dir.observe(&message("work", "sse-only", "Live", true));

        let rows = dir.search("");
        assert_eq!(rows.len(), 3);
        // Newest SSE activity first, and the merged row appears once.
        assert_eq!(rows[0].conversation_id, "sse-only");
        let dm1 = rows.iter().find(|r| r.conversation_id == "dm1").unwrap();
        assert_eq!(dm1.last_text.as_deref(), Some("brand new"));
        assert_eq!(dm1.last_ts, Some(100));
        assert_eq!(dm1.unread_count, Some(6));
        // SSE had no display name (only the id); the node name fills in.
        assert_eq!(dm1.name, "Ánh");
        assert_eq!(dm1.avatar_url.as_deref(), Some("https://x.test/me.png"));
        // Node-only row is still listed after the SSE rows.
        assert_eq!(rows.last().unwrap().conversation_id, "g1");
    }

    #[test]
    fn sse_lock_overrides_node_and_null_never_grants_reply() {
        let mut dir = Directory::default();
        assert!(dir.start_load(1, "work"));
        assert!(dir.apply_page(
            1,
            "work",
            page(serde_json::json!({
                "items": [
                    {"conv_id": "open", "thread": "group", "name": "Open",
                     "can_reply": true},
                    {"conv_id": "unknown", "thread": "user", "name": "Unknown",
                     "can_reply": null}
                ],
                "next_cursor": null
            }))
        ));
        let rows = dir.search("");
        assert_eq!(
            rows.iter()
                .find(|r| r.conversation_id == "unknown")
                .unwrap()
                .can_reply,
            None
        );
        let mut locked = message("work", "open", "Open", true);
        locked.interaction = Some(Interaction {
            can_reply: Some(false),
            reason: String::new(),
            basis: String::new(),
        });
        dir.observe(&locked);
        let rows = dir.search("");
        assert_eq!(rows.len(), 2);
        let open = rows.iter().find(|r| r.conversation_id == "open").unwrap();
        assert_eq!(open.can_reply, Some(false));
        assert!(open.label().contains("khóa trả lời"));
    }

    #[test]
    fn endpoint_missing_is_distinct_from_empty_and_retry_recovers() {
        assert_eq!(
            classify_fetch_error(404, "HTTP", false),
            LoadErrorKind::EndpointMissing
        );
        assert_eq!(
            classify_fetch_error(501, "NOT_SUPPORTED", false),
            LoadErrorKind::EndpointMissing
        );
        assert_eq!(
            classify_fetch_error(0, "NETWORK", true),
            LoadErrorKind::Network
        );
        assert_eq!(
            classify_fetch_error(403, "FORBIDDEN", false),
            LoadErrorKind::Other {
                status: 403,
                code: "FORBIDDEN".into()
            }
        );

        let mut dir = Directory::default();
        // An SSE-only row must survive a failed node load.
        dir.observe(&message("work", "live", "Live", true));
        assert!(dir.start_load(3, "work"));
        assert!(dir.fail_load(3, "work", LoadErrorKind::EndpointMissing));
        assert_eq!(
            dir.load_state(),
            &LoadState::Failed(LoadErrorKind::EndpointMissing)
        );
        // page-a: a visible SSE row keeps the footer honest — it must NOT say
        // the node has no directory while a row is on screen.
        let line = dir.load_status_line();
        assert!(!line.contains("chưa có"), "line: {line}");
        assert!(line.contains('1') && line.contains("chưa tải đủ"), "line: {line}");
        assert_eq!(dir.search("").len(), 1);

        // Retry starts over from the first page.
        assert!(dir.start_load(3, "work"));
        assert_eq!(dir.load_state(), &LoadState::Loading);
        assert!(dir.apply_page(
            3,
            "work",
            page(serde_json::json!({"items": [], "next_cursor": null}))
        ));
        assert_eq!(dir.load_state(), &LoadState::Empty);
        assert_ne!(
            dir.load_state(),
            &LoadState::Failed(LoadErrorKind::EndpointMissing)
        );
    }

    #[test]
    fn stale_generation_or_account_responses_are_dropped() {
        let mut dir = Directory::default();
        assert!(dir.start_load(9, "work"));
        let p = page(serde_json::json!({
            "items": [{"conv_id": "a", "thread": "user", "name": "A"}],
            "next_cursor": null
        }));
        assert!(!dir.apply_page(8, "work", p.clone()));
        assert!(!dir.apply_page(9, "home", p.clone()));
        assert!(!dir.fail_load(8, "work", LoadErrorKind::Network));
        assert_eq!(dir.load_state(), &LoadState::Loading);
        assert!(dir.search("").is_empty());
        assert!(dir.apply_page(9, "work", p));
        assert_eq!(dir.search("").len(), 1);
    }

    #[test]
    fn node_rows_are_not_bounded_by_the_sse_recent_limit() {
        let mut dir = Directory::default();
        for chunk in 0..4 {
            assert!(dir.start_load(1, "work") || chunk > 0);
            let items: Vec<serde_json::Value> = (0..100)
                .map(|i| {
                    serde_json::json!({
                        "conv_id": format!("c{chunk}-{i}"),
                        "thread": "group",
                        "name": "Room"
                    })
                })
                .collect();
            let last = chunk == 3;
            assert!(dir.apply_page(
                1,
                "work",
                NodePage {
                    items: NodePage::parse(&serde_json::json!({"items": items}))
                        .unwrap()
                        .items,
                    next_cursor: if last {
                        None
                    } else {
                        Some(format!("cur-{chunk}"))
                    },
                }
            ));
            if !last {
                assert!(dir.start_next_page(1, "work"));
            }
        }
        assert_eq!(dir.search("").len(), 400);
    }

    #[test]
    fn full_fetch_loop_delivers_all_pages_then_stops_on_error() {
        use std::cell::RefCell;
        let pages: RefCell<Vec<Option<String>>> = RefCell::new(vec![None]);
        let mut delivered = 0usize;
        let mut failed: Option<LoadErrorKind> = None;
        fetch_all_pages(
            |cursor| match cursor {
                None => Ok(NodePage {
                    items: vec![],
                    next_cursor: Some("c2".into()),
                }),
                Some("c2") => Err(LoadFailure {
                    kind: LoadErrorKind::Network,
                    message: "down".into(),
                }),
                Some(other) => panic!("unexpected cursor {other}"),
            },
            |_page| delivered += 1,
            |failure| failed = Some(failure.kind),
        );
        assert_eq!(delivered, 1);
        assert_eq!(failed, Some(LoadErrorKind::Network));
        assert_eq!(pages.into_inner(), vec![None]);
    }

    #[test]
    fn loading_node_pages_never_emits_a_toast() {
        let manager = Manager::new(None);
        let mut dir = Directory::default();
        assert!(dir.start_load(1, "work"));
        assert!(dir.apply_page(
            1,
            "work",
            page(serde_json::json!({
                "items": [{"conv_id": "a", "thread": "user", "name": "A",
                           "last_message": {"text": "hi", "ts": 5},
                           "unread_count": 9}],
                "next_cursor": null
            }))
        ));
        assert!(!dir.search("").is_empty());
        assert!(manager.snapshot().is_empty());
    }

    #[test]
    fn panel_b_view_splits_pinned_search_filters_both_sections() {
        let mut dir = Directory::default();
        assert!(dir.start_load(3, "work"));
        assert!(dir.apply_page(3, "work", page(serde_json::json!({
            "items": [
                {"conv_id": "g1", "thread": "group", "name": "Sản phẩm & Thiết kế"},
                {"conv_id": "dm1", "thread": "user", "name": "Nguyễn Hoài An"},
                {"conv_id": "dm2", "thread": "user", "name": "Trần Minh Quân", "can_reply": false},
                {"conv_id": "g2", "thread": "group", "name": "Ban điều phối sự kiện Hà Nội mở rộng"}
            ],
            "next_cursor": null
        }))));
        let rows = dir.search("");
        let pinned: HashSet<String> = rows.iter().filter(|c| c.conversation_id == "g1" || c.conversation_id == "dm1").map(pin_identity).collect();
        let view = dir.view("", &pinned, &|c: &Contact| (c.conversation_id == "dm1", c.conversation_id == "g1"));
        assert_eq!(view.pinned.len(), 2);
        assert_eq!(view.pinned[0].contact.conversation_id, "g1");
        assert_eq!(view.recent.len(), 2);
        assert!(view.pinned[1].filter_on && view.pinned[0].auto_on);
        // Search filters both sections.
        let hit = dir.view("quân", &pinned, &|_| (false, false));
        assert!(hit.pinned.is_empty() && hit.recent.len() == 1 && hit.recent[0].contact.conversation_id == "dm2");
        assert_eq!(hit.recent[0].contact.can_reply, Some(false));
        // Empty classification: loaded+zero vs failed-404 stay distinct.
        let mut empty = Directory::default();
        assert!(empty.start_load(1, "work"));
        assert!(empty.apply_page(1, "work", page(serde_json::json!({"items": [], "next_cursor": null}))));
        assert_eq!(empty.empty_kind(), Some(EmptyKind::TrulyEmpty));
        let mut failed = Directory::default();
        assert!(failed.start_load(1, "work"));
        assert!(failed.fail_load(1, "work", LoadErrorKind::EndpointMissing));
        assert_eq!(failed.empty_kind(), Some(EmptyKind::Failed(LoadErrorKind::EndpointMissing)));
    }

    #[test]
    fn panel_b_helpers_initials_color_ellipsis_time() {
        assert_eq!(initials("Nguyễn Hoài An", false), "NA");
        assert_eq!(initials("Trần Minh Quân", false), "TQ");
        assert_eq!(initials("Sản phẩm & Thiết kế", true), "S");
        assert_eq!(initials("", false), "?");
        assert_eq!(initials("Lan", false), "L");
        let a = avatar_color_index("work", "dm1", false);
        assert_eq!(a, avatar_color_index("work", "dm1", false));
        assert!(a < AVATAR_COLORS.len());
        assert_eq!(ellipsize("Ban điều phối sự kiện Hà Nội mở rộng", 12).chars().count(), 12);
        assert!(ellipsize("Ban điều phối sự kiện Hà Nội mở rộng", 12).ends_with('…'));
        assert_eq!(ellipsize("short", 12), "short");
        assert_eq!(ellipsize("abc", 0), "");
        assert_eq!(ellipsize("abc", 1), "…");
        let now = 1_700_000_000_000i64;
        assert_eq!(format_time_label(Some(now), now), "22:13");
        assert_eq!(format_time_label(Some(now - 86_400_000), now), "Hôm qua");
        assert_eq!(format_time_label(None, now), "");
        assert_eq!(format_time_label(Some(now - 3 * 86_400_000), now), "3 ngày");
    }

    #[test]
    fn pin_card_preview_never_overlaps_icon_row() {
        // contacts-h: preview glyphs (11px small font anchored at
        // PIN_LAST_Y) must end clear of the icon row anchored to the card
        // bottom, whatever the preview text length (ellipsize is width-only,
        // single line). Guard the invariant so geometry cannot regress.
        let icon_y = PIN_CARD_HEIGHT - ICON_SIZE - 8;
        assert_eq!(PIN_CARD_HEIGHT, 120);
        assert_eq!((PIN_NAME_Y, PIN_LAST_Y, icon_y), (48, 68, 86));
        assert!(PIN_LAST_Y + 11 <= icon_y - 6, "preview bottom must clear icons by >=6px");
        assert!(PIN_NAME_Y + 15 <= PIN_LAST_Y, "name (15px) must clear preview top");
        assert_eq!(PIN_CARD_HEIGHT - (icon_y + ICON_SIZE), 8, "bottom inset stays 8px");
    }

    #[test]
    fn reload_first_page_keeps_rows_and_arms_fresh_load() {
        // click-b (Q2): retry with SSE rows but no cursor must reload
        // page 1 WITHOUT dropping the rows already on screen.
        let mut dir = Directory::default();
        dir.observe(&message("work", "sse-1", "SSE One", false));
        assert!(dir.loaded_any());
        assert!(!dir.has_more(), "no page ever succeeded -> no cursor");
        assert!(dir.start_reload_first_page(1, "work"));
        assert!(dir.is_loading());
        assert_eq!(dir.load_state(), &LoadState::Loading);
        let rows = dir.search("");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].conversation_id, "sse-1", "SSE row survives the reload start");
        // A second reload while loading is a no-op (no duplicate fetch).
        assert!(!dir.start_reload_first_page(1, "work"));
        // Success: page rows land and the cursor is set (Loaded).
        assert!(dir.apply_page(1, "work", page(serde_json::json!({
            "items": [{"conv_id": "n1", "name": "Node One", "thread": "user"}],
            "next_cursor": "c2"
        }))));
        assert_eq!(dir.load_state(), &LoadState::Loaded);
        assert_eq!(dir.next_cursor(), Some("c2"));
        assert_eq!(dir.search("").len(), 2);
    }

    #[test]
    fn reload_first_page_failure_keeps_rows_as_page_failed() {
        let mut dir = Directory::default();
        dir.observe(&message("work", "sse-1", "SSE One", false));
        assert!(dir.start_reload_first_page(1, "work"));
        assert!(dir.fail_load(1, "work", LoadErrorKind::Network));
        assert!(!dir.is_loading());
        assert_eq!(dir.load_state(), &LoadState::Failed(LoadErrorKind::Network));
        assert!(dir.page_failed());
        assert_eq!(dir.search("").len(), 1, "failed reload keeps the SSE row");
    }

    #[test]
    fn legacy_shape_maps_to_directory_model_without_inventing_fields() {
        let legacy = serde_json::json!({
            "conversations": [
                {"conv_id": "g1", "is_group": true, "last_text": "Xin chào", "last_ts": 1797656504874i64, "num_msg": 12, "title": "Nhóm Dự án"},
                {"conv_id": "u1", "is_group": false, "last_text": "", "last_ts": 1797656000000i64, "num_msg": 3, "title": "Lan Ngọc"},
                {"conv_id": "  ", "is_group": false, "title": "bỏ"},
                {"is_group": false, "title": "thiếu id"}
            ]
        });
        let p = NodePage::parse_legacy(&legacy).expect("legacy page");
        assert_eq!(p.items.len(), 2);
        assert_eq!(p.next_cursor, None);
        assert_eq!(p.items[0].conv_id, "g1");
        assert_eq!(p.items[0].name, "Nhóm Dự án");
        assert!(p.items[0].is_group);
        assert_eq!(p.items[0].last_text.as_deref(), Some("Xin chào"));
        assert_eq!(p.items[0].last_ts, Some(1797656504874));
        assert_eq!(p.items[0].can_reply, None, "legacy never grants reply");
        assert_eq!(p.items[0].avatar_url, None);
        assert_eq!(p.items[0].unread_count, None);
        assert_eq!(p.items[1].name, "Lan Ngọc");
        assert!(!p.items[1].is_group);
        assert_eq!(p.items[1].last_text, None, "empty last_text stays unknown");
        assert!(NodePage::parse_legacy(&serde_json::json!({})).is_err());
    }

    #[test]
    fn legacy_fallback_page_dedupes_against_sse_and_applies_like_main_route() {
        let mut dir = Directory::default();
        let mut sse = message("huunam", "g1", "Tên SSE", true);
        sse.text = "tin mới".into();
        dir.observe(&sse);
        dir.observe(&message("huunam", "g2", "Nhóm khác", true));
        assert!(dir.start_load(4, "huunam"));
        let legacy = serde_json::json!({
            "conversations": [
                {"conv_id": "g1", "is_group": true, "last_text": "cũ", "last_ts": 1i64, "title": "Tên node"},
                {"conv_id": "u9", "is_group": false, "last_text": "hi", "last_ts": 5i64, "title": "Người mới"},
                {"conv_id": "u9", "is_group": false, "last_text": "trùng", "last_ts": 6i64, "title": "Trùng trong trang"}
            ]
        });
        let p = NodePage::parse_legacy(&legacy).unwrap();
        assert!(dir.apply_page(4, "huunam", p.clone()));
        // Re-applying the same page never duplicates (dedupe in apply_page).
        assert!(dir.start_reload_first_page(4, "huunam"));
        assert!(dir.apply_page(4, "huunam", p));
        let rows = dir.search("");
        assert_eq!(rows.len(), 3, "g1, g2 (SSE) + u9 (one, deduped)");
        assert!(!dir.has_more(), "legacy is one page, no next cursor");
        assert_eq!(dir.load_state(), &LoadState::Loaded);
        let g1 = rows.iter().find(|c| c.conversation_id == "g1").unwrap();
        assert_eq!(g1.name, "Tên SSE", "SSE metadata wins on collision");
        assert_eq!(g1.last_text.as_deref(), Some("tin mới"));
        let u9 = rows.iter().find(|c| c.conversation_id == "u9").unwrap();
        assert_eq!(u9.name, "Người mới");
        assert_eq!(u9.can_reply, None);
        assert_eq!(u9.avatar_url, None);
        assert_eq!(u9.unread_count, None);
        assert_eq!(u9.account, "huunam");
    }

    #[test]
    fn footer_is_honest_for_rows_plus_error_empty_loading_and_last_page() {
        // 9 SSE rows + failed page: footer must not say the node has no directory.
        let mut dir = Directory::default();
        for i in 0..9 {
            dir.observe(&message("huunam", &format!("c{i}"), &format!("Bạn {i}"), false));
        }
        assert!(dir.start_load(1, "huunam"));
        assert!(dir.fail_load(1, "huunam", LoadErrorKind::EndpointMissing));
        let line = dir.load_status_line();
        assert!(!line.contains("Node chưa có danh bạ"), "line: {line}");
        assert!(line.contains('9'), "shows visible count: {line}");
        assert!(line.contains("chưa tải đủ"), "says partial: {line}");
        assert!(line.contains("Thử lại"), "offers retry: {line}");
        assert!(dir.page_failed());
        assert_eq!(dir.search("").len(), 9);
        // 0 rows + EndpointMissing keeps the explicit message (real empty+error).
        let mut empty_failed = Directory::default();
        assert!(empty_failed.start_load(1, "huunam"));
        assert!(empty_failed.fail_load(1, "huunam", LoadErrorKind::EndpointMissing));
        assert!(empty_failed.load_status_line().contains("Node chưa có danh bạ"));
        assert_eq!(empty_failed.empty_kind(), Some(EmptyKind::Failed(LoadErrorKind::EndpointMissing)));
        // Loading / loaded / last page / loaded-empty.
        let mut loading = Directory::default();
        assert!(loading.start_load(1, "huunam"));
        assert_eq!(loading.load_status_line(), "Đang tải danh bạ…");
        assert!(loading.apply_page(1, "huunam", page(serde_json::json!({
            "items": [{"conv_id": "a", "thread": "user", "name": "A"}],
            "next_cursor": null
        }))));
        assert!(!loading.has_more(), "last page reached");
        assert_eq!(loading.load_state(), &LoadState::Loaded);
        assert_eq!(loading.load_status_line(), "");
        let mut empty = Directory::default();
        assert!(empty.start_load(1, "huunam"));
        assert!(empty.apply_page(1, "huunam", page(serde_json::json!({"items": [], "next_cursor": null}))));
        assert_eq!(empty.load_status_line(), "Danh bạ trống");
    }

    #[test]
    fn pagination_two_cursor_pages_stop_at_last_and_keep_order() {
        let mut dir = Directory::default();
        assert!(dir.start_load(2, "huunam"));
        assert!(dir.apply_page(2, "huunam", page(serde_json::json!({
            "items": [{"conv_id": "a", "thread": "user", "name": "A"}, {"conv_id": "b", "thread": "group", "name": "B"}],
            "next_cursor": "cur2"
        }))));
        assert!(dir.has_more());
        assert!(dir.start_next_page(2, "huunam"));
        assert!(dir.apply_page(2, "huunam", page(serde_json::json!({
            "items": [{"conv_id": "b", "thread": "group", "name": "B trùng"}, {"conv_id": "c", "thread": "user", "name": "C"}],
            "next_cursor": null
        }))));
        assert!(!dir.has_more());
        assert!(!dir.start_next_page(2, "huunam"));
        let ids: Vec<_> = dir.search("").into_iter().map(|c| c.conversation_id).collect();
        assert_eq!(ids, vec!["a", "b", "c"]);
        assert_eq!(dir.load_state(), &LoadState::Loaded);
    }

    #[test]
    fn node_last_message_legacy_call_placeholder_is_guarded() {
        let p = page(serde_json::json!({
            "items": [
                {"conv_id": "old", "thread": "user", "name": "Old",
                 "last_message": {"text": " sendBubbleMessage ", "ts": 1}},
                {"conv_id": "new", "thread": "group", "name": "New",
                 "last_message": {"text": "Cuộc gọi · 15 giây", "ts": 2}},
                {"conv_id": "literal", "thread": "user", "name": "Lit",
                 "last_message": {"text": "sendBubbleMessage again", "ts": 3}}
            ],
            "next_cursor": null
        }));
        let texts: Vec<_> = p.items.iter().map(|c| c.last_text.as_deref()).collect();
        assert_eq!(
            texts,
            vec![
                Some("Cuộc gọi"),
                Some("Cuộc gọi · 15 giây"),
                Some("sendBubbleMessage again")
            ]
        );
    }
}