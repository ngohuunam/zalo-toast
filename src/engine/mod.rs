//! The zbus/1 notification client engine, ported from the Go build's
//! Core package (session.go / state.go / events.go). All semantics —
//! URL trust rules, the preflight contract, cursor discipline, dedupe,
//! reconnect backoff, send idempotency — mirror the Go implementation;
//! see the per-function notes.

mod http;
mod sse;
mod state;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::Value;
use sha2::{Digest, Sha256};

pub use sse::{guard_legacy_call_text, media_label};
pub(crate) use sse::valid_cursor;
pub use state::DurableState;

use http::{Client, Exchange};
use sse::RecvErr;

/// Public, anonymous GitHub GETs for the self-updater. This stays on the
/// engine's handwritten HTTP client rather than adding another HTTP stack.
pub(crate) fn github_get(path: &str, limit: usize) -> Result<(u16, Vec<u8>), Error> {
    static TLS_INIT: std::sync::Once = std::sync::Once::new();
    TLS_INIT.call_once(|| {
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
    let client = Client::github();
    let deadline = Instant::now() + Duration::from_secs(120);
    github_get_with_budgets(
        path,
        limit,
        Duration::from_secs(30),
        deadline,
        |base, target, headers| {
            client.execute_until(base, "GET", target, headers, &[], Some(deadline))
        },
    )
}

#[cfg(test)]
fn github_get_with(
    path: &str,
    limit: usize,
    execute: impl FnMut(&http::Base, &str, &[(&str, String)]) -> Result<Exchange, Error>,
) -> Result<(u16, Vec<u8>), Error> {
    github_get_with_budgets(
        path,
        limit,
        Duration::from_secs(30),
        Instant::now() + Duration::from_secs(120),
        execute,
    )
}

// One shared retry token across all redirects; both checks and assets are GETs.
fn github_get_with_budgets(
    path: &str,
    limit: usize,
    body_budget: Duration,
    deadline: Instant,
    mut execute: impl FnMut(&http::Base, &str, &[(&str, String)]) -> Result<Exchange, Error>,
) -> Result<(u16, Vec<u8>), Error> {
    let mut target = path.to_string();
    let mut retried = false;
    let headers = vec![
        ("Accept", "application/vnd.github+json".to_string()),
        ("User-Agent", "ZaloToast-updater".to_string()),
        ("Connection", "close".to_string()),
    ];
    for _ in 0..4 {
        let (base, request_target) = github_target(&target)?;
        let (status, location, body) = loop {
            if Instant::now() >= deadline {
                return Err(http::transport_error(
                    true,
                    "operation",
                    std::io::ErrorKind::TimedOut,
                ));
            }
            let mut exchange = execute(&base, &request_target, &headers)?;
            let status = exchange.head.status;
            let location = exchange.head.header("location").map(str::to_string);
            if !(200..300).contains(&status) {
                break (status, location, Vec::new());
            }
            let result = http::read_full(
                &mut exchange.body,
                (Instant::now() + body_budget).min(deadline),
                limit.saturating_add(1),
            );
            match result {
                Ok(body) => break (status, location, body),
                Err(error)
                    if !retried
                        && error.code == "UPDATE_TRANSPORT"
                        && error.transient
                        && exchange.body.retryable_read_failure()
                        && Instant::now() < deadline =>
                {
                    retried = true;
                    // Drop the partial response/socket before opening a new connection.
                    drop(exchange);
                }
                Err(error) => return Err(error),
            }
        };
        // Drop redirect/error bodies without reading: their framing, size, or
        // stalled body must not hide the status or prevent an asset redirect.
        if matches!(status, 301 | 302 | 303 | 307 | 308) {
            let Some(location) = location else {
                return Err(failure(
                    "UPDATE_REDIRECT",
                    "GitHub redirect has no Location.",
                ));
            };
            target = if location.starts_with('/') && !location.starts_with("//") {
                format!("https://{}{}", base.authority, location)
            } else {
                location
            };
            continue;
        }
        if !(200..300).contains(&status) {
            return Ok((status, Vec::new()));
        }

        if body.len() > limit {
            return Err(failure(
                "UPDATE_SIZE",
                "GitHub response exceeds the supported size.",
            ));
        }
        return Ok((status, body));
    }
    Err(failure(
        "UPDATE_REDIRECT",
        "GitHub returned too many redirects.",
    ))
}

fn github_target(target: &str) -> Result<(http::Base, String), Error> {
    if target.starts_with("//")
        || target
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || c == '#')
    {
        return Err(failure("UPDATE_URL", "GitHub request target is invalid."));
    }
    let (authority, request_target) = if let Some(rest) = target.strip_prefix("https://") {
        let Some((authority, path)) = rest.split_once('/') else {
            return Err(failure("UPDATE_URL", "GitHub URL has no request path."));
        };
        (authority, format!("/{path}"))
    } else if target.starts_with('/') {
        ("api.github.com", target.to_string())
    } else {
        return Err(failure("UPDATE_URL", "GitHub request target is invalid."));
    };
    let authority = authority.to_ascii_lowercase();
    let allowed = matches!(
        authority.as_str(),
        "api.github.com"
            | "github.com"
            | "objects.githubusercontent.com"
            | "release-assets.githubusercontent.com"
            | "github-releases.githubusercontent.com"
    );
    if !allowed {
        return Err(failure(
            "UPDATE_URL",
            "GitHub redirect host is not allowed.",
        ));
    }
    Ok((
        http::Base {
            tls: true,
            authority: authority.clone(),
            host: authority,
            port: 443,
            path_prefix: "/".to_string(),
        },
        request_target,
    ))
}
/// Emitted only after the SSE response status and content type are validated.
pub const STATUS_CONNECTED: &str = "Đã kết nối tới luồng tin của node.";

/// Emitted when an established stream drops and the reconnect
/// loop takes over. The app raises its link alert on this one.
pub const STATUS_RECONNECTING: &str = "Kết nối bị gián đoạn — app đang kết nối lại…";

/// Emitted while the engine is opening the event stream.
pub const STATUS_CONNECTING: &str = "Đang kết nối tới luồng tin của node…";

/// Emitted on the dead-man watchdog: no data for a keepalive
/// multiple, so the stream is torn down and reconnected.
pub const STATUS_STREAM_SILENT: &str = "Luồng sự kiện đã im lặng — app đang kết nối lại.";

/// Cadence of the manifest re-check while connected with a non-blocking
/// warning (SPEC §5: matches the node's own 60s manifest refresh). Runs
/// through the same preflight path; never opens a new SSE stream.
pub const WARNING_POLL_INTERVAL: Duration = Duration::from_secs(60);
/// Consecutive transient manifest-poll failures before the node is treated
/// as lost (then the existing reconnect/LinkDown path takes over).
pub const POLL_FAILURE_LIMIT: u32 = 3;
/// Real-block retry backoff in seconds (SPEC §5): 5 → 15 → 30 → 60 ceiling.
pub const BLOCKED_BACKOFF_SECS: [u64; 4] = [5, 15, 30, 60];
/// Auth refusals (HTTP 401/403) retry at this fixed, slower cadence: the
/// user has to correct the token in .env first.
pub const AUTH_BACKOFF_SECS: u64 = 60;

/// Pure: base delay before retry number `attempt` (0-based) of a blocked
/// node — 5s, 15s, 30s, then 60s ceiling; auth refusals always 60s.
pub fn blocked_backoff(attempt: u32, auth: bool) -> Duration {
    if auth {
        return Duration::from_secs(AUTH_BACKOFF_SECS);
    }
    let idx = (attempt as usize).min(BLOCKED_BACKOFF_SECS.len() - 1);
    Duration::from_secs(BLOCKED_BACKOFF_SECS[idx])
}

/// Auth refusals get the slower fixed retry (the user must fix .env).
fn is_auth_error(e: &Error) -> bool {
    matches!(e.status, 401 | 403) || matches!(e.code.as_str(), "UNAUTHORIZED" | "FORBIDDEN")
}

/// The single log line written when a manifest poll clears the warning
/// (self-heal = green again, SSE untouched).
pub fn warning_cleared_log(verdict: &str) -> String {
    format!(
        "unfit-b: manifest poll thấy verdict={verdict}, hết cảnh báo — trạng thái tự xanh, giữ nguyên SSE."
    )
}

/// Options are kept in memory; the token is never placed in a URL or
/// the state file.
#[derive(Clone, Debug, Default)]
pub struct Options {
    pub node_url: String,
    pub token: String,
    pub account: String,
    pub thread: String,
    pub trust_private_http: bool,
    /// Stable, non-secret identity for this installed machine/account.
    pub client_id: String,
}

/// Node-supplied delivery advisory; Manager may retain false per conversation.
#[derive(Clone, Debug, PartialEq)]
pub struct Interaction {
    pub can_reply: Option<bool>,
    pub reason: String,
    pub basis: String,
}

/// A connection-health transition published by the node itself
/// (zrust CONNECTION-HEALTH): the listener that owns the Zalo
/// connection reports its own state — `down` after a flap-guarded
/// reconnect loop, `up` when the session is re-established, and
/// `needs_login` when the stored session is dead for good. This
/// is NOT a chat message; the app surfaces it as account status.
#[derive(Clone, Debug, PartialEq)]
pub struct HealthUpdate {
    pub account: String,
    /// "down", "up" or "needs_login".
    pub state: String,
    /// Epoch milliseconds when the current state began.
    pub since: i64,
    /// Reconnect attempt count at publication (down only).
    pub attempt: u32,
    /// Last listener error at publication (down only).
    pub last_error: String,
    /// Total outage length (up only, when the down was published).
    pub downtime_ms: Option<i64>,
}

/// A QR-login progress step published by the node itself
/// (zrust `login_progress`, QR-LOGIN-SPEED §2A): the login
/// session running inside serve reports `qr` (with the QR
/// image inline), `scanned`, `confirmed`, `expired`,
/// `success` and `error`. The app shows these in its login
/// panel; this is NOT a chat message.
#[derive(Clone, Debug, PartialEq)]
pub struct LoginUpdate {
    pub account: String,
    /// "qr", "scanned", "confirmed", "expired", "success" or "error".
    pub phase: String,
    /// Base64 PNG of the current QR (phase `qr` only).
    pub qr_png_b64: Option<String>,
    /// Epoch milliseconds when the current QR expires.
    pub expires_at_ms: Option<i64>,
    /// QR generation attempt within the login session.
    pub attempt: u32,
    /// Failure detail (phase `error` only).
    pub error: Option<String>,
}

/// Public CDN image descriptor; URLs are fetched anonymously, never with node credentials.
#[derive(Clone, Debug, PartialEq)]
pub struct Media {
    pub href: String,
    pub thumb: String,
    /// Zero means wire dimensions are unknown; UI reserves its default aspect slot.
    pub width: u32,
    pub height: u32,
}

impl Media {
    pub fn thumbnail_url(&self) -> &str {
        if self.thumb.is_empty() {
            &self.href
        } else {
            &self.thumb
        }
    }
}

/// A downloadable attachment (any file/video/voice with an href).
/// Kept separate from `Media`: an attachment never activates the image row,
/// auto image preference or viewer. size/mime are NOT_WIRED (absent from the
/// observed node payload) and are therefore not invented here.
#[derive(Clone, Debug, PartialEq)]
pub struct Attachment {
    pub href: String,
    pub title: String,
}

/// A received incoming chat message. Preserve the value when replying.
/// The provenance fields are private to this module: the UI layer
/// cannot forge a reply destination, exactly as in the Go build.
#[derive(Clone, Debug, PartialEq)]
pub struct Message {
    pub account: String,
    pub conversation_id: String,
    pub conversation_name: String,
    pub sender: String,
    pub text: String,
    pub media: Option<Media>,
    /// File/video/voice attachment with an href; see [`Attachment`].
    pub attachment: Option<Attachment>,
    /// Validated UTF-8 byte ranges in `text`; wire offsets are UTF-16 units.
    pub mentions: Vec<std::ops::Range<usize>>,
    pub message_id: String,
    /// Original identifiers; never derive the client ID from the timestamp.
    pub msg_id: String,
    pub cli_msg_id: String,
    pub owner_uid: String,
    pub quote_msg_type: Option<i64>,
    pub quote_ts: String,
    pub quote_content: String,
    pub quote_ttl: i64,
    pub is_group: bool,
    pub timestamp: i64,
    pub interaction: Option<Interaction>,
    /// An advisory-bearing replay updates existing UI metadata only.
    pub(crate) advisory_update_only: bool,
    route: String,
    route_account: String,
    route_conversation: String,
    namespace: String,
}

/// Same isolation boundary as card aggregation; includes node/session routing.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ConversationKey {
    account: String,
    conversation: String,
    group: bool,
    namespace: String,
    route: String,
    route_account: String,
    route_conversation: String,
}

impl Message {
    pub(crate) fn conversation_key(&self) -> Option<ConversationKey> {
        if self.account.is_empty() || self.conversation_id.is_empty() {
            return None;
        }
        Some(ConversationKey {
            account: self.account.clone(),
            conversation: self.conversation_id.clone(),
            group: self.is_group,
            namespace: self.namespace.clone(),
            route: self.route.clone(),
            route_account: self.route_account.clone(),
            route_conversation: self.route_conversation.clone(),
        })
    }

    /// Unknown or malformed advisory data is fail-open for reply presentation.
    pub fn can_reply(&self) -> bool {
        self.interaction.as_ref().and_then(|i| i.can_reply) != Some(false)
    }

    /// Build a text quote only when the original IDs, author and type are known.
    /// Quote IDs are opaque strings, unlike the stricter numeric reaction IDs.
    pub fn quote(&self) -> Result<Value, Error> {
        if self.msg_id.trim().is_empty() || self.cli_msg_id.trim().is_empty() {
            return Err(failure(
                "QUOTE",
                "The original message is missing its message IDs.",
            ));
        }
        if self.owner_uid.trim().is_empty()
            || self.owner_uid == "0"
            || (self.is_group && self.owner_uid == self.conversation_id)
            || self.quote_msg_type != Some(1)
            || self.quote_ts.is_empty()
            || !self.quote_ts.bytes().all(|b| b.is_ascii_digit())
        {
            return Err(failure(
                "QUOTE",
                "The original author or text message type is not trustworthy.",
            ));
        }
        Ok(serde_json::json!({
            "msg_id": self.msg_id, "cli_msg_id": self.cli_msg_id,
            "owner_uid": self.owner_uid, "msg_type": self.quote_msg_type.unwrap(),
            "ts": self.quote_ts, "content": self.quote_content, "ttl": self.quote_ttl
        }))
    }
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn incoming(
        account: String,
        conversation_id: String,
        conversation_name: String,
        is_group: bool,
        sender: String,
        text: String,
        message_id: String,
        timestamp: i64,
        route: String,
        route_account: String,
        route_conversation: String,
        namespace: String,
    ) -> Message {
        Message {
            account,
            conversation_id,
            conversation_name,
            sender,
            text,
            media: None,
            attachment: None,
            msg_id: message_id.clone(),
            cli_msg_id: String::new(),
            owner_uid: String::new(),
            quote_msg_type: None,
            quote_ts: String::new(),
            quote_content: String::new(),
            quote_ttl: 0,
            mentions: Vec::new(),
            message_id,
            is_group,
            timestamp,
            interaction: None,
            route: route.to_string(),
            advisory_update_only: false,
            route_account,
            route_conversation,
            namespace,
        }
    }

    /// Conversation identity includes the receiving session, never the sender's label.
    pub(crate) fn same_conversation(&self, other: &Self) -> bool {
        !self.account.is_empty()
            && !self.conversation_id.is_empty()
            && self.account == other.account
            && self.conversation_id == other.conversation_id
            && self.is_group == other.is_group
            && self.namespace == other.namespace
            && self.route == other.route
            && self.route_account == other.route_account
            && self.route_conversation == other.route_conversation
    }

    /// A message with no reply provenance (display and tests only).
    /// `Session::send_reply` rejects it with an ADDRESS error, like a
    /// hand-reconstructed Go Message value.
    #[allow(clippy::too_many_arguments)]
    pub fn display_only(
        account: &str,
        conversation_id: &str,
        conversation_name: &str,
        sender: &str,
        text: &str,
        message_id: &str,
        is_group: bool,
        timestamp: i64,
    ) -> Message {
        Message {
            account: account.to_string(),
            conversation_id: conversation_id.to_string(),
            conversation_name: conversation_name.to_string(),
            sender: sender.to_string(),
            text: text.to_string(),
            media: None,
            attachment: None,
            mentions: Vec::new(),
            message_id: message_id.to_string(),
            msg_id: message_id.to_string(),
            cli_msg_id: String::new(),
            owner_uid: String::new(),
            quote_msg_type: None,
            quote_ts: String::new(),
            quote_content: String::new(),
            quote_ttl: 0,
            is_group,
            timestamp,
            interaction: None,
            route: String::new(),
            advisory_update_only: false,
            route_account: String::new(),
            route_conversation: String::new(),
            namespace: String::new(),
        }
    }
}

/// An error safe to show in a UI. `status` is an HTTP status when
/// available; `code` is a local allowlisted classification, never an
/// untrusted server string; `transient` means a retry with the SAME
/// idempotency key may succeed.
#[derive(Clone, Debug)]
pub struct Error {
    pub status: u16,
    pub code: String,
    pub transient: bool,
    message: String,
}

impl Error {
    pub fn message(&self) -> &str {
        &self.message
    }
    pub fn is_cancelled(&self) -> bool {
        self.code == "CANCELLED"
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Error {}

pub fn failure(code: &str, message: &str) -> Error {
    Error {
        status: 0,
        code: code.to_string(),
        transient: false,
        message: message.to_string(),
    }
}

pub fn network_error() -> Error {
    Error {
        status: 0,
        code: "NETWORK".to_string(),
        transient: true,
        message: "Cannot reach the node. Check the connection and try again.".to_string(),
    }
}

pub fn cancelled_error() -> Error {
    failure("CANCELLED", "The operation was cancelled.")
}

pub const MAX_JSON: usize = 2 << 20;
pub const MAX_FRAME: usize = 2 << 20;
pub const MAX_CURSOR: usize = 64 << 10;
pub const MAX_SEND_ATTEMPTS: usize = 4;

type WaitFn = Box<dyn Fn(&AtomicBool, Duration) -> Result<(), ()> + Send + Sync>;
type NowFn = Box<dyn Fn() -> Instant + Send + Sync>;
type JitterFn = Box<dyn Fn(Duration) -> Duration + Send + Sync>;
type LogFn = Box<dyn Fn(&str) + Send + Sync>;

pub struct Session {
    opts: Options,
    base: http::Base,
    client: Arc<Client>,
    run_client: Mutex<Option<Arc<Client>>>,
    run_cancelled: AtomicBool,
    namespace: String,
    state_path: PathBuf,
    state: Mutex<DurableState>,
    /// Cached successful preflight outcome (verdict + classified
    /// fitness issues + derived Vietnamese warning text).
    verdict: Mutex<Option<PreflightOutcome>>,
    /// Latest fresh manifest check for the UI banner/detail panel.
    node_snapshot: Mutex<Option<NodeCheckSnapshot>>,
    preflight_lock: Mutex<()>,
    running: AtomicBool,
    interaction_granted: AtomicBool,
    /// Self-check (client-side, owner 2026-12-10): the last health
    /// state this stream delivered, the probe's resync order, and
    /// the probe cadence. The client must not only wait for bus
    /// signals — it cross-checks them against the node's status.
    last_health: Mutex<Option<HealthUpdate>>,
    force_resync: AtomicBool,
    probe_interval: Duration,
    probe_resyncs: Mutex<u32>,
    probe_failures: Mutex<u32>,
    /// Non-blocking warning currently shown (SPEC §5): refreshed in place by
    /// the manifest poll; `None` = node fit/info-only (self-healed).
    warning_state: Mutex<Option<String>>,
    /// Consecutive transient manifest-poll failures while connected.
    poll_failures: Mutex<u32>,
    /// Cadence of the warning manifest poll (60s; overridable in tests).
    warning_poll_interval: Duration,
    /// `.env` beside the executable; re-read on auth-blocked retries.
    env_path: Option<PathBuf>,
    /// One-line log sink (stderr by default; tests capture it).
    log_fn: Mutex<LogFn>,
    closed: AtomicBool,
    wait_fn: Mutex<WaitFn>,
    now_fn: Mutex<NowFn>,
    jitter_fn: Mutex<JitterFn>,
}


/// Helper/contract failures that block the stream.
fn fitness_label(check: &str) -> String {
    let label = fitness_name_vi(check);
    if label == check {
        check.to_string()
    } else {
        format!("{label} ({check})")
    }
}

/// Plain Vietnamese name for a known fitness check; unknown checks
/// keep their raw code so nothing is swallowed or invented.
fn fitness_name_vi(check: &str) -> String {
    let label = match check {
        "guard_log_active" => Some("Nhật ký bảo vệ đang hoạt động"),
        "account_live" => Some("Tài khoản trực tiếp"),
        "envelope_supported" => Some("Envelope được hỗ trợ"),
        "log_size" => Some("Kích thước nhật ký"),
        "satellite_in_sync" => Some("Đồng bộ vệ tinh"),
        "cursor_valid" => Some("Con trỏ hợp lệ"),
        "promote_backlog" => Some("Thúc đẩy tồn đọng"),
        "auth_mode" => Some("Chế độ xác thực"),
        "legacy_break_glass" => Some("Cơ chế khẩn cấp kế thừa"),
        _ => None,
    };
    match label {
        Some(l) => l.to_string(),
        None => check.to_string(),
    }
}

/// Classification of one fitness check for the current client
/// decision: Blocking stops the stream, Warning keeps receiving but
/// surfaces a banner/tray warning, Info is detail-only (no banner).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IssueSeverity {
    Blocking,
    Warning,
    Info,
}

/// One classified manifest `fitness[]` issue, keeping the node's
/// original fields verbatim plus a Vietnamese name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FitnessIssue {
    pub severity: IssueSeverity,
    pub check: String,
    pub name_vi: String,
    pub status: String,
    pub detail: String,
    pub satellite: Option<String>,
    pub account: Option<String>,
}

/// Structured preflight result: manifest verdict plus every
/// classified non-ok fitness entry and the derived warning text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreflightOutcome {
    pub verdict: String,
    pub issues: Vec<FitnessIssue>,
    pub warning: Option<String>,
    /// Optional version from the already-requested GET /v1/bus/status manifest.
    pub node_version: Option<String>,
}

/// Last successful manifest check plus the wall-clock instant it ran.
/// The app uses this snapshot for the warning banner / detail panel and
/// the "kiểm lúc" timestamp (unfit-c); it is refreshed by startup
/// preflight, the 60s warning poll and the immediate "Kiểm lại ngay" poll.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeCheckSnapshot {
    pub outcome: PreflightOutcome,
    pub checked_at_ms: i64,
}

fn manifest_node_version(data: &serde_json::Value) -> Option<String> {
    data.get("node")
        .and_then(|node| node.get("version"))
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned)
}

fn wall_now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

impl PreflightOutcome {
    pub fn blocking(&self) -> Vec<&FitnessIssue> {
        self.issues
            .iter()
            .filter(|i| i.severity == IssueSeverity::Blocking)
            .collect()
    }

    pub fn warnings(&self) -> Vec<&FitnessIssue> {
        self.issues
            .iter()
            .filter(|i| i.severity == IssueSeverity::Warning)
            .collect()
    }

    pub fn info(&self) -> Vec<&FitnessIssue> {
        self.issues
            .iter()
            .filter(|i| i.severity == IssueSeverity::Info)
            .collect()
    }
}

/// Classify a single fitness check. Blocking: envelope_supported
/// fail, and unknown checks whose name mentions envelope/auth/
/// contract (never guess past a contract boundary). Warning: storage/
/// sync checks (warn AND fail), envelope_supported warn, and all
/// other unknown checks (fail-open, recorded). Info: detail-only
/// checks handled elsewhere (health/QR) or node security posture.
pub fn classify_check(check: &str, status: &str) -> IssueSeverity {
    match check {
        "account_live" | "auth_mode" | "legacy_break_glass" => IssueSeverity::Info,
        "envelope_supported" => {
            if status == "fail" {
                IssueSeverity::Blocking
            } else {
                IssueSeverity::Warning
            }
        }
        "satellite_in_sync"
        | "promote_backlog"
        | "log_size"
        | "guard_log_active"
        | "cursor_valid" => IssueSeverity::Warning,
        other => {
            let lower = other.to_lowercase();
            if lower.contains("envelope") || lower.contains("auth") || lower.contains("contract") {
                IssueSeverity::Blocking
            } else {
                IssueSeverity::Warning
            }
        }
    }
}

/// Build one FitnessIssue from a manifest fitness[] entry, or None
/// for ok/unknown-status entries.
pub fn classify_fitness_entry(item: &serde_json::Value) -> Option<FitnessIssue> {
    let status = item.get("status").and_then(|v| v.as_str()).unwrap_or("");
    if status != "warn" && status != "fail" {
        return None;
    }
    let check = item.get("check").and_then(|v| v.as_str()).unwrap_or("");
    let detail = item
        .get("detail")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let satellite = item
        .get("satellite")
        .and_then(|v| v.as_str())
        .filter(|v| !v.is_empty())
        .map(str::to_string);
    let account = item
        .get("account")
        .and_then(|v| v.as_str())
        .filter(|v| !v.is_empty())
        .map(str::to_string);
    Some(FitnessIssue {
        severity: classify_check(check, status),
        check: check.to_string(),
        name_vi: fitness_name_vi(check),
        status: status.to_string(),
        detail,
        satellite,
        account,
    })
}

/// Classify every non-ok fitness[] entry of a manifest.
pub fn classify_fitness(data: &serde_json::Value) -> Vec<FitnessIssue> {
    data.get("fitness")
        .and_then(|v| v.as_array())
        .map(|items| items.iter().filter_map(classify_fitness_entry).collect())
        .unwrap_or_default()
}

/// Render one classified issue with the node's original fields
/// verbatim (label + optional satellite/account + original detail).
fn issue_item_text(issue: &FitnessIssue) -> String {
    let mut out = fitness_label(&issue.check);
    if let Some(sat) = &issue.satellite {
        out.push_str(&format!(", vệ tinh {sat}"));
    }
    if let Some(acc) = &issue.account {
        out.push_str(&format!(", tài khoản {acc}"));
    }
    let detail = issue.detail.trim();
    if !detail.is_empty() {
        out.push_str(&format!(": {detail}"));
    }
    out
}

/// Merged warning line: the heaviest warning (cursor_valid outranks
/// ordinary warnings) + "(và N mục nữa)" with the real count. The
/// full list stays in `issues` with every original detail intact.
pub fn warning_summary(issues: &[FitnessIssue]) -> Option<String> {
    let warns: Vec<&FitnessIssue> = issues
        .iter()
        .filter(|i| i.severity == IssueSeverity::Warning)
        .collect();
    if warns.is_empty() {
        return None;
    }
    let rank = |check: &str| if check == "cursor_valid" { 0u8 } else { 1u8 };
    let mut heaviest = warns[0];
    for issue in &warns[1..] {
        if rank(&issue.check) < rank(&heaviest.check) {
            heaviest = issue;
        }
    }
    let mut out = format!(
        "Node báo tình trạng luồng tin đang suy giảm — {}",
        issue_item_text(heaviest)
    );
    if warns.len() > 1 {
        out.push_str(&format!(" (và {} mục nữa).", warns.len() - 1));
    } else {
        out.push('.');
    }
    Some(out)
}

/// Hard-block error text naming the Blocking section items.
fn blocking_message(blocking: &[&FitnessIssue]) -> String {
    if blocking.is_empty() {
        return "Node báo bus chưa đạt (unfit) nhưng không kèm chi tiết mục chặn. Cần chủ node kiểm tra rồi kết nối lại.".to_string();
    }
    let fails: Vec<String> = blocking.iter().map(|i| issue_item_text(i)).collect();
    let mut listed = fails[..fails.len().min(3)].join("; ");
    if fails.len() > 3 {
        listed.push_str(&format!("; và {} mục chặn nữa", fails.len() - 3));
    }
    format!(
        "Node báo bus chưa đạt (unfit) — mục Blocking: {listed}. Cần chủ node xử lý các mục chặn trên rồi kết nối lại."
    )
}

/// One manifest fitness[] entry rendered for the status line:
/// "<Nhãn VN> (<check>), vệ tinh <s>, tài khoản <a>: <detail>".
fn fitness_item_text(item: &serde_json::Value) -> String {
    let check = item.get("check").and_then(|v| v.as_str()).unwrap_or("");
    let mut out = fitness_label(check);
    if let Some(sat) = item.get("satellite").and_then(|v| v.as_str()).filter(|v| !v.is_empty()) {
        out.push_str(&format!(", vệ tinh {sat}"));
    }
    if let Some(acc) = item.get("account").and_then(|v| v.as_str()).filter(|v| !v.is_empty()) {
        out.push_str(&format!(", tài khoản {acc}"));
    }
    if let Some(detail) = item.get("detail").and_then(|v| v.as_str()).map(str::trim).filter(|v| !v.is_empty()) {
        out.push_str(&format!(": {detail}"));
    }
    out
}

fn fitness_entries(data: &serde_json::Value, wanted: &str) -> Vec<String> {
    data.get("fitness").and_then(|v| v.as_array()).map(|items| {
        items.iter().filter(|i| i.get("status").and_then(|v| v.as_str()) == Some(wanted)).map(fitness_item_text).collect()
    }).unwrap_or_default()
}

/// Group key of one warn entry, from its OWN fields only: an
/// explicit structured group/category/kind/bucket field first, then
/// a lone `failed`/`buffered` token in its `detail`, then in its
/// `check`. A text mentioning both groups (or neither) yields None
/// so the caller keeps the original detail verbatim instead of
/// guessing (or borrowing another entry's sample).
fn fitness_group(item: &serde_json::Value) -> Option<String> {
    for key in ["group", "category", "kind", "bucket"] {
        if let Some(g) = item
            .get(key)
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|v| !v.is_empty())
        {
            return Some(g.to_lowercase());
        }
    }
    fn lone_group(text: &str) -> Option<Option<String>> {
        let lower = text.to_lowercase();
        let has = |word: &str| {
            lower
                .split(|c: char| !c.is_alphanumeric())
                .any(|t| t == word)
        };
        match (has("failed"), has("buffered")) {
            (true, false) => Some(Some("failed".to_string())),
            (false, true) => Some(Some("buffered".to_string())),
            (true, true) => Some(None),
            (false, false) => None,
        }
    }
    if let Some(detail) = item.get("detail").and_then(|v| v.as_str()) {
        if let Some(group) = lone_group(detail) {
            return group;
        }
    }
    let check = item.get("check").and_then(|v| v.as_str()).unwrap_or("");
    lone_group(check)?
}

/// Vietnamese degraded warning. Warn entries that all carry a group
/// (see `fitness_group`) are listed BY GROUP — failed first, then
/// buffered, then any other group in first-seen order — each with
/// its own count and its own first detail-bearing sample; a group
/// with no sample of its own shows only its count ("chưa có mẫu
/// riêng"), never a borrowed or invented sample. When any warn
/// entry cannot be grouped, keep the original wording verbatim
/// (first warn entry + count of the rest). None when no warn
/// entries; always ends with '.' so it can join the connection
/// status without being overwritten away.
fn degraded_warning(data: &serde_json::Value) -> Option<String> {
    let items: Vec<&serde_json::Value> = data
        .get("fitness")
        .and_then(|v| v.as_array())
        .map(|items| {
            items
                .iter()
                .filter(|i| i.get("status").and_then(|v| v.as_str()) == Some("warn"))
                .collect()
        })
        .unwrap_or_default();
    if items.is_empty() {
        return None;
    }
    // (group, count, own sample) in first-seen order.
    let mut groups: Vec<(String, usize, Option<String>)> = Vec::new();
    for item in &items {
        let Some(group) = fitness_group(item) else {
            let warns = fitness_entries(data, "warn");
            let first = warns.first()?;
            let mut out = format!("Node báo tình trạng luồng tin đang suy giảm — {first}");
            if warns.len() > 1 {
                out.push_str(&format!(" (và {} cảnh báo nữa).", warns.len() - 1));
            } else {
                out.push('.');
            }
            return Some(out);
        };
        let has_detail = item
            .get("detail")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .is_some_and(|v| !v.is_empty());
        match groups.iter_mut().find(|(g, _, _)| *g == group) {
            Some((_, count, sample)) => {
                *count += 1;
                if sample.is_none() && has_detail {
                    *sample = Some(fitness_item_text(item));
                }
            }
            None => groups.push((
                group,
                1,
                has_detail.then(|| fitness_item_text(item)),
            )),
        }
    }
    let rank = |g: &str| match g {
        "failed" => 0,
        "buffered" => 1,
        _ => 2,
    };
    groups.sort_by_key(|(g, _, _)| rank(g));
    let parts: Vec<String> = groups
        .iter()
        .map(|(g, count, sample)| match sample {
            Some(s) => format!("{g}: {s} ({count} mục)"),
            None => format!("{g} ({count} mục, chưa có mẫu riêng)"),
        })
        .collect();
    Some(format!(
        "Node báo tình trạng luồng tin đang suy giảm — {}.",
        parts.join("; ")
    ))
}

fn default_wait(closed: &AtomicBool, d: Duration) -> Result<(), ()> {
    let start = Instant::now();
    loop {
        if closed.load(Ordering::SeqCst) {
            return Err(());
        }
        let elapsed = start.elapsed();
        if elapsed >= d {
            return Ok(());
        }
        std::thread::sleep((d - elapsed).min(Duration::from_millis(10)));
    }
}

fn default_jitter(d: Duration) -> Duration {
    // math/rand equivalent: add up to d/4 of jitter.
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|t| t.as_nanos() as u64)
        .unwrap_or(0)
        ^ (std::process::id() as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    let mut x = seed | 1;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    let bound = (d.as_nanos() as u64) / 4 + 1;
    d + Duration::from_nanos(x % bound)
}

impl Session {
    /// Validate the node configuration and load opaque replay state.
    /// Performs no network I/O.
    pub fn new(opts: Options, state_dir: &Path) -> Result<Session, Error> {
        static TLS_INIT: std::sync::Once = std::sync::Once::new();
        TLS_INIT.call_once(|| {
            // ring is deliberate: it cross-builds with the MinGW
            // toolchain (aws-lc-rs needs cmake/nasm). The deprecation
            // note concerns post-quantum groups, not correctness here.
            #[allow(deprecated)]
            let _ = rustls::crypto::ring::default_provider().install_default();
        });
        let parsed = validate_url(&opts.node_url, opts.trust_private_http)?;
        if !valid_token(&opts.token) {
            return Err(failure(
                "CONFIG",
                "Enter a valid Bearer token without whitespace.",
            ));
        }
        if state_dir.as_os_str().is_empty() {
            return Err(failure("STATE", "Choose a writable state directory."));
        }
        let namespace = hash_fields(&[
            parsed.normalized.as_str(),
            opts.token.as_str(),
            opts.account.as_str(),
            opts.thread.as_str(),
            "types=message,health,login_progress",
        ]);
        let state_path = state::state_path(state_dir, &namespace);
        let st = state::load_state(&state_path, &opts.token)?;
        if !opts.client_id.is_empty()
            && (opts.client_id.len() > 128
                || !opts.client_id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
        {
            return Err(failure("CONFIG", "The SSE client identity is invalid."));
        }
        Ok(Session {
            opts,
            base: parsed.base,
            client: Arc::new(Client::new()),
            run_client: Mutex::new(None),
            run_cancelled: AtomicBool::new(false),
            namespace,
            state_path,
            state: Mutex::new(st),
            verdict: Mutex::new(None),
            node_snapshot: Mutex::new(None),
            preflight_lock: Mutex::new(()),
            running: AtomicBool::new(false),
            interaction_granted: AtomicBool::new(false),
            last_health: Mutex::new(None),
            force_resync: AtomicBool::new(false),
            probe_interval: Duration::from_secs(60),
            probe_resyncs: Mutex::new(0),
            probe_failures: Mutex::new(0),
            closed: AtomicBool::new(false),
            wait_fn: Mutex::new(Box::new(default_wait)),
            now_fn: Mutex::new(Box::new(Instant::now)),
            jitter_fn: Mutex::new(Box::new(default_jitter)),
            warning_state: Mutex::new(None),
            poll_failures: Mutex::new(0),
            warning_poll_interval: WARNING_POLL_INTERVAL,
            env_path: None,
            log_fn: Mutex::new(Box::new(|line: &str| eprintln!("{line}"))),
        })
    }

    pub fn namespace(&self) -> &str {
        &self.namespace
    }

    pub fn state_path(&self) -> &Path {
        &self.state_path
    }

    pub fn cursor(&self) -> String {
        self.state.lock().unwrap().cursor.clone()
    }

    pub fn seen_len(&self) -> usize {
        self.state.lock().unwrap().seen.len()
    }

    pub fn is_closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }

    fn now(&self) -> Instant {
        (self.now_fn.lock().unwrap())()
    }

    fn jitter(&self, d: Duration) -> Duration {
        (self.jitter_fn.lock().unwrap())(d)
    }

    fn wait(&self, d: Duration) -> Result<(), ()> {
        // The run's backoff wait wakes on run cancellation or close,
        // like Go's context-bound wait in Run.
        let f = self.wait_fn.lock().unwrap();
        f(&self.run_cancelled, d)
    }

    /// One shared, unbounded retry policy for startup and stream failures.
    /// Cap after jitter too, and saturate the counter for long-lived sessions.
    fn wait_reconnect(&self, failures: &mut u32, status: &dyn Fn(&str)) -> Result<(), ()> {
        let delay = Duration::from_secs((1u64 << (*failures).min(5)).min(30));
        *failures = failures.saturating_add(1);
        status(STATUS_RECONNECTING);
        self.wait(self.jitter(delay).min(Duration::from_secs(30)))
    }

    /// Point the session at the app's `.env` so auth-blocked retries can
    /// re-read it (SPEC §5: "đọc lại .env mỗi lần thử").
    pub fn set_env_path(&mut self, path: Option<PathBuf>) {
        self.env_path = path;
    }

    /// One-line log (stderr by default).
    fn log(&self, line: &str) {
        (self.log_fn.lock().unwrap())(line);
    }

    /// Whether a non-blocking warning is currently active (the poll only
    /// runs while there is something to clear or update).
    fn has_warning(&self) -> bool {
        self.warning_state.lock().unwrap().is_some()
    }

    /// Backoff wait for a real block: 5 → 15 → 30 → 60s ceiling with
    /// jitter (capped after jitter); auth refusals wait a fixed 60s.
    fn wait_blocked(&self, attempts: &mut u32, auth: bool) -> Result<(), ()> {
        let base = blocked_backoff(*attempts, auth);
        *attempts = attempts.saturating_add(1);
        let delay = if auth {
            base
        } else {
            self.jitter(base)
                .min(Duration::from_secs(BLOCKED_BACKOFF_SECS[3]))
        };
        self.wait(delay)
    }

    /// Re-read `.env` on an auth refusal; true when the token there changed
    /// (then the run ends with CONFIG_CHANGED so the app rebuilds the session).
    fn env_token_changed(&self) -> bool {
        let Some(path) = self.env_path.as_deref() else {
            return false;
        };
        match crate::settings::load(path) {
            Ok(Some(s)) => {
                let token = s.token.trim();
                !token.is_empty() && token != self.opts.token
            }
            _ => false,
        }
    }

    /// One 60s manifest poll while connected with a warning (SPEC §5):
    /// same preflight validation path, no new SSE. Updates the cached
    /// outcome and the warning state in place.
    fn poll_manifest(&self, client: &Client) -> PollOutcome {
        let _guard = self.preflight_lock.lock().unwrap();
        if self.is_closed() || self.run_cancelled.load(Ordering::SeqCst) {
            return PollOutcome::Cancelled;
        }
        match self.fetch_outcome(client) {
            Ok(outcome) => {
                *self.poll_failures.lock().unwrap() = 0;
                let mut cur = self.warning_state.lock().unwrap();
                if *cur == outcome.warning {
                    *self.verdict.lock().unwrap() = Some(outcome);
                    return PollOutcome::Unchanged;
                }
                let next = outcome.warning.clone();
                let cleared = outcome.verdict.clone();
                *cur = next.clone();
                *self.verdict.lock().unwrap() = Some(outcome);
                match next {
                    Some(w) => PollOutcome::Changed(w),
                    None => PollOutcome::Cleared(warning_cleared_log(&cleared)),
                }
            }
            Err(e) => {
                if e.is_cancelled() || self.is_closed() {
                    return PollOutcome::Cancelled;
                }
                if e.transient {
                    let mut failures = self.poll_failures.lock().unwrap();
                    *failures = failures.saturating_add(1);
                    if *failures >= POLL_FAILURE_LIMIT {
                        PollOutcome::Lost
                    } else {
                        PollOutcome::Transient
                    }
                } else {
                    // Manifest now really blocks: drop the cached OK outcome
                    // and let the blocked path close the SSE + backoff.
                    *self.verdict.lock().unwrap() = None;
                    PollOutcome::Blocked(e)
                }
            }
        }
    }

    fn wait_send(&self, d: Duration) -> Result<(), ()> {
        // SendReply's retry wait is bound to the SESSION, not the
        // run: in Go it waits on the session context, which Run's
        // cancellation does not touch. Only Close interrupts it.
        let f = self.wait_fn.lock().unwrap();
        f(&self.closed, d)
    }

    fn target(&self, relative: &str, query: Option<&str>) -> String {
        let mut t = format!("{}{}", self.base.path_prefix, relative);
        if let Some(q) = query {
            t.push('?');
            t.push_str(q);
        }
        t
    }

    /// One JSON request against the node API (Go's `request` +
    /// `readEnvelope`).
    fn request_json(
        &self,
        client: &Client,
        method: &str,
        relative: &str,
        query: Option<&str>,
        body: &[u8],
    ) -> Result<Value, Error> {
        if self.is_closed() {
            return Err(failure("CLOSED", "The connection has been closed."));
        }
        let mut headers: Vec<(&str, String)> = vec![
            ("Authorization", format!("Bearer {}", self.opts.token)),
            ("Accept", "application/json".to_string()),
        ];
        if method == "POST" {
            headers.push(("Content-Type", "application/json".to_string()));
        }
        let target = self.target(relative, query);
        let deadline = Instant::now() + Duration::from_secs(25);
        let mut exchange = client.execute(&self.base, method, &target, &headers, body)?;
        read_envelope(&mut exchange, deadline)
    }

    /// Validate zbus/1 compatibility, caching only a successful result.
    /// Returns the manifest verdict; see `preflight_outcome` for the
    /// structured verdict + classified issues.
    pub fn preflight(&self) -> Result<String, Error> {
        self.preflight_with(&self.client).map(|o| o.verdict)
    }

    /// Structured preflight: manifest verdict plus every classified
    /// fitness issue (Blocking / Warning / Info) and the derived
    /// Vietnamese warning text. Only Blocking issues (and format/
    /// contracts/verdict mismatches) stop the stream; warnings keep
    /// the SSE connection open.
    pub fn preflight_outcome(&self) -> Result<PreflightOutcome, Error> {
        self.preflight_with(&self.client)
    }

    /// Latest successful manifest check (fit/degraded/unfit + classified
    /// issues + timestamp). None until the first preflight succeeds.
    pub fn node_snapshot(&self) -> Option<NodeCheckSnapshot> {
        self.node_snapshot.lock().unwrap().clone()
    }

    /// "Kiểm lại ngay" (unfit-c): run the exact same fresh manifest fetch
    /// as the 60s poll immediately, update the cached warning/verdict, and
    /// return the new snapshot. Never opens a new SSE stream. On error the
    /// previous warning banner/detail stays intact so the panel can show
    /// the failure without losing the last good check.
    pub fn recheck_now(&self) -> Result<NodeCheckSnapshot, Error> {
        let _guard = self.preflight_lock.lock().unwrap();
        if self.is_closed() || self.run_cancelled.load(Ordering::SeqCst) {
            return Err(cancelled_error());
        }
        match self.fetch_outcome(&self.client) {
            Ok(outcome) => {
                *self.poll_failures.lock().unwrap() = 0;
                *self.warning_state.lock().unwrap() = outcome.warning.clone();
                *self.verdict.lock().unwrap() = Some(outcome);
                self.node_snapshot
                    .lock()
                    .unwrap()
                    .clone()
                    .ok_or_else(|| failure("STATE", "Không đọc được kết quả kiểm tra node."))
            }
            Err(e) => Err(e),
        }
    }

    /// Internal preflight returning the cached structured outcome.
    fn preflight_with(&self, client: &Client) -> Result<PreflightOutcome, Error> {
        let _guard = self.preflight_lock.lock().unwrap();
        if self.is_closed() {
            return Err(failure("CLOSED", "The connection has been closed."));
        }
        if let Some(v) = self.verdict.lock().unwrap().clone() {
            return Ok(v);
        }
        let outcome = self.fetch_outcome(client)?;
        *self.verdict.lock().unwrap() = Some(outcome.clone());
        Ok(outcome)
    }

    /// Fresh, uncached manifest fetch + validation + classification — the
    /// one preflight path shared by the startup preflight and the 60s
    /// warning poll (SPEC §5 "qua cùng đường preflight"). Callers hold
    /// `preflight_lock`.
    fn fetch_outcome(&self, client: &Client) -> Result<PreflightOutcome, Error> {
        let data = self.request_json(client, "GET", "v1/bus/status", None, &[])?;
        let format = data.get("format").and_then(|v| v.as_str()).unwrap_or("");
        let envelope = data
            .get("contracts")
            .and_then(|c| c.get("envelope"))
            .and_then(|v| v.as_i64())
            .unwrap_or(0);
        let cursor = data
            .get("contracts")
            .and_then(|c| c.get("cursor"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if format != "zrust-bus-manifest/1" || envelope != 1 || !cursor.starts_with("packaged/") {
            return Err(failure(
                "INCOMPATIBLE",
                "Node không cung cấp manifest zbus/1 và hợp đồng cursor bắt buộc.",
            ));
        }
        let verdict = data.get("verdict").and_then(|v| v.as_str()).unwrap_or("");
        if !matches!(verdict, "fit" | "degraded" | "unfit") {
            return Err(failure(
                "INCOMPATIBLE",
                &format!("Node trả verdict fitness không nhận diện được: {verdict}."),
            ));
        }
        let issues = classify_fitness(&data);
        let blocking: Vec<&FitnessIssue> = issues
            .iter()
            .filter(|i| i.severity == IssueSeverity::Blocking)
            .collect();
        if !blocking.is_empty() {
            return Err(failure("UNFIT", &blocking_message(&blocking)));
        }
        let warn_entries = data
            .get("fitness")
            .and_then(|v| v.as_array())
            .map(|items| {
                items
                    .iter()
                    .filter(|i| i.get("status").and_then(|v| v.as_str()) == Some("warn"))
                    .count()
            })
            .unwrap_or(0);
        let warning_count = issues
            .iter()
            .filter(|i| i.severity == IssueSeverity::Warning)
            .count();
        let warning = if warning_count > 0 {
            let only_warn_entries = warn_entries > 0
                && issues
                    .iter()
                    .filter(|i| i.severity == IssueSeverity::Warning)
                    .all(|i| i.status == "warn")
                && issues
                    .iter()
                    .filter(|i| i.status == "warn")
                    .all(|i| i.severity == IssueSeverity::Warning);
            if verdict == "degraded" && only_warn_entries {
                degraded_warning(&data).or_else(|| warning_summary(&issues))
            } else {
                warning_summary(&issues)
            }
        } else if verdict == "degraded" {
            if issues.is_empty() {
                Some("Node báo tình trạng luồng tin đang suy giảm.".to_string())
            } else {
                None
            }
        } else if verdict == "unfit" {
            if issues.is_empty() {
                Some(
                    "Node báo bus chưa đạt (unfit) nhưng không kèm chi tiết mục kiểm tra fail — vẫn kết nối nhận tin."
                        .to_string(),
                )
            } else {
                None
            }
        } else {
            None
        };
        let outcome = PreflightOutcome {
            verdict: verdict.to_string(),
            issues,
            warning,
            node_version: manifest_node_version(&data),
        };
        *self.node_snapshot.lock().unwrap() = Some(NodeCheckSnapshot {
            outcome: outcome.clone(),
            checked_at_ms: wall_now_ms(),
        });
        Ok(outcome)
    }

    /// Load one page of the full node conversation directory
    /// (`GET /v1/accounts/{account}/conversations?limit=100&cursor=…`,
    /// contacts-f). The account is the session's configured account;
    /// the first page omits `cursor`. A 404/501 (endpoint not yet
    /// deployed) surfaces as the raw engine error so callers can
    /// classify it with `contacts::classify_fetch_error`.
    pub fn fetch_conversations(
        &self,
        cursor: Option<&str>,
    ) -> Result<crate::contacts::NodePage, Error> {
        let relative = format!(
            "v1/accounts/{}/conversations",
            path_escape_segment(&self.opts.account)
        );
        let query = match cursor {
            Some(c) if !c.is_empty() => encode_query(&[("cursor", c), ("limit", "100")]),
            _ => encode_query(&[("limit", "100")]),
        };
        let data = match self.request_json(&self.client, "GET", &relative, Some(&query), &[]) {
            Ok(data) => data,
            // Self-healing fallback (page-a): a node that predates the paginated
            // route answers 404/501 to it. The legacy route returns the whole
            // directory in one page; map it onto the same NodePage model so the
            // rest of the pipeline (apply_page dedupe, SSE merge, retry, no
            // toast) is identical. The new route remains primary whenever the
            // node serves it.
            Err(error) if error.status == 404 || error.status == 501 => {
                let legacy_relative = "v1/conversations";
                let legacy_query = encode_query(&[("account", self.opts.account.as_str())]);
                let data = self.request_json(
                    &self.client,
                    "GET",
                    legacy_relative,
                    Some(&legacy_query),
                    &[],
                )?;
                return crate::contacts::NodePage::parse_legacy(&data)
                    .map_err(|e| failure("PROTOCOL", &e));
            }
            Err(error) => return Err(error),
        };
        crate::contacts::NodePage::parse(&data).map_err(|e| failure("PROTOCOL", &e))
    }

    /// Lịch sử chat từ node: `GET /v1/history?account=&thread=<conv_id>&limit=[&before=ts]`
    /// (chặng A). Dùng chung token/session/HTTP hiện có qua `request_json`;
    /// trả nguyên `data` của envelope để `chat_history` parse/merge.
    pub fn fetch_history(
        &self,
        conv_id: &str,
        before: Option<i64>,
        limit: usize,
    ) -> Result<Value, Error> {
        let account = self.opts.account.clone();
        let thread = conv_id.to_string();
        let limit_text = limit.to_string();
        let before_text = before.map(|ts| ts.to_string());
        let mut pairs: Vec<(&str, &str)> = vec![
            ("account", account.as_str()),
            ("thread", thread.as_str()),
            ("limit", limit_text.as_str()),
        ];
        if let Some(before) = before_text.as_deref() {
            pairs.push(("before", before));
        }
        let query = encode_query(&pairs);
        self.request_json(&self.client, "GET", "v1/history", Some(&query), &[])
    }

    /// Perform mandatory preflight, then receive events until the
    /// session closes or a fatal error occurs. Closing the session is
    /// a clean `Ok(())` return. A message-handler error stops the run
    /// without acknowledging its frame.
    pub fn run(
        &self,
        on_message: &mut dyn FnMut(Message) -> Result<(), Error>,
        on_status: Option<&dyn Fn(&str)>,
        on_health: Option<&dyn Fn(HealthUpdate)>,
        on_login: Option<&dyn Fn(LoginUpdate)>,
    ) -> Result<(), Error> {
        if self.running.swap(true, Ordering::SeqCst) {
            return Err(failure(
                "RUNNING",
                "This session is already receiving events.",
            ));
        }
        let result = self.run_inner(on_message, on_status, on_health, on_login);
        self.running.store(false, Ordering::SeqCst);
        result
    }

    /// Whether the current run should stop: its cancellation was
    /// requested (the Go build's per-run context) or the session was
    /// closed (Go's Close cancels the run's derived context).
    fn stopped(&self) -> bool {
        self.run_cancelled.load(Ordering::SeqCst) || self.is_closed()
    }

    /// Cancel the current run without closing the session: the run
    /// returns `Ok(())` and the session stays usable for sends. This
    /// is the analogue of cancelling the context passed to Go's Run.
    pub fn cancel_run(&self) {
        self.run_cancelled.store(true, Ordering::SeqCst);
        if let Some(client) = self.run_client.lock().unwrap().take() {
            client.close();
        }
    }

    fn run_inner(
        &self,
        on_message: &mut dyn FnMut(Message) -> Result<(), Error>,
        on_status: Option<&dyn Fn(&str)>,
        on_health: Option<&dyn Fn(HealthUpdate)>,
        on_login: Option<&dyn Fn(LoginUpdate)>,
    ) -> Result<(), Error> {
        if self.is_closed() {
            return Err(failure("CLOSED", "The connection has been closed."));
        }
        // A cancellation requested before this run started ends it
        // immediately and cleanly, like a pre-cancelled Go context.
        if self.run_cancelled.swap(false, Ordering::SeqCst) {
            return Ok(());
        }
        let client = Arc::new(Client::new());
        *self.run_client.lock().unwrap() = Some(client.clone());
        let status = |s: &str| {
            if let Some(f) = on_status {
                f(s);
            }
        };
        let health = |h: HealthUpdate| {
            if let Some(f) = on_health {
                f(h);
            }
        };
        let login = |l: LoginUpdate| {
            if let Some(f) = on_login {
                f(l);
            }
        };
        let mut failures: u32 = 0; // transient (network) retry cycle: 1..30s
        let mut blocked_attempts: u32 = 0; // real block retry: 5→15→30→60s
        let mut pending_blocked: Option<Error> = None;
        loop {
            if self.stopped() {
                return Ok(());
            }
            // --- preflight, or the real-block retry loop (SPEC §5) ---
            let outcome = loop {
                if self.stopped() {
                    return Ok(());
                }
                let attempt = match pending_blocked.take() {
                    Some(e) => Err(e),
                    None => self.preflight_with(&client),
                };
                match attempt {
                    Ok(v) => {
                        blocked_attempts = 0;
                        break v;
                    }
                    Err(e) => {
                        if self.stopped() || e.is_cancelled() {
                            return Ok(());
                        }
                        if e.transient {
                            if self.wait_reconnect(&mut failures, &status).is_err() {
                                return if self.stopped() {
                                    Ok(())
                                } else {
                                    Err(network_error())
                                };
                            }
                            continue;
                        }
                        // A real block: report it, then retry on the
                        // 5/15/30/60s schedule (fixed 60s for auth refusals).
                        status(e.message());
                        let auth = is_auth_error(&e);
                        if auth && self.env_token_changed() {
                            return Err(failure(
                                "CONFIG_CHANGED",
                                "Cấu hình trong .env đã đổi — app sẽ kết nối lại với cấu hình mới.",
                            ));
                        }
                        if self.wait_blocked(&mut blocked_attempts, auth).is_err() {
                            return if self.stopped() {
                                Ok(())
                            } else {
                                Err(network_error())
                            };
                        }
                    }
                }
            };
            // The non-blocking warning (degraded / unfit without Blocking) is
            // shared with the receive watchdog so the 60s manifest poll can
            // clear or update it in place without touching the SSE stream.
            *self.warning_state.lock().unwrap() = outcome.warning.clone();
            *self.poll_failures.lock().unwrap() = 0;
            loop {
                if self.stopped() {
                    return Ok(());
                }
                let mut connected_since: Option<Instant> = None;
                let connecting = match self.warning_state.lock().unwrap().clone() {
                    Some(w) => format!("{w} {STATUS_CONNECTING}"),
                    None => STATUS_CONNECTING.to_string(),
                };
                status(&connecting);
                let rx = {
                    let mut on_connected = || connected_since = Some(self.now());
                    // Keep the current warning visible in the connected
                    // status; the poll reads the same shared state so a
                    // changed/cleared warning shows up at the next emit.
                    let effective_status = |s: &str| {
                        if s == STATUS_CONNECTED {
                            if let Some(w) = self.warning_state.lock().unwrap().clone() {
                                status(&format!("{w} {s}"));
                                return;
                            }
                        }
                        status(s);
                    };
                    self.receive(
                        &client,
                        on_message,
                        &effective_status,
                        &health,
                        &login,
                        &mut on_connected,
                    )
                };
                if self.stopped() {
                    return Ok(());
                }
                match rx {
                    ReceiveOutcome::Cancelled => return Ok(()),
                    ReceiveOutcome::Fatal(e) => return Err(e),
                    ReceiveOutcome::Blocked(e) => {
                        // Poll found a real block: SSE is closed (we left the
                        // reader), re-check fresh and back off.
                        *self.verdict.lock().unwrap() = None;
                        pending_blocked = Some(e);
                        failures = 0;
                        break;
                    }
                    ReceiveOutcome::Retryable => {}
                }
                if let Some(since) = connected_since {
                    if self.now().duration_since(since) >= Duration::from_secs(60) {
                        failures = 0;
                    }
                }
                if self.wait_reconnect(&mut failures, &status).is_err() {
                    if self.stopped() {
                        return Ok(());
                    }
                    return Err(network_error());
                }
            }
        }
    }

    fn receive(
        &self,
        client: &Client,
        on_message: &mut dyn FnMut(Message) -> Result<(), Error>,
        status: &dyn Fn(&str),
        on_health: &dyn Fn(HealthUpdate),
        on_login: &dyn Fn(LoginUpdate),
        on_connected: &mut dyn FnMut(),
    ) -> ReceiveOutcome {
        // Negotiation is connection-local and never part of durable replay state.
        self.interaction_granted.store(false, Ordering::SeqCst);
        *self.poll_failures.lock().unwrap() = 0;
        let mut query: Vec<(&str, &str)> = vec![
            ("types", "message,health,login_progress"),
            ("provide", "interaction"),
        ];
        if !self.opts.account.is_empty() {
            query.push(("account", self.opts.account.as_str()));
        }
        if !self.opts.thread.is_empty() {
            query.push(("thread", self.opts.thread.as_str()));
        }
        let target = self.target("v1/events", Some(&encode_query(&query)));
        let cursor = self.state.lock().unwrap().cursor.clone();
        let mut headers: Vec<(&str, String)> = vec![
            ("Authorization", format!("Bearer {}", self.opts.token)),
            ("Accept", "text/event-stream".to_string()),
        ];
        if !self.opts.client_id.is_empty() {
            headers.push(("X-Client-Id", self.opts.client_id.clone()));
        }
        if !cursor.is_empty() {
            headers.push(("Last-Event-ID", cursor));
        }
        let mut exchange = match client.execute(&self.base, "GET", &target, &headers, &[]) {
            Ok(x) => x,
            Err(e) => {
                if e.is_cancelled() || self.stopped() {
                    return ReceiveOutcome::Cancelled;
                }
                return ReceiveOutcome::Retryable;
            }
        };
        if exchange.head.status != 200 {
            let err = http_error(&mut exchange);
            if err.transient {
                return ReceiveOutcome::Retryable;
            }
            // Stream-level refusal (401/403, contract errors): a real block,
            // retried on the blocked backoff with a fresh manifest check.
            return ReceiveOutcome::Blocked(err);
        }
        let content_type = exchange
            .head
            .header("content-type")
            .unwrap_or("")
            .split(';')
            .next()
            .unwrap_or("")
            .trim()
            .to_lowercase();
        if content_type != "text/event-stream" {
            return ReceiveOutcome::Blocked(failure(
                "PROTOCOL",
                "The node did not return a Server-Sent Events stream.",
            ));
        }
        on_connected();
        status(STATUS_CONNECTED);
        let mut dispatch_fatal = false;
        let mut dispatch_delivery_retry = false;
        let mut dispatch = |id: &str, data: &[u8]| -> Result<(), Error> {
            let r = self.handle_frame(id, data, on_message, status, on_health, on_login);
            if let Err(e) = &r {
                if matches!(e.code.as_str(), "DELIVERY_TIMEOUT" | "DELIVERY_QUEUE_FULL") {
                    dispatch_delivery_retry = true;
                } else {
                    dispatch_fatal = true;
                }
            }
            r
        };
        // The watchdog wraps the raw body: it enforces the
        // probe cadence and the probe's resync order on chunk
        // boundaries (a healthy stream crosses one at least
        // every keepalive, ~15s), and runs the 60s manifest poll
        // while a non-blocking warning is showing (SPEC §5).
        let mut source = WatchdogSource {
            body: &mut exchange.body,
            session: self,
            client,
            status,
            next_probe: self.now() + self.probe_interval,
            next_poll: self.now() + self.warning_poll_interval,
            blocked: None,
        };
        match sse::read_sse(&mut source, &mut dispatch) {
            // A dispatch (handler/frame) error stays terminal: the app owns
            // those codes. Stream-level refusals (401/403, wrong content
            // type, oversized frame) are real blocks: retry with backoff.
            RecvErr::Fatal(e) => {
                if dispatch_delivery_retry {
                    ReceiveOutcome::Retryable
                } else if dispatch_fatal {
                    ReceiveOutcome::Fatal(e)
                } else {
                    ReceiveOutcome::Blocked(e)
                }
            }
            RecvErr::Cancelled => ReceiveOutcome::Cancelled,
            RecvErr::Silent => {
                status(STATUS_STREAM_SILENT);
                ReceiveOutcome::Retryable
            }
            RecvErr::Resync => ReceiveOutcome::Retryable,
            RecvErr::Blocked => match source.blocked.take() {
                Some(e) => ReceiveOutcome::Blocked(e),
                None => ReceiveOutcome::Retryable,
            },
            RecvErr::Eof | RecvErr::Network => ReceiveOutcome::Retryable,
        }
    }

    /// The probe's three Vietnamese user-facing notices and the
    /// status that clears them. Shown while the probe has detected
    /// a divergence / a probe-side failure; the app renders `self.status`
    /// as-is (src/app.rs:1661), so the string is the whole user-facing
    /// copy. The `clear` line is emitted when the divergence / failure
    /// resolves and the stream is healthy again.
    pub const PROBE_RESYNC_NOTICE: &str = "Trạng thái node chưa khớp luồng sự kiện — app đang tự đồng bộ lại.";
    pub const PROBE_STILL_RESYNC_NOTICE: &str = "Trạng thái node vẫn chưa khớp; app đã thử đồng bộ lại — dòng kết nối có thể chưa cập nhật.";
    pub const PROBE_CHECK_FAILING_NOTICE: &str = "Kiểm tra trạng thái node đang lỗi — app vẫn đang kết nối, nhưng chưa xác nhận được khớp.";
    pub const PROBE_HEALTHY_CLEAR: &str = "Trạng thái node đã khớp lại với luồng sự kiện.";

    /// One self-check probe: read the node's ground-truth
    /// connection health from its status manifest and compare it
    /// with the last health this stream delivered. Divergence
    /// means the bus dropped a transition (or the snapshot lied):
    /// order a resubscribe — the fresh snapshot replay re-syncs
    /// the app through the normal path. Two forced resyncs that
    /// fail to converge stop the forcing (the probe keeps
    /// reporting on the status line instead of churning the
    /// stream). Probe failures never raise the link alert: the
    /// stream itself is the authority on link state, and a dead
    /// HTTP side takes the stream down with it.
    fn run_probe(&self, client: &Client, status: &dyn Fn(&str)) {
        match self.probe_connection(client) {
            Ok(probed) => {
                let was_failing = *self.probe_failures.lock().unwrap() != 0;
                *self.probe_failures.lock().unwrap() = 0;
                let diverged = match (self.last_health.lock().unwrap().as_ref(), &probed) {
                    // No health delivered at all, yet the node
                    // reports an outage: the snapshot never landed.
                    (None, Some(p)) => p.state != "up",
                    (None, None) => false,
                    (Some(last), Some(p)) => p.state != last.state || p.since > last.since,
                    (Some(_), None) => false,
                };
                if diverged {
                    let mut resyncs = self.probe_resyncs.lock().unwrap();
                    if *resyncs < 2 {
                        *resyncs += 1;
                        status(Self::PROBE_RESYNC_NOTICE);
                        self.force_resync.store(true, Ordering::SeqCst);
                    } else {
                        status(Self::PROBE_STILL_RESYNC_NOTICE);
                    }
                } else {
                    let was_flagged = was_failing
                        || *self.probe_resyncs.lock().unwrap() != 0;
                    *self.probe_resyncs.lock().unwrap() = 0;
                    if was_flagged {
                        status(Self::PROBE_HEALTHY_CLEAR);
                    }
                }
            }
            Err(_) => {
                let mut failures = self.probe_failures.lock().unwrap();
                *failures += 1;
                if *failures == 2 {
                    status(Self::PROBE_CHECK_FAILING_NOTICE);
                }
            }
            // Ok branch already resets probe_failures to 0 above, so a
            // recovered probe silently clears any prior "check failing".
        }
    }

    /// The node's reported connection health for this session's
    /// account, from the same manifest preflight validates.
    /// `Ok(None)` = the node reports no usable health block.
    fn probe_connection(&self, client: &Client) -> Result<Option<HealthUpdate>, Error> {
        let data = self.request_json(client, "GET", "v1/bus/status", None, &[])?;
        let Some(accounts) = data.get("accounts").and_then(Value::as_array) else {
            return Ok(None);
        };
        let block = accounts.iter().find(|a| {
            self.opts.account.is_empty()
                || a.get("id").and_then(Value::as_str) == Some(self.opts.account.as_str())
        });
        let Some(block) = block else {
            return Ok(None);
        };
        let conn = block.get("connection").cloned().unwrap_or(Value::Null);
        let state = conn.get("state").and_then(Value::as_str).unwrap_or("");
        if state != "down" && state != "up" && state != "needs_login" {
            return Ok(None);
        }
        Ok(Some(HealthUpdate {
            account: block
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            state: state.to_string(),
            since: conn.get("since").and_then(Value::as_i64).unwrap_or(0),
            attempt: conn.get("attempt").and_then(Value::as_u64).unwrap_or(0) as u32,
            last_error: conn
                .get("last_error")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            downtime_ms: conn.get("downtime_ms").and_then(Value::as_i64),
        }))
    }

    /// Send a reply to the exact account and conversation the message
    /// was received from. Retain `idem` for any explicit retry after a
    /// transient error; use a new key for a new send.
    pub fn send_reply(&self, msg: &Message, text: &str, idem: &str) -> Result<(), Error> {
        self.send_reply_inner(msg, text, idem, None, None)
    }

    /// Quote verified original text metadata; never silently send without a quote.
    /// Unlike the legacy plain-send path, uncertain quoted sends need explicit retry.
    pub fn send_reply_quoted(&self, msg: &Message, text: &str, idem: &str) -> Result<(), Error> {
        self.validate_address(msg)?;
        self.send_reply_inner(msg, text, idem, Some(msg.quote()?), None)
    }

    /// Send a quoted group reply with a leading mention of the quoted author.
    /// `mention_name` must match the visible `@Name` prefix; wire `len` is
    /// measured in Unicode scalar values (not UTF-8 bytes or UTF-16 units).
    pub fn send_reply_quoted_with_mention(
        &self,
        msg: &Message,
        text: &str,
        idem: &str,
        mention_name: &str,
    ) -> Result<(), Error> {
        self.validate_address(msg)?;
        if !msg.is_group {
            return Err(failure(
                "MENTION",
                "Mentions are only supported for group replies.",
            ));
        }
        if !msg.can_reply() {
            return Err(failure(
                "REPLY_BLOCKED",
                "This message does not allow replies.",
            ));
        }
        let uid = msg.owner_uid.as_str();
        let expected_name = format!("@{}", msg.sender);
        if uid.trim().is_empty()
            || uid == "0"
            || mention_name != expected_name
            || !mention_name.starts_with('@')
            || mention_name.chars().count() <= 1
            || !text.starts_with(mention_name)
            || text[mention_name.len()..]
                .chars()
                .next()
                .is_some_and(|c| !c.is_whitespace())
        {
            return Err(failure(
                "MENTION",
                "The group mention does not match trusted message provenance.",
            ));
        }
        let mention = serde_json::json!({
            "uid": uid,
            "pos": 0,
            "len": mention_name.chars().count()
        });
        self.send_reply_inner(msg, text, idem, Some(msg.quote()?), Some(mention))
    }

    fn validate_address(&self, msg: &Message) -> Result<(), Error> {
        if msg.namespace != self.namespace
            || msg.route_account != msg.account
            || msg.route_conversation != msg.conversation_id
            || (msg.route != "group" && msg.route != "user")
            || msg.is_group != (msg.route == "group")
            || msg.account.is_empty()
            || msg.conversation_id.is_empty()
        {
            return Err(failure(
                "ADDRESS",
                "The reply address is unavailable or changed. Receive the message again before replying.",
            ));
        }
        Ok(())
    }

    /// React once. A timeout/5xx may have reached upstream: retry only by an
    /// explicit user decision, retaining the SAME key for the SAME operation.
    pub fn react(
        &self,
        msg: &Message,
        icon: &str,
        rtype: Option<i64>,
        idem: &str,
    ) -> Result<(), Error> {
        self.validate_address(msg)?;
        let numeric_id = |id: &str| {
            !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()) && id.parse::<i64>().is_ok()
        };
        let named = matches!(
            icon.to_ascii_lowercase().as_str(),
            "heart"
                | "like"
                | "haha"
                | "wow"
                | "cry"
                | "angry"
                | "kiss"
                | "joy"
                | "dislike"
                | "rose"
                | "ok"
                | "love"
                | "sad"
                | "cool"
                | "bomb"
                | "thanks"
                | "pray"
        );
        if !numeric_id(&msg.msg_id)
            || !numeric_id(&msg.cli_msg_id)
            || icon.trim().is_empty()
            || (!named && rtype.is_none())
            || idem.trim().is_empty()
            || idem.len() > 256
        {
            return Err(failure("REACT", "Reaction requires numeric original IDs, an icon/type and a non-empty operation key."));
        }
        if self.is_closed() {
            return Err(cancelled_error());
        }
        self.preflight_with(&self.client)?;
        let mut body = serde_json::json!({
            "msg_id": msg.msg_id, "cli_msg_id": msg.cli_msg_id,
            "icon": icon, "source": 6, "idem": idem
        });
        body[if msg.route == "group" { "group" } else { "to" }] =
            Value::String(msg.conversation_id.clone());
        if let Some(rtype) = rtype {
            body["rtype"] = Value::from(rtype);
        }
        let relative = format!("v1/accounts/{}/react", path_escape_segment(&msg.account));
        let payload = serde_json::to_vec(&body).unwrap();
        self.request_json(&self.client, "POST", &relative, None, &payload)
            .map(|_| ())
    }

    /// Start a QR login session for the configured account on
    /// the node (zrust QR-LOGIN-SPEED §2A). Progress arrives
    /// asynchronously as `LoginUpdate`s on the running event
    /// stream; this call only kicks the session off. A 409
    /// (`LOGIN_IN_PROGRESS`) means a session is already
    /// running — read it back with `login_state` instead.
    pub fn start_login(&self) -> Result<(), Error> {
        if self.opts.account.is_empty() {
            return Err(failure(
                "LOGIN",
                "No account is configured for this connection.",
            ));
        }
        let relative = format!(
            "v1/accounts/{}/login-qr",
            path_escape_segment(&self.opts.account)
        );
        self.request_json(&self.client, "POST", &relative, None, b"{}")
            .map(|_| ())
    }

    /// Read advisory state without sending a message or changing delivery cursors.
    /// The returned message is metadata-only; Manager must not count it as arrival.
    pub fn interaction_state(&self, msg: &Message) -> Result<Message, Error> {
        self.validate_address(msg)?;
        if self.is_closed() {
            return Err(cancelled_error());
        }
        let relative = format!(
            "v1/accounts/{}/interaction-state",
            path_escape_segment(&msg.account)
        );
        let body = if msg.is_group {
            serde_json::json!({"group": msg.conversation_id})
        } else {
            serde_json::json!({"to": msg.conversation_id})
        };
        let payload =
            serde_json::to_vec(&body).map_err(|_| failure("INTERACTION", "Invalid query."))?;
        let data = self.request_json(&self.client, "POST", &relative, None, &payload)?;
        let mut updated = msg.clone();
        updated.interaction = Some(Interaction {
            can_reply: data.get("can_reply").and_then(Value::as_bool),
            reason: data
                .get("reason")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            basis: data
                .get("basis")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
        });
        updated.advisory_update_only = true;
        Ok(updated)
    }

    /// Read the node's current QR-login state for the
    /// configured account (the same shape the `login_progress`
    /// events carry). 404 when no login session exists yet.
    pub fn login_state(&self) -> Result<LoginUpdate, Error> {
        if self.opts.account.is_empty() {
            return Err(failure(
                "LOGIN",
                "No account is configured for this connection.",
            ));
        }
        let relative = format!(
            "v1/accounts/{}/login-qr",
            path_escape_segment(&self.opts.account)
        );
        let v = self.request_json(&self.client, "GET", &relative, None, &[])?;
        Ok(LoginUpdate {
            account: self.opts.account.clone(),
            phase: v
                .get("phase")
                .and_then(|p| p.as_str())
                .unwrap_or("")
                .to_string(),
            qr_png_b64: v
                .get("qr_png_b64")
                .and_then(|p| p.as_str())
                .map(str::to_string),
            expires_at_ms: v.get("expires_at_ms").and_then(|p| p.as_i64()),
            attempt: v.get("attempt").and_then(|p| p.as_u64()).unwrap_or(0) as u32,
            error: v.get("error").and_then(|p| p.as_str()).map(str::to_string),
        })
    }

    fn send_reply_inner(
        &self,
        msg: &Message,
        text: &str,
        idem: &str,
        quote: Option<Value>,
        mention: Option<Value>,
    ) -> Result<(), Error> {
        self.validate_address(msg)?;
        if !msg.can_reply() {
            return Err(failure(
                "REPLY_BLOCKED",
                "This message does not allow replies.",
            ));
        }
        if mention.is_some() && (!msg.is_group || quote.is_none()) {
            return Err(failure(
                "MENTION",
                "A mention requires a quoted group reply.",
            ));
        }
        if text.trim().is_empty() || idem.trim().is_empty() || idem.len() > 256 {
            return Err(failure(
                "REPLY",
                "Enter reply text and a non-empty operation key.",
            ));
        }
        if self.is_closed() {
            return Err(cancelled_error());
        }
        self.preflight_with(&self.client)?;
        let mut body = serde_json::Map::new();
        body.insert("text".to_string(), Value::String(text.to_string()));
        body.insert("idem".to_string(), Value::String(idem.to_string()));
        let quoted = quote.is_some();
        if let Some(quote) = quote {
            body.insert("quote".to_string(), quote);
        }
        if let Some(mention) = mention {
            body.insert("mentions".to_string(), Value::Array(vec![mention]));
        }
        if msg.route == "group" {
            body.insert(
                "group".to_string(),
                Value::String(msg.conversation_id.clone()),
            );
        } else {
            body.insert("to".to_string(), Value::String(msg.conversation_id.clone()));
        }
        let payload = serde_json::to_vec(&Value::Object(body)).unwrap_or_default();
        let relative = format!("v1/accounts/{}/send", path_escape_segment(&msg.account));
        for attempt in 0..MAX_SEND_ATTEMPTS {
            if self.is_closed() {
                return Err(cancelled_error());
            }
            let result = self.request_json(&self.client, "POST", &relative, None, &payload);
            match result {
                Ok(data) => return send_completion(&data),
                Err(e) => {
                    if self.is_closed() {
                        return Err(cancelled_error());
                    }
                    if quoted || !e.transient || attempt == MAX_SEND_ATTEMPTS - 1 {
                        return Err(e);
                    }
                    let delay = self.jitter(Duration::from_secs(1u64 << attempt));
                    if self.wait_send(delay).is_err() {
                        return Err(cancelled_error());
                    }
                }
            }
        }
        Err(network_error())
    }

    /// Cancel `run` and release HTTP connections. Safe to call
    /// repeatedly.
    pub fn close(&self) {
        // Mark intentional termination before shutting down both halves of all
        // sockets. The run checks this flag before every reconnect attempt.
        if !self.closed.swap(true, Ordering::SeqCst) {
            self.cancel_run();
            self.client.close();
        }
    }

    /// Commit dedupe and cursor in one atomic file replacement. A
    /// crash before replacement replays the event; after replacement
    /// it is deduplicated.
    pub(crate) fn acknowledge(&self, cursor: &str, key: &str) -> Result<(), Error> {
        if cursor.is_empty() && key.is_empty() {
            return Ok(());
        }
        let mut st = self.state.lock().unwrap();
        let next = state::acknowledged(&st, cursor, key);
        if next.cursor == st.cursor && key.is_empty() {
            return Ok(());
        }
        state::save_state(&self.state_path, &next)?;
        *st = next;
        Ok(())
    }
}

enum ReceiveOutcome {
    Retryable,
    Cancelled,
    Fatal(Error),
    /// The 60s manifest poll found a real block: the SSE is closed, the
    /// caller returns to the blocked state + backoff.
    Blocked(Error),
}

/// Result of one manifest poll while connected with a warning (SPEC §5).
enum PollOutcome {
    /// Same warning as displayed: no status emission, no flicker.
    Unchanged,
    /// Warning changed to another item: update in place.
    Changed(String),
    /// No warning left (node fit/info-only): self-heal, carries the log line.
    Cleared(String),
    /// Manifest now really blocks: close SSE, back to blocked + backoff.
    Blocked(Error),
    /// Transient poll failure, still below the consecutive limit.
    Transient,
    /// Third consecutive transient poll failure: node is lost (LinkDown).
    Lost,
    /// Run cancelled or session closed during the poll.
    Cancelled,
}

/// The receive stream's body wrapped with the self-check duties:
/// on every chunk request it first honours a pending resync
/// order, then runs the status probe when its cadence comes due
/// (the probe itself may raise the resync order). Chunk requests
/// happen at least every keepalive (~15s) on a live stream, so
/// neither duty can starve.
struct WatchdogSource<'a> {
    body: &'a mut http::BodySource,
    session: &'a Session,
    client: &'a Client,
    status: &'a dyn Fn(&str),
    next_probe: Instant,
    next_poll: Instant,
    blocked: Option<Error>,
}

impl sse::FrameSource for WatchdogSource<'_> {
    fn next_chunk(&mut self, out: &mut [u8]) -> Result<usize, sse::RecvErr> {
        if self.session.force_resync.swap(false, Ordering::SeqCst) {
            return Err(sse::RecvErr::Resync);
        }
        let now = self.session.now();
        if now >= self.next_probe {
            self.next_probe = now + self.session.probe_interval;
            self.session.run_probe(self.client, self.status);
            if self.session.force_resync.swap(false, Ordering::SeqCst) {
                return Err(sse::RecvErr::Resync);
            }
        }
        if now >= self.next_poll {
            self.next_poll = now + self.session.warning_poll_interval;
            if self.session.has_warning() {
                match self.session.poll_manifest(self.client) {
                    PollOutcome::Unchanged | PollOutcome::Transient => {}
                    PollOutcome::Changed(w) => {
                        (self.status)(&format!("{w} {STATUS_CONNECTED}"));
                    }
                    PollOutcome::Cleared(line) => {
                        self.session.log(&line);
                        (self.status)(STATUS_CONNECTED);
                    }
                    PollOutcome::Blocked(e) => {
                        self.blocked = Some(e);
                        return Err(sse::RecvErr::Blocked);
                    }
                    PollOutcome::Lost => return Err(sse::RecvErr::Network),
                    PollOutcome::Cancelled => return Err(sse::RecvErr::Cancelled),
                }
            }
        }
        <http::BodySource as sse::FrameSource>::next_chunk(self.body, out)
    }
}

/// Interpret only the verified upstream send-result indicator, not arbitrary
/// nested metadata. The node wraps the upstream value in `data.response` (also
/// on dedupe). Unknown/opaque values remain accepted, not delivery-confirmed.
/// Keep this outside the transport retry branch: known non-delivery is final.
pub(crate) fn send_completion(data: &Value) -> Result<(), Error> {
    if data
        .get("response")
        .and_then(|v| v.get("msgId"))
        .and_then(Value::as_str)
        == Some("0")
    {
        return Err(failure(
            "NOT_DELIVERED",
            "Không giao được tin: upstream trả msgId \"0\". Bản nháp được giữ; không tự động gửi lại.",
        ));
    }
    Ok(())
}

fn read_envelope(exchange: &mut Exchange, deadline: Instant) -> Result<Value, Error> {
    if !(200..300).contains(&exchange.head.status) {
        return Err(http_error(exchange));
    }
    let bytes = http::read_full(&mut exchange.body, deadline, MAX_JSON + 1)?;
    if bytes.len() > MAX_JSON {
        return Err(failure(
            "PROTOCOL",
            "The node response exceeds the supported size.",
        ));
    }
    let env: Value = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(_) => {
            return Err(failure(
                "PROTOCOL",
                "The node returned an invalid response envelope.",
            ))
        }
    };
    let ok = env.get("ok").and_then(|v| v.as_bool());
    let ok = match ok {
        Some(o) => o,
        None => {
            return Err(failure(
                "PROTOCOL",
                "The node returned an invalid response envelope.",
            ))
        }
    };
    if !ok {
        return Err(envelope_error(exchange.head.status, &env));
    }
    match env.get("data") {
        Some(d) if !d.is_null() => Ok(d.clone()),
        _ => Err(failure("PROTOCOL", "The node response has no data.")),
    }
}

fn http_error(exchange: &mut Exchange) -> Error {
    let deadline = Instant::now() + Duration::from_secs(10);
    let bytes = http::read_full(&mut exchange.body, deadline, 64 << 10).unwrap_or_default();
    let env = serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null);
    envelope_error(exchange.head.status, &env)
}

/// Preserve only recognized node refusal messages. All other envelopes retain
/// the safe fallback and existing transport retry classification.
fn envelope_error(status: u16, env: &Value) -> Error {
    let detail = &env["error"];
    let code = detail["code"].as_str().unwrap_or("");
    let mut error = classified_error(status, code);
    let Some(message) = detail["message"]
        .as_str()
        .filter(|message| !message.trim().is_empty())
    else {
        return error;
    };
    // A 2xx ok:false uses the same semantics as a structured HTTP refusal.
    let application_failure = (200..300).contains(&status);
    let refusal = (status == 403 || application_failure)
        && (code == "SEND_BLOCKED"
            || (code == "SEND_PREFLIGHT"
                && matches!(
                    detail["reason"].as_str(),
                    Some("group_locked" | "not_member")
                )));
    let upstream_119 = (status == 502 || application_failure)
        && (code == "119"
            || (code == "API_ERROR" && (message == "119" || message.starts_with("119 "))));
    if refusal || upstream_119 {
        error.code = if upstream_119 { "API_ERROR" } else { code }.to_string();
        error.message = message.to_string();
        error.transient = false;
    }
    error
}

fn classified_error(status: u16, code: &str) -> Error {
    let mut e = Error {
        status,
        code: "HTTP".to_string(),
        transient: false,
        message: "The node rejected the request. Check configuration and node permissions."
            .to_string(),
    };
    match status {
        401 => {
            e.code = "UNAUTHORIZED".to_string();
            e.message = "Authentication failed. Re-enter the node token.".to_string();
        }
        403 => {
            e.code = "FORBIDDEN".to_string();
            e.message =
                "The node denied this operation. Ask the node owner to check permissions and scope."
                    .to_string();
        }
        501 => {
            e.code = "NOT_SUPPORTED".to_string();
            e.message = "This node does not support the requested operation.".to_string();
        }
        _ => {
            if (500..=599).contains(&status) {
                e.transient = true;
                e.code = "NODE_UNAVAILABLE".to_string();
                e.message =
                    "The node is temporarily unavailable. Try again with the same operation key."
                        .to_string();
            }
        }
    }
    // Only these fixed public codes may override the generic category.
    match code {
        "SEND_BLOCKED" => {
            e.code = code.to_string();
            e.transient = false;
            e.message = "The node's sending policy blocked this reply.".to_string();
        }
        "NO_SESSION" => {
            e.code = code.to_string();
            e.transient = false;
            e.message = "The sending account is not signed in on the node.".to_string();
        }
        "SCOPE" => {
            e.code = code.to_string();
            e.transient = false;
            e.message = "This conversation is outside the token's allowed scope.".to_string();
        }
        "OPERATOR_DISABLED" => {
            e.code = code.to_string();
            e.transient = false;
            e.message = "This token's operator has been disabled.".to_string();
        }
        "NOT_SUPPORTED" => {
            e.code = code.to_string();
            e.transient = false;
            e.message = "This node does not support the requested operation.".to_string();
        }
        "ACCOUNT_NOT_FOUND" => {
            e.code = code.to_string();
            e.transient = false;
            e.message = "The sending account no longer exists on the node.".to_string();
        }
        _ => {}
    }
    e
}

pub fn valid_token(token: &str) -> bool {
    !token.is_empty() && token.bytes().all(|c| (33..=126).contains(&c))
}

pub fn hash_fields(fields: &[&str]) -> String {
    let mut h = Sha256::new();
    for f in fields {
        h.update((f.len() as u64).to_be_bytes());
        h.update(f.as_bytes());
    }
    let digest = h.finalize();
    let mut out = String::with_capacity(64);
    for b in digest {
        out.push_str(&format!("{:02x}", b));
    }
    out
}

pub(crate) struct ParsedUrl {
    base: http::Base,
    normalized: String,
}

/// Port of the Go build's validateURL: HTTPS by default; HTTP only for
/// loopback, or for private/link-local/Tailscale IP literals when the
/// user explicitly trusts private HTTP. Credentials, query and
/// fragment are always rejected.
pub(crate) fn validate_url(raw: &str, trust: bool) -> Result<ParsedUrl, Error> {
    let bad = || {
        failure(
            "CONFIG",
            "Use an HTTPS node URL, loopback HTTP, or explicitly trusted private HTTP; omit credentials, query and fragment.",
        )
    };
    if raw.contains('#') || raw.contains('?') {
        return Err(bad());
    }
    let (scheme_raw, rest) = match raw.split_once("://") {
        Some(p) => p,
        None => return Err(bad()),
    };
    let scheme = scheme_raw.to_lowercase();
    if scheme != "https" && scheme != "http" {
        return Err(bad());
    }
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, ""),
    };
    if authority.is_empty() || authority.contains('@') {
        return Err(bad());
    }
    // Split host and port (bracketed IPv6 supported).
    let mut bracketed = false;
    let (host_raw, port_raw): (&str, &str) = if let Some(stripped) = authority.strip_prefix('[') {
        bracketed = true;
        match stripped.find(']') {
            Some(end) => {
                let after = &stripped[end + 1..];
                if after.is_empty() {
                    (&stripped[..end], "")
                } else if let Some(p) = after.strip_prefix(':') {
                    (&stripped[..end], p)
                } else {
                    return Err(bad());
                }
            }
            None => return Err(bad()),
        }
    } else {
        match authority.split_once(':') {
            Some((h, p)) => (h, p),
            None => (authority, ""),
        }
    };
    let host = host_raw.to_lowercase();
    if host.is_empty()
        || (!bracketed && host.contains(':'))
        || host
            .chars()
            .any(|c| c == '\\' || c == ' ' || c == '\t' || c == '\r' || c == '\n')
    {
        return Err(bad());
    }
    let port: u16 = if port_raw.is_empty() {
        if scheme == "https" {
            443
        } else {
            80
        }
    } else {
        if !port_raw.bytes().all(|c| c.is_ascii_digit()) {
            return Err(bad());
        }
        match port_raw.parse::<u32>() {
            Ok(p) if p <= 65535 => p as u16,
            _ => return Err(bad()),
        }
    };
    let ip: Option<std::net::IpAddr> = host.parse().ok();
    let loopback =
        host == "localhost" || host == "localhost." || ip.map(|i| i.is_loopback()).unwrap_or(false);
    let private = ip
        .map(|i| is_private_ip(i) || is_link_local(i) || is_tailscale(i))
        .unwrap_or(false);
    if scheme == "http" && !loopback && !(trust && private) {
        return Err(bad());
    }
    if path.contains('\\') {
        return Err(bad());
    }
    let mut norm_path = path.trim_end_matches('/').to_string();
    norm_path.push('/');
    let authority_norm = authority.to_lowercase();
    let normalized = format!("{}://{}{}", scheme, authority_norm, norm_path);
    Ok(ParsedUrl {
        base: http::Base {
            tls: scheme == "https",
            authority: authority_norm,
            host,
            port,
            path_prefix: norm_path,
        },
        normalized,
    })
}

fn is_private_ip(ip: std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(v4) => v4.is_private(),
        std::net::IpAddr::V6(v6) => {
            // fc00::/7 unique-local (Go netip IsPrivate for v6).
            (v6.segments()[0] & 0xfe00) == 0xfc00
        }
    }
}

fn is_link_local(ip: std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(v4) => v4.is_link_local(),
        std::net::IpAddr::V6(v6) => v6.is_unicast_link_local(),
    }
}

fn is_tailscale(ip: std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(v4) => {
            let o = v4.octets();
            o[0] == 100 && (o[1] & 0xc0) == 0x40
        }
        std::net::IpAddr::V6(_) => false,
    }
}

/// Go url.Values.Encode: keys sorted, QueryEscape semantics (space
/// becomes '+', everything outside [A-Za-z0-9-_.~] is %XX).
pub fn encode_query(pairs: &[(&str, &str)]) -> String {
    let mut sorted: Vec<(&str, &str)> = pairs.to_vec();
    sorted.sort_by(|a, b| a.0.cmp(b.0));
    let mut out = String::new();
    for (i, (k, v)) in sorted.iter().enumerate() {
        if i > 0 {
            out.push('&');
        }
        out.push_str(&query_escape(k));
        out.push('=');
        out.push_str(&query_escape(v));
    }
    out
}

fn query_escape(s: &str) -> String {
    let mut out = String::new();
    for &b in s.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

/// Go url.PathEscape for one segment: '/' and everything outside the
/// segment set is %XX; sub-delims plus `:@` stay literal.
pub fn path_escape_segment(s: &str) -> String {
    let mut out = String::new();
    for &b in s.as_bytes() {
        let keep = matches!(b, b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9'
            | b'-' | b'.' | b'_' | b'~'
            | b'$' | b'&' | b'+' | b',' | b':' | b';' | b'=' | b'?' | b'@');
        if keep {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

/// Durable state access for tests and diagnostics.
pub fn load_state_for_test(path: &Path, token: &str) -> Result<DurableState, Error> {
    state::load_state(path, token)
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod github_tests;

#[cfg(test)]
mod reconnect_regression {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::atomic::AtomicUsize;

    const MANIFEST: &str = r#"{"ok":true,"data":{"format":"zrust-bus-manifest/1","contracts":{"envelope":1,"cursor":"packaged/1"},"verdict":"fit"}}"#;

    struct Node {
        url: String,
        calls: Arc<AtomicUsize>,
        stop: Arc<AtomicBool>,
        worker: Option<std::thread::JoinHandle<()>>,
    }

    impl Node {
        fn new(
            reply: impl Fn(usize) -> (u16, &'static str, &'static str) + Send + 'static,
        ) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            listener.set_nonblocking(true).unwrap();
            let url = format!("http://{}", listener.local_addr().unwrap());
            let calls = Arc::new(AtomicUsize::new(0));
            let stop = Arc::new(AtomicBool::new(false));
            let (count, done) = (calls.clone(), stop.clone());
            let worker = std::thread::spawn(move || {
                while !done.load(Ordering::SeqCst) {
                    match listener.accept() {
                        Ok((mut stream, _)) => {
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
                            let (status, kind, body) = reply(count.fetch_add(1, Ordering::SeqCst));
                            let _ = write!(stream, "HTTP/1.1 {status} Test\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            std::thread::sleep(Duration::from_millis(1));
                        }
                        Err(e) => panic!("test listener: {e}"),
                    }
                }
            });
            Self {
                url,
                calls,
                stop,
                worker: Some(worker),
            }
        }
    }

    impl Drop for Node {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::SeqCst);
            self.worker.take().unwrap().join().unwrap();
        }
    }

    fn session(node: &Node) -> Session {
        let dir = std::env::temp_dir().join(format!(
            "rb-b-{}-{}",
            std::process::id(),
            node.url.rsplit(':').next().unwrap()
        ));
        let s = Session::new(
            Options {
                node_url: node.url.clone(),
                token: "synthetic-rb-b-token".into(),
                ..Options::default()
            },
            &dir,
        )
        .unwrap();
        *s.wait_fn.lock().unwrap() = Box::new(|_, _| Ok(()));
        *s.jitter_fn.lock().unwrap() = Box::new(|d| d);
        s
    }

    #[test]
    fn preflight_recovers_after_twelve_transient_failures() {
        let node = Node::new(|n| match n {
            0..=11 => (503, "application/json", "{}"),
            12 => (200, "application/json", MANIFEST),
            _ => (200, "text/event-stream", ""),
        });
        let s = session(&node);
        s.run(
            &mut |_| Ok(()),
            Some(&|status| {
                if status == STATUS_CONNECTED {
                    s.cancel_run();
                }
            }),
            None,
            None,
        )
        .unwrap();
        assert_eq!(node.calls.load(Ordering::SeqCst), 14);
    }

    #[test]
    fn receive_recovers_after_twelve_transient_failures() {
        let node = Node::new(|n| match n {
            0 => (200, "application/json", MANIFEST),
            1..=12 => (503, "application/json", "{}"),
            _ => (200, "text/event-stream", ""),
        });
        let s = session(&node);
        s.run(
            &mut |_| Ok(()),
            Some(&|status| {
                if status == STATUS_CONNECTED {
                    s.cancel_run();
                }
            }),
            None,
            None,
        )
        .unwrap();
        assert_eq!(node.calls.load(Ordering::SeqCst), 14);
    }

    /// Poll fixture: chunked SSE kept open with keepalives, manifest
    /// served from a switchable body (or 503 when `manifest_503` is set).
    /// Counts SSE connections, manifest GETs, and detects a client-closed
    /// SSE stream.
    struct PollNode {
        url: String,
        manifest: Arc<Mutex<String>>,
        manifest_503: Arc<AtomicBool>,
        manifest_503_hits: Arc<AtomicUsize>,
        manifest_hits: Arc<AtomicUsize>,
        sse_conns: Arc<AtomicUsize>,
        sse_closed: Arc<AtomicBool>,
        stop: Arc<AtomicBool>,
        worker: Option<std::thread::JoinHandle<()>>,
    }

    impl PollNode {
        fn new(manifest: &str) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            listener.set_nonblocking(true).unwrap();
            let url = format!("http://{}", listener.local_addr().unwrap());
            let manifest = Arc::new(Mutex::new(manifest.to_string()));
            let manifest_503 = Arc::new(AtomicBool::new(false));
            let manifest_503_hits = Arc::new(AtomicUsize::new(0));
            let manifest_hits = Arc::new(AtomicUsize::new(0));
            let sse_conns = Arc::new(AtomicUsize::new(0));
            let sse_closed = Arc::new(AtomicBool::new(false));
            let stop = Arc::new(AtomicBool::new(false));
            let (m, m503, fhits, hits, conns, closed, done) = (
                manifest.clone(),
                manifest_503.clone(),
                manifest_503_hits.clone(),
                manifest_hits.clone(),
                sse_conns.clone(),
                sse_closed.clone(),
                stop.clone(),
            );
            let worker = std::thread::spawn(move || {
                while !done.load(Ordering::SeqCst) {
                    match listener.accept() {
                        Ok((mut stream, _)) => {
                            let (m, m503, fhits, hits, conns, closed, done) = (
                                m.clone(),
                                m503.clone(),
                                fhits.clone(),
                                hits.clone(),
                                conns.clone(),
                                closed.clone(),
                                done.clone(),
                            );
                            std::thread::spawn(move || {
                                let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                                let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
                                let mut request = Vec::new();
                                let mut byte = [0u8; 1];
                                while !request.ends_with(b"\r\n\r\n") {
                                    match stream.read(&mut byte) {
                                        Ok(0) | Err(_) => return,
                                        Ok(_) => request.push(byte[0]),
                                    }
                                }
                                let text = String::from_utf8_lossy(&request);
                                let path = text
                                    .lines()
                                    .next()
                                    .unwrap_or("")
                                    .split(' ')
                                    .nth(1)
                                    .unwrap_or("")
                                    .to_string();
                                if path.ends_with("/v1/bus/status") {
                                    hits.fetch_add(1, Ordering::SeqCst);
                                    let (status, body) = if m503.load(Ordering::SeqCst) {
                                        fhits.fetch_add(1, Ordering::SeqCst);
                                        (503u16, "{}".to_string())
                                    } else {
                                        (200u16, m.lock().unwrap().clone())
                                    };
                                    let _ = write!(
                                        stream,
                                        "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                                        body.len()
                                    );
                                    return;
                                }
                                if path.contains("/v1/events") {
                                    conns.fetch_add(1, Ordering::SeqCst);
                                    let head = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked\r\n\r\n";
                                    if stream.write_all(head.as_bytes()).is_err() {
                                        closed.store(true, Ordering::SeqCst);
                                        return;
                                    }
                                    while !done.load(Ordering::SeqCst) {
                                        let ping = b": ping\n\n";
                                        let chunk = format!("{:x}\r\n", ping.len());
                                        if stream.write_all(chunk.as_bytes()).is_err()
                                            || stream.write_all(ping).is_err()
                                            || stream.write_all(b"\r\n").is_err()
                                            || stream.flush().is_err()
                                        {
                                            closed.store(true, Ordering::SeqCst);
                                            return;
                                        }
                                        std::thread::sleep(Duration::from_millis(5));
                                    }
                                    closed.store(true, Ordering::SeqCst);
                                }
                            });
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            std::thread::sleep(Duration::from_millis(1));
                        }
                        Err(_) => break,
                    }
                }
            });
            Self {
                url,
                manifest,
                manifest_503,
                manifest_503_hits,
                manifest_hits,
                sse_conns,
                sse_closed,
                stop,
                worker: Some(worker),
            }
        }
    }

    impl Drop for PollNode {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::SeqCst);
            self.worker.take().unwrap().join().unwrap();
        }
    }

    const SATELLITE_WARN: &str = r#"[{"check":"satellite_in_sync","status":"fail","satellite":"media-vault","detail":"lag 1798577 bytes"}]"#;
    const ENVELOPE_FAIL: &str = r#"[{"check":"envelope_supported","status":"fail","detail":"envelope v1 unreadable"}]"#;

    fn manifest_with(verdict: &str, fitness_json: &str) -> String {
        format!(
            r#"{{"ok":true,"data":{{"format":"zrust-bus-manifest/1","contracts":{{"envelope":1,"cursor":"packaged/1"}},"verdict":"{verdict}","fitness":{fitness_json}}}}}"#
        )
    }

    fn poll_session(node: &PollNode, poll_ms: u64) -> Session {
        let dir = std::env::temp_dir().join(format!(
            "rb-b-poll-{}-{}",
            std::process::id(),
            node.url.rsplit(':').next().unwrap()
        ));
        let mut s = Session::new(
            Options {
                node_url: node.url.clone(),
                token: "synthetic-rb-b-token".into(),
                ..Options::default()
            },
            &dir,
        )
        .unwrap();
        s.warning_poll_interval = Duration::from_millis(poll_ms);
        *s.jitter_fn.lock().unwrap() = Box::new(|d| d);
        s
    }

    /// Wait (bounded) until `cond` is true; returns whether it became true.
    fn wait_until(mut cond: impl FnMut() -> bool) -> bool {
        for _ in 0..400 {
            if cond() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        false
    }

    #[test]
    fn blocked_preflight_auth_and_contract_retry_with_backoff() {
        for status in [401u16, 200] {
            let node = Node::new(move |_| (status, "application/json", r#"{"ok":true,"data":{}}"#));
            let s = Arc::new(session(&node));
            let waits: Arc<Mutex<Vec<Duration>>> = Arc::new(Mutex::new(Vec::new()));
            let ws = waits.clone();
            *s.wait_fn.lock().unwrap() = Box::new(move |_: &AtomicBool, d: Duration| {
                ws.lock().unwrap().push(d);
                Ok(())
            });
            let statuses: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
            let st = statuses.clone();
            let sc = s.clone();
            let on_status = move |v: &str| {
                st.lock().unwrap().push(v.to_string());
                sc.cancel_run();
            };
            s.run(&mut |_| Ok(()), Some(&on_status), None, None).unwrap();
            assert_eq!(node.calls.load(Ordering::SeqCst), 1, "one attempt, no SSE");
            assert_eq!(statuses.lock().unwrap().len(), 1, "blocked status reported");
            let want = if status == 401 { 60 } else { 5 };
            assert_eq!(
                *waits.lock().unwrap(),
                vec![Duration::from_secs(want)],
                "status {status}: blocked backoff"
            );
        }
    }

    #[test]
    fn blocked_receive_auth_retries_at_60s() {
        let node = Node::new(|n| {
            if n == 0 {
                (200, "application/json", MANIFEST)
            } else {
                (403, "application/json", "{}")
            }
        });
        let s = Arc::new(session(&node));
        let waits: Arc<Mutex<Vec<Duration>>> = Arc::new(Mutex::new(Vec::new()));
        let ws = waits.clone();
        *s.wait_fn.lock().unwrap() = Box::new(move |_: &AtomicBool, d: Duration| {
            ws.lock().unwrap().push(d);
            Ok(())
        });
        let statuses: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let st = statuses.clone();
        let sc = s.clone();
        let on_status = move |v: &str| {
            st.lock().unwrap().push(v.to_string());
            if v.contains("denied") {
                sc.cancel_run();
            }
        };
        s.run(&mut |_| Ok(()), Some(&on_status), None, None).unwrap();
        assert_eq!(node.calls.load(Ordering::SeqCst), 2, "manifest + events");
        assert!(
            statuses.lock().unwrap().iter().any(|v| v.contains("denied")),
            "blocked status: {:?}",
            statuses.lock().unwrap()
        );
        assert_eq!(*waits.lock().unwrap(), vec![Duration::from_secs(60)]);
    }

    #[test]
    fn wait_blocked_jitters_and_caps_at_60_but_auth_stays_fixed_60() {
        let node = Node::new(|_| unreachable!());
        let s = session(&node);
        let waits: Arc<Mutex<Vec<Duration>>> = Arc::new(Mutex::new(Vec::new()));
        let ws = waits.clone();
        *s.wait_fn.lock().unwrap() = Box::new(move |_: &AtomicBool, d: Duration| {
            ws.lock().unwrap().push(d);
            Ok(())
        });
        *s.jitter_fn.lock().unwrap() = Box::new(|d| d + d / 4);
        let mut attempts = 0u32;
        for _ in 0..6 {
            s.wait_blocked(&mut attempts, false).unwrap();
        }
        let expected: Vec<u64> = vec![6250, 18750, 37500, 60000, 60000, 60000];
        assert_eq!(
            *waits.lock().unwrap(),
            expected.into_iter().map(Duration::from_millis).collect::<Vec<_>>()
        );
        let mut auth_attempts = 0u32;
        for _ in 0..3 {
            s.wait_blocked(&mut auth_attempts, true).unwrap();
        }
        assert_eq!(
            waits.lock().unwrap()[6..],
            [Duration::from_secs(60); 3],
            "auth refusals keep the fixed 60s retry"
        );
    }

    #[test]
    fn auth_blocked_retry_rereads_env_and_restarts_on_new_token() {
        let node = Node::new(|_| (401, "application/json", r#"{"ok":false,"error":{"code":"UNAUTHORIZED","message":"no"}}"#));
        let dir = std::env::temp_dir().join(format!("rb-b-env-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let env = dir.join(".env");
        std::fs::write(&env, "ZRUST_NOTIFY_TOKEN=synthetic-rb-b-token\n").unwrap();
        let mut s = session(&node);
        s.set_env_path(Some(env.clone()));
        let s = Arc::new(s);
        let waits: Arc<Mutex<Vec<Duration>>> = Arc::new(Mutex::new(Vec::new()));
        let ws = waits.clone();
        *s.wait_fn.lock().unwrap() = Box::new(move |_: &AtomicBool, d: Duration| {
            ws.lock().unwrap().push(d);
            Ok(())
        });
        let sc = s.clone();
        let on_status = move |_: &str| sc.cancel_run();
        s.run(&mut |_| Ok(()), Some(&on_status), None, None).unwrap();
        assert_eq!(node.calls.load(Ordering::SeqCst), 1);
        assert_eq!(
            *waits.lock().unwrap(),
            vec![Duration::from_secs(60)],
            "unchanged .env token keeps the 60s auth retry"
        );

        // The corrected token in .env is picked up on the next attempt: the
        // run ends with CONFIG_CHANGED so the app reconnects with it.
        std::fs::write(&env, "ZRUST_NOTIFY_TOKEN=fresh-token-from-env\n").unwrap();
        let node2 = Node::new(|_| (401, "application/json", r#"{"ok":false,"error":{"code":"UNAUTHORIZED","message":"no"}}"#));
        let mut s2 = session(&node2);
        s2.set_env_path(Some(env.clone()));
        let err = s2
            .run(&mut |_| Ok(()), None, None, None)
            .expect_err("changed .env token restarts the session");
        assert_eq!(err.code, "CONFIG_CHANGED");
        assert_eq!(node2.calls.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn warning_poll_self_heals_to_fit_without_reopening_sse() {
        let node = Arc::new(PollNode::new(&manifest_with("unfit", SATELLITE_WARN)));
        let s = Arc::new(poll_session(&node, 15));
        let logs: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let lg = logs.clone();
        *s.log_fn.lock().unwrap() = Box::new(move |line: &str| lg.lock().unwrap().push(line.to_string()));
        let waits: Arc<Mutex<Vec<Duration>>> = Arc::new(Mutex::new(Vec::new()));
        let ws = waits.clone();
        *s.wait_fn.lock().unwrap() = Box::new(move |_: &AtomicBool, d: Duration| {
            ws.lock().unwrap().push(d);
            Ok(())
        });
        let statuses: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let st = statuses.clone();
        let sc = s.clone();
        let on_status = move |v: &str| {
            st.lock().unwrap().push(v.to_string());
            if v == STATUS_CONNECTED {
                sc.cancel_run();
            }
        };
        let mn = node.manifest.clone();
        let conns = node.sse_conns.clone();
        let flipper = std::thread::spawn(move || {
            assert!(wait_until(|| conns.load(Ordering::SeqCst) > 0), "SSE must open");
            std::thread::sleep(Duration::from_millis(25));
            *mn.lock().unwrap() = MANIFEST.to_string();
        });
        s.run(&mut |_| Ok(()), Some(&on_status), None, None).unwrap();
        flipper.join().unwrap();
        assert_eq!(
            node.sse_conns.load(Ordering::SeqCst),
            1,
            "self-heal must not open a new SSE stream"
        );
        assert!(node.manifest_hits.load(Ordering::SeqCst) >= 2, "60s poll ran");
        let got = statuses.lock().unwrap().clone();
        let joined = got.join(" | ");
        assert!(joined.contains("satellite_in_sync"), "{joined}");
        assert!(joined.contains("media-vault"), "{joined}");
        assert_eq!(
            got.last().map(String::as_str),
            Some(STATUS_CONNECTED),
            "final status is the plain connected state (self-healed): {joined}"
        );
        let logs = logs.lock().unwrap().join("\n");
        assert!(logs.contains("tự xanh"), "one self-heal log line: {logs}");
        assert!(waits.lock().unwrap().is_empty(), "no reconnect backoff on self-heal");
    }

    #[test]
    fn warning_poll_blocking_closes_sse_and_backs_off_five_seconds() {
        let node = Arc::new(PollNode::new(&manifest_with("unfit", SATELLITE_WARN)));
        let s = Arc::new(poll_session(&node, 15));
        let waits: Arc<Mutex<Vec<Duration>>> = Arc::new(Mutex::new(Vec::new()));
        let ws = waits.clone();
        *s.wait_fn.lock().unwrap() = Box::new(move |_: &AtomicBool, d: Duration| {
            ws.lock().unwrap().push(d);
            Ok(())
        });
        let statuses: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let st = statuses.clone();
        let sc = s.clone();
        let on_status = move |v: &str| {
            st.lock().unwrap().push(v.to_string());
            if v.contains("envelope_supported") {
                sc.cancel_run();
            }
        };
        let mn = node.manifest.clone();
        let conns = node.sse_conns.clone();
        let flipper = std::thread::spawn(move || {
            assert!(wait_until(|| conns.load(Ordering::SeqCst) > 0), "SSE must open");
            std::thread::sleep(Duration::from_millis(25));
            *mn.lock().unwrap() = manifest_with("unfit", ENVELOPE_FAIL);
        });
        s.run(&mut |_| Ok(()), Some(&on_status), None, None).unwrap();
        flipper.join().unwrap();
        let joined = statuses.lock().unwrap().join(" | ");
        assert!(joined.contains("Blocking"), "blocked status: {joined}");
        assert!(joined.contains("envelope_supported"), "{joined}");
        assert_eq!(
            *waits.lock().unwrap(),
            vec![Duration::from_secs(5)],
            "blocking poll must drop into the blocked backoff"
        );
        assert!(
            wait_until(|| node.sse_closed.load(Ordering::SeqCst)),
            "SSE must be closed when the manifest turns Blocking"
        );
        assert_eq!(node.sse_conns.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn poll_network_failures_keep_state_until_third_then_linkdown() {
        let node = Arc::new(PollNode::new(&manifest_with("unfit", SATELLITE_WARN)));
        let s = Arc::new(poll_session(&node, 15));
        let waits: Arc<Mutex<Vec<Duration>>> = Arc::new(Mutex::new(Vec::new()));
        let ws = waits.clone();
        *s.wait_fn.lock().unwrap() = Box::new(move |_: &AtomicBool, d: Duration| {
            ws.lock().unwrap().push(d);
            Ok(())
        });
        let statuses: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let st = statuses.clone();
        let sc = s.clone();
        let on_status = move |v: &str| {
            st.lock().unwrap().push(v.to_string());
            if v == STATUS_RECONNECTING {
                sc.cancel_run();
            }
        };
        let fail = node.manifest_503.clone();
        let conns = node.sse_conns.clone();
        let flipper = std::thread::spawn(move || {
            assert!(wait_until(|| conns.load(Ordering::SeqCst) > 0), "SSE must open");
            std::thread::sleep(Duration::from_millis(25));
            fail.store(true, Ordering::SeqCst);
        });
        s.run(&mut |_| Ok(()), Some(&on_status), None, None).unwrap();
        flipper.join().unwrap();
        let got = statuses.lock().unwrap().clone();
        assert_eq!(
            got.len(),
            3,
            "1-2 failed polls keep the displayed state (no flicker): {got:?}"
        );
        assert_eq!(got[2], STATUS_RECONNECTING, "3rd failure → LinkDown path: {got:?}");
        assert_eq!(
            node.manifest_503_hits.load(Ordering::SeqCst),
            3,
            "exactly 3 failed polls before the LinkDown path"
        );
        assert_eq!(*s.poll_failures.lock().unwrap(), 3);
        assert_eq!(*waits.lock().unwrap(), vec![Duration::from_secs(1)]);
    }

    #[test]
    fn backoff_caps_jitter_and_saturates_counter() {
        let node = Node::new(|_| unreachable!());
        let s = session(&node);
        let delays = Arc::new(Mutex::new(Vec::new()));
        let seen = delays.clone();
        *s.wait_fn.lock().unwrap() = Box::new(move |_, d| {
            seen.lock().unwrap().push(d);
            Ok(())
        });
        *s.jitter_fn.lock().unwrap() = Box::new(|d| d + d / 4);
        let mut failures = 0;
        for _ in 0..8 {
            s.wait_reconnect(&mut failures, &|_| {}).unwrap();
        }
        let expected = [1250, 2500, 5000, 10000, 20000, 30000, 30000, 30000];
        assert_eq!(*delays.lock().unwrap(), expected.map(Duration::from_millis));
        failures = u32::MAX;
        s.wait_reconnect(&mut failures, &|_| {}).unwrap();
        assert_eq!(failures, u32::MAX);
        assert_eq!(
            *delays.lock().unwrap().last().unwrap(),
            Duration::from_secs(30)
        );
    }
}
