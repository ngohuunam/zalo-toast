//! Anonymous CDN image loading. No node session, credentials, disk cache or UI I/O.
use std::collections::{HashMap, VecDeque};
use std::io::{Cursor, Read};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const MAX_BYTES: usize = 8 * 1024 * 1024;
const MAX_PIXELS: u64 = 16 * 1024 * 1024;
const CACHE_BYTES: usize = 64 * 1024 * 1024;
const CACHE_ENTRIES: usize = 64;
const WORKERS: usize = 4;

#[derive(Clone, Debug)]
pub enum MediaState {
    Loading,
    Ready { width: u32, height: u32, rgba: Arc<Vec<u8>> },
    Error(String),
}

#[derive(Default)]
struct Cache {
    entries: HashMap<String, MediaState>,
    order: VecDeque<String>,
    queue: VecDeque<String>,
    active: usize,
}

/// A bounded, in-memory session cache. Call request only for visible images.
/// Clone shares a session; default creates an isolated session. Poll state on
/// the UI animation tick: workers never touch the UI. Absent keys report Loading.
#[derive(Clone, Default)]
pub struct MediaCache { inner: Arc<Mutex<Cache>> }

impl MediaCache {
    pub fn contains(&self, url: &str) -> bool {
        self.inner.lock().unwrap().entries.contains_key(url)
    }

    pub fn request(&self, url: &str) {
        let mut cache = self.inner.lock().unwrap();
        if cache.entries.contains_key(url) { return; }
        if cache.entries.len() >= CACHE_ENTRIES {
            if !evict_one(&mut cache, None) { return; }
        }
        cache.order.push_back(url.to_owned());
        if let Err(error) = https_url(url) {
            cache.entries.insert(url.to_owned(), MediaState::Error(error));
            return;
        }
        cache.entries.insert(url.to_owned(), MediaState::Loading);
        cache.queue.push_back(url.to_owned());
        if cache.active >= WORKERS { return; }
        cache.active += 1;
        let inner = self.inner.clone();
        // Spawn failure must not strand a Loading entry or leak a worker slot.
        if std::thread::Builder::new().name("toast-media".into()).spawn(move || worker(inner)).is_err() {
            cache.active -= 1;
            if cache.active == 0 {
                while let Some(key) = cache.queue.pop_front() {
                    cache.entries.insert(key, MediaState::Error("Không khởi tạo được luồng tải ảnh.".into()));
                }
            }
        }
    }

    pub fn state(&self, url: &str) -> MediaState {
        let cache = self.inner.lock().unwrap();
        cache.entries.get(url).cloned().unwrap_or(MediaState::Loading)
    }
}

fn evict_one(cache: &mut Cache, keep: Option<&str>) -> bool {
    let Some(index) = cache.order.iter().position(|key| {
        Some(key.as_str()) != keep && !matches!(cache.entries.get(key), Some(MediaState::Loading))
    }) else { return false; };
    let key = cache.order.remove(index).unwrap();
    cache.entries.remove(&key);
    true
}

fn worker(inner: Arc<Mutex<Cache>>) {
    loop {
        let key = {
            let mut cache = inner.lock().unwrap();
            match cache.queue.pop_front() {
                Some(key) => key,
                None => { cache.active -= 1; return; }
            }
        };
        let result = std::panic::catch_unwind(|| fetch(&key))
            .unwrap_or_else(|_| Err("Không giải mã được ảnh.".into()));
        let state = result.unwrap_or_else(MediaState::Error);
        let mut cache = inner.lock().unwrap();
        cache.entries.insert(key.clone(), state);
        while cache.entries.values().map(|state| match state {
            MediaState::Ready { rgba, .. } => rgba.len(), _ => 0,
        }).sum::<usize>() > CACHE_BYTES {
            if !evict_one(&mut cache, Some(&key)) { break; }
        }
    }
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

fn fetch(raw: &str) -> Result<MediaState, String> {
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
        return decode(&bytes);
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

fn decode(bytes: &[u8]) -> Result<MediaState, String> {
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
    let rgba = reader.decode().map_err(|_| "Không giải mã được ảnh hoặc ảnh vượt giới hạn bộ nhớ.")?.to_rgba8();
    Ok(MediaState::Ready { width, height, rgba: Arc::new(rgba.into_raw()) })
}

#[cfg(test)]
mod media_pipeline_tests {
    use super::*;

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
        for bad in ["http://cdn.test/a", "file:///a", "https://u:p@cdn.test/a", "https://cdn.test/a#x", " https://cdn.test/a", "https://cdn.test/\\a"] {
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
    fn eviction_never_removes_loading_entries() {
        let mut cache = Cache::default();
        cache.entries.insert("a".into(),MediaState::Loading);
        cache.order.push_back("a".into());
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
