//! The CPUI application: main window, popup stack window, tray
//! wiring and the node session lifecycle. Mirrors the Go custom
//! build's app_windows.go / ui_windows.go behavior and labels.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

#[path = "app/toast.rs"]
mod toast;
use toast::ToastStack;

#[path = "app/node_ui.rs"]
mod node_ui;

use cpui::{
    App, AppControl, Appearance, Bitmap, Color, FileDialog, Options, Place, Theme, Ui, Waker, Window,
};

use zrust_notify_cpui::cards::{
    reaction_glyph, Alert, AlertKind, Card, Manager, Status as CardStatus, ALERT_RECOVERY_MS,
    REACTION_PICKER_ICONS,
};
use zrust_notify_cpui::conn_status::{ConnState, ConnectionTracker};
use zrust_notify_cpui::contacts::{Contact, Directory, LoadFailure};
use zrust_notify_cpui::engine::{
    failure, warning_summary, Attachment, Error, HealthUpdate, LoginUpdate, Message,
    NodeCheckSnapshot, Options as EngineOptions, PreflightOutcome, Session, STATUS_CONNECTED,
};
use zrust_notify_cpui::file_dl::{FileDownloadState, FileDownloads};
use zrust_notify_cpui::settings::{self, Settings};
use zrust_notify_cpui::toast_lock;
use zrust_notify_cpui::winpos;
use zrust_notify_cpui::update::{self, UpdateEvent};
use zrust_notify_cpui::changelog;
use zrust_notify_cpui::chat_history::ChatHistory;
use zrust_notify_cpui::chatwindow::{self, ChatPositions, ChatVm, ChatWindows};

const NODE_METADATA_TEXT: Color = Color::hex(0xc7d0da);
const NODE_METADATA_WARNING: Color = Color::hex(0xf5c46b);
const NODE_METADATA_GREEN: Color = Color::hex(0x4ade80);
const NODE_METADATA_GRAY: Color = Color::hex(0xaeb8c5);

use crate::tray;
use crate::winutil;

// ---------------------------------------------------------------------------
// Cross-thread bus into the CPUI thread.

pub enum AppMsg {
    TrayOpen,
    Contacts,
    /// Header × clicked: turn background run off, close panel, persist closed.
    ContactsCloseExplicit,
    /// Esc / 1-second pointer leave: hide panel, stay enabled (✓ kept), no persist.
    ContactsHideTemp,
    /// Mouse entered the left dock edge while enabled+hidden: show panel.
    /// Bubble Danh bạ được bấm: mở panel (slide-in + load), bubble ẩn.
    ContactsBubbleClick,
    /// Deferred no-op wake: the Open/Show visibility check runs at the top of
    /// the NEXT update (CPUI applies open/show requests after update returns).
    ContactsOpenCheck,
    /// The contacts panel was (re)shown: load the full node directory.
    LoadContacts,
    ContactSelected(u64, Contact),
    /// Dedicated “Lọc hội thoại” row action (not ordinary row selection).
    ContactFilterSelected(u64, Contact),
    ContactFilter(u64, Contact),
    ShortcutPopup,
    TrayDemo,
    TrayCheckUpdate,
    TrayChangelog,
    InstallUpdate,
    TrayNextMonitor,
    TrayQuit,
    /// A message arrived; the engine thread blocks on the ack so the
    /// cursor only commits after the card exists (Go semantics).
    /// Tagged with the connection epoch like every other session
    /// signal, so a queued delivery from a superseded session
    /// cannot clear the new session's link alert.
    Arrived(u64, Message, mpsc::Sender<Result<(), Error>>),
    /// Session status line, tagged with the connection epoch.
    Status(u64, String),
    /// A connection-health transition from the node itself
    /// (zrust CONNECTION-HEALTH), tagged with the connection epoch.
    Health(u64, HealthUpdate),
    /// A QR-login progress step from the node's login session
    /// (zrust QR-LOGIN-SPEED §2A), tagged with the connection epoch.
    Login(u64, LoginUpdate),
    /// A one-off login HTTP call finished (start or state read).
    LoginCall(u64, Result<LoginUpdate, Error>),
    /// "Kiểm lại ngay" manifest poll finished (unfit-c), on a worker thread.
    Recheck(u64, Result<NodeCheckSnapshot, Error>),
    /// Untagged status line (send outcomes, demo, tray problems).
    StatusLine(String),
    /// Panel row icon toggled (pin / filter / auto-image) without opening.
    ContactToggle(u64, Contact, crate::contacts_panel_state::ToggleKind),
    /// Panel asked for the next directory page (scroll-to-load-more).
    ContactsNextPage,
    /// Panel retry button after a failed page load.
    ContactsRetry,
    /// Footer "Tải lại": explicit first-page reload keeping rows, regardless TTL.
    ContactsReloadFirstPage,
    /// A node-directory page (or its failure) arrived from the loader
    /// thread. The generation guards against stale account/session.
    ContactsPage(u64, Result<crate::contacts::NodePage, crate::contacts::LoadFailure>),
    /// The session thread ended; carries its error, if any.
    RunEnded(u64, Option<Error>),
    /// The popup card set changed.
    PopupChanged,
    InteractionState(u64, String, Result<Message, Error>),
    Update(UpdateEvent),
    /// Nút phóng trên thẻ toast: mở/focus cửa sổ chat (account, conv, title, can_reply).
    ChatExpand(String, String, String, bool),
    /// Hành động từ cửa sổ chat (account, conv, action).
    ChatAction(String, String, crate::chatwindow_cpui::Action),
    /// Lịch sử RAM vừa đổi (open/load_more/retry xong) — vẽ lại cửa sổ.
    ChatHistoryChanged(String, String),
    /// Kết quả gửi tin từ composer cửa sổ chat (account, conv, cli_msg_id, result).
    ChatSendResult(String, String, String, Result<(), String>),
    /// Update-only status, including attempts made while an operation is busy.
    UpdateStatus(String),
    UpdateReady(update::Release),
}

const ARRIVED_QUEUE_CAPACITY: usize = 64;
const ARRIVED_ACK_TIMEOUT: Duration = Duration::from_secs(2);

pub struct Bus {
    inbox: Mutex<VecDeque<AppMsg>>,
    waker: Mutex<Option<Waker>>,
    arrival_overflows: std::sync::atomic::AtomicUsize,
}

impl Bus {
    fn new() -> Self {
        Bus {
            inbox: Mutex::new(VecDeque::new()),
            waker: Mutex::new(None),
            arrival_overflows: std::sync::atomic::AtomicUsize::new(0),
        }
    }

    fn push_arrived(&self, epoch: u64, message: Message) -> Result<mpsc::Receiver<Result<(), Error>>, Error> {
        let (tx, rx) = mpsc::channel::<Result<(), Error>>();
        let mut inbox = self.inbox.lock().unwrap_or_else(|e| e.into_inner());
        let queued = inbox.iter().filter(|msg| matches!(msg, AppMsg::Arrived(..))).count();
        if queued >= ARRIVED_QUEUE_CAPACITY {
            let count = self.arrival_overflows.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
            eprintln!("SSE UI delivery queue full; frame left unacknowledged (overflow #{count}).");
            return Err(failure(
                "DELIVERY_QUEUE_FULL",
                "The UI delivery queue is full; this message remains replayable.",
            ));
        }
        inbox.push_back(AppMsg::Arrived(epoch, message, tx));
        drop(inbox);
        if let Some(w) = self.waker.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            w.wake();
        }
        Ok(rx)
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

use zrust_notify_cpui::media::{MediaVariant, MediaState, MANUAL_RETRY};
use zrust_notify_cpui::image_prefs::ImagePrefs;

// Length-prefix the account so arbitrary delimiters in either ID are safe.
fn image_identity(message: &Message) -> (String, String) {
    let kind = if message.is_group { "group" } else { "direct" };
    let conversation = format!("{kind}:{}", message.conversation_id);
    let owner = format!("{}:{}{conversation}", message.account.len(), message.account);
    (conversation, owner)
}

// CPUI clones the same Arc<[u8]> held by MediaCache. Keep bitmap handles
// only while pinned, dropping them before allowing eviction of the pixels.
#[derive(Default)]
struct ToastImages {
    cache: zrust_notify_cpui::media::MediaCache,
    bitmaps: HashMap<String, Bitmap>,
    visible: HashSet<String>,
    full: Option<Bitmap>,
    viewer: Option<zrust_notify_cpui::engine::Media>,
    viewer_owner: String,
    retry_thumbnails: HashSet<(String, String)>,
}
impl ToastImages {
    fn close_viewer(&mut self) {
        self.full = None;
        self.viewer = None;
        self.cache.set_viewer(None);
    }

    fn finish_frame(&mut self) {
        self.bitmaps.retain(|url, _| self.visible.contains(url));
        self.retry_thumbnails.retain(|(url, _)| self.visible.contains(url));
        self.cache.finish_frame(&self.visible);
        self.visible.clear();
    }
}
thread_local! {
    static TOAST_IMAGES: std::cell::RefCell<ToastImages> =
        std::cell::RefCell::new(ToastImages::default());
}

fn image_window() -> Window { Window::named("toast-image") }

fn bitmap_for(
    url: &str, visible: bool, variant: MediaVariant, owner: &str, auto: bool, manual: bool,
) -> (Option<Bitmap>, String) {
    TOAST_IMAGES.with(|images| {
        let mut images = images.borrow_mut();
        let authorized = images.cache.is_authorized(url, variant, owner);
        if !visible {
            return match images.bitmaps.get(url).filter(|_| authorized) {
                Some(bitmap) => (Some(bitmap.clone()), String::new()),
                None => (None, "Ảnh — chưa tải".into()),
            };
        }
        let handle = match variant {
            MediaVariant::Thumbnail => {
                images.visible.insert(url.to_owned());
                images.cache.pin_thumbnail(url);
                images.bitmaps.get(url)
            }
            MediaVariant::Full => images.full.as_ref(),
        };
        // New owners must pass through request_gated to record their grant.
        if let Some(bitmap) = handle.filter(|_| authorized && !manual) {
            images.cache.contains_variant(url, variant);
            return (Some(bitmap.clone()), String::new());
        }
        match images.cache.request_gated(url, variant, visible, owner, auto, manual) {
            // The cache also uses Loading for a missing entry. Do not poll a blocked URL.
            MediaState::Loading if !auto && !images.cache.is_authorized(url, variant, owner) =>
                (None, "Ảnh — chưa tải".into()),
            MediaState::Ready { width, height, rgba } => {
                let Some(bitmap) = Bitmap::from_rgba(width, height, rgba) else {
                    return (None, "Không đọc được ảnh".into());
                };
                match variant {
                    MediaVariant::Thumbnail => { images.bitmaps.insert(url.to_owned(), bitmap.clone()); }
                    MediaVariant::Full => images.full = Some(bitmap.clone()),
                }
                (Some(bitmap), String::new())
            }
            MediaState::Error(error) => (None, error),
            MediaState::Loading => (None, "Đang tải ảnh…".into()),
        }
    })
}

fn reveal_manual_image(dimmed: bool, highlighted: bool, read: bool) -> bool {
    dimmed && !highlighted && !read
}

#[cfg(test)]
#[test]
fn imgbudget_c_compact_manual_image_expands_once() {
    assert!(reveal_manual_image(true, false, false));
    assert!(!reveal_manual_image(true, false, true));
    assert!(!reveal_manual_image(false, false, false));
    assert!(!reveal_manual_image(true, true, false));
}

#[cfg(test)]
fn toast_image_ui(
    ui: &mut Ui<'_>, media: &zrust_notify_cpui::engine::Media, visible: bool, owner: &str, auto: bool,
) {
    image_row(ui, media, visible, owner, auto, "", None, 0.0);
}

fn image_row(
    ui: &mut Ui<'_>, media: &zrust_notify_cpui::engine::Media, visible: bool, owner: &str,
    auto: bool, sender: &str, prefs_error: Option<&str>, actions_w: f32,
) -> Option<cpui::Response> {
    image_row_dimmed(ui, media, visible, owner, auto, sender, prefs_error, actions_w, false)
}

fn image_row_dimmed(
    ui: &mut Ui<'_>, media: &zrust_notify_cpui::engine::Media, visible: bool, owner: &str,
    auto: bool, sender: &str, prefs_error: Option<&str>, actions_w: f32, dimmed: bool,
) -> Option<cpui::Response> {
    let url = media.thumbnail_url();
    let width = ui.available_width().max(1.0);
    let (bitmap, status) = bitmap_for(url, visible, MediaVariant::Thumbnail, owner, auto, false);
    if let Some(bitmap) = bitmap {
        if !sender.is_empty() {
            ui.text(sender).font_bold().w_fill().truncate();
        }
        let (bw, bh) = bitmap.size();
        let (w, h) = toast::image_slot(media.width, media.height, width);
        let scale = (w / bw as f32).min(h.min(56.0) / bh as f32);
        ui.column().w(width).h(56.0).overflow_hidden().center().children(|ui| {
            ui.image(&bitmap).size(bw as f32 * scale, bh as f32 * scale).alt("Ảnh — bấm để xem lớn");
        });
        return None;
    }
    let loading = status == "Đang tải ảnh…";
    let failed = if status == "Ảnh — chưa tải" {
        TOAST_IMAGES.with(|images| images.borrow().retry_thumbnails.contains(&(url.to_owned(), owner.to_owned())))
    } else { !loading && !status.is_empty() };
    let mut theme = ui.theme();
    theme.control_height_sm = MESSAGE_LINE_HEIGHT;
    let line = MESSAGE_LINE_HEIGHT / theme.text_scale;
    let font = cpui::Font::ui(theme.font_size * theme.text_scale);
    let marker = "[Ảnh]";
    let prefix = if sender.is_empty() { String::new() } else { format!("{sender}: ") };
    let fonts = ui.font_system();
    // On narrow cards the overlay ends before the arrow. Give the sender
    // the entire remaining line, including when neighbouring actions grow.
    let narrow = width < NARROW_IMAGE_WIDTH;
    let reserve = fonts.measure(font, marker) + MESSAGE_LINE_HEIGHT + 32.0 + actions_w;
    let fits = fonts.measure(font.bold(), &prefix) + reserve <= width;
    let button = ui.row().w_fill().h(MESSAGE_LINE_HEIGHT).gap(4.0).children(|ui| {
        if narrow {
            if loading || failed {
                ui.text(if loading { "…" } else { "!" }).line_height(line);
            }
            ui.text(prefix.as_str()).font_bold().w_fill().truncate();
            ui.text(marker).muted().line_height(line);
        } else if fits {
            ui.rich_text::<()>(|text| {
                text.bold(prefix.as_str()).text_color(theme.foreground);
                text.text(marker);
            }).muted().line_height(line).line_clamp(1);
        } else {
            ui.text(prefix.as_str()).font_bold().w((width - reserve).max(1.0)).truncate();
            ui.text(marker).muted().line_height(line);
        }
        let button = ui.with_theme(theme, |ui| {
            let button = ui.button("↓").small().icon(cpui::IconName::Download).icon_only();
            // A dimmed card must not keep a solid button fill: ghost has no
            // background at rest, so only the glyph follows the card's own
            // opacity fade (owner screenshot: solid black download buttons
            // on an otherwise faded card). Hover/bright restores the fill.
            let button = if dimmed { button.ghost() } else if auto { button.primary() } else if narrow { button.ghost() } else { button.outline() };
            let state = if auto { "bật" } else { "tắt" };
            let detail = prefs_error.unwrap_or(if failed { "Tải lỗi. Bấm lại để thử lại." }
                else if loading { "Đang tải ảnh…" } else { "" });
            button.tooltip(format!("Tự tải ảnh đang {state}. Bấm trái tải ảnh, chuột phải bật/tắt tự tải. {detail}")).response()
        });
        if !narrow && (loading || failed) {
            ui.text(if loading { "…" } else { "!" }).line_height(line);
        }
        button
    });
    if visible && button.clicked() && !loading {
        let (_, result) = bitmap_for(url, true, MediaVariant::Thumbnail, owner, false, true);
        TOAST_IMAGES.with(|images| {
            let mut images = images.borrow_mut();
            let key = (url.to_owned(), owner.to_owned());
            if result == MANUAL_RETRY { images.retry_thumbnails.insert(key); }
            else { images.retry_thumbnails.remove(&key); }
        });
        ui.request_repaint();
    }
    if visible && loading { ui.request_repaint_after(Duration::from_millis(100)); }
    Some(button)
}

fn file_key(message: &Message, attachment: &Attachment) -> String {
    format!(
        "{}:{}|{}:{}|{}:{}|{}",
        message.account.len(), message.account,
        message.conversation_id.len(), message.conversation_id,
        message.message_id.len(), message.message_id,
        attachment.href
    )
}

/// One in-row download button for every attachment with an href. The text
/// column always reserves `22 + 4 + actions_w`, so hover/loading/saved/failed
/// never change text wrap, row height or card height. Locked groups still get
/// the button (it never depends on can_reply). Right click is a no-op.
fn file_row(
    ui: &mut Ui<'_>, attachment: &Attachment, body: &toast::MessageBody, read_open: bool,
    preview_lines: usize, dimmed: bool, actions_w: f32, key: &str, downloads: &FileDownloads,
) -> Option<cpui::Response> {
    let width = ui.available_width().max(1.0);
    let narrow = width < NARROW_IMAGE_WIDTH;
    let reserve = MESSAGE_LINE_HEIGHT + 4.0 + actions_w;
    let text_w = (width - reserve).max(1.0);
    let state = downloads.state(key);
    let loading = matches!(state, FileDownloadState::Loading { .. });
    let glyph = state.glyph();
    let tooltip = state.tooltip(&attachment.title);
    let mut theme = ui.theme();
    theme.control_height_sm = MESSAGE_LINE_HEIGHT;
    let button = ui.row().w_fill().gap(4.0).items_start().children(|ui| {
        ui.column().w(text_w).children(|ui| {
            if read_open {
                body.render(ui, true);
            } else {
                let preview = body.compact_lines(
                    ui.available_width(), ui.font_system(),
                    cpui::Font::ui(ui.theme().font_size * ui.theme().text_scale),
                    preview_lines,
                );
                preview.render_lines(ui, Some(preview_lines));
            }
        });
        ui.with_theme(theme, |ui| {
            let button = if glyph == "↓" {
                ui.button("↓").small().icon(cpui::IconName::Download).icon_only()
            } else {
                ui.button(glyph).small().w(MESSAGE_LINE_HEIGHT)
            };
            let button = if dimmed || narrow { button.ghost() } else { button.outline() };
            button.tooltip(tooltip).response()
        })
    });
    if button.clicked() && !loading {
        match downloads.state(key) {
            FileDownloadState::Idle | FileDownloadState::Failed { .. } => {
                let dir = winutil::downloads_dir().and_then(|dir| {
                    std::fs::create_dir_all(&dir)
                        .map_err(|e| format!("Không ghi được file vào Downloads: {e}"))?;
                    Ok(dir)
                });
                match dir {
                    Ok(dir) => downloads.start(key.to_string(), attachment.href.clone(), attachment.title.clone(), dir),
                    Err(reason) => downloads.fail(key, &reason),
                }
            }
            FileDownloadState::Saved { path } => {
                if path.exists() {
                    let _ = winutil::reveal_in_explorer(&path);
                } else {
                    downloads.mark_missing(key);
                }
            }
            FileDownloadState::Loading { .. } => {}
        }
        ui.request_repaint();
    }
    if loading { ui.request_repaint_after(Duration::from_millis(100)); }
    Some(button)
}

fn open_image(ui: &mut Ui<'_>, media: zrust_notify_cpui::engine::Media, owner: String) {
    // Prefer decoded dimensions if already available; wire dimensions can be unknown.
    let dimensions = TOAST_IMAGES.with(|images| {
        let mut images = images.borrow_mut();
        images.close_viewer();
        images.cache.set_viewer(Some(&media.href));
        images.viewer_owner = owner;
        // Opening an already displayed image is a single explicit full-size request.
        let dimensions = match images.cache.request_gated(
            &media.href, MediaVariant::Full, true, &images.viewer_owner, false, true,
        ) {
            MediaState::Ready { width, height, .. } => (width, height),
            _ => (media.width, media.height),
        };
        images.viewer = Some(media);
        (dimensions.0 as f32, dimensions.1 as f32)
    });
    let viewport = winutil::work_area("").map(|(left, top, right, bottom)| {
        let scale = winutil::system_scale_factor().max(1.0);
        ((right - left) as f32 / scale, (bottom - top) as f32 / scale)
    }).unwrap_or((1280.0, 960.0));
    let size = zrust_notify_cpui::image_viewer::window_size(dimensions, viewport);
    ui.open_window(image_window(), image_viewer_options(size));
}

/// Mở viewer ảnh từ cửa sổ chat: dùng lại TOAST_IMAGES + image_viewer geometry
/// và cửa sổ viewer hiện có, nhưng mở bằng AppControl (chat_action không có Ui).
fn open_chat_image(app: &mut AppControl<'_>, media: zrust_notify_cpui::engine::Media, owner: String) {
    let dimensions = TOAST_IMAGES.with(|images| {
        let mut images = images.borrow_mut();
        images.close_viewer();
        images.cache.set_viewer(Some(&media.href));
        images.viewer_owner = owner;
        let dimensions = match images.cache.request_gated(
            &media.href, MediaVariant::Full, true, &images.viewer_owner, false, true,
        ) {
            MediaState::Ready { width, height, .. } => (width, height),
            _ => (media.width, media.height),
        };
        images.viewer = Some(media);
        (dimensions.0 as f32, dimensions.1 as f32)
    });
    let viewport = winutil::work_area("").map(|(left, top, right, bottom)| {
        let scale = winutil::system_scale_factor().max(1.0);
        ((right - left) as f32 / scale, (bottom - top) as f32 / scale)
    }).unwrap_or((1280.0, 960.0));
    let size = zrust_notify_cpui::image_viewer::window_size(dimensions, viewport);
    app.open_window(image_window(), image_viewer_options(size));
}

fn image_viewer_options(size: (f32, f32)) -> Options {
    Options::new("Xem ảnh — Esc để đóng")
        .size(size.0, size.1).min_size(120.0, 90.0)
        .skip_taskbar(true)
        .appearance(Appearance::Dark)
}

fn image_viewer_ui(ui: &mut Ui<'_>) {
    if ui.input().keys.contains(&cpui::Key::Escape) {
        TOAST_IMAGES.with(|images| images.borrow_mut().close_viewer());
        ui.close_window();
        return;
    }
    let media = TOAST_IMAGES.with(|images| images.borrow().viewer.clone());
    let Some(media) = media else { ui.close_window(); return; };
    let window = ui.window_size();
    let owner = TOAST_IMAGES.with(|images| images.borrow().viewer_owner.clone());
    let (bitmap, status) = bitmap_for(&media.href, true, MediaVariant::Full, &owner, false, false);
    let status = if status == "Ảnh — chưa tải" {
        "Đang bận — đóng và mở lại để thử lại".to_owned()
    } else { status };
    let dimensions = bitmap.as_ref().map(|bitmap| bitmap.size())
        .unwrap_or((media.width, media.height));
    let rect = zrust_notify_cpui::image_viewer::image_rect(
        (dimensions.0 as f32, dimensions.1 as f32), window);
    // Dismiss on an outside press, not a release after dragging the image out.
    if ui.input().pressed && ui.input().pointer.is_some_and(|point| {
        zrust_notify_cpui::image_viewer::outside_image(point, rect)
    }) {
        TOAST_IMAGES.with(|images| images.borrow_mut().close_viewer());
        ui.close_window();
        return;
    }
    if let Some(bitmap) = bitmap {
        // A layout-only overlay: no panel, border, header or second close control.
        ui.overlay(Place::At(rect.0, rect.1)).w(rect.2).h(rect.3).children(|ui| {
            // CPUI routes decorative image presses to its nearest responsive container.
            // This transparent hit region has exactly the image bounds, not a card surface.
            let (_, image) = ui.column().w(rect.2).h(rect.3).children_with_response(|ui| {
                ui.image(&bitmap).size(rect.2, rect.3).alt("Ảnh kích thước lớn");
            });
            ui.drag_out(&image, || cpui::DragOut::text(&media.href));
        });
    } else {
        ui.overlay(Place::At(0.0, 0.0)).w(window.0).h(window.1).center().children(|ui| {
            ui.text(&status).muted();
            if status == "Đang tải ảnh…" {
                ui.progress(None).w(160.0);
                ui.request_repaint_after(Duration::from_millis(100));
            }
        });
    }
}

fn changelog_window() -> Window { Window::named("toast-changelog") }

fn changelog_options() -> Options {
    Options::new("Nhật ký thay đổi — Zalo Toast")
        .size(720.0, 760.0)
        .min_size(430.0, 420.0)
        .skip_taskbar(true)
        .appearance(Appearance::Dark)
        .themes(dark_theme(), dark_theme())
}

fn popup_window() -> Window {
    Window::named("popup")
}

/// Pinned CPUI caps tooltip layout at 320 logical px (also for children).
/// Accessibility receives complete detail, not the truncated visible label.
fn detail_tooltip(ui: &mut Ui<'_>, response: &cpui::Response, title: &str, detail: &str) {
    ui.tooltip_with(response, format!("{title}: {detail}")).children(|ui| {
        ui.text(title).font_medium();
        ui.column().w_fill().muted().children(|ui| {
            ui.text(detail);
        });
    });
}

fn dark_theme() -> Theme {
    Theme::dark().with_accent(Color::hex(0x2dd4bf))
}

/// High default / restored placement: top gap 24, horizontally centred,
/// bottom clear of the work-area bottom, clamped fully inside the monitor.
/// CPUI takes logical px (see `winpos` and CPUI `Options::position`).
fn main_options(placement: winpos::Placement) -> Options {
    let options = Options::new(crate::APP_TITLE)
        // filterui-g layout: one 720px column, height fits measured content.
        // The initial height/position now come from `winpos` (owner
        // 2026-12-17: the old 720x920 with no position sat too low / had
        // its bottom covered). min_size keeps the 430x500 floor.
        .size(placement.w as f32, placement.h as f32)
        .min_size(winpos::MIN_WIDTH as f32, winpos::MIN_HEIGHT as f32)
        .position(placement.x as f32, placement.y as f32)
        .appearance(Appearance::Dark)
        .themes(dark_theme(), dark_theme());
    let icon = crate::app_icon::window_icon_rgba(32)
        .and_then(|icon| cpui::Bitmap::from_rgba(icon.width, icon.height, icon.rgba));
    match icon {
        Some(icon) => options.icon(icon),
        None => options,
    }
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

/// Wall-clock now in epoch milliseconds — the clock health
/// timestamps (`since`, downtime) are stated in.
fn wall_now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// A compact Vietnamese duration for the alert's hover detail:
/// "chưa tới 1 phút", "42 phút", "1 giờ 5 phút", "2 ngày 3 giờ".
fn duration_text(ms: i64) -> String {
    let secs = ms.max(0) / 1000;
    if secs < 60 {
        return "chưa tới 1 phút".to_string();
    }
    let mins = secs / 60;
    if mins < 60 {
        return format!("{mins} phút");
    }
    let (hours, rem) = (mins / 60, mins % 60);
    if hours < 24 {
        if rem == 0 {
            return format!("{hours} giờ");
        }
        return format!("{hours} giờ {rem} phút");
    }
    format!("{} ngày {} giờ", hours / 24, hours % 24)
}

/// The QR-login panel body in the Kết nối group: one phase
/// line per state of the node's login session, the QR image
/// itself while waiting for the scan, and a 1s repaint tick
/// so the expiry countdown stays honest.
fn login_panel_ui(
    ui: &mut Ui<'_>,
    phase: &str,
    qr_bitmap: &Option<Bitmap>,
    expires_at_ms: Option<i64>,
    attempt: u32,
    error: &Option<String>,
    busy: bool,
) {
    ui.column().gap(6.0).children(|ui| {
        // The protocol, not a timer, advances these stages. Expired/error
        // states retain their explicit detail below, never pretend success.
        let step = match phase {
            "qr" | "expired" => 1,
            "scanned" => 2,
            "confirmed" => 3,
            "success" => 4,
            _ => 0,
        };
        ui.steps(step).vertical().children(|steps| {
            steps.item("Tạo mã QR");
            steps.item("Quét bằng Zalo");
            steps.item("Xác nhận trên điện thoại");
            steps.item("Hoàn tất đăng nhập");
        });
        match phase {
            "qr" => {
                if let Some(bmp) = qr_bitmap {
                    ui.image(bmp).size(232.0, 232.0);
                }
                let remain = expires_at_ms
                    .map(|e| ((e - wall_now_ms()).max(0) + 999) / 1000)
                    .unwrap_or(0);
                ui.text(format!(
                    "Quét mã bằng Zalo trên điện thoại — mã hết hạn sau {remain} giây."
                ));
                if attempt > 1 {
                    ui.text(format!("(Mã thứ {attempt} — mã trước đã hết hạn.)"))
                        .muted();
                }
                ui.request_repaint_after(Duration::from_secs(1));
            }
            "scanned" => {
                ui.text("Đã quét — hãy bấm xác nhận trên điện thoại…");
            }
            "confirmed" => {
                ui.text("Đã xác nhận — đang hoàn tất đăng nhập…");
            }
            "expired" => {
                ui.text("Mã đã hết hạn — đang tạo mã mới…");
            }
            "success" => {
                ui.text("Đăng nhập thành công ✓ — node đang kết nối lại.");
            }
            "error" => {
                ui.text(format!(
                    "Đăng nhập thất bại: {}",
                    error.as_deref().unwrap_or("lỗi không rõ")
                ));
                ui.text("Bấm Quét QR đăng nhập lại để thử lại.").muted();
            }
            _ => {
                ui.text(if busy {
                    "Đang tạo mã QR…"
                } else {
                    "Đang chờ node…"
                });
            }
        }
    });
}

/// Heartbeat envelope for the Down alert (owner's suggestion
/// 2026-12-10): a 1.2 s cycle with two beats — a strong one, a
/// softer one — then rest. Returns an alpha in [0.25, 1.0]: the
/// glyph never fully disappears, it breathes.
fn heartbeat_alpha(now_ms: i64) -> f32 {
    let t = now_ms.rem_euclid(1200) as f32;
    let bump = |c: f32, w: f32| (-(t - c) * (t - c) / (w * w)).exp();
    let v = bump(100.0, 65.0).max(0.8 * bump(320.0, 65.0));
    0.25 + 0.75 * v.clamp(0.0, 1.0)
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

fn state_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("ZrustNotifyCpui").join("state")
}

type ConnSlot = Arc<Mutex<Option<Arc<Session>>>>;

static UPDATE_RUNNING: OnceLock<Arc<std::sync::atomic::AtomicBool>> = OnceLock::new();

fn update_running() -> Arc<std::sync::atomic::AtomicBool> {
    UPDATE_RUNNING
        .get_or_init(|| Arc::new(std::sync::atomic::AtomicBool::new(false)))
        .clone()
}

fn start_update_check(bus: Arc<Bus>) {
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
        bus.push(AppMsg::UpdateStatus("Đang kiểm tra cập nhật…".to_string()));
        return;
    }
    std::thread::spawn(move || {
        let emit_bus = bus.clone();
        let result = update::check_latest(move |event| {
            emit_bus.push(AppMsg::Update(event));
        });
        if let Ok(Some(release)) = result {
            bus.push(AppMsg::UpdateReady(release));
        }
        running.store(false, std::sync::atomic::Ordering::SeqCst);
    });
}

fn start_update_install(bus: Arc<Bus>, release: update::Release) {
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
        bus.push(AppMsg::UpdateStatus("Đang xử lý cập nhật…".to_string()));
        return;
    }
    std::thread::spawn(move || {
        let emit_bus = bus.clone();
        let _ = update::install_update(&release, move |event| {
            emit_bus.push(AppMsg::Update(event));
        });
        running.store(false, std::sync::atomic::Ordering::SeqCst);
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
            if msg.is_group {
                let mention_name = format!("@{}", msg.sender);
                let reply_text = format!("{} {}", mention_name, text);
                session.send_reply_quoted_with_mention(&msg, &reply_text, &idem, &mention_name)?;
            } else if quoted {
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

/// Resting the pointer on the react button this long opens its
/// reaction picker; a plain click on the button sends the default
/// 👍 instead. Once open, the picker closes after the pointer has
/// left the button + picker zone for PICKER_CLOSE_GRACE.
const REACTION_HOVER_DWELL: Duration = Duration::from_millis(500);
const PICKER_CLOSE_GRACE: Duration = Duration::from_millis(300);
/// The reaction a plain click on the react button sends.
const DEFAULT_REACTION: &str = "like";

/// The QR-login panel in the Kết nối group: mirrors the
/// login session running on the node (phases from zrust
/// `login_progress`). The QR bitmap is decoded once per new
/// code; the panel re-renders in place as phases advance.
#[derive(Default)]
struct LoginPanel {
    phase: String,
    qr_b64: Option<String>,
    qr_bitmap: Option<Bitmap>,
    expires_at_ms: Option<i64>,
    attempt: u32,
    error: Option<String>,
    busy: bool,
}

/// Decode a base64 PNG (the node's inline QR) into a bitmap.
fn decode_qr_bitmap(b64: &str) -> Option<Bitmap> {
    use base64::Engine as _;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(b64)
        .ok()?;
    Bitmap::from_png(&bytes).ok()
}

pub struct NotifyApp {
    bus: Arc<Bus>,
    desktop_tray: Option<tray::DesktopTray>,
    contacts: Arc<Mutex<Directory>>,
    contacts_view: crate::contacts_cpui::PanelView,
    contacts_bubble_view: crate::contacts_bubble::BubbleView,
    contacts_panel_state: crate::contacts_panel_state::PanelState,
    /// Durable contacts state (enable, panel/bubble mode, bubble positions),
    /// stored in %APPDATA%\zalo-toast\contacts-state.json (atom lock-b).
    contacts_state: crate::contacts_persist::ContactsState,
    contacts_state_path: Option<PathBuf>,
    /// 240ms ease-out-cubic slide (transform + opacity) of the CPUI panel.
    contacts_slide: crate::contacts_slide::Slide,
    /// Whether the last contacts frame had motion enabled; transitions defer
    /// window close/hide until the slide-out finishes only in that case.
    contacts_motion_enabled: bool,
    /// Window operation waiting for the slide-out to reach opacity 0.
    contacts_deferred_window: Option<crate::contacts_panel_state::Effect>,
    /// The pointer has been inside the panel since it was shown; leaving
    /// starts the 1-second hide timer (addendum 2026-12-17 07:44).
    contacts_pointer_seen: bool,
    /// Wall-clock ms when the pointer left the visible panel; hide after 1000ms,
    /// cleared if the pointer returns before then.
    contacts_leave_since: Option<i64>,
    /// Set when Open/Show was requested; next update verifies the panel window
    /// is actually visible and reports loudly when it is not (rule 12).
    contacts_open_check: bool,
    instance: Option<cpui_desktop::SingleInstance>,
    shortcuts: Option<cpui_desktop::GlobalShortcuts>,
    notifications_enabled: bool,
    popup_mgr: Arc<Manager>,
    conn: ConnSlot,
    session: Option<Arc<Session>>,
    epoch: u64,
    interaction_queries: HashMap<String, (Instant, bool)>,
    // Form state (mirrors the Gio build's fields).
    node_url: String,
    node_metadata: zrust_notify_cpui::node_metadata::NodeMetadata,
    token: String,
    account: String,
    thread: String,
    trust_http: bool,
    reaction_pickers: HashMap<u64, Message>,
    composer_open: HashSet<u64>,
    composer_overlay_rects: HashMap<u64, (f32, f32, f32, f32)>,
    message_rows: HashMap<(u64, usize), (f32, f32, f32, f32)>,
    action_overlay_rects: HashMap<(u64, usize), Vec<(f32, f32, f32, f32)>>,
    picker_overlay_rects: HashMap<(u64, usize), Vec<(f32, f32, f32, f32)>>,
    // Retained hover-zone geometry: the real react button hit rect and the
    // full picker panel shell (200x30 incl. the 4px gaps between cells).
    // Independent of action_overlay_rects, which is removed when unhovered.
    react_button_rects: HashMap<(u64, usize), (f32, f32, f32, f32)>,
    picker_panel_rects: HashMap<(u64, usize), (f32, f32, f32, f32)>,
    // Exact retained card surface, used only to contain the floating picker.
    picker_card_rects: HashMap<u64, (f32, f32, f32, f32)>,
    history_viewports: HashMap<u64, (f32, f32, f32, f32)>,
    react_hover_since: HashMap<(u64, usize), Instant>,
    picker_hover: HashMap<(u64, usize), bool>,
    picker_left_at: HashMap<(u64, usize), Instant>,
    /// The row rendered open by hover as of the last finished frame.
    hover_row: Option<(u64, usize)>,
    /// Snapshot of `hover_row` taken when a pointer press began; while
    /// the press is held, hover-open follows the snapshot so the
    /// widget tree cannot change between press and release (CPUI only
    /// completes a click when both land on the same widget).
    press_frozen_row: Option<(u64, usize)>,
    /// A press has begun and its release has not been rendered yet. The
    /// edge flags (`pressed`/`released`) are only visible in a frame's
    /// first pass, so the held state is latched here across passes.
    press_held: bool,
    press_active: bool,
    frame_hover_row: Option<(u64, usize)>,
    /// A pointer press that began on a message row, with its position:
    /// the app-level body-click recogniser (see popup_ui_at).
    body_press: Option<((u64, usize), (f32, f32))>,
    /// A card the body-click recogniser expanded on release; applied at
    /// the end of the frame so the release frame still renders the
    /// pre-click layout (a same-frame layout swap would break the
    /// header buttons' own click delivery, e.g. ✕ would stop closing).
    pending_body_expand: Option<(u64, usize)>,
    /// When the react button's hover was first lost while a dwell was
    /// in progress; a loss shorter than the flicker tolerance does not
    /// reset the dwell.
    react_hover_lost: HashMap<(u64, usize), Instant>,
    control_hover: HashMap<(u64, usize, u8), bool>,
    monitor: String,
    /// Saved main-window placements per monitor device + last monitor.
    window_positions: winpos::WindowPositions,
    window_monitor: String,
    /// Saved Danh bạ bubble positions per monitor device (logical px).
    bubble_positions: crate::contacts_bubble::BubblePositions,
    /// Separate bubble tooltip window (S2): open flag + 400ms hover gate.
    bubble_tip_open: bool,
    bubble_tip_want: bool,
    bubble_hover_since: Option<i64>,
    /// Last logical outer position/content size seen for Window::MAIN.
    main_last_rect: Option<winpos::Placement>,
    auto_connect: bool,
    auto_connect_epoch: Option<u64>,
    env_path: Option<PathBuf>,
    worker: Option<std::thread::JoinHandle<()>>,
    filter_prefs: ImagePrefs,
    filter_prefs_error: Option<String>,
    image_prefs: ImagePrefs,
    image_prefs_error: Option<String>,
    image_toggle_rects: HashMap<u64, (f32, f32, f32, f32)>,
    earlier_image_rects: HashMap<u64, Vec<(f32, f32, f32, f32)>>,
    /// In-row file download buttons keyed by (card, message index); excluded
    /// from body-click reading/composer/picker hit testing.
    file_toggle_rects: HashMap<(u64, usize), (f32, f32, f32, f32)>,
    /// Per-attachment download state (account|conv|msg|href), never serialized.
    file_downloads: FileDownloads,
    settings_status: String,
    status: String,
    /// Latest connection-health state reported by the node for its
    /// Zalo account (separate from the app<->node session status).
    health: Option<HealthUpdate>,
    /// Real connection signals (session status, node health, QR login)
    /// feeding the four-colour tray icon.
    conn_tracker: ConnectionTracker,
    /// Latest structured manifest check for the warning banner/detail panel.
    node_outcome: Option<PreflightOutcome>,
    /// Wall-clock ms of the last successful fresh manifest check.
    node_checked_at_ms: Option<i64>,
    /// "Chi tiết" panel open state (independent of the banner; stays open
    /// showing the all-clear empty state when a warning clears).
    detail_open: bool,
    /// "Kiểm lại ngay" worker in flight.
    rechecking: bool,
    /// Last "Kiểm lại ngay" failure; cleared on success or new attempt.
    recheck_error: Option<String>,
    login_panel: Option<LoginPanel>,
    update_status: String,
    pending_update: Option<update::Release>,
    editors: HashMap<u64, String>,
    popup_open: bool,
    popup_ready: bool,
    /// Pointer is over the alert: it expands to the full detail
    /// (the resting alert stays one short sentence). The in/out
    /// timestamps give the hover time hysteresis — expanding
    /// resizes the window, which makes the raw hover signal
    /// flutter; without dwell/grace timers the alert strobes
    /// open/closed (owner's report 2026-12-10).
    alert_hovered: bool,
    alert_hover_in: Option<i64>,
    alert_hover_out: Option<i64>,
    toasts: ToastStack,
    /// Chặng B1: engine RAM lịch sử (chặng A) + registry cửa sổ chat.
    chat_history: Arc<ChatHistory>,
    chat_windows: ChatWindows,
    chat_positions: ChatPositions,
    chat_views: HashMap<(String, String), crate::chatwindow_cpui::ChatWindowView>,
    chat_rects: HashMap<(String, String), chatwindow::ChatRect>,
    chat_can_reply: Mutex<HashMap<(String, String), bool>>,
    /// Tin engine::Message gần nhất mỗi hội thoại (provenance để gửi/react).
    chat_last_msg: Mutex<HashMap<(String, String), Message>>,
    /// Chặng C: persist JSONL opt-in từng hội thoại (None nếu thiếu %APPDATA%).
    chat_store: Option<crate::chat_persist::ChatStore>,
    chat_save_local: crate::chat_persist::SaveLocalToggles,
    chat_stats: Mutex<HashMap<(String, String), crate::chat_persist::StoredStats>>,
    chat_confirm_delete: HashSet<(String, String)>,
    popup_size: (f32, f32),
    popup_pos: (f32, f32),
    started: bool,
    want_quit: bool,
    tray_ready: bool,
    demo_on_start: bool,
    tray_mode: bool,
    changelog_seen: String,
    changelog_auto_done: bool,
    changelog_scroll_pending: bool,
    changelog_scroll_frames: u8,
}

impl NotifyApp {
    fn show_demo(&mut self) {
        self.popup_mgr.show_demo();
        self.status = "Đã hiện popup thử. Reply ở popup này không gửi lên node.".to_string();
    }

    fn advance_epoch(&mut self) {
        self.epoch += 1;
        // Dropping the directory joins its worker. Hold no directory or bus lock here.
        self.contacts_view = Default::default();
        self.contacts = Arc::default();
    }

    fn shutdown_session(&mut self) {
        self.auto_connect_epoch = None;
        self.advance_epoch();
        if let Some(s) = self.session.take() {
            s.cancel_run();
            s.close();
        }
        if let Some(s) = self.conn.lock().unwrap().take() {
            s.cancel_run();
            s.close();
        }
        if let Some(worker) = self.worker.take() {
            let deadline = Instant::now() + Duration::from_secs(2);
            while !worker.is_finished() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(5));
            }
            if worker.is_finished() { let _ = worker.join(); }
        }
        *self.conn.lock().unwrap() = None;
    }

    fn disconnect(&mut self, announce: bool) {
        self.node_metadata.end_session();
        self.shutdown_session();
        self.interaction_queries.clear();
        self.health = None;
        self.conn_tracker.reset_off();
        self.sync_conn_icon();
        self.node_outcome = None;
        self.node_checked_at_ms = None;
        self.detail_open = false;
        self.rechecking = false;
        self.recheck_error = None;
        self.login_panel = None;
        self.popup_mgr.clear();
        if announce {
            self.status = "Đã ngắt kết nối. Bấm Kết nối để kết nối lại.".to_string();
        }
    }

    fn connect(&mut self) {
        self.auto_connect_epoch = None;
        if self.token.trim().is_empty() {
            self.status = "Nhập Bearer token để kết nối.".to_string();
            self.conn_tracker.reset_off();
            self.sync_conn_icon();
            return;
        }
        self.disconnect(false);
        let id_path = self.env_path.clone().unwrap_or_else(|| state_dir().join(".env"));
        if self.env_path.is_none() {
            if let Some(parent) = id_path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
        }
        let client_id = match settings::client_id_for(&id_path, &self.account) {
            Ok(id) => id,
            Err(message) => {
                self.status = message.to_string();
                self.conn_tracker.reset_off();
                self.sync_conn_icon();
                return;
            }
        };
        let opts = EngineOptions {
            node_url: self.node_url.clone(),
            token: self.token.clone(),
            account: self.account.clone(),
            thread: self.thread.clone(),
            trust_private_http: self.trust_http,
            client_id,
        };
        let session = match Session::new(opts, &state_dir()) {
            Ok(mut s) => {
                // Let the engine re-read .env on auth-blocked retries.
                s.set_env_path(self.env_path.clone());
                Arc::new(s)
            }
            Err(e) => {
                self.status = e.to_string();
                self.conn_tracker.reset_off();
                self.sync_conn_icon();
                return;
            }
        };
        // Keep the masked form available for explicit saving/reconnecting.
        self.advance_epoch();
        let epoch = self.epoch;
        self.node_metadata.begin_session(&self.node_url, epoch);
        *self.conn.lock().unwrap() = Some(session.clone());
        self.session = Some(session.clone());
        self.status = "Đang kiểm tra hợp đồng và quyền truy cập node…".to_string();
        self.conn_tracker.begin_connect();
        self.sync_conn_icon();
        let bus = self.bus.clone();
        self.worker = Some(std::thread::spawn(move || {
            // The engine owns preflight and transient retries. A separate
            // one-shot preflight here would strand an offline startup.
            let bus2 = bus.clone();
            let msg_epoch = epoch;
            let mut on_msg = move |m: Message| -> Result<(), Error> {
                let rx = bus2.push_arrived(msg_epoch, m)?;
                match rx.recv_timeout(ARRIVED_ACK_TIMEOUT) {
                    Ok(result) => result,
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        eprintln!("SSE UI delivery ACK timed out after {:?}; frame left unacknowledged.", ARRIVED_ACK_TIMEOUT);
                        Err(failure(
                            "DELIVERY_TIMEOUT",
                            "The UI did not acknowledge the message in time; it remains replayable.",
                        ))
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => Err(failure(
                        "DELIVERY_TIMEOUT",
                        "The application closed before acknowledging the message; it remains replayable.",
                    )),
                }
            };
            let bus3 = bus.clone();
            let on_status = move |s: &str| {
                bus3.push(AppMsg::Status(epoch, s.to_string()));
            };
            let bus4 = bus.clone();
            let on_health = move |h: HealthUpdate| {
                bus4.push(AppMsg::Health(epoch, h));
            };
            let bus5 = bus.clone();
            let on_login = move |l: LoginUpdate| {
                bus5.push(AppMsg::Login(epoch, l));
            };
            let result = session.run(
                &mut on_msg,
                Some(&on_status),
                Some(&on_health),
                Some(&on_login),
            );
            bus.push(AppMsg::RunEnded(epoch, result.err()));
        }));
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
            contacts_closed: self.contacts_panel_state.persisted_closed(),
            node_url: self.node_url.clone(),
            token: self.token.clone(),
            account: self.account.clone(),
            thread: self.thread.clone(),
            trust_http: self.trust_http,
            monitor: self.monitor.clone(),
            pinned_conversations: self.popup_mgr.pinned_conversations(),
            toast_filter: self.popup_mgr.filter(),
            changelog_seen_version: self.changelog_seen.clone(),
            window_positions: self.window_positions.clone(),
            window_monitor: self.window_monitor.clone(),
            bubble_positions: self.bubble_positions.clone(),
            chat_positions: self.chat_positions.clone(),
            chat_save_local: self.chat_save_local.clone(),
        }
    }

    fn contacts_state_file(&self) -> Option<PathBuf> {
        self.contacts_state_path
            .clone()
            .or_else(|| self.env_path.as_ref().map(|p| p.with_file_name("contacts-state.json")))
    }

    fn apply_settings(&mut self, settings: Settings) {
        // Durable contacts state lives outside the install dir; migrate the
        // legacy .env values (closed flag + per-monitor bubble positions) the
        // first time the durable file is missing, and fall back safely when
        // it is corrupt.
        let legacy = crate::contacts_persist::LegacyContacts::from_settings(&settings);
        self.contacts_state = match self.contacts_state_file() {
            Some(path) => crate::contacts_persist::load_or_migrate(&path, &legacy),
            None => crate::contacts_persist::from_legacy(&legacy),
        };
        if self.contacts_panel_state.mode() == crate::contacts_panel_state::Mode::Closed {
            self.contacts_panel_state =
                crate::contacts_panel_state::PanelState::from_persisted_mode(self.contacts_state.mode);
        }
        self.popup_mgr.set_pinned_conversations(settings.pinned_conversations);
        self.popup_mgr.set_filter(settings.toast_filter);
        self.node_metadata.configure(&settings.node_url);
        self.node_url = settings.node_url;
        self.token = settings.token;
        self.account = settings.account;
        self.thread = settings.thread;
        self.trust_http = settings.trust_http;
        self.monitor = settings.monitor;
        self.changelog_seen = settings.changelog_seen_version.clone();
        self.window_positions = settings.window_positions;
        self.window_monitor = settings.window_monitor;
        self.bubble_positions = self.contacts_state.bubble_positions.clone();
        self.chat_positions = settings.chat_positions.clone();
        self.chat_save_local = settings.chat_save_local.clone();
    }

    /// Publish the panel mode + selected monitor to the edge watcher thread.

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

    /// Preference gestures never implicitly save edited credentials.
    fn save_toast_preferences(&mut self) -> bool {
        let result = self.persist_toast_preferences();
        self.settings_status = match result {
            Ok(()) => "Đã lưu ghim/lọc.".to_string(),
            Err(message) => message.to_string(),
        };
        result.is_ok()
    }

    fn persist_toast_preferences(&self) -> Result<(), &'static str> {
        let path = self.env_path.as_ref()
            .ok_or("Không xác định được .env; ghim/lọc chưa lưu.")?;
        let mut saved = settings::load(path)?.unwrap_or_default();
        saved.pinned_conversations = self.popup_mgr.pinned_conversations();
        saved.toast_filter = self.popup_mgr.filter();
        settings::save(path, &saved)
    }

    /// Monitor chosen for the main window: the saved window monitor when it
    /// is still connected, otherwise the selected (toast) monitor, otherwise
    /// the primary. Work area comes from Win32 physical px converted to the
    /// logical px CPUI positions in; `main_ui` re-checks with CPUI's own
    /// monitor/work-area data once the window exists.
    fn main_window_placement(&self) -> winpos::Placement {
        let monitors = winutil::monitors();
        let scale = winutil::system_scale_factor();
        let chosen = if !self.window_monitor.is_empty()
            && monitors.iter().any(|m| m.device == self.window_monitor)
        {
            winutil::selected_monitor(&monitors, &self.window_monitor)
        } else {
            winutil::selected_monitor(&monitors, &self.monitor)
        };
        let (work, device) = match chosen {
            Some(m) => (winpos::logical_work_area(m.work_area, scale), m.device.clone()),
            None => ((0, 0, 1920, 1080), String::new()),
        };
        match self.window_positions.get(&device) {
            Some(saved) => {
                let mut p = saved.placement();
                if p.w <= 0 || p.h <= 0 {
                    p.w = winpos::DEFAULT_WIDTH;
                    p.h = winpos::DEFAULT_HEIGHT;
                }
                winpos::clamp(work, p)
            }
            None => winpos::default_geometry(work, (winpos::DEFAULT_WIDTH, winpos::DEFAULT_HEIGHT)),
        }
    }

    fn main_window_options(&self) -> Options {
        main_options(self.main_window_placement())
    }

    /// Persist the last observed main-window placement, keyed by the monitor
    /// device it sits on. Read-modify-write of only the window keys; a corrupt
    /// .env is reported and never overwritten.
    fn persist_window_position(&mut self) {
        let Some(rect) = self.main_last_rect else { return; };
        let monitors = winutil::monitors();
        let scale = winutil::system_scale_factor();
        let cx = rect.x + rect.w / 2;
        let cy = rect.y + rect.h / 2;
        let device = monitors
            .iter()
            .find(|m| winpos::work_area_contains(winpos::logical_work_area(m.work_area, scale), cx, cy))
            .or_else(|| winutil::selected_monitor(&monitors, &self.monitor))
            .map(|m| m.device.clone());
        let Some(device) = device else { return; };
        self.window_positions
            .insert(device.clone(), winpos::SavedWindow::from_placement(rect));
        self.window_monitor = device;
        let Some(path) = self.env_path.clone() else { return; };
        let result = (|| -> Result<(), &'static str> {
            let mut saved = settings::load(&path)?.unwrap_or_default();
            saved.window_positions = self.window_positions.clone();
            saved.window_monitor = self.window_monitor.clone();
            settings::save(&path, &saved)
        })();
        if let Err(error) = result {
            let message = format!("Không lưu được vị trí cửa sổ: {error}");
            self.settings_status = message.clone();
            self.status = message;
        }
    }

    /// Write the durable contacts state atomically to the AppData file
    /// (outside the install dir so updates cannot drop it) and mirror the
    /// legacy .env keys for rollback/older builds. A failed write is reported
    /// loudly and never silently swallowed (rule 12).
    fn persist_contacts_state_inner(&self, mode: crate::contacts_panel_state::PersistMode) -> Result<(), &'static str> {
        let mut state = self.contacts_state.clone();
        state.mode = mode;
        state.contacts_closed = mode == crate::contacts_panel_state::PersistMode::Closed;
        state = state.normalized();
        let path = self.contacts_state_file()
            .ok_or("Không xác định được file trạng thái Danh bạ; chưa lưu.")?;
        crate::contacts_persist::save(&path, &state)?;
        if let Some(env) = &self.env_path {
            let mut saved = settings::load(env)?.unwrap_or_default();
            saved.contacts_closed = state.contacts_closed;
            saved.bubble_positions = state.bubble_positions.clone();
            settings::save(env, &saved)?;
        }
        Ok(())
    }

    fn persist_contacts_state(&mut self, mode: crate::contacts_panel_state::PersistMode) {
        let result = self.persist_contacts_state_inner(mode);
        match result {
            Ok(()) => {
                self.contacts_state.mode = mode;
                self.contacts_state.contacts_closed =
                    mode == crate::contacts_panel_state::PersistMode::Closed;
                self.bubble_positions = self.contacts_state.bubble_positions.clone();
            }
            Err(error) => {
                let message = format!("Không lưu được trạng thái Danh bạ: {error}");
                self.settings_status = message.clone();
                self.status = message;
            }
        }
    }

    fn persist_contacts_closed(&mut self, closed: bool) {
        let mode = if closed {
            crate::contacts_panel_state::PersistMode::Closed
        } else {
            crate::contacts_panel_state::PersistMode::Bubble
        };
        self.persist_contacts_state(mode);
    }

    fn apply_contacts_transition(
        &mut self,
        app: &mut AppControl<'_>,
        transition: crate::contacts_panel_state::Transition,
    ) {
        use crate::contacts_panel_state::Effect;
        let animate = self.contacts_motion_enabled;
        match transition.effect {
            Effect::ShowBubble => {
                // Bubble hiện ngay (startup persist bật / bật tray); panel không mở.
                app.open_window(bubble_window(), bubble_options_for_state(&self.contacts_state, &self.monitor));
                self.contacts_open_check = false;
                self.contacts_deferred_window = None;
                self.contacts_slide.snap(0.0);
            }
            Effect::Open => {
                // Bấm bubble: bubble ẩn, panel slide-in + load.
                app.close_window(bubble_window());
                app.close_window(bubble_tip_window());
                self.bubble_tip_open = false;
                self.bubble_tip_want = false;
                self.bubble_hover_since = None;
                app.open_window(contacts_window(), contacts_options(&self.monitor));
                self.contacts_open_check = true;
                self.bus.push(AppMsg::ContactsOpenCheck);
                if transition.focus {
                    app.focus_window(contacts_window());
                }
                self.contacts_deferred_window = None;
                if animate {
                    self.contacts_slide.snap(0.0);
                    self.contacts_slide.request(1.0);
                } else {
                    self.contacts_slide.snap(1.0);
                }
            }
            Effect::Collapse => {
                // Thu gọn / Esc / rời chuột 1s: panel ẩn dần, bubble hiện lại
                // đúng vị trí đã kéo (persisted per monitor).
                app.open_window(bubble_window(), bubble_options_for_state(&self.contacts_state, &self.monitor));
                self.contacts_open_check = false;
                if animate {
                    self.contacts_slide.request(0.0);
                    self.contacts_deferred_window = Some(Effect::Collapse);
                } else {
                    self.contacts_deferred_window = None;
                    self.contacts_slide.snap(0.0);
                    app.hide_window(contacts_window());
                }
            }
            Effect::Close => {
                // × / tắt tray: tắt hẳn panel + bubble, ✓ mất, persist closed.
                app.close_window(bubble_window());
                app.close_window(bubble_tip_window());
                self.bubble_tip_open = false;
                self.bubble_tip_want = false;
                self.contacts_open_check = false;
                if animate {
                    self.contacts_slide.request(0.0);
                    self.contacts_deferred_window = Some(Effect::Close);
                } else {
                    self.contacts_deferred_window = None;
                    self.contacts_slide.snap(0.0);
                    app.close_window(contacts_window());
                }
            }
        }
        let _ = transition.persist;
        self.persist_contacts_state(transition.persist_mode);
        if transition.load {
            // cache-b: open intent is TTL-gated on the host. Fresh cached
            // directory → zero fetch (list/scroll/search/pin/filter intact);
            // stale/never-loaded → first-page load or keep-rows background
            // refresh (ISSUE-1: start_load only when 0 rows).
            self.maybe_load_contacts_directory();
        }
        if matches!(transition.effect, Effect::Open | Effect::ShowBubble) {
            self.contacts_pointer_seen = false;
            self.contacts_leave_since = None;
        }
        if let Some(tray) = &self.desktop_tray {
            tray.set_contacts_enabled(self.contacts_panel_state.tray_checked());
        }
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

    fn mark_changelog_seen(&mut self) {
        // Persist seen=current; on failure keep in-memory seen=current so
        // this session never loops auto-open (brief: no crash/loop).
        self.changelog_seen = env!("CARGO_PKG_VERSION").to_string();
        if let Some(path) = &self.env_path {
            let mut saved = settings::load(path).unwrap_or_default().unwrap_or_default();
            saved.changelog_seen_version = self.changelog_seen.clone();
            // Preserve on-disk credentials/prefs: only overwrite seen key fields
            // that load/save round-trip; other form edits are not implicit-saved.
            if let Err(e) = settings::save(path, &saved) {
                self.settings_status = format!("Đã hiện nhật ký thay đổi; chưa lưu được version đã xem: {e}");
            }
        }
    }

    fn maybe_auto_show_changelog(&mut self, app: &mut AppControl<'_>) {
        if self.changelog_auto_done { return; }
        self.changelog_auto_done = true;
        if changelog::should_auto_show(&self.changelog_seen, env!("CARGO_PKG_VERSION")) {
            self.mark_changelog_seen();
            self.changelog_scroll_pending = true;
            app.open_window(changelog_window(), changelog_options());
        }
    }

    fn open_changelog(&mut self, app: &mut AppControl<'_>) {
        self.changelog_scroll_pending = true;
        app.open_window(changelog_window(), changelog_options());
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
        if status == zrust_notify_cpui::engine::STATUS_RECONNECTING
            || status == zrust_notify_cpui::engine::STATUS_STREAM_SILENT
        {
            self.node_metadata.clear_version();
        }
        // The engine may prefix the connected status with its
        // degraded-bus warning (a cached preflight verdict kept
        // for the session), so match the STATUS_CONNECTED tail
        // instead of the whole string: exact equality missed
        // every reconnect on a degraded node and left the
        // LinkDown banner stuck over live traffic. The
        // constants are status tails, never substrings of a
        // longer user-facing sentence from elsewhere.
        let connected_status = status
            == zrust_notify_cpui::engine::STATUS_CONNECTED
            || status.ends_with(zrust_notify_cpui::engine::STATUS_CONNECTED);
        let connected = self.auto_connect_epoch == Some(epoch) && connected_status;
        if connected {
            self.auto_connect_epoch = None;
            self.settings_status = "Đã tự kết nối từ .env.".to_string();
        }
        // Link-family alerts (SPEC flow 8): a working stream
        // clears the link slot; the engine's reconnect loop
        // raises it. The health slot is untouched — the node's
        // health snapshot re-decides it on the new stream.
        if connected_status {
            self.popup_mgr.clear_alerts(true);
        } else if status == zrust_notify_cpui::engine::STATUS_RECONNECTING {
            // The engine reports RECONNECTING once per retry
            // cycle of the SAME outage. Reuse the recorded start
            // when a LinkDown for this account already sits in
            // the slot: a fresh `since` every cycle would make
            // the outage look brand-new to the Manager, resetting
            // its clock and silently cancelling the user's snooze.
            let since = self
                .popup_mgr
                .slot_alert(true)
                .filter(|a| a.kind == AlertKind::LinkDown && a.account == self.account)
                .map(|a| a.since)
                .unwrap_or_else(wall_now_ms);
            self.popup_mgr.set_alert(Alert {
                account: self.account.clone(),
                kind: AlertKind::LinkDown,
                since,
                attempt: 0,
                last_error: String::new(),
                downtime_ms: None,
                snoozed_until_ms: 0,
                expires_ms: 0,
            });
        }
        if self.conn_tracker.apply_status(&status) {
            self.sync_conn_icon();
        }
        self.status = status;
        self.refresh_node_snapshot();
        connected && self.tray_ready
    }

    /// Pull the engine's latest successful manifest snapshot (startup
    /// preflight, 60s warning poll, or "Kiểm lại ngay") into UI state and
    /// update the tray warning flag. The snapshot is authoritative over the
    /// status prefix so a cleared warning hides the banner immediately.
    fn refresh_node_snapshot(&mut self) {
        let Some(snap) = self.session.as_ref().and_then(|s| s.node_snapshot()) else {
            return;
        };
        let changed = self.node_checked_at_ms != Some(snap.checked_at_ms)
            || self.node_outcome.as_ref() != Some(&snap.outcome);
        if !changed {
            return;
        }
        self.node_checked_at_ms = Some(snap.checked_at_ms);
        self.apply_node_outcome(snap.outcome);
    }

    fn apply_node_outcome(&mut self, outcome: PreflightOutcome) {
        self.node_metadata.accept_version(self.epoch, outcome.node_version.clone());
        let warning = !outcome.warnings().is_empty() || outcome.warning.is_some();
        self.node_outcome = Some(outcome);
        self.conn_tracker.set_warning(warning);
        self.sync_conn_icon();
    }

    fn status_live_connected(&self) -> bool {
        self.conn_tracker.stream_link().is_connected()
    }

    /// Current banner text, only while the stream is live. Uses the newest
    /// structured snapshot when available, falling back to the engine's
    /// warning prefix for the brief window before the snapshot lands.
    fn warning_banner_text(&self) -> Option<String> {
        if !self.status_live_connected() {
            return None;
        }
        if let Some(outcome) = &self.node_outcome {
            if outcome.warnings().is_empty() && outcome.warning.is_none() {
                return None;
            }
            if let Some(caption) = node_ui::banner_caption(outcome) {
                return Some(caption);
            }
            return outcome
                .warning
                .clone()
                .or_else(|| warning_summary(&outcome.issues))
                .or_else(|| Some("Node báo cảnh báo — vẫn nhận tin bình thường.".to_string()));
        }
        if self.status != STATUS_CONNECTED {
            let prefix = self
                .status
                .strip_suffix(STATUS_CONNECTED)
                .unwrap_or("")
                .trim();
            if !prefix.is_empty() {
                return Some(prefix.to_string());
            }
        }
        None
    }

    /// "Kiểm lại ngay": fetch the manifest immediately on a worker thread
    /// (never opens SSE, never blocks the UI thread). Previous warning and
    /// detail list stay visible until the result arrives.
    fn start_recheck(&mut self) {
        if self.rechecking {
            return;
        }
        let Some(session) = self.session.clone() else {
            self.recheck_error = Some("Chưa có phiên kết nối để kiểm tra node.".to_string());
            return;
        };
        self.rechecking = true;
        self.recheck_error = None;
        let bus = self.bus.clone();
        let epoch = self.epoch;
        std::thread::spawn(move || {
            let result = session.recheck_now();
            bus.push(AppMsg::Recheck(epoch, result));
        });
    }

    /// Push the resolved four-colour state to the tray icon + tooltip.
    fn sync_conn_icon(&self) {
        if let Some(tray) = &self.desktop_tray {
            tray.set_connection_state(self.conn_tracker.resolve());
        }
    }

    /// A connection-health transition published by the node itself:
    /// `down`/`needs_login` raise the standalone alert (an error
    /// surface, not a message card), `up` swaps it for the brief
    /// recovery notice. The app<->node session status is a
    /// separate signal and is not touched here. One link-family
    /// exception: health `up` arrived over the live path, so it
    /// also clears a stale LinkDown/AuthDenied slot — otherwise
    /// the link banner outlives a proven-live path whenever the
    /// connected-status match is missed.
    fn on_health(&mut self, epoch: u64, h: HealthUpdate) {
        if epoch != self.epoch {
            return;
        }
        if self.conn_tracker.apply_health(&h.state) {
            self.sync_conn_icon();
        }
        if h.state == "up" {
            self.popup_mgr.clear_alerts(true);
        }
        let was_down = self
            .health
            .as_ref()
            .is_some_and(|p| p.state == "down" || p.state == "needs_login");
        if h.state == "down" || h.state == "needs_login" {
            self.popup_mgr.set_alert(Alert {
                account: h.account.clone(),
                kind: if h.state == "needs_login" {
                    AlertKind::NeedsLogin
                } else {
                    AlertKind::Down
                },
                since: h.since,
                attempt: h.attempt,
                last_error: h.last_error.clone(),
                downtime_ms: None,
                snoozed_until_ms: 0,
                expires_ms: 0,
            });
            self.health = Some(h);
        } else if h.state == "up" {
            if was_down || h.downtime_ms.is_some() {
                self.popup_mgr.set_alert(Alert {
                    account: h.account.clone(),
                    kind: AlertKind::Recovered,
                    since: h.since,
                    attempt: 0,
                    last_error: String::new(),
                    downtime_ms: h.downtime_ms,
                    snoozed_until_ms: 0,
                    expires_ms: wall_now_ms() + ALERT_RECOVERY_MS,
                });
            } else {
                self.popup_mgr.clear_alerts(false);
            }
            self.health = Some(h);
        }
    }

    /// A QR-login progress step from the node's login session:
    /// fold it into the login panel (opened from the Kết nối
    /// group). Steps also land when the panel is closed (a
    /// login started elsewhere) — the panel then simply
    /// reflects the node's current login state when opened.
    fn on_login(&mut self, epoch: u64, l: LoginUpdate) {
        if epoch != self.epoch {
            return;
        }
        self.apply_login_update(l);
    }

    fn apply_login_update(&mut self, l: LoginUpdate) {
        if self.conn_tracker.apply_login(&l.phase) {
            self.sync_conn_icon();
        }
        let panel = self.login_panel.get_or_insert_with(LoginPanel::default);
        panel.busy = false;
        panel.phase = l.phase.clone();
        panel.attempt = l.attempt;
        panel.expires_at_ms = l.expires_at_ms.or(panel.expires_at_ms);
        panel.error = l.error.clone();
        if let Some(b64) = &l.qr_png_b64 {
            if panel.qr_b64.as_deref() != Some(b64.as_str()) {
                panel.qr_bitmap = decode_qr_bitmap(b64);
                panel.qr_b64 = Some(b64.clone());
            }
        }
        if l.phase == "success" || l.phase == "error" {
            panel.qr_bitmap = None;
            panel.qr_b64 = None;
        }
    }

    /// The "Quét QR đăng nhập lại" action: open the panel in
    /// its starting state and kick the node's login session
    /// off on a worker thread. A session already running on
    /// the node (409) is read back instead of failing.
    fn start_qr_login(&mut self) {
        let Some(session) = self.session.clone() else {
            return;
        };
        self.login_panel = Some(LoginPanel {
            busy: true,
            ..LoginPanel::default()
        });
        let epoch = self.epoch;
        let bus = self.bus.clone();
        std::thread::spawn(move || {
            let result = match session.start_login() {
                Ok(()) => session.login_state(),
                Err(e) if e.code == "LOGIN_IN_PROGRESS" => session.login_state(),
                Err(e) => Err(e),
            };
            bus.push(AppMsg::LoginCall(epoch, result));
        });
    }

    /// The account-health line for the Kết nối group; empty when
    /// the node has not reported any health state this session.
    fn health_line(&self) -> String {
        let Some(h) = &self.health else {
            return String::new();
        };
        if h.state == "needs_login" {
            format!(
                "Zalo ({}): PHIÊN ĐÃ HẾT HẠN — cần đăng nhập lại trên node.",
                h.account
            )
        } else if h.state == "down" {
            let err = display_text(&h.last_error, 80);
            if err.is_empty() {
                format!(
                    "Zalo ({}): KHÔNG KẾT NỐI từ {} — node đang tự kết nối lại.",
                    h.account,
                    winutil::local_hhmm(h.since)
                )
            } else {
                format!(
                    "Zalo ({}): KHÔNG KẾT NỐI từ {} — node đang tự kết nối lại. Lỗi cuối: {}",
                    h.account,
                    winutil::local_hhmm(h.since),
                    err
                )
            }
        } else {
            format!("Zalo ({}): đã kết nối.", h.account)
        }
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
        self.health = None;
        self.node_outcome = None;
        self.node_checked_at_ms = None;
        self.detail_open = false;
        self.rechecking = false;
        self.recheck_error = None;
        self.login_panel = None;
        self.popup_mgr.clear();
        if err.is_some() {
            self.conn_tracker.end_failed();
        } else {
            self.conn_tracker.reset_off();
        }
        self.sync_conn_icon();
        if let Some(error) = err {
            self.status = format!("Kết nối dừng: {}", error);
            // A run that ended in error leaves a link-family
            // alert behind (clear() above wiped the slots, so
            // set it after): an auth refusal is terminal until
            // the user fixes the configuration; anything else is
            // a plain unreachable node. A clean end (the user
            // disconnecting) carries no error and no alert.
            let kind = if error.code == "UNAUTHORIZED" || error.code == "FORBIDDEN" {
                AlertKind::AuthDenied
            } else {
                AlertKind::LinkDown
            };
            self.popup_mgr.set_alert(Alert {
                account: self.account.clone(),
                kind,
                since: wall_now_ms(),
                attempt: 0,
                last_error: String::new(),
                downtime_ms: None,
                snoozed_until_ms: 0,
                expires_ms: 0,
            });
        }
        self.auto_connect_epoch.take() == Some(epoch)
    }
}

impl NotifyApp {
    /// Echo the generation the directory recorded in `begin()` — NOT
    /// `self.epoch`, because the app epoch may have advanced past the value
    /// that started this load (e.g. a session bound after `start_load`).
    /// `apply_contacts_page` accepts a page only when its generation
    /// matches both the current epoch AND this recorded generation.
    fn contacts_generation(&self) -> u64 {
        self.contacts
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .load_generation()
    }

    /// Kick a background node-directory load (first page only; further
    /// pages load lazily on scroll via `load_next_contacts_page`).
    /// Called when the contacts panel opens. No-op without a session.
    /// Loader results return via AppMsg::ContactsPage and are applied
    /// on the app thread, so page application never emits a toast.
    fn load_contacts_directory(&self) {
        self.load_contacts_directory_inner(false);
    }

    /// cache-b open decision (TTL = 7 minutes from last_success_ms):
    /// - fresh (< TTL) → 0 fetch, no state change;
    /// - stale/first open, 0 rows → full first-page `start_load`;
    /// - stale, rows present (including Failed with rows, ISSUE-1) →
    ///   keep-rows background refresh via `start_reload_first_page`.
    fn maybe_load_contacts_directory(&self) {
        let now = wall_now_ms();
        let (stale, keep_rows, loading) = {
            let dir = self.contacts.lock().unwrap_or_else(|p| p.into_inner());
            (
                dir.is_stale(now, crate::contacts::CONTACTS_STALE_TTL_MS),
                dir.loaded_any(),
                dir.is_loading(),
            )
        };
        if loading || !stale {
            return;
        }
        self.load_contacts_directory_inner(keep_rows);
    }

    /// First-page load. `keep_rows` retries (click-b): rows already on
    /// screen (SSE `recent` + node rows) survive the reload start
    /// instead of being cleared by `start_load`; `apply_page` dedupes
    /// the re-fetched first page against them.
    fn load_contacts_directory_inner(&self, keep_rows: bool) {
        let Some(session) = self.session.clone() else {
            // Not connected: record a failed load so the panel shows the
            // "Chưa kết nối node" error state (with retry) instead of
            // spinning on "Đang tải danh bạ…" forever. App stays alive.
            let generation = self.epoch;
            let started = {
                let mut dir = self.contacts.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                // No session means no page fetch can refill rows; keep
                // existing node rows visible with the NotConnected error
                // instead of wiping them on every panel open (drag-j).
                dir.start_reload_first_page(generation, &self.account)
            };
            if !started {
                // A load is already in flight: leave its state intact.
                return;
            }
            self.contacts
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .fail_load(
                    generation,
                    &self.account,
                    zrust_notify_cpui::contacts::LoadErrorKind::NotConnected,
                );
            return;
        };
        let generation = self.epoch;
        // Mark the in-flight load on the app thread so stale pages drop.
        let started = {
            let mut dir = self.contacts.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            if keep_rows {
                dir.start_reload_first_page(generation, &self.account)
            } else {
                dir.start_load(generation, &self.account)
            }
        };
        if !started {
            return;
        }
        // Echo the generation the directory recorded (see click-d
        // `apply_contacts_page`), not `self.epoch`: a session bound AFTER
        // `start_load` bumps the app epoch, so the old tag would make
        // `apply_contacts_page` drop the fresh page.
        let generation = self.contacts_generation();
        let bus = self.bus.clone();
        std::thread::spawn(move || {
            let result = session.fetch_conversations(None).map_err(|error| LoadFailure {
                kind: zrust_notify_cpui::contacts::classify_fetch_error(
                    error.status, &error.code, error.transient,
                ),
                message: error.to_string(),
            });
            bus.push(AppMsg::ContactsPage(generation, result));
        });
    }

    /// Scroll-to-end lazy pagination: fetch the next page once.
    /// A failed next page keeps the loaded rows (`fail_load` never
    /// clears them) and the panel shows a retry strip.
    fn load_next_contacts_page(&self) {
        let Some(session) = self.session.clone() else {
            eprintln!("Danh bạ: bỏ qua tải trang kế — chưa kết nối node");
            return;
        };
        let generation = self.epoch;
        let cursor = {
            let mut dir = self.contacts.lock().unwrap_or_else(|p| p.into_inner());
            if !dir.start_next_page(generation, &self.account) {
                // No silent dead end (click-b): auto-pagination and
                // retry-with-cursor both land here when a load is in
                // flight or no page ever produced a cursor.
                eprintln!("Danh bạ: bỏ qua tải trang kế — loading={} has_more={}",
                    dir.is_loading(), dir.has_more());
                return;
            }
            dir.next_cursor().map(str::to_string)
        };
        // Echo the directory generation (see `load_contacts_directory_inner`):
        // the app epoch may have advanced past `self.epoch` since the load
        // started, and `apply_contacts_page` only accepts the directory's
        // own recorded generation.
        let generation = self.contacts_generation();
        let bus = self.bus.clone();
        std::thread::spawn(move || {
            let result = session.fetch_conversations(cursor.as_deref()).map_err(|error| LoadFailure {
                kind: zrust_notify_cpui::contacts::classify_fetch_error(
                    error.status, &error.code, error.transient,
                ),
                message: error.to_string(),
            });
            bus.push(AppMsg::ContactsPage(generation, result));
        });
    }

    /// Retry after a failed load (click-b dead-button fix):
    /// - rows + cursor → resume with the next page;
    /// - rows but NO cursor (first page never succeeded; the rows on
    ///   screen are SSE-observed) → reload the FIRST page keeping the
    ///   rows visible — the old code called `load_next_contacts_page`
    ///   here, whose `start_next_page` guard returned silently;
    /// - no rows → fresh first-page load (as before).
    /// Decision on existing rows: `start_load` clears only `node_rows`;
    /// SSE `recent` rows ALWAYS survive a reload. The keep-rows reload
    /// additionally retains node rows while fetching; `apply_page`
    /// dedupes by key, so the refreshed first page cannot duplicate.
    fn retry_contacts_directory(&self) {
        let (any, more) = {
            let dir = self.contacts.lock().unwrap_or_else(|p| p.into_inner());
            (dir.loaded_any(), dir.has_more())
        };
        // No session nothing can be fetched, so retry records the same
        // observable `Failed(NotConnected)` the panel shows when it opens
        // without a node (`load_contacts_directory`). Two shapes (click-d):
        //  - empty directory → stamp the failure directly. `start_load` is
        //    deliberately NOT used: it would begin a load that can never be
        //    answered (no loader thread) and leave the panel spinning on
        //    "Đang tải danh bạ…" forever.
        //  - rows on screen (SSE `recent`) but no cursor → a first page was
        //    never fetched; keep the rows and report the failure.
        if self.session.is_none() {
            if !any {
                // Empty directory: stamp the observable `NotConnected`
                // failure directly. `start_load` is deliberately NOT used —
                // it would begin a load no loader thread can answer,
                // leaving the panel spinning on "Đang tải danh bạ…".
                                self.contacts
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .mark_not_connected(0, &self.account);
            } else {
                // Rows already visible (SSE): a retry needs a fetch to run,
                // and none can start without a session. Leave the state
                // intact instead of clobbering an in-flight load.
                eprintln!("Danh bạ: thử lại khi chưa kết nối node — giữ nguyên trạng thái");
            }
            return;
        }
        // Session bound. Rows + cursor → resume with the next page; rows but
        // no cursor (the first page never succeeded; the rows on screen are
        // SSE-observed) → reload the FIRST page keeping the rows visible;
        // no rows → fresh first-page load (`load_contacts_directory()`), so a
        // bound-but-rowless directory retries exactly like a fresh open.
        if any && more {
            self.load_next_contacts_page();
        } else if any {
            self.load_contacts_directory_inner(true);
        } else {
            self.load_contacts_directory();
        }
    }

    /// Bind a session to an existing app (click-c3 headless tests): the
    /// production path builds `NotifyApp` with `session: Some(..)` and the
    /// same `epoch`; without an explicit bind the headless app has NO
    /// session, so every retry/first-page path takes the
    /// "chưa kết nối node" branch and can never reach a page apply.
    /// Test-only seam; `#[cfg(test)]` keeps it out of the shipped binary.
    #[cfg(test)]
    pub(crate) fn bind_test_session(&mut self, session: Arc<Session>) {
        self.session = Some(session);
    }

    fn apply_contacts_page(&mut self, generation: u64, result: Result<crate::contacts::NodePage, LoadFailure>) {
        // Freshness gate (click-d): a page belongs to the load that is
        // actually in flight. It is accepted only when the echoed generation
        // matches BOTH the app epoch and the generation the directory
        // recorded in `begin()`. Both matter:
        //  - the app epoch advances on reconnect (`SessionEnded` bumps it;
        //    `connect()` starts a new load with the NEW epoch), so a page
        //    from an older session's load must still drop, and
        //  - the directory generation is independent of the app epoch and
        //    is what `load_contacts_directory_inner` / `load_next_contacts_page`
        //    echo. Checking the epoch alone dropped every page whose load
        //    started before the current epoch (always the case headless,
        //    where `start_load`/`retry` run on a traycrash app whose epoch
        //    is already past the directory's initial generation) — the load
        //    then never left `Loading` and the panel spun forever.
        // Checking the directory generation alone would let a page from a
        // pre-reconnect load apply to the post-reconnect directory. The
        // conjunction is the correct "belongs to the load that is in
        // flight" check.
        let belongs_to_current_load = {
            let dir = self
                .contacts
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            generation == dir.load_generation()
        };
        if generation != self.epoch || !belongs_to_current_load {
            return;
        }
        let account = self.account.clone();
        match result {
            Ok(page) => {
                self.contacts
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .apply_page_at(generation, &account, page, wall_now_ms());
            }
            Err(failure) => {
                self.contacts
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .fail_load(generation, &account, failure.kind);
            }
        }
    }

    // Observe node traffic independently of notification pause and toast filters.
    // Demo cards bypass this path. Release the directory lock before manager callbacks.
    fn observe_contact(&self, message: &Message) {
        self.contacts
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .observe(message);
    }

    fn toggle_filter(&mut self, account: &str, conversation: &str) {
        let active = self.filter_prefs.enabled(account, conversation);
        match self.filter_prefs.set(account, conversation, !active) {
            Ok(()) => {
                if self.env_path.is_some() { self.filter_prefs_error = None; }
            }
            Err(error) => {
                self.filter_prefs_error = Some(format!("Không lưu được toast-filters.json: {error}. Giữ nguyên tùy chọn."));
                self.bus.push(AppMsg::TrayOpen);
            }
        }
    }

    fn contacts_filter_ui(&mut self, ui: &mut Ui<'_>) {
        let rows = self.contacts.lock().unwrap_or_else(|e| e.into_inner()).search("");
        if rows.is_empty() { return; }
        ui.card().w_fill().p(12.0).gap(6.0).children(|ui| {
            ui.heading("Danh bạ");
            ui.scroll().w_fill().h((rows.len() as f32 * 36.0).min(216.0)).children(|ui| {
                ui.column().w_fill().gap(4.0).children(|ui| {
                    for contact in &rows {
                        let conversation = contact.popup_key();
                        let active = self.filter_prefs.enabled(&contact.account, &conversation);
                        ui.key(("filter", &contact.account, &conversation), |ui| {
                            ui.row().w_fill().gap(8.0).children(|ui| {
                                if filter_button(ui, active) {
                                    self.toggle_filter(&contact.account, &conversation);
                                }
                                ui.text(contact.label()).truncate().w_fill();
                            });
                        });
                    }
                });
            });
        });
    }

    fn route_popup(&self, message: Message) {
        let (conversation, _) = image_identity(&message);
        if self.filter_prefs.enabled(&message.account, &conversation) {
            self.popup_mgr.add_silent(message);
        } else {
            self.popup_mgr.add(message);
        }
    }

    fn select_contact(&mut self, _contact: Contact) -> bool {
        // Ordinary row selection must never arm/persist the global filter.
        true
    }

    fn select_contact_filter(&mut self, contact: Contact) {
        // Only the dedicated row affordance reaches this v2 exact-selector path.
        let filter = contact.filter();
        self.popup_mgr.set_filter(filter);
        self.save_toast_preferences();
    }

    /// Pausing intentionally consumes incoming messages; never stall the engine
    /// or replay a muted backlog on resume. Existing cards/health alerts remain.
    fn deliver_message(&self, epoch: u64, message: Message, ack: mpsc::Sender<Result<(), Error>>) {
        // Traffic on the current session proves the app<->node
        // path is alive: drop any stale link alert before the
        // card lands, so the banner never outlives live messages
        // (owner 2026-12-16 14:06). A stale-epoch delivery still
        // acks (the cursor contract) but clears nothing.
        if epoch == self.epoch {
            self.popup_mgr.clear_alerts(true);
        }
        self.observe_contact(&message);
        let (conversation, _) = image_identity(&message);
        // Luôn ghi tin vào ChatHistory + chat_last_msg TRƯỚC nhánh cửa sổ, để
        // mở cửa sổ sau vẫn có tin RAM để seed (không hiện "Chưa có tin nhắn").
        self.chat_last_msg
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert((message.account.clone(), conversation.clone()), message.clone());
        self.chat_history.apply_sse(&message.account, &conversation, &message);
        if self.chat_windows.has_window(&message.account, &conversation) {
            // Hội thoại đang mở cửa sổ chat: tin vào thẳng cửa sổ (RAM + badge),
            // không nhảy toast nữa (SPEC §2).
            self.chat_can_reply
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert((message.account.clone(), conversation.clone()), message.can_reply());
            self.bus.push(AppMsg::ChatHistoryChanged(message.account.clone(), conversation));
        } else if self.notifications_enabled {
            self.route_popup(message);
        }
        let _ = ack.send(Ok(()));
    }
}

impl NotifyApp {
    fn chat_window(account: &str, conv: &str) -> Window {
        Window::named(chatwindow::window_name(account, conv))
    }

    /// Options cửa sổ chat: CPUI riêng 720×860 mặc định, resize được, tiêu đề =
    /// tên hội thoại, taskbar hiện bình thường (KHÔNG skip_taskbar).
    fn chat_options(&self, title: &str, rect: chatwindow::ChatRect) -> Options {
        let title = if title.trim().is_empty() { "Zalo Toast — Chat" } else { title };
        Options::new(title)
            .size(rect.w as f32, rect.h as f32)
            .min_size(chatwindow::MIN_WIDTH, chatwindow::MIN_HEIGHT)
            .position(rect.x as f32, rect.y as f32)
            .resizable(true)
            .appearance(Appearance::Dark)
            .themes(dark_theme(), dark_theme())
    }

    fn chat_work_area(&self) -> (i32, i32, i32, i32) {
        let scale = winutil::system_scale_factor();
        winutil::work_area(&self.monitor)
            .map(|physical| winpos::logical_work_area(physical, scale))
            .unwrap_or((0, 0, 1920, 1080))
    }

    fn open_chat_window(
        &mut self,
        app: &mut AppControl<'_>,
        account: &str,
        conv: &str,
        title: &str,
        can_reply: bool,
    ) {
        let outcome = self.chat_windows.expand(account, conv, title);
        let window = Self::chat_window(account, conv);
        self.chat_can_reply
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert((account.to_string(), conv.to_string()), can_reply);
        if outcome == chatwindow::ExpandOutcome::FocusExisting {
            // Đã có cửa sổ: đưa lên trước + focus, không mở trùng, không tải lại.
            app.focus_window(window);
            return;
        }
        // Chặng C: bật Lưu local → đọc file hiện ngay (offline xem được), rồi
        // open() bên dưới fetch bù từ node và khử trùng msg_id. Tắt = RAM-only.
        let key = (account.to_string(), conv.to_string());
        if let Some(store) = self.chat_store.clone() {
            let stats = store.stats(account, conv);
            self.chat_stats
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(key.clone(), stats);
            if self.chat_save_local.is_enabled(account, conv) {
                let local = store.read(account, conv);
                if !local.is_empty() {
                    self.chat_history.preload(account, conv, local);
                }
            }
        }
        // Seed ngay tin RAM của hội thoại (cards/toast + tin cuối) trước khi
        // fetch bù /v1/history; fetch rỗng/lỗi sẽ giữ nguyên tin seed.
        let mut seed = self.popup_mgr.conversation_messages(account, conv);
        if let Some(last) = self
            .chat_last_msg
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&(account.to_string(), conv.to_string()))
            .cloned()
        {
            seed.push(last);
        }
        if !seed.is_empty() {
            let messages: Vec<_> = seed
                .iter()
                .map(zrust_notify_cpui::chat_history::history_message_from_engine)
                .collect();
            self.chat_history
                .seed_ram(account, conv, messages, self.session.is_some());
        }
        let rect = self.chat_positions.restore(&self.monitor, self.chat_work_area());
        let title = self
            .chat_windows
            .get(account, conv)
            .map(|w| w.title.clone())
            .unwrap_or_else(|| title.to_string());
        app.open_window(window, self.chat_options(&title, rect));
        app.focus_window(window);
        // Cache A: RAM có rồi thì open() no-op (mở tức thì); chưa có thì tải trang
        // đầu 100 tin ở thread nền để không chặn UI thread.
        if let Some(session) = self.session.clone() {
            let history = self.chat_history.clone();
            let bus = self.bus.clone();
            let (a, c) = (account.to_string(), conv.to_string());
            std::thread::spawn(move || {
                history.open(&session, &a, &c);
                bus.push(AppMsg::ChatHistoryChanged(a, c));
            });
        }
    }

    fn persist_chat_positions(&mut self, key: &(String, String)) {
        if let Some(rect) = self.chat_rects.get(key).copied() {
            self.chat_positions.remember(&self.monitor, rect);
        }
        let Some(path) = self.env_path.clone() else { return; };
        let result = (|| -> Result<(), &'static str> {
            let mut saved = settings::load(&path)?.unwrap_or_default();
            saved.chat_positions = self.chat_positions.clone();
            settings::save(&path, &saved)
        })();
        if let Err(error) = result {
            self.status = format!("Không lưu được vị trí cửa sổ chat: {error}");
        }
    }

    /// Chặng C: lưu trạng thái toggle Lưu local vào settings (.env), không đụng khóa khác.
    fn persist_chat_save_local(&mut self) {
        let Some(path) = self.env_path.clone() else {
            self.status = "Không xác định được .env; trạng thái Lưu local chưa lưu.".to_string();
            return;
        };
        let result = (|| -> Result<(), &'static str> {
            let mut saved = settings::load(&path)?.unwrap_or_default();
            saved.chat_save_local = self.chat_save_local.clone();
            settings::save(&path, &saved)
        })();
        if let Err(error) = result {
            self.status = format!("Không lưu được trạng thái Lưu local: {error}");
        }
    }

    /// Chặng C: append snapshot RAM vào JSONL khi toggle hội thoại đang BẬT.
    /// Toggle TẮT = không chạm đĩa (RAM-only tuyệt đối).
    fn persist_chat_snapshot(&mut self, account: &str, conv: &str) {
        let Some(store) = self.chat_store.clone() else { return; };
        if !self.chat_save_local.is_enabled(account, conv) {
            return;
        }
        let snap = self.chat_history.snapshot(account, conv);
        if snap.messages.is_empty() {
            return;
        }
        match crate::chat_persist::persist_messages_if_enabled(
            &self.chat_save_local,
            &store,
            account,
            conv,
            &snap.messages,
        ) {
            Ok(stats) => {
                self.chat_stats
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .insert((account.to_string(), conv.to_string()), stats);
            }
            Err(error) => {
                self.status = format!("Không lưu được lịch sử chat local: {error}");
            }
        }
    }

    fn chat_action(
        &mut self,
        app: &mut AppControl<'_>,
        account: &str,
        conv: &str,
        action: crate::chatwindow_cpui::Action,
    ) {
        use crate::chatwindow_cpui::Action;
        let key = (account.to_string(), conv.to_string());
        match action {
            Action::Minimize => {
                // Thu về toast: đóng cửa sổ, GIỮ RAM lịch sử + draft; thẻ toast
                // hoạt động lại (không còn trong registry).
                self.chat_windows.minimize(account, conv);
                self.chat_views.remove(&key);
                self.chat_can_reply.lock().unwrap_or_else(|e| e.into_inner()).remove(&key);
                app.close_window(Self::chat_window(account, conv));
                self.persist_chat_positions(&key);
            }
            Action::Close => {
                // Tắt hẳn (✕): đóng + giải phóng RAM engine của hội thoại.
                self.chat_windows.close_hard(&self.chat_history, account, conv);
                self.chat_views.remove(&key);
                self.chat_can_reply.lock().unwrap_or_else(|e| e.into_inner()).remove(&key);
                app.close_window(Self::chat_window(account, conv));
                self.persist_chat_positions(&key);
            }
            Action::Retry => {
                if let Some(session) = self.session.clone() {
                    let history = self.chat_history.clone();
                    let bus = self.bus.clone();
                    let (a, c) = (account.to_string(), conv.to_string());
                    std::thread::spawn(move || {
                        history.retry(&session, &a, &c);
                        bus.push(AppMsg::ChatHistoryChanged(a, c));
                    });
                }
            }
            Action::LoadMore => {
                if let Some(session) = self.session.clone() {
                    let history = self.chat_history.clone();
                    let bus = self.bus.clone();
                    let (a, c) = (account.to_string(), conv.to_string());
                    std::thread::spawn(move || {
                        history.load_more(&session, &a, &c);
                        bus.push(AppMsg::ChatHistoryChanged(a, c));
                    });
                }
            }
            Action::JumpToBottom => {
                self.chat_history.mark_scrolled_to_bottom(account, conv);
            }
            // Chặng C: toggle Lưu local opt-in từng hội thoại, persist settings.
            Action::ToggleMenu => {}
            Action::ToggleSave => {
                let on = !self.chat_save_local.is_enabled(account, conv);
                if on && self.chat_store.is_none() {
                    self.status = crate::chat_persist::NO_STORE_ERROR.to_string();
                } else {
                    self.chat_save_local.set(account, conv, on);
                    self.persist_chat_save_local();
                    if on {
                        if let Some(store) = self.chat_store.clone() {
                            let snap = self.chat_history.snapshot(account, conv);
                            match store.append(account, conv, &snap.messages) {
                                Ok(stats) => {
                                    self.chat_stats
                                        .lock()
                                        .unwrap_or_else(|e| e.into_inner())
                                        .insert(key.clone(), stats);
                                    self.status = format!(
                                        "Đã bật Lưu local cho hội thoại — {}",
                                        crate::chat_persist::storage_summary(&stats).to_lowercase()
                                    );
                                }
                                Err(error) => {
                                    self.chat_save_local.set(account, conv, false);
                                    self.persist_chat_save_local();
                                    self.status = format!("Không bật được Lưu local: {error}");
                                }
                            }
                        }
                    } else {
                        // Không xóa lén: hỏi [Xóa] [Giữ lại] nếu đã có dữ liệu.
                        let stats = self
                            .chat_store
                            .as_ref()
                            .map(|s| s.stats(account, conv))
                            .unwrap_or_default();
                        self.chat_stats
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .insert(key.clone(), stats);
                        if stats.messages > 0 {
                            self.chat_confirm_delete.insert(key.clone());
                        }
                        self.status = "Đã tắt Lưu local.".to_string();
                    }
                }
                self.bus.push(AppMsg::ChatHistoryChanged(account.to_string(), conv.to_string()));
            }
            Action::DeleteStored => {
                let stats = self
                    .chat_store
                    .as_ref()
                    .map(|s| s.stats(account, conv))
                    .unwrap_or_default();
                self.chat_stats
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .insert(key.clone(), stats);
                if stats.messages > 0 {
                    self.chat_confirm_delete.insert(key.clone());
                }
                self.bus.push(AppMsg::ChatHistoryChanged(account.to_string(), conv.to_string()));
            }
            Action::ConfirmDelete(choice) => {
                if choice {
                    if let Some(store) = &self.chat_store {
                        match store.delete(account, conv) {
                            Ok(()) => self.status = "Đã xóa dữ liệu đã lưu của hội thoại.".to_string(),
                            Err(error) => self.status = error,
                        }
                    }
                    self.chat_stats
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .insert(key.clone(), Default::default());
                } else {
                    self.status = "Đã giữ lại dữ liệu đã lưu.".to_string();
                }
                self.chat_confirm_delete.remove(&key);
                self.bus.push(AppMsg::ChatHistoryChanged(account.to_string(), conv.to_string()));
            }
            Action::DraftChanged(text) => {
                // Giữ draft trong engine RAM: thu về toast/mở lại vẫn còn.
                self.chat_history.set_draft(account, conv, text);
            }
            Action::Send { cli_msg_id, idem, text, quote } => {
                self.start_chat_send(account, conv, &cli_msg_id, &idem, &text, quote);
            }
            Action::RetrySend(cli) => {
                let item = self
                    .chat_views
                    .get(&key)
                    .and_then(|v| v.composer.get(&cli).cloned());
                if let Some(item) = item {
                    self.start_chat_send(
                        account,
                        conv,
                        &item.cli_msg_id,
                        &item.idem,
                        &item.text,
                        item.quote.as_ref().map(|q| q.index),
                    );
                }
            }
            // View đã đặt/hủy quote + trạng thái composer; không cần host làm gì thêm.
            Action::ReplyTo(_) | Action::CancelReply | Action::FocusComposer | Action::FocusSend | Action::FocusReact(_) => {}
            Action::React { index, icon } => {
                self.chat_react(account, conv, index, &icon);
            }
            Action::OpenImage(index) => {
                let snap = self.chat_history.snapshot(account, conv);
                if let Some(m) = snap.messages.get(index) {
                    if let Some(media) = &m.media {
                        let media = zrust_notify_cpui::engine::Media {
                            href: media.href.clone(),
                            thumb: media.thumb.clone(),
                            width: media.width,
                            height: media.height,
                        };
                        open_chat_image(app, media, format!("chat|{account}|{conv}"));
                    }
                }
            }
            Action::Download(index) => {
                let snap = self.chat_history.snapshot(account, conv);
                if let Some(m) = snap.messages.get(index) {
                    if let Some(crate::chatwindow::MediaAction::Download { href, title }) =
                        crate::chatwindow::download_command(m)
                    {
                        let dir = winutil::downloads_dir().and_then(|dir| {
                            if dir.is_dir() { Ok(dir) } else { Err("không có thư mục Downloads".to_string()) }
                        });
                        let k = format!("chat|{account}|{conv}|{}|{href}", m.msg_id);
                        match dir {
                            Ok(dir) => self.file_downloads.start(k, href, title, dir),
                            Err(reason) => self.file_downloads.fail(&k, &reason),
                        }
                    }
                }
            }
        }
    }

    /// Gửi tin composer qua đúng đường send hiện có (send_reply/quote/mention,
    /// idem giữ nguyên khi Gửi lại). Lỗi/mất nối → Failed + giữ draft, KHÔNG
    /// xếp hàng âm thầm.
    fn start_chat_send(
        &mut self,
        account: &str,
        conv: &str,
        cli: &str,
        idem: &str,
        text: &str,
        quote_index: Option<usize>,
    ) {
        let key = (account.to_string(), conv.to_string());
        let fail = |this: &mut Self, reason: &str| {
            if let Some(v) = this.chat_views.get_mut(&key) {
                v.composer.fail(cli, reason);
            }
            this.status = format!("Gửi lỗi: {reason} — giữ draft, không xếp hàng ẩn. Bấm Gửi lại để thử.");
            this.bus.push(AppMsg::ChatHistoryChanged(account.to_string(), conv.to_string()));
        };
        let connected = self.status_live_connected();
        if !connected {
            fail(self, "mất kết nối — giữ draft");
            return;
        }
        let Some(session) = self.session.clone() else {
            fail(self, "chưa kết nối node — giữ draft");
            return;
        };
        let last = self
            .chat_last_msg
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&key)
            .cloned();
        let Some(msg) = last else {
            fail(self, "chưa có tin gốc để gửi — giữ draft");
            return;
        };
        let quoted = if let Some(qi) = quote_index {
            let snap = self.chat_history.snapshot(account, conv);
            match snap.messages.get(qi) {
                Some(qm) if qm.msg_id == msg.msg_id => true,
                _ => {
                    fail(self, "tin gốc trích dẫn không còn khớp — bỏ trích dẫn rồi gửi lại");
                    return;
                }
            }
        } else {
            false
        };
        let bus = self.bus.clone();
        let (a, c) = (account.to_string(), conv.to_string());
        let (cli_s, idem_s, text_s) = (cli.to_string(), idem.to_string(), text.to_string());
        std::thread::spawn(move || {
            let result = (|| -> Result<(), String> {
                if msg.is_group {
                    let mention_name = format!("@{}", msg.sender);
                    let reply_text = format!("{} {}", mention_name, text_s);
                    session
                        .send_reply_quoted_with_mention(&msg, &reply_text, &idem_s, &mention_name)
                        .map_err(|e| e.message().to_string())
                } else if quoted {
                    session
                        .send_reply_quoted(&msg, &text_s, &idem_s)
                        .map_err(|e| e.message().to_string())
                } else {
                    session
                        .send_reply(&msg, &text_s, &idem_s)
                        .map_err(|e| e.message().to_string())
                }
            })();
            bus.push(AppMsg::ChatSendResult(a, c, cli_s, result));
            bus.push(AppMsg::ChatHistoryChanged(
                // wake để vẽ lại trạng thái Sending/Failed
                String::new(),
                String::new(),
            ));
        });
    }

    /// React trên tin trong cửa sổ chat (idem ổn định theo tin+icon).
    fn chat_react(&mut self, account: &str, conv: &str, index: usize, icon: &str) {
        let Some(session) = self.session.clone() else {
            self.status = "Chưa kết nối node — không thả được react.".to_string();
            return;
        };
        let snap = self.chat_history.snapshot(account, conv);
        let Some(hm) = snap.messages.get(index) else { return; };
        let last = self
            .chat_last_msg
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&(account.to_string(), conv.to_string()))
            .cloned();
        let Some(msg) = last.filter(|m| m.msg_id == hm.msg_id) else {
            self.status = "Không còn nguồn tin để thả react (cần tin mới từ node).".to_string();
            return;
        };
        let idem = crate::chatwindow::stable_idem("chat-react", account, conv, &format!("{}|{icon}", hm.msg_id));
        let bus = self.bus.clone();
        let icon_s = icon.to_string();
        std::thread::spawn(move || {
            let result = session.react(&msg, &icon_s, None, &idem);
            bus.push(AppMsg::StatusLine(match result {
                Ok(()) => format!("Đã gửi react {icon_s}."),
                Err(e) => format!("React lỗi: {}", e.message()),
            }));
        });
    }

    fn chat_ui_at(&mut self, ui: &mut Ui<'_>, account: &str, conv: &str, now_ms: i64) {
        let key = (account.to_string(), conv.to_string());
        let snap = self.chat_history.snapshot(account, conv);
        let title = self
            .chat_windows
            .get(account, conv)
            .map(|w| w.title.clone())
            .unwrap_or_default();
        let connected = self.status_live_connected();
        let stream_link = self.conn_tracker.stream_link();
        let save_local = self.chat_save_local.is_enabled(account, conv);
        let stored = self
            .chat_stats
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&key)
            .copied()
            .unwrap_or_else(|| {
                self.chat_store
                    .as_ref()
                    .map(|s| s.stats(account, conv))
                    .unwrap_or_default()
            });
        let show_confirm = self.chat_confirm_delete.contains(&key);
        let can_reply = self
            .chat_can_reply
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&key)
            .copied()
            .unwrap_or(true);
        let view = self.chat_views.entry(key.clone()).or_default();
        let mut media_downloads = HashMap::new();
        for (index, message) in snap.messages.iter().enumerate() {
            let Some(media) = &message.media else { continue };
            let href = if media.href.trim().is_empty() { media.thumb.trim() } else { media.href.trim() };
            if href.is_empty() {
                media_downloads.insert(index, chatwindow::ChatMediaDownloadState::Disabled("Không có liên kết tải".into()));
                continue;
            }
            let key = format!("chat|{account}|{conv}|{}|{href}", message.msg_id);
            match self.file_downloads.state(&key) {
                FileDownloadState::Loading { .. } => {
                    media_downloads.insert(index, chatwindow::ChatMediaDownloadState::Loading);
                }
                FileDownloadState::Failed { reason } => {
                    media_downloads.insert(index, chatwindow::ChatMediaDownloadState::Failed(reason));
                }
                FileDownloadState::Idle | FileDownloadState::Saved { .. } => {}
            }
        }
        if media_downloads.values().any(|s| matches!(s, chatwindow::ChatMediaDownloadState::Loading)) {
            ui.request_repaint_after(Duration::from_millis(100));
        }
        let vm = ChatVm::from_history(account, conv, &title, &snap, connected, save_local, can_reply)
            .with_link_state(stream_link)
            .with_storage(stored.messages, stored.bytes)
            .with_delete_confirm(show_confirm)
            .with_media_downloads(media_downloads);
        view.ui(ui, &vm, now_ms);
        let actions: Vec<_> = view.drain_actions().collect();
        if let Some((wx, wy)) = ui.window_position() {
            let (sw, sh) = ui.window_size();
            if sw > 0.0 && sh > 0.0 {
                self.chat_rects.insert(
                    key,
                    chatwindow::ChatRect::new(wx as i32, wy as i32, sw as i32, sh as i32),
                );
            }
        }
        for action in actions {
            self.bus.push(AppMsg::ChatAction(account.to_string(), conv.to_string(), action));
        }
    }
}

impl App for NotifyApp {
    fn update(&mut self, app: &mut AppControl<'_>) {
        self.node_metadata.configure(&self.node_url);
        self.refresh_node_snapshot();
        self.bus.set_waker(app.waker());
        #[cfg(windows)]
        {
            tray::init_notifications(app.waker());
            for _ in tray::take_notification_clicks() {
                self.bus.push(AppMsg::TrayOpen);
            }
        }
        if let Some(tray) = &self.desktop_tray {
            tray.wake_with(app.waker());
            tray.poll();
            tray.set_contacts_enabled(self.contacts_panel_state.tray_checked());
        }
        // Edge hover is owned by the watcher thread (contacts_edge_watch):
        // poll ~150ms only while Hidden, condvar sleep otherwise.
        if self.contacts_open_check {
            self.contacts_open_check = false;
            if self.contacts_panel_state.mode() == crate::contacts_panel_state::Mode::Open
                && !app.is_window_visible(contacts_window())
            {
                let message =
                    "Không mở được cửa sổ Danh bạ: yêu cầu hiển thị nhưng cửa sổ chưa hiện."
                        .to_string();
                eprintln!("{message}");
                self.status = message;
            }
        }
        if let Some(instance) = &self.instance {
            instance.wake_with(app.waker());
            for activation in instance.activations() {
                // The replacement must acquire ownership after this process exits.
                if !activation.args().iter().any(|arg| arg == "--update-restart") {
                    self.bus.push(AppMsg::TrayOpen);
                }
            }
        }
        if let Some(shortcuts) = &self.shortcuts {
            shortcuts.wake_with(app.waker());
            for event in shortcuts.events() {
                match event {
                    cpui_desktop::Event::Pressed(key) if Some(key) == cpui::Shortcut::parse("ctrl-shift-space") => {
                        self.bus.push(AppMsg::ShortcutPopup);
                    }
                    cpui_desktop::Event::Pressed(key) if Some(key) == cpui::Shortcut::parse("ctrl-shift-m") => {
                        self.notifications_enabled = !self.notifications_enabled;
                        if let Some(tray) = &self.desktop_tray {
                            tray.set_notifications_enabled(self.notifications_enabled);
                        }
                        self.bus.push(AppMsg::StatusLine(if self.notifications_enabled {
                            "Thông báo tin nhắn: bật (Ctrl+Shift+M để đổi).".into()
                        } else {
                            "Thông báo tin nhắn: tạm tắt (Ctrl+Shift+M để bật).".into()
                        }));
                    }
                    cpui_desktop::Event::Rejected(key) => self.bus.push(AppMsg::StatusLine(format!("Phím tắt bị từ chối: {key:?}"))),
                    _ => {}
                }
            }
        }
        let first_update = !self.started;
        if !self.started && self.start() {
            app.open_window(Window::MAIN, self.main_window_options());
        }
        if first_update {
            self.maybe_auto_show_changelog(app);
            start_update_check(self.bus.clone());
        }
        if first_update && self.tray_ready && self.desktop_tray.is_some() {
            if let Some(transition) = self.contacts_panel_state.startup() {
                self.apply_contacts_transition(app, transition);
            }
        }
        let mut summon_popup = false;
        for msg in self.bus.drain() {
            match msg {
                AppMsg::ShortcutPopup => summon_popup = true,
                AppMsg::TrayOpen => {
                    app.open_window(Window::MAIN, self.main_window_options());
                    app.focus_window(Window::MAIN);
                }
                AppMsg::Contacts => {
                    let transition = self.contacts_panel_state.tray_toggle();
                    self.apply_contacts_transition(app, transition);
                }
                AppMsg::ContactsCloseExplicit => {
                    let transition = self.contacts_panel_state.close_clicked();
                    self.apply_contacts_transition(app, transition);
                }
                AppMsg::ContactsHideTemp => {
                    if let Some(transition) = self.contacts_panel_state.hide_panel() {
                        self.apply_contacts_transition(app, transition);
                    }
                }
                AppMsg::ContactsBubbleClick => {
                    if let Some(transition) = self.contacts_panel_state.bubble_clicked() {
                        self.apply_contacts_transition(app, transition);
                    }
                }
                AppMsg::ContactsOpenCheck => {}
                AppMsg::LoadContacts => self.load_contacts_directory(),
                AppMsg::ContactsNextPage => self.load_next_contacts_page(),
                AppMsg::ContactsRetry => self.retry_contacts_directory(),
                AppMsg::ContactsReloadFirstPage => self.load_contacts_directory_inner(true),
                AppMsg::ContactsPage(generation, result) => {
                    self.apply_contacts_page(generation, result);
                }
                AppMsg::ContactFilter(epoch, contact) => {
                    if epoch == self.epoch { self.toggle_filter(&contact.account, &contact.popup_key()); }
                }
                AppMsg::ContactToggle(epoch, contact, kind) => {
                    if epoch == self.epoch {
                        let key = contact.popup_key();
                        match kind {
                            crate::contacts_panel_state::ToggleKind::Pin => {
                                let ident = zrust_notify_cpui::contacts::pin_identity(&contact);
                                let mut keys: std::collections::HashSet<String> =
                                    self.popup_mgr.pinned_conversations().into_iter().collect();
                                let now = !keys.contains(&ident);
                                if now { keys.insert(ident); } else { keys.remove(&ident); }
                                self.popup_mgr.set_pinned_conversations(keys.iter().cloned().collect());
                                self.save_toast_preferences();
                            }
                            crate::contacts_panel_state::ToggleKind::Filter => {
                                self.toggle_filter(&contact.account, &key);
                            }
                            crate::contacts_panel_state::ToggleKind::AutoImage => {
                                let active = self.image_prefs.enabled(&contact.account, &key);
                                match self.image_prefs.set(&contact.account, &key, !active) {
                                    Ok(()) => {
                                        if self.env_path.is_some() { self.image_prefs_error = None; }
                                    }
                                    Err(e) => {
                                        self.image_prefs_error = Some(format!("Không lưu được image-prefs.json: {e}. Giữ nguyên tùy chọn."));
                                    }
                                }
                            }
                        }
                    }
                }
                AppMsg::ContactSelected(epoch, contact) => {
                    if epoch == self.epoch && !self.select_contact(contact) {
                        app.open_window(Window::MAIN, self.main_window_options());
                    }
                }
                AppMsg::ContactFilterSelected(epoch, contact) => {
                    if epoch == self.epoch {
                        self.select_contact_filter(contact);
                    }
                }
                AppMsg::TrayDemo => self.show_demo(),
                AppMsg::TrayCheckUpdate => {
                    app.open_window(Window::MAIN, self.main_window_options());
                    start_update_check(self.bus.clone());
                }
                AppMsg::TrayChangelog => self.open_changelog(app),
                AppMsg::InstallUpdate => {
                    if let Some(release) = self.pending_update.clone() {
                        self.shutdown_session();
                        start_update_install(self.bus.clone(), release);
                    }
                }
                AppMsg::TrayNextMonitor => self.next_monitor(),
                AppMsg::TrayQuit => {
                    self.persist_window_position();
                    self.shutdown_session();
                    app.quit();
                }
                AppMsg::Arrived(epoch, m, ack) => {
                    self.deliver_message(epoch, m, ack);
                }
                AppMsg::Status(epoch, s) => {
                    if self.session_status(epoch, s) && !tray::notify_connected() {
                        self.status = "Đã kết nối, nhưng không tìm thấy cửa sổ khay.".to_string();
                        app.open_window(Window::MAIN, self.main_window_options());
                    }
                }
                AppMsg::Recheck(epoch, result) => {
                    if epoch == self.epoch {
                        self.rechecking = false;
                        match result {
                            Ok(snap) => {
                                self.recheck_error = None;
                                self.node_checked_at_ms = Some(snap.checked_at_ms);
                                let live = self.status_live_connected();
                                let warning = snap.outcome.warning.clone();
                                self.apply_node_outcome(snap.outcome);
                                if live {
                                    // Recheck does not emit a status line: keep
                                    // the visible status/tooltip in sync so a
                                    // cleared warning cannot linger in the
                                    // paragraph after the banner disappears.
                                    self.status = match warning {
                                        Some(w) => format!("{w} {STATUS_CONNECTED}"),
                                        None => STATUS_CONNECTED.to_string(),
                                    };
                                }
                            }
                            Err(e) => {
                                self.recheck_error = Some(e.message().to_string());
                            }
                        }
                    }
                }
                AppMsg::StatusLine(s) => {
                    // Generic UI notices must not mutate the structured SSE
                    // link state used by open chat windows and send guards.
                    self.status = s;
                }
                AppMsg::Health(epoch, h) => {
                    self.on_health(epoch, h);
                }
                AppMsg::Login(epoch, l) => {
                    self.on_login(epoch, l);
                }
                AppMsg::LoginCall(epoch, result) => {
                    if epoch == self.epoch {
                        match result {
                            Ok(state) => self.apply_login_update(state),
                            Err(e) => {
                                if let Some(p) = &mut self.login_panel {
                                    p.busy = false;
                                    p.phase = "error".into();
                                    p.error = Some(e.message().to_string());
                                }
                            }
                        }
                    }
                }
                AppMsg::RunEnded(epoch, err) => {
                    let current = epoch == self.epoch;
                    let config_changed = err
                        .as_ref()
                        .is_some_and(|e| e.code == "CONFIG_CHANGED");
                    if self.session_ended(epoch, err) {
                        app.open_window(Window::MAIN, self.main_window_options());
                    }
                    if current && config_changed && self.session.is_none() {
                        // An auth-blocked retry found a corrected token in
                        // .env: reload it and connect again right away.
                        self.load_settings();
                        self.connect();
                    }
                }
                AppMsg::InteractionState(epoch, key, result) => {
                    if epoch == self.epoch {
                        self.interaction_queries.insert(key, (Instant::now(), false));
                        if let Ok(message) = result {
                            // A fetched message also proves the
                            // path is alive on this session.
                            self.popup_mgr.clear_alerts(true);
                            self.observe_contact(&message);
                            self.route_popup(message);
                        }
                    }
                }
                AppMsg::ChatExpand(account, conv, title, can_reply) => {
                    self.open_chat_window(app, &account, &conv, &title, can_reply);
                }
                AppMsg::ChatAction(account, conv, action) => {
                    self.chat_action(app, &account, &conv, action);
                }
                AppMsg::ChatHistoryChanged(account, conv) => {
                    if !account.is_empty() {
                        self.persist_chat_snapshot(&account, &conv);
                    }
                }
                AppMsg::ChatSendResult(account, conv, cli, result) => {
                    let key = (account.clone(), conv.clone());
                    let mut clear_sent = false;
                    if let Some(v) = self.chat_views.get_mut(&key) {
                        match &result {
                            Ok(()) => {
                                v.composer.succeed(&cli);
                                clear_sent = v.composer.sending().is_none();
                            }
                            Err(reason) => {
                                // Lỗi gửi: Failed + giữ/khôi phục draft, không xếp hàng ẩn.
                                v.composer.fail(&cli, reason);
                            }
                        }
                    }
                    if clear_sent {
                        if let Some(v) = self.chat_views.get_mut(&key) {
                            v.composer.clear_sent();
                        }
                    }
                    self.status = match result {
                        Ok(()) => "Node đã nhận yêu cầu gửi; chưa xác nhận người nhận đã nhận tin.".to_string(),
                        Err(reason) => format!("Gửi lỗi: {reason} — giữ draft, không xếp hàng ẩn."),
                    };
                }
                AppMsg::PopupChanged => {}
                AppMsg::UpdateStatus(status) => {
                    self.update_status = status;
                }
                AppMsg::UpdateReady(release) => {
                    self.pending_update = Some(release);
                }
                AppMsg::Update(event) => match event {
                    UpdateEvent::Checking => {
                        self.update_status = "Đang kiểm tra cập nhật…".to_string();
                    }
                    UpdateEvent::Available(tag) => {
                        self.update_status = format!("Có bản cập nhật {tag}; bấm Cập nhật để cài.");
                    }
                    UpdateEvent::Downloading => {
                        self.update_status = "Đang tải bản cập nhật…".to_string();
                    }
                    UpdateEvent::Installing => {
                        self.update_status =
                            "Đang cài cập nhật và chuẩn bị khởi động lại…".to_string();
                    }
                    UpdateEvent::RestartRequired => {
                        self.pending_update = None;
                        self.update_status = "Đã cài cập nhật; đang khởi động lại…".to_string();
                        self.shutdown_session();
                        self.want_quit = true;
                    }
                    UpdateEvent::NoUpdate => {
                        self.pending_update = None;
                        self.update_status = "Đã kiểm tra: app đang ở bản mới nhất.".to_string();
                    }
                    UpdateEvent::Error(error) => {
                        self.update_status = format!("Cập nhật lỗi: {error}");
                    }
                },
            }
        }
        // Reconcile the popup window with the card stack.
        self.toasts.sync(
            &self.popup_mgr.snapshot(),
            Instant::now(),
            winutil::animations_enabled(),
        );
        let has_cards = !self.toasts.items.is_empty()
            || self.popup_mgr.filtered_count() > 0
            || self.popup_mgr.alert(wall_now_ms()).is_some();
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
            TOAST_IMAGES.with(|images| images.borrow_mut().finish_frame());
            self.popup_open = false;
            self.popup_ready = false;
        }
        if summon_popup {
            if has_cards {
                app.focus_window(popup_window());
            } else {
                // No fabricated demo cards when the real stack is empty.
                app.open_window(Window::MAIN, self.main_window_options());
                app.focus_window(Window::MAIN);
            }
        }
        if self.want_quit {
            self.shutdown_session();
            app.quit();
        }
    }

    fn close_requested(&mut self, window: Window) -> bool {
        if window == changelog_window() {
            self.changelog_scroll_pending = false;
        }
        if window == image_window() {
            TOAST_IMAGES.with(|images| images.borrow_mut().close_viewer());
        }
        for (account, conv) in self.chat_windows.keys() {
            if window == Self::chat_window(&account, &conv) {
                // OS close (Alt+F4) = thu về toast: giữ RAM lịch sử + draft.
                let key = (account.clone(), conv.clone());
                self.chat_windows.os_close(&account, &conv);
                self.chat_views.remove(&key);
                self.chat_can_reply.lock().unwrap_or_else(|e| e.into_inner()).remove(&key);
                self.persist_chat_positions(&key);
            }
        }
        if window == popup_window() {
            TOAST_IMAGES.with(|images| images.borrow_mut().finish_frame());
            self.popup_open = false;
            self.popup_ready = false;
            self.popup_mgr.clear();
            self.toasts = ToastStack::default();
        }
        if window == contacts_window() || window == bubble_window() {
            // External close request (Alt+F4 / OS) on panel or bubble: treat
            // like × so nothing reappears on its own and the tray ✓ clears.
            let transition = self.contacts_panel_state.close_clicked();
            if transition.persist.is_some() {
                self.persist_contacts_closed(true);
            }
            self.contacts_open_check = false;
        }
        if window == Window::MAIN {
            // Owner 2026-12-17: remember the main-window placement before
            // closing (per monitor). Uses the last frame's CPUI position.
            self.persist_window_position();
            if !self.tray_ready {
                // Without a tray icon a closed main window would strand
                // the process; quit instead (the Go build's fallback).
                self.shutdown_session();
                self.want_quit = true;
            }
        }
        true
    }

    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.bus.set_waker(ui.waker());
        if ui.window() == contacts_window() {
            self.contacts_ui(ui);
            return;
        }
        if ui.window() == bubble_tip_window() {
            self.bubble_tip_ui(ui);
            return;
        }
        if ui.window() == bubble_window() {
            self.bubble_ui_at(ui, wall_now_ms());
            return;
        }
        for (account, conv) in self.chat_windows.keys() {
            if ui.window() == Self::chat_window(&account, &conv) {
                self.chat_ui_at(ui, &account, &conv, wall_now_ms());
                return;
            }
        }
        if ui.window() == popup_window() {
            self.popup_ui(ui);
        } else if ui.window() == image_window() {
            image_viewer_ui(ui);
        } else if ui.window() == changelog_window() {
            self.changelog_ui(ui);
        } else {
            self.main_ui(ui);
        }
    }
}

fn contacts_window() -> Window { Window::named("contacts-cpui") }

fn bubble_window() -> Window { Window::named("contacts-bubble") }

fn bubble_tip_window() -> Window { Window::named("contacts-bubble-tip") }

/// Saved bubble position per monitor (logical px), clamped to that monitor's
/// work area; missing entry keeps the default left-dock position. A saved
/// monitor that disappeared falls back to the primary work area.
/// Restore the bubble at its persisted dragged position using the durable
/// state (last drop device+position first, then per-monitor maps), clamping
/// into the monitor's logical work area (DPI scale applied). This replaces
/// the old lookup keyed by `self.monitor` (the toast monitor setting, often
/// "" = primary), which missed drops saved under a real device name.
fn bubble_options_for_state(
    state: &crate::contacts_persist::ContactsState,
    selected_monitor: &str,
) -> Options {
    let scale = winutil::system_scale_factor();
    let physical: Vec<_> = winutil::monitors()
        .into_iter()
        .map(|m| (m.device, m.primary, m.work_area))
        .collect();
    let areas = crate::contacts_persist::logical_monitors(&physical, scale);
    let (x, y) = crate::contacts_persist::resolve_bubble_position(state, selected_monitor, &areas);
    bubble_options_at(x, y)
}

fn bubble_saved_position(monitor: &str, positions: &crate::contacts_bubble::BubblePositions) -> (f32, f32) {
    use crate::contacts_bubble::{bubble_position_for, clamp_bubble};
    let scale = winutil::system_scale_factor();
    let fallback_area = winutil::monitors().into_iter().next().map(|m| m.work_area).unwrap_or((0, 0, 1920, 1080));
    let area = winutil::work_area(monitor).unwrap_or(fallback_area);
    let work = winpos::logical_work_area(area, scale);
    match positions.get(monitor) {
        Some(saved) => clamp_bubble(work, saved.x as f32, saved.y as f32),
        None => bubble_position_for(area, scale),
    }
}

/// Danh bạ bubble: CPUI window 44x44 (phương án A, vuông r=8), mép trái giữa
/// dọc work area của monitor đang chọn (logical px, clamp trong work area).
/// `skip_taskbar(true)` keeps it out of the taskbar (S5).
fn bubble_options(monitor: &str, positions: &crate::contacts_bubble::BubblePositions) -> Options {
    let (x, y) = bubble_saved_position(monitor, positions);
    bubble_options_at(x, y)
}

/// Danh bạ bubble window options at an already-resolved logical top-left.
fn bubble_options_at(x: f32, y: f32) -> Options {
    use crate::contacts_bubble::BUBBLE_SIZE;
    Options::new("Danh bạ")
        .size(BUBBLE_SIZE, BUBBLE_SIZE)
        .position(x, y)
        .resizable(false)
        .decorations(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .appearance(Appearance::Dark)
        .themes(dark_theme(), dark_theme())
        .visible(true)
}

/// Separate bubble tooltip window (S2): transparent, click-through, no focus,
/// no taskbar button, no decorations; positioned by `bubble_tip_position`.
fn bubble_tip_options(x: f32, y: f32) -> Options {
    use crate::contacts_bubble::{BUBBLE_TIP_H, BUBBLE_TIP_W};
    Options::new("Danh bạ — trợ giúp")
        .size(BUBBLE_TIP_W, BUBBLE_TIP_H)
        .position(x, y)
        .resizable(false)
        .decorations(false)
        .transparent(true)
        .click_through(true)
        .focused(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .appearance(Appearance::Dark)
        .themes(dark_theme(), dark_theme())
        .visible(true)
}

fn contacts_options(monitor: &str) -> Options {
    contacts_options_with(monitor, true)
}

/// Startup hidden: create the window already hidden so the first frame never
/// flashes on screen (options.visible(false)), no hide request needed.
fn contacts_options_hidden(monitor: &str) -> Options {
    contacts_options_with(monitor, false)
}

fn contacts_options_with(monitor: &str, visible: bool) -> Options {
    let area = winutil::work_area(monitor).unwrap_or((0, 0, 1920, 1080));
    // Win32 work areas are physical px; CPUI Options::position takes logical
    // px. Bootstrap converts with the system DPI scale (approximation for
    // mixed-DPI multi-monitor; the selected monitor's work area is used).
    let work = winpos::logical_work_area(area, winutil::system_scale_factor());
    Options::new("Danh bạ").size(360, 720)
        .position(work.0 as f32, work.1 as f32).resizable(false).decorations(false)
        .always_on_top(true).skip_taskbar(true).appearance(Appearance::Dark)
        .themes(dark_theme(), dark_theme())
        .visible(visible)
}

impl NotifyApp {
    fn bubble_work_area(&self) -> Option<(i32, i32, i32, i32)> {
        winutil::work_area(&self.monitor)
            .map(|area| winpos::logical_work_area(area, winutil::system_scale_factor()))
    }

    fn bubble_tip_pos_for(&self, ui: &Ui<'_>) -> Option<(f32, f32)> {
        let bubble = ui.window_position().or_else(|| {
            self.contacts_state
                .last_bubble
                .as_ref()
                .map(|l| (l.x as f32, l.y as f32))
                .or_else(|| self.bubble_positions.get(&self.monitor).map(|s| (s.x as f32, s.y as f32)))
        })?;
        let work = ui.window_monitor().map(|m| (
            m.work_area.x.round() as i32,
            m.work_area.y.round() as i32,
            (m.work_area.x + m.work_area.w).round() as i32,
            (m.work_area.y + m.work_area.h).round() as i32,
        )).or_else(|| self.bubble_work_area())?;
        Some(crate::contacts_bubble::bubble_tip_position(bubble, work))
    }

    fn persist_bubble_position(&mut self, x: f32, y: f32) {
        let monitors = winutil::monitors();
        let scale = winutil::system_scale_factor();
        let cx = x.round() as i32 + (crate::contacts_bubble::BUBBLE_SIZE as i32) / 2;
        let cy = y.round() as i32 + (crate::contacts_bubble::BUBBLE_SIZE as i32) / 2;
        let device = monitors.iter()
            .find(|m| winpos::work_area_contains(winpos::logical_work_area(m.work_area, scale), cx, cy))
            .map(|m| m.device.clone())
            .or_else(|| (!self.monitor.is_empty()).then(|| self.monitor.clone()));
        let Some(device) = device else { return; };
        let saved = crate::contacts_bubble::SavedBubble { x: x.round() as i32, y: y.round() as i32 };
        let last = crate::contacts_persist::LastBubble {
            device: device.clone(),
            x: saved.x,
            y: saved.y,
        };
        if self.contacts_state.last_bubble.as_ref() == Some(&last)
            && self.contacts_state.bubble_positions.get(&device) == Some(&saved)
        {
            return;
        }
        self.contacts_state.last_bubble = Some(last);
        self.contacts_state.bubble_positions.insert(device, saved);
        self.bubble_positions = self.contacts_state.bubble_positions.clone();
        if let Err(error) = self.persist_contacts_state_inner(self.contacts_state.mode) {
            let message = format!("Không lưu được vị trí bubble: {error}");
            self.settings_status = message.clone();
            self.status = message;
        }
    }

    fn bubble_ui_at(&mut self, ui: &mut Ui<'_>, now: i64) {
        use crate::contacts_bubble::{TOOLTIP_DELAY_MS, clamp_bubble};
        let clicked = self.contacts_bubble_view.ui(ui, now);
        if clicked {
            self.bus.push(AppMsg::ContactsBubbleClick);
        }
        if self.contacts_bubble_view.take_dropped() {
            if let Some((wx, wy)) = self.contacts_bubble_view.dropped_at().or_else(|| ui.window_position()) {
                let work = ui.window_monitor().map(|m| (
                    m.work_area.x.round() as i32,
                    m.work_area.y.round() as i32,
                    (m.work_area.x + m.work_area.w).round() as i32,
                    (m.work_area.y + m.work_area.h).round() as i32,
                )).or_else(|| self.bubble_work_area());
                if let Some(work) = work {
                    let (x, y) = clamp_bubble(work, wx, wy);
                    if (x - wx).abs() > 0.5 || (y - wy).abs() > 0.5 {
                        ui.set_window_position(x, y);
                    }
                    self.persist_bubble_position(x, y);
                }
            }
        }
        let escape = ui.input().keys.contains(&cpui::Key::Escape);
        let hover_ready = self.contacts_bubble_view.hovering()
            && !self.contacts_bubble_view.busy()
            && !ui.input().down
            && !clicked
            && self.contacts_panel_state.mode() != crate::contacts_panel_state::Mode::Open;
        if !hover_ready || escape {
            self.bubble_hover_since = None;
            self.bubble_tip_want = false;
        } else {
            let since = *self.bubble_hover_since.get_or_insert(now);
            let elapsed = now.saturating_sub(since);
            if elapsed >= TOOLTIP_DELAY_MS {
                self.bubble_tip_want = true;
                if !self.bubble_tip_open {
                    if let Some((x, y)) = self.bubble_tip_pos_for(ui) {
                        ui.open_window(bubble_tip_window(), bubble_tip_options(x, y));
                        self.bubble_tip_open = true;
                    }
                }
            } else {
                self.bubble_tip_want = false;
                ui.request_repaint_after(Duration::from_millis((TOOLTIP_DELAY_MS - elapsed).max(16) as u64));
            }
        }
        if self.bubble_tip_open && !self.bubble_tip_want {
            ui.request_repaint_after(Duration::from_millis(16));
        }
        ui.request_repaint_after(Duration::from_millis(100));
    }

    fn bubble_tip_ui(&mut self, ui: &mut Ui<'_>) {
        if !self.bubble_tip_want || ui.input().keys.contains(&cpui::Key::Escape) || ui.input().pressed {
            self.bubble_tip_want = false;
            self.bubble_tip_open = false;
            ui.close_window();
            return;
        }
        crate::contacts_bubble::bubble_tip_ui(ui);
        ui.request_repaint_after(Duration::from_millis(40));
    }

    fn contacts_ui(&mut self, ui: &mut Ui<'_>) {
        self.contacts_ui_at(ui, wall_now_ms());
    }

    fn contacts_ui_at(&mut self, ui: &mut Ui<'_>, now: i64) {
        use crate::contacts_cpui::{Action, Icon};
        let motion_now = now.max(0) as u64;
        let motion = ui.theme().motion > 0.0 && (winutil::animations_enabled() || cfg!(test));
        self.contacts_motion_enabled = motion;
        if !motion {
            if let Some(effect) = self.contacts_deferred_window.take() {
                match effect {
                    crate::contacts_panel_state::Effect::Close => ui.close_window(),
                    crate::contacts_panel_state::Effect::Collapse => ui.hide_window(),
                    _ => {}
                }
            }
            self.contacts_slide.snap(1.0);
        }
        let pointer_inside = ui.pointer().is_some();
        if pointer_inside {
            // Returning within 1 second cancels the pending hide.
            self.contacts_pointer_seen = true;
            self.contacts_leave_since = None;
        } else if self.contacts_pointer_seen
            && self.contacts_panel_state.mode() == crate::contacts_panel_state::Mode::Open
        {
            self.contacts_pointer_seen = false;
            self.contacts_leave_since = Some(now);
        }
        if self.contacts_panel_state.mode() == crate::contacts_panel_state::Mode::Open {
            if let Some(since) = self.contacts_leave_since {
                let elapsed = now.saturating_sub(since);
                if elapsed >= 1000 {
                    // Rời chuột đúng 1 giây: ẩn panel, vẫn chạy nền (✓ giữ).
                    self.contacts_leave_since = None;
                    if !motion {
                        ui.hide_window();
                    }
                    self.bus.push(AppMsg::ContactsHideTemp);
                } else {
                    ui.request_repaint_after(Duration::from_millis((1000 - elapsed).max(16) as u64));
                }
            }
        } else {
            self.contacts_leave_since = None;
        }
        let pinned: HashSet<_> = self.popup_mgr.pinned_conversations().into_iter().collect();
        let Ok(directory) = self.contacts.try_lock() else {
            ui.request_repaint();
            return;
        };
        let flags = |c: &Contact| (
            self.filter_prefs.enabled(&c.account, &c.popup_key()),
            self.image_prefs.enabled(&c.account, &c.popup_key()),
        );
        let status = directory.load_status_line();
        self.contacts_view.sync_status = (!status.is_empty()).then_some(status);
        let node_warning = self
            .warning_banner_text()
            .map(|text| format!("Cảnh báo: {text}"));
        self.contacts_view.node_warning = node_warning;
        let total = directory.search("").len();
        let mut view = directory.view(&self.contacts_view.query, &pinned, &flags);
        // Recent order remains the directory's merged order, including pinned rows;
        // every pin therefore retains its row actions beyond the two-card preview.
        view.recent = directory.view(&self.contacts_view.query, &HashSet::new(), &flags).recent;
        for row in &mut view.recent {
            row.pinned = pinned.contains(&crate::contacts::pin_identity(&row.contact));
        }
        let failed = directory.page_failed();
        let loading = directory.is_loading();
        let empty = matches!(
            directory.empty_kind(),
            Some(crate::contacts::EmptyKind::TrulyEmpty)
        );
        let refreshing = directory.refreshing();
        let loaded = !loading
            && !failed
            && (directory.loaded_any()
                || matches!(
                    directory.load_state(),
                    crate::contacts::LoadState::Loaded | crate::contacts::LoadState::Empty
                ));
        let has_next_page = directory.next_cursor().is_some();
        self.contacts_view.loading = loading;
        self.contacts_view.failed = failed;
        self.contacts_view.empty = empty;
        self.contacts_view.refreshing = refreshing;
        self.contacts_view.loaded = loaded;
        let epoch = self.epoch;
        let contacts: HashMap<_, _> = view.pinned.iter().chain(&view.recent)
            .map(|r| (crate::contacts::pin_identity(&r.contact), r.contact.clone())).collect();
        drop(directory);
        let slide_progress = if motion {
            let p = self.contacts_slide.value(motion_now);
            if self.contacts_slide.is_animating() {
                ui.request_repaint_after(Duration::from_millis(16));
            }
            p
        } else {
            1.0
        };
        let slide_done = slide_progress <= 0.0 && !self.contacts_slide.is_animating();
        let deferred_window = if slide_done {
            self.contacts_deferred_window.take()
        } else {
            None
        };
        let (slide_x, _) = crate::contacts_slide::transform(slide_progress);
        // Transform + opacity only: paint-time offset and opacity on the root
        // wrapper, never a layout resize/reflow or window-size change.
        ui.container(
            cpui::Style::column()
                .w(360)
                .h(720)
                .opacity(if motion { slide_progress } else { 1.0 }),
        )
        .translate(slide_x, 0.0)
        .children(|ui| {
            self.contacts_view.ui(ui, &view, total, now);
        });
        for action in self.contacts_view.drain_actions().collect::<Vec<_>>() {
            match action {
                Action::Close => {
                    // × tắt hẳn: đóng cửa sổ ngay (hoặc sau slide-out khi có motion),
                    // host ghi persist đóng ở update kế.
                    self.bus.push(AppMsg::ContactsCloseExplicit);
                    if !motion {
                        ui.close_window();
                    }
                }
                Action::Collapse => {
                    // Nút "Thu gọn": panel thu về bubble (giữ ✓, không persist).
                    if !motion {
                        ui.hide_window();
                    }
                    self.bus.push(AppMsg::ContactsHideTemp);
                }
                Action::Select(key) => if let Some(c) = contacts.get(&key) {
                    self.bus.push(AppMsg::ContactSelected(epoch, c.clone()));
                },
                Action::SelectForFilter(key) => if let Some(c) = contacts.get(&key) {
                    self.bus.push(AppMsg::ContactFilterSelected(epoch, c.clone()));
                },
                Action::Toggle(key, icon) => if let Some(c) = contacts.get(&key) {
                    let kind = match icon {
                        Icon::Pin => crate::contacts_panel_state::ToggleKind::Pin,
                        Icon::Filter => crate::contacts_panel_state::ToggleKind::Filter,
                        Icon::AutoImage => crate::contacts_panel_state::ToggleKind::AutoImage,
                        _ => continue,
                    };
                    self.bus.push(AppMsg::ContactToggle(epoch, c.clone(), kind));
                },
                Action::Retry => self.bus.push(AppMsg::ContactsRetry),
                Action::ReloadFirstPage => self.bus.push(AppMsg::ContactsReloadFirstPage),
                Action::Search(_) | Action::UnreadFilter(_) => self.contacts_view.scroll = 0.,
            }
        }
        if ui.input().keys.contains(&cpui::Key::Escape) {
            // Esc chỉ ẩn tạm: giữ ✓ tray, không ghi trạng thái đóng persist.
            if !motion {
                ui.hide_window();
            }
            self.bus.push(AppMsg::ContactsHideTemp);
        }
        if let Some(effect) = deferred_window {
            match effect {
                crate::contacts_panel_state::Effect::Close => ui.close_window(),
                crate::contacts_panel_state::Effect::Collapse => ui.hide_window(),
                _ => {}
            }
        }
        // Paging callbacks keep the existing loader's generation/in-flight guards.
        let visible_count = view.recent.iter().filter(|r| !self.contacts_view.unread_only
            || r.contact.unread_count.unwrap_or(0) > 0).count();
        if has_next_page && !failed && !loading && self.contacts_view.query.is_empty()
            && self.contacts_view.scroll + 386. >= visible_count as f32 * 76. {
            self.bus.push(AppMsg::ContactsNextPage);
        }
        ui.request_repaint_after(Duration::from_millis(100));
    }

    fn main_ui(&mut self, ui: &mut Ui<'_>) {
        if self.detail_open && ui.input().keys.contains(&cpui::Key::Escape) {
            self.detail_open = false;
        }
        // Keep the main window fully inside its monitor's CPUI work area
        // (logical px, same unit as Options::position/window_position) and
        // remember it for saving on close. Also corrects the initial
        // physical->logical approximation once CPUI reports real geometry.
        if let Some((wx, wy)) = ui.window_position() {
            let (cw, ch) = ui.window_size();
            let mut p = winpos::Placement {
                x: wx.round() as i32,
                y: wy.round() as i32,
                w: cw.round() as i32,
                h: ch.round() as i32,
            };
            if let Some(m) = ui.window_monitor() {
                let area = m.work_area;
                let work = (
                    area.x.round() as i32,
                    area.y.round() as i32,
                    area.right().round() as i32,
                    area.bottom().round() as i32,
                );
                let fixed = winpos::clamp(work, p);
                if fixed != p {
                    if fixed.w != p.w || fixed.h != p.h {
                        ui.set_window_size(fixed.w as f32, fixed.h as f32);
                    }
                    ui.set_window_position(fixed.x as f32, fixed.y as f32);
                    p = fixed;
                }
            }
            self.main_last_rect = Some(p);
        }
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
        let mut save = false;
        let mut load = false;
        let mut next_monitor = false;
        let mut check_update = false;
        let mut install_update = false;
        let mut open_changelog = false;
        let mut qr_login = false;
        let mut close_login = false;
        let mut toggle_detail = false;
        let mut close_detail = false;
        let mut recheck = false;
        let login_view = self.login_panel.as_ref().map(|p| {
            (
                p.phase.clone(),
                p.qr_bitmap.clone(),
                p.expires_at_ms,
                p.attempt,
                p.error.clone(),
                p.busy,
            )
        });
        let has_session = self.session.is_some();
        let monitors = winutil::monitors();
        let monitor_label = winutil::selected_monitor(&monitors, &self.monitor)
            .map(|monitor| format!("Màn hình thông báo: {}", monitor.device))
            .unwrap_or_else(|| "Màn hình thông báo: mặc định hệ thống".to_string());
        let status = self.status.clone();
        let health_line = self.health_line();
        let banner_warning = self.warning_banner_text();
        // Avoid repeating the whole warning sentence in both the plain
        // status paragraph and the amber banner. The banner carries the
        // warning; the paragraph stays the short connected status.
        let status_display = if self.status_live_connected() {
            STATUS_CONNECTED.to_string()
        } else {
            status.clone()
        };
        let detail_open = self.detail_open;
        let checked_label = self
            .node_checked_at_ms
            .map(winutil::local_hhmmss)
            .filter(|t| !t.is_empty());
        let detail_view = node_ui::DetailView::from_outcome(
            self.node_outcome.as_ref(),
            checked_label,
            self.rechecking,
            self.recheck_error.clone(),
            has_session,
        );
        let update_status = self.update_status.clone();
        let settings_status = self.settings_status.clone();
        let mut toast_filter = self.popup_mgr.filter();
        let previous_filter = toast_filter.clone();
        let mut filter_saved_now = false;
        let env_label = self
            .env_path
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "Không xác định được đường dẫn .env.".to_string());
        ui.scroll().w_fill().h_fill().children(|ui| {
            ui.column().w_fill().p(16.0).gap(10.0).children(|ui| {
                ui.heading(crate::APP_TITLE);
                if let Some(error) = &self.filter_prefs_error { ui.text(error.as_str()); }
                if let Some(error) = &self.image_prefs_error {
                    ui.text(format!("Tự tải ảnh — {error}"));
                }
                // filterui-f: một cột dọc như baseline filterui-c (bố cục
                // chia cửa sổ 2 cột của filterui-d/e đã bị owner gỡ bỏ);
                // "2 cột" chỉ là ghép cặp ô input ngắn 2 ô trên một hàng,
                // ô dài (địa chỉ node, bearer token) chiếm trọn hàng. Đoạn
                // giải thích dài nằm ở tooltip/placeholder, thân cửa sổ
                // chỉ còn nhãn ngắn.
                self.contacts_filter_ui(ui);
                ui.card().w_fill().p(12.0).gap(6.0).children(|ui| {
                    // filterui-g: checkbox left, filtered-count pushed to
                    // the right edge on the same row (no dead right half).
                    ui.row().w_fill().gap(8.0).children(|ui| {
                        ui.checkbox(&mut toast_filter.enabled, "Lọc thông báo")
                            .tooltip("Chỉ hiện tin khớp tất cả các ô đã điền; ô trống không giới hạn chiều đó.");
                        ui.spacer();
                        ui.text(format!("{} tin bị lọc", self.popup_mgr.filtered_count())).muted();
                    });
                    if toast_filter.selected {
                        let chip_label = toast_filter.selected_chip_label();
                        ui.row().gap(8.0).children(|ui| {
                            ui.text(chip_label).w_fill();
                            if ui.button("Xoá").ghost().clicked() {
                                toast_filter =
                                    std::mem::take(&mut toast_filter).clear_selected();
                                // Xoá hẳn + ghi .env ngay trong thao tác, không chờ
                                // frame sau/đường thoát mới persist.
                                self.popup_mgr.set_filter(toast_filter.clone());
                                self.save_toast_preferences();
                                // Xoá xoá hẳn persist cho cả store per-conversation
                                // (toast-filters.json) để restart không quay lại.
                                if let Err(error) = self.filter_prefs.clear() {
                                    self.filter_prefs_error = Some(format!("Không lưu được toast-filters.json: {error}. Giữ nguyên tùy chọn."));
                                } else if self.env_path.is_some() {
                                    self.filter_prefs_error = None;
                                }
                                filter_saved_now = true;
                            }
                        });
                    }
                    ui.row().w_fill().gap(8.0).children(|ui| {
                        ui.column().w_fill().gap(4.0).children(|ui| {
                            ui.text("Từ khóa").muted();
                            ui.text_input(&mut toast_filter.keyword)
                                .max_length(512)
                                .placeholder("Chuỗi con, hoa/thường");
                        });
                        ui.column().w_fill().gap(4.0).children(|ui| {
                            ui.text("Tài khoản").muted();
                            ui.text_input(&mut toast_filter.account)
                                .max_length(512)
                                .placeholder("Để trống = mọi tài khoản");
                        });
                    });
                    ui.text("Hội thoại/nhóm").muted();
                    ui.text_input(&mut toast_filter.conversation)
                        .max_length(512)
                        .placeholder("ID hoặc tên — trống = mọi hội thoại");
                });
                ui.card().w_fill().p(12.0).gap(8.0).children(|ui| {
                    ui.heading("Kết nối");
                    ui.text("Địa chỉ node").muted();
                    ui.text_input(&mut self.node_url).max_length(4096);
                    self.node_metadata.configure(&self.node_url);
                    ui.text("Bearer token").muted();
                    ui.text_input(&mut self.token)
                        .password()
                        .max_length(4096)
                        .tooltip("Ẩn; chỉ lưu khi bấm Lưu .env. Token lưu dạng văn bản thuần.");
                    ui.row().w_fill().gap(8.0).children(|ui| {
                        ui.column().w_fill().gap(4.0).children(|ui| {
                            ui.text("Account ID").muted();
                            ui.text_input(&mut self.account)
                                .max_length(512)
                                .placeholder("Để trống: theo quyền token");
                        });
                        ui.column().w_fill().gap(4.0).children(|ui| {
                            ui.text("Conversation ID").muted();
                            ui.text_input(&mut self.thread)
                                .max_length(512)
                                .placeholder("Để trống: theo quyền token");
                        });
                    });
                    // filterui-g: checkbox left, .env buttons spread over
                    // the remaining width on the same row.
                    ui.row().w_fill().gap(8.0).children(|ui| {
                        ui.checkbox(&mut self.trust_http, "Cho phép HTTP riêng")
                            .tooltip("LAN / Tailnet, chỉ trên mạng tin cậy");
                        ui.spacer();
                        if ui.button("Lưu .env").w_fill().clicked() {
                            save = true;
                        }
                        if ui.button("Nạp .env").w_fill().clicked() {
                            load = true;
                        }
                    });
                    let env_tip = env_label.clone();
                    ui.text(env_label).muted().truncate().tooltip(env_tip);
                    if !settings_status.is_empty() {
                        ui.text(settings_status).muted();
                    }
                    // filterui-g: connect buttons + status + QR share rows
                    // across the full width instead of stacking short
                    // left-aligned rows with a dead right half.
                    ui.row().w_fill().gap(8.0).children(|ui| {
                        if ui
                            .button("Kết nối")
                            .w_fill()
                            .primary()
                            .tooltip("Khởi động sẽ tự kết nối ẩn nếu .env có địa chỉ node và token.")
                            .clicked()
                        {
                            connect = true;
                        }
                        if ui.button("Ngắt kết nối").w_fill().clicked() {
                            disconnect = true;
                        }
                        if ui
                            .button("Quét QR")
                            .w_fill()
                            .tooltip("Quét QR đăng nhập lại")
                            .disabled(!has_session)
                            .clicked()
                        {
                            qr_login = true;
                        }
                        if login_view.is_some()
                            && ui.button("Đóng panel QR").clicked()
                        {
                            close_login = true;
                        }
                    });
                    let status_tip = status.clone();
                    // unfit/degraded messages name the failing checks and can
                    // be long: wrap instead of truncate so the detail (e.g.
                    // satellite lag) is actually readable in the window.
                    ui.text(status_display).w_fill().tooltip(status_tip);
                    if let Some(warning) = banner_warning.as_deref() {
                        // One-line banner: `banner_caption` already carries
                        // the short lead; the engine warning prefix (fallback
                        // before a snapshot lands) gets the same short lead.
                        let banner_text = if warning.starts_with("Đã kết nối") {
                            warning.to_string()
                        } else {
                            format!("Đã kết nối — vẫn nhận tin. Cảnh báo: {warning}")
                        };
                        if node_ui::warning_banner(ui, &banner_text, detail_open) {
                            toggle_detail = true;
                        }
                    }
                    // Read-only safe identity; only host is shortened. Native
                    // focus/Esc tooltip behavior and baseline size are NOT_VERIFIED.
                    let metadata_state = if self.status_live_connected() {
                        zrust_notify_cpui::node_metadata::NodeState::Connected
                    } else if matches!(
                        self.conn_tracker.stream_link(),
                        zrust_notify_cpui::conn_status::StreamLink::Reconnecting
                            | zrust_notify_cpui::conn_status::StreamLink::StreamSilent
                    ) {
                        zrust_notify_cpui::node_metadata::NodeState::Reconnecting
                    } else {
                        zrust_notify_cpui::node_metadata::NodeState::NotConnected
                    };
                    let metadata = self.node_metadata.line(&self.node_url, metadata_state);
                    let theme = ui.theme();
                    let font = cpui::Font::ui(theme.font_size * theme.text_scale);
                    let width = (ui.available_width() - ui.font_system().measure(font, "●").ceil() - 4.0).max(0.0);
                    let display = self.node_metadata.measured_line(
                        &self.node_url, metadata_state, width,
                        |text| ui.font_system().measure(font, text).ceil(),
                    );
                    let color = if metadata.contains("host cũ, chưa báo version") {
                        NODE_METADATA_WARNING
                    } else {
                        NODE_METADATA_TEXT
                    };
                    let dot_color = match metadata_state {
                        zrust_notify_cpui::node_metadata::NodeState::Connected
                            if color == NODE_METADATA_WARNING => NODE_METADATA_WARNING,
                        zrust_notify_cpui::node_metadata::NodeState::Connected => NODE_METADATA_GREEN,
                        zrust_notify_cpui::node_metadata::NodeState::NotConnected => NODE_METADATA_GRAY,
                        zrust_notify_cpui::node_metadata::NodeState::Reconnecting => NODE_METADATA_WARNING,
                    };
                    let display_tail = display.strip_prefix("● ").unwrap_or(&display);
                    ui.row().w_fill().gap(4.0).children(|ui| {
                        ui.text("●").text_color(dot_color);
                        ui.text(display_tail).w_fill().truncate().text_color(color)
                            .tooltip(metadata.clone()).aria_description(metadata);
                    });
                    if detail_open {
                        let action = node_ui::detail_panel(ui, &detail_view);
                        if action.close_detail {
                            close_detail = true;
                        }
                        if action.recheck {
                            recheck = true;
                        }
                    }
                    if !health_line.is_empty() {
                        let health_tip = health_line.clone();
                        ui.text(health_line).truncate().tooltip(health_tip);
                    }
                    if let Some((phase, qr_bitmap, expires_at_ms, attempt, error, busy)) =
                        &login_view
                    {
                        login_panel_ui(
                            ui,
                            phase,
                            qr_bitmap,
                            *expires_at_ms,
                            *attempt,
                            error,
                            *busy,
                        );
                    }
                });
                ui.card().w_fill().p(12.0).gap(8.0).children(|ui| {
                    ui.heading("Cập nhật");
                    // filterui-g: buttons spread across the full width on
                    // the row under the status (no dead right half).
                    let update_tip = update_status.clone();
                    ui.text(update_status).truncate().tooltip(update_tip);
                    // Worker ownership is authoritative; no status-string matching.
                    let updating = update_running().load(std::sync::atomic::Ordering::SeqCst);
                    if updating {
                        ui.progress(None).w_fill();
                        ui.request_repaint_after(Duration::from_millis(100));
                    }
                    ui.row().w_fill().gap(8.0).children(|ui| {
                        if ui.button("Kiểm tra cập nhật").w_fill().disabled(updating).clicked() {
                            check_update = true;
                        }
                        if ui
                            .button("Cập nhật")
                            .w_fill()
                            .disabled(updating || self.pending_update.is_none())
                            .clicked()
                        {
                            install_update = true;
                        }
                        if ui.button("Nhật ký thay đổi").w_fill().disabled(updating).clicked() {
                            open_changelog = true;
                        }
                    });
                });
                ui.card().w_fill().p(12.0).gap(8.0).children(|ui| {
                    ui.heading("Hiển thị");
                    let monitor_tip = monitor_label.clone();
                    ui.text(monitor_label).muted().truncate().tooltip(monitor_tip);
                    // filterui-g: all three actions spread across the
                    // full width on one row (was a lone button row plus
                    // a short row, right half dead).
                    ui.row().w_fill().gap(8.0).children(|ui| {
                        if ui
                            .button("Chuyển màn hình thông báo")
                            .w_fill()
                            .disabled(monitors.len() < 2)
                            .clicked()
                        {
                            next_monitor = true;
                        }
                        if ui.button("Thử thông báo").w_fill().clicked() {
                            demo = true;
                        }
                        if ui
                            .button("Ẩn vào khay")
                            .w_fill()
                            .tooltip("Đóng cửa sổ để chạy nền. Menu khay → Thoát để dừng.")
                            .clicked()
                        {
                            hide = true;
                        }
                    });
                });
            });
        });
        if toggle_detail {
            self.detail_open = !self.detail_open;
        }
        if close_detail {
            self.detail_open = false;
        }
        if recheck {
            self.start_recheck();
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
        if check_update {
            start_update_check(self.bus.clone());
        }
        if install_update {
            self.bus.push(AppMsg::InstallUpdate);
        }
        if open_changelog {
            // main_ui has no AppControl; open via ui directly.
            self.changelog_scroll_pending = true;
            ui.open_window(changelog_window(), changelog_options());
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
        if toast_filter != previous_filter {
            self.popup_mgr.set_filter(toast_filter);
            if !filter_saved_now {
                self.save_toast_preferences();
            }
        }
        if qr_login {
            self.start_qr_login();
        }
        if close_login {
            self.login_panel = None;
        }
        if demo {
            self.show_demo();
        }
        if hide {
            ui.close_window();
        }
    }

    fn changelog_ui(&mut self, ui: &mut Ui<'_>) {
        if ui.input().keys.contains(&cpui::Key::Escape) {
            ui.close_window();
            return;
        }
        let current = env!("CARGO_PKG_VERSION");
        let sections = changelog::embedded_sections();
        let mut close = false;
        let mut current_resp: Option<cpui::Response> = None;
        ui.column().w_fill().h_fill().p(16.0).gap(10.0).children(|ui| {
            ui.row().w_fill().gap(8.0).children(|ui| {
                ui.heading(format!("Nhật ký thay đổi — phiên bản {current}")).w_fill();
                if ui.button("×").tooltip("Đóng (Esc)").clicked() { close = true; }
            });
            let (_, scroll_area) = ui.scroll().w_fill().h_fill().children_with_response(|ui| {
                for sec in &sections {
                    let is_current = sec.version == current;
                    let title = if sec.date.is_empty() {
                        format!("[{}]", sec.version)
                    } else {
                        format!("[{}] — {}", sec.version, sec.date)
                    };
                    if is_current {
                        let (_, card_resp) = ui.card().w_fill().p(10.0).gap(6.0).children_with_response(|ui| {
                            ui.text("Phiên bản hiện tại").font_medium();
                            let resp = ui.heading(title.clone()).response();
                            let _ = &resp;
                            for line in &sec.lines {
                                if line.is_empty() { ui.text(" "); } else { ui.text(line.clone()).w_fill(); }
                            }
                        });
                        if self.changelog_scroll_pending { ui.scroll_into_view(&card_resp); }
                        if current_resp.is_none() { current_resp = Some(card_resp); }
                    } else {
                        ui.heading(title.clone());
                        for line in &sec.lines {
                            if line.is_empty() { ui.text(" "); } else { ui.text(line.clone()).w_fill(); }
                        }
                    }
                }
            });
            if self.changelog_scroll_pending {
                ui.request_repaint_after(std::time::Duration::from_millis(16));
            }
            if self.changelog_scroll_pending && self.changelog_scroll_frames < 8 {
                if let Some(resp) = &current_resp {
                    ui.scroll_into_view(resp);
                    // Fallback via real API: offset = heading's laid-out y (previous layout).
                    let y = resp.rect().y;
                    if y > 0.0 { ui.set_scroll_offset(&scroll_area, y); }
                }
                self.changelog_scroll_frames += 1;
                if self.changelog_scroll_frames >= 8 {
                    self.changelog_scroll_pending = false;
                    self.changelog_scroll_frames = 0;
                }
            }
        });
        if close { ui.close_window(); }
    }

    fn popup_ui(&mut self, ui: &mut Ui<'_>) {
        let motion = ui.theme().motion > 0.0 && winutil::animations_enabled();
        self.popup_ui_at(ui, Instant::now(), motion);
    }

    fn popup_ui_at(&mut self, ui: &mut Ui<'_>, now: Instant, motion: bool) {
        self.render_popup_at(ui, now, motion);
        TOAST_IMAGES.with(|images| images.borrow_mut().finish_frame());
    }

    fn render_popup_at(&mut self, ui: &mut Ui<'_>, now: Instant, motion: bool) {
        let cards = self.popup_mgr.snapshot();
        {
            // Dismissed/closed cards (or a changed owner) lose their downloads:
            // cancel in-flight workers and remove their states.
            let mut keep = HashSet::new();
            for card in &cards {
                for message in card.messages.iter() {
                    if let Some(attachment) = &message.attachment {
                        keep.insert(file_key(message, attachment));
                    }
                }
            }
            for (acc, conv) in self.chat_views.keys() {
                let snap = self.chat_history.snapshot(acc, conv);
                for m in snap.messages {
                    if let Some(media) = &m.media {
                        let href = if media.href.trim().is_empty() { media.thumb.trim() } else { media.href.trim() };
                        if !href.is_empty() {
                            keep.insert(format!("chat|{acc}|{conv}|{}|{href}", m.msg_id));
                        }
                    }
                }
            }
            self.file_downloads.cancel_except(&keep);
        }
        let overflow = self.popup_mgr.overflow();
        let filtered = self.popup_mgr.filtered_count();
        let now_ms = wall_now_ms();
        let alert = self.popup_mgr.alert(now_ms);
        self.toasts.sync(&cards, now, motion);
        let toasts = self.toasts.items.clone();
        let ids: HashSet<u64> = toasts.iter().map(|t| t.card.id).collect();
        self.editors.retain(|id, _| ids.contains(id));
        self.composer_open.retain(|id| ids.contains(id));
        self.composer_overlay_rects.retain(|id, _| ids.contains(id));
        self.reaction_pickers.retain(|id, _| ids.contains(id));
        self.message_rows.retain(|(id, _), _| ids.contains(id));
        self.history_viewports.retain(|id, _| ids.contains(id));
        self.image_toggle_rects.retain(|id, _| ids.contains(id));
        self.file_toggle_rects.retain(|(id, _), _| ids.contains(id));
        self.earlier_image_rects.retain(|id, _| ids.contains(id));
        self.action_overlay_rects.retain(|(id, _), _| ids.contains(id));
        self.picker_overlay_rects.retain(|(id, _), _| ids.contains(id));
        self.react_button_rects.retain(|(id, _), _| ids.contains(id));
        self.picker_panel_rects.retain(|(id, _), _| ids.contains(id));
        self.picker_card_rects.retain(|id, _| ids.contains(id));
        if toasts.is_empty() && alert.is_none() && filtered == 0 {
            TOAST_IMAGES.with(|images| images.borrow_mut().finish_frame());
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
        let mut alert_snooze = false;
        let mut alert_dismiss = false;
        let mut bulk_hovered = false;
        let highlighted = self.toasts.highlighted();
        let presentation_now = self.toasts.time(now);
        // Freeze the hover-open row for the duration of a pointer press:
        // CPUI completes a click only when the press and the release land
        // on the same widget, and a row that opens between the
        // two frames swaps the widget under the pointer, silently eating
        // body clicks. The snapshot is the pre-press frame's hover row.
        // The latch is state, not the raw flags: a frame renders in
        // several passes and the edge flags are cleared after the first,
        // and a bare press/release pair (the offscreen driver, some
        // platform paths) never raises `down` at all.
        let input = ui.input();
        let mut layers_changed = false;
        let mut composer_dismissed = false;
        if input.keys.contains(&cpui::Key::Escape) {
            if !self.composer_open.is_empty() {
                self.composer_open.clear();
            } else {
                for toast in &mut self.toasts.items {
                    toast.read_messages.clear();
                    toast.expanded = false;
                }
            }
            self.body_press = None;
            self.pending_body_expand = None;
            layers_changed = true;
        }
        if input.pressed {
            for toast in &mut self.toasts.items { toast.block_read_gesture = false; }
            let inside_composer = ui.pointer().is_some_and(|pointer| {
                self.composer_overlay_rects
                    .values()
                    .copied()
                    .any(|rect| rect_contains(rect, pointer))
            });
            if !inside_composer {
                if !self.composer_open.is_empty() {
                    self.composer_open.clear();
                    // Consume this entire gesture: it must not also toggle reading.
                    composer_dismissed = true;
                    for toast in &mut self.toasts.items { toast.block_read_gesture = true; }
                    layers_changed = true;
                } else if ui.pointer().is_some_and(|pointer| {
                    !self.picker_card_rects.values().copied()
                        .any(|rect| rect_contains(rect, pointer))
                        && !self.action_overlay_rects.values().chain(self.picker_overlay_rects.values())
                            .any(|rects| hit_rects_contains(rects, pointer))
                }) {
                    for toast in &mut self.toasts.items {
                        toast.read_messages.clear();
                        toast.expanded = false;
                    }
                    layers_changed = true;
                }
            }
        }
        // Retain composer hit geometry through the body-click recogniser.
        if input.pressed {
            self.press_frozen_row = self.hover_row;
            self.press_held = true;
        }
        if input.released || input.cancel {
            self.press_held = false;
        }
        self.press_active = self.press_held || input.down;
        self.frame_hover_row = if self.press_active {
            self.press_frozen_row
        } else {
            None
        };
        // App-level body click. CPUI's click delivery races with the
        // stack's height/scroll animations: while the layout is still
        // easing, the press and the release can land on different
        // widgets and the click is silently dropped (observed after a
        // collapse, where the second body click never expanded again).
        // A click on a message body is therefore also recognised from
        // the retained row geometry: a press and a release within a few
        // pixels on the same row, outside the row's action zone when
        // open, toggle reading for that message. This is the only body-click
        // trigger: parent/child CPUI responses must never toggle it twice.
        if input.pressed {
            // Retained row rects lag the layout by a frame and the stack
            // can still be easing after a resize, so an exact match is
            // preferred but a vertically tolerant one is accepted.
            let row_at = |p: (f32, f32), tol: f32| {
                self.message_rows
                    .iter()
                    .find_map(|(&(cid, idx), &(x, y, w, h))| {
                        (p.0 >= x && p.0 < x + w && p.1 >= y - tol && p.1 < y + h + tol
                            && self.history_viewports.get(&cid).is_some_and(|rect| rect_contains(*rect, p))
                            && self.picker_card_rects.get(&cid).is_some_and(|rect| rect_contains(*rect, p)))
                            .then_some((cid, idx))
                    })
            };
            self.body_press = ui.pointer().filter(|_| !composer_dismissed).and_then(|p| {
                let on_overlay = self.action_overlay_rects.values()
                    .chain(self.picker_overlay_rects.values())
                    .any(|rects| hit_rects_contains(rects, p))
                    || self.composer_overlay_rects.values().copied().any(|rect| rect_contains(rect, p));
                let on_toggle = self.image_toggle_rects.values().chain(self.earlier_image_rects.values().flatten()).any(|rect| rect_contains(*rect, p)) || self.file_toggle_rects.values().any(|rect| rect_contains(*rect, p));
                (!on_overlay && !on_toggle).then(|| row_at(p, 0.0)
                    .or_else(|| row_at(p, 12.0))
                    .map(|key| (key, p))).flatten()
            });
        }
        if input.released || input.cancel {
            if let Some(((cid, idx), press_pos)) = self.body_press.take() {
                if !input.cancel {
                    if let Some(p) = ui.pointer() {
                        let moved = (p.0 - press_pos.0).abs().max((p.1 - press_pos.1).abs());
                        let on_overlay = self.action_overlay_rects.values()
                            .chain(self.picker_overlay_rects.values())
                            .flat_map(|rects| rects.iter().copied())
                            .any(|rect| rect_contains(rect, p))
                            || self.composer_overlay_rects.values().copied()
                                .any(|rect| rect_contains(rect, p));
                        let on_row = self.message_rows.get(&(cid, idx))
                            .is_some_and(|&(x, y, w, h)| {
                                p.0 >= x && p.0 < x + w
                                    && p.1 >= y - 12.0 && p.1 < y + h + 12.0
                                    && !on_overlay
                                    && !self.image_toggle_rects.values().chain(self.earlier_image_rects.values().flatten()).any(|rect| rect_contains(*rect, p))
                                    && !self.file_toggle_rects.values().any(|rect| rect_contains(*rect, p))
                                    && self.history_viewports.get(&cid).is_some_and(|rect| rect_contains(*rect, p))
                                    && self.picker_card_rects.get(&cid).is_some_and(|rect| rect_contains(*rect, p))
                            });
                        if moved <= 6.0 && on_row {
                            let message = cards.iter().find(|card| card.id == cid)
                                .and_then(|card| card.messages.get(idx));
                            if let Some((message, media)) = message.and_then(|m| m.media.as_ref().map(|media| (m, media))) {
                                let (conversation, owner) = image_identity(message);
                                let loaded = TOAST_IMAGES.with(|images| {
                                    let images = images.borrow();
                                    let url = media.thumbnail_url();
                                    images.bitmaps.contains_key(url)
                                        && images.cache.is_authorized(url, MediaVariant::Thumbnail, &owner)
                                });
                                let auto = self.image_prefs.enabled(&message.account, &conversation);
                                if loaded || auto {
                                    open_image(ui, media.clone(), owner);
                                } else if self.toasts.items.iter().find(|t| t.card.id == cid).is_some_and(|t| {
                                    let read = t.read_messages.iter().any(|m| toast::same_read_message(m, message));
                                    reveal_manual_image(t.dimmed(presentation_now), highlighted, read)
                                }) {
                                    // Only the arrow may start the manual request.
                                    self.pending_body_expand = Some((cid, idx));
                                }
                            } else {
                                self.pending_body_expand = Some((cid, idx));
                            }
                        }
                    }
                }
            }
        }
        if layers_changed { ui.request_repaint(); }
        // Keep the last laid-out overlay hits through row hover recognition.
        // Floating layers can be clamped away from the row's nominal action
        // edge; dropping their hits here makes entering a button close its row.
        // Each row removes its hits below once its overlay stops being active.
        let mut stack_height = 0.0;
        let mut alert_height = 0.0;
        let mut footer_height = 0.0;
        let footer_slot_height = ui.theme().control_height;
        let stack_lift = footer_slot_height * 1.5 + 42.0;
        ui.column()
            .w_fill()
            .h_fill()
            .p(6.0)
            .gap(6.0)
            .opacity(if ready { 1.0 } else { 0.0 })
            .children(|ui| {
                // The alert is pinned ABOVE the scroll viewport, no
                // longer inside it: with a tall card stack the old
                // in-scroll placement let stick_to_end scroll the
                // alert out of view exactly when the stack was full.
                if let Some(alert) = &alert {
                    let (_, alert_block) = ui.column().w_fill().children_with_response(|ui| {
                        self.alert_ui(ui, alert, now_ms, &mut alert_snooze, &mut alert_dismiss);
                    });
                    alert_height = alert_block.rect().h;
                }
                ui.column()
                    .w_fill()
                    .h_fill()
                    .gap(6.0 + stack_lift)
                    .children(|ui| {
                // The viewport is bounded by the actual window; its CONTENT is
                // intrinsic/unbounded vertically, so CPUI measures wrapped text,
                // newlines, editor and error controls instead of guessing lines.
                let (_, stack_scroll) = ui.scroll().w_fill().h_fill().children_with_response(|ui| {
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
                            let previous_history = self.history_viewports.get(&toast.card.id).copied();
                            let next_history = self.card_ui(
                                ui,
                                &toast.card,
                                progress,
                                toast.exit.is_some(),
                                now,
                                motion,
                                previous_history,
                            );
                            if let Some(rect) = next_history {
                                self.history_viewports.insert(toast.card.id, rect);
                            }
                        }
                    });
                    stack_height = content.rect().h;
                });
                // Expanding installs a fresh, mode-keyed history scroller.
                // Retire the compact stack's wheel offset at that handoff;
                // otherwise it can leave the new history's first row above
                // the window even when its own scroll offset is zero.
                if toasts.len() == 1 && toasts[0].expanded && toasts[0].focus_editor {
                    ui.set_scroll_offset(&stack_scroll, 0.0);
                }
                // Reserve the footer slot even with no actions so a single
                // toast stays at the same desktop anchor as the bottom of a stack.
                let (_, footer) = ui
                    .row()
                    .w_fill()
                    .h(footer_slot_height)
                    .gap(6.0)
                    .children_with_response(|ui| {
                        if filtered > 0 && ui.button(format!("Lọc: {filtered} — tắt")).ghost().clicked() {
                            let mut filter = self.popup_mgr.filter();
                            filter.enabled = false;
                            self.popup_mgr.set_filter(filter);
                            self.save_toast_preferences();
                            ui.request_repaint();
                        }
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
            });
        self.hover_row = self.frame_hover_row;
        if let Some((cid, index)) = self.pending_body_expand.take() {
            // The card may have been dismissed by its own ✕ in the same
            // release frame; only expand a card that is still live.
            let alive = self.popup_mgr.snapshot().iter().any(|c| c.id == cid);
            if alive {
                if let Some(toast) = self
                    .toasts
                    .items
                    .iter_mut()
                    .find(|t| t.card.id == cid && t.exit.is_none())
                {
                    if let Some(message) = toast.card.messages.get(index).cloned() {
                        if toast.read_messages.iter().any(|read| toast::same_read_message(read, &message)) {
                            toast.read_messages.retain(|read| !toast::same_read_message(read, &message));
                        } else {
                            toast.read_messages.push(message);
                        }
                        toast.expanded = !toast.read_messages.is_empty();
                        ui.request_repaint();
                    }
                }
            }
        }
        if self
            .toasts
            .bulk_hover(bulk_hovered && !cards.is_empty() && !dismiss_all, now)
        {
            ui.request_repaint();
        }
        if let Some(at) = self.toasts.restore_at() {
            ui.request_repaint_after(at.saturating_duration_since(now));
        }
        // The alert's own clocks: a snooze lapsing or a recovery
        // notice expiring must repaint on time.
        if let Some(wake) = self.popup_mgr.alert_wake_ms(now_ms) {
            ui.request_repaint_after(Duration::from_millis(
                (wake - now_ms).clamp(50, 60_000) as u64,
            ));
        }
        // The retrying alerts' heartbeat needs a steady frame
        // cadence while one is visible.
        if matches!(&alert, Some(a) if matches!(a.kind, AlertKind::Down | AlertKind::LinkDown)) {
            ui.request_repaint_after(Duration::from_millis(50));
        }
        if alert_snooze {
            self.popup_mgr.snooze_alert(wall_now_ms());
            ui.request_repaint();
        }
        if alert_dismiss {
            self.popup_mgr.clear_alert(wall_now_ms());
            ui.request_repaint();
        }
        if dismiss_all {
            // Dismiss the rest of the stack, but leave every reply in flight untouched.
            self.popup_mgr.dismiss_all_except_sending(|dismissed| {
                TOAST_IMAGES.with(|images| images.borrow().cache.cancel_thumbnails(dismissed));
            });
            ui.request_repaint();
        }
        if open_main {
            ui.open_window(Window::MAIN, self.main_window_options());
        }
        if stack_height > 0.0 || alert_height > 0.0 {
            let footer_extra = footer_height + 18.0 + stack_lift;
            // The pinned alert adds its measured height plus the
            // outer column's gap to the window's content total.
            let alert_extra = if alert_height > 0.0 {
                alert_height + 6.0
            } else {
                0.0
            };
            self.layout_popup_window(ui, alert_extra + stack_height + footer_extra);
        } else {
            // Response rectangles come from the preceding laid-out frame.
            ui.request_repaint();
        }
    }

    /// The standalone alert pinned above the card stack: a node
    /// connection-health error, or its recovery notice. At rest
    /// it is dead simple (owner, 2026-12-10, rejecting the
    /// detailed first version as ugly and over-written): ONE
    /// short sentence and a close button. HOVERING it expands
    /// the full detail in place (owner's refinement the same
    /// night) — account, start time, elapsed, attempt, last
    /// error — growing downward so the close button never moves
    /// under the pointer. Close snoozes an error alert for
    /// 15 minutes and dismisses the recovery notice.
    fn alert_ui(
        &mut self,
        ui: &mut Ui<'_>,
        alert: &Alert,
        now_ms: i64,
        snooze: &mut bool,
        dismiss: &mut bool,
    ) {
        let theme = ui.theme();
        let (glyph, sentence, color) = match alert.kind {
            AlertKind::NeedsLogin => ("⚠", "Phiên Zalo đã hết hạn", theme.danger),
            AlertKind::Down => ("⚠", "Mất kết nối Zalo", theme.warning),
            AlertKind::Recovered => ("✓", "Đã kết nối lại Zalo", theme.success),
            AlertKind::LinkDown => ("⚠", "Không kết nối được tới node", theme.warning),
            AlertKind::AuthDenied => ("⚠", "Node từ chối đăng nhập", theme.danger),
        };
        // The retrying alerts breathe with a heartbeat (owner's
        // suggestion 2026-12-10): the glyph and border pulse in
        // a fast-fast-slow rhythm. Terminal/recovery states stay
        // still — the heartbeat means "still trying".
        let pulse = if matches!(alert.kind, AlertKind::Down | AlertKind::LinkDown) {
            heartbeat_alpha(now_ms)
        } else {
            1.0
        };
        let glyph_color = color.alpha(pulse);
        let border_color = color.mix(theme.surface, (1.0 - pulse) * 0.35);
        let expanded = self.alert_hovered;
        let mut response_hovered = false;
        ui.key("health-alert", |ui| {
            let (_, response) = ui
                .card()
                .w_fill()
                .p(0.0)
                .gap(0.0)
                .bg(theme.surface)
                .border(1, border_color)
                .shadow(12, 2, theme.shadow)
                .children_with_response(|ui| {
                    ui.column().w_fill().p(10.0).gap(6.0).children(|ui| {
                        ui.row().w_fill().gap(6.0).children(|ui| {
                            ui.text(glyph).text_color(glyph_color).font_bold();
                            ui.text(sentence).font_bold().truncate();
                            ui.spacer();
                            if ui.button("✕").ghost().clicked() {
                                if alert.kind == AlertKind::Recovered {
                                    *dismiss = true;
                                } else {
                                    *snooze = true;
                                }
                            }
                        });
                        if expanded {
                            self.alert_detail_ui(ui, alert, now_ms);
                        }
                    });
                });
            // The app's settled hover law: the widget's own
            // hover OR the pointer inside its rect with a
            // ±30px vertical margin.
            let r = response.rect();
            response_hovered = response.hovered()
                || ui.pointer().is_some_and(|(px, py)| {
                    px >= r.x && px < r.x + r.w && py >= r.y - 30.0 && py < r.y + r.h + 30.0
                });
        });
        // Time hysteresis over the raw signal: expand only
        // after 120ms of continuous hover, collapse only after
        // 400ms of continuous absence. The expansion resizes
        // the window, which makes the raw signal flutter — the
        // timers absorb the flutter instead of strobing the
        // alert open/closed (owner's report 2026-12-10).
        if response_hovered {
            self.alert_hover_out = None;
            if !self.alert_hovered {
                match self.alert_hover_in {
                    None => {
                        self.alert_hover_in = Some(now_ms);
                        ui.request_repaint_after(Duration::from_millis(130));
                    }
                    Some(t) if now_ms - t >= 120 => {
                        self.alert_hovered = true;
                        self.alert_hover_in = None;
                        ui.request_repaint();
                    }
                    _ => {}
                }
            }
        } else {
            self.alert_hover_in = None;
            if self.alert_hovered {
                match self.alert_hover_out {
                    None => {
                        self.alert_hover_out = Some(now_ms);
                        ui.request_repaint_after(Duration::from_millis(410));
                    }
                    Some(t) if now_ms - t >= 400 => {
                        self.alert_hovered = false;
                        self.alert_hover_out = None;
                        ui.request_repaint();
                    }
                    _ => {}
                }
            }
        }
    }

    /// The alert's hover detail: everything the one-sentence
    /// resting form leaves out. Muted lines under the sentence;
    /// the last error is shown wrapped (capped only against
    /// pathological lengths).
    fn alert_detail_ui(&self, ui: &mut Ui<'_>, alert: &Alert, now_ms: i64) {
        match alert.kind {
            AlertKind::Down => {
                ui.text(format!(
                    "Tài khoản {} · không kết nối từ {} · kéo dài {}",
                    alert.account,
                    winutil::local_hhmm(alert.since),
                    duration_text(now_ms - alert.since)
                ))
                .muted();
                if alert.attempt > 0 {
                    ui.text(format!("Node đang tự kết nối lại (lần {}).", alert.attempt))
                        .muted();
                }
                if !alert.last_error.is_empty() {
                    ui.text(format!(
                        "Lỗi cuối: {}",
                        display_text(&alert.last_error, 500)
                    ))
                    .muted();
                }
            }
            AlertKind::NeedsLogin => {
                ui.text(format!(
                    "Tài khoản {} · hết hạn từ {}",
                    alert.account,
                    winutil::local_hhmm(alert.since)
                ))
                .muted();
                ui.text("Cần đăng nhập lại trên node.").muted();
                if !alert.last_error.is_empty() {
                    ui.text(format!(
                        "Lỗi cuối: {}",
                        display_text(&alert.last_error, 500)
                    ))
                    .muted();
                }
            }
            AlertKind::LinkDown => {
                ui.text(format!(
                    "Node: {} · không kết nối từ {}",
                    self.node_url,
                    winutil::local_hhmm(alert.since)
                ))
                .muted();
                ui.text("App đang tự kết nối lại.").muted();
            }
            AlertKind::AuthDenied => {
                ui.text(format!("Node: {}", self.node_url)).muted();
                ui.text("Kiểm tra lại token trong cửa sổ chính.").muted();
            }
            AlertKind::Recovered => {
                if let Some(d) = alert.downtime_ms {
                    ui.text(format!(
                        "Tổng thời gian không kết nối: {}.",
                        duration_text(d)
                    ))
                    .muted();
                }
            }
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
        history_viewport_rect: Option<(f32, f32, f32, f32)>,
    ) -> Option<(f32, f32, f32, f32)> {
        // Query on card presentation, not just latest-row hover: an older unknown
        // message must not remain fail-open when a second arrival replaces it.
        if !card.demo {
            // The interaction-state recovery covers both group and 1-1 chats
            // (`{"group": id}` / `{"to": id}`); only an already known advisory
            // stops the query. The 5 s cache below still bounds the rate.
            if let Some(message) = card.messages.iter().find(|m|
                toast_lock::interaction_probe_due(m)) {
                let key = format!("{}:{}:{}", message.account.len(), message.account, message.conversation_id);
                let due = self.interaction_queries.get(&key)
                    .map_or(true, |(at, pending)| !pending && now.duration_since(*at) >= Duration::from_secs(5));
                if due {
                    if let Some(session) = self.session.clone() {
                        self.interaction_queries.insert(key.clone(), (now, true));
                        let bus = self.bus.clone();
                        let epoch = self.epoch;
                        let message = message.clone();
                        std::thread::spawn(move || {
                            let result = session.interaction_state(&message);
                            bus.push(AppMsg::InteractionState(epoch, key, result));
                        });
                    }
                }
            }
        }
        let mgr = self.popup_mgr.clone();
        let images_ready = self.popup_ready;
        let (conversation, image_owner) = image_identity(&card.message);
        let auto_images = self.image_prefs.enabled(&card.message.account, &conversation);
        let filtered = self.filter_prefs.enabled(&card.message.account, &conversation);
        let mut filter_clicked = false;
        let mut expand_clicked = false;
        // card_ui owns its measurement contract, including direct renderers
        // which do not pass the previous frame's returned history viewport.
        let history_viewport_rect = history_viewport_rect
            .or_else(|| self.history_viewports.get(&card.id).copied());
        let highlighted = self.toasts.highlighted();
        let presentation_now = self.toasts.time(now);
        let motion = motion && ui.theme().motion > 0.0;
        // Both modes cap history, leaving the header/composer and next toast
        // outside its scroll. Use the desktop, never the resized popup height.
        let history_max_height = winutil::work_area(&self.monitor)
            .map_or(240.0, |(_, top, _, bottom)| {
                // Five stable 22px text rows, four 4px gaps and two 9px edges.
                // The old desktop fraction could be smaller than that baseline.
                240.0f32.min((bottom - top) as f32 / ui.scale_factor() * 0.3)
                    .max(COMPACT_HISTORY_HEIGHT)
            });
        let editor = self
            .editors
            .entry(card.id)
            .or_insert_with(|| card.draft.clone());
        let busy = card.status == CardStatus::Sending || card.react_status == CardStatus::Sending;
        let can_reply = if card.quoted {
            card.quote_message().can_reply()
        } else {
            card.message.can_reply()
        };
        let mut quote_change = None;
        let mut quote_target = None;
        let mut open_composer = false;
        let mut focus_composer = false;
        if !can_reply {
            self.composer_open.remove(&card.id);
        }
        let composer_visible = self.composer_open.contains(&card.id);
        let mut picker_target = self.reaction_pickers.get(&card.id).cloned();
        // Frame 5 fix: a picker open in another card also hides hover action
        // buttons of rows that do not own it.
        let other_card_picker_open = self.reaction_pickers.keys().any(|id| *id != card.id);
        // A floating picker owns the pointer above the history beneath it.
        // Otherwise a later row can reveal an action overlay on release and
        // steal the picker click after an arrival adds that row.
        let picker_pointer_owner = picker_target.as_ref().and_then(|target| {
            card.messages.iter().position(|message| message == target)
                .filter(|index| ui.pointer().is_some_and(|pointer| {
                    match (
                        self.react_button_rects.get(&(card.id, *index)).copied(),
                        self.picker_panel_rects.get(&(card.id, *index)).copied(),
                    ) {
                        (Some(react), Some(picker)) => picker_zone_contains(react, picker, pointer),
                        _ => self.picker_overlay_rects.get(&(card.id, *index))
                            .is_some_and(|rects| hit_rects_contains(rects, pointer))
                            || self.action_overlay_rects.get(&(card.id, *index))
                                .and_then(|rects| rects.first())
                                .is_some_and(|rect| rect_contains(*rect, pointer)),
                    }
                }))
        });
        // Resolve once from the same retained snapshot for every row. At 26px
        // pitch the 40px action targets overlap: declaration order must not
        // select the last row or let a fading overlay steal its neighbour.
        let hover_candidates = card.messages.iter().enumerate().filter_map(|(index, message)| {
            let rect = self.message_rows.get(&(card.id, index)).copied()?;
            let anchor = self.picker_card_rects.get(&card.id).copied()
                .zip(history_viewport_rect)
                .and_then(|(card, history)| overlay_body_bounds(card, history, ui.window_size()))
                .and_then(|body| message_overlay_anchor(rect, body));
            let anchor_visible = anchor.is_some();
            let overlay_hit = anchor_visible && ui.pointer().is_some_and(|pointer| {
                self.action_overlay_rects.get(&(card.id, index))
                    .is_some_and(|rects| hit_rects_contains(rects, pointer))
            });
            // Occluded anchors cannot own a protruding action lane. Their
            // visible text still accepts the ordinary body/read gesture.
            if !anchor_visible && !ui.pointer().is_some_and(|p| rect_contains(rect, p)) {
                return None;
            }
            // A re-anchored long row owns only its visible BODY text or its
            // real overlay hits, never the raw offscreen row/header action lane.
            if anchor.is_some_and(|visible| visible != rect
                && !ui.pointer().is_some_and(|p| rect_contains(visible, p))
                && !overlay_hit) {
                return None;
            }
            Some((index, anchor.unwrap_or(rect), message.can_reply(), overlay_hit))
        }).collect::<Vec<_>>();
        let current_row = self.hover_row.filter(|(id, _)| *id == card.id).map(|(_, index)| index);
        let row_pointer_owner = picker_pointer_owner.or_else(||
            message_hover_owner(&hover_candidates, ui.pointer(), current_row));
        // Leaving the merged hover zone — even straight into another row's
        // text — goes through the single PICKER_CLOSE_GRACE timer below; no
        // row transition clears the picker immediately. Re-entering the zone
        // cancels the pending close.
        let picker_card_rect = self.picker_card_rects.get(&card.id).copied();
        let mut next_picker_card_rect = None;
        let message_rows = &mut self.message_rows;
        let file_downloads = &self.file_downloads;
        let composer_overlay_rects = &mut self.composer_overlay_rects;
        let action_overlay_rects = &mut self.action_overlay_rects;
        let picker_overlay_rects = &mut self.picker_overlay_rects;
        let react_button_rects = &mut self.react_button_rects;
        let picker_panel_rects = &mut self.picker_panel_rects;
        let react_hover_since = &mut self.react_hover_since;
        let react_hover_lost = &mut self.react_hover_lost;
        let picker_hover = &mut self.picker_hover;
        let picker_left_at = &mut self.picker_left_at;
        let control_hover = &mut self.control_hover;
        let press_active = self.press_active;
        let press_frozen_row = self.press_frozen_row;

        let frame_hover_row = &mut self.frame_hover_row;
        let mut reaction = None;
        let title = if !card.message.conversation_name.is_empty() {
            card.message.conversation_name.clone()
        } else {
            card.message.sender.clone()
        };
        let time = winutil::local_hhmm(card.message.timestamp);
        let mut dismiss = false;
        let mut toggle_pin = false;
        let mut send = false;
        let toast = self.toasts.items.iter().find(|t| t.card.id == card.id);
        let expanded = toast.is_some_and(|t| t.expanded);
        let read_messages = toast.map_or_else(Vec::new, |t| t.read_messages.clone());
        let block_read_gesture = toast.is_some_and(|t| t.block_read_gesture);
        // Only reply opens the composer; reading remains available in locked groups.
        let composer_visible = composer_visible && can_reply && card.status != CardStatus::Sending;
        let dimmed = toast.is_some_and(|t| t.dimmed(presentation_now));
        // The same seven-second deadline starts fade, width easing and the
        // one-line preview together, never after the fade has finished.
        // Bulk highlight restores the normal preview alongside full width.
        let preview_lines = if dimmed && !highlighted { 1 } else { 3 };
        let theme = ui.theme();
        let content_height = toast.map_or(0.0, |t| t.content_height);
        let focus_editor = toast.is_some_and(|t| t.focus_editor);
        let spinner_elapsed = presentation_now
            .saturating_duration_since(toast.map_or(presentation_now, |t| t.entered));
        let compact_height = toast.map_or(0.0, |t| t.compact_history_height);
        // Compact history is a five-lane viewport, not five arbitrarily tall
        // wrapped messages. Keep the next toast and footer outside that budget.
        let compact_max_height = history_max_height.min(COMPACT_HISTORY_HEIGHT);
        let history_height = if !expanded && compact_height > 0.0 {
            compact_height.min(compact_max_height)
        } else if !expanded {
            compact_max_height
        } else {
            history_max_height
        };
        let mut newest_height = HISTORY_ACTION_EDGE * 2.0;
        let mut previews_measured = true;
        let mut close_composer = false;
        let mut collapse = false;
        let mut hovered = false;
        let mut editor_resp = None;
        let mut measured_height = 0.0;
        let mut enabled = auto_images;
        let mut toggle_rects = Vec::new();
        let mut file_rects: Vec<((u64, usize), (f32, f32, f32, f32))> = Vec::new();
        let has_images = card.messages.iter().any(|m| m.media.is_some());
        let prefs_error = self.image_prefs_error.as_deref();
        let mut header_bottom = 0.0;
        let mut next_history_rect = None;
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
            // The footer belongs below history, never over original message text.
            // Card height easing reveals/clips it; opacity and offset add the
            // bottom-entry transition without changing any history geometry.
            let composer_alpha = ui.animate_with(
                ("reply-composer-overlay", card.id),
                if composer_visible { 1.0 } else { 0.0 },
                cpui::Motion::new(0.18).ease_out(),
            );
            let mut footer_height = 0.0;
            let mut footer_rect = None;
            composer_overlay_rects.remove(&card.id);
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
                        // Retained measurements must not cross presentation modes:
                        // expanded rows/cues otherwise poison the compact height target.
                        // Keep the animated viewport stable; only intrinsic layout is keyed.
                        ui.key(("content-mode", expanded), |ui| {
                        let (_, content) = ui
                            .column()
                            .w_fill()
                            .p(10.0)
                            .gap(6.0)
                            .children_with_response(|ui| {
                                // Only the conversation name yields width to the metadata and controls.
                                let tight = ui.available_width() < NARROW_IMAGE_WIDTH;
                                let mut header_theme = ui.theme();
                                header_theme.control_height_sm = if tight { 20.0 } else { 26.0 };
                                if tight { header_theme.font_size = 12.0; }
                                let (_, header) = ui.with_theme(header_theme, |ui| ui.row().w_fill()
                                    .h(CONTROL_HOVER_SIZE).gap(if tight { 1.0 } else { 3.0 }).children_with_response(|ui| {
                                    use cpui::IconName;
                                    // Lock/block badge: 16 px cell + 4 px gap taken from the
                                    // title's truncating budget; header stays 40 px, never wraps.
                                    if let Some(kind) = toast_lock::lock_icon(&card.message) {
                                        let tip = toast_lock::lock_tooltip(&card.message).unwrap_or("");
                                        ui.row().w_fill().gap(toast_lock::ICON_GAP).children(|ui| {
                                            ui.key(("lock-icon", card.id), |ui| {
                                                lock_badge_ui(ui, kind, tip);
                                            });
                                            ui.text(title.replace(['\r', '\n'], " "))
                                                .font_bold().truncate().w_fill();
                                        });
                                    } else {
                                        ui.text(title.replace(['\r', '\n'], " ")).font_bold().truncate().w_fill();
                                    }
                                    // Narrow cards cannot fit count/time beside the
                                    // five controls plus a title ellipsis: the expand
                                    // cell pushed ✕ past the card edge at 190 px.
                                    // The metadata yields first; the normal width
                                    // (>= NARROW_IMAGE_WIDTH) keeps the approved layout.
                                    if !tight {
                                        if card.message_count > 1 {
                                            header_metadata(ui, &format!("{} tin", card.message_count));
                                        }
                                        if !time.is_empty() {
                                            header_metadata(ui, &time);
                                        }
                                    }
                                    if expanded && header_button_dimmed(ui, "Thu nhỏ", IconName::ChevronUp, false, false, dimmed) {
                                        collapse = true;
                                    }
                                    let pin = if card.pinned { "Bỏ ghim" } else { "Ghim" };
                                    toggle_pin = header_button_dimmed(ui, pin, IconName::Pin, card.pinned, false, dimmed);
                                    if expand_button_dimmed(ui, dimmed, busy) { expand_clicked = true; }
                                    filter_clicked = filter_button_dimmed(ui, filtered, dimmed);
                                    let auto = if auto_images { "Tắt tự tải ảnh" } else { "Bật tự tải ảnh" };
                                    if header_button_dimmed(ui, auto, IconName::Image, auto_images, false, dimmed) {
                                        enabled = !auto_images;
                                    }
                                    dismiss = header_button_dimmed(ui, "✕", IconName::Close, false, busy, dimmed);
                                }));
                                header_bottom = header.rect().y + header.rect().h;
                                ui.key("history", |ui| {
                                    let newest_start = card.messages.len().saturating_sub(5);
                                    // Once wrapped previews exceed the five-lane budget,
                                    // the older-history cue must share that budget too.
                                    // Otherwise it escapes max_h on the scroll alone.
                                    // Keep uncapped five-message histories unchanged.
                                    let capped_compact = !expanded && compact_height > compact_max_height;
                                    // Keep the five-row footprint. At the sticky tail a row gap
                                    // replaces the top padding. Reserve the difference before
                                    // the cue, outside the clip, so the preceding row stays hidden.
                                    let clipped_edge = if !expanded && !capped_compact && newest_start > 0 {
                                        (HISTORY_ACTION_EDGE - HISTORY_ROW_GAP).max(0.0)
                                    } else {
                                        0.0
                                    };
                                    let mut history = ui.column().w_fill().gap(6.0 + clipped_edge);
                                    if capped_compact {
                                        history = history.h(history_height);
                                    }
                                    history.children(|ui| {
                                    // Scroll responses carry an ID for offset requests, but CPUI
                                    // does not retain their rects in the widget registry. Measure
                                    // a matching flow wrapper instead, excluding the cue below.
                                    let mut scroll_viewport = ui.column().w_fill();
                                    if capped_compact {
                                        scroll_viewport = scroll_viewport.h_fill();
                                    }
                                    let (extent, history_viewport) = scroll_viewport.children_with_response(|ui| {
                                    // Both modes open at the newest messages (law 20).
                                    // Native sticky scrolling detaches on wheel-up and
                                    // resumes following only after returning to the tail.
                                    let mut scroll = ui.scroll().w_fill().stick_to_end();
                                    scroll = if capped_compact {
                                        scroll.h_fill()
                                    } else {
                                        scroll.max_h(history_height - clipped_edge)
                                    };
                                    let (extent, _) = scroll.children_with_response(|ui| {
                                            let (_, content) = ui
                                                .column()
                                                .w_fill()
                                                .py(HISTORY_ACTION_EDGE)
                                                .gap(HISTORY_ROW_GAP)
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
                                                                    // Retain text geometry: parent responses arrive after
                                                                    // children. Actions float outside layout, so hover
                                                                    // never changes text width, row height or pitch.
                                                                    // While a press is held, the open row is
                                                                    // the pre-press snapshot, not the live
                                                                    // pointer position (see popup_ui_at).
                                                                    let row_hovered = if picker_pointer_owner.is_some_and(|owner| owner != index) {
                                                                        false
                                                                    } else if press_active {
                                                                        press_frozen_row == Some((card.id, index))
                                                                    } else {
                                                                        let hovered = row_pointer_owner == Some(index);
                                                                        if hovered {
                                                                            *frame_hover_row = Some((card.id, index));
                                                                        }
                                                                        hovered
                                                                    };
                                                                    let sending_reaction = card.reaction_for(message)
                                                                        .is_some_and(|state| state.status == CardStatus::Sending);
                                                                    let react_key = (card.id, index, 0u8);
                                                                    let reply_key = (card.id, index, 1u8);
                                                                    if !message.can_reply() && picker_target.as_ref() == Some(message) {
                                                                        picker_target = None;
                                                                        picker_left_at.remove(&(card.id, index));
                                                                        picker_overlay_rects.remove(&(card.id, index));
                                                                        picker_panel_rects.remove(&(card.id, index));
                                                                        react_button_rects.remove(&(card.id, index));
                                                                    }
                                                                    if !row_hovered || !message.can_reply() {
                                                                        // The buttons live inside the row:
                                                                        // an unhovered row means unhovered
                                                                        // buttons, whatever last frame said.
                                                                        control_hover.insert(react_key, false);
                                                                        control_hover.insert(reply_key, false);
                                                                    }
                                                                    // Hover dwell on the react button
                                                                    // itself: resting on it for
                                                                    // REACTION_HOVER_DWELL opens the
                                                                    // picker (a plain click sends the
                                                                    // default reaction instead). The
                                                                    // button's hover state is last
                                                                    // frame's — it refreshes when the
                                                                    // button renders below, which only
                                                                    // happens while the row is hovered.
                                                                    // The dwell runs on real time, not
                                                                    // the presentation clock: that
                                                                    // clock pauses while the stack is
                                                                    // highlighted, which is exactly
                                                                    // while the user is dwelling.
                                                                    if !busy && !sending_reaction && message.can_reply() {
                                                                        let dwell_key = (card.id, index);
                                                                        if control_hover.get(&react_key).copied().unwrap_or(false) {
                                                                            react_hover_lost.remove(&dwell_key);
                                                                            let since = react_hover_since
                                                                                .entry(dwell_key)
                                                                                .or_insert(now);
                                                                            if picker_target.as_ref() != Some(message) {
                                                                                let waited = now.duration_since(*since);
                                                                                if waited >= REACTION_HOVER_DWELL {
                                                                                    picker_target = Some(message.clone());
                                                                                } else {
                                                                                    ui.request_repaint_after(REACTION_HOVER_DWELL - waited);
                                                                                }
                                                                            }
                                                                        } else if react_hover_since.contains_key(&dwell_key) {
                                                                            // The grown button and the stack's
                                                                            // re-pinning can move the button out
                                                                            // from under the resting pointer for a
                                                                            // frame or two; only a sustained loss
                                                                            // resets the dwell.
                                                                            let lost = react_hover_lost
                                                                                .entry(dwell_key)
                                                                                .or_insert(now);
                                                                            if now.duration_since(*lost) >= Duration::from_millis(150) {
                                                                                react_hover_since.remove(&dwell_key);
                                                                                react_hover_lost.remove(&dwell_key);
                                                                            }
                                                                        } else {
                                                                            react_hover_lost.remove(&dwell_key);
                                                                        }
                                                                    } else {
                                                                        react_hover_since.remove(&(card.id, index));
                                                                        react_hover_lost.remove(&(card.id, index));
                                                                    }
                                                                    // Picker close: the react button and
                                                                    // the picker form one hover zone.
                                                                    // Leaving both for PICKER_CLOSE_GRACE
                                                                    // closes the picker; re-entering the
                                                                    // zone resets the grace timer.
                                                                    if picker_target.as_ref() == Some(message) {
                                                                        let zone_hovered = ui.pointer().is_some_and(|pointer| {
                                                                            match (
                                                                                react_button_rects.get(&(card.id, index)).copied(),
                                                                                picker_panel_rects.get(&(card.id, index)).copied(),
                                                                            ) {
                                                                                (Some(react), Some(picker)) => picker_zone_contains(react, picker, pointer),
                                                                                _ => action_overlay_rects.get(&(card.id, index))
                                                                                    .and_then(|rects| rects.first())
                                                                                    .is_some_and(|rect| rect_contains(*rect, pointer))
                                                                                    || picker_overlay_rects.get(&(card.id, index))
                                                                                        .is_some_and(|rects| hit_rects_contains(rects, pointer)),
                                                                            }
                                                                        });
                                                                        if zone_hovered {
                                                                            picker_left_at.remove(&(card.id, index));
                                                                        } else {
                                                                            let left = picker_left_at
                                                                                .entry((card.id, index))
                                                                                .or_insert(now);
                                                                            let waited = now.duration_since(*left);
                                                                            if waited >= PICKER_CLOSE_GRACE {
                                                                                picker_target = None;
                                                                                picker_left_at.remove(&(card.id, index));
                                                                            } else {
                                                                                ui.request_repaint_after(PICKER_CLOSE_GRACE - waited);
                                                                            }
                                                                        }
                                                                    }
                                                                    // Frame 5 fix: while a reaction picker is open
                                                                    // — including during PICKER_CLOSE_GRACE — only
                                                                    // its owner row may paint hover action buttons.
                                                                    // Hovering another row's text (row 2 in frame 5)
                                                                    // must not draw its smiley/reply under the shell.
                                                                    let hover_actions_suppressed =
                                                                        picker_target.as_ref() != Some(message)
                                                                        && (picker_target.is_some() || other_card_picker_open);
                                                                    let row_open = row_hovered
                                                                        || sending_reaction
                                                                        || picker_target.as_ref() == Some(message);
                                                                    if !row_hovered || busy || !message.can_reply() || sending_reaction || hover_actions_suppressed {
                                                                        action_overlay_rects.remove(&(card.id, index));
                                                                    }
                                                                    if picker_target.as_ref() != Some(message) || busy || !message.can_reply() {
                                                                        picker_overlay_rects.remove(&(card.id, index));
                                                                        picker_panel_rects.remove(&(card.id, index));
                                                                        react_button_rects.remove(&(card.id, index));
                                                                    }
                                                                    let actions_w = if message.can_reply() {
                                                                        CONTROL_HOVER_SIZE * 2.0 + 2.0
                                                                    } else { 0.0 };
                                                                    let first_line = MESSAGE_LINE_HEIGHT;
                                                                    let line_height = first_line / ui.theme().text_scale;
                                                                    let text_top = ((HISTORY_ROW_MIN_HEIGHT - first_line) / 2.0).max(0.0);
                                                                    let action_top = text_top + first_line / 2.0 - CONTROL_HOVER_SIZE / 2.0;
                                                                    let mut actions_shown = 0.0;
                                                                    let mut action_enabled = false;
                                                                    // Overlay visibility never participates in the text row's layout.
                                                                    let (_, row) = ui.column().w_fill().min_h(HISTORY_ROW_MIN_HEIGHT)
                                                                        .pt(text_top).line_height(line_height)
                                                                        .children_with_response(|ui| {
                                                                            action_enabled = row_hovered && message.can_reply()
                                                                                && !hover_actions_suppressed;
                                                                            actions_shown = ui.animate_with(
                                                                                "message-actions", if action_enabled || sending_reaction { 1.0 } else { 0.0 },
                                                                                cpui::Motion::new(0.18).ease_out(),
                                                                            );
                                                                            if let Some(media) = &message.media {
                                                                                let visible = images_ready && !exiting && toast::image_visible(
                                                                                    message_rows.get(&(card.id, index)).copied(), history_viewport_rect);
                                                                                let sender = if message.is_group { message.sender.as_str() } else { "" };
                                                                                if let Some(button) = image_row_dimmed(ui, media, visible, &image_owner, auto_images, sender, prefs_error, actions_w, dimmed) {
                                                                                    let rect = button.rect();
                                                                                    if !exiting && rect.w > 0.0 {
                                                                                        toggle_rects.push((rect.x, rect.y, rect.w, rect.h));
                                                                                        if visible && button.secondary_clicked() { enabled = !auto_images; }
                                                                                    }
                                                                                }
                                                                                if preview_lines > 1 && !matches!(message.text.trim(), "" | "[Ảnh]") {
                                                                                    let preview = body.compact_lines(ui.available_width(), ui.font_system(),
                                                                                        cpui::Font::ui(ui.theme().font_size * ui.theme().text_scale), 1);
                                                                                    preview.render_lines(ui, Some(1));
                                                                                }
                                                                                if history_viewport_rect.is_none() { ui.request_repaint(); }
                                                                            } else if let Some(attachment) = &message.attachment {
                                                                                let key = file_key(message, attachment);
                                                                                let read_open = read_messages.iter().any(|read| toast::same_read_message(read, message));
                                                                                if let Some(button) = file_row(
                                                                                    ui, attachment, &body, read_open, preview_lines, dimmed,
                                                                                    actions_w, &key, file_downloads,
                                                                                ) {
                                                                                    let rect = button.rect();
                                                                                    if !exiting && rect.w > 0.0 {
                                                                                        file_rects.push(((card.id, index), (rect.x, rect.y, rect.w, rect.h)));
                                                                                    }
                                                                                }
                                                                            } else if read_messages.iter().any(|read| toast::same_read_message(read, message)) {
                                                                                body.render(ui, true);
                                                                            } else {
                                                                                let preview = body.compact_lines(
                                                                                    ui.available_width(), ui.font_system(),
                                                                                    cpui::Font::ui(ui.theme().font_size * ui.theme().text_scale),
                                                                                    preview_lines,
                                                                                );
                                                                                preview.render_lines(ui, Some(preview_lines));
                                                                            }
                                                                        });
                                                                    // Retained press/release owns body clicks exactly once.
                                                                    let rect = row.rect();
                                                                    let measured_row = (rect.x, rect.y, rect.w, rect.h);
                                                                    let row_rect = retained_row_rect(measured_row,
                                                                        message_rows.get(&(card.id, index)).copied());
                                                                    // Measurement passes can return a zero placeholder.
                                                                    // Do not destroy the last real hover snapshot with it.
                                                                    let previous_rect = if row_rect.2 > 0.0 && row_rect.3 > 0.0 {
                                                                        message_rows.insert((card.id, index), row_rect)
                                                                    } else {
                                                                        message_rows.get(&(card.id, index)).copied()
                                                                    };
                                                                    let hovered_now = message_row_hovered(row_rect, ui.pointer(), message.can_reply());
                                                                    let was_hovered = previous_rect.is_some_and(|old|
                                                                        message_row_hovered(old, ui.pointer(), message.can_reply()));
                                                                    if was_hovered != hovered_now { ui.request_repaint(); }

                                                                    // Floating overlays escape the native scroll clip. Never
                                                                    // substitute the window/card for the body while measuring.
                                                                    let body_bounds = picker_card_rect.zip(history_viewport_rect)
                                                                        .and_then(|(card, history)| overlay_body_bounds(card, history, ui.window_size()));
                                                                    let overlay_anchor = body_bounds.and_then(|body| message_overlay_anchor(row_rect, body));
                                                                    let anchor_visible = overlay_anchor.is_some();
                                                                    // A 40px action can reach an adjacent image row too.
                                                                    let overlay_bounds = body_bounds.map(|mut body| {
                                                                        if has_images && row_rect.2 < NARROW_IMAGE_WIDTH {
                                                                            body.2 -= MESSAGE_LINE_HEIGHT + 4.0;
                                                                        }
                                                                        body
                                                                    });
                                                                    // Missing retained bounds and zero measurement-pass rows
                                                                    // are not evidence that a real anchor is occluded. Hide
                                                                    // provisional paint/hits, but preserve its live intent.
                                                                    let anchor_measured = body_bounds.is_some()
                                                                        && row_rect.2 > 0.0 && row_rect.3 > 0.0;
                                                                    if !anchor_visible {
                                                                        action_overlay_rects.remove(&(card.id, index));
                                                                        picker_overlay_rects.remove(&(card.id, index));
                                                                        picker_panel_rects.remove(&(card.id, index));
                                                                        react_button_rects.remove(&(card.id, index));
                                                                    }
                                                                    if anchor_measured && !anchor_visible {
                                                                        control_hover.insert(react_key, false);
                                                                        control_hover.insert(reply_key, false);
                                                                        picker_hover.insert((card.id, index), false);
                                                                        react_hover_since.remove(&(card.id, index));
                                                                        react_hover_lost.remove(&(card.id, index));
                                                                        picker_left_at.remove(&(card.id, index));
                                                                        if picker_target.as_ref() == Some(message) { picker_target = None; }
                                                                    }
                                                                    if anchor_visible && actions_shown > 0.0 && message.can_reply()
                                                                        && !hover_actions_suppressed {
                                                                        let failed = card.reaction_for(message).and_then(|state| {
                                                                            (state.status == CardStatus::Failed)
                                                                                .then(|| format!("Cảm xúc lỗi: {} — chọn lại để thử lại.", state.err))
                                                                        });
                                                                        // Failure text is optional; it must never remove retry
                                                                        // controls or enlarge the card's resting geometry.
                                                                        let action_h = CONTROL_HOVER_SIZE;
                                                                        let show_failure = failed.is_some()
                                                                            && body_bounds.unwrap().3 >= action_h + 20.0;
                                                                        if let Some((action_x, action_y, _, _)) = action_overlay_rect(
                                                                            overlay_anchor.unwrap(), action_top, actions_w,
                                                                            action_h + if show_failure { 20.0 } else { 0.0 }, overlay_bounds.unwrap(),
                                                                        ) {
                                                                        let mut action_button_rects = Vec::new();
                                                                        ui.key("row-action-overlay", |ui| { ui.overlay(Place::At(action_x, action_y))
                                                                            .w(actions_w).opacity(actions_shown)
                                                                            .disabled(busy || !action_enabled)
                                                                            .children(|ui| {
                                                                                ui.row().w(actions_w).h(CONTROL_HOVER_SIZE).gap(2.0).children(|ui| {
                                                                                    if sending_reaction {
                                                                                        ui.column().w(CONTROL_HOVER_SIZE).h(CONTROL_HOVER_SIZE).center().children(|ui| {
                                                                                            loading_icon(ui, spinner_elapsed, motion);
                                                                                        });
                                                                                    } else {
                                                                                        ui.column().w(CONTROL_HOVER_SIZE).h(CONTROL_HOVER_SIZE).center().children(|ui| {
                                                                                            let (clicked, hit_rect) = grow_icon_button(ui, control_hover, react_key, "☺", false, busy || !action_enabled);
                                                                                            if hit_rect.2 > 0.0 && hit_rect.3 > 0.0 { action_button_rects.push(hit_rect); }
                                                                                            if clicked {

                                                                                                reaction = Some((message.clone(), DEFAULT_REACTION));
                                                                                                picker_target = None;
                                                                                                picker_left_at.remove(&(card.id, index));
                                                                                                react_hover_since.remove(&(card.id, index));
                                                                                                react_hover_lost.remove(&(card.id, index));
                                                                                                picker_overlay_rects.remove(&(card.id, index));
                                                                                                picker_panel_rects.remove(&(card.id, index));
                                                                                                react_button_rects.remove(&(card.id, index));
                                                                                            }
                                                                                        });
                                                                                        ui.column().w(CONTROL_HOVER_SIZE).h(CONTROL_HOVER_SIZE).center().children(|ui| {
                                                                                            let (clicked, hit_rect) = grow_icon_button(ui, control_hover, reply_key, "↶", false, busy || !action_enabled);
                                                                                            if hit_rect.2 > 0.0 && hit_rect.3 > 0.0 { action_button_rects.push(hit_rect); }
                                                                                            if clicked {
                                                                                                quote_target = Some(message.clone());
                                                                                                open_composer = true;
                                                                                                focus_composer = true;
                                                                                            }
                                                                                        });
                                                                                    }
                                                                                });
                                                                                if show_failure {
                                                                                    if let Some(text) = failed {
                                                                                        ui.text(text).muted().truncate();
                                                                                    }
                                                                                }
                                                                            });
                                                                        });
                                                                        if action_enabled && !busy && !action_button_rects.is_empty() {
                                                                            action_overlay_rects.insert((card.id, index), action_button_rects.clone());
                                                                        }
                                                                        // Retain the real react hit rect independently of the
                                                                        // action overlay lifetime so the merged hover zone keeps
                                                                        // the button while grace runs (action_overlay_rects is
                                                                        // removed as soon as the row is unhovered).
                                                                        if let Some(&react_rect) = action_button_rects.first() {
                                                                            react_button_rects.insert((card.id, index), react_rect);
                                                                        }
                                                                    }

                                                                    }

                                                                    let picker_open = anchor_visible && row_open && picker_target.as_ref() == Some(message);
                                                                    let picker_alpha = ui.animate_with(
                                                                        ("reaction-picker-overlay", card.id, index),
                                                                        if picker_open { 1.0 } else { 0.0 },
                                                                        cpui::Motion::new(0.18).ease_out(),
                                                                    );
                                                                    if anchor_visible && picker_alpha > 0.0 && message.can_reply() {
                                                                        // Restrict placement to the visible body, below the header.
                                                                        // Until it exists (or when no non-overlapping slot fits),
                                                                        // explicitly hide and retire stale picker hit targets.
                                                                        let placement = overlay_bounds.and_then(|body|
                                                                            picker_overlay_rect(overlay_anchor.unwrap(), action_top, actions_w, body, ui.window_size()));
                                                                        if let Some((picker_x, picker_y, picker_width, _)) = placement {
                                                                        let picker_button_width = picker_cell_width(picker_width);
                                                                        let mut picker_button_rects = Vec::new();
                                                                        let picker_response = ui.key("row-picker-overlay", |ui| { ui.overlay(Place::At(picker_x, picker_y))
                                                                            // Opaque shell (alpha=1): fills the whole
                                                                            // 200x30 panel — outer edges and the 4px gaps
                                                                            // between the six cells — so no icon/text
                                                                            // beneath the picker shows through.
                                                                            .w(picker_width).h(PICKER_HEIGHT)
                                                                            .bg(theme.secondary.alpha(1.0)).opacity(picker_alpha)
                                                                            .disabled(busy || !picker_open)
                                                                            .children_with_response(|ui| {
                                                                                ui.with_theme(picker_button_theme(ui.theme()), |ui| {
                                                                                    ui.row().w(picker_width).h(PICKER_HEIGHT).p(0.0).gap(PICKER_GAP)
                                                                                        .children(|ui| {
                                                                                            for icon in REACTION_PICKER_ICONS {
                                                                                                let button = ui.button(reaction_glyph(icon)).w(picker_button_width).response();
                                                                                                let rect = button.rect();
                                                                                                if rect.w > 0.0 && rect.h > 0.0 {
                                                                                                    picker_button_rects.push((rect.x, rect.y, rect.w, rect.h));
                                                                                                }
                                                                                                if button.clicked() {
                                                                                                    reaction = Some((message.clone(), icon));
                                                                                                    picker_target = None;
                                                                                                    picker_left_at.remove(&(card.id, index));
                                                                                                    picker_hover.remove(&(card.id, index));
                                                                                                    picker_overlay_rects.remove(&(card.id, index));
                                                                                                    picker_panel_rects.remove(&(card.id, index));
                                                                                                    react_button_rects.remove(&(card.id, index));
                                                                                                    react_hover_since.remove(&(card.id, index));
                                                                                                    react_hover_lost.remove(&(card.id, index));
                                                                                                }
                                                                                            }
                                                                                        });
                                                                                });
                                                                            });
                                                                        });
                                                                        let picker_rect = (picker_x, picker_y, picker_width, PICKER_HEIGHT);
                                                                        if picker_open && !busy {
                                                                            picker_panel_rects.insert((card.id, index), picker_rect);
                                                                            if picker_button_rects.len() == REACTION_PICKER_ICONS.len() {
                                                                                picker_overlay_rects.insert((card.id, index), picker_button_rects);
                                                                            } else {
                                                                                // Responses describe the previous layout. Keep
                                                                                // painting until every real icon hit rect exists.
                                                                                ui.request_repaint();
                                                                            }
                                                                        }
                                                                        picker_hover.insert((card.id, index), ui.pointer()
                                                                            .is_some_and(|p| rect_contains(picker_rect, p)));
                                                                        let _ = picker_response;
                                                                        } else {
                                                                            picker_overlay_rects.remove(&(card.id, index));
                                                                            picker_panel_rects.remove(&(card.id, index));
                                                                            picker_hover.insert((card.id, index), false);
                                                                        }
                                                                    }
                                                                });

                                                            // Keep the text-row rect retained above: the outer
                                                            // response may also include an open reaction picker.
                                                            if !expanded && index >= newest_start {
                                                                let height = response.rect().h;
                                                                previews_measured &= height > 0.0;
                                                                newest_height += height
                                                                    + if index > newest_start {
                                                                        HISTORY_ROW_GAP
                                                                    } else {
                                                                        0.0
                                                                    };
                                                            }
                                                        });
                                                    }
                                                });

                                            content.rect().h
                                        });
                                    extent
                                    });
                                    let history_rect = history_viewport.rect();
                                    if history_rect.w > 0.0 && history_rect.h > 0.0 {
                                        next_history_rect = Some((history_rect.x, history_rect.y, history_rect.w, history_rect.h));
                                    }
                                    // Keep an idle cue: CPUI's native scrollbar appears on
                                    // hover/scroll, while every earlier entry stays reachable.
                                    if !expanded && newest_start > 0 {
                                        let cue = if ui.available_width() < NARROW_IMAGE_WIDTH {
                                            format!("+{newest_start} tin cũ hơn ↑")
                                        } else {
                                            format!("+{newest_start} tin cũ hơn — cuộn lên")
                                        };
                                        ui.text(cue).muted().truncate();
                                    } else if extent > history_height + 0.5 {
                                        ui.text("Cuộn lên để xem nội dung cũ hơn").muted();
                                    }
                                    });
                                });
                                // Keep the two-row footer in normal flow AFTER history.
                                // Its quote lane remains even after cancellation so the
                                // editor, draft and focus do not move or change identity.
                                if can_reply && (composer_visible || composer_alpha > 0.0) {
                                    ui.key("composer-footer", |ui| {
                                        // CPUI does not retain rects for disabled containers.
                                        // Keep this measurement wrapper live during exit;
                                        // disable its two control rows instead (same layout/IDs).
                                        let (_, footer) = ui.column().w_fill().gap(4.0)
                                            .opacity(composer_alpha)
                                            .offset(0.0, 8.0 * (1.0 - composer_alpha))
                                            .children_with_response(|ui| {
                                                ui.row().w_fill().h(24.0).gap(4.0)
                                                    .disabled(busy || !composer_visible).children(|ui| {
                                                    ui.column().w_fill().children(|ui| {
                                                        let quote = if card.quoted {
                                                            format!("Trích dẫn {}: {}", card.quote_message().sender,
                                                                display_text(&card.quote_message().text, 160))
                                                        } else {
                                                            "Trả lời".to_owned()
                                                        };
                                                        // Keep raw errors separately accessible: combining and
                                                        // flattening them with the quote loses upstream detail.
                                                        // Both native labels share the existing single chip lane.
                                                        ui.row().w_fill().h(24.0).gap(4.0).children(|ui| {
                                                            if !card.err.is_empty() {
                                                                ui.text(&card.err).text_color(theme.danger)
                                                                    .line_clamp(1).truncate().w_fill();
                                                            }
                                                            // Text has no retained hit rect: use a keyed
                                                            // container as the tooltip's hover anchor.
                                                            let (_, quote_response) = ui.column().w_fill().muted()
                                                                .children_with_response(|ui| {
                                                                    ui.text(quote.replace(['\r', '\n'], " "))
                                                                        .truncate().w_fill();
                                                                });
                                                            let detail = if card.quoted {
                                                                format!("{}: {}", card.quote_message().sender, card.quote_message().text)
                                                            } else {
                                                                "Nhập để trả lời; Enter gửi, Shift+Enter xuống dòng. Thả văn bản vào đúng vị trí muốn chèn.".to_owned()
                                                            };
                                                            detail_tooltip(ui, &quote_response, "Trả lời", &detail);
                                                        });
                                                    });
                                                    let mut chip_theme = ui.theme();
                                                    chip_theme.control_height = 24.0;
                                                    ui.with_theme(chip_theme, |ui| {
                                                        if card.quoted && ui.button("−").ghost().w(24.0).clicked() {
                                                            quote_change = Some(false);
                                                        }
                                                        if ui.button("⌄").ghost().w(24.0).clicked() {
                                                            close_composer = true;
                                                        }
                                                    });
                                                });
                                                ui.key("composer-editor", |ui| {
                                                    ui.row().w_fill().gap(6.0)
                                                        .disabled(busy || !composer_visible).children(|ui| {
                                                        let plain_enter = ui.input().keys.contains(&cpui::Key::Enter)
                                                            && !ui.input().shift;
                                                        let before_enter = editor.clone();
                                                        // Pinned fb46286 text_input handles dropped_text itself:
                                                        // hit-tests the drop to a caret and inserts exactly once.
                                                        // Do NOT append Ui::dropped_text() here: that duplicates
                                                        // insertion and loses native caret/selection semantics.
                                                        // native wrapping/IME and internal scroll after 3 rows.
                                                        // Explicit .h() would disable native auto-grow.
                                                        let resp = ui.text_input(editor)
                                                            .placeholder("Trả lời…").max_length(900)
                                                            .multiline(1).max_rows(3).response();
                                                        if plain_enter && resp.focused() {
                                                            *editor = before_enter;
                                                            send = true;
                                                        }
                                                        let input_height = resp.rect().h.max(theme.control_height);
                                                        editor_resp = Some(resp);
                                                        // Same theme radius as the native input; unlike
                                                        // row actions this send target never grows on hover.
                                                        let mut send_theme = ui.theme();
                                                        send_theme.control_height = input_height;
                                                        ui.with_theme(send_theme, |ui| {
                                                            if ui.button(">").primary().w(32.0).clicked() {
                                                                send = true;
                                                            }
                                                        });
                                                    });
                                                });
                                            });
                                        let rect = footer.rect();
                                        footer_height = rect.h + 6.0;
                                        footer_rect = Some((rect.x, rect.y, rect.w, rect.h));
                                    });
                                }
                            });
                        measured_height = content.rect().h;
                        if !composer_visible {
                            // Retain children for fade/slide, but target the closed
                            // intrinsic card height immediately (no delayed snap).
                            measured_height -= footer_height;
                        }
                        });
                    });
                });
            let surface = response.rect();
            if let Some((x, y, w, h)) = footer_rect {
                // Record the visible animated footer, not the unclipped
                // intrinsic target. Hit tests cannot capture hidden history.
                let visible_h = h.min((surface.y + surface.h - 10.0 - y).max(0.0));
                composer_overlay_rects.insert(card.id, (x, y, w, visible_h));
            }
            if surface.w > 0.0 && surface.h > 0.0 {
                next_picker_card_rect = Some((surface.x, surface.y, surface.w, surface.h));
            }
            hovered = response.hovered();

        });
        if let Some(rect) = next_picker_card_rect {
            if picker_card_rect != Some(rect) { ui.request_repaint(); }
            self.picker_card_rects.insert(card.id, rect);
        }
        if let Some(rect) = next_history_rect.filter(|rect| rect.2 > 0.0 && rect.3 > 0.0) {
            // Follow up only when retained geometry advances, not forever
            // whenever a caller omits its optional measurement argument.
            if history_viewport_rect != Some(rect) { ui.request_repaint(); }
            self.history_viewports.insert(card.id, rect);
        }
        self.image_toggle_rects.remove(&card.id);
        if let Some(rect) = toggle_rects.pop() {
            self.image_toggle_rects.insert(card.id, rect);
        }
        self.earlier_image_rects.insert(card.id, toggle_rects);
        self.file_toggle_rects.retain(|(id, _), _| *id != card.id);
        for (key, rect) in file_rects {
            self.file_toggle_rects.insert(key, rect);
        }
        if filter_clicked {
            self.toggle_filter(&card.message.account, &conversation);
            ui.request_repaint();
        }
        if enabled != auto_images {
            match self.image_prefs.set(&card.message.account, &conversation, enabled) {
                Ok(()) => {
                    if !enabled {
                        TOAST_IMAGES.with(|images| images.borrow().cache.cancel_conversation(&image_owner));
                    }
                    if self.env_path.is_some() { self.image_prefs_error = None; }
                }
                Err(error) => {
                    self.image_prefs_error = Some(format!("Không lưu được image-prefs.json: {error}. Giữ nguyên tùy chọn."));
                }
            }
            ui.request_repaint();
        }
        // Send status is paint-only: never add a lane or change preview width.
        let sending = card.status == CardStatus::Sending;
        let sending_alpha = ui.animate_with(
            ("send-status-overlay", card.id),
            if sending { 1.0 } else { 0.0 },
            cpui::Motion::new(0.18).ease_out(),
        );
        if sending_alpha > 0.0 {
            if let Some((x, y, w, h)) = next_history_rect {
                let (window_w, window_h) = ui.window_size();
                // Intersect history with the window below the header. If there
                // is no room, omit the glyph rather than obscure header controls.
                let left = x.max(0.0);
                let top = y.max(header_bottom + 4.0).max(0.0);
                let right = (x + w).min(window_w);
                let bottom = (y + h).min(window_h);
                // A status glyph is not a 30px action button. Fit its actual
                // line box so a short history does not silently lose send status.
                let font = cpui::Font::ui(theme.font_size * theme.text_scale);
                let metrics = ui.font_system().metrics(font);
                let glyph_height = (metrics.ascent + metrics.descent).ceil();
                if right - left >= 30.0 && bottom - top >= glyph_height {
                    ui.key(("send-spinner", card.id), |ui| {
                        ui.overlay(Place::At(right - 30.0, bottom - glyph_height))
                            .w(30.0).h(glyph_height)
                            .opacity(sending_alpha * progress * (1.0 - 0.5 * dim))
                            .disabled(true)
                            .children(|ui| {
                                ui.text(loading_glyph(spinner_elapsed, motion))
                                    .line_height(glyph_height / theme.text_scale).muted();
                            });
                    });
                    if motion {
                        ui.request_repaint_after(Duration::from_millis(100));
                    }
                }
            }
        }
        if focus_editor || focus_composer {
            if let Some(resp) = &editor_resp {
                ui.focus(resp);
            }
        }
        if block_read_gesture { collapse = false; }
        if close_composer {
            self.composer_open.remove(&card.id);
        }
        if toggle_pin {
            mgr.set_pinned(card.id, !card.pinned);
            self.save_toast_preferences();
            ui.request_repaint();
        }
        if collapse || close_composer || dismiss || toggle_pin {
            // Child controls own the release, even if retained row geometry
            // queued the app-level body fallback before their click arrived.
            if self.pending_body_expand.is_some_and(|(id, _)| id == card.id) {
                self.pending_body_expand = None;
            }

        }
        if open_composer {
            self.composer_open.insert(card.id);
            // Reply owns the release; the retained body-click fallback must
            // not also expand history and change its text/card geometry.
            if self.pending_body_expand.is_some_and(|(id, _)| id == card.id) {
                self.pending_body_expand = None;
            }

        }
        // Sync draft/editor state for engagement as well as persistence. The
        // composer open, an editor focus, or a draft changed this frame must
        // cancel fade and hold the card bright even with the pointer outside.
        let current = self.editors.get(&card.id).cloned().unwrap_or_default();
        let typing = !exiting && current != card.draft;
        let editor_focused = editor_resp.as_ref().is_some_and(|resp| resp.focused());
        let composer_engaged = self.composer_open.contains(&card.id)
            || editor_focused
            || typing;
        if let Some(toast) = self.toasts.items.iter_mut().find(|t| t.card.id == card.id) {
            if measured_height > 0.0 && (measured_height - content_height).abs() > 0.5 {
                toast.measure_height(measured_height, presentation_now, motion);
                ui.request_repaint();
            }
            if !expanded && previews_measured && (newest_height - compact_height).abs() > 0.5 {
                toast.compact_history_height = newest_height;
                ui.request_repaint();
            }
            // Reply may reveal the editor only on the next settle pass.
            toast.focus_editor = focus_composer && editor_resp.is_none();
            if !exiting && !dismiss {
                if collapse {
                    toast.read_messages.clear();
                    toast.expanded = false;
                }
                if !highlighted {
                    toast.interact(hovered, composer_engaged, now);
                    if toast.dimmed(now) != dimmed {
                        ui.request_repaint();
                    }
                    if let Some(at) = toast.dim_at.filter(|&at| at > now) {
                        ui.request_repaint_after(at.duration_since(now));
                    }
                }
                if collapse || close_composer {
                    ui.request_repaint();
                }
            }
        }
        // Keep the manager's draft in sync with the editor, as the
        // Gio shell did each frame.
        if !exiting && current != card.draft {
            mgr.set_draft(card.id, &current);
        }
        if let Some(target) = picker_target {
            self.reaction_pickers.insert(card.id, target);
        } else {
            self.reaction_pickers.remove(&card.id);
        }
        if let Some(quoted) = quote_change {
            mgr.set_quote(card.id, quoted);
        }
        if let Some(target) = quote_target {
            mgr.set_quote_message(card.id, &target);
        }
        if let Some((target, icon)) = reaction {
            // The app-level body recogniser runs before child controls and may
            // have queued expansion using stale row/hover geometry. A delivered
            // reaction owns this click, including across CPUI's settle passes.
            if self.pending_body_expand.is_some_and(|(id, _)| id == card.id) {
                self.pending_body_expand = None;
            }
            mgr.react_message(card.id, &target, icon);
            self.reaction_pickers.remove(&card.id);
        }
        if !exiting {
            // Evaluate a completed send only after the editor's buffer above
            // reached the manager; a draft typed in this same frame survives.
            mgr.resolve_completion(card.id);
            if mgr
                .snapshot()
                .iter()
                .any(|current| current.id == card.id && current.status == CardStatus::Succeeded)
            {
                self.composer_open.remove(&card.id);
            }
        }
        if dismiss && !busy {
            mgr.dismiss(card.id);
        }
        if expand_clicked && !busy {
            let (conversation, _) = image_identity(&card.message);
            let title = if card.message.conversation_name.trim().is_empty() {
                card.message.sender.clone()
            } else {
                card.message.conversation_name.clone()
            };
            self.bus.push(AppMsg::ChatExpand(
                card.message.account.clone(),
                conversation,
                title,
                card.message.can_reply(),
            ));
        }
        if send && !busy && !exiting && !dismiss {
            mgr.send(card.id);
            self.composer_open.remove(&card.id);
            // Collapse in the dispatch frame, not only on the next sync. The
            // callback may already have failed (or a demo completed) by now.
            if let Some(current) = mgr.snapshot().iter().find(|c| c.id == card.id) {
                if current.status != CardStatus::Idle {
                    if let Some(toast) = self.toasts.items.iter_mut().find(|t| t.card.id == card.id)
                    {
                        // Reply completion cannot mutate independent reading state.
                        toast.focus_editor = false;
                    }
                    ui.request_repaint();
                }
            }
        }
        if !exiting {
            // Read the reconciled state, not this frame's pre-edit snapshot.
            // ACT completion clears only the unchanged attempted revision;
            // newer edits (including edit-away-then-back) remain in the manager.
            // This also covers demo sends, which complete synchronously above.
            if mgr
                .snapshot()
                .iter()
                .any(|c| c.id == card.id && c.status == CardStatus::Succeeded && c.draft.is_empty())
            {
                if let Some(editor) = self.editors.get_mut(&card.id) {
                    editor.clear();
                }
            }
        }
        next_history_rect
    }

    /// The card stack's width dim for window geometry — except
    /// that a visible alert forces FULL width. The stack dims
    /// to half width when idle and its fold over an EMPTY stack
    /// yields 1.0, so an alert-only window (no message cards)
    /// was squeezed into 190px (the owner's screenshot
    /// 2026-12-10). An error never dims.
    fn popup_dim(&self) -> f32 {
        if self.popup_mgr.alert(wall_now_ms()).is_some() {
            0.0
        } else {
            self.toasts.width_dim()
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
        let ((width, height), (x, y)) = toast::geometry_dimmed(
            bounds,
            ui.scale_factor(),
            content_height,
            self.popup_dim(),
        );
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

// A small rotating glyph needs no independent animation clock. Use the toast's
// presentation clock, so bulk-hover freezes it alongside the other transitions.
/// The toast's small controls rest at 30px so they stay out of the
/// way, and grow to 40px while hovered so they stay easy to hit.
/// Last frame's hover state supplies the target. Animate a normalized
/// 0..1 value so the entire 30..40px transition takes 180ms, not 1.8s.
/// Only the control bounds grow; labels retain their resting font size.
struct AccessiblePreview<'a>(&'a toast::MessageBody);

impl cpui::Widget for AccessiblePreview<'_> {
    fn show(self, ui: &mut Ui<'_>) -> cpui::Response {
        ui.column().w_fill().children_with_response(|ui| self.0.render(ui, false)).1
    }
}

const CONTROL_REST_SIZE: f32 = 30.0;
const CONTROL_HOVER_SIZE: f32 = 40.0;
const MESSAGE_LINE_HEIGHT: f32 = 22.0;
const NARROW_IMAGE_WIDTH: f32 = 240.0;
const HISTORY_ROW_MIN_HEIGHT: f32 = MESSAGE_LINE_HEIGHT;
const HISTORY_ROW_GAP: f32 = 4.0;
const HISTORY_ACTION_EDGE: f32 = (CONTROL_HOVER_SIZE - HISTORY_ROW_MIN_HEIGHT) / 2.0;
const COMPACT_HISTORY_HEIGHT: f32 =
    HISTORY_ROW_MIN_HEIGHT * 5.0 + HISTORY_ROW_GAP * 4.0 + HISTORY_ACTION_EDGE * 2.0;

fn rect_contains((x, y, w, h): (f32, f32, f32, f32), (px, py): (f32, f32)) -> bool {
    px >= x && px < x + w && py >= y && py < y + h
}

fn hit_rects_contains(rects: &[(f32, f32, f32, f32)], pointer: (f32, f32)) -> bool {
    rects.iter().copied().any(|rect| rect_contains(rect, pointer))
}

const PICKER_WIDTH: f32 = 200.0;
const PICKER_HEIGHT: f32 = 30.0;
const PICKER_GAP: f32 = 4.0;
const PICKER_SAFE_INSET: f32 = 8.0;
const PICKER_CELL_COUNT: usize = 6;
/// Merged hover-zone corridor: the 4px gap between the react button and the
/// picker shell extended 2px into each side (8px total).
const PICKER_BRIDGE: f32 = 8.0;

/// The react button, the full picker panel shell (incl. the 4px gaps between
/// its six cells) and the corridor connecting them form one hover zone.
/// The corridor runs between the nearest horizontal edges of the two rects:
/// y covers that gap plus 2px overlap into each side, x is [picker.x, react.right],
/// and it covers both "picker below" and "picker flipped above" placements.
fn picker_zone_contains(
    react: (f32, f32, f32, f32),
    picker: (f32, f32, f32, f32),
    pointer: (f32, f32),
) -> bool {
    if rect_contains(react, pointer) || rect_contains(picker, pointer) {
        return true;
    }
    let x0 = picker.0;
    let x1 = react.0 + react.2;
    if x1 <= x0 || pointer.0 < x0 || pointer.0 >= x1 {
        return false;
    }
    let slop = (PICKER_BRIDGE - PICKER_GAP) / 2.0;
    let react_bottom = react.1 + react.3;
    let picker_bottom = picker.1 + picker.3;
    let (y0, y1) = if picker.1 >= react_bottom {
        (react_bottom - slop, picker.1 + slop)
    } else if picker_bottom <= react.1 {
        (picker_bottom - slop, react.1 + slop)
    } else {
        return false;
    };
    pointer.1 >= y0 && pointer.1 < y1
}

fn picker_button_theme(mut theme: cpui::Theme) -> cpui::Theme {
    theme.control_height = PICKER_HEIGHT;
    theme.font_size = 17.0;
    // Native Medium buttons use spacing * 1.75 on both sides and center()
    // on both axes. Zero padding preserves their full centered content box.
    theme.spacing = 0.0;
    theme
}

fn picker_cell_width(width: f32) -> f32 {
    (width - PICKER_GAP * (PICKER_CELL_COUNT - 1) as f32) / PICKER_CELL_COUNT as f32
}

// Retained body viewport intersected with the animated card and window.
// Missing/empty geometry must hide overlays rather than fall back to header space.
fn overlay_body_bounds(
    (cx, cy, cw, ch): (f32, f32, f32, f32),
    (hx, hy, hw, hh): (f32, f32, f32, f32),
    (vw, vh): (f32, f32),
) -> Option<(f32, f32, f32, f32)> {
    let x = cx.max(hx).max(0.0);
    let y = cy.max(hy).max(0.0);
    let right = (cx + cw).min(hx + hw).min(vw);
    let bottom = (cy + ch).min(hy + hh).min(vh);
    (right > x && bottom > y).then_some((x, y, right - x, bottom - y))
}

// Measurement-only passes must use the same valid row snapshot as ownership.
// A real nonzero measurement always wins, including a newly occluded anchor.
fn retained_row_rect(
    measured: (f32, f32, f32, f32),
    retained: Option<(f32, f32, f32, f32)>,
) -> (f32, f32, f32, f32) {
    if measured.2 > 0.0 && measured.3 > 0.0 { measured }
    else { retained.unwrap_or(measured) }
}

fn first_line_visible(
    (x, y, w, h): (f32, f32, f32, f32),
    (bx, by, bw, bh): (f32, f32, f32, f32),
) -> bool {
    w > 0.0 && h > 0.0 && x < bx + bw && x + w > bx
        && y >= by && y + h.min(MESSAGE_LINE_HEIGHT) <= by + bh
}

// Keep a partly occluded first line suppressed (law 18). Once it has scrolled
// away entirely, a long message can anchor to a complete line still in BODY.
// This is overlay-only geometry: retained rows and native scroll layout stay raw.
fn message_overlay_anchor(
    row: (f32, f32, f32, f32),
    body: (f32, f32, f32, f32),
) -> Option<(f32, f32, f32, f32)> {
    if first_line_visible(row, body) { return Some(row); }
    if row.2 <= 0.0 || row.3 <= 0.0
        || row.1 + row.3.min(MESSAGE_LINE_HEIGHT) > body.1 {
        return None;
    }
    let x = row.0.max(body.0);
    let y = row.1.max(body.1);
    let right = (row.0 + row.2).min(body.0 + body.2);
    let bottom = (row.1 + row.3).min(body.1 + body.3);
    (right > x && bottom - y >= MESSAGE_LINE_HEIGHT)
        .then_some((x, y, right - x, bottom - y))
}

fn action_overlay_rect(
    row: (f32, f32, f32, f32),
    action_top: f32,
    width: f32,
    height: f32,
    body: (f32, f32, f32, f32),
) -> Option<(f32, f32, f32, f32)> {
    if !first_line_visible(row, body) || width > body.2 || height > body.3 {
        return None;
    }
    let (x, y) = clamp_overlay_position(row.0 + row.2 - width, row.1 + action_top, width, height, body);
    Some((x, y, width, height))
}

// Prefer clear space above/below the anchor. In a short body, law 19 permits
// temporary text overlap, but never header overlap or growth of the body.
fn picker_overlay_rect(
    (rx, ry, rw, rh): (f32, f32, f32, f32),
    action_top: f32,
    action_width: f32,
    (cx, cy, cw, ch): (f32, f32, f32, f32),
    (vw, vh): (f32, f32),
) -> Option<(f32, f32, f32, f32)> {
    let body_top = cy.max(0.0);
    let body_bottom = (cy + ch).min(vh);
    let body_left = cx.max(0.0);
    let body_right = (cx + cw).min(vw);
    // Production also checks horizontal anchor visibility before painting.
    // Keep off-edge rows horizontally clampable, but never rescue an anchor
    // whose first line has scrolled above the body/header boundary.
    if rw <= 0.0 || rh <= 0.0 || ry < body_top
        || ry + rh.min(MESSAGE_LINE_HEIGHT) > body_bottom {
        return None;
    }
    let left = body_left + PICKER_SAFE_INSET;
    let right = body_right - PICKER_SAFE_INSET;
    // Keep the normal inset when possible; body40 needs 5px rather than 8px
    // on each side of a 30px picker. The body itself never changes size.
    let vertical_inset = ((body_bottom - body_top - PICKER_HEIGHT) / 2.0)
        .clamp(0.0, PICKER_SAFE_INSET);
    let top = body_top + vertical_inset;
    let bottom = body_bottom - vertical_inset;
    let width = PICKER_WIDTH.min(right - left);
    // Below 24px per icon, hide explicitly rather than clip the six glyphs.
    if picker_cell_width(width) < 24.0 || bottom - top < PICKER_HEIGHT || rw <= 0.0 || rh <= 0.0 {
        return None;
    }
    let x = (rx + rw - action_width).clamp(left, right - width);
    // Clear the FULL message, plus its protruding action target, on either side.
    let below = (ry + rh).max(ry + action_top + CONTROL_HOVER_SIZE) + PICKER_GAP;
    let above = ry.min(ry + action_top) - PICKER_HEIGHT - PICKER_GAP;
    let y = if below >= top && below + PICKER_HEIGHT <= bottom {
        below
    } else if above >= top && above + PICKER_HEIGHT <= bottom {
        above
    } else {
        // Tooltip-like overlap is preferable to dropping the picker on short
        // cards. Clamp strictly to BODY; never borrow space from the header.
        below.clamp(top, bottom - PICKER_HEIGHT)
    };
    Some((x, y, width, PICKER_HEIGHT))
}

fn clamp_overlay_position(
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    (bx, by, bw, bh): (f32, f32, f32, f32),
) -> (f32, f32) {
    let max_x = (bx + bw - w).max(bx);
    let max_y = (by + bh - h).max(by);
    (x.clamp(bx, max_x), y.clamp(by, max_y))
}

fn message_row_hovered(
    (x, y, w, h): (f32, f32, f32, f32),
    pointer: Option<(f32, f32)>,
    can_reply: bool,
) -> bool {
    pointer.is_some_and(|(px, py)| {
        let in_row = px >= x && px < x + w && py >= y && py < y + h;
        // The 40px action target is anchored to the first text line, not
        // the centre/bottom of a wrapped message. Ownership is resolved
        // across rows by message_hover_owner before controls are rendered.
        let in_actions = can_reply
            && px >= (x + w - (CONTROL_HOVER_SIZE * 2.0 + 2.0)).max(x)
            && px < x + w
            && py >= y - HISTORY_ACTION_EDGE
            && py < y - HISTORY_ACTION_EDGE + CONTROL_HOVER_SIZE;
        in_row || in_actions
    })
}

/// Locked text interiors take precedence over neighbouring controls; otherwise
/// retained action hits precede text, then the nearest first-line action anchor.
/// Retain the current owner only on an exact distance tie; stable index order
/// breaks initial ties independently of HashMap order.
fn message_hover_owner(
    rows: &[(usize, (f32, f32, f32, f32), bool, bool)],
    pointer: Option<(f32, f32)>,
    current: Option<usize>,
) -> Option<usize> {
    let pointer = pointer?;
    rows.iter()
        .filter(|(_, rect, can_reply, overlay_hit)| {
            message_row_hovered(*rect, Some(pointer), *can_reply) || (*can_reply && *overlay_hit)
        })
        .min_by(|a, b| {
            let in_a = rect_contains(a.1, pointer);
            let in_b = rect_contains(b.1, pointer);
            // An explicitly locked row owns its text interior: adjacent
            // controls must not be borrowed into a forbidden message. On an
            // allowed neighbour, actual retained action pixels keep ownership.
            (in_b && !b.2).cmp(&(in_a && !a.2))
                .then_with(|| (b.2 && b.3).cmp(&(a.2 && a.3)))
                .then_with(|| in_b.cmp(&in_a))
                .then_with(|| {
                    let da = (pointer.1 - (a.1.1 + MESSAGE_LINE_HEIGHT / 2.0)).abs();
                    let db = (pointer.1 - (b.1.1 + MESSAGE_LINE_HEIGHT / 2.0)).abs();
                    da.total_cmp(&db)
                })
                .then_with(|| (current == Some(b.0)).cmp(&(current == Some(a.0))))
                .then_with(|| a.0.cmp(&b.0))
        })
        .map(|row| row.0)
}

fn animated_control_size(
    ui: &mut Ui<'_>,
    hover: &HashMap<(u64, usize, u8), bool>,
    key: (u64, usize, u8),
    kind: &'static str,
) -> f32 {
    let target = if hover.get(&key).copied().unwrap_or(false) {
        1.0
    } else {
        0.0
    };
    let progress = ui.animate_with(
        ("toast-control-grow", kind, key),
        target,
        cpui::Motion::new(0.18).ease_out(),
    );
    CONTROL_REST_SIZE + (CONTROL_HOVER_SIZE - CONTROL_REST_SIZE) * progress
}

fn grow_icon_button(
    ui: &mut Ui<'_>,
    hover: &mut HashMap<(u64, usize, u8), bool>,
    key: (u64, usize, u8),
    label: &str,
    primary: bool,
    disabled: bool,
) -> (bool, (f32, f32, f32, f32)) {
    let size = animated_control_size(ui, hover, key, "icon");
    let mut theme = ui.theme();
    theme.control_height_sm = size;
    theme.font_size_sm = 17.0;
    theme.spacing = 0.0;
    let resp = ui.with_theme(theme, |ui| {
        let button = ui.button(label).small().w(size).disabled(disabled);
        if primary {
            button.primary().response()
        } else {
            button.ghost().response()
        }
    });
    // Fixed action/header slots keep the button's centre stable as it grows.
    // Use its actual hit rect: vertical slop can hover the header or another
    // message's react button and start an unrelated picker dwell.
    let rect = resp.rect();
    // Measure passes report a zero rect for the button; they must not
    // clobber the hover state the dwell timer reads, so only a real
    // laid-out rect updates it.
    if rect.w > 0.0 && rect.h > 0.0 {
        let hovered = !disabled && ui.pointer().is_some_and(|(px, py)| {
            px >= rect.x
                && px < rect.x + rect.w
                && py >= rect.y
                && py < rect.y + rect.h
        });
        if hover.insert(key, hovered).unwrap_or(false) != hovered {
            ui.request_repaint();
        }
    }
    let hit_rect = (rect.x, rect.y, rect.w, rect.h);
    (resp.clicked(), hit_rect)
}

/// Lock/block glyph on a toast header (16x16 logical, vector anti-aliased,
/// stroke 1.6 round caps/joins). Not a button: no focus, no click handler;
/// hover paints the cell background and shows the existing CPUI tooltip
/// (float layer overlay, never participates in layout).
fn lock_badge_ui(ui: &mut Ui<'_>, kind: toast_lock::LockIcon, tooltip: &str) {
    use cpui::{LineCap, LineJoin, Path, Rect, StrokeStyle};
    let color = Color::hex(kind.color());
    let size = toast_lock::ICON_SIZE;
    let stroke_width = toast_lock::ICON_STROKE;
    let response = ui.canvas(size, size).paint(|p| {
        if p.response().hovered() {
            p.rounded(
                Rect::new(0.0, 0.0, size, size),
                toast_lock::HOVER_CELL_RADIUS,
                Color::hex(toast_lock::HOVER_CELL_BG),
            );
        }
        let stroke = || {
            StrokeStyle::new(stroke_width)
                .cap(LineCap::Round)
                .join(LineJoin::Round)
        };
        match kind {
            toast_lock::LockIcon::GroupLocked => {
                // Arched shackle above the rounded lock body.
                let mut shackle = Path::new();
                shackle
                    .move_to(5.0, 7.0)
                    .line_to(5.0, 5.2)
                    .cubic_to(5.0, 3.2, 11.0, 3.2, 11.0, 5.2)
                    .line_to(11.0, 7.0);
                p.stroke_path(&shackle, stroke(), color);
                let mut body = Path::new();
                body.move_to(5.6, 7.0)
                    .line_to(10.4, 7.0)
                    .quad_to(12.0, 7.0, 12.0, 8.6)
                    .line_to(12.0, 11.4)
                    .quad_to(12.0, 13.0, 10.4, 13.0)
                    .line_to(5.6, 13.0)
                    .quad_to(4.0, 13.0, 4.0, 11.4)
                    .line_to(4.0, 8.6)
                    .quad_to(4.0, 7.0, 5.6, 7.0)
                    .close();
                p.stroke_path(&body, stroke(), color);
                // Keyhole: round head with a short stem, same colour.
                p.line((8.0, 10.0), (8.0, 10.9), 1.8, color);
            }
            toast_lock::LockIcon::CounterpartBlocked => {
                p.circle((8.0, 8.0), 6.0, stroke_width, color);
                // Slash runs top-left -> bottom-right.
                p.line((4.0, 4.0), (12.0, 12.0), stroke_width, color);
            }
        }
    });
    ui.tooltip_with(&response, tooltip)
        .delay(Duration::from_millis(toast_lock::TOOLTIP_DELAY_MS));
}

fn header_metadata(ui: &mut Ui<'_>, text: &str) {
    let theme = ui.theme();
    let font = cpui::Font::ui(theme.font_size * theme.text_scale);
    // ceil() already leaves sub-pixel slack. At narrow popup widths the header
    // budget (title ellipsis 12 + two metadata labels + four 20px controls +
    // gaps) otherwise overflows the row and pushes ✕ past the card: the extra
    // +1 per label cost 2px at width 190.
    let width = ui.font_system().measure(font, text).ceil();
    ui.text(text).muted().w(width).truncate();
}

/// Nút phóng trên header thẻ toast (SPEC §1): icon vector expand 16×16 trong
/// cell 22×22, focus được, hover/pressed overlay như nút ghost hiện có, mờ
/// theo thẻ faded (dimmed), tooltip "Mở cửa sổ chat". Không đổi kích thước
/// header/wrap; click thẻ vẫn = đọc.
fn expand_button_dimmed(ui: &mut Ui<'_>, dimmed: bool, disabled: bool) -> bool {
    let size = crate::chatwindow_cpui::EXPAND_CELL;
    let response = ui
        .canvas(size, size)
        .focusable()
        .rounded(6)
        .aria_label(chatwindow::EXPAND_TOOLTIP)
        .paint(|p| {
            let r = p.response();
            let (hovered, pressed, focused) = (r.hovered(), r.pressed(), r.focused());
            crate::chatwindow_cpui::draw_expand_button(
                p,
                cpui::Rect::new(0.0, 0.0, size, size),
                dimmed,
                hovered && !disabled,
                pressed && !disabled,
                focused,
            );
        });
    if disabled {
        return false;
    }
    let clicked = response.clicked();
    ui.tooltip_with(&response, chatwindow::EXPAND_TOOLTIP)
        .delay(Duration::from_millis(toast_lock::TOOLTIP_DELAY_MS));
    clicked
}

fn header_button(
    ui: &mut Ui<'_>,
    label: &str,
    icon: cpui::IconName,
    active: bool,
    disabled: bool,
) -> bool {
    header_button_dimmed(ui, label, icon, active, disabled, false)
}

fn header_button_dimmed(
    ui: &mut Ui<'_>,
    label: &str,
    icon: cpui::IconName,
    active: bool,
    disabled: bool,
    dimmed: bool,
) -> bool {
    let mut theme = ui.theme();
    theme.control_height_sm = theme.control_height_sm.min(26.0);
    // CPUI requires a tooltip on icon_only. Use a square, labelled ghost
    // button with zero spacing so the close glyph stays centred without one.
    if icon == cpui::IconName::Close {
        theme.spacing = 0.0;
        return ui.with_theme(theme, |ui| {
            ui.button("").small().w(theme.control_height_sm).ghost().icon(icon)
                .aria_label(label).disabled(disabled).clicked()
        });
    }
    ui.with_theme(theme, |ui| {
        let button = ui.button(label).small().icon(icon).icon_only().disabled(disabled);
        // Active header icons are solid primary buttons; on a dimmed card
        // they must fade like the rest (ghost: no solid fill at rest).
        let button = if active && !dimmed { button.primary() } else { button.ghost() };
        button.tooltip(label).clicked()
    })
}

fn filter_button(ui: &mut Ui<'_>, active: bool) -> bool {
    filter_button_dimmed(ui, active, false)
}

fn filter_button_dimmed(ui: &mut Ui<'_>, active: bool, dimmed: bool) -> bool {
    let (label, icon) = if active {
        ("Tắt lọc", cpui::IconName::BellOff)
    } else {
        ("Bật lọc", cpui::IconName::Bell)
    };
    header_button_dimmed(ui, label, icon, active, false, dimmed)
}

fn loading_glyph(elapsed: Duration, motion: bool) -> &'static str {
    const FRAMES: [&str; 4] = ["◴", "◷", "◶", "◵"];
    FRAMES[if motion {
        (elapsed.as_millis() / 100 % 4) as usize
    } else {
        0
    }]
}

fn loading_icon(ui: &mut Ui<'_>, elapsed: Duration, motion: bool) {
    // The 40px action overlay centers this box on the first 22px text line.
    // A 30px box puts its top-aligned glyph 4px above that line.
    let line_height = MESSAGE_LINE_HEIGHT / ui.theme().text_scale;
    ui.column().w(30.0).h(MESSAGE_LINE_HEIGHT).children(|ui| {
        ui.text(loading_glyph(elapsed, motion)).line_height(line_height).muted();
    });
    if motion {
        ui.request_repaint_after(Duration::from_millis(100));
    }
}

#[cfg(test)]
mod tests {
    include!("app/img_c_tests.rs");
    include!("app/imgview_a_tests.rs");
    include!("app/tests.rs");
    include!("app/file_b_tests.rs");
    include!("app/rd_a_tests.rs");
    include!("app/rd_b_tests.rs");
    #[cfg(not(windows))]
    include!("app/headless_tests.rs");
    include!("app/drag_b_tests.rs");
}

// ---------------------------------------------------------------------------
// Entry point.

// Keep updater cleanup failures independent of connection/tray status.
fn startup_statuses(
    cleanup_error: Option<&str>,
    tray_error: Option<&str>,
    tray_hint: impl FnOnce() -> String,
) -> (String, String) {
    let status = match tray_error {
        Some(e) => format!(
            "App vẫn chạy nhưng không có biểu tượng khay ({}). {}",
            e,
            tray_hint()
        ),
        None => "Chưa kết nối. Token cần data.read + data.events + zalo.act.".to_string(),
    };
    let update_status = cleanup_error
        .map(|e| format!("Không thể dọn bản cập nhật cũ: {e}"))
        .unwrap_or_else(|| "Chưa kiểm tra cập nhật".to_string());
    (status, update_status)
}

pub fn run() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let demo = args.iter().any(|a| a == "--demo");
    let tray_mode = args.iter().any(|a| a == "--tray");
    if args.iter().any(|a| a == "--update-restart") {
        // The updater launches the replacement before this process releases
        // the single-instance mutex. Give the old UI/event loop time to exit.
        std::thread::sleep(std::time::Duration::from_secs(1));
    }

    // Acquire before starting any windows, tray or sessions. Keep retries for
    // updater replacements, which are launched before the previous owner exits.
    let restarting = args.iter().any(|a| a == "--update-restart");
    let mut instance = None;
    for attempt in 0..=40 {
        match cpui_desktop::SingleInstance::acquire("com.deeix.zalo-toast") {
            Ok(cpui_desktop::Acquired::Held(owner)) => { instance = Some(owner); break; }
            Ok(cpui_desktop::Acquired::Forwarded) if !restarting => return,
            Ok(cpui_desktop::Acquired::Forwarded) => {}
            Err(error) => {
                if !restarting || attempt == 40 {
                    eprintln!("Single-instance acquisition failed: {error}");
                    return;
                }
            }
        }
        if attempt < 40 { std::thread::sleep(Duration::from_millis(250)); }
    }
    if instance.is_none() { return; }

    let bus = Arc::new(Bus::new());
    let conn: ConnSlot = Arc::new(Mutex::new(None));
    let popup_mgr = build_manager(&bus, &conn);
    // Snooze-wake ticker: while the popup is open, its own
    // repaint clock catches a snooze lapsing — but tray-only
    // (every window closed) nothing repaints, so a lapsed snooze
    // would stay hidden until unrelated traffic happened to wake
    // the UI. This thread watches the manager's wake schedule
    // and pokes the bus the moment a lapse comes due; the normal
    // update pass then reopens the popup if the alert is back.
    {
        let tick_bus = bus.clone();
        let tick_mgr = popup_mgr.clone();
        std::thread::spawn(move || {
            let mut pushed_wake: Option<i64> = None;
            loop {
                std::thread::sleep(Duration::from_secs(1));
                let now = wall_now_ms();
                match tick_mgr.alert_wake_ms(now) {
                    Some(wake) if wake <= now && pushed_wake != Some(wake) => {
                        pushed_wake = Some(wake);
                        tick_bus.push(AppMsg::PopupChanged);
                    }
                    Some(_) => {}
                    None => pushed_wake = None,
                }
            }
        });
    }
    let cleanup_error = update::cleanup_previous_install()
        .err()
        .map(|e| e.to_string());

    let tray_result = tray::start(bus.clone(), ConnState::Off);
    let (tray_ready, tray_error) = match &tray_result {
        Ok(_) => (true, None),
        Err(e) => (false, Some(e.clone())),
    };

    let (status, update_status) =
        startup_statuses(cleanup_error.as_deref(), tray_error.as_deref(), tray_hint);

    let env_path = std::env::current_exe()
        .ok()
        .and_then(|exe| settings::path_for_executable(&exe));
    let (image_prefs, image_prefs_error) = env_path.as_deref().map(ImagePrefs::load)
        .unwrap_or_else(|| (ImagePrefs::default(), Some("Không xác định được đường dẫn .env để lưu tùy chọn ảnh.".into())));
    let (filter_prefs, filter_prefs_error) = env_path.as_deref().map(ImagePrefs::load_filters)
        .unwrap_or_else(|| (ImagePrefs::default(), Some("Không xác định được đường dẫn .env để lưu toast-filters.json.".into())));
    let mut app = NotifyApp {
        bus,
        desktop_tray: tray_result.ok(),
        contacts: Arc::default(),
        contacts_view: Default::default(),
        contacts_bubble_view: Default::default(),
        contacts_panel_state: Default::default(),
        contacts_state: Default::default(),
        contacts_state_path: crate::contacts_persist::default_state_path(),
        contacts_slide: Default::default(),
        contacts_motion_enabled: true,
        contacts_deferred_window: None,
        contacts_pointer_seen: false,
        contacts_leave_since: None,
        contacts_open_check: false,
        instance,
        shortcuts: None,
        notifications_enabled: true,
        popup_mgr,
        conn,
        session: None,
        epoch: 0,
        interaction_queries: HashMap::new(),
        node_url: "http://127.0.0.1:8790".to_string(),
        node_metadata: Default::default(),
        token: String::new(),
        account: String::new(),
        thread: String::new(),
        trust_http: false,
        reaction_pickers: HashMap::new(),
        composer_open: HashSet::new(),
        composer_overlay_rects: HashMap::new(),
        message_rows: HashMap::new(),
        action_overlay_rects: HashMap::new(),
        picker_overlay_rects: HashMap::new(),
        react_button_rects: HashMap::new(),
        picker_panel_rects: HashMap::new(),
        picker_card_rects: HashMap::new(),
        history_viewports: HashMap::new(),
        react_hover_since: HashMap::new(),
        picker_hover: HashMap::new(),
        picker_left_at: HashMap::new(),
        hover_row: None,
        press_frozen_row: None,
        press_held: false,
        press_active: false,
        frame_hover_row: None,
        body_press: None,
        pending_body_expand: None,
        react_hover_lost: HashMap::new(),
        control_hover: HashMap::new(),
        monitor: String::new(),
        window_positions: Default::default(),
        window_monitor: String::new(),
        bubble_positions: Default::default(),
        chat_history: Arc::new(ChatHistory::new()),
        chat_windows: ChatWindows::new(),
        chat_positions: ChatPositions::default(),
        chat_views: HashMap::new(),
        chat_rects: HashMap::new(),
        chat_can_reply: Mutex::new(HashMap::new()),
        chat_last_msg: Mutex::new(HashMap::new()),
        chat_store: crate::chat_persist::ChatStore::default_root()
            .map(crate::chat_persist::ChatStore::new),
        chat_save_local: Default::default(),
        chat_stats: Mutex::new(HashMap::new()),
        chat_confirm_delete: HashSet::new(),
        bubble_tip_open: false,
        bubble_tip_want: false,
        bubble_hover_since: None,
        main_last_rect: None,
        auto_connect: false,
        auto_connect_epoch: None,
        env_path,
        worker: None,
        filter_prefs,
        filter_prefs_error,
        image_prefs,
        image_prefs_error,
        image_toggle_rects: HashMap::new(),
        earlier_image_rects: HashMap::new(),
        file_toggle_rects: HashMap::new(),
        file_downloads: FileDownloads::default(),
        settings_status: String::new(),
        status,
        health: None,
        conn_tracker: ConnectionTracker::new(),
        node_outcome: None,
        node_checked_at_ms: None,
        detail_open: false,
        rechecking: false,
        recheck_error: None,
        login_panel: None,
        update_status,
        pending_update: None,
        editors: HashMap::new(),
        popup_open: false,
        popup_ready: false,
        alert_hovered: false,
        alert_hover_in: None,
        alert_hover_out: None,
        toasts: ToastStack::default(),
        popup_size: (0.0, 0.0),
        popup_pos: (0.0, 0.0),
        started: false,
        want_quit: false,
        tray_ready,
        demo_on_start: demo,
        tray_mode,
        changelog_seen: String::new(),
        changelog_auto_done: false,
        changelog_scroll_pending: false,
        changelog_scroll_frames: 0,
    };
    app.load_startup_settings();
    match cpui_desktop::GlobalShortcuts::new("com.deeix.zalo-toast") {
        Ok(shortcuts) => {
            for (keys, description) in [("ctrl-shift-space", "Mở Zalo Toast"), ("ctrl-shift-m", "Bật/tắt thông báo tin nhắn")] {
                if let Some(shortcut) = cpui::Shortcut::parse(keys) {
                    if let Err(error) = shortcuts.register(shortcut, description) {
                        app.bus.push(AppMsg::StatusLine(format!("Không đăng ký được {keys}: {error}")));
                    }
                }
            }
            app.shortcuts = Some(shortcuts);
        }
        Err(error) => app.bus.push(AppMsg::StatusLine(format!("Phím tắt không khả dụng: {error}"))),
    }
    let startup_options = app.main_window_options();
    let _ = cpui::run_in_background(startup_options, app);
    // Normal return lets CPUI drop desktop handles and their native workers.
}

/// Why the tray may have been denied, mirroring the Go build's hint:
/// executables launched below Medium integrity (e.g. from a D:
/// drive on the owner's machine) cannot register with the shell.
fn tray_hint() -> String {
    match winutil::integrity_rid() {
        Some(rid) if rid < 8192 => "Tiến trình đang chạy dưới mức Medium integrity — hãy chạy bản đã triển khai ở %LOCALAPPDATA%\\ZaloToast\\ZaloToast.exe (ổ C:) thay vì chạy từ ổ D:.".to_string(),
        _ => "Kiểm tra lại Explorer/session đăng nhập hiện tại.".to_string(),
    }
}
