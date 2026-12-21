//! Explicit, local dotenv persistence. Never reads or mutates process variables.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use sha2::{Digest, Sha256};
use crate::cards::ToastFilter;

const KEYS: [&str; 15] = [
    "ZRUST_NOTIFY_CHANGELOG_SEEN_VERSION",
    "ZRUST_NOTIFY_NODE_URL",
    "ZRUST_NOTIFY_TOKEN",
    "ZRUST_NOTIFY_ACCOUNT_ID",
    "ZRUST_NOTIFY_CONVERSATION_ID",
    "ZRUST_NOTIFY_TRUST_PRIVATE_HTTP",
    "ZRUST_NOTIFY_MONITOR",
    "ZRUST_NOTIFY_PINNED_CONVERSATIONS",
    "ZRUST_NOTIFY_TOAST_FILTER",
    "ZRUST_NOTIFY_CONTACTS_CLOSED",
    "ZRUST_NOTIFY_WINDOW_POSITIONS",
    "ZRUST_NOTIFY_WINDOW_MONITOR",
    "ZRUST_NOTIFY_BUBBLE_POSITIONS",
    "ZRUST_NOTIFY_CHAT_POSITIONS",
    "ZRUST_NOTIFY_CHAT_SAVE_LOCAL",
];

// Deliberately no Debug: credentials must not end up in diagnostics.
#[derive(Clone, PartialEq, Eq)]
pub struct Settings {
    pub changelog_seen_version: String,
    pub node_url: String,
    pub token: String,
    pub account: String,
    pub thread: String,
    pub trust_http: bool,
    pub monitor: String,
    pub pinned_conversations: Vec<String>,
    pub toast_filter: ToastFilter,
    /// True when the user closed the Danh bạ panel explicitly (`×` or tray
    /// toggle). Kept across restarts so the panel does not reopen by itself;
    /// temporary hide (Esc / pointer leave) never writes this.
    pub contacts_closed: bool,
    /// Saved main-window placement per monitor device (logical px); a
    /// missing or corrupt value never discards other settings.
    pub window_positions: crate::winpos::WindowPositions,
    /// Device name of the monitor the main window was last saved on.
    pub window_monitor: String,
    /// Saved Danh bạ bubble positions per monitor device (logical px).
    pub bubble_positions: crate::winpos::BubblePositions,
    /// Saved chat-window rects per monitor device (logical px, atom b1).
    pub chat_positions: crate::chatwindow::ChatPositions,
    /// Toggle Lưu local opt-in từng hội thoại (chặng C), nhớ qua restart/update.
    pub chat_save_local: crate::chat_persist::SaveLocalToggles,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            changelog_seen_version: String::new(),
            node_url: "http://127.0.0.1:8790".to_string(),
            token: String::new(),
            account: String::new(),
            thread: String::new(),
            trust_http: false,
            monitor: String::new(),
            pinned_conversations: Vec::new(),
            toast_filter: ToastFilter::default(),
            contacts_closed: false,
            window_positions: Default::default(),
            window_monitor: String::new(),
            bubble_positions: Default::default(),
            chat_positions: Default::default(),
            chat_save_local: Default::default(),
        }
    }
}

/// Stable for shortcuts and tray startup, independent of the working directory.
pub fn path_for_executable(executable: &Path) -> Option<PathBuf> {
    executable.parent().map(|dir| dir.join(".env"))
}

/// Return a persistent, non-secret SSE identity scoped to this machine's
/// installation and account. The random install seed is stored separately
/// beside `.env`; only its one-way account-scoped digest is sent to the node.
pub fn client_id_for(env_path: &Path, account: &str) -> Result<String, &'static str> {
    let path = env_path.with_file_name(".toast-client-id");
    let seed = match fs::read_to_string(&path) {
        Ok(seed) if valid_client_seed(seed.trim()) => seed.trim().to_string(),
        Ok(_) => return Err("Client identity file is invalid; refusing to replace it."),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let mut file = OpenOptions::new().write(true).create_new(true).open(&path)
                .map_err(|_| "Cannot create the local client identity file.")?;
            // RandomState gets process-local random keys from the standard library.
            // Expand four independently keyed hashes into a persistent 256-bit seed.
            let random = std::collections::hash_map::RandomState::new();
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default().as_nanos();
            let mut seed = String::with_capacity(64);
            for lane in 0u8..4 {
                use std::hash::{BuildHasher, Hasher};
                let mut hasher = random.build_hasher();
                hasher.write(path.as_os_str().to_string_lossy().as_bytes());
                hasher.write_u128(now);
                hasher.write_u32(std::process::id());
                hasher.write_u8(lane);
                seed.push_str(&format!("{:016x}", hasher.finish()));
            }
            use std::io::Write as _;
            file.write_all(seed.as_bytes()).map_err(|_| "Cannot persist client identity.")?;
            file.sync_all().map_err(|_| "Cannot persist client identity.")?;
            seed
        }
        Err(_) => return Err("Cannot read the local client identity file."),
    };
    let mut hash = Sha256::new();
    hash.update(b"zalo-toast-sse-client-v1\0");
    hash.update(seed.trim().as_bytes());
    hash.update(b"\0");
    hash.update(account.as_bytes());
    let digest = hash.finalize();
    Ok(format!("toast-{}", digest.iter().map(|b| format!("{b:02x}")).collect::<String>()))
}

fn valid_client_seed(seed: &str) -> bool {
    seed.len() == 64 && seed.bytes().all(|b| b.is_ascii_hexdigit())
}

fn assignment(line: &str) -> Option<(&str, &str)> {
    let line = line.trim().strip_prefix('\u{feff}').unwrap_or(line.trim());
    let line = line.strip_prefix("export ").unwrap_or(line).trim_start();
    let (key, value) = line.split_once('=')?;
    Some((key.trim(), value.trim()))
}

fn value(raw: &str) -> Result<String, &'static str> {
    let quote = raw.chars().next();
    if quote != Some('"') && quote != Some('\'') {
        let end = raw
            .char_indices()
            .find(|(i, c)| *c == '#' && (*i == 0 || raw[..*i].ends_with(char::is_whitespace)))
            .map(|(i, _)| i)
            .unwrap_or(raw.len());
        return Ok(raw[..end].trim_end().to_string());
    }
    let quote = quote.unwrap();
    let mut chars = raw[1..].char_indices();
    let mut result = String::new();
    while let Some((i, c)) = chars.next() {
        if c == quote {
            let tail = raw[1 + i + c.len_utf8()..].trim_start();
            return if tail.is_empty() || tail.starts_with('#') {
                Ok(result)
            } else {
                Err(".env có giá trị sai định dạng; không nạp hoặc ghi đè.")
            };
        }
        if quote == '"' && c == '\\' {
            result.push(match chars.next().map(|(_, c)| c) {
                Some('n') => '\n',
                Some('r') => '\r',
                Some('t') => '\t',
                Some('\\') => '\\',
                Some('"') => '"',
                Some('$') => '$',
                _ => return Err(".env có escape không hỗ trợ; không nạp hoặc ghi đè."),
            });
        } else {
            result.push(c);
        }
    }
    Err(".env thiếu dấu đóng nháy; không nạp hoặc ghi đè.")
}

fn parse(input: &str) -> Result<Settings, &'static str> {
    let mut settings = Settings::default();
    for line in input.lines() {
        let Some((key, raw)) = assignment(line) else {
            if KEYS.iter().any(|key| {
                let line = line
                    .trim_start()
                    .strip_prefix("export ")
                    .unwrap_or(line.trim_start());
                line.starts_with(key)
                    && line[key.len()..]
                        .chars()
                        .next()
                        .is_none_or(char::is_whitespace)
            }) {
                return Err(".env có dòng cấu hình sai; không nạp hoặc ghi đè.");
            }
            continue;
        };
        if !KEYS.contains(&key) {
            continue;
        }
        let decoded = value(raw)?;
        match key {
            "ZRUST_NOTIFY_CHANGELOG_SEEN_VERSION" => settings.changelog_seen_version = decoded,
            "ZRUST_NOTIFY_NODE_URL" => settings.node_url = decoded,
            "ZRUST_NOTIFY_TOKEN" => settings.token = decoded,
            "ZRUST_NOTIFY_ACCOUNT_ID" => settings.account = decoded,
            "ZRUST_NOTIFY_CONVERSATION_ID" => settings.thread = decoded,
            "ZRUST_NOTIFY_TRUST_PRIVATE_HTTP" => {
                settings.trust_http = match decoded.as_str() {
                    "true" => true,
                    "false" => false,
                    _ => {
                        return Err(".env yêu cầu HTTP là true hoặc false; không nạp hoặc ghi đè.")
                    }
                }
            }
            "ZRUST_NOTIFY_MONITOR" => settings.monitor = decoded,
            "ZRUST_NOTIFY_PINNED_CONVERSATIONS" => settings.pinned_conversations = serde_json::from_str(&decoded)
                .map_err(|_| ".env có cấu hình ghim không hợp lệ; không nạp hoặc ghi đè.")?,
            "ZRUST_NOTIFY_TOAST_FILTER" => settings.toast_filter = serde_json::from_str::<ToastFilter>(&decoded)
                .map_err(|_| ".env có cấu hình lọc không hợp lệ; không nạp hoặc ghi đè.")?
                .from_legacy(),
            "ZRUST_NOTIFY_CONTACTS_CLOSED" => {
                settings.contacts_closed = match decoded.as_str() {
                    "true" => true,
                    "false" => false,
                    _ => return Err(".env yêu cầu trạng thái đóng Danh bạ là true hoặc false; không nạp hoặc ghi đè."),
                }
            }
            "ZRUST_NOTIFY_WINDOW_POSITIONS" => {
                settings.window_positions = serde_json::from_str(&decoded)
                    .map_err(|_| ".env có cấu hình vị trí cửa sổ không hợp lệ; không nạp hoặc ghi đè.")?
            }
            "ZRUST_NOTIFY_WINDOW_MONITOR" => settings.window_monitor = decoded,
            "ZRUST_NOTIFY_BUBBLE_POSITIONS" => {
                settings.bubble_positions = serde_json::from_str(&decoded)
                    .map_err(|_| ".env có cấu hình vị trí bubble không hợp lệ; không nạp hoặc ghi đè.")?
            }
            "ZRUST_NOTIFY_CHAT_POSITIONS" => {
                settings.chat_positions = serde_json::from_str(&decoded)
                    .map_err(|_| ".env có cấu hình vị trí cửa sổ chat không hợp lệ; không nạp hoặc ghi đè.")?
            }
            "ZRUST_NOTIFY_CHAT_SAVE_LOCAL" => {
                settings.chat_save_local = serde_json::from_str(&decoded)
                    .map_err(|_| ".env có cấu hình Lưu local không hợp lệ; không nạp hoặc ghi đè.")?
            }
            _ => unreachable!(),
        }
    }
    Ok(settings)
}

fn read(path: &Path) -> Result<Option<String>, &'static str> {
    match fs::read_to_string(path) {
        Ok(input) => Ok(Some(input)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err("Không đọc được .env (quyền truy cập hoặc UTF-8 không hợp lệ)."),
    }
}

/// Missing files are normal; a corrupt file is never partially applied.
pub fn load(path: &Path) -> Result<Option<Settings>, &'static str> {
    read(path)?.map(|input| parse(&input)).transpose()
}

fn quoted(input: &str) -> String {
    let mut result = String::from("\"");
    for c in input.chars() {
        match c {
            '\\' => result.push_str("\\\\"),
            '"' => result.push_str("\\\""),
            '$' => result.push_str("\\$"),
            '\n' => result.push_str("\\n"),
            '\r' => result.push_str("\\r"),
            '\t' => result.push_str("\\t"),
            _ => result.push(c),
        }
    }
    result.push('"');
    result
}

/// Replace only our keys, preserving all other lines verbatim. Validate
/// first, then write alongside the destination and atomically replace it.
pub fn save(path: &Path, settings: &Settings) -> Result<(), &'static str> {
    let input = read(path)?.unwrap_or_default();
    parse(&input)?;
    let mut output = String::new();
    for line in input.split_inclusive('\n') {
        if !assignment(line).is_some_and(|(key, _)| KEYS.contains(&key)) {
            output.push_str(line);
        }
    }
    if !output.is_empty() && !output.ends_with('\n') {
        output.push('\n');
    }
    let http = settings.trust_http.to_string();
    let contacts_closed = settings.contacts_closed.to_string();
    let pins = serde_json::to_string(&settings.pinned_conversations).map_err(|_| "Không mã hóa được cấu hình ghim.")?;
    let filter = serde_json::to_string(&settings.toast_filter).map_err(|_| "Không mã hóa được cấu hình lọc.")?;
    let window_positions = serde_json::to_string(&settings.window_positions).map_err(|_| "Không mã hóa được vị trí cửa sổ.")?;
    let bubble_positions = serde_json::to_string(&settings.bubble_positions).map_err(|_| "Không mã hóa được vị trí bubble.")?;
    let chat_positions = serde_json::to_string(&settings.chat_positions).map_err(|_| "Không mã hóa được vị trí cửa sổ chat.")?;
    let chat_save_local = serde_json::to_string(&settings.chat_save_local).map_err(|_| "Không mã hóa được cấu hình Lưu local.")?;
    for (key, value) in KEYS.iter().zip([
        settings.changelog_seen_version.as_str(),
        settings.node_url.as_str(),
        settings.token.as_str(),
        settings.account.as_str(),
        settings.thread.as_str(),
        http.as_str(),
        settings.monitor.as_str(),
        pins.as_str(),
        filter.as_str(),
        contacts_closed.as_str(),
        window_positions.as_str(),
        settings.window_monitor.as_str(),
        bubble_positions.as_str(),
        chat_positions.as_str(),
        chat_save_local.as_str(),
    ]) {
        output.push_str(&format!("{}={}\n", key, quoted(value)));
    }

    static SEQ: AtomicU64 = AtomicU64::new(0);
    let name = format!(
        ".env.{}-{}.tmp",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    );
    let temp = path.with_file_name(name);
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options
        .open(&temp)
        .map_err(|_| "Không tạo được file tạm .env; chưa lưu.")?;
    let result = (|| {
        file.write_all(output.as_bytes())?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
        return Err("Không lưu được .env; file cũ được giữ nguyên.");
    }
    Ok(())
}

#[cfg(test)]
mod tests;


