//! Anonymous CDN image loading. No node session, credentials, disk cache or UI I/O.
use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{Cursor, Read};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const MAX_BYTES: usize = 8 * 1024 * 1024;
const MAX_PIXELS: u64 = 16 * 1024 * 1024;
pub const IMAGE_MEMORY_BUDGET_BYTES: usize = 32 * 1024 * 1024;
pub const THUMBNAIL_MAX_EDGE: u32 = 768;
const CACHE_ENTRIES: usize = 64;
const WORKERS: usize = 4;
pub const MANUAL_RETRY: &str = "Đang bận — thử lại";

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum MediaVariant {
    Thumbnail,
    Full,
}

#[derive(Clone, Debug)]
pub enum MediaState {
    Loading,
    Ready { width: u32, height: u32, rgba: Arc<[u8]> },
    Error(String),
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
struct CacheKey {
    url: String,
    variant: MediaVariant,
}

impl CacheKey {
    fn new(url: &str, variant: MediaVariant) -> Self {
        Self { url: url.to_owned(), variant }
    }
}

#[derive(Default)]
struct Owners {
    auto: HashSet<String>,
    manual: HashSet<String>,
    ungated: bool,
}

impl Owners {
    fn allows(&self, owner: &str) -> bool {
        self.manual.contains(owner) || self.auto.contains(owner)
    }
}

#[derive(Default)]
struct Cache {
    entries: HashMap<CacheKey, MediaState>,
    order: VecDeque<CacheKey>,
    queue: VecDeque<CacheKey>,
    // Grants live as long as the pixels (including an oversized viewer image).
    owners: HashMap<CacheKey, Owners>,
    pending: HashSet<CacheKey>,
    // A worker holds its own Arc until completion, so a retry of the same
    // key can never reuse a cancelled request's identity.
    in_flight: HashMap<CacheKey, Arc<()>>,
    active: usize,
    visible: HashSet<CacheKey>,
    viewer: Option<CacheKey>,
    // Only a single over-budget image can be live, owned by the open viewer.
    oversized: Option<MediaState>,
}

/// A bounded, in-memory session cache. Call request only for visible images.
/// Clone shares a session; default creates an isolated session. Poll state on
/// the UI animation tick: workers never touch the UI. Absent keys report Loading.
#[derive(Clone, Default)]
pub struct MediaCache { inner: Arc<Mutex<Cache>> }

impl MediaCache {
    pub fn contains(&self, url: &str) -> bool {
        self.contains_variant(url, MediaVariant::Full)
    }

    pub fn request(&self, url: &str) {
        self.request_variant(url, MediaVariant::Full);
    }

    pub fn request_thumbnail(&self, url: &str) {
        self.request_variant(url, MediaVariant::Thumbnail);
    }

    pub fn request_variant(&self, url: &str, variant: MediaVariant) {
        self.request_inner(url, variant, None);
    }

    /// Check before reusing a URL-keyed bitmap or treating Loading as a live job.
    pub fn is_authorized(&self, url: &str, variant: MediaVariant, owner: &str) -> bool {
        self.inner.lock().unwrap().owners.get(&CacheKey::new(url, variant))
            .is_some_and(|owners| owners.allows(owner))
    }

    /// A manual click grants access for the lifetime of this entry only.
    pub fn request_gated(
        &self, url: &str, variant: MediaVariant, visible: bool, owner: &str,
        auto: bool, manual: bool,
    ) -> MediaState {
        self.request_inner(url, variant, Some((owner, visible && auto, visible && manual)))
    }

    fn request_inner(&self, url: &str, variant: MediaVariant, grant: Option<(&str, bool, bool)>) -> MediaState {
        let mut cache = self.inner.lock().unwrap();
        let key = CacheKey::new(url, variant);
        if let Some((owner, false, false)) = grant {
            if !cache.owners.get(&key).is_some_and(|owners| owners.allows(owner)) {
                return MediaState::Loading;
            }
        }
        let oversized = cache.viewer.as_ref() == Some(&key) && cache.oversized.is_some();
        let existing = oversized || cache.entries.contains_key(&key);
        if !existing && cache.entries.len() >= CACHE_ENTRIES && !evict_one(&mut cache, None) {
            if matches!(grant, Some((_, _, true))) {
                return MediaState::Error(MANUAL_RETRY.into());
            }
            return MediaState::Loading;
        }
        let owners = cache.owners.entry(key.clone()).or_default();
        if let Some((owner, auto, manual)) = grant {
            if auto { owners.auto.insert(owner.to_owned()); }
            if manual { owners.manual.insert(owner.to_owned()); }
        } else {
            owners.ungated = true;
        }
        if oversized { return cache.oversized.clone().unwrap(); }
        if existing {
            touch(&mut cache, &key);
            // Retry a failed entry in place, preserving grants and its single LRU slot.
            if !matches!(grant, Some((_, _, true))) || !matches!(cache.entries[&key], MediaState::Error(_)) {
                return cache.entries[&key].clone();
            }
        } else {
            cache.order.push_back(key.clone());
        }
        if let Err(error) = https_url(url) {
            let state = MediaState::Error(error);
            cache.entries.insert(key, state.clone());
            return state;
        }
        cache.pending.insert(key.clone());
        cache.entries.insert(key.clone(), MediaState::Loading);
        cache.queue.push_back(key.clone());
        if cache.active >= WORKERS { return MediaState::Loading; }
        cache.active += 1;
        let inner = self.inner.clone();
        // Spawn failure must not strand a Loading entry or leak a worker slot.
        if std::thread::Builder::new().name("toast-media".into()).spawn(move || worker(inner)).is_err() {
            cache.active -= 1;
            if cache.active == 0 {
                while let Some(job) = cache.queue.pop_front() {
                    cache.pending.remove(&job);
                    cache.entries.insert(job, MediaState::Error("Không khởi tạo được luồng tải ảnh.".into()));
                }
            }
        }
        cache.entries[&key].clone()
    }

    /// Disabling auto leaves explicit clicks and other conversations intact.
    pub fn cancel_conversation(&self, owner: &str) {
        let mut cache = self.inner.lock().unwrap();
        let abandoned: Vec<_> = cache.owners.iter_mut().filter_map(|(key, owners)| {
            (owners.auto.remove(owner) && owners.auto.is_empty()
                && owners.manual.is_empty() && !owners.ungated).then(|| key.clone())
        }).collect();
        for key in abandoned {
            if cache.pending.contains(&key) { cancel_job(&mut cache, &key); }
        }
    }

    /// Cancel only unfinished thumbnails. Full-size viewer requests have
    /// independent keys even when the card used the same URL as a fallback.
    pub fn cancel_thumbnails(&self, dismissed: &HashSet<String>) {
        if dismissed.is_empty() { return; }
        let mut cache = self.inner.lock().unwrap();
        let cancelled = |key: &CacheKey| {
            key.variant == MediaVariant::Thumbnail && dismissed.contains(&key.url)
        };
        // Dequeue and cancellation serialize on this lock. A job already
        // claimed by a worker loses permission to publish its completion.
        let loading: Vec<_> = cache.entries.iter().filter_map(|(key, state)| {
            (cancelled(key) && matches!(state, MediaState::Loading)).then(|| key.clone())
        }).collect();
        for key in loading {
            cancel_job(&mut cache, &key);
        }
    }

    pub fn state(&self, url: &str) -> MediaState {
        self.state_variant(url, MediaVariant::Full)
    }

    pub fn state_variant(&self, url: &str, variant: MediaVariant) -> MediaState {
        let mut cache = self.inner.lock().unwrap();
        let key = CacheKey::new(url, variant);
        if cache.viewer.as_ref() == Some(&key) {
            if let Some(state) = &cache.oversized { return state.clone(); }
        }
        touch(&mut cache, &key);
        cache.entries.get(&key).cloned().unwrap_or(MediaState::Loading)
    }

    pub fn contains_variant(&self, url: &str, variant: MediaVariant) -> bool {
        let mut cache = self.inner.lock().unwrap();
        let key = CacheKey::new(url, variant);
        let found = cache.entries.contains_key(&key);
        if found { touch(&mut cache, &key); }
        found
    }

    pub fn memory_bytes(&self) -> usize {
        let cache = self.inner.lock().unwrap();
        cache.entries.values().map(|state| match state {
            MediaState::Ready { rgba, .. } => rgba.len(),
            MediaState::Loading | MediaState::Error(_) => 0,
        }).sum()
    }

    pub fn set_viewer(&self, url: Option<&str>) {
        let mut cache = self.inner.lock().unwrap();
        let viewer = url.map(|url| CacheKey::new(url, MediaVariant::Full));
        if cache.viewer != viewer {
            if cache.oversized.take().is_some() {
                if let Some(old) = cache.viewer.take() { cache.owners.remove(&old); }
            }
            cache.viewer = viewer;
        }
    }

    pub fn pin_thumbnail(&self, url: &str) {
        self.inner.lock().unwrap().visible.insert(CacheKey::new(url, MediaVariant::Thumbnail));
    }

    pub fn finish_frame(&self, visible: &HashSet<String>) {
        self.inner.lock().unwrap().visible.retain(|key| visible.contains(&key.url));
    }
}

fn cancel_job(cache: &mut Cache, key: &CacheKey) {
    cache.queue.retain(|queued| queued != key);
    cache.pending.remove(key);
    cache.in_flight.remove(key);
    cache.visible.remove(key);
    remove_key(cache, key);
}

fn touch(cache: &mut Cache, key: &CacheKey) {
    if let Some(index) = cache.order.iter().position(|candidate| candidate == key) {
        let key = cache.order.remove(index).unwrap();
        cache.order.push_back(key);
    }
}

fn remove_key(cache: &mut Cache, key: &CacheKey) -> Option<MediaState> {
    if let Some(index) = cache.order.iter().position(|candidate| candidate == key) {
        cache.order.remove(index);
    }
    if cache.viewer.as_ref() != Some(key) || cache.oversized.is_none() {
        cache.owners.remove(key);
    }
    cache.entries.remove(key)
}

fn evict_one(cache: &mut Cache, protected: Option<&[(&str, MediaVariant)]>) -> bool {
    let Some(index) = cache.order.iter().position(|key| {
        let kept = protected.is_some_and(|keys| keys.iter()
            .any(|(url, variant)| *url == key.url && *variant == key.variant));
        cache.viewer.as_ref() != Some(key) && !cache.visible.contains(key) && !kept && !matches!(cache.entries.get(key), Some(MediaState::Loading))
    }) else { return false; };
    let key = cache.order.remove(index).unwrap();
    cache.owners.remove(&key);
    cache.entries.remove(&key);
    true
}

fn worker(inner: Arc<Mutex<Cache>>) {
    worker_with(inner, fetch_variant);
}

fn worker_with(
    inner: Arc<Mutex<Cache>>,
    fetch: impl Fn(&str, MediaVariant) -> Result<MediaState, String> + std::panic::RefUnwindSafe,
) {
    loop {
        let (key, token) = {
            let mut cache = inner.lock().unwrap();
            match cache.queue.pop_front() {
                Some(key) => {
                    let token = Arc::new(());
                    cache.in_flight.insert(key.clone(), token.clone());
                    (key, token)
                }
                None => { cache.active -= 1; return; }
            }
        };
        let result = std::panic::catch_unwind(|| fetch(&key.url, key.variant))
            .unwrap_or_else(|_| Err("Không giải mã được ảnh.".into()));
        let state = result.unwrap_or_else(MediaState::Error);
        let mut cache = inner.lock().unwrap();
        if cache.in_flight.get(&key).is_some_and(|current| Arc::ptr_eq(current, &token)) {
            cache.in_flight.remove(&key);
            complete(&mut cache, key, state);
        }
    }
}

fn complete(cache: &mut Cache, key: CacheKey, state: MediaState) {
    cache.pending.remove(&key);
    let bytes = match &state { MediaState::Ready { rgba, .. } => rgba.len(), _ => 0 };
    if bytes > IMAGE_MEMORY_BUDGET_BYTES {
        if cache.viewer.as_ref() == Some(&key) {
            cache.oversized = Some(state);
        }
        remove_key(cache, &key);
        return;
    }
    while cache.entries.values().map(|entry| match entry {
        MediaState::Ready { rgba, .. } => rgba.len(), _ => 0,
    }).sum::<usize>() + bytes > IMAGE_MEMORY_BUDGET_BYTES {
        if !evict_one(cache, None) {
            // Keep the current display intact when every candidate is pinned.
            cache.entries.insert(key, MediaState::Error("Không đủ bộ nhớ để hiển thị ảnh.".into()));
            return;
        }
    }
    cache.entries.insert(key, state);
}

fn https_url(raw: &str) -> Result<url::Url, String> {
    // Reject ambiguous raw URLs instead of allowing parser normalization to
    // repair whitespace, backslashes, userinfo or control characters.
    if raw.len() > 8192 || raw.chars().any(|c| c.is_whitespace() || c.is_control() || c == '\\') {
        return Err("Địa chỉ ảnh không hợp lệ.".into());
    }
    let url = url::Url::parse(raw).map_err(|_| "Địa chỉ ảnh không hợp lệ.".to_string())?;
    if url.scheme() != "https" || url.host_str().is_none() || !url.username().is_empty()
        || url.password().is_some() || url.fragment().is_some() {
        return Err("Ảnh chỉ được tải qua HTTPS, không kèm thông tin đăng nhập.".into());
    }
    Ok(url)
}

fn redirect_url(base: &url::Url, location: &str) -> Result<url::Url, String> {
    if location.chars().any(|c| c.is_whitespace() || c.is_control() || c == '\\') {
        return Err("Chuyển hướng ảnh không hợp lệ.".into());
    }
    let target = base.join(location).map_err(|_| "Chuyển hướng ảnh không hợp lệ.")?;
    https_url(target.as_str())
}

#[cfg(test)]
fn fetch(raw: &str) -> Result<MediaState, String> {
    fetch_variant(raw, MediaVariant::Full)
}

fn fetch_variant(raw: &str, variant: MediaVariant) -> Result<MediaState, String> {
    let mut url = https_url(raw)?;
    // Disable automatic redirects: every hop is validated BEFORE any request.
    // This agent has no cookies, proxy auth or node Authorization header.
    let agent = ureq::AgentBuilder::new().redirects(0).https_only(true)
        .timeout(Duration::from_secs(20)).build();
    for hop in 0..=4 {
        let response = match agent.get(url.as_str())
            .set("User-Agent", "Mozilla/5.0 ZaloToast")
            .set("Accept", "image/*").call() {
            Ok(response) => response,
            Err(ureq::Error::Status(401 | 403 | 404 | 410, _)) =>
                return Err("Không tải được ảnh: liên kết hết hạn hoặc không còn truy cập được.".into()),
            Err(ureq::Error::Status(status, _)) => return Err(format!("Không tải được ảnh (HTTP {status}).")),
            Err(_) => return Err("Không tải được ảnh: lỗi mạng hoặc hết thời gian chờ.".into()),
        };
        if matches!(response.status(), 301 | 302 | 303 | 307 | 308) {
            if hop == 4 { return Err("Quá nhiều chuyển hướng khi tải ảnh.".into()); }
            let location = response.header("Location").ok_or("Chuyển hướng ảnh thiếu địa chỉ.")?;
            url = redirect_url(&url, location)?;
            continue;
        }
        if response.status() != 200 {
            return Err(format!("Không tải được ảnh (HTTP {}).", response.status()));
        }
        if response.header("Content-Length").and_then(|s| s.parse::<u64>().ok())
            .is_some_and(|n| n > MAX_BYTES as u64) {
            return Err("Ảnh vượt giới hạn 8 MiB.".into());
        }
        let bytes = read_capped(response.into_reader())?;
        return decode_variant(&bytes, variant);
    }
    unreachable!()
}

fn read_capped(reader: impl Read) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    reader.take((MAX_BYTES + 1) as u64).read_to_end(&mut bytes)
        .map_err(|_| "Kết nối tải ảnh bị gián đoạn.".to_string())?;
    if bytes.len() > MAX_BYTES { return Err("Ảnh vượt giới hạn 8 MiB.".into()); }
    Ok(bytes)
}

fn check_dimensions(width: u32, height: u32) -> Result<(), String> {
    if width == 0 || height == 0 || u64::from(width) * u64::from(height) > MAX_PIXELS {
        return Err("Kích thước ảnh vượt giới hạn 16 triệu điểm ảnh.".into());
    }
    Ok(())
}

#[cfg(test)]
fn decode(bytes: &[u8]) -> Result<MediaState, String> {
    decode_variant(bytes, MediaVariant::Full)
}

fn decode_variant(bytes: &[u8], variant: MediaVariant) -> Result<MediaState, String> {
    let reader = image::ImageReader::new(Cursor::new(bytes)).with_guessed_format()
        .map_err(|_| "Định dạng ảnh không hợp lệ.")?;
    let (width, height) = reader.into_dimensions().map_err(|_| "Không đọc được kích thước ảnh.")?;
    check_dimensions(width, height)?;
    let mut reader = image::ImageReader::new(Cursor::new(bytes)).with_guessed_format()
        .map_err(|_| "Định dạng ảnh không hợp lệ.")?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(width);
    limits.max_image_height = Some(height);
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    // GIF/WebP show the first frame; no unbounded animation frame collection.
    let rgba = reader.decode().map_err(|_| "Không giải mã được ảnh hoặc ảnh vượt giới hạn bộ nhớ.")?;
    let rgba = match variant {
        MediaVariant::Thumbnail if width.max(height) > THUMBNAIL_MAX_EDGE =>
            rgba.thumbnail(THUMBNAIL_MAX_EDGE, THUMBNAIL_MAX_EDGE).into_rgba8(),
        _ => rgba.into_rgba8(),
    };
    Ok(MediaState::Ready {
        width: rgba.width(),
        height: rgba.height(),
        rgba: rgba.into_raw().into(),
    })
}

#[cfg(test)]
mod media_pipeline_tests {
    use super::*;

    #[test]
    fn imgbudget_c_shared_url_requires_grant_and_manual_viewer_survives_opt_out() {
        use MediaVariant::{Full, Thumbnail};
        let cache = MediaCache::default();
        cache.inner.lock().unwrap().active = WORKERS;
        let url = "https://example.test/shared";
        let poll = |variant, owner| cache.request_gated(url, variant, true, owner, false, false);
        cache.request_gated(url, Thumbnail, true, "a", true, false);
        assert!(matches!(poll(Thumbnail, "b"), MediaState::Loading));
        assert!(!cache.is_authorized(url, Thumbnail, "b"));
        cache.set_viewer(Some(url));
        cache.request_gated(url, Full, true, "a", false, true);
        cache.request_gated(url, Thumbnail, true, "c", true, false);
        cache.cancel_conversation("a");
        assert!(!cache.is_authorized(url, Thumbnail, "a"));
        assert!(cache.is_authorized(url, Thumbnail, "c"));
        assert!(cache.is_authorized(url, Full, "a"));
        worker_with(cache.inner.clone(), |_, _| {
            Ok(MediaState::Ready { width: 1, height: 1, rgba: vec![1; 4].into() })
        });
        assert!(matches!(poll(Full, "a"), MediaState::Ready { .. }));
        assert!(matches!(poll(Thumbnail, "c"), MediaState::Ready { .. }));
        assert!(matches!(poll(Thumbnail, "b"), MediaState::Loading));
        assert!(!cache.is_authorized(url, Thumbnail, "b"));
        assert!(matches!(cache.request_gated(url, Thumbnail, true, "b", false, true),
            MediaState::Ready { .. }));
        cache.cancel_conversation("c");
        assert!(!cache.is_authorized(url, Thumbnail, "c"));
        assert!(matches!(poll(Thumbnail, "b"), MediaState::Ready { .. }));
        assert!(evict_one(&mut cache.inner.lock().unwrap(), None));
        assert!(!cache.is_authorized(url, Thumbnail, "b"));
    }

    #[test]
    fn imgbudget_c_manual_retry_only_requeues_cached_error_once() {
        use MediaVariant::Thumbnail;
        let cache = MediaCache::default();
        let url = "https://example.test/retry";
        cache.inner.lock().unwrap().active = WORKERS;
        let auto = || cache.request_gated(url, Thumbnail, true, "auto", true, false);
        let click = || cache.request_gated(url, Thumbnail, true, "chat", false, true);
        assert!(matches!(auto(), MediaState::Loading));
        worker_with(cache.inner.clone(), |_, _| Err("offline".into()));
        cache.inner.lock().unwrap().active = WORKERS;
        assert!(matches!(auto(), MediaState::Error(message) if message == "offline"));
        assert!(cache.inner.lock().unwrap().queue.is_empty());
        assert!(matches!(click(), MediaState::Loading));
        assert!(matches!(click(), MediaState::Loading));
        assert!(cache.is_authorized(url, Thumbnail, "auto"));
        assert!(cache.is_authorized(url, Thumbnail, "chat"));
        {
            let inner = cache.inner.lock().unwrap();
            assert_eq!(inner.queue.len(), 1);
            assert_eq!(inner.order.len(), 1);
            assert_eq!(inner.active, WORKERS);
        }
        worker_with(cache.inner.clone(), |_, _| Ok(MediaState::Ready {
            width: 1, height: 1, rgba: vec![0; 4].into(),
        }));
        assert!(matches!(click(), MediaState::Ready { .. }));
        assert!(cache.inner.lock().unwrap().queue.is_empty());
    }

    #[test]
    fn imgbudget_c_manual_saturation_reports_busy_and_allows_retry() {
        use MediaVariant::Thumbnail;
        let cache = MediaCache::default();
        cache.inner.lock().unwrap().active = WORKERS;
        for i in 0..CACHE_ENTRIES {
            cache.request_thumbnail(&format!("https://example.test/{i}"));
        }
        let url = "https://example.test/manual";
        let click = || cache.request_gated(url, Thumbnail, true, "chat", false, true);
        assert!(matches!(click(), MediaState::Error(message) if message == "Đang bận — thử lại"));
        assert!(!cache.is_authorized(url, Thumbnail, "chat"));
        assert!(!cache.contains_variant(url, Thumbnail));
        assert_eq!(cache.inner.lock().unwrap().queue.len(), CACHE_ENTRIES);

        cache.cancel_thumbnails(&HashSet::from(["https://example.test/0".to_owned()]));
        assert!(matches!(click(), MediaState::Loading));
        assert!(cache.is_authorized(url, Thumbnail, "chat"));
        let inner = cache.inner.lock().unwrap();
        assert_eq!(inner.entries.len(), CACHE_ENTRIES);
        assert_eq!(inner.queue.back(), Some(&CacheKey::new(url, Thumbnail)));
    }

    #[test]
    fn imgbudget_c_default_off_manual_once_and_lazy_auto() {
        use MediaVariant::Thumbnail;
        let cache = MediaCache::default();
        // Reserve workers so only the recording fetch below can drain the queue.
        cache.inner.lock().unwrap().active = WORKERS;
        let first = "https://example.test/first";
        let second = "https://example.test/second";
        let poll = |url, visible, auto, manual| {
            cache.request_gated(url, Thumbnail, visible, "a/chat", auto, manual)
        };
        poll(first, true, false, false);
        poll(second, true, false, false);
        poll(second, false, true, false);
        {
            let inner = cache.inner.lock().unwrap();
            assert!(inner.entries.is_empty() && inner.queue.is_empty() && inner.pending.is_empty());
        }
        poll(first, true, false, true);
        poll(first, true, false, false);
        poll(second, true, false, false);
        let calls = Mutex::new(Vec::new());
        let drain = || worker_with(cache.inner.clone(), |url, variant| {
            calls.lock().unwrap().push(CacheKey::new(url, variant));
            Ok(MediaState::Ready { width: 1, height: 1, rgba: vec![1; 4].into() })
        });
        drain();
        assert_eq!(*calls.lock().unwrap(), [CacheKey::new(first, Thumbnail)]);
        assert!(matches!(poll(first, true, false, false), MediaState::Ready { .. }));
        assert!(!cache.contains_variant(second, Thumbnail));
        cache.inner.lock().unwrap().active = WORKERS;
        poll(second, true, true, false);
        poll(second, true, true, false);
        drain();
        assert_eq!(*calls.lock().unwrap(), [
            CacheKey::new(first, Thumbnail), CacheKey::new(second, Thumbnail),
        ]);
        assert!(cache.inner.lock().unwrap().pending.is_empty());
    }

    #[test]
    fn imgbudget_c_cancel_only_last_owner_and_discard_late_result() {
        use MediaVariant::Thumbnail;
        let cache = MediaCache::default();
        cache.inner.lock().unwrap().active = WORKERS;
        let running = "https://example.test/running";
        let queued = "https://example.test/queued";
        let shared = "https://example.test/shared";
        let other = "https://example.test/other";
        let a = "account-a/chat";
        let b = "account-b/chat";
        for url in [running, queued, shared] {
            cache.request_gated(url, Thumbnail, true, a, true, false);
        }
        cache.request_gated(queued, Thumbnail, true, b, false, false);
        cache.request_gated(shared, Thumbnail, true, b, false, true);
        cache.request_gated(other, Thumbnail, true, b, true, false);
        let calls = Mutex::new(Vec::new());
        worker_with(cache.inner.clone(), |url, _| {
            calls.lock().unwrap().push(url.to_owned());
            if url == running { cache.cancel_conversation(a); }
            Ok(MediaState::Ready { width: 1, height: 1, rgba: vec![1; 4].into() })
        });
        assert_eq!(calls.into_inner().unwrap(), [running, shared, other]);
        assert!(!cache.contains_variant(running, Thumbnail));
        assert!(!cache.contains_variant(queued, Thumbnail));
        cache.cancel_conversation(b);
        assert!(matches!(cache.state_variant(shared, Thumbnail), MediaState::Ready { .. }));
        let inner = cache.inner.lock().unwrap();
        assert!(inner.pending.is_empty() && inner.in_flight.is_empty() && inner.queue.is_empty());
    }

    #[test]
    fn dismiss_cancels_pending_thumbnails_and_preserves_viewer_and_new_requests() {
        use MediaVariant::{Full, Thumbnail};
        let cache = MediaCache::default();
        // Reserve all slots so request_variant queues work without spawning network workers.
        cache.inner.lock().unwrap().active = WORKERS;
        let ready = "https://example.test/ready";
        let running = "https://example.test/running";
        let queued = "https://example.test/queued";
        let sending = "https://example.test/sending";
        let new = "https://example.test/new";
        cache.set_viewer(Some(running));
        cache.request(running);
        for url in [ready, running, queued, sending] {
            cache.request_thumbnail(url);
        }
        let calls = Mutex::new(Vec::new());
        worker_with(cache.inner.clone(), |url, variant| {
            calls.lock().unwrap().push(CacheKey::new(url, variant));
            if url == running && variant == Thumbnail {
                cache.cancel_thumbnails(&[ready, running, queued].map(String::from).into());
                cache.request_thumbnail(new);
            }
            Ok(MediaState::Ready { width: 1, height: 1, rgba: vec![1; 4].into() })
        });

        assert_eq!(calls.into_inner().unwrap(), [
            CacheKey::new(running, Full), CacheKey::new(ready, Thumbnail),
            CacheKey::new(running, Thumbnail), CacheKey::new(sending, Thumbnail),
            CacheKey::new(new, Thumbnail),
        ]);
        for url in [running, queued] {
            assert!(!cache.contains_variant(url, Thumbnail));
        }
        for url in [ready, sending, new] {
            assert!(matches!(cache.state_variant(url, Thumbnail), MediaState::Ready { .. }));
        }
        assert!(matches!(cache.state(running), MediaState::Ready { .. }));
        assert_eq!(cache.inner.lock().unwrap().viewer, Some(CacheKey::new(running, Full)));
    }

    #[test]
    fn dismiss_late_completion_cannot_overwrite_same_url_retry() {
        let cache = MediaCache::default();
        cache.inner.lock().unwrap().active = WORKERS;
        let url = "https://example.test/retry";
        cache.request_thumbnail(url);
        let calls = Mutex::new(Vec::new());
        // Hold the old response until the retry has claimed the same key. Joining
        // inside the retry fetch forces stale completion while its new token is live.
        let (claimed_tx, claimed_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        std::thread::scope(|scope| {
            let release_rx = Mutex::new(release_rx);
            let inner = cache.inner.clone();
            let log = &calls;
            let first = scope.spawn(move || worker_with(inner, |old, variant| {
                log.lock().unwrap().push(CacheKey::new(old, variant));
                claimed_tx.send(()).unwrap();
                release_rx.lock().unwrap().recv().unwrap();
                Ok(MediaState::Ready { width: 1, height: 1, rgba: vec![1; 4].into() })
            }));
            claimed_rx.recv().unwrap();
            cache.cancel_thumbnails(&HashSet::from([url.to_owned()]));
            cache.request_thumbnail(url);
            let first = Mutex::new(Some(first));
            let pending = Mutex::new(false);
            worker_with(cache.inner.clone(), |retry, variant| {
                log.lock().unwrap().push(CacheKey::new(retry, variant));
                release_tx.send(()).unwrap();
                first.lock().unwrap().take().unwrap().join().unwrap();
                *pending.lock().unwrap() = cache.contains_variant(retry, variant)
                    && matches!(cache.state_variant(retry, variant), MediaState::Loading);
                Ok(MediaState::Ready { width: 1, height: 1, rgba: vec![2; 4].into() })
            });
            assert!(pending.into_inner().unwrap());
        });
        assert_eq!(calls.into_inner().unwrap(), vec![CacheKey::new(url, MediaVariant::Thumbnail); 2]);
        assert!(matches!(cache.state_variant(url, MediaVariant::Thumbnail),
            MediaState::Ready { rgba, .. } if rgba.as_ref() == [2; 4]));
    }

    #[test]
    fn real_tls_failure_is_explicit_without_leaking_signed_url() {
        use std::io::Write;
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (mut peer, _) = listener.accept().unwrap();
            peer.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
            let mut hello = [0u8; 4096];
            let _ = peer.read(&mut hello);
            let _ = peer.write_all(b"HTTP/1.1 200 Not TLS\r\n\r\n");
        });
        let error = fetch(&format!("https://127.0.0.1:{port}/image?sig=private-signature")).unwrap_err();
        server.join().unwrap();
        assert!(error.contains("lỗi mạng") || error.contains("thời gian chờ"), "{error}");
        assert!(!error.contains("private-signature"));
    }

    #[test]
    fn https_only_no_credentials_or_url_repair() {
        for bad in ["http://cdn.test/a", "file:///a", "https://u:***@cdn.test/a", "https://cdn.test/a#x", " https://cdn.test/a", "https://cdn.test/\\a"] {
            assert!(https_url(bad).is_err(), "{bad}");
        }
        assert!(https_url("https://cdn.test/a?sig=x%20y").is_ok());
    }

    #[test]
    fn byte_cap_is_streaming_and_inclusive() {
        assert_eq!(read_capped(std::io::repeat(1).take(MAX_BYTES as u64)).unwrap().len(), MAX_BYTES);
        assert!(read_capped(std::io::repeat(1)).is_err());
    }

    #[test]
    fn pixel_cap_prevents_overflow_and_zero_dimensions() {
        assert!(check_dimensions(4096,4096).is_ok());
        for (w,h) in [(0,1),(1,0),(4097,4096),(u32::MAX,u32::MAX)] { assert!(check_dimensions(w,h).is_err()); }
    }

    #[test]
    fn invalid_bytes_fail_explicitly() { assert!(decode(b"not an image").is_err()); }

    #[test]
    fn png_decodes_to_shared_rgba() {
        let mut bytes = Cursor::new(Vec::new());
        image::DynamicImage::new_rgba8(2,3).write_to(&mut bytes, image::ImageFormat::Png).unwrap();
        match decode(bytes.get_ref()).unwrap() {
            MediaState::Ready {width,height,rgba} => { assert_eq!((width,height,rgba.len()),(2,3,24)); },
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn errors_are_cached_and_isolated_by_session() {
        let first = MediaCache::default();
        first.request("http://cdn.test/a");
        assert!(matches!(first.state("http://cdn.test/a"),MediaState::Error(_)));
        assert!(matches!(MediaCache::default().state("http://cdn.test/a"),MediaState::Loading));
        first.request("http://cdn.test/a");
        assert_eq!(first.inner.lock().unwrap().entries.len(),1);
    }

    #[test]
    fn cache_entries_are_bounded() {
        let cache = MediaCache::default();
        for n in 0..100 { cache.request(&format!("http://bad.test/{n}")); }
        let state = cache.inner.lock().unwrap();
        assert_eq!(state.entries.len(),CACHE_ENTRIES);
        assert_eq!(state.order.len(),CACHE_ENTRIES);
        assert_eq!(state.active,0);
    }

    #[test]
    fn shared_pixels_stay_bounded_with_visible_thumbnail_and_viewer() {
        let cache = MediaCache::default();
        cache.pin_thumbnail("card");
        cache.set_viewer(Some("viewer"));
        let load = |url: &str, variant, side| {
            let key = CacheKey::new(url, variant);
            let mut inner = cache.inner.lock().unwrap();
            inner.order.push_back(key.clone());
            inner.entries.insert(key.clone(), MediaState::Loading);
            complete(&mut inner, key, MediaState::Ready {
                width: side, height: side, rgba: vec![0; (side * side * 4) as usize].into(),
            });
        };
        load("card", MediaVariant::Thumbnail, 768);
        load("viewer", MediaVariant::Full, 1024);
        let MediaState::Ready { rgba, .. } = cache.state("viewer") else { panic!() };
        let bitmap = cpui::Bitmap::from_rgba(1024, 1024, rgba.clone()).unwrap();
        assert_eq!(Arc::strong_count(&rgba), 3);
        for i in 0..24 {
            load(&i.to_string(), MediaVariant::Full, 1024);
            assert!(cache.memory_bytes() <= 32 * 1024 * 1024);
        }
        assert!(cache.contains_variant("card", MediaVariant::Thumbnail));
        assert!(cache.contains("viewer"));
        assert!(!cache.contains("0"));
        assert_eq!(bitmap.size(), (1024, 1024));
        cache.finish_frame(&HashSet::new());
        assert!(cache.inner.lock().unwrap().visible.is_empty());
    }

    #[test]
    fn oversized_full_is_released_on_close_and_late_completion() {
        let cache = MediaCache::default();
        let key = CacheKey::new("large", MediaVariant::Full);
        let pixels: Arc<[u8]> = vec![0; 4096 * 2049 * 4].into();
        let state = MediaState::Ready { width: 4096, height: 2049, rgba: pixels.clone() };
        cache.set_viewer(Some("large"));
        complete(&mut cache.inner.lock().unwrap(), key.clone(), state.clone());
        assert!(matches!(cache.state("large"), MediaState::Ready { width: 4096, .. }));
        assert_eq!(cache.memory_bytes(), 0);
        cache.set_viewer(None);
        complete(&mut cache.inner.lock().unwrap(), key, state);
        assert_eq!(Arc::strong_count(&pixels), 1);
        assert!(!cache.contains("large"));
    }

    #[test]
    fn cache_access_refreshes_true_lru_order() {
        let mut cache = Cache::default();
        for url in ["a", "b", "c"] {
            let key = CacheKey::new(url, MediaVariant::Full);
            cache.order.push_back(key.clone());
            cache.entries.insert(key, MediaState::Ready {
                width: 1, height: 1, rgba: vec![0; 4].into(),
            });
        }
        touch(&mut cache, &CacheKey::new("a", MediaVariant::Full));
        touch(&mut cache, &CacheKey::new("b", MediaVariant::Full));
        assert_eq!(cache.order.front().map(|key| key.url.as_str()), Some("c"));
        assert!(evict_one(&mut cache, None));
        assert!(!cache.entries.contains_key(&CacheKey::new("c", MediaVariant::Full)));
        assert!(cache.entries.contains_key(&CacheKey::new("a", MediaVariant::Full)));
    }

    #[test]
    fn thumbnail_decode_preserves_ratio_and_caps_long_edge() {
        let mut bytes = Cursor::new(Vec::new());
        image::DynamicImage::new_rgba8(1200, 600)
            .write_to(&mut bytes, image::ImageFormat::Png).unwrap();
        let full = decode_variant(bytes.get_ref(), MediaVariant::Full).unwrap();
        let thumb = decode_variant(bytes.get_ref(), MediaVariant::Thumbnail).unwrap();
        match (full, thumb) {
            (MediaState::Ready { width: fw, height: fh, .. },
             MediaState::Ready { width: tw, height: th, .. }) => {
                assert_eq!((fw, fh), (1200, 600));
                assert_eq!((tw, th), (768, 384));
                assert!(tw.max(th) <= THUMBNAIL_MAX_EDGE);
                assert!((tw as f32 / th as f32 - fw as f32 / fh as f32).abs() < 0.01);
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn full_and_thumbnail_requests_have_independent_cache_entries() {
        let cache = MediaCache::default();
        cache.request_variant("http://bad.test/image", MediaVariant::Full);
        cache.request_variant("http://bad.test/image", MediaVariant::Thumbnail);
        let state = cache.inner.lock().unwrap();
        assert_eq!(state.entries.len(), 2);
        assert!(state.entries.contains_key(&CacheKey::new("http://bad.test/image", MediaVariant::Full)));
        assert!(state.entries.contains_key(&CacheKey::new("http://bad.test/image", MediaVariant::Thumbnail)));
    }

    #[test]
    fn eviction_never_removes_loading_entries() {
        let mut cache = Cache::default();
        let key = CacheKey::new("a", MediaVariant::Full);
        cache.entries.insert(key.clone(),MediaState::Loading);
        cache.order.push_back(key);
        assert!(!evict_one(&mut cache,None));
    }

    #[test]
    fn redirects_reject_downgrade_credentials_and_allow_relative_https() {
        let base = https_url("https://cdn.test/a/b").unwrap();
        for bad in ["http://cdn.test/x", "//user:pass@other.test/x", " https://other.test/x", "file:///x"] {
            assert!(redirect_url(&base,bad).is_err(),"{bad}");
        }
        assert_eq!(redirect_url(&base,"../x").unwrap().as_str(),"https://cdn.test/x");
        assert_eq!(redirect_url(&base,"https://other.test/x").unwrap().host_str(),Some("other.test"));
    }

    #[test]
    fn supported_image_formats_decode_first_frame() {
        for format in [image::ImageFormat::Jpeg,image::ImageFormat::Gif,image::ImageFormat::WebP] {
            let mut bytes = Cursor::new(Vec::new());
            image::DynamicImage::new_rgb8(3,2).write_to(&mut bytes,format).unwrap();
            assert!(matches!(decode(bytes.get_ref()).unwrap(), MediaState::Ready {width:3,height:2,..}),"{format:?}");
        }
    }

    #[test]
    fn truncated_png_errors_instead_of_ready() {
        let mut bytes = Cursor::new(Vec::new());
        image::DynamicImage::new_rgba8(2,3).write_to(&mut bytes,image::ImageFormat::Png).unwrap();
        assert!(decode(&bytes.get_ref()[..24]).is_err());
    }
}