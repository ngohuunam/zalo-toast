//! The CPUI application: main window, popup stack window, tray
//! wiring and the node session lifecycle. Mirrors the Go custom
//! build's app_windows.go / ui_windows.go behavior and labels.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

mod toast;
use toast::ToastStack;

use cpui::{App, AppControl, Appearance, Color, Options, Theme, Ui, Waker, Window};

use zrust_notify_cpui::cards::{Card, Manager, Status as CardStatus, REACTION_ICONS};
use zrust_notify_cpui::engine::{failure, Error, Message, Options as EngineOptions, Session};

use crate::tray;
use crate::winutil;

// ---------------------------------------------------------------------------
// Cross-thread bus into the CPUI thread.

pub enum AppMsg {
    TrayOpen,
    TrayDemo,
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
    Options::new("Zrust Notify CPUI")
        .size(720.0, 760.0)
        .min_size(430.0, 500.0)
        .appearance(Appearance::Dark)
        .themes(dark_theme(), dark_theme())
}

fn popup_options() -> Options {
    Options::new("Zrust Notify CPUI")
        .size(380.0, 240.0)
        .decorations(false)
        // CPUI keeps per-pixel alpha on Windows; blank stack space and gaps
        // must show the desktop, not the opaque dark window background.
        .transparent(true)
        .always_on_top(true)
        // The no-activate-on-show route that shipped: CPUI maps
        // Options::focused(false) to winit's with_active(false), so
        // the popup stack appears without taking keyboard focus.
        .focused(false)
        .skip_taskbar(true)
        .resizable(false)
        .appearance(Appearance::Dark)
        .themes(dark_theme(), dark_theme())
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
    status: String,
    recent: Vec<String>,
    last_msg: Option<Message>,
    editors: HashMap<u64, String>,
    popup_open: bool,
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
        self.epoch += 1;
        if let Some(s) = self.session.take() {
            s.cancel_run();
            s.close();
        }
        *self.conn.lock().unwrap() = None;
        self.popup_mgr.clear();
        if announce {
            self.status = "Đã ngắt kết nối. Nhập lại token để kết nối.".to_string();
        }
    }

    fn connect(&mut self) {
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
        self.token.clear();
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
}

impl App for NotifyApp {
    fn update(&mut self, app: &mut AppControl<'_>) {
        self.bus.set_waker(app.waker());
        if !self.started {
            self.started = true;
            if self.demo_on_start {
                self.show_demo();
            }
            if !self.tray_mode || !self.tray_ready {
                app.open_window(Window::MAIN, main_options());
            }
        }
        for msg in self.bus.drain() {
            match msg {
                AppMsg::TrayOpen => {
                    app.open_window(Window::MAIN, main_options());
                }
                AppMsg::TrayDemo => self.show_demo(),
                AppMsg::TrayQuit => app.quit(),
                AppMsg::Arrived(m, ack) => {
                    let line = format!(
                        "{}: {}",
                        display_text(&m.sender, 120),
                        display_text(&m.text, 600)
                    );
                    self.recent.push(line);
                    if self.recent.len() > 12 {
                        self.recent.remove(0);
                    }
                    self.last_msg = Some(m.clone());
                    self.popup_mgr.add(m);
                    let _ = ack.send(Ok(()));
                }
                AppMsg::Status(epoch, s) => {
                    if epoch == self.epoch {
                        self.status = s;
                    }
                }
                AppMsg::StatusLine(s) => {
                    self.status = s;
                }
                AppMsg::RunEnded(epoch, err) => {
                    if epoch == self.epoch {
                        if let Some(s) = self.session.take() {
                            s.close();
                        }
                        *self.conn.lock().unwrap() = None;
                        self.popup_mgr.clear();
                        if let Some(e) = err {
                            self.status = format!("Kết nối dừng: {}", e);
                        }
                    }
                }
                AppMsg::PopupChanged => {}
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
            app.open_window(popup_window(), popup_options());
            self.popup_open = true;
            self.popup_size = (0.0, 0.0);
            self.popup_pos = (0.0, 0.0);
        } else if !has_cards && self.popup_open {
            app.close_window(popup_window());
            self.popup_open = false;
        }
        if self.want_quit {
            app.quit();
        }
    }

    fn close_requested(&mut self, window: Window) -> bool {
        if window == popup_window() {
            self.popup_open = false;
            self.popup_mgr.clear();
            self.toasts.items.clear();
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
        let status = self.status.clone();
        let recent = self.recent.clone();
        ui.column()
            .w_fill()
            .h_fill()
            .p(16.0)
            .gap(10.0)
            .children(|ui| {
                ui.heading("Zrust Notify CPUI");
                ui.text("Chat qua popup riêng tự vẽ (CPUI) · Rust native")
                    .muted();
                ui.separator();
                ui.text("Địa chỉ node").muted();
                ui.text_input(&mut self.node_url).max_length(4096);
                ui.text("Bearer token (chỉ giữ trong RAM)").muted();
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
                    if ui.button("Kết nối").primary().clicked() {
                        connect = true;
                    }
                    if ui.button("Ngắt kết nối").clicked() {
                        disconnect = true;
                    }
                    if ui.button("Thử thông báo").clicked() {
                        demo = true;
                    }
                    if ui.button("Ẩn vào khay").clicked() {
                        hide = true;
                    }
                });
                ui.separator();
                ui.text(status);
                if let Some(error) = &self.reply_error {
                    if error != &self.status {
                        ui.text(error.clone());
                    }
                    ui.text("Bản nháp vẫn giữ; kiểm tra trước khi gửi lại.")
                        .muted();
                }
                ui.text("Tin gần đây (trong RAM)").muted();
                if recent.is_empty() {
                    ui.text("Chưa có tin nào trong phiên này.").muted();
                } else {
                    for line in &recent {
                        ui.text(line.clone()).muted();
                    }
                }
                ui.separator();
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
        if self.reply_text != old_reply {
            self.reply_revision += 1;
        }
        if let Some(quoted) = quote_change {
            self.set_window_quote(quoted);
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
        if send_reply {
            self.send_window_reply();
        }
        if hide {
            ui.close_window();
        }
    }

    fn popup_ui(&mut self, ui: &mut Ui<'_>) {
        let cards = self.popup_mgr.snapshot();
        let overflow = self.popup_mgr.overflow();
        let now = Instant::now();
        let motion = ui.theme().motion > 0.0 && winutil::animations_enabled();
        self.toasts.sync(&cards, now, motion);
        let toasts = self.toasts.items.clone();
        let ids: HashSet<u64> = toasts.iter().map(|t| t.card.id).collect();
        self.editors.retain(|id, _| ids.contains(id));
        self.reaction_pickers.retain(|id| ids.contains(id));
        if toasts.is_empty() {
            self.popup_open = false;
            ui.close_window();
            return;
        }
        let mut open_main = false;
        let mut dismiss_all = false;
        let mut stack_height = 0.0;
        let mut footer_height = 0.0;
        ui.column()
            .w_fill()
            .h_fill()
            .p(6.0)
            .gap(6.0)
            .children(|ui| {
                // The viewport is bounded by the actual window; its CONTENT is
                // intrinsic/unbounded vertically, so CPUI measures wrapped text,
                // newlines, editor and error controls instead of guessing lines.
                ui.scroll().w_fill().h_fill().stick_to_end().children(|ui| {
                    let (_, content) = ui.column().w_fill().gap(6.0).children_with_response(|ui| {
                        for toast in &toasts {
                            let progress = toast.progress(now, motion);
                            if (toast.exit.is_none() && progress < 1.0) || toast.exit.is_some() {
                                ui.request_repaint();
                            }
                            self.card_ui(ui, &toast.card, progress, toast.exit.is_some());
                        }
                    });
                    stack_height = content.rect().h;
                });
                let (_, footer) = ui.row().w_fill().gap(6.0).children_with_response(|ui| {
                    if overflow > 0 {
                        if ui
                            .button(format!("+{} tin nữa — mở app để xem", overflow))
                            .ghost()
                            .clicked()
                        {
                            open_main = true;
                        }
                    } else {
                        ui.spacer();
                    }
                    if ui.button("Tắt hết").clicked() {
                        dismiss_all = true;
                    }
                });
                footer_height = footer.rect().h;
            });
        if dismiss_all {
            // Explicit bulk dismissal discards current drafts/overflow, but does
            // not close the manager or disable notifications arriving later.
            self.popup_mgr.clear();
            ui.request_repaint();
        }
        if open_main {
            ui.open_window(Window::MAIN, main_options());
        }
        if stack_height > 0.0 && footer_height > 0.0 {
            self.layout_popup_window(ui, stack_height + footer_height + 18.0);
        } else {
            // Response rectangles come from the preceding laid-out frame.
            ui.request_repaint();
        }
    }

    fn card_ui(&mut self, ui: &mut Ui<'_>, card: &Card, progress: f32, exiting: bool) {
        let mgr = self.popup_mgr.clone();
        let editor = self
            .editors
            .entry(card.id)
            .or_insert_with(|| card.draft.clone());
        // The manager owns the draft, including clearing only the sent revision.
        *editor = card.draft.clone();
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
        let body = if card.message.is_group && !card.message.sender.is_empty() {
            format!("{}: {}", card.message.sender, card.message.text)
        } else {
            card.message.text.clone()
        };
        let mut dismiss = false;
        let mut send = false;
        let mut focus_editor = false;
        let mut editor_resp = None;
        ui.key(card.id, |ui| {
            ui.card()
                .w_fill()
                .p(10.0)
                .gap(6.0)
                .opacity(progress)
                .offset(12.0 * (1.0 - progress), 0.0)
                .disabled(exiting)
                .children(|ui| {
                    let (_, head_resp) =
                        ui.column().w_fill().gap(2.0).children_with_response(|ui| {
                            ui.row().w_fill().gap(6.0).children(|ui| {
                                ui.text(title);
                                ui.spacer();
                                if !time.is_empty() {
                                    ui.text(time).muted();
                                }
                                if ui.button("✕").ghost().clicked() {
                                    dismiss = true;
                                }
                            });
                            ui.text(body).muted();
                        });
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
                            ui.text(format!("Đang gửi cảm xúc {}…", card.react_icon))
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
                        if head_resp.clicked() {
                            focus_editor = true;
                        }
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
                        match card.status {
                            CardStatus::Sending => {
                                ui.text("Đang gửi…").muted();
                            }
                            CardStatus::Failed => {
                                ui.text(card.err.clone());
                                ui.text("Bản nháp vẫn giữ; sửa hoặc gửi lại.").muted();
                            }
                            CardStatus::Succeeded => {
                                ui.text(
                                    "Trả lời thành công: node đã nhận; chưa xác nhận giao tin.",
                                )
                                .muted();
                            }
                            CardStatus::Idle => {}
                        }
                    });
                });
        });
        if focus_editor {
            if let Some(resp) = &editor_resp {
                ui.focus(resp);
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
        if dismiss {
            mgr.dismiss(card.id);
        }
        if send {
            mgr.send(card.id);
        }
    }

    /// Fit the measured content, retaining scrolling only when the physical
    /// desktop cannot contain it. Never impose a 70% cap or a minimum blank tail.
    fn layout_popup_window(&mut self, ui: &mut Ui<'_>, content_height: f32) {
        let Some(work_area) = winutil::work_area() else {
            return;
        };
        let ((width, height), (x, y)) =
            toast::geometry(work_area, ui.scale_factor(), content_height);
        if (width - self.popup_size.0).abs() > 0.5 || (height - self.popup_size.1).abs() > 0.5 {
            ui.set_window_size(width, height);
            self.popup_size = (width, height);
            ui.request_repaint();
        }
        if (x - self.popup_pos.0).abs() > 0.5 || (y - self.popup_pos.1).abs() > 0.5 {
            ui.set_window_position(x, y);
            self.popup_pos = (x, y);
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

    // Single instance: forward to the running instance and exit.
    let (_mutex, exists) = winutil::create_mutex("Local\\ZrustNotifyCpui.SingleInstance.v1");
    if exists {
        winutil::post_to_window(tray::TRAY_CLASS, tray::MSG_OPEN);
        return;
    }

    let bus = Arc::new(Bus::new());
    let conn: ConnSlot = Arc::new(Mutex::new(None));
    let popup_mgr = build_manager(&bus, &conn);

    let tray_result = tray::start(bus.clone());
    let (tray_ready, tray_error) = match &tray_result {
        Ok(()) => (true, None),
        Err(e) => (false, Some(e.clone())),
    };

    let mut status = "Chưa kết nối. Token cần data.read + data.events + zalo.act.".to_string();
    if let Some(e) = &tray_error {
        status = format!(
            "App vẫn chạy nhưng không có biểu tượng khay ({}). {}",
            e,
            tray_hint()
        );
    }

    let app = NotifyApp {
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
        status,
        recent: Vec::new(),
        last_msg: None,
        editors: HashMap::new(),
        popup_open: false,
        toasts: ToastStack::default(),
        popup_size: (0.0, 0.0),
        popup_pos: (0.0, 0.0),
        started: false,
        want_quit: false,
        tray_ready,
        demo_on_start: demo,
        tray_mode,
    };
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
