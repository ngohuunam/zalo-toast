//! cache-b: contacts cache TTL 7 phút + đếm fetch thật.
//!
//! Cách đếm fetch (ISSUE-2):
//! - TcpListener cục bộ (127.0.0.1:0) đếm từng request HTTP vào
//!   `/v1/accounts/work/conversations` (AtomicUsize `hits`) — đây là fetch thật
//!   do `Session::fetch_conversations` gửi qua loader thread.
//! - Đồng thời đếm số lần `AppMsg::LoadContacts`/`ContactsReloadFirstPage`/
//!   `ContactsRetry` qua hành vi bus (0 LoadContacts khi cache tươi).
//! - Clock tiêm qua `Directory::set_last_success_ms` (mốc `last_success_ms`
//!   được set bằng wall_now_ms thật trong `apply_page`, TTL 420_000ms).
use super::*;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;
use zrust_notify_cpui::contacts::{
    pin_identity, LoadState, CONTACTS_STALE_TTL_MS,
};

const OK_BODY: &str = r#"{"ok":true,"data":{"items":[{"conv_id":"c1","thread":"user","name":"Minh Thư","unread_count":3,"last_message":{"text":"chao","ts":1}},{"conv_id":"c2","thread":"group","name":"Nhóm Dự án","unread_count":0},{"conv_id":"c3","thread":"user","name":"Hoàng Anh","unread_count":1},{"conv_id":"c4","thread":"user","name":"Lan Ngọc","unread_count":0},{"conv_id":"c5","thread":"user","name":"Quốc Huy","unread_count":0},{"conv_id":"c6","thread":"user","name":"Bảo Trâm","unread_count":0},{"conv_id":"c7","thread":"user","name":"Gia Bảo","unread_count":0},{"conv_id":"c8","thread":"user","name":"Khánh Linh","unread_count":0}],"next_cursor":null}}"#;
const ROWS: usize = 8;

struct FixtureServer {
    url: String,
    hits: Arc<AtomicUsize>,
    fail: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    join: Option<std::thread::JoinHandle<()>>,
}

impl FixtureServer {
    fn start(fail: bool) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let hits = Arc::new(AtomicUsize::new(0));
        let fail_flag = Arc::new(AtomicBool::new(fail));
        let stop = Arc::new(AtomicBool::new(false));
        let h = hits.clone();
        let f = fail_flag.clone();
        let st = stop.clone();
        let join = std::thread::spawn(move || {
            for stream in listener.incoming() {
                if st.load(Ordering::SeqCst) {
                    break;
                }
                let Ok(mut s) = stream else { continue };
                let mut buf = [0u8; 4096];
                let n = s.read(&mut buf).unwrap_or(0);
                if n == 0 {
                    continue;
                }
                let req = String::from_utf8_lossy(&buf[..n]);
                if !req.starts_with("GET ") {
                    continue;
                }
                // Đếm mọi request HTTP (kể cả fallback legacy) = số fetch.
                h.fetch_add(1, Ordering::SeqCst);
                let (status, body) = if f.load(Ordering::SeqCst) {
                    (
                        "500 Internal Server Error",
                        r#"{"ok":false,"error":{"code":"INTERNAL","message":"synthetic fail"}}"#,
                    )
                } else {
                    ("200 OK", OK_BODY)
                };
                let resp = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = s.write_all(resp.as_bytes());
                let _ = s.flush();
            }
        });
        Self {
            url: format!("http://{addr}"),
            hits,
            fail: fail_flag,
            stop,
            join: Some(join),
        }
    }

    fn hits(&self) -> usize {
        self.hits.load(Ordering::SeqCst)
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

fn bound_app(server: &FixtureServer) -> NotifyApp {
    let mut app = traycrash_app(7);
    let dir = std::env::temp_dir().join(format!(
        "cache-b-sess-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let session = zrust_notify_cpui::engine::Session::new(
        zrust_notify_cpui::engine::Options {
            node_url: server.url.clone(),
            token: "synthetic".into(),
            account: "work".into(),
            thread: String::new(),
            trust_private_http: false,
            client_id: String::new(),
        },
        &dir,
    )
    .expect("session");
    app.bind_test_session(Arc::new(session));
    app.contacts_panel_state = crate::contacts_panel_state::PanelState::from_persisted_mode(
        crate::contacts_panel_state::PersistMode::Bubble,
    );
    app.contacts_panel_state.startup().unwrap(); // Mode::Hidden
    app
}

fn upd(app: &mut NotifyApp) {
    cpui::doctest::update(|control| app.update(control));
}

fn wait_until(app: &mut NotifyApp, mut cond: impl FnMut(&NotifyApp) -> bool) -> bool {
    for _ in 0..600 {
        upd(app);
        if cond(app) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    upd(app);
    cond(app)
}

fn open_panel(app: &mut NotifyApp) {
    app.bus.push(AppMsg::ContactsBubbleClick);
    upd(app);
    assert_eq!(app.contacts_panel_state.mode(), crate::contacts_panel_state::Mode::Open);
}

fn collapse(app: &mut NotifyApp) {
    app.bus.push(AppMsg::ContactsHideTemp);
    upd(app);
    assert_eq!(app.contacts_panel_state.mode(), crate::contacts_panel_state::Mode::Hidden);
}

fn wait_loaded(app: &mut NotifyApp, _want_hits: usize) -> bool {
    wait_until(app, |a| {
        let d = a.contacts.lock().unwrap();
        !d.is_loading() && d.last_success_ms().is_some() && !d.page_failed()
    }) && {
        let d = app.contacts.lock().unwrap();
        d.load_state() == &LoadState::Loaded
    }
}

struct PanelHost(*mut NotifyApp, i64);
impl App for PanelHost {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        // SAFETY: test-only; `render_frame` keeps `&mut NotifyApp` alive and
        // exclusively borrowed for the duration of `c.frame`, and `ui` runs
        // synchronously inside it.
        unsafe { (&mut *self.0).contacts_ui_at(ui, self.1); }
    }
}

fn render_frame(app: &mut NotifyApp) {
    let mut theme = Theme::dark();
    theme.motion = 0.;
    let mut c = Context::new(theme);
    let mut fonts = cpui::FontSet::default();
    fonts.ui = vec![cpui::FontSpec::Name("Noto Sans".into())];
    let mut t = Offscreen::with_fonts(360., 720., 1., &fonts).unwrap();
    let mut p = PanelHost(app as *mut NotifyApp, 122_400_000);
    c.frame(&mut t, &mut p);
}

/// (a) load → collapse → reopen < TTL: fetch mới = 0; scroll/query/unread/pin/filter giữ.
#[test]
fn cache_b_fresh_reopen_zero_fetch_keeps_view_scroll_pin_filter() {
    let server = FixtureServer::start(false);
    let mut app = bound_app(&server);
    open_panel(&mut app);
    assert!(wait_loaded(&mut app, 1), "first page applied");
    assert_eq!(server.hits(), 1, "first open = 1 HTTP fetch");
    let before: Vec<_> = app
        .contacts
        .lock()
        .unwrap()
        .search("")
        .iter()
        .map(|c| c.conversation_id.clone())
        .collect();
    assert_eq!(before, vec!["c1","c2","c3","c4","c5","c6","c7","c8"]);
    // Đặt trạng thái view/pin/filter để kiểm tra giữ nguyên.
    app.contacts_view.query = "minh".into();
    app.contacts_view.unread_only = true;
    app.contacts_view.scroll = 37.0;
    let c1 = app.contacts.lock().unwrap().search("")[0].clone();
    app.popup_mgr.set_pinned_conversations(vec![pin_identity(&c1)]);
    app.filter_prefs.set("work", &c1.popup_key(), true).unwrap();
    app.image_prefs.set("work", &c1.popup_key(), true).unwrap();
    collapse(&mut app);
    assert_eq!(server.hits(), 1, "collapse does not fetch");
    open_panel(&mut app);
    assert_eq!(server.hits(), 1, "reopen < TTL: 0 fetch mới");
    assert_eq!(app.contacts_view.query, "minh");
    assert!(app.contacts_view.unread_only);
    assert_eq!(app.contacts_view.scroll, 37.0, "scroll hợp lệ với list 8 rows");
    assert_eq!(app.popup_mgr.pinned_conversations(), vec![pin_identity(&c1)]);
    assert!(app.filter_prefs.enabled("work", &c1.popup_key()));
    assert!(app.image_prefs.enabled("work", &c1.popup_key()));
    {
        let d = app.contacts.lock().unwrap();
        assert!(!d.is_loading(), "reopen không rơi vào Loading");
        assert_eq!(d.search("").len(), ROWS);
        assert_eq!(d.last_success_ms().is_some(), true);
    }
    render_frame(&mut app);
    assert!(!app.contacts_view.loading, "cached frame: không loading");
    assert!(app.contacts_view.loaded, "cached frame: nút Tải lại hiển thị");
    assert!(!app.contacts_view.refreshing);
}

/// (b) stale ≥ 420_000ms: đúng 1 fetch nền, rows cũ còn khi in-flight, không blank.
#[test]
fn cache_b_stale_reopen_single_background_refresh_keeps_rows() {
    let server = FixtureServer::start(false);
    let mut app = bound_app(&server);
    open_panel(&mut app);
    assert!(wait_loaded(&mut app, 1));
    assert_eq!(server.hits(), 1);
    app.contacts_view.scroll = 20.0;
    // Tiêm đồng hồ: last_success cách đây đúng TTL.
    let now = wall_now_ms();
    app.contacts
        .lock()
        .unwrap()
        .set_last_success_ms(Some(now - CONTACTS_STALE_TTL_MS));
    assert!(app
        .contacts
        .lock()
        .unwrap()
        .is_stale(wall_now_ms(), CONTACTS_STALE_TTL_MS));
    collapse(&mut app);
    open_panel(&mut app);
    {
        let d = app.contacts.lock().unwrap();
        assert!(d.is_loading(), "stale reopen bắt đầu refresh nền");
        assert!(d.refreshing(), "đánh dấu refreshing cho band 'Đang làm mới…'");
        assert_eq!(d.load_state(), &LoadState::Loading);
        assert_eq!(d.search("").len(), ROWS, "rows cũ còn nguyên khi in-flight");
    }
    assert!(
        wait_until(&mut app, |_| server.hits() >= 2),
        "đúng 1 fetch nền"
    );
    render_frame(&mut app);
    // Trong lúc in-flight (hoặc vừa xong): rows không blank và không Loading-empty.
    {
        let d = app.contacts.lock().unwrap();
        assert_eq!(d.search("").len(), ROWS, "không blank/Loading-empty");
    }
    assert!(wait_loaded(&mut app, 2));
    assert_eq!(server.hits(), 2, "chỉ 1 fetch nền, không lặp");
    {
        let d = app.contacts.lock().unwrap();
        assert_eq!(d.search("").len(), ROWS, "apply_page dedupe, không nhân đôi");
        assert!(!d.refreshing());
        assert!(!d.is_loading());
    }
    assert_eq!(app.contacts_view.scroll, 20.0, "scroll giữ nguyên");
}

/// (c) retry + nút Tải lại tường minh: refetch bất kể TTL.
#[test]
fn cache_b_explicit_retry_and_footer_reload_refetch_regardless_ttl() {
    let server = FixtureServer::start(false);
    let mut app = bound_app(&server);
    open_panel(&mut app);
    assert!(wait_loaded(&mut app, 1));
    assert_eq!(server.hits(), 1);
    // Nút "Tải lại" (Action::ReloadFirstPage) → AppMsg::ContactsReloadFirstPage.
    app.bus.push(AppMsg::ContactsReloadFirstPage);
    upd(&mut app);
    {
        let d = app.contacts.lock().unwrap();
        assert!(d.is_loading() && d.refreshing());
        assert_eq!(d.search("").len(), ROWS, "giữ rows khi reload");
    }
    assert!(wait_until(&mut app, |_| server.hits() >= 2));
    assert!(wait_loaded(&mut app, 2));
    assert_eq!(server.hits(), 2, "Tải lại tường minh refetch dù TTL còn tươi");
    // Retry tường minh (rows, không cursor → keep-rows reload trang đầu).
    app.bus.push(AppMsg::ContactsRetry);
    upd(&mut app);
    assert!(wait_until(&mut app, |_| server.hits() >= 3));
    assert!(wait_loaded(&mut app, 3));
    assert_eq!(server.hits(), 3, "Thử lại tường minh refetch bất kể TTL");
    assert_eq!(app.contacts.lock().unwrap().search("").len(), ROWS);
}

/// (d) first open load: directory mới → mở panel fetch trang đầu.
#[test]
fn cache_b_first_open_loads_first_page() {
    let server = FixtureServer::start(false);
    let mut app = bound_app(&server);
    assert!(app.contacts.lock().unwrap().last_success_ms().is_none());
    open_panel(&mut app);
    {
        let d = app.contacts.lock().unwrap();
        assert!(d.is_loading(), "first open vào Loading");
        assert!(!d.refreshing(), "first open là start_load, không phải refresh");
        assert_eq!(d.search("").len(), 0);
    }
    assert!(wait_loaded(&mut app, 1));
    assert_eq!(server.hits(), 1, "first open đúng 1 fetch");
    assert_eq!(app.contacts.lock().unwrap().search("").len(), ROWS);
}

/// (e) error-empty retry chạy: fetch lỗi lần đầu → Failed 0 rows; Thử lại → tải được.
#[test]
fn cache_b_error_empty_retry_fetches_and_recovers() {
    let server = FixtureServer::start(true);
    let mut app = bound_app(&server);
    open_panel(&mut app);
    assert!(
        wait_until(&mut app, |a| {
            let d = a.contacts.lock().unwrap();
            !d.is_loading() && d.page_failed()
        }),
        "fetch lỗi lần đầu → Failed"
    );
    assert_eq!(server.hits(), 1);
    {
        let d = app.contacts.lock().unwrap();
        assert_eq!(d.search("").len(), 0);
        assert!(d.page_failed());
        assert!(d.loaded_any() == false, "error-empty: 0 rows");
    }
    // Hết lỗi, bấm Thử lại tường minh.
    server.fail.store(false, Ordering::SeqCst);
    app.bus.push(AppMsg::ContactsRetry);
    upd(&mut app);
    assert!(wait_loaded(&mut app, 2), "retry error-empty tải thành công");
    assert_eq!(server.hits(), 2);
    assert_eq!(app.contacts.lock().unwrap().search("").len(), ROWS);
}

/// (f) SSE observe cập nhật khi cached, không fetch.
#[test]
fn cache_b_sse_observe_updates_cached_rows_without_fetch() {
    let server = FixtureServer::start(false);
    let mut app = bound_app(&server);
    open_panel(&mut app);
    assert!(wait_loaded(&mut app, 1));
    assert_eq!(server.hits(), 1);
    collapse(&mut app);
    // SSE đẩy tin: cập nhật row node c1 và thêm row mới "live".
    app.observe_contact(&Message::display_only(
        "work", "c1", "Minh Thư Mới", "An", "tin sống", "m2", false, 1,
    ));
    app.observe_contact(&Message::display_only(
        "work", "live", "Tin Mới", "An", "hi", "m1", true, 1,
    ));
    open_panel(&mut app);
    assert_eq!(server.hits(), 1, "SSE cập nhật cached: 0 fetch");
    let rows = app.contacts.lock().unwrap().search("");
    assert_eq!(rows.len(), ROWS + 1, "row c1 cập nhật + row live mới + các row node khác");
    let c1 = rows.iter().find(|c| c.conversation_id == "c1").unwrap();
    assert_eq!(c1.name, "Minh Thư Mới");
    assert_eq!(c1.last_text.as_deref(), Some("tin sống"));
    assert!(rows.iter().any(|c| c.conversation_id == "live" && c.name == "Tin Mới"));
}
