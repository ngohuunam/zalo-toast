//! Attachment file downloads: filename sanitizing, unique destination in
//! Downloads, anonymous HTTPS-only fetch (streamed to a `.part` file, capped,
//! cancellable) and the per-message state machine. No UI, no node credentials,
//! no in-RAM file cache.
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const MAX_FILE_BYTES: u64 = 100 * 1024 * 1024;
pub const FALLBACK_NAME: &str = "tai-lieu";
pub const MAX_NAME_CHARS: usize = 120;
pub const MAX_REDIRECTS: usize = 5;
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
pub const TOTAL_TIMEOUT: Duration = Duration::from_secs(60);
pub const WORKERS: usize = 2;
pub const CANCELLED: &str = "__cancelled__";

static PART_SEQ: AtomicU64 = AtomicU64::new(1);

/// Display name for an attachment: the trimmed title, or a neutral fallback.
pub fn display_name(title: &str) -> String {
    let t = title.trim();
    if t.is_empty() { "tài liệu".to_string() } else { t.to_string() }
}

fn numbered(name: &str, n: u32) -> String {
    match name.rfind('.') {
        Some(idx) if idx > 0 => format!("{} ({n}){}", &name[..idx], &name[idx..]),
        _ => format!("{name} ({n})"),
    }
}

fn truncate_name(name: &str) -> String {
    if name.chars().count() <= MAX_NAME_CHARS {
        return name.to_string();
    }
    let (stem, ext) = match name.rfind('.') {
        Some(idx) if idx > 0 => (&name[..idx], &name[idx..]),
        _ => (name, ""),
    };
    let ext_chars = ext.chars().count();
    let budget = MAX_NAME_CHARS.saturating_sub(ext_chars);
    let stem: String = stem.chars().take(budget).collect();
    let stem = stem.trim_end_matches([' ', '.']);
    if stem.is_empty() {
        FALLBACK_NAME.to_string()
    } else {
        format!("{stem}{ext}")
    }
}

fn is_device_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or("").trim().to_ascii_uppercase();
    let fixed = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL");
    let numbered = stem.len() == 4
        && (stem.starts_with("COM") || stem.starts_with("LPT"))
        && stem.as_bytes()[3].is_ascii_digit()
        && stem.as_bytes()[3] != b'0';
    fixed || numbered
}

/// Strip any directory/drive component, control + Windows-forbidden characters,
/// trailing dots/spaces, device names and over-long names (keeping extension).
pub fn sanitize_filename(title: &str) -> String {
    let mut name = title.rsplit(['/', '\\']).next().unwrap_or("").to_string();
    let bytes = name.as_bytes();
    if bytes.len() >= 2 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic() {
        name = name[2..].to_string();
    }
    let cleaned: String = name
        .chars()
        .filter(|c| !c.is_control())
        .map(|c| {
            if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches(|c: char| c == ' ' || c == '.');
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        return FALLBACK_NAME.to_string();
    }
    let mut name = trimmed.to_string();
    if is_device_name(&name) {
        name = format!("_{name}");
    }
    let name = truncate_name(&name);
    let name = name.trim_end_matches([' ', '.']).to_string();
    if name.is_empty() || name == "." || name == ".." {
        FALLBACK_NAME.to_string()
    } else {
        name
    }
}

/// Reserve a unique destination atomically (`create_new`), trying `name`,
/// `stem (1).ext` … `stem (999).ext`. Never overwrites an existing file.
pub fn create_unique(dir: &Path, name: &str) -> Result<(PathBuf, fs::File), String> {
    for n in 0..=999u32 {
        let candidate = if n == 0 { name.to_string() } else { numbered(name, n) };
        let path = dir.join(&candidate);
        if path.parent() != Some(dir) {
            return Err("Tên file không an toàn.".into());
        }
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => return Ok((path, file)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("Không ghi được file vào Downloads: {e}")),
        }
    }
    Err("Không tìm được tên file trống trong Downloads (đã thử 999 tên).".into())
}

/// Extract the file name from an already-resolved destination path.
pub fn file_name_of(path: &Path) -> String {
    path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| FALLBACK_NAME.to_string())
}

pub fn part_path(dir: &Path, name: &str) -> PathBuf {
    let seq = PART_SEQ.fetch_add(1, Ordering::SeqCst);
    dir.join(format!(".{name}.part-{}-{seq}", std::process::id()))
}

/// Publish the `.part` file under a unique destination. The destination is
/// reserved with `create_new`; if another writer took it in between, the next
/// number is chosen. `fs::rename` replaces the placeholder atomically.
pub fn finalize_part(part: &Path, dir: &Path, name: &str) -> Result<PathBuf, String> {
    let (dest, placeholder) = create_unique(dir, name)?;
    drop(placeholder);
    match fs::rename(part, &dest) {
        Ok(()) => Ok(dest),
        Err(first) => {
            let _ = fs::remove_file(&dest);
            let _ = fs::remove_file(part);
            Err(format!("Không ghi được file vào Downloads: {first}"))
        }
    }
}

pub fn validate_url(raw: &str) -> Result<url::Url, String> {
    if raw.len() > 8192 || raw.chars().any(|c| c.is_whitespace() || c.is_control() || c == '\\') {
        return Err("Địa chỉ tải file không hợp lệ.".into());
    }
    let url = url::Url::parse(raw).map_err(|_| "Địa chỉ tải file không hợp lệ.".to_string())?;
    if url.scheme() != "https"
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
    {
        return Err("File chỉ được tải qua HTTPS, không kèm thông tin đăng nhập.".into());
    }
    Ok(url)
}

pub fn redirect_url(base: &url::Url, location: &str) -> Result<url::Url, String> {
    if location.chars().any(|c| c.is_whitespace() || c.is_control() || c == '\\') {
        return Err("Chuyển hướng tải file không hợp lệ.".into());
    }
    let target = base
        .join(location)
        .map_err(|_| "Chuyển hướng tải file không hợp lệ.".to_string())?;
    validate_url(target.as_str())
}

/// User-facing reason for an HTTP status (Vietnamese, rule 12).
pub fn status_error(status: u16) -> String {
    match status {
        401 | 403 | 404 | 410 => "liên kết hết hạn hoặc không còn truy cập được".into(),
        other => format!("HTTP {other}"),
    }
}

/// Validate a Content-Length header against the cap. Invalid/absent headers are
/// treated as unknown (no progress percent is invented).
pub fn checked_total(header: Option<&str>) -> Result<Option<u64>, String> {
    match header.and_then(|s| s.trim().parse::<u64>().ok()) {
        Some(n) if n > MAX_FILE_BYTES => Err("File vượt giới hạn 100 MiB".into()),
        Some(n) if n > 0 => Ok(Some(n)),
        _ => Ok(None),
    }
}

/// Stream reader → `.part`, enforcing the 100 MiB cap chunk by chunk and
/// checking cancellation before every chunk.
pub fn stream_to_part(
    mut reader: impl Read,
    part: &Path,
    cancel: &AtomicBool,
    mut progress: impl FnMut(u64, Option<u64>),
    total: Option<u64>,
) -> Result<u64, String> {
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(part)
        .map_err(|e| format!("Không ghi được file vào Downloads: {e}"))?;
    let mut buf = [0u8; 64 * 1024];
    let mut received = 0u64;
    loop {
        if cancel.load(Ordering::SeqCst) {
            return Err(CANCELLED.into());
        }
        let n = reader.read(&mut buf).map_err(|e| {
            if e.kind() == std::io::ErrorKind::TimedOut {
                "lỗi mạng hoặc hết thời gian chờ".to_string()
            } else {
                format!("lỗi mạng hoặc hết thời gian chờ ({e})")
            }
        })?;
        if n == 0 {
            break;
        }
        received += n as u64;
        if received > MAX_FILE_BYTES {
            return Err("File vượt giới hạn 100 MiB".into());
        }
        file.write_all(&buf[..n])
            .map_err(|e| format!("Không ghi được file vào Downloads: {e}"))?;
        progress(received, total);
    }
    file.flush()
        .map_err(|e| format!("Không ghi được file vào Downloads: {e}"))?;
    Ok(received)
}

/// Anonymous HTTPS-only fetch into `part`. No Authorization/cookie/node
/// credentials; every redirect hop is re-validated (max 5), Content-Length and
/// the stream are both capped at 100 MiB, connect 10s / total 60s.
pub fn fetch_to_part(
    raw: &str,
    part: &Path,
    cancel: &AtomicBool,
    mut progress: impl FnMut(u64, Option<u64>),
) -> Result<(), String> {
    let mut url = validate_url(raw)?;
    let agent = ureq::AgentBuilder::new()
        .redirects(0)
        .https_only(true)
        .timeout_connect(CONNECT_TIMEOUT)
        .timeout(TOTAL_TIMEOUT)
        .build();
    for hop in 0..=MAX_REDIRECTS {
        if cancel.load(Ordering::SeqCst) {
            return Err(CANCELLED.into());
        }
        let response = match agent
            .get(url.as_str())
            .set("User-Agent", "Mozilla/5.0 ZaloToast")
            .set("Accept", "*/*")
            .call()
        {
            Ok(response) => response,
            Err(ureq::Error::Status(status, _)) => return Err(status_error(status)),
            Err(_) => return Err("lỗi mạng hoặc hết thời gian chờ".into()),
        };
        let status = response.status();
        if matches!(status, 301 | 302 | 303 | 307 | 308) {
            if hop == MAX_REDIRECTS {
                return Err("Quá nhiều chuyển hướng khi tải file.".into());
            }
            let location = response
                .header("Location")
                .ok_or_else(|| "Chuyển hướng tải file thiếu địa chỉ.".to_string())?
                .to_string();
            url = redirect_url(&url, &location)?;
            continue;
        }
        if status != 200 {
            return Err(status_error(status));
        }
        let total = checked_total(response.header("Content-Length"))?;
        progress(0, total);
        stream_to_part(response.into_reader(), part, cancel, &mut progress, total)?;
        return Ok(());
    }
    Err("Quá nhiều chuyển hướng khi tải file.".into())
}

/// Per-message download state. Geometry never changes between states.
#[derive(Clone, Debug, PartialEq)]
pub enum FileDownloadState {
    Idle,
    Loading { received: u64, total: Option<u64> },
    Saved { path: PathBuf },
    Failed { reason: String },
}

impl Default for FileDownloadState {
    fn default() -> Self {
        FileDownloadState::Idle
    }
}

impl FileDownloadState {
    /// Percent only when Content-Length is known; never invented.
    pub fn percent(&self) -> Option<u32> {
        match self {
            FileDownloadState::Loading { received, total: Some(total) } if *total > 0 => {
                Some(((*received).min(*total) * 100 / *total) as u32)
            }
            _ => None,
        }
    }

    pub fn glyph(&self) -> &'static str {
        match self {
            FileDownloadState::Idle => "↓",
            FileDownloadState::Loading { .. } => "…",
            FileDownloadState::Saved { .. } => "✓",
            FileDownloadState::Failed { .. } => "!",
        }
    }

    pub fn tooltip(&self, title: &str) -> String {
        let name = display_name(title);
        match self {
            FileDownloadState::Idle => format!("Tải {name}"),
            FileDownloadState::Loading { total, .. } => match self.percent() {
                Some(p) => format!("Đang tải {name}… {p}%"),
                None => format!("Đang tải {name}…"),
            },
            FileDownloadState::Saved { path } => {
                format!("Đã lưu: {}", path.display())
            }
            FileDownloadState::Failed { reason } => {
                format!("Tải lỗi: {reason}. Bấm để thử lại.")
            }
        }
    }
}

struct Slot {
    state: FileDownloadState,
    cancel: Arc<AtomicBool>,
    /// Reserved destination name (sanitized once at job start).
    dir: PathBuf,
    title: String,
}

struct Job {
    key: String,
    url: String,
    title: String,
    dir: PathBuf,
    cancel: Arc<AtomicBool>,
}

#[derive(Default)]
struct Inner {
    slots: HashMap<String, Slot>,
    queue: VecDeque<Job>,
    active: usize,
}

/// Thread-safe download registry, scoped to the popup UI. Workers never touch
/// the UI; the UI polls `state`, `percent` and paints. At most `WORKERS` (2)
/// jobs run at once; the rest queue. Max one job per key.
#[derive(Clone, Default)]
pub struct FileDownloads {
    inner: Arc<Mutex<Inner>>,
}

impl FileDownloads {
    pub fn state(&self, key: &str) -> FileDownloadState {
        self.inner
            .lock()
            .unwrap()
            .slots
            .get(key)
            .map(|slot| slot.state.clone())
            .unwrap_or_default()
    }

    pub fn is_loading(&self, key: &str) -> bool {
        matches!(self.state(key), FileDownloadState::Loading { .. })
    }

    /// Start a manual download. A Loading/Saved key is a no-op; Failed retries.
    pub fn start(&self, key: String, url: String, title: String, dir: PathBuf) {
        let cancel = Arc::new(AtomicBool::new(false));
        {
            let mut inner = self.inner.lock().unwrap();
            if inner
                .slots
                .get(&key)
                .is_some_and(|s| matches!(s.state, FileDownloadState::Loading { .. } | FileDownloadState::Saved { .. }))
            {
                return;
            }
            inner.slots.insert(
                key.clone(),
                Slot {
                    state: FileDownloadState::Loading { received: 0, total: None },
                    cancel: cancel.clone(),
                    dir: dir.clone(),
                    title: title.clone(),
                },
            );
            inner.queue.push_back(Job { key, url, title, dir, cancel });
        }
        pump(&self.inner);
    }

    /// Direct state injection for restore/tests (e.g. Saved paths, render fixtures).
    pub fn set_state(&self, key: &str, state: FileDownloadState) {
        let mut inner = self.inner.lock().unwrap();
        let cancel = Arc::new(AtomicBool::new(false));
        let slot = inner.slots.entry(key.to_string()).or_insert_with(|| Slot {
            state: FileDownloadState::Idle,
            cancel: cancel.clone(),
            dir: PathBuf::new(),
            title: String::new(),
        });
        slot.state = state;
    }

    /// Record a pre-flight failure (e.g. Downloads folder unavailable).
    pub fn fail(&self, key: &str, reason: &str) {
        let mut inner = self.inner.lock().unwrap();
        inner.slots.insert(
            key.to_string(),
            Slot {
                state: FileDownloadState::Failed { reason: reason.to_string() },
                cancel: Arc::new(AtomicBool::new(false)),
                dir: PathBuf::new(),
                title: String::new(),
            },
        );
    }

    /// Saved file disappeared: drop back to Idle so the user can download again.
    pub fn mark_missing(&self, key: &str) {
        let mut inner = self.inner.lock().unwrap();
        if matches!(inner.slots.get(key).map(|s| &s.state), Some(FileDownloadState::Saved { .. })) {
            inner.slots.remove(key);
        }
    }

    /// Cancel every job whose key is not in `keep` (card dismissed/closed or
    /// app owner changed). Cancelled workers delete their `.part` and never
    /// publish Saved.
    pub fn cancel_except(&self, keep: &HashSet<String>) {
        let mut inner = self.inner.lock().unwrap();
        inner.slots.retain(|key, slot| {
            if keep.contains(key) {
                true
            } else {
                slot.cancel.store(true, Ordering::SeqCst);
                false
            }
        });
        inner.queue.retain(|job| {
            if keep.contains(&job.key) {
                true
            } else {
                job.cancel.store(true, Ordering::SeqCst);
                false
            }
        });
    }

    pub fn cancel_all(&self) {
        self.cancel_except(&HashSet::new());
    }

    /// Number of running worker threads (test/observability).
    pub fn active(&self) -> usize {
        self.inner.lock().unwrap().active
    }
}

fn pump(inner: &Arc<Mutex<Inner>>) {
    let mut spawn = Vec::new();
    {
        let mut g = inner.lock().unwrap();
        while g.active < WORKERS {
            let Some(job) = g.queue.pop_front() else { break };
            g.active += 1;
            spawn.push(job);
        }
    }
    for job in spawn {
        let inner = inner.clone();
        std::thread::spawn(move || run_job(inner, job));
    }
}

fn run_job(inner: Arc<Mutex<Inner>>, job: Job) {
    let name = sanitize_filename(&job.title);
    let part = part_path(&job.dir, &name);
    let outcome: Result<PathBuf, String> = (|| {
        let progress_inner = inner.clone();
        let progress_key = job.key.clone();
        let progress_cancel = job.cancel.clone();
        fetch_to_part(&job.url, &part, &job.cancel, move |received, total| {
            if let Ok(mut g) = progress_inner.lock() {
                if let Some(slot) = g.slots.get_mut(&progress_key) {
                    if Arc::ptr_eq(&slot.cancel, &progress_cancel)
                        && matches!(slot.state, FileDownloadState::Loading { .. })
                    {
                        slot.state = FileDownloadState::Loading { received, total };
                    }
                }
            }
        })?;
        if job.cancel.load(Ordering::SeqCst) {
            return Err(CANCELLED.into());
        }
        finalize_part(&part, &job.dir, &name)
    })();
    if outcome.is_err() {
        let _ = fs::remove_file(&part);
    }
    {
        let mut g = inner.lock().unwrap();
        let same_job = g
            .slots
            .get(&job.key)
            .is_some_and(|slot| Arc::ptr_eq(&slot.cancel, &job.cancel));
        if same_job && !job.cancel.load(Ordering::SeqCst) {
            match outcome {
                Ok(path) => {
                    if let Some(slot) = g.slots.get_mut(&job.key) {
                        slot.state = FileDownloadState::Saved { path };
                    }
                }
                Err(reason) if reason == CANCELLED => {
                    g.slots.remove(&job.key);
                }
                Err(reason) => {
                    if let Some(slot) = g.slots.get_mut(&job.key) {
                        slot.state = FileDownloadState::Failed { reason };
                    }
                }
            }
        }
        g.active = g.active.saturating_sub(1);
    }
    pump(&inner);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;
    use std::time::Instant;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("file-dl-{tag}-{}-{}", std::process::id(), PART_SEQ.fetch_add(1, Ordering::SeqCst)));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn sanitize_strips_paths_traversal_and_bad_chars() {
        assert_eq!(sanitize_filename("../../evil.pdf"), "evil.pdf");
        assert_eq!(sanitize_filename("C:\\Windows\\x.docx"), "x.docx");
        assert_eq!(sanitize_filename("a/b/c.zip"), "c.zip");
        assert_eq!(sanitize_filename("C:evil.pdf"), "evil.pdf");
        assert_eq!(sanitize_filename("a<b>c:d\"e|f?g*h\u{0007}.txt"), "a_b_c_d_e_f_g_h.txt");
        assert_eq!(sanitize_filename(""), "tai-lieu");
        assert_eq!(sanitize_filename("."), "tai-lieu");
        assert_eq!(sanitize_filename(".."), "tai-lieu");
        assert_eq!(sanitize_filename("   ...  "), "tai-lieu");
        assert_eq!(sanitize_filename("Báo cáo cuối năm.pdf"), "Báo cáo cuối năm.pdf");
        assert_eq!(sanitize_filename("file. . "), "file");
    }

    #[test]
    fn sanitize_device_names_and_long_unicode_keep_extension() {
        for (input, want) in [("CON.pdf", "_CON.pdf"), ("NUL", "_NUL"), ("com1.txt", "_com1.txt"), ("LPT9.doc", "_LPT9.doc")] {
            assert_eq!(sanitize_filename(input), want);
        }
        let long = format!("{}.pdf", "Ấ".repeat(200));
        let name = sanitize_filename(&long);
        assert!(name.chars().count() <= MAX_NAME_CHARS, "{}", name.chars().count());
        assert!(name.ends_with(".pdf"));
        let dir = temp_dir("join");
        let path = dir.join(sanitize_filename("../../evil.pdf"));
        assert_eq!(path.parent(), Some(dir.as_path()));
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn unique_target_numbers_collisions_to_999_and_never_overwrites() {
        let dir = temp_dir("unique");
        let (first, f) = create_unique(&dir, "report.pdf").unwrap();
        drop(f);
        fs::write(&first, b"original").unwrap();
        let (second, f2) = create_unique(&dir, "report.pdf").unwrap();
        drop(f2);
        assert_eq!(second.file_name().unwrap(), "report (1).pdf");
        let (third, f3) = create_unique(&dir, "report.pdf").unwrap();
        drop(f3);
        assert_eq!(third.file_name().unwrap(), "report (2).pdf");
        let (noext, f4) = create_unique(&dir, "plain").unwrap();
        drop(f4);
        assert_eq!(noext.file_name().unwrap(), "plain");
        let (noext2, f5) = create_unique(&dir, "plain").unwrap();
        drop(f5);
        assert_eq!(noext2.file_name().unwrap(), "plain (1)");
        assert_eq!(fs::read(&first).unwrap(), b"original");
        // Exhaust to 999 by pre-creating 0..=998 names.
        let dir2 = temp_dir("exhaust");
        fs::write(dir2.join("x.bin"), b"").unwrap();
        for n in 1..=998u32 {
            fs::write(dir2.join(format!("x ({n}).bin")), b"").unwrap();
        }
        let (last, f6) = create_unique(&dir2, "x.bin").unwrap();
        drop(f6);
        assert_eq!(last.file_name().unwrap(), "x (999).bin");
        assert!(create_unique(&dir2, "x.bin").is_err());
        fs::remove_dir_all(dir).ok();
        fs::remove_dir_all(dir2).ok();
    }

    #[test]
    fn part_rename_publishes_and_cleans_up() {
        let dir = temp_dir("part");
        let part = part_path(&dir, "tai-lieu");
        fs::write(&part, b"data").unwrap();
        let dest = finalize_part(&part, &dir, "tai-lieu").unwrap();
        assert!(!part.exists());
        assert_eq!(fs::read(&dest).unwrap(), b"data");
        // A second publish with the same name gets (1).
        let part2 = part_path(&dir, "tai-lieu");
        fs::write(&part2, b"data2").unwrap();
        let dest2 = finalize_part(&part2, &dir, "tai-lieu").unwrap();
        assert_eq!(dest2.file_name().unwrap(), "tai-lieu (1)");
        assert_eq!(fs::read(&dest).unwrap(), b"data");
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn fetch_policy_only_https_and_valid_redirects() {
        assert!(validate_url("https://cdn.test/file.pdf").is_ok());
        for bad in [
            "http://cdn.test/file.pdf",
            "https://user:pw@cdn.test/file.pdf",
            "https://cdn.test/file.pdf#frag",
            "https://cdn.test/a b.pdf",
            "https://cdn.test/a\\b.pdf",
            "ftp://cdn.test/file.pdf",
        ] {
            assert!(validate_url(bad).is_err(), "{bad}");
        }
        assert!(validate_url(&format!("https://cdn.test/{}", "a".repeat(8200))).is_err());
        let base = validate_url("https://cdn.test/dir/a.pdf").unwrap();
        let rel = redirect_url(&base, "/other/b.pdf").unwrap();
        assert_eq!(rel.as_str(), "https://cdn.test/other/b.pdf");
        assert!(redirect_url(&base, "http://cdn.test/x").is_err());
        assert!(redirect_url(&base, "https://user@cdn.test/x").is_err());
        assert!(redirect_url(&base, "//cdn.test/x y").is_err());
    }

    #[test]
    fn fetch_error_mapping_and_progress_only_with_content_length() {
        assert_eq!(status_error(401), "liên kết hết hạn hoặc không còn truy cập được");
        assert_eq!(status_error(404), "liên kết hết hạn hoặc không còn truy cập được");
        assert_eq!(status_error(500), "HTTP 500");
        assert_eq!(checked_total(Some("1048576")).unwrap(), Some(1048576));
        assert_eq!(checked_total(None).unwrap(), None);
        assert_eq!(checked_total(Some("0")).unwrap(), None);
        assert_eq!(checked_total(Some("abc")).unwrap(), None);
        assert_eq!(checked_total(Some(&(MAX_FILE_BYTES + 1).to_string())).unwrap_err(), "File vượt giới hạn 100 MiB");
        let mut state = FileDownloadState::Loading { received: 50, total: Some(200) };
        assert_eq!(state.percent(), Some(25));
        state = FileDownloadState::Loading { received: 50, total: None };
        assert_eq!(state.percent(), None);
        assert!(state.tooltip("a.pdf").contains("Đang tải a.pdf…"));
        assert!(!state.tooltip("a.pdf").contains('%'));
        let idle = FileDownloadState::Idle;
        assert_eq!(idle.glyph(), "↓");
        assert_eq!(FileDownloadState::Failed { reason: "HTTP 500".into() }.glyph(), "!");
        assert_eq!(FileDownloadState::Saved { path: PathBuf::from("C:/D/a.pdf") }.glyph(), "✓");
    }

    #[test]
    fn stream_writes_chunks_reports_progress_and_aborts_over_cap() {
        let dir = temp_dir("stream");
        let part = dir.join(".x.part");
        let cancel = AtomicBool::new(false);
        let mut seen = Vec::new();
        let ok = stream_to_part(&b"hello world"[..], &part, &cancel, |r, t| seen.push((r, t)), Some(11)).unwrap();
        assert_eq!(ok, 11);
        assert_eq!(seen.last(), Some(&(11, Some(11))));
        assert_eq!(fs::read(&part).unwrap(), b"hello world");
        // Over-cap stream: abort and report the cap message.
        let big = std::io::repeat(b'x').take(MAX_FILE_BYTES + 10);
        let err = stream_to_part(big, &part, &cancel, |_, _| {}, None).unwrap_err();
        assert_eq!(err, "File vượt giới hạn 100 MiB");
        fs::remove_file(&part).ok();
        // Cancel before any chunk.
        cancel.store(true, Ordering::SeqCst);
        let err = stream_to_part(&b"abc"[..], &part, &cancel, |_, _| {}, None).unwrap_err();
        assert_eq!(err, CANCELLED);
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn state_machine_start_retry_cancel_and_missing() {
        let downloads = FileDownloads::default();
        let dir = temp_dir("sm");
        let key = "acc|conv|msg|https://cdn.test/a".to_string();
        assert_eq!(downloads.state(&key), FileDownloadState::Idle);
        assert_eq!(downloads.active(), 0);
        downloads.start(key.clone(), "not a url".into(), "Báo cáo.pdf".into(), dir.clone());
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let FileDownloadState::Failed { reason } = downloads.state(&key) {
                assert!(reason.contains("Địa chỉ") || reason.contains("HTTPS"), "{reason}");
                break;
            }
            assert!(Instant::now() < deadline, "download never failed: {:?}", downloads.state(&key));
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(downloads.active(), 0);
        // No leaked .part after failure.
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        // Failed → retry allowed (state becomes Loading then Failed again).
        downloads.start(key.clone(), "not a url".into(), "Báo cáo.pdf".into(), dir.clone());
        downloads.mark_missing(&key);
        // Saved → mark_missing → Idle.
        {
            let mut inner = downloads.inner.lock().unwrap();
            inner.slots.get_mut(&key).unwrap().state = FileDownloadState::Saved { path: dir.join("Báo cáo.pdf") };
        }
        assert_eq!(downloads.state(&key), FileDownloadState::Saved { path: dir.join("Báo cáo.pdf") });
        downloads.mark_missing(&key);
        assert_eq!(downloads.state(&key), FileDownloadState::Idle);
        // Cancel removes queued/running jobs and their state.
        downloads.start(key.clone(), "not a url".into(), "x.pdf".into(), dir.clone());
        downloads.cancel_except(&HashSet::new());
        assert_eq!(downloads.state(&key), FileDownloadState::Idle);
        let deadline = Instant::now() + Duration::from_secs(5);
        while downloads.active() > 0 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(downloads.active(), 0);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn concurrency_is_bounded_and_tooltips_clear() {
        assert_eq!(WORKERS, 2);
        let downloads = FileDownloads::default();
        let dir = temp_dir("conc");
        for i in 0..5 {
            downloads.start(format!("k{i}"), "not a url".into(), format!("f{i}.pdf"), dir.clone());
        }
        let deadline = Instant::now() + Duration::from_secs(5);
        while downloads.active() > 0 && Instant::now() < deadline {
            assert!(downloads.active() <= WORKERS);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(downloads.active(), 0);
        for i in 0..5 {
            assert!(matches!(downloads.state(&format!("k{i}")), FileDownloadState::Failed { .. }));
        }
        let saved = FileDownloadState::Saved { path: PathBuf::from("C:/Users/Nam/Downloads/a.pdf") };
        assert_eq!(saved.tooltip("a.pdf"), "Đã lưu: C:/Users/Nam/Downloads/a.pdf");
        let failed = FileDownloadState::Failed { reason: "HTTP 500".into() };
        assert_eq!(failed.tooltip("a.pdf"), "Tải lỗi: HTTP 500. Bấm để thử lại.");
        assert_eq!(FileDownloadState::Idle.tooltip(""), "Tải tài liệu");
        let _ = AtomicUsize::new(0);
        fs::remove_dir_all(dir).ok();
    }
}
