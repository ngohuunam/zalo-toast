//! The pure state machine for the custom popup cards, ported from the
//! Go build's Popups/popups.go. It is deliberately free of any UI or
//! Win32 dependency so it can be unit-tested anywhere; the CPUI layer
//! renders it.
//!
//! The core design rule, learned from the native-toast build: a draft
//! lives in this manager, never only inside a transient surface. No
//! click anywhere can lose a draft — cards leave only through an
//! explicit dismiss, a successful send, the card cap, or Clear.

use std::collections::{BTreeSet, HashMap, HashSet};

/// Current persisted filter schema. Files from older builds have no
/// `version` field (deserialize as 0) and are disarmed on load: an old
/// enabled/only-conversation state must never tick "Lọc thông báo" after
/// startup/update. Only an explicit owner action in this schema persists
/// `version == FILTER_SCHEMA_VERSION` and may keep filtering enabled.
pub const FILTER_SCHEMA_VERSION: u32 = 2;

/// Local presentation filter; nonmatching messages remain retained until explicitly removed.
#[derive(Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, Debug)]
pub struct ToastFilter {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub keyword: String,
    #[serde(default)]
    pub conversation: String,
    #[serde(default)]
    pub account: String,
    /// "chỉ hội thoại này" flag: true when the conversation+account
    /// pair was picked from the contacts list (exact match), false
    /// for free-form substring filters. Serialized as a plain JSON
    /// field (default false) so old .env files that lack it load as
    /// substring mode; from_legacy promotes it to true when keyword
    /// holds a legacy @pin key.
    #[serde(default)]
    pub selected: bool,
    /// Group/direct discriminator for the exact selector (mirrors the
    /// old @pin `is_group` element). `None` = substring mode / unknown.
    #[serde(default)]
    pub selected_group: Option<bool>,
    /// Display name of the selected conversation, captured when the
    /// user picks a contact from the directory. Kept separate from
    /// `keyword` so the settings chip can show the name first and the
    /// raw ID second; empty when unknown (e.g. a legacy `@pin:` load,
    /// which never stored a name).
    #[serde(default)]
    pub selected_name: String,
}

impl Default for ToastFilter {
    fn default() -> Self {
        Self {
            version: FILTER_SCHEMA_VERSION,
            enabled: false,
            keyword: String::new(),
            conversation: String::new(),
            account: String::new(),
            selected: false,
            selected_group: None,
            selected_name: String::new(),
        }
    }
}

impl ToastFilter {
    const EXACT_PREFIX: &'static str = "@pin:";

    /// Safe migration for old/update state: any state written before the
    /// versioned schema (missing `version`, i.e. 0, or older/unknown) is
    /// discarded completely to the default OFF filter. Legacy `@pin:`
    /// keyword states and old only-conversation selectors are therefore
    /// never promoted or armed on startup/update. Only owner-enabled state
    /// already in the current schema survives.
    pub fn from_legacy(self) -> Self {
        if self.version != FILTER_SCHEMA_VERSION {
            return ToastFilter::default();
        }
        if self.keyword.starts_with(Self::EXACT_PREFIX) {
            // Defensive: a current-schema record must never smuggle a
            // legacy @pin key into the keyword slot.
            return ToastFilter::default();
        }
        self
    }

    /// Picking a contact fills conversation + account + selected,
    /// leaving keyword untouched (it is the user's own text). The
    /// contact's display name is kept in `selected_name` (never in
    /// `keyword`) so the settings chip can show it.
    pub fn for_contact(account: &str, conversation: &str, is_group: bool, name: &str) -> Self {
        Self {
            version: FILTER_SCHEMA_VERSION,
            enabled: true,
            keyword: String::new(),
            conversation: conversation.to_owned(),
            account: account.to_owned(),
            selected: true,
            selected_group: Some(is_group),
            selected_name: name.to_owned(),
        }
    }

    /// Short label for the exact selector's group/direct kind, for
    /// the settings chip. `None` in substring mode or when unknown.
    pub fn selected_kind_label(&self) -> Option<&'static str> {
        if !self.selected {
            return None;
        }
        match self.selected_group {
            Some(true) => Some("nhóm"),
            Some(false) => Some("cá nhân"),
            None => None,
        }
    }

    /// Readable settings-chip label for the exact selector: the
    /// conversation name first when known, the raw ID second, plus
    /// the group/direct label and the account. A legacy `@pin:` load
    /// has no name, so it shows the ID as the primary text.
    pub fn selected_chip_label(&self) -> String {
        let account = if self.account.is_empty() {
            "mọi tài khoản"
        } else {
            &self.account
        };
        let kind = self.selected_kind_label();
        let name = self.selected_name.trim();
        let primary = if name.is_empty() || name == self.conversation {
            self.conversation.as_str()
        } else {
            name
        };
        let mut detail = String::new();
        if let Some(kind) = kind {
            detail.push_str(kind);
            detail.push_str(" · ");
        }
        if primary == self.conversation.as_str() {
            detail.push_str(&self.conversation);
        } else {
            detail.push_str("ID ");
            detail.push_str(&self.conversation);
        }
        format!("Chỉ hội thoại: {primary} ({detail} — {account})")
    }

    /// Xoá hẳn bộ lọc đã lưu: tắt `enabled` và xoá selector + các trường
    /// conversation/account/keyword liên quan để mở lại app không tự bật lọc.
    pub fn clear_selected(mut self) -> Self {
        self.version = FILTER_SCHEMA_VERSION;
        self.enabled = false;
        self.keyword.clear();
        self.selected = false;
        self.selected_group = None;
        self.selected_name.clear();
        self.conversation.clear();
        self.account.clear();
        self
    }

    fn matches(&self, message: &Message) -> bool {
        if !self.enabled { return true; }
        let contains = |value: &str, query: &str| {
            value.to_lowercase().contains(&query.trim().to_lowercase())
        };
        // Legacy pin key still works for .env files written by older
        // versions; new filters use the `selected` flag instead.
        let keyword_matches = match self.keyword.strip_prefix(Self::EXACT_PREFIX) {
            Some(key) if valid_pin_key(key) => pin_key(message).as_deref() == Some(key),
            _ => contains(&message.text, &self.keyword),
        };
        let (conversation_matches, account_matches) = if self.selected {
            // Exact conversation + account match (case-sensitive),
            // group/direct discriminated like the old @pin key.
            let group_ok = self
                .selected_group
                .is_none_or(|g| message.is_group == g);
            (
                message.conversation_id == self.conversation && group_ok,
                message.account == self.account,
            )
        } else {
            (contains(&message.conversation_id, &self.conversation)
                || contains(&message.conversation_name, &self.conversation),
             contains(&message.account, &self.account))
        };
        keyword_matches && conversation_matches && account_matches
    }

    fn matches_card(&self, card: &Card) -> bool {
        !card.silent && card.messages.iter().any(|message| self.matches(message))
    }
}

/// Versioned JSON identity is delimiter-safe and survives node-session restarts.
/// Transport routing and display names deliberately do not define permanent pins.
fn pin_identity(account: &str, conversation: &str, is_group: bool) -> String {
    serde_json::to_string(&(1u8, account, conversation, is_group)).unwrap()
}

fn pin_key(message: &Message) -> Option<String> {
    if message.account.is_empty() || message.conversation_id.is_empty() { return None; }
    Some(pin_identity(&message.account, &message.conversation_id, message.is_group))
}

fn valid_pin_key(key: &str) -> bool {
    serde_json::from_str::<(u8, String, String, bool)>(key)
        .is_ok_and(|(version, account, conversation, _)| version == 1 && !account.is_empty() && !conversation.is_empty())
}
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::engine::{ConversationKey, Error, Interaction, Message};

/// MaxCards bounds the visible stack. When a new card would exceed it,
/// the oldest card is dropped and counted in Overflow.
pub const MAX_CARDS: usize = 5;

/// Delivers a reply through the node session. Mirrors the signature
/// the toast bridge used, so the host's send path is unchanged.
pub type SendFunc = Arc<dyn Fn(Message, String, String) -> Result<(), Error> + Send + Sync>;

pub type QuoteSendFunc =
    Arc<dyn Fn(Message, String, String, bool) -> Result<(), Error> + Send + Sync>;
pub type ReactFunc = Arc<dyn Fn(Message, String, String) -> Result<(), Error> + Send + Sync>;

pub const REACTION_ICONS: [&str; 17] = [
    "heart", "like", "haha", "wow", "cry", "angry", "kiss", "joy", "dislike", "rose", "ok", "love",
    "sad", "cool", "bomb", "thanks", "pray",
];

/// The six reactions Zalo's own picker offers for free, in Zalo's
/// order; everything beyond them sits behind the picker's paid "+".
/// The toast picker offers exactly these six. The wider
/// REACTION_ICONS set stays valid on the send path.
pub const REACTION_PICKER_ICONS: [&str; 6] = ["heart", "like", "haha", "wow", "cry", "angry"];

/// Display glyph for a picker reaction. The picker shows glyphs, not
/// names; the send path and reaction state keep using the icon names.
pub fn reaction_glyph(icon: &str) -> &'static str {
    match icon {
        "heart" => "❤️",
        "like" => "👍",
        "haha" => "😆",
        "wow" => "😮",
        "cry" => "😢",
        "angry" => "😡",
        _ => "☺",
    }
}

#[derive(Default)]
struct Actions {
    reply: Option<QuoteSendFunc>,
    react: Option<ReactFunc>,
}

/// A card's send lifecycle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Idle,
    Sending,
    Failed,
    Succeeded,
}

/// State for one explicit (message, icon) reaction operation.
#[derive(Clone, Debug)]
pub struct MessageReaction {
    pub message: Message,
    pub icon: String,
    pub status: Status,
    pub err: String,
    pub idem: String,
}

/// One popup: an active conversation's arrivals plus the reply being composed.
/// Snapshots are copies; mutate cards only through Manager methods.
#[derive(Clone, Debug)]
pub struct Card {
    pub id: u64,
    pub pinned: bool,
    /// Latest arrival, used for reply provenance.
    pub message: Message,
    /// Every arrival in receive order internally; snapshots project matching rows
    /// only. Hidden history remains manager-owned until explicit removal.
    /// The shared immutable copy keeps unfiltered snapshots cheap; a new arrival
    /// clones it once only when another snapshot still holds the previous value.
    pub messages: Arc<Vec<Message>>,
    /// Number of arrivals represented by this card, including the latest message.
    pub message_count: u64,
    pub draft: String,
    /// The idempotency key of the most recent send attempt for this
    /// card. It is reused while the retried text is unchanged and
    /// replaced when the text is edited — the same discipline as the
    /// window reply.
    pub idem: String,
    pub status: Status,
    /// A short, user-safe failure line shown on the card.
    pub err: String,
    pub demo: bool,
    pub quoted: bool,
    pub react_status: Status,
    pub react_icon: String,
    pub react_err: String,
    pub react_idem: String,
    /// Target of the latest reaction, including while it is in flight.
    pub react_message: Option<Message>,
    pub reactions: Vec<MessageReaction>,
    quote_target: Option<Message>,
    attempted_quote_message: Option<Message>,
    attempted_quote: bool,
    attempted_text: String,
    draft_revision: u64,
    attempted_revision: u64,
    attempted_draft: String,
    sending_count: u64,
    completion_pending: bool,
    /// Once filtering has hidden history, quota changes must not discard it.
    retain_on_overflow: bool,
    silent: bool,
}

impl Card {
    /// Explicit row selection stays pinned across arrivals; otherwise use latest.
    pub fn quote_message(&self) -> &Message {
        self.quote_target.as_ref().unwrap_or(&self.message)
    }

    pub fn reaction_for(&self, message: &Message) -> Option<&MessageReaction> {
        self.reactions.iter().rev().find(|r| &r.message == message)
    }

    /// A retry label belongs only to the unchanged failed operation.
    pub fn is_reply_retry(&self) -> bool {
        self.status == Status::Failed
            && !self.idem.is_empty()
            && self.attempted_text == self.draft.trim()
            && self.attempted_quote == self.quoted
            && (!self.quoted || self.attempted_quote_message.as_ref() == Some(self.quote_message()))
    }
}

/// How long a snoozed error alert stays hidden before it
/// re-appears while the condition persists.
pub const ALERT_SNOOZE_MS: i64 = 15 * 60 * 1_000;
/// How long the recovery notice stays up after the connection
/// comes back.
pub const ALERT_RECOVERY_MS: i64 = 8_000;

/// The severity class of the standalone alert — deliberately NOT
/// a card: an error condition is not a chat message, does not
/// consume card quota, and is never evicted by message flow.
///
/// Two families share the one visible slot (the full design is in
/// SPEC.md flow 8): node→Zalo HEALTH alerts (Down / NeedsLogin /
/// Recovered) and app→node LINK alerts (LinkDown / AuthDenied).
/// When both families have a live alert, the higher priority
/// shows: AuthDenied > LinkDown > NeedsLogin > Down > Recovered —
/// a dead link masks stale health news, and an auth refusal masks
/// everything (retrying is pointless until the token is fixed).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlertKind {
    /// The node's Zalo connection is down; the node is retrying.
    Down,
    /// The node's Zalo session is over; a human must re-login.
    NeedsLogin,
    /// The connection came back; a transient good-news notice.
    Recovered,
    /// The app cannot reach the node at all (node off, suspended,
    /// network down); the engine is retrying.
    LinkDown,
    /// The node refused the app's token (401). Retrying cannot
    /// fix this; the user must correct the configuration.
    AuthDenied,
}

impl AlertKind {
    /// Display priority when several alerts are live at once.
    pub fn priority(self) -> u8 {
        match self {
            AlertKind::AuthDenied => 4,
            AlertKind::LinkDown => 3,
            AlertKind::NeedsLogin => 2,
            AlertKind::Down => 1,
            AlertKind::Recovered => 0,
        }
    }

    /// Link-family alerts describe the app↔node path; the rest
    /// describe the node's own Zalo health.
    pub fn is_link(self) -> bool {
        matches!(self, AlertKind::LinkDown | AlertKind::AuthDenied)
    }
}

/// One alert slot per family (health / link), keyed to the
/// account it describes. Raised and cleared by health or session
/// transitions; refreshed in place by later transitions of the
/// same outage instead of stacking.
#[derive(Clone, Debug)]
pub struct Alert {
    pub account: String,
    pub kind: AlertKind,
    /// Wall-clock ms when the outage began (Down/NeedsLogin).
    pub since: i64,
    /// The node's current reconnect attempt (Down only).
    pub attempt: u32,
    /// The node's last connection error, for display (Down only).
    pub last_error: String,
    /// Total outage length once known (Recovered).
    pub downtime_ms: Option<i64>,
    /// Hidden until this wall-clock ms (snooze); 0 = not snoozed.
    pub snoozed_until_ms: i64,
    /// Auto-clear at this wall-clock ms (Recovered); 0 = none.
    pub expires_ms: i64,
}

struct Inner {
    cards: Vec<Card>,
    pinned_conversations: BTreeSet<String>,
    filter: ToastFilter,
    /// False-only delivery advisory, scoped to this connection lifetime.
    reply_advisories: HashMap<ConversationKey, Interaction>,
    health_alert: Option<Alert>,
    link_alert: Option<Alert>,
    next_id: u64,
    idem_seq: u64,
    overflow: usize,
    closed: bool,
}

impl Inner {
    fn cap_regular(&mut self) {
        let excess = self.cards.iter()
            .filter(|c| !c.pinned && self.filter.matches_card(c)).count()
            .saturating_sub(MAX_CARDS);
        let mut seen = 0;
        let filter = &self.filter;
        let overflow = &mut self.overflow;
        self.cards.retain(|card| {
            if card.pinned || !filter.matches_card(card) { return true; }
            seen += 1;
            if seen <= excess && !card.retain_on_overflow {
                *overflow += 1;
                false
            } else {
                true
            }
        });
    }

    fn retain_filtered_history(&mut self) {
        for card in &mut self.cards {
            if card.messages.iter().any(|message| !self.filter.matches(message)) {
                card.retain_on_overflow = true;
            }
        }
    }

    fn slot(&mut self, link: bool) -> &mut Option<Alert> {
        if link {
            &mut self.link_alert
        } else {
            &mut self.health_alert
        }
    }

    /// The alert to show at `now_ms`: reaps a lapsed recovery
    /// notice, then picks the highest-priority visible alert
    /// across the two family slots.
    fn visible_alert(&mut self, now_ms: i64) -> Option<Alert> {
        if let Some(a) = &self.health_alert {
            if a.kind == AlertKind::Recovered && a.expires_ms > 0 && now_ms >= a.expires_ms {
                self.health_alert = None;
            }
        }
        let mut best: Option<Alert> = None;
        for a in [&self.health_alert, &self.link_alert].into_iter().flatten() {
            if a.snoozed_until_ms > now_ms {
                continue;
            }
            if best
                .as_ref()
                .is_none_or(|b: &Alert| a.kind.priority() > b.kind.priority())
            {
                best = Some(a.clone());
            }
        }
        best
    }
}

/// Manager owns the ordered card list (oldest first, newest last).
/// All methods are safe to call from any thread.
pub struct Manager {
    on_change: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
    on_status: Mutex<Option<Arc<dyn Fn(String) + Send + Sync>>>,
    send: Option<SendFunc>,
    actions: Actions,
    /// When set, a successful send waits for the UI to persist its current
    /// editor draft before the card can be removed.
    defer_completion: AtomicBool,
    inner: Mutex<Inner>,
}

impl Manager {
    pub fn new(send: Option<SendFunc>) -> Manager {
        Manager {
            on_change: Mutex::new(None),
            on_status: Mutex::new(None),
            send,
            actions: Actions::default(),
            defer_completion: AtomicBool::new(false),
            inner: Mutex::new(Inner {
                cards: Vec::new(),
                pinned_conversations: BTreeSet::new(),
                filter: ToastFilter::default(),
                reply_advisories: HashMap::new(),
                health_alert: None,
                link_alert: None,
                next_id: 0,
                idem_seq: 0,
                overflow: 0,
                closed: false,
            }),
        }
    }

    /// ACT callbacks retain success on the card; the legacy constructor
    /// keeps its original dismiss-on-success contract.
    pub fn with_actions(reply: Option<QuoteSendFunc>, react: Option<ReactFunc>) -> Self {
        let mut manager = Self::new(None);
        manager.actions = Actions { reply, react };
        manager
    }

    pub fn set_quote(&self, id: u64, quoted: bool) {
        {
            let mut g = self.inner.lock().unwrap();
            if let Some(c) = g.cards.iter_mut().find(|c| c.id == id) {
                if c.status == Status::Sending
                    || c.react_status == Status::Sending
                    || (quoted && !c.quote_message().can_reply())
                {
                    return;
                }
                c.quoted = quoted;
                if !quoted {
                    c.quote_target = None;
                }
            }
        }
        self.changed();
    }

    /// Select only an actual retained message, never caller-supplied provenance.
    /// Changing the target does not mutate the draft or its revision.
    pub fn set_quote_message(&self, id: u64, message: &Message) {
        {
            let mut g = self.inner.lock().unwrap();
            let Some(c) = g.cards.iter_mut().find(|c| c.id == id) else {
                return;
            };
            if c.status == Status::Sending || c.react_status == Status::Sending {
                return;
            }
            let Some(target) = c.messages.iter().find(|m| *m == message) else {
                return;
            };
            if !target.can_reply() {
                return;
            }
            c.quote_target = Some(target.clone());
            c.quoted = true;
        }
        self.changed();
    }

    /// Runs after every mutation so the renderer can repaint or
    /// show/hide its window.
    pub fn set_on_change(&self, f: Arc<dyn Fn() + Send + Sync>) {
        *self.on_change.lock().unwrap() = Some(f);
    }

    /// Receives short user-facing status lines (send outcomes) for the
    /// host's status bar.
    pub fn set_on_status(&self, f: Arc<dyn Fn(String) + Send + Sync>) {
        *self.on_status.lock().unwrap() = Some(f);
    }

    /// Defer successful-send removal until the UI has written its current
    /// editor buffer into the manager. The UI calls [`Manager::resolve_completion`]
    /// after that write; direct manager users keep the immediate behavior.
    pub fn set_defer_completion(&self, defer: bool) {
        self.defer_completion.store(defer, Ordering::SeqCst);
    }

    /// Whether a successful send is waiting for the UI frame to reconcile.
    pub fn completion_pending(&self, id: u64) -> bool {
        self.inner
            .lock()
            .unwrap()
            .cards
            .iter()
            .find(|c| c.id == id)
            .is_some_and(|c| c.completion_pending)
    }

    fn changed(&self) {
        let cb = self.on_change.lock().unwrap().clone();
        if let Some(cb) = cb {
            cb();
        }
    }

    fn status(&self, s: &str) {
        let cb = self.on_status.lock().unwrap().clone();
        if let Some(cb) = cb {
            cb(s.to_string());
        }
    }

    /// Update an active conversation's card, or append one, and return its ID.
    /// Updates keep the card's position, draft and send lifecycle.
    /// Replayed nonempty message IDs already in that card are a no-op.
    /// When the stack is full the oldest card is dropped first (a send
    /// already in flight for it simply completes into a card that no
    /// longer exists).
    pub fn add(&self, msg: Message) -> u64 {
        self.add_inner(msg, false, false)
    }

    /// Keep muted history and advisories, without creating a visible card.
    pub fn add_silent(&self, msg: Message) -> u64 {
        self.add_inner(msg, false, true)
    }

    /// Append the demo card. A demo card's send never reaches the
    /// network: it completes locally, exactly as the demo toast did.
    pub fn show_demo(&self) -> u64 {
        self.add_inner(
            Message::display_only(
                "",
                "",
                "zrust notification demo",
                "zrust",
                "Type a reply to test the popup input. This demo never sends a network request.",
                "",
                false,
                0,
            ),
            true,
            false,
        )
    }

    /// Raise or refresh the standalone alert in its family slot.
    /// A refresh of the SAME outage (same account, kind and
    /// start) keeps an active snooze — repeated transitions must
    /// not un-hide an alert the user just put away.
    pub fn set_alert(&self, mut alert: Alert) {
        {
            let mut g = self.inner.lock().unwrap();
            if g.closed {
                return;
            }
            let slot = g.slot(alert.kind.is_link());
            if let Some(old) = &*slot {
                if old.account == alert.account
                    && old.kind == alert.kind
                    && old.since == alert.since
                {
                    alert.snoozed_until_ms = old.snoozed_until_ms;
                }
            }
            *slot = Some(alert);
        }
        self.changed();
    }

    /// Hide the currently VISIBLE error alert for
    /// ALERT_SNOOZE_MS. The condition is not resolved — the
    /// alert returns when the snooze lapses, and the main window
    /// keeps the status line. A recovery notice is never
    /// snoozed (it expires instead). Snoozing acts on the alert
    /// the user can see (the priority winner), not a hidden one.
    pub fn snooze_alert(&self, now_ms: i64) {
        {
            let mut g = self.inner.lock().unwrap();
            let Some(visible) = g.visible_alert(now_ms) else {
                return;
            };
            if visible.kind == AlertKind::Recovered {
                return;
            }
            if let Some(a) = g.slot(visible.kind.is_link()).as_mut() {
                a.snoozed_until_ms = now_ms + ALERT_SNOOZE_MS;
            }
        }
        self.changed();
    }

    /// Dismiss the visible recovery notice (its close button).
    /// Only a Recovered winner is dropped — an error alert is
    /// snoozed, never dismissed, from that button.
    pub fn clear_alert(&self, now_ms: i64) {
        {
            let mut g = self.inner.lock().unwrap();
            if let Some(visible) = g.visible_alert(now_ms) {
                if visible.kind == AlertKind::Recovered {
                    g.health_alert = None;
                }
            }
        }
        self.changed();
    }

    /// Drop one family's alert slot entirely (its condition
    /// resolved, or the session that owned it ended).
    pub fn clear_alerts(&self, link: bool) {
        {
            let mut g = self.inner.lock().unwrap();
            *g.slot(link) = None;
        }
        self.changed();
    }

    /// The alert to show at `now_ms`, if any: the
    /// highest-priority visible alert across both families. A
    /// lapsed recovery notice is reaped here; a snoozed error
    /// stays stored but hidden.
    pub fn alert(&self, now_ms: i64) -> Option<Alert> {
        let mut g = self.inner.lock().unwrap();
        g.visible_alert(now_ms)
    }

    /// The raw content of one alert slot (link or health),
    /// regardless of snooze or priority — for callers that
    /// refresh an alert and must keep the identity (start time)
    /// of the outage already recorded there.
    pub fn slot_alert(&self, link: bool) -> Option<Alert> {
        let g = self.inner.lock().unwrap();
        if link {
            g.link_alert.clone()
        } else {
            g.health_alert.clone()
        }
    }

    /// The next wall-clock instant at which `alert`'s answer can
    /// change on its own (a snooze lapsing or a recovery notice
    /// expiring) — the renderer arms a repaint for it.
    pub fn alert_wake_ms(&self, now_ms: i64) -> Option<i64> {
        let g = self.inner.lock().unwrap();
        let mut wakes: Vec<i64> = Vec::new();
        for a in [&g.health_alert, &g.link_alert].into_iter().flatten() {
            if a.snoozed_until_ms > now_ms {
                wakes.push(a.snoozed_until_ms);
            }
            if a.kind == AlertKind::Recovered && a.expires_ms > now_ms {
                wakes.push(a.expires_ms);
            }
        }
        wakes.into_iter().min()
    }

    fn add_inner(&self, mut msg: Message, demo: bool, silent: bool) -> u64 {
        let id = {
            let mut g = self.inner.lock().unwrap();
            if g.closed {
                return 0;
            }
            if !demo {
                // Cold first arrivals fail open until a node-supplied false.
                // Update metadata only; count remains the arrival/timer signal.
                let mut advisory_changed = false;
                if let Some(key) = msg.conversation_key() {
                    if !msg.can_reply() {
                        g.reply_advisories.insert(key.clone(), msg.interaction.clone().unwrap());
                    }
                    if let Some(advisory) = g.reply_advisories.get(&key).cloned() {
                        msg.interaction = Some(advisory.clone());
                        for card in &mut g.cards {
                            if card.demo || !card.message.same_conversation(&msg) { continue; }
                            let mut refresh = |target: &mut Message| {
                                if target.interaction.as_ref() != Some(&advisory) {
                                    target.interaction = Some(advisory.clone());
                                    advisory_changed = true;
                                }
                            };
                            refresh(&mut card.message);
                            // Preserve shared history identity for metadata no-ops.
                            if card.messages.iter().any(|target| target.interaction.as_ref() != Some(&advisory)) {
                                for target in Arc::make_mut(&mut card.messages) { refresh(target); }
                            }
                            if let Some(target) = &mut card.quote_target { refresh(target); }
                            if let Some(target) = &mut card.attempted_quote_message { refresh(target); }
                            if let Some(target) = &mut card.react_message { refresh(target); }
                            for reaction in &mut card.reactions { refresh(&mut reaction.message); }
                        }
                    }
                }
                if let Some(card) = g
                    .cards
                    .iter_mut()
                    .find(|c| !c.demo && (c.message.same_conversation(&msg)
                        || (c.pinned && pin_key(&c.message).is_some_and(|key| Some(key) == pin_key(&msg)))))
                {
                    if !msg.message_id.is_empty()
                        && card.messages.iter().any(|m| m.message_id == msg.message_id)
                    {
                        // Advisory only: retain original content, counts and drafts.
                        let explicit = msg.interaction.as_ref().and_then(|i| i.can_reply).is_some();
                        let mut updated = advisory_changed;
                        let mut refresh = |target: &mut Message| {
                            if explicit && target.message_id == msg.message_id
                                && target.interaction != msg.interaction
                            {
                                target.interaction = msg.interaction.clone();
                                updated = true;
                            }
                        };
                        refresh(&mut card.message);
                        if explicit && card.messages.iter().any(|target| {
                            target.message_id == msg.message_id && target.interaction != msg.interaction
                        }) {
                            for target in Arc::make_mut(&mut card.messages) { refresh(target); }
                        }
                        if let Some(target) = &mut card.quote_target { refresh(target); }
                        if let Some(target) = &mut card.attempted_quote_message { refresh(target); }
                        if let Some(target) = &mut card.react_message { refresh(target); }
                        for reaction in &mut card.reactions { refresh(&mut reaction.message); }
                        let id = card.id;
                        drop(g);
                        if updated { self.changed(); }
                        return id;
                    }
                    if msg.advisory_update_only {
                        drop(g);
                        if advisory_changed { self.changed(); }
                        return 0;
                    }
                    // Existing pins stay live. Unmuting alone never replays a backlog.
                    card.silent = silent && (!card.pinned || card.silent);
                    Arc::make_mut(&mut card.messages).push(msg.clone());
                    card.message = msg;
                    card.message_count = card.message_count.saturating_add(1);
                    let id = card.id;
                    g.retain_filtered_history();
                    g.cap_regular();
                    drop(g);
                    self.changed();
                    return id;
                }
            }
            // Metadata replays must not resurrect dismissed cards.
            if msg.advisory_update_only { return 0; }
            let pinned = !demo && pin_key(&msg).is_some_and(|key| g.pinned_conversations.contains(&key));
            g.next_id += 1;
            let id = g.next_id;
            g.cards.push(Card {
                id,
                pinned,
                messages: Arc::new(vec![msg.clone()]),
                message: msg,
                message_count: 1,
                draft: String::new(),
                idem: String::new(),
                status: Status::Idle,
                err: String::new(),
                demo,
                quoted: false,
                react_status: Status::Idle,
                react_icon: String::new(),
                react_err: String::new(),
                react_idem: String::new(),
                react_message: None,
                reactions: Vec::new(),
                quote_target: None,
                attempted_quote_message: None,
                attempted_quote: false,
                attempted_text: String::new(),
                draft_revision: 0,
                attempted_revision: 0,
                attempted_draft: String::new(),
                sending_count: 0,
                completion_pending: false,
                retain_on_overflow: false,
                silent,
            });
            // Hidden cards are retained, and pins never consume the regular quota.
            g.retain_filtered_history();
            g.cap_regular();
            id
        };
        self.changed();
        id
    }

    /// Remove one card without sending. It is the only user gesture
    /// that discards a draft.
    pub fn dismiss(&self, id: u64) {
        {
            let mut g = self.inner.lock().unwrap();
            g.cards.retain(|c| c.id != id);
        }
        self.changed();
    }

    /// Record the card's current reply text. The renderer calls it as
    /// the user types, so the manager always holds the newest draft.
    pub fn set_draft(&self, id: u64, text: &str) {
        let mut g = self.inner.lock().unwrap();
        if let Some(c) = g.cards.iter_mut().find(|c| c.id == id) {
            if c.draft != text {
                c.draft = text.to_string();
                c.draft_revision = c.draft_revision.wrapping_add(1);
            }
        }
    }

    /// Move a card into the sending state and return the exact
    /// (message, text, idem) to deliver. The idem is reused when the
    /// text is unchanged since the last attempt and freshly minted
    /// when it was edited. Returns None when the card is gone, already
    /// sending, or the draft is empty (in which case the card carries
    /// an explanatory error).
    pub fn begin_send(&self, id: u64) -> Option<(Message, String, String)> {
        let result = {
            let mut g = self.inner.lock().unwrap();
            let idx = g.cards.iter().position(|c| c.id == id)?;
            if g.cards[idx].status == Status::Sending
                || g.cards[idx].react_status == Status::Sending
            {
                return None;
            }
            let target = if g.cards[idx].quoted {
                g.cards[idx].quote_message().clone()
            } else {
                g.cards[idx].message.clone()
            };
            if !target.can_reply() {
                // Per-message advisory only: never infer/cache group policy.
                g.cards[idx].status = Status::Failed;
                if g.cards[idx].err.is_empty() {
                    g.cards[idx].err = "Tin này không cho phép trả lời.".to_string();
                }
                drop(g);
                self.changed();
                return None;
            }
            if g.cards[idx].quoted && !g.cards[idx].demo {
                if let Err(err) = target.quote() {
                    g.cards[idx].status = Status::Failed;
                    g.cards[idx].err = err.to_string();
                    drop(g);
                    self.changed();
                    return None;
                }
            }
            let text = g.cards[idx].draft.trim().to_string();
            if text.is_empty() {
                g.cards[idx].status = Status::Failed;
                g.cards[idx].err = "Nhập nội dung trả lời trước khi gửi.".to_string();
                None
            } else {
                if g.cards[idx].idem.is_empty()
                    || g.cards[idx].attempted_text != text
                    || g.cards[idx].attempted_quote != g.cards[idx].quoted
                    || (g.cards[idx].quoted
                        && g.cards[idx].attempted_quote_message.as_ref() != Some(&target))
                {
                    g.idem_seq += 1;
                    let seq = g.idem_seq;
                    g.cards[idx].idem = format!("popup-{}-{}", now_nanos(), seq);
                }
                let c = &mut g.cards[idx];
                c.attempted_text = text.clone();
                c.attempted_revision = c.draft_revision;
                c.attempted_quote = c.quoted;
                c.attempted_quote_message = c.quoted.then(|| target.clone());
                c.attempted_draft = c.draft.clone();
                c.sending_count = c.message_count;
                c.status = Status::Sending;
                c.completion_pending = false;
                c.err = String::new();
                Some((target, text, c.idem.clone()))
            }
        };
        if result.is_some() {
            self.changed();
        } else {
            // The empty-draft path also mutates (it sets the error).
            self.changed();
        }
        result
    }

    /// Record an accepted reply without discarding newer edits.
    fn reply_accepted(&self, id: u64) {
        {
            let mut g = self.inner.lock().unwrap();
            if let Some(c) = g.cards.iter_mut().find(|c| c.id == id) {
                if c.status != Status::Sending {
                    return;
                }
                if self.defer_completion.load(Ordering::SeqCst) && !c.demo {
                    // Keep the action locked until the UI persists same-frame edits.
                    c.completion_pending = true;
                } else {
                    c.status = Status::Succeeded;
                    c.err.clear();
                    if c.draft_revision == c.attempted_revision {
                        c.draft.clear();
                    }
                    // A subsequent explicit send is a new action, not a replay.
                    c.idem.clear();
                }
            }
        }
        self.changed();
        self.status("Node đã nhận yêu cầu trả lời; chưa xác nhận giao tin.");
    }

    /// Remove an answered card unless newer arrivals or draft edits need it.
    /// With deferred completion, only record that the send succeeded.
    pub fn send_succeeded(&self, id: u64) {
        self.complete_send(id, false);
    }

    /// Reconcile a deferred successful send after the UI persisted its current
    /// editor draft with [`Manager::set_draft`]. New arrivals still win.
    pub fn resolve_completion(&self, id: u64) {
        {
            let mut g = self.inner.lock().unwrap();
            let Some(idx) = g.cards.iter().position(|c| c.id == id) else {
                return;
            };
            if !g.cards[idx].completion_pending {
                return;
            }
            g.cards[idx].completion_pending = false;
            let c = &mut g.cards[idx];
            if c.status != Status::Sending {
                return;
            }
            if self.actions.reply.is_some() {
                // ACT success stays visible with its grouped history/reactions.
                // Revision equality, not text equality, protects edited-back drafts.
                c.status = Status::Succeeded;
                c.err.clear();
                if c.draft_revision == c.attempted_revision {
                    c.draft.clear();
                }
                c.idem.clear();
            } else if c.message_count == c.sending_count
                && c.draft_revision == c.attempted_revision
                && c.draft == c.attempted_draft
            {
                g.cards.remove(idx);
            } else {
                // The old reply cannot dismiss a message/draft that arrived in flight.
                c.status = Status::Idle;
                c.err.clear();
                c.idem.clear();
                c.attempted_text.clear();
                c.attempted_draft.clear();
            }
        }
        self.changed();
    }

    fn complete_send(&self, id: u64, force: bool) {
        {
            let mut g = self.inner.lock().unwrap();
            let Some(idx) = g.cards.iter().position(|c| c.id == id) else {
                return;
            };
            let c = &mut g.cards[idx];
            if c.status != Status::Sending {
                return;
            }
            if !force && self.defer_completion.load(Ordering::SeqCst) {
                c.completion_pending = true;
                drop(g);
                self.changed();
                return;
            }
            if self.actions.reply.is_some() {
                // ACT success stays visible with its grouped history/reactions.
                // Revision equality, not text equality, protects edited-back drafts.
                c.status = Status::Succeeded;
                c.err.clear();
                if c.draft_revision == c.attempted_revision {
                    c.draft.clear();
                }
                c.idem.clear();
            } else if c.message_count == c.sending_count
                && c.draft_revision == c.attempted_revision
                && c.draft == c.attempted_draft
            {
                g.cards.remove(idx);
            } else {
                // The old reply cannot dismiss a message/draft that arrived in flight.
                c.status = Status::Idle;
                c.err.clear();
                c.idem.clear();
                c.attempted_text.clear();
                c.attempted_draft.clear();
            }
        }
        self.changed();
    }

    /// Return the card to a visible failed state. The draft and the
    /// idem survive, so a retry of the same text is the same
    /// operation.
    pub fn send_failed(&self, id: u64, err: &Error) {
        {
            let mut g = self.inner.lock().unwrap();
            if let Some(c) = g.cards.iter_mut().find(|c| c.id == id) {
                c.status = Status::Failed;
                c.completion_pending = false;
                c.err = err.to_string();
            }
        }
        self.changed();
    }

    /// Run the full send cycle for a card: begin_send, deliver in the
    /// background, then send_succeeded or send_failed. Demo cards
    /// complete locally without touching the network.
    pub fn send(self: &Arc<Self>, id: u64) {
        let demo = {
            let g = self.inner.lock().unwrap();
            g.cards.iter().find(|c| c.id == id).map(|c| c.demo)
        };
        let Some((msg, text, idem)) = self.begin_send(id) else {
            return;
        };
        if demo.unwrap_or(false) {
            if self.actions.reply.is_some() {
                self.reply_accepted(id);
            } else {
                self.complete_send(id, true);
            }
            self.status("Đã trả lời ở popup thử — không gửi lên node.");
            return;
        }
        if let Some(send) = self.actions.reply.clone() {
            let quoted = {
                let g = self.inner.lock().unwrap();
                g.cards
                    .iter()
                    .find(|c| c.id == id)
                    .map(|c| c.attempted_quote)
                    .unwrap_or(false)
            };
            let me = self.clone();
            std::thread::spawn(move || match send(msg, text, idem, quoted) {
                Ok(()) => me.reply_accepted(id),
                Err(e) => {
                    me.send_failed(id, &e);
                    me.status(&e.to_string());
                }
            });
            return;
        }
        let Some(send) = self.send.clone() else {
            self.send_failed(id, &crate::engine::failure("NO_CONN", "chưa kết nối"));
            return;
        };
        let me = self.clone();
        std::thread::spawn(move || match send(msg, text, idem) {
            Ok(()) => me.send_succeeded(id),
            Err(e) => {
                let line = format!("Gửi trả lời lỗi: {}", e);
                me.send_failed(id, &e);
                me.status(&line);
            }
        });
    }

    /// Explicit reaction attempts never overlap either action on this card.
    /// Failures are not automatically retried; a user retry keeps the key.
    pub fn react(self: &Arc<Self>, id: u64, icon: &str) {
        let message = {
            let g = self.inner.lock().unwrap();
            g.cards
                .iter()
                .find(|c| c.id == id)
                .map(|c| c.message.clone())
        };
        if let Some(message) = message {
            self.react_message(id, &message, icon);
        }
    }

    pub fn react_message(self: &Arc<Self>, id: u64, message: &Message, icon: &str) {
        let request = {
            let mut g = self.inner.lock().unwrap();
            let Some(idx) = g.cards.iter().position(|c| c.id == id) else {
                return;
            };
            let c = &g.cards[idx];
            if c.status == Status::Sending || c.react_status == Status::Sending {
                return;
            }
            if !REACTION_ICONS.contains(&icon) {
                return;
            }
            let Some(target) = c.messages.iter().find(|m| *m == message).cloned() else {
                return;
            };
            // Locked messages (can_reply=false) never expose react controls;
            // enforce that even if a caller bypasses the UI gate.
            if !target.can_reply() {
                return;
            }
            let retry_key = c
                .reactions
                .iter()
                .find(|r| r.message == target && r.icon == icon && r.status == Status::Failed)
                .map(|r| r.idem.clone());
            let idem = if let Some(key) = retry_key {
                key
            } else {
                g.idem_seq += 1;
                format!("popup-react-{}-{}", now_nanos(), g.idem_seq)
            };
            let c = &mut g.cards[idx];
            c.reactions
                .retain(|r| !(r.message == target && r.icon == icon));
            c.reactions.push(MessageReaction {
                message: target.clone(),
                icon: icon.to_string(),
                status: Status::Sending,
                err: String::new(),
                idem: idem.clone(),
            });
            c.react_message = Some(target.clone());
            c.react_idem = idem;
            c.react_icon = icon.to_string();
            c.react_status = Status::Sending;
            c.react_err.clear();
            (target, c.react_idem.clone(), c.demo)
        };
        self.changed();
        let me = self.clone();
        let icon = icon.to_string();
        std::thread::spawn(move || {
            let result = if request.2 {
                Ok(())
            } else if let Some(callback) = &me.actions.react {
                callback(request.0.clone(), icon, request.1.clone())
            } else {
                Err(crate::engine::failure("NO_CONN", "chưa kết nối"))
            };
            {
                let mut g = me.inner.lock().unwrap();
                if let Some(c) = g.cards.iter_mut().find(|c| c.id == id) {
                    match result {
                        Ok(()) => {
                            c.react_status = Status::Succeeded;
                            c.react_err.clear();
                        }
                        Err(e) => {
                            c.react_status = Status::Failed;
                            c.react_err = e.to_string();
                        }
                    }
                    if let Some(reaction) = c.reactions.iter_mut().find(|r| r.idem == request.1) {
                        reaction.status = c.react_status;
                        reaction.err = c.react_err.clone();
                    }
                }
            }
            me.changed();
        });
    }

    /// Drop every card and both alerts (used on disconnect and shutdown).
    pub fn clear(&self) {
        {
            let mut g = self.inner.lock().unwrap();
            g.cards.clear();
            g.reply_advisories.clear();
            g.health_alert = None;
            g.link_alert = None;
            g.overflow = 0;
        }
        self.changed();
    }

    /// Dismiss all cards except replies currently being delivered.
    /// The alert is not a card and is never touched by bulk dismiss:
    /// it belongs to the node's health state, not to the message
    /// flow the user is clearing.
    /// Their draft, quote target and in-flight state remain owned by the manager.
    /// Cancel before removing cards. The callback must not re-enter the manager.
    pub fn dismiss_all_except_sending(&self, cancel: impl FnOnce(&HashSet<String>)) {
        let mut dismissed = HashSet::new();
        {
            let mut g = self.inner.lock().unwrap();
            // Use the full histories under the dismissal lock. The UI snapshot
            // may omit filtered messages or entire overflow cards.
            for card in g.cards.iter().filter(|c| c.status != Status::Sending) {
                for media in card.messages.iter().filter_map(|m| m.media.as_ref()) {
                    dismissed.insert(media.thumbnail_url().to_owned());
                }
            }
            for card in g.cards.iter().filter(|c| c.status == Status::Sending) {
                for media in card.messages.iter().filter_map(|m| m.media.as_ref()) {
                    dismissed.remove(media.thumbnail_url());
                }
            }
            // Serialize with dequeue and completion while owners are still present.
            cancel(&dismissed);
            g.cards.retain(|card| card.status == Status::Sending);
            g.overflow = 0;
        }
        self.changed();
    }

    /// Drop every card and make later adds no-ops.
    pub fn close(&self) {
        {
            let mut g = self.inner.lock().unwrap();
            g.closed = true;
            g.cards.clear();
            g.reply_advisories.clear();
            g.health_alert = None;
            g.link_alert = None;
            g.overflow = 0;
        }
        self.changed();
    }

    pub fn set_pinned(&self, id: u64, pinned: bool) {
        {
            let mut g = self.inner.lock().unwrap();
            let Some(card) = g.cards.iter().find(|c| c.id == id && !c.demo) else { return; };
            let Some(key) = pin_key(&card.message) else { return; };
            if pinned { g.pinned_conversations.insert(key.clone()); }
            else { g.pinned_conversations.remove(&key); }
            for card in &mut g.cards {
                if !card.demo && pin_key(&card.message).as_ref() == Some(&key) { card.pinned = pinned; }
            }
            if !pinned { g.cap_regular(); }
        }
        self.changed();
    }

    pub fn pinned_conversations(&self) -> Vec<String> {
        self.inner.lock().unwrap().pinned_conversations.iter().cloned().collect()
    }

    pub fn set_pinned_conversations(&self, keys: Vec<String>) {
        {
            let mut g = self.inner.lock().unwrap();
            g.pinned_conversations = keys.into_iter().filter(|key| valid_pin_key(key)).collect();
            let keys = g.pinned_conversations.clone();
            for card in &mut g.cards {
                card.pinned = !card.demo && pin_key(&card.message).is_some_and(|key| keys.contains(&key));
            }
        }
        self.changed();
    }

    pub fn set_filter(&self, filter: ToastFilter) {
        {
            let mut g = self.inner.lock().unwrap();
            g.filter = filter;
            g.retain_filtered_history();
            // Snapshot applies the quota without deleting restored history.
        }
        self.changed();
    }

    pub fn filter(&self) -> ToastFilter {
        self.inner.lock().unwrap().filter.clone()
    }

    /// Number of retained messages hidden by the filter (not quota overflow).
    pub fn filtered_count(&self) -> usize {
        let g = self.inner.lock().unwrap();
        g.cards.iter().filter(|card| !card.silent).map(|card| card.messages.iter()
            .filter(|message| !g.filter.matches(message)).count()).sum()
    }

    /// Matching message rows, pins first, with at most MAX_CARDS regular cards.
    /// The newest eligible regular cards occupy the stack; older retained cards
    /// reappear when a slot opens. Arrival count and latest reply provenance stay
    /// unprojected so filter changes do not masquerade as new arrivals.
    /// Mọi tin RAM đã nhận của một hội thoại (kể cả tin đang bị bộ lọc ẩn),
    /// dùng để seed cửa sổ chat khi mở.
    pub fn conversation_messages(&self, account: &str, conversation: &str) -> Vec<Message> {
        let g = self.inner.lock().unwrap();
        let mut out = Vec::new();
        for card in &g.cards {
            for m in card.messages.iter() {
                if m.account == account && m.conversation_id == conversation {
                    out.push(m.clone());
                }
            }
        }
        out
    }

    pub fn snapshot(&self) -> Vec<Card> {
        let g = self.inner.lock().unwrap();
        let regular_count = g.cards.iter()
            .filter(|c| !c.pinned && g.filter.matches_card(c)).count();
        let mut skip = regular_count.saturating_sub(MAX_CARDS);
        let mut cards: Vec<_> = g.cards.iter().filter(|c| g.filter.matches_card(c))
            .filter(|card| {
                if !card.pinned && skip > 0 { skip -= 1; false } else { true }
            }).cloned().map(|mut card| {
                if card.messages.iter().any(|message| !g.filter.matches(message)) {
                    card.messages = Arc::new(card.messages.iter()
                        .filter(|message| g.filter.matches(message)).cloned().collect());
                }
                card
            }).collect();
        cards.sort_by_key(|c| !c.pinned);
        cards
    }

    /// Cards dropped by the ordinary cap since Clear, plus matching retained
    /// cards currently waiting outside the regular stack. Pins never count.
    pub fn overflow(&self) -> usize {
        let g = self.inner.lock().unwrap();
        g.overflow + g.cards.iter()
            .filter(|card| !card.pinned && g.filter.matches_card(card)).count()
            .saturating_sub(MAX_CARDS)
    }
}

static NANOS_SALT: AtomicU64 = AtomicU64::new(0);

fn now_nanos() -> u128 {
    let base = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    base + NANOS_SALT.fetch_add(1, Ordering::SeqCst) as u128
}

#[cfg(test)]
mod tests;


