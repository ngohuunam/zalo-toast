//! The CPUI application: main window, popup stack window, tray
//! wiring and the node session lifecycle. Mirrors the Go custom
//! build's app_windows.go / ui_windows.go behavior and labels.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

mod toast;
use toast::ToastStack;

use cpui::{App, AppControl, Appearance, Color, FileDialog, Options, Theme, Ui, Waker, Window};

use zrust_notify_cpui::cards::{Card, Manager, Status as CardStatus, REACTION_ICONS};
use zrust_notify_cpui::engine::{failure, Error, Message, Options as EngineOptions, Session};
use zrust_notify_cpui::update::{self, UpdateEvent};
use zrust_notify_cpui::settings::{self, Settings};

use crate::tray;
use crate::winutil;

// ---------------------------------------------------------------------------
// Cross-thread bus into the CPUI thread.

pub enum AppMsg {
    TrayOpen,
    TrayDemo,
    TrayCheckUpdate,
    TrayNextMonitor,
    TrayQuit,
    /// A message arrived; the engine thread blocks on the ack so the
    /// cursor only commits after the card exists (Go semantics).
    Arrived(Message, mpsc::Sender<Result<(), Error>>),
    /// Session status line, tagged with the connection epoch.
    Status(u64, String),
    /// Untagged status line (send outcomes, demo, tray problems).
    StatusLine(String),
    /// The session thread ended; carries its error, if any.
    RunEnded(u64, Option<Error>),
    /// The popup card set changed.
    PopupChanged,
    Update(UpdateEvent),
    ReplyFinished {
        idem: String,
        draft: String,
        revision: u64,
        result: Result<(), Error>,
    },
}

pub struct Bus {
    inbox: Mutex<VecDeque<AppMsg>>,
    waker: Mutex<Option<Waker>>,
}

impl Bus {
    fn new() -> Self {
        Bus {
            inbox: Mutex::new(VecDeque::new()),
            waker: Mutex::new(None),
        }
    }

    pub fn push(&self, msg: AppMsg) {
        self.inbox.lock().unwrap().push_back(msg);
        if let Some(w) = self.waker.lock().unwrap().as_ref() {
            w.wake();
        }
    }

    fn set_waker(&self, w: Waker) {
        *self.waker.lock().unwrap() = Some(w);
    }

    fn drain(&self) -> Vec<AppMsg> {
        self.inbox.lock().unwrap().drain(..).collect()
    }
}

// ---------------------------------------------------------------------------
// Helpers.

fn popup_window() -> Window {
    Window::named("popup")
}

fn dark_theme() -> Theme {
    Theme::dark().with_accent(Color::hex(0x2dd4bf))
}

fn main_options() -> Options {
    Options::new(crate::APP_TITLE)
        .size(720.0, 760.0)
        .min_size(430.0, 500.0)
        .appearance(Appearance::Dark)
        .themes(dark_theme(), dark_theme())
}

fn popup_options(bounds: Option<(i32, i32, i32, i32)>, scale: f32) -> Options {
    let options = Options::new(crate::APP_TITLE)
        .size(380.0, 240.0)
        .decorations(false)
        // CPUI keeps per-pixel alpha on Windows; blank stack space and gaps
        // must show the desktop, not the opaque dark window background.
        .transparent(true)
        .click_through(true)
        .always_on_top(true)
        // The no-activate-on-show route that shipped: CPUI maps
        // Options::focused(false) to winit's with_active(false), so
        // the popup stack appears without taking keyboard focus.
        .focused(false)
        .skip_taskbar(true)
        .resizable(false)
        .appearance(Appearance::Dark)
        .themes(dark_theme(), dark_theme());
    if let Some(bounds) = bounds {
        // shortcut: CPUI accepts only logical initial coordinates; mixed-DPI
        // placement still needs native scale feedback before revealing content.
        let ((width, height), (x, y)) = toast::geometry(bounds, scale, 240.0);
        options.size(width, height).position(x, y)
    } else {
        options
    }
}

fn display_text(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars).collect();
        out.push('…');
        out
    }
}

fn reply_label(m: &Message) -> String {
    if m.is_group {
        format!(
            "Trả lời nhóm {} — {}",
            display_text(&m.conversation_name, 120),
            display_text(&m.sender, 120)
        )
    } else if !m.conversation_name.is_empty() {
        format!(
            "Trả lời {} ({})",
            display_text(&m.sender, 120),
            display_text(&m.conversation_name, 120)
        )
    } else {
        format!("Trả lời {}", display_text(&m.sender, 120))
    }
}

fn state_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("ZrustNotifyCpui").join("state")
}

static IDEM_SEQ: AtomicU64 = AtomicU64::new(0);

fn mint_idem(prefix: &str) -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seq = IDEM_SEQ.fetch_add(1, Ordering::SeqCst) + 1;
    format!("{}-{}-{}", prefix, nanos, seq)
}

type ConnSlot = Arc<Mutex<Option<Arc<Session>>>>;

static UPDATE_RUNNING: OnceLock<Arc<std::sync::atomic::AtomicBool>> = OnceLock::new();

fn update_running() -> Arc<std::sync::atomic::AtomicBool> {
    UPDATE_RUNNING
        .get_or_init(|| Arc::new(std::sync::atomic::AtomicBool::new(false)))
        .clone()
}

fn start_update_check(bus: Arc<Bus>, manual: bool) {
    let running = update_running();
    if running
        .compare_exchange(
            false,
            true,
            std::sync::atomic::Ordering::SeqCst,
            std::sync::atomic::Ordering::SeqCst,
        )
        .is_err()
    {
        if manual {
            bus.push(AppMsg::StatusLine("Đang kiểm tra cập nhật…".to_string()));
        }
        return;
    }
    std::thread::spawn(move || {
        let emit_bus = bus.clone();
        let _ = update::check_and_install(manual, move |event| {
            emit_bus.push(AppMsg::Update(event));
        });
        running.store(false, std::sync::atomic::Ordering::SeqCst);
    });
}

fn start_periodic_updates(bus: Arc<Bus>) {
    std::thread::spawn(move || loop {
        start_update_check(bus.clone(), false);
        std::thread::sleep(std::time::Duration::from_secs(6 * 60 * 60));
    });
}

fn build_manager(bus: &Arc<Bus>, conn: &ConnSlot) -> Arc<Manager> {
    let send_conn = conn.clone();
    let send_bus = bus.clone();
    let send: zrust_notify_cpui::cards::QuoteSendFunc = Arc::new(
        move |msg: Message, text: String, idem: String, quoted: bool| {
            let session = send_conn.lock().unwrap().clone();
            let session = match session {
                Some(s) => s,
                None => return Err(failure("NO_CONN", "chưa kết nối")),
            };
            if quoted {
                msg.quote()?;
                session.send_reply_quoted(&msg, &text, &idem)?;
            } else {
                session.send_reply(&msg, &text, &idem)?;
            }
            send_bus.push(AppMsg::StatusLine(
                "Node đã nhận yêu cầu trả lời; chưa xác nhận người nhận đã nhận tin.".to_string(),
            ));
            Ok(())
        },
    );
    let react_conn = conn.clone();
    let react: zrust_notify_cpui::cards::ReactFunc = Arc::new(move |msg, icon, idem| {
        let session = react_conn
            .lock()
            .unwrap()
            .clone()
            .ok_or_else(|| failure("NO_CONN", "chưa kết nối"))?;
        session.react(&msg, &icon, None, &idem)
    });
    let mgr = Arc::new(Manager::with_actions(Some(send), Some(react)));
    mgr.set_defer_completion(true);
    let b = bus.clone();
    mgr.set_on_change(Arc::new(move || b.push(AppMsg::PopupChanged)));
    let b = bus.clone();
    mgr.set_on_status(Arc::new(move |s: String| {
        b.push(AppMsg::StatusLine(s));
    }));
    mgr
}

// ---------------------------------------------------------------------------
// The application.

pub struct NotifyApp {
    bus: Arc<Bus>,
    popup_mgr: Arc<Manager>,
    conn: ConnSlot,
    session: Option<Arc<Session>>,
    epoch: u64,
    // Form state (mirrors the Gio build's fields).
    node_url: String,
    token: String,
    account: String,
    thread: String,
    trust_http: bool,
    reply_text: String,
    pending_text: String,
    pending_idem: String,
    pending_target: Option<Message>,
    pending_quoted: bool,
    reply_quoted: bool,
    quote_target: Option<Message>,
    reply_sending: bool,
    reply_error: Option<String>,
    reply_revision: u64,
    reaction_pickers: HashSet<u64>,
    last_msg: Option<Message>,
    monitor: String,
    auto_connect: bool,
    auto_connect_epoch: Option<u64>,
    env_path: Option<PathBuf>,
    settings_status: String,
    status: String,
    editors: HashMap<u64, String>,
    popup_open: bool,
    popup_ready: bool,
    toasts: ToastStack,
    popup_size: (f32, f32),
    popup_pos: (f32, f32),
    started: bool,
    want_quit: bool,
    tray_ready: bool,
    demo_on_start: bool,
    tray_mode: bool,
}

impl NotifyApp {
    fn show_demo(&mut self) {
        self.popup_mgr.show_demo();
        self.status = "Đã hiện popup thử. Reply ở popup này không gửi lên node.".to_string();
    }

    fn disconnect(&mut self, announce: bool) {
        self.auto_connect_epoch = None;
        self.epoch += 1;
        if let Some(s) = self.session.take() {
            s.cancel_run();
            s.close();
        }
        *self.conn.lock().unwrap() = None;
        self.popup_mgr.clear();
        if announce {
            self.status = "Đã ngắt kết nối. Bấm Kết nối để kết nối lại.".to_string();
        }
    }

    fn connect(&mut self) {
        self.auto_connect_epoch = None;
        if self.token.trim().is_empty() {
            self.status = "Nhập Bearer token để kết nối.".to_string();
            return;
        }
        self.disconnect(false);
        let opts = EngineOptions {
            node_url: self.node_url.clone(),
            token: self.token.clone(),
            account: self.account.clone(),
            thread: self.thread.clone(),
            trust_private_http: self.trust_http,
        };
        let session = match Session::new(opts, &state_dir()) {
            Ok(s) => Arc::new(s),
            Err(e) => {
                self.status = e.to_string();
                return;
            }
        };
        // Keep the masked form available for explicit saving/reconnecting.
        self.epoch += 1;
        let epoch = self.epoch;
        *self.conn.lock().unwrap() = Some(session.clone());
        self.session = Some(session.clone());
        self.status = "Đang kiểm tra hợp đồng và quyền truy cập node…".to_string();
        let bus = self.bus.clone();
        std::thread::spawn(move || {
            match session.preflight() {
                Ok(verdict) => {
                    let text = if verdict == "degraded" {
                        "node đang degraded — vẫn kết nối"
                    } else {
                        "node sẵn sàng"
                    };
                    bus.push(AppMsg::Status(
                        epoch,
                        format!("Đã kết nối — {}. Đang nhận tin nhắn…", text),
                    ));
                }
                Err(e) => {
                    bus.push(AppMsg::RunEnded(epoch, Some(e)));
                    return;
                }
            }
            let bus2 = bus.clone();
            let mut on_msg = move |m: Message| -> Result<(), Error> {
                let (tx, rx) = mpsc::channel::<Result<(), Error>>();
                bus2.push(AppMsg::Arrived(m, tx));
                match rx.recv() {
                    Ok(r) => r,
                    Err(_) => Err(failure("DELIVERY", "The application is closing.")),
                }
            };
            let bus3 = bus.clone();
            let on_status = move |s: &str| {
                bus3.push(AppMsg::Status(epoch, s.to_string()));
            };
            let result = session.run(&mut on_msg, Some(&on_status));
            bus.push(AppMsg::RunEnded(epoch, result.err()));
        });
    }

    fn set_window_quote(&mut self, quoted: bool) {
        if self.reply_sending {
            return;
        }
        if quoted {
            let target = if self.reply_quoted {
                &self.quote_target
            } else {
                &self.last_msg
            };
            let Some(msg) = target.clone() else {
                return;
            };
            if !msg.can_reply() {
                self.status = "Tin này không cho phép trả lời.".to_string();
                return;
            }
            if let Err(e) = msg.quote() {
                self.status = e.to_string();
                return;
            }
            self.quote_target = Some(msg);
        } else {
            self.quote_target = None;
        }
        self.reply_quoted = quoted;
    }

    fn finish_window_reply(
        &mut self,
        idem: String,
        draft: String,
        revision: u64,
        result: Result<(), Error>,
    ) {
        if self.pending_idem != idem || !self.reply_sending {
            return;
        }
        self.reply_sending = false;
        match result {
            Ok(()) => {
                self.reply_error = None;
                if self.reply_revision == revision && self.reply_text == draft {
                    self.reply_text.clear();
                    self.reply_quoted = false;
                    self.quote_target = None;
                }
                self.pending_idem.clear();
                self.pending_text.clear();
                self.pending_target = None;
                self.status =
                    "Trả lời thành công: node đã nhận yêu cầu; chưa xác nhận giao tin.".to_string();
            }
            Err(e) => {
                self.status = e.to_string();
                self.reply_error = Some(e.to_string());
            }
        }
    }

    fn window_reply_idem(&mut self, msg: &Message, text: &str) -> String {
        if self.pending_idem.is_empty()
            || self.pending_text != text
            || self.pending_target.as_ref() != Some(msg)
            || self.pending_quoted != self.reply_quoted
        {
            self.pending_idem = mint_idem("window");
            self.pending_text = text.to_string();
            self.pending_target = Some(msg.clone());
            self.pending_quoted = self.reply_quoted;
        }
        self.pending_idem.clone()
    }

    fn send_window_reply(&mut self) {
        if self.reply_sending {
            return;
        }
        let target = if self.reply_quoted {
            &self.quote_target
        } else {
            &self.last_msg
        };
        let Some(msg) = target.clone() else {
            self.status = "Chưa có tin nào để trả lời.".to_string();
            return;
        };
        if !msg.can_reply() {
            self.status = "Tin này không cho phép trả lời.".to_string();
            return;
        }
        let text = self.reply_text.trim().to_string();
        if text.is_empty() {
            self.status = "Nhập nội dung trả lời trước khi gửi.".to_string();
            return;
        }
        if self.reply_quoted {
            if let Err(e) = msg.quote() {
                self.status = e.to_string();
                return;
            }
        }
        let session = self.conn.lock().unwrap().clone();
        let Some(session) = session else {
            self.status = "Chưa kết nối node — hãy bấm Kết nối trước.".to_string();
            return;
        };
        let idem = self.window_reply_idem(&msg, &text);
        let draft = self.reply_text.clone();
        let revision = self.reply_revision;
        let quoted = self.reply_quoted;
        self.reply_sending = true;
        self.reply_error = None;
        self.status = "Đang gửi trả lời…".to_string();
        let bus = self.bus.clone();
        std::thread::spawn(move || {
            let result = if quoted {
                session.send_reply_quoted(&msg, &text, &idem)
            } else {
                session.send_reply(&msg, &text, &idem)
            };
            bus.push(AppMsg::ReplyFinished {
                idem,
                draft,
                revision,
                result,
            });
        });
    }

    fn next_monitor(&mut self) {
        let monitors = winutil::monitors();
        let Some(next) = winutil::next_monitor(&monitors, &self.monitor) else {
            self.status = "Không đọc được danh sách màn hình.".to_string();
            return;
        };
        self.monitor = next.device.clone();
        self.status = format!(
            "Thông báo chuyển sang {}. Bấm Lưu .env để nhớ lựa chọn.",
            self.monitor
        );
    }

    fn form_settings(&self) -> Settings {
        Settings {
            node_url: self.node_url.clone(),
            token: self.token.clone(),
            account: self.account.clone(),
            thread: self.thread.clone(),
            trust_http: self.trust_http,
            monitor: self.monitor.clone(),
        }
    }

    fn apply_settings(&mut self, settings: Settings) {
        self.node_url = settings.node_url;
        self.token = settings.token;
        self.account = settings.account;
        self.thread = settings.thread;
        self.trust_http = settings.trust_http;
        self.monitor = settings.monitor;
    }

    fn save_settings(&mut self) {
        let Some(path) = &self.env_path else {
            self.settings_status =
                "Không xác định được đường dẫn .env cạnh executable.".to_string();
            return;
        };
        self.settings_status = match settings::save(path, &self.form_settings()) {
            Ok(()) => "Đã lưu .env (token dạng văn bản thuần).".to_string(),
            Err(message) => message.to_string(),
        };
    }

    fn load_settings(&mut self) -> bool {
        let Some(path) = self.env_path.clone() else {
            self.settings_status =
                "Không xác định được đường dẫn .env cạnh executable.".to_string();
            return false;
        };
        self.load_settings_from(&path)
    }

    fn load_settings_from(&mut self, path: &Path) -> bool {
        match settings::load(path) {
            Ok(Some(settings)) => {
                self.apply_settings(settings);
                self.settings_status = "Đã nạp .env vào form; bấm Kết nối để áp dụng.".to_string();
                return true;
            }
            Ok(None) => self.settings_status = "Chưa có .env; form được giữ nguyên.".to_string(),
            Err(message) => self.settings_status = message.to_string(),
        }
        false
    }

    fn load_startup_settings(&mut self) {
        self.auto_connect = self.load_settings()
            && !self.demo_on_start
            && !self.node_url.trim().is_empty()
            && !self.token.trim().is_empty();
    }

    /// Returns whether the configuration window needs to be shown at startup.
    fn start(&mut self) -> bool {
        self.started = true;
        if self.demo_on_start {
            self.show_demo();
        }
        if std::mem::take(&mut self.auto_connect) {
            self.connect();
            if self.session.is_none() {
                return true;
            }
            self.auto_connect_epoch = Some(self.epoch);
            self.settings_status = "Đã nạp .env; đang tự kết nối.".to_string();
            return !self.tray_ready;
        }
        !self.tray_ready || !self.tray_mode
    }

    /// Only the current startup attempt can announce its first working SSE stream.
    fn session_status(&mut self, epoch: u64, status: String) -> bool {
        if epoch != self.epoch {
            return false;
        }
        let connected = self.auto_connect_epoch == Some(epoch)
            && status == zrust_notify_cpui::engine::STATUS_CONNECTED;
        if connected {
            self.auto_connect_epoch = None;
            self.settings_status = "Đã tự kết nối từ .env.".to_string();
        }
        self.status = status;
        connected && self.tray_ready
    }

    /// Returns whether a failed startup connection needs the configuration window.
    fn session_ended(&mut self, epoch: u64, err: Option<Error>) -> bool {
        if epoch != self.epoch {
            return false;
        }
        if let Some(session) = self.session.take() {
            session.close();
        }
        *self.conn.lock().unwrap() = None;
        self.popup_mgr.clear();
        if let Some(error) = err {
            self.status = format!("Kết nối dừng: {}", error);
        }
        self.auto_connect_epoch.take() == Some(epoch)
    }
}

impl App for NotifyApp {
    fn update(&mut self, app: &mut AppControl<'_>) {
        self.bus.set_waker(app.waker());
        let first_update = !self.started;
        if !self.started && self.start() {
            app.open_window(Window::MAIN, main_options());
        }
        if first_update {
            start_periodic_updates(self.bus.clone());
        }
        for msg in self.bus.drain() {
            match msg {
                AppMsg::TrayOpen => {
                    app.open_window(Window::MAIN, main_options());
                }
                AppMsg::TrayDemo => self.show_demo(),
                AppMsg::TrayCheckUpdate => {
                    app.open_window(Window::MAIN, main_options());
                    start_update_check(self.bus.clone(), true);
                }
                AppMsg::TrayNextMonitor => self.next_monitor(),
                AppMsg::TrayQuit => app.quit(),
                AppMsg::Arrived(m, ack) => {
                    self.last_msg = Some(m.clone());
                    self.popup_mgr.add(m);
                    let _ = ack.send(Ok(()));
                }
                AppMsg::Status(epoch, s) => {
                    if self.session_status(epoch, s) && !tray::notify_connected() {
                        self.status = "Đã kết nối, nhưng không tìm thấy cửa sổ khay.".to_string();
                        app.open_window(Window::MAIN, main_options());
                    }
                }
                AppMsg::StatusLine(s) => {
                    self.status = s;
                }
                AppMsg::RunEnded(epoch, err) => {
                    if self.session_ended(epoch, err) {
                        app.open_window(Window::MAIN, main_options());
                    }
                }
                AppMsg::PopupChanged => {}
                AppMsg::Update(event) => match event {
                    UpdateEvent::Checking => {
                        self.status = "Đang kiểm tra cập nhật…".to_string();
                    }
                    UpdateEvent::Available(tag) => {
                        self.status = format!("Có bản cập nhật {tag}; đang tải…");
                    }
                    UpdateEvent::Downloading => {
                        self.status = "Đang tải bản cập nhật…".to_string();
                    }
                    UpdateEvent::Installing => {
                        self.status = "Đang cài cập nhật và chuẩn bị khởi động lại…".to_string();
                    }
                    UpdateEvent::RestartRequired => {
                        self.status = "Đã cài cập nhật; đang khởi động lại…".to_string();
                        self.want_quit = true;
                    }
                    UpdateEvent::NoUpdate => {
                        self.status = "Đã kiểm tra: app đang ở bản mới nhất.".to_string();
                    }
                    UpdateEvent::Error(error) => {
                        self.status = format!("Cập nhật lỗi: {error}");
                    }
                },
                AppMsg::ReplyFinished {
                    idem,
                    draft,
                    revision,
                    result,
                } => {
                    self.finish_window_reply(idem, draft, revision, result);
                }
            }
        }
        // Reconcile the popup window with the card stack.
        self.toasts.sync(
            &self.popup_mgr.snapshot(),
            Instant::now(),
            winutil::animations_enabled(),
        );
        let has_cards = !self.toasts.items.is_empty();
        if has_cards && !self.popup_open {
            app.open_window(
                popup_window(),
                popup_options(
                    winutil::work_area(&self.monitor),
                    winutil::system_scale_factor(),
                ),
            );
            self.popup_open = true;
            self.popup_ready = false;
            self.popup_size = (0.0, 0.0);
            self.popup_pos = (0.0, 0.0);
        } else if !has_cards && self.popup_open {
            app.close_window(popup_window());
            self.popup_open = false;
            self.popup_ready = false;
        }
        if self.want_quit {
            app.quit();
        }
    }

    fn close_requested(&mut self, window: Window) -> bool {
        if window == popup_window() {
            self.popup_open = false;
            self.popup_ready = false;
            self.popup_mgr.clear();
            self.toasts = ToastStack::default();
        }
        if window == Window::MAIN && !self.tray_ready {
            // Without a tray icon a closed main window would strand
            // the process; quit instead (the Go build's fallback).
            self.want_quit = true;
        }
        true
    }

    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.bus.set_waker(ui.waker());
        if ui.window() == popup_window() {
            self.popup_ui(ui);
        } else {
            self.main_ui(ui);
        }
    }
}

impl NotifyApp {
    fn main_ui(&mut self, ui: &mut Ui<'_>) {
        match ui.file_dialog_outcome("load-env") {
            Some(cpui::FileDialogOutcome::Chosen([path])) => {
                self.load_settings_from(path);
            }
            Some(cpui::FileDialogOutcome::Cancelled | cpui::FileDialogOutcome::Chosen(_)) => {
                self.settings_status = "Chưa chọn file .env; form được giữ nguyên.".to_string();
            }
            Some(cpui::FileDialogOutcome::Unavailable) => {
                self.settings_status =
                    "Không thể mở hộp thoại chọn file .env; form được giữ nguyên.".to_string();
            }
            // No event (or a future CPUI outcome) must not mutate the form/status.
            _ => {}
        }
        let mut connect = false;
        let mut disconnect = false;
        let mut demo = false;
        let mut hide = false;
        let mut send_reply = false;
        let mut quote_change = None;
        let old_reply = self.reply_text.clone();
        let target = if self.reply_quoted {
            &self.quote_target
        } else {
            &self.last_msg
        };
        let can_reply = target.as_ref().map_or(true, Message::can_reply);
        let retry = self.reply_error.is_some()
            && !self.pending_idem.is_empty()
            && self.pending_target.as_ref() == target.as_ref()
            && self.pending_text == self.reply_text.trim()
            && self.pending_quoted == self.reply_quoted;
        let target_label = match target {
            Some(m) => reply_label(m),
            None => "Trả lời tin gần nhất — nhận tin mới để chọn người nhận.".to_string(),
        };
        let mut save = false;
        let mut load = false;
        let mut next_monitor = false;
        let monitors = winutil::monitors();
        let monitor_label = winutil::selected_monitor(&monitors, &self.monitor)
            .map(|monitor| format!("Màn hình thông báo: {}", monitor.device))
            .unwrap_or_else(|| "Màn hình thông báo: mặc định hệ thống".to_string());
        let status = self.status.clone();
        let settings_status = self.settings_status.clone();
        let env_label = self
            .env_path
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "Không xác định được đường dẫn .env.".to_string());
        ui.scroll().w_fill().h_fill().children(|ui| {
            ui.column().w_fill().p(16.0).gap(10.0).children(|ui| {
                ui.heading(crate::APP_TITLE);
                ui.text("Chat qua popup riêng tự vẽ (CPUI) · Rust native")
                    .muted();
                ui.separator();
                ui.text("Địa chỉ node").muted();
                ui.text_input(&mut self.node_url).max_length(4096);
                ui.text("Bearer token (ẩn; chỉ lưu khi bấm Lưu .env)")
                    .muted();
                ui.text_input(&mut self.token).password().max_length(4096);
                ui.text("Account ID — để trống: theo quyền token").muted();
                ui.text_input(&mut self.account).max_length(512);
                ui.text("Conversation ID — để trống: theo quyền token")
                    .muted();
                ui.text_input(&mut self.thread).max_length(512);
                ui.checkbox(
                    &mut self.trust_http,
                    "Cho phép HTTP riêng (LAN / Tailnet, chỉ trên mạng tin cậy)",
                );
                ui.row().gap(8.0).children(|ui| {
                    if ui.button("Lưu .env").clicked() {
                        save = true;
                    }
                    if ui.button("Nạp .env").clicked() {
                        load = true;
                    }
                });
                ui.text("Nạp: chọn file .env. Lưu/khởi động: .env cạnh executable.")
                    .muted();
                ui.text("Khởi động sẽ tự kết nối ẩn nếu .env có địa chỉ node và token.")
                    .muted();
                ui.text("Token lưu dạng văn bản thuần.").muted();
                ui.text(env_label).muted();
                if !settings_status.is_empty() {
                    ui.text(settings_status).muted();
                }
                ui.row().gap(8.0).children(|ui| {
                    if ui.button("Kết nối").primary().clicked() {
                        connect = true;
                    }
                    if ui.button("Ngắt kết nối").clicked() {
                        disconnect = true;
                    }
                });
                ui.text(status);
                ui.text(monitor_label).muted();
                if ui
                    .button("Chuyển màn hình thông báo")
                    .disabled(monitors.len() < 2)
                    .clicked()
                {
                    next_monitor = true;
                }
                ui.row().gap(8.0).children(|ui| {
                    if ui.button("Thử thông báo").clicked() {
                        demo = true;
                    }
                    if ui.button("Ẩn vào khay").clicked() {
                        hide = true;
                    }
                });
                if let Some(error) = &self.reply_error {
                    if error != &self.status {
                        ui.text(error.clone());
                    }
                    ui.text("Bản nháp vẫn giữ; kiểm tra trước khi gửi lại.")
                        .muted();
                }
                ui.text(target_label).muted();
                if can_reply && self.reply_quoted {
                    if let Some(m) = &self.quote_target {
                        ui.text(format!(
                            "Trích dẫn {}: {}",
                            m.sender,
                            display_text(&m.text, 180)
                        ))
                        .muted();
                    }
                }
                ui.row().disabled(self.reply_sending).children(|ui| {
                    if self.reply_quoted {
                        if ui.button("Huỷ trích dẫn").clicked() {
                            quote_change = Some(false);
                        }
                    } else if can_reply && ui.button("Trích dẫn tin gốc").clicked() {
                        quote_change = Some(true);
                    }
                });
                if self.reply_sending {
                    ui.text("Đang gửi trả lời…").muted();
                }
                if can_reply {
                    ui.row().gap(8.0).children(|ui| {
                        if ui
                            .text_input(&mut self.reply_text)
                            .placeholder("Nhập trả lời và Enter để gửi")
                            .max_length(900)
                            .submitted()
                        {
                            send_reply = true;
                        }
                        if ui
                            .button(if retry {
                                "Gửi lại trả lời"
                            } else {
                                "Gửi trả lời"
                            })
                            .primary()
                            .disabled(self.reply_sending)
                            .clicked()
                        {
                            send_reply = true;
                        }
                    });
                }
                ui.text("Đóng cửa sổ để chạy nền. Menu khay → Thoát để dừng.")
                    .muted();
            });
        });
        if self.reply_text != old_reply {
            self.reply_revision += 1;
        }
        if let Some(quoted) = quote_change {
            self.set_window_quote(quoted);
        }
        if send_reply {
            self.send_window_reply();
        }
        if save {
            self.save_settings();
        }
        if load {
            let mut dialog = FileDialog::open_file().title("Chọn file .env để nạp");
            // No extension filter: dotfiles such as `.env` must remain selectable.
            if let Some(dir) = self.env_path.as_deref().and_then(Path::parent) {
                dialog = dialog.directory(dir);
            }
            ui.show_file_dialog("load-env", dialog);
        }
        if next_monitor {
            self.next_monitor();
        }
        if connect {
            self.connect();
        }
        if disconnect {
            self.disconnect(true);
        }
        if demo {
            self.show_demo();
        }
        if hide {
            ui.close_window();
        }
    }

    fn popup_ui(&mut self, ui: &mut Ui<'_>) {
        let motion = ui.theme().motion > 0.0 && winutil::animations_enabled();
        self.popup_ui_at(ui, Instant::now(), motion);
    }

    fn popup_ui_at(&mut self, ui: &mut Ui<'_>, now: Instant, motion: bool) {
        let cards = self.popup_mgr.snapshot();
        let overflow = self.popup_mgr.overflow();
        self.toasts.sync(&cards, now, motion);
        let toasts = self.toasts.items.clone();
        let ids: HashSet<u64> = toasts.iter().map(|t| t.card.id).collect();
        self.editors.retain(|id, _| ids.contains(id));
        self.reaction_pickers.retain(|id| ids.contains(id));
        if toasts.is_empty() {
            self.popup_open = false;
            self.popup_ready = false;
            ui.close_window();
            return;
        }
        if !self.popup_ready {
            // CPUI presents/shows before applying frame position/size requests.
            // Keep ALL content transparent until the native window reports them
            // back; another layout pass in the same frame is not confirmation.
            self.popup_ready = ui.window_position().is_none_or(|(x, y)| {
                let (width, height) = ui.window_size();
                let tolerance = 1.0 / ui.scale_factor();
                self.popup_size.0 > 0.0
                    && (width - self.popup_size.0).abs() <= tolerance
                    && (height - self.popup_size.1).abs() <= tolerance
                    && (x - self.popup_pos.0).abs() <= tolerance
                    && (y - self.popup_pos.1).abs() <= tolerance
            });
            if !self.popup_ready {
                ui.request_repaint();
            }
        }
        let ready = self.popup_ready;
        ui.set_click_through(!ready);
        let mut open_main = false;
        let mut dismiss_all = false;
        let mut bulk_hovered = false;
        let highlighted = self.toasts.highlighted();
        let presentation_now = self.toasts.time(now);
        let mut stack_height = 0.0;
        let mut footer_height = 0.0;
        let footer_slot_height = ui.theme().control_height;
        let stack_lift = footer_slot_height * 1.5 + 42.0;
        ui.column()
            .w_fill()
            .h_fill()
            .p(6.0)
            .gap(6.0 + stack_lift)
            .opacity(if ready { 1.0 } else { 0.0 })
            .children(|ui| {
                // The viewport is bounded by the actual window; its CONTENT is
                // intrinsic/unbounded vertically, so CPUI measures wrapped text,
                // newlines, editor and error controls instead of guessing lines.
                ui.scroll().w_fill().h_fill().stick_to_end().children(|ui| {
                    let (_, content) = ui.column().w_fill().gap(6.0).children_with_response(|ui| {
                        for toast in &toasts {
                            let progress = if highlighted {
                                1.0
                            } else {
                                toast.progress(presentation_now, motion)
                            };
                            if !highlighted
                                && ((toast.exit.is_none() && progress < 1.0)
                                    || toast.exit.is_some())
                            {
                                ui.request_repaint();
                            }
                            self.card_ui(
                                ui,
                                &toast.card,
                                progress,
                                toast.exit.is_some(),
                                now,
                                motion,
                            );
                        }
                    });
                    stack_height = content.rect().h;
                });
                // Reserve the footer slot even with no actions so a single
                // toast stays at the same desktop anchor as the bottom of a stack.
                let (_, footer) = ui
                    .row()
                    .w_fill()
                    .h(footer_slot_height)
                    .gap(6.0)
                    .children_with_response(|ui| {
                        if overflow > 0 {
                            if ui
                                .button(format!("+{} thẻ ngoài stack — mở app", overflow))
                                .ghost()
                                .clicked()
                            {
                                open_main = true;
                            }
                        } else {
                            ui.spacer();
                        }
                        if cards.len() > 1 {
                            let dismiss = ui.button("Tắt hết").response();
                            bulk_hovered = dismiss.hovered();
                            dismiss_all = dismiss.clicked();
                        }
                    });
                footer_height = footer.rect().h;
            });
        if self
            .toasts
            .bulk_hover(bulk_hovered && !cards.is_empty() && !dismiss_all, now)
        {
            ui.request_repaint();
        }
        if let Some(at) = self.toasts.restore_at() {
            ui.request_repaint_after(at.saturating_duration_since(now));
        }
        if dismiss_all {
            // Explicit bulk dismissal discards current drafts/overflow, but does
            // not close the manager or disable notifications arriving later.
            self.popup_mgr.clear();
            ui.request_repaint();
        }
        if open_main {
            ui.open_window(Window::MAIN, main_options());
        }
        if stack_height > 0.0 {
            let footer_extra = footer_height + 18.0 + stack_lift;
            self.layout_popup_window(ui, stack_height + footer_extra);
        } else {
            // Response rectangles come from the preceding laid-out frame.
            ui.request_repaint();
        }
    }

    fn card_ui(
        &mut self,
        ui: &mut Ui<'_>,
        card: &Card,
        progress: f32,
        exiting: bool,
        now: Instant,
        motion: bool,
    ) {
        let mgr = self.popup_mgr.clone();
        let highlighted = self.toasts.highlighted();
        let presentation_now = self.toasts.time(now);
        let motion = motion && ui.theme().motion > 0.0;
        // Both modes cap history, leaving the header/composer and next toast
        // outside its scroll. Use the desktop, never the resized popup height.
        let history_max_height = winutil::work_area(&self.monitor)
            .map_or(240.0, |(_, top, _, bottom)| {
                240.0f32.min((bottom - top) as f32 / ui.scale_factor() * 0.3)
            });
        let editor = self
            .editors
            .entry(card.id)
            .or_insert_with(|| card.draft.clone());
        let busy = card.status == CardStatus::Sending || card.react_status == CardStatus::Sending;
        let can_reply = card.message.can_reply();
        let mut quote_change = None;
        let mut picker_open = self.reaction_pickers.contains(&card.id);
        let mut reaction = None;
        let title = if !card.message.conversation_name.is_empty() {
            card.message.conversation_name.clone()
        } else {
            card.message.sender.clone()
        };
        let time = winutil::local_hhmm(card.message.timestamp);
        let mut dismiss = false;
        let mut send = false;
        let toast = self.toasts.items.iter().find(|t| t.card.id == card.id);
        let expanded = toast.is_some_and(|t| t.expanded);
        let dimmed = toast.is_some_and(|t| t.dimmed(presentation_now));
        let theme = ui.theme();
        let content_height = toast.map_or(0.0, |t| t.content_height);
        let focus_editor = toast.is_some_and(|t| t.focus_editor);
        let compact_height = toast.map_or(0.0, |t| t.compact_history_height);
        let history_height = if !expanded && compact_height > 0.0 {
            compact_height.min(history_max_height)
        } else {
            history_max_height
        };
        let mut newest_height = 0.0;
        let mut previews_measured = true;
        let mut expand = false;
        let mut collapse = false;
        let mut hovered = false;
        let mut editor_resp = None;
        let mut measured_height = 0.0;
        let (dim, height, animating) = self
            .toasts
            .items
            .iter_mut()
            .find(|t| t.card.id == card.id)
            .map_or((0.0, content_height, false), |t| {
                t.visuals(presentation_now, motion)
            });
        if animating && !highlighted {
            ui.request_repaint();
        }
        ui.key(card.id, |ui| {
            let dim = if highlighted { 0.0 } else { dim };
            let text_opacity = 1.0 - 0.5 * dim;
            // Container opacity multiplies its surface as well as its children.
            let surface_opacity = (1.0 - 0.9 * dim) / text_opacity;
            let (_, response) = ui
                .card()
                .w_fill()
                .p(0.0)
                .gap(0.0)
                .bg(theme.surface.alpha(theme.surface.a * surface_opacity))
                .border(1, theme.border.alpha(theme.border.a * surface_opacity))
                .shadow(12, 2, theme.shadow.alpha(theme.shadow.a * surface_opacity))
                .opacity(progress * text_opacity)
                .offset(12.0 * (1.0 - progress), 0.0)
                .disabled(exiting)
                .children_with_response(|ui| {
                    // Clip only the viewport, leaving the card's shadow outside it.
                    let mut viewport = ui.column().w_fill();
                    if content_height > 0.0 {
                        viewport = viewport.h(height).overflow_hidden();
                    }
                    viewport.children(|ui| {
                        let (_, content) = ui
                            .column()
                            .w_fill()
                            .p(10.0)
                            .gap(6.0)
                            .children_with_response(|ui| {
                                ui.row().w_fill().gap(6.0).children(|ui| {
                                    ui.text(title).font_bold().truncate();
                                    ui.spacer();
                                    if card.message_count > 1 {
                                        ui.text(format!("{} tin", card.message_count)).muted();
                                    }
                                    if !time.is_empty() {
                                        ui.text(time).muted();
                                    }
                                    if ui.button("✕").ghost().clicked() {
                                        dismiss = true;
                                    }
                                });
                                ui.key("history", |ui| {
                                    let newest_start = card.messages.len().saturating_sub(5);
                                    let extent = ui
                                        .scroll()
                                        .w_fill()
                                        .max_h(history_height)
                                        .stick_to_end()
                                        .children(|ui| {
                                            let (_, content) = ui
                                                .column()
                                                .w_fill()
                                                .gap(6.0)
                                                .children_with_response(|ui| {
                                                    for (index, message) in
                                                        card.messages.iter().enumerate()
                                                    {
                                                        ui.key(index, |ui| {
                                                            let body =
                                                                toast::MessageBody::new(message);
                                                            // Plain text has no retained response rect in
                                                            // CPUI; measure its keyed container instead.
                                                            let (_, response) = ui
                                                                .column()
                                                                .w_fill()
                                                                .children_with_response(|ui| {
                                                                    if expanded {
                                                                        body.render(ui, true);
                                                                    } else {
                                                                        let preview = body.compact(
                                                                            ui.available_width(),
                                                                            ui.font_system(),
                                                                            cpui::Font::ui(
                                                                                ui.theme()
                                                                                    .font_size,
                                                                            ),
                                                                        );
                                                                        preview.render(ui, false);
                                                                    }
                                                                });
                                                            expand |= response.clicked();
                                                            if !expanded && index >= newest_start {
                                                                let height = response.rect().h;
                                                                previews_measured &= height > 0.0;
                                                                newest_height += height
                                                                    + if index > newest_start {
                                                                        6.0
                                                                    } else {
                                                                        0.0
                                                                    };
                                                            }
                                                        });
                                                    }
                                                });
                                            expand |= content.clicked();
                                            content.rect().h
                                        });
                                    // Keep an idle cue: CPUI's native scrollbar appears on
                                    // hover/scroll, while every earlier entry stays reachable.
                                    if !expanded && newest_start > 0 {
                                        ui.text(format!("+{newest_start} tin cũ hơn — cuộn lên"))
                                            .muted();
                                    } else if extent > history_height + 0.5 {
                                        ui.text("Cuộn lên để xem nội dung cũ hơn").muted();
                                    }
                                });
                                if expanded {
                                    if can_reply && card.quoted {
                                        ui.text(format!(
                                            "Trích dẫn {}: {}",
                                            card.message.sender,
                                            display_text(&card.message.text, 160)
                                        ))
                                        .muted();
                                    }
                                    ui.row().gap(6.0).disabled(busy).children(|ui| {
                                        if can_reply && card.quoted {
                                            if ui.button("Huỷ trích dẫn").clicked() {
                                                quote_change = Some(false);
                                            }
                                        } else if can_reply && ui.button("Trích dẫn").clicked() {
                                            quote_change = Some(true);
                                        }
                                        if ui.button("Cảm xúc…").clicked() {
                                            picker_open = !picker_open;
                                        }
                                    });
                                    if picker_open {
                                        for icons in REACTION_ICONS.chunks(4) {
                                            ui.row().gap(4.0).disabled(busy).children(|ui| {
                                                for icon in icons {
                                                    if ui.button(*icon).clicked() {
                                                        reaction = Some(*icon);
                                                    }
                                                }
                                            });
                                        }
                                    }
                                    match card.react_status {
                                        CardStatus::Sending => {
                                            ui.text(format!(
                                                "Đang gửi cảm xúc {}…",
                                                card.react_icon
                                            ))
                                            .muted();
                                        }
                                        CardStatus::Succeeded => {
                                            ui.text(format!(
                                                "Cảm xúc {} thành công: node đã nhận.",
                                                card.react_icon
                                            ))
                                            .muted();
                                        }
                                        CardStatus::Failed => {
                                            ui.text(format!(
                                                "Cảm xúc lỗi: {} — chọn lại để thử lại.",
                                                card.react_err
                                            ))
                                            .muted();
                                        }
                                        CardStatus::Idle => {}
                                    }
                                }
                                // Stable explicit keys keep the composer focused even when
                                // counts, timestamps or the latest sender change above it.
                                if expanded {
                                    ui.key("reply", |ui| {
                                        if can_reply {
                                            let resp = ui
                                                .text_input(editor)
                                                .placeholder("Trả lời…")
                                                .max_length(900)
                                                .response();
                                            if resp.submitted() {
                                                send = true;
                                            }
                                            editor_resp = Some(resp);
                                        }
                                        ui.row().gap(6.0).children(|ui| {
                                            if can_reply
                                                && ui
                                                    .button(if card.is_reply_retry() {
                                                        "Gửi lại"
                                                    } else {
                                                        "Gửi"
                                                    })
                                                    .primary()
                                                    .disabled(busy)
                                                    .clicked()
                                            {
                                                send = true;
                                            }
                                            if ui.button("Thu gọn").ghost().clicked() {
                                                collapse = true;
                                            }
                                        });
                                        if !card.err.is_empty() {
                                            ui.text(card.err.clone());
                                            ui.text("Bản nháp vẫn giữ; sửa hoặc gửi lại.").muted();
                                        } else if card.status == CardStatus::Sending {
                                            ui.text("Đang gửi…").muted();
                                        }
                                    });
                                }
                            });
                        measured_height = content.rect().h;
                    });
                });
            hovered = response.hovered();
            // CPUI routes child controls to themselves, not this card response.
            if response.clicked() {
                expand = true;
            }
        });
        if focus_editor && !exiting {
            if let Some(resp) = &editor_resp {
                ui.focus(resp);
            }
        }
        if let Some(toast) = self.toasts.items.iter_mut().find(|t| t.card.id == card.id) {
            if measured_height > 0.0 && (measured_height - content_height).abs() > 0.5 {
                toast.measure_height(measured_height, presentation_now, motion);
                ui.request_repaint();
            }
            if !expanded && previews_measured && (newest_height - compact_height).abs() > 0.5 {
                toast.compact_history_height = newest_height;
                ui.request_repaint();
            }
            toast.focus_editor = false;
            if !exiting && !dismiss {
                if collapse {
                    toast.expanded = false;
                } else if expand {
                    toast.expanded = true;
                    toast.focus_editor = true;
                }
                if !highlighted {
                    toast.interact(hovered, now);
                    if toast.dimmed(now) != dimmed {
                        ui.request_repaint();
                    }
                    if let Some(at) = toast.dim_at.filter(|&at| at > now) {
                        ui.request_repaint_after(at.duration_since(now));
                    }
                }
                if collapse || expand {
                    ui.request_repaint();
                }
            }
        }
        // Keep the manager's draft in sync with the editor, as the
        // Gio shell did each frame.
        let current = self.editors.get(&card.id).cloned().unwrap_or_default();
        if !exiting && current != card.draft {
            mgr.set_draft(card.id, &current);
        }
        if picker_open {
            self.reaction_pickers.insert(card.id);
        } else {
            self.reaction_pickers.remove(&card.id);
        }
        if let Some(quoted) = quote_change {
            mgr.set_quote(card.id, quoted);
        }
        if let Some(icon) = reaction {
            mgr.react(card.id, icon);
            self.reaction_pickers.remove(&card.id);
        }
        if !exiting {
            // Evaluate a completed send only after the editor's buffer above
            // reached the manager; a draft typed in this same frame survives.
            mgr.resolve_completion(card.id);
        }
        if dismiss {
            mgr.dismiss(card.id);
        }
        if send {
            mgr.send(card.id);
        }
        if !exiting {
            // Read the reconciled state, not this frame's pre-edit snapshot.
            // ACT completion clears only the unchanged attempted revision;
            // newer edits (including edit-away-then-back) remain in the manager.
            // This also covers demo sends, which complete synchronously above.
            if mgr.snapshot().iter().any(|c| {
                c.id == card.id && c.status == CardStatus::Succeeded && c.draft.is_empty()
            }) {
                if let Some(editor) = self.editors.get_mut(&card.id) {
                    editor.clear();
                }
            }
        }
    }

    /// Fit the measured content, retaining scrolling only when the physical
    /// desktop cannot contain it. Never impose a 70% cap or a minimum blank tail.
    fn layout_popup_window(&mut self, ui: &mut Ui<'_>, content_height: f32) {
        let Some(bounds) = winutil::work_area(&self.monitor) else {
            // Without desktop geometry, retain the system-default fallback.
            self.popup_ready = true;
            return;
        };
        let ((width, height), (x, y)) = toast::geometry(bounds, ui.scale_factor(), content_height);
        if (width - self.popup_size.0).abs() > 0.5 || (height - self.popup_size.1).abs() > 0.5 {
            ui.set_window_size(width, height);
            self.popup_size = (width, height);
            ui.request_repaint();
        }
        if (x - self.popup_pos.0).abs() > 0.5 || (y - self.popup_pos.1).abs() > 0.5 {
            ui.set_window_position(x, y);
            self.popup_pos = (x, y);
            ui.request_repaint();
        }
    }
}

#[cfg(test)]
mod tests;

// ---------------------------------------------------------------------------
// Entry point.

pub fn run() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let demo = args.iter().any(|a| a == "--demo");
    let tray_mode = args.iter().any(|a| a == "--tray");
    if args.iter().any(|a| a == "--update-restart") {
        // The updater launches the replacement before this process releases
        // the single-instance mutex. Give the old UI/event loop time to exit.
        std::thread::sleep(std::time::Duration::from_secs(1));
    }

    // Single instance: a replacement process waits for the old process to
    // release the mutex. A normal second launch still activates the owner and
    // exits immediately.
    let (mut mutex, mut exists) = winutil::create_mutex("Local\\ZrustNotifyCpui.SingleInstance.v1");
    if exists && args.iter().any(|a| a == "--update-restart") {
        winutil::close_mutex(mutex);
        for _ in 0..40 {
            std::thread::sleep(std::time::Duration::from_millis(250));
            let (next_mutex, next_exists) =
                winutil::create_mutex("Local\\ZrustNotifyCpui.SingleInstance.v1");
            if next_exists {
                winutil::close_mutex(next_mutex);
            } else {
                mutex = next_mutex;
                exists = false;
                break;
            }
        }
    }
    if exists {
        winutil::post_to_window(tray::TRAY_CLASS, tray::MSG_OPEN);
        return;
    }
    let _mutex = mutex;

    let bus = Arc::new(Bus::new());
    let conn: ConnSlot = Arc::new(Mutex::new(None));
    let popup_mgr = build_manager(&bus, &conn);
    let cleanup_error = update::cleanup_previous_install()
        .err()
        .map(|e| e.to_string());

    let tray_result = tray::start(bus.clone());
    let (tray_ready, tray_error) = match &tray_result {
        Ok(()) => (true, None),
        Err(e) => (false, Some(e.clone())),
    };

    let mut status = cleanup_error
        .map(|e| format!("Không thể dọn bản cập nhật cũ: {e}"))
        .unwrap_or_else(|| {
            "Chưa kết nối. Token cần data.read + data.events + zalo.act.".to_string()
        });
    if let Some(e) = &tray_error {
        status = format!(
            "App vẫn chạy nhưng không có biểu tượng khay ({}). {}",
            e,
            tray_hint()
        );
    }

    let env_path = std::env::current_exe()
        .ok()
        .and_then(|exe| settings::path_for_executable(&exe));
    let mut app = NotifyApp {
        bus,
        popup_mgr,
        conn,
        session: None,
        epoch: 0,
        node_url: "http://127.0.0.1:8790".to_string(),
        token: String::new(),
        account: String::new(),
        thread: String::new(),
        trust_http: false,
        reply_text: String::new(),
        pending_text: String::new(),
        pending_idem: String::new(),
        pending_target: None,
        pending_quoted: false,
        reply_quoted: false,
        quote_target: None,
        reply_sending: false,
        reply_error: None,
        reply_revision: 0,
        reaction_pickers: HashSet::new(),
        monitor: String::new(),
        auto_connect: false,
        auto_connect_epoch: None,
        env_path,
        settings_status: String::new(),
        last_msg: None,
        status,
        editors: HashMap::new(),
        popup_open: false,
        popup_ready: false,
        toasts: ToastStack::default(),
        popup_size: (0.0, 0.0),
        popup_pos: (0.0, 0.0),
        started: false,
        want_quit: false,
        tray_ready,
        demo_on_start: demo,
        tray_mode,
    };
    app.load_startup_settings();
    let _ = cpui::run_in_background(main_options(), app);
    // The tray thread blocks on its own message pump; end the
    // process outright once the CPUI loop is done.
    std::process::exit(0);
}

/// Why the tray may have been denied, mirroring the Go build's hint:
/// executables launched below Medium integrity (e.g. from a D:
/// drive on the owner's machine) cannot register with the shell.
fn tray_hint() -> String {
    match winutil::integrity_rid() {
        Some(rid) if rid < 8192 => "Tiến trình đang chạy dưới mức Medium integrity — hãy chạy bản đã triển khai ở %LOCALAPPDATA%\\ZrustNotifyCpui\\Zrust.NotifyCpui.exe (ổ C:) thay vì chạy từ ổ D:.".to_string(),
        _ => "Kiểm tra lại Explorer/session đăng nhập hiện tại.".to_string(),
    }
}
