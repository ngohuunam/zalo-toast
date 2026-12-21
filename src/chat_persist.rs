//! Chặng C — persist local opt-in từng hội thoại dạng JSONL trần.
//!
//! Mặc định RAM-only: không có lệnh nào ở đây tự ghi đĩa; host chỉ gọi
//! [`persist_messages_if_enabled`] và hàm này trả ngay, không tạo thư mục/file
//! khi toggle tắt. Khi bật:
//! `%APPDATA%\zalo-toast\chat\<account>\<conv_id>.jsonl` (ngoài thư mục cài),
//! mỗi dòng một `HistoryMessage` JSON, append + fsync; dòng dở/cuối hỏng bị
//! bỏ qua khi đọc (không hỏng cả file); trần 5000 tin/hội thoại cắt cũ nhất
//! bằng rewrite atomic (file tạm + rename); chỉ metadata + href ảnh/file,
//! không lưu bytes ảnh/file; file quyền user-only (0600 trên Unix, %APPDATA%
//! per-user trên Windows).

use std::collections::BTreeSet;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

use crate::chat_history::HistoryMessage;

/// Trần số tin lưu mỗi hội thoại (SPEC §4): vượt thì cắt cũ nhất.
pub const MAX_MESSAGES_PER_CONV: usize = 5000;
pub const CHAT_DIR_NAME: &str = "zalo-toast";
/// Tooltip đúng nghĩa riêng tư (SPEC §4): lưu văn bản trần, không cloud/telemetry.
pub const SAVE_LOCAL_TOOLTIP: &str =
    "Lưu dạng văn bản trên máy này — không cloud/telemetry";
/// Hộp hỏi khi tắt toggle còn dữ liệu (SPEC §4) — không xóa lén.
pub const DELETE_CONFIRM_TEXT: &str = "Xóa luôn dữ liệu đã lưu?";
pub const DELETE_LABEL: &str = "Xóa";
pub const KEEP_LABEL: &str = "Giữ lại";
pub const DELETE_STORED_LABEL: &str = "Xóa dữ liệu đã lưu";
pub const NO_STORED_TEXT: &str = "Chưa có dữ liệu đã lưu";
pub const NO_STORE_ERROR: &str = "Không xác định được thư mục lưu local (%APPDATA%).";

/// Trạng thái toggle Lưu local theo từng hội thoại, persist trong settings
/// (.env key `ZRUST_NOTIFY_CHAT_SAVE_LOCAL`) để nhớ qua restart/update.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveLocalToggles {
    #[serde(default)]
    enabled: Vec<String>,
}

impl SaveLocalToggles {
    fn key(account: &str, conv: &str) -> String {
        format!("{account}\u{1f}{conv}")
    }

    pub fn is_enabled(&self, account: &str, conv: &str) -> bool {
        let key = Self::key(account, conv);
        self.enabled.iter().any(|k| k == &key)
    }

    pub fn set(&mut self, account: &str, conv: &str, on: bool) {
        let key = Self::key(account, conv);
        self.enabled.retain(|k| k != &key);
        if on {
            self.enabled.push(key);
        }
    }

    pub fn len(&self) -> usize {
        self.enabled.len()
    }

    pub fn is_empty(&self) -> bool {
        self.enabled.is_empty()
    }
}

/// Dung lượng/số tin đã lưu của một hội thoại (hiển thị menu cửa sổ).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StoredStats {
    pub messages: usize,
    pub bytes: u64,
}

pub fn format_bytes(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

pub fn storage_summary(stats: &StoredStats) -> String {
    if stats.messages == 0 {
        NO_STORED_TEXT.to_string()
    } else {
        format!(
            "Đã lưu: {} tin · {}",
            stats.messages,
            format_bytes(stats.bytes)
        )
    }
}

/// Lựa chọn trong hộp hỏi khi tắt toggle: xóa hay giữ file đã lưu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DisableChoice {
    Delete,
    Keep,
}

/// Xóa chỉ khi người dùng chọn Xóa; Giữ lại là no-op tuyệt đối.
pub fn apply_disable_choice(
    store: &ChatStore,
    account: &str,
    conv: &str,
    choice: DisableChoice,
) -> Result<(), String> {
    match choice {
        DisableChoice::Delete => store.delete(account, conv),
        DisableChoice::Keep => Ok(()),
    }
}

/// Store JSONL theo thư mục gốc (`%APPDATA%\zalo-toast\chat`).
#[derive(Clone, Debug)]
pub struct ChatStore {
    root: PathBuf,
}

impl ChatStore {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// `%APPDATA%\zalo-toast\chat`; `ZTOAST_CHAT_DIR` chỉ dùng cho test/headless.
    pub fn default_root() -> Option<PathBuf> {
        if let Some(dir) = std::env::var_os("ZTOAST_CHAT_DIR") {
            if !dir.is_empty() {
                return Some(PathBuf::from(dir));
            }
        }
        std::env::var_os("APPDATA")
            .filter(|v| !v.is_empty())
            .map(|dir| PathBuf::from(dir).join(CHAT_DIR_NAME).join("chat"))
    }

    /// `<root>/<account>/<conv_id>.jsonl`; thành phần lạ được làm sạch để
    /// không thoát khỏi thư mục chat.
    pub fn path(&self, account: &str, conv: &str) -> PathBuf {
        self.root
            .join(sanitize_component(account))
            .join(format!("{}.jsonl", sanitize_component(conv)))
    }

    /// Đọc file hiện có ngay (offline xem được): bỏ qua dòng dở/cuối hỏng,
    /// khử trùng theo khóa dedupe, sắp cũ→mới, giữ tối đa 5000 tin mới nhất.
    pub fn read(&self, account: &str, conv: &str) -> Vec<HistoryMessage> {
        match fs::read(self.path(account, conv)) {
            Ok(bytes) => parse_jsonl_lossy(&bytes),
            Err(_) => Vec::new(),
        }
    }

    /// Số tin hợp lệ + byte file hiện có (0 nếu chưa có file).
    pub fn stats(&self, account: &str, conv: &str) -> StoredStats {
        match fs::read(self.path(account, conv)) {
            Ok(bytes) => {
                let messages = parse_jsonl_lossy(&bytes).len();
                StoredStats {
                    messages,
                    bytes: bytes.len() as u64,
                }
            }
            Err(_) => StoredStats::default(),
        }
    }

    pub fn exists(&self, account: &str, conv: &str) -> bool {
        self.path(account, conv).is_file()
    }

    /// Append tin mới (đã tải + SSE) khử trùng theo msg_id/cli_msg_id.
    /// Đường thường: append từng dòng + sync_data. Khi vượt trần 5000, hoặc
    /// file có dòng hỏng/không kết thúc bằng newline: rewrite atomic (file tạm
    /// cùng thư mục + fsync + rename) để không bao giờ làm hỏng cả file.
    pub fn append(
        &self,
        account: &str,
        conv: &str,
        messages: &[HistoryMessage],
    ) -> Result<StoredStats, String> {
        let path = self.path(account, conv);
        if messages.is_empty() {
            return Ok(self.stats(account, conv));
        }
        let existing_bytes = match fs::read(&path) {
            Ok(bytes) => Some(bytes),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(format!("Không đọc được file lưu local: {e}")),
        };
        let (mut merged, mut corrupt) = match &existing_bytes {
            Some(bytes) => parse_jsonl_with_status(bytes),
            None => (Vec::new(), false),
        };
        let mut new_lines: Vec<String> = Vec::new();
        let mut rewrite = corrupt;
        for m in messages {
            if let Some(key) = m.dedupe_key() {
                if let Some(existing) = merged
                    .iter_mut()
                    .find(|x| x.dedupe_key() == Some(key))
                {
                    // Trùng khóa: cập nhật bản mới (giữ quote cũ nếu bản mới
                    // không có quote, như merge_one của engine RAM).
                    let mut updated = m.clone();
                    if updated.quote.is_none() {
                        updated.quote = existing.quote.clone();
                    }
                    if *existing != updated {
                        *existing = updated;
                        rewrite = true;
                    }
                    continue;
                }
            }
            let line = serde_json::to_string(m)
                .map_err(|e| format!("Không mã hóa được tin để lưu: {e}"))?;
            merged.push(m.clone());
            new_lines.push(line);
        }
        if new_lines.is_empty() && !rewrite && merged.len() <= MAX_MESSAGES_PER_CONV {
            let bytes = existing_bytes.as_ref().map(|b| b.len() as u64).unwrap_or(0);
            return Ok(StoredStats {
                messages: merged.len(),
                bytes,
            });
        }
        ensure_parent(&path)?;
        if merged.len() > MAX_MESSAGES_PER_CONV || rewrite {
            merged.sort_by_key(|m| m.ts);
            let start = merged.len().saturating_sub(MAX_MESSAGES_PER_CONV);
            let kept = &merged[start..];
            let content = encode_jsonl(kept)?;
            atomic_write(&path, content.as_bytes())?;
            return Ok(StoredStats {
                messages: kept.len(),
                bytes: content.len() as u64,
            });
        }
        // Append thuần: mở append/create, quyền 0600 (Unix), ghi trọn dòng + fsync.
        let mut options = OpenOptions::new();
        options.append(true).create(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options
            .open(&path)
            .map_err(|e| format!("Không mở được file lưu local: {e}"))?;
        let mut data = String::new();
        for line in &new_lines {
            data.push_str(line);
            data.push('\n');
        }
        file.write_all(data.as_bytes())
            .map_err(|e| format!("Không ghi được file lưu local: {e}"))?;
        file.sync_data()
            .map_err(|e| format!("Không đồng bộ được file lưu local: {e}"))?;
        drop(file);
        restrict_file(&path);
        let bytes = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        Ok(StoredStats {
            messages: merged.len(),
            bytes,
        })
    }

    pub fn delete(&self, account: &str, conv: &str) -> Result<(), String> {
        let path = self.path(account, conv);
        match fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(format!("Không xóa được dữ liệu đã lưu: {e}")),
        }
    }
}

/// Chỉ ghi đĩa khi toggle của hội thoại đang BẬT. Khi TẮT: trả về ngay,
/// không tạo thư mục/file/cache nào (RAM-only tuyệt đối).
pub fn persist_messages_if_enabled(
    prefs: &SaveLocalToggles,
    store: &ChatStore,
    account: &str,
    conv: &str,
    messages: &[HistoryMessage],
) -> Result<StoredStats, String> {
    if !prefs.is_enabled(account, conv) {
        return Ok(StoredStats::default());
    }
    store.append(account, conv, messages)
}

fn sanitize_component(input: &str) -> String {
    let mut out = String::new();
    for ch in input.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' || ch == '.' {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() || out == "." || out == ".." {
        out = "x".to_string();
    }
    out
}

fn ensure_parent(path: &Path) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| "Đường dẫn lưu local không hợp lệ.".to_string())?;
    fs::create_dir_all(parent).map_err(|e| format!("Không tạo được thư mục lưu local: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(parent, fs::Permissions::from_mode(0o700));
        if let Some(root) = parent.parent() {
            let _ = fs::set_permissions(root, fs::Permissions::from_mode(0o700));
        }
    }
    Ok(())
}

fn restrict_file(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
    }
    #[cfg(not(unix))]
    let _ = path;
}

fn encode_jsonl(messages: &[HistoryMessage]) -> Result<String, String> {
    let mut out = String::new();
    for m in messages {
        let line =
            serde_json::to_string(m).map_err(|e| format!("Không mã hóa được tin để lưu: {e}"))?;
        out.push_str(&line);
        out.push('\n');
    }
    Ok(out)
}

fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let parent = path
        .parent()
        .ok_or_else(|| "Đường dẫn lưu local không hợp lệ.".to_string())?;
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("chat.jsonl");
    let temp = parent.join(format!(
        ".{name}.tmp-{}-{}",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let result = (|| -> Result<(), String> {
        let mut file = options
            .open(&temp)
            .map_err(|e| format!("Không tạo được file tạm lưu local: {e}"))?;
        file.write_all(bytes)
            .map_err(|e| format!("Không ghi được file tạm lưu local: {e}"))?;
        file.sync_all()
            .map_err(|e| format!("Không đồng bộ được file tạm lưu local: {e}"))?;
        drop(file);
        fs::rename(&temp, path)
            .map_err(|e| format!("Không thay được file lưu local: {e}"))?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
        return result;
    }
    restrict_file(path);
    Ok(())
}

/// Đọc JSONL chịu lỗi crash: dòng không parse được (ví dụ dòng dở cuối file)
/// bị bỏ qua, các dòng hợp lệ khác vẫn giữ nguyên. Trả (messages, corrupt).
pub fn parse_jsonl_with_status(bytes: &[u8]) -> (Vec<HistoryMessage>, bool) {
    let text = String::from_utf8_lossy(bytes);
    let mut corrupt = !bytes.is_empty() && !bytes.ends_with(b"\n");
    let mut out: Vec<HistoryMessage> = Vec::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for raw in text.split('\n') {
        let line = raw.trim_end_matches('\r').trim();
        if line.is_empty() {
            continue;
        }
        match serde_json::from_str::<HistoryMessage>(line) {
            Ok(m) => {
                if let Some(key) = m.dedupe_key() {
                    if !seen.insert(key.to_string()) {
                        continue;
                    }
                }
                out.push(m);
            }
            Err(_) => {
                corrupt = true;
            }
        }
    }
    out.sort_by_key(|m| m.ts);
    if out.len() > MAX_MESSAGES_PER_CONV {
        let start = out.len() - MAX_MESSAGES_PER_CONV;
        out.drain(..start);
    }
    (out, corrupt)
}

pub fn parse_jsonl_lossy(bytes: &[u8]) -> Vec<HistoryMessage> {
    parse_jsonl_with_status(bytes).0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat_history::{ChatHistory, ConversationHistory, HistoryMedia, HistoryStatus, Quote};

    struct Temp(PathBuf);
    impl Temp {
        fn new(tag: &str) -> Self {
            static SEQ: AtomicU64 = AtomicU64::new(0);
            let dir = std::env::temp_dir().join(format!(
                "ztoast-chat-persist-{tag}-{}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos(),
                SEQ.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn msg(id: &str, ts: i64, text: &str) -> HistoryMessage {
        HistoryMessage {
            msg_id: id.to_string(),
            cli_msg_id: String::new(),
            ts,
            text: text.to_string(),
            sender_name: "Nhung".to_string(),
            from_uid: "u1".to_string(),
            is_self: false,
            is_group: false,
            msg_type: "text".to_string(),
            media: None,
            deleted: false,
            is_action: false,
            source: "history".to_string(),
            quote: None,
        }
    }

    #[test]
    fn c_append_and_read_back_dedupe_sorted_and_href_metadata_only() {
        let temp = Temp::new("append");
        let store = ChatStore::new(temp.0.join("chat"));
        let mut with_media = msg("m2", 200, "");
        with_media.msg_type = "image".to_string();
        with_media.media = Some(HistoryMedia {
            href: "https://cdn.example/a.jpg".into(),
            thumb: "https://cdn.example/a.thumb.jpg".into(),
            width: 640,
            height: 480,
        });
        let mut quoted = msg("m3", 300, "trả lời");
        quoted.quote = Some(Quote {
            msg_type: Some(1),
            ts: "250".into(),
            content: "nội dung trích".into(),
            ttl: 7,
        });
        store
            .append("acc", "conv1", &[msg("m2", 200, ""), msg("m1", 100, "một")])
            .unwrap();
        store
            .append("acc", "conv1", &[with_media, quoted, msg("m1", 100, "một")])
            .unwrap();
        let path = store.path("acc", "conv1");
        assert_eq!(path, temp.0.join("chat").join("acc").join("conv1.jsonl"));
        let read = store.read("acc", "conv1");
        let ids: Vec<&str> = read.iter().map(|m| m.msg_id.as_str()).collect();
        assert_eq!(ids, vec!["m1", "m2", "m3"], "khử trùng + sắp cũ→mới");
        assert_eq!(read[1].media.as_ref().unwrap().href, "https://cdn.example/a.jpg");
        assert_eq!(read[2].quote.as_ref().unwrap().content, "nội dung trích");
        let raw = fs::read_to_string(&path).unwrap();
        assert!(!raw.contains("JFIF") && !raw.contains("base64"), "chỉ metadata + href, không bytes ảnh");
        assert_eq!(raw.lines().count(), 3, "không nhân đôi dòng khi append trùng");
        let text_before = temp.0.join("chat").join("acc").join("conv1.jsonl");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&text_before).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "file phải user-only 0600");
        }
    }

    #[test]
    fn c_crash_append_truncated_last_line_ignored_then_append_repairs() {
        let temp = Temp::new("crash");
        let store = ChatStore::new(temp.0.join("chat"));
        store.append("acc", "conv", &[msg("m1", 100, "một"), msg("m2", 200, "hai")]).unwrap();
        let path = store.path("acc", "conv");
        // Giả lập crash giữa lúc ghi dòng thứ 3: dòng cụt, thiếu newline/đóng ngoặc.
        let mut raw = fs::read(&path).unwrap();
        raw.extend_from_slice(b"{\"msg_id\":\"m3\",\"ts\":300,\"text\":\"dang do");
        fs::write(&path, raw).unwrap();
        let read = store.read("acc", "conv");
        assert_eq!(read.len(), 2, "dòng dở cuối file bị bỏ qua, 2 dòng trước còn nguyên");
        assert_eq!(read[1].msg_id, "m2");
        let stats = store.stats("acc", "conv");
        assert_eq!(stats.messages, 2);
        // Append tiếp phải sửa file thành các dòng hợp lệ (atomic rewrite), không nối vào dòng cụt.
        let after = store.append("acc", "conv", &[msg("m3", 300, "ba")]).unwrap();
        assert_eq!(after.messages, 3);
        let read2 = store.read("acc", "conv");
        let ids: Vec<&str> = read2.iter().map(|m| m.msg_id.as_str()).collect();
        assert_eq!(ids, vec!["m1", "m2", "m3"]);
        for line in fs::read_to_string(&path).unwrap().lines() {
            assert!(serde_json::from_str::<HistoryMessage>(line).is_ok());
        }
    }

    #[test]
    fn c_cap_5000_trims_oldest_and_keeps_newest() {
        let temp = Temp::new("cap");
        let store = ChatStore::new(temp.0.join("chat"));
        let batch: Vec<HistoryMessage> = (0..MAX_MESSAGES_PER_CONV as i64)
            .map(|i| msg(&format!("m{i}"), i, &format!("tin {i}")))
            .collect();
        let s = store.append("acc", "conv", &batch).unwrap();
        assert_eq!(s.messages, MAX_MESSAGES_PER_CONV);
        let s2 = store
            .append(
                "acc",
                "conv",
                &[msg("n1", 5001, "mới 1"), msg("n2", 5002, "mới 2"), msg("n3", 5003, "mới 3")],
            )
            .unwrap();
        assert_eq!(s2.messages, MAX_MESSAGES_PER_CONV, "trần 5000 tin/hội thoại");
        let read = store.read("acc", "conv");
        assert_eq!(read.len(), MAX_MESSAGES_PER_CONV);
        assert_eq!(read.first().unwrap().msg_id, "m3", "cắt cũ nhất (m0,m1,m2)");
        assert_eq!(read.last().unwrap().msg_id, "n3");
        let raw = fs::read_to_string(store.path("acc", "conv")).unwrap();
        assert_eq!(raw.lines().count(), MAX_MESSAGES_PER_CONV);
    }

    #[test]
    fn c_ram_only_default_creates_no_file_or_dir() {
        let temp = Temp::new("ramonly");
        let root = temp.0.join("chat");
        let store = ChatStore::new(root.clone());
        let prefs = SaveLocalToggles::default();
        assert!(!prefs.is_enabled("acc", "conv"));
        let stats = persist_messages_if_enabled(
            &prefs,
            &store,
            "acc",
            "conv",
            &[msg("m1", 100, "rama only")],
        )
        .unwrap();
        assert_eq!(stats, StoredStats::default());
        assert!(!root.exists(), "toggle tắt: không tạo thư mục/file/cache đĩa nào");
        assert!(!store.exists("acc", "conv"));
    }

    #[test]
    fn c_toggle_off_keep_or_delete_respects_choice() {
        let temp = Temp::new("choice");
        let store = ChatStore::new(temp.0.join("chat"));
        let mut prefs = SaveLocalToggles::default();
        prefs.set("acc", "conv", true);
        assert!(prefs.is_enabled("acc", "conv"));
        persist_messages_if_enabled(
            &prefs,
            &store,
            "acc",
            "conv",
            &[msg("m1", 100, "giữ")],
        )
        .unwrap();
        assert!(store.exists("acc", "conv"));
        // Tắt toggle + chọn Giữ lại: settings đổi nhưng file còn nguyên.
        prefs.set("acc", "conv", false);
        apply_disable_choice(&store, "acc", "conv", DisableChoice::Keep).unwrap();
        assert!(!prefs.is_enabled("acc", "conv"));
        assert!(store.exists("acc", "conv"), "Giữ lại không xóa lén");
        assert_eq!(store.read("acc", "conv").len(), 1);
        // Không ghi thêm khi toggle đã tắt.
        persist_messages_if_enabled(&prefs, &store, "acc", "conv", &[msg("m2", 200, "mới")]).unwrap();
        assert_eq!(store.read("acc", "conv").len(), 1);
        // Chọn Xóa: file bị xóa sạch, stats về 0.
        apply_disable_choice(&store, "acc", "conv", DisableChoice::Delete).unwrap();
        assert!(!store.exists("acc", "conv"));
        assert_eq!(store.stats("acc", "conv"), StoredStats::default());
    }

    #[test]
    fn c_toggle_prefs_roundtrip_json_and_per_conversation() {
        let mut prefs = SaveLocalToggles::default();
        prefs.set("acc", "conv1", true);
        prefs.set("acc", "conv2", true);
        prefs.set("acc", "conv1", false);
        assert!(!prefs.is_enabled("acc", "conv1"));
        assert!(prefs.is_enabled("acc", "conv2"));
        let json = serde_json::to_string(&prefs).unwrap();
        let back: SaveLocalToggles = serde_json::from_str(&json).unwrap();
        assert_eq!(back, prefs);
        let mut p2 = prefs.clone();
        p2.set("acc", "conv2", true);
        assert_eq!(p2.len(), 1, "bật lại không nhân đôi khóa");
    }

    #[test]
    fn c_preload_file_shows_offline_then_fetch_merges_dedupe() {
        // Offline: preload từ file hiện ngay trong ChatHistory.
        let temp = Temp::new("offline");
        let store = ChatStore::new(temp.0.join("chat"));
        store
            .append("acc", "conv", &[msg("m1", 100, "từ file 1"), msg("m2", 200, "từ file 2")])
            .unwrap();
        let history = ChatHistory::new();
        history.preload("acc", "conv", store.read("acc", "conv"));
        let snap = history.snapshot("acc", "conv");
        assert_eq!(snap.messages.len(), 2);
        assert_eq!(snap.status, HistoryStatus::Loaded, "file hiện ngay offline, chưa cần node");
        assert_eq!(snap.messages[0].text, "từ file 1");
        // Fetch bù từ node: trang chứa m2 (trùng) + m3 (mới) → khử trùng msg_id, còn 3 tin.
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let body = r#"{"ok":true,"data":{"messages":[
            {"msg_id":"m3","ts":300,"text":"từ node mới","sender_name":"Nhung","from_uid":"u1","is_self":false,"is_group":false,"msg_type":"text"},
            {"msg_id":"m2","ts":200,"text":"từ node trùng","sender_name":"Nhung","from_uid":"u1","is_self":false,"is_group":false,"msg_type":"text"},
            {"msg_id":"m1","ts":100,"text":"từ node trùng 1","sender_name":"Nhung","from_uid":"u1","is_self":false,"is_group":false,"msg_type":"text"}
        ]}}"#;
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        let join = std::thread::spawn(move || {
            if let Ok((mut s, _)) = listener.accept() {
                use std::io::{Read, Write};
                let mut buf = [0u8; 4096];
                let _ = s.read(&mut buf);
                let _ = s.write_all(resp.as_bytes());
                let _ = s.flush();
            }
        });
        let session = crate::engine::Session::new(
            crate::engine::Options {
                node_url: format!("http://{addr}"),
                token: "synthetic".into(),
                account: "acc".into(),
                thread: String::new(),
                trust_private_http: false,
            client_id: String::new(),
            },
            &temp.0.join("session"),
        )
        .unwrap();
        history.open(&session, "acc", "conv");
        let _ = join.join();
        let snap = history.snapshot("acc", "conv");
        let ids: Vec<&str> = snap.messages.iter().map(|m| m.msg_id.as_str()).collect();
        assert_eq!(ids, vec!["m1", "m2", "m3"], "đọc file trước + fetch bù khử trùng msg_id");
        assert_eq!(snap.messages.len(), 3);
        assert_eq!(snap.status, HistoryStatus::Loaded);
        assert_eq!(snap.messages[2].text, "từ node mới");
    }

    #[test]
    fn c_storage_summary_and_sanitize_path() {
        assert_eq!(storage_summary(&StoredStats::default()), "Chưa có dữ liệu đã lưu");
        assert_eq!(
            storage_summary(&StoredStats {
                messages: 12,
                bytes: 2048
            }),
            "Đã lưu: 12 tin · 2.0 KB"
        );
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(1024 * 1024 * 3), "3.0 MB");
        let store = ChatStore::new(PathBuf::from("/tmp/root"));
        let p = store.path("../acc", "a/b\\c");
        assert!(p.starts_with("/tmp/root"), "không thoát thư mục gốc");
        assert_eq!(p.file_name().unwrap(), "a_b_c.jsonl");
        // ConversationHistory default = RAM-only, không đụng đĩa.
        let _ = ConversationHistory::default();
    }
}
