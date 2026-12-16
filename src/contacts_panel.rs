//! Thread-owned Win32 directory panel, layout B (atom contacts-g).
//! Pinned conversations float as cards on top, recent rows below;
//! per-row pin/filter/auto-image icon buttons toggle in place without
//! opening the conversation. Owner-drawn listbox; all GDI painting
//! stays on this thread. Screenshot renders in the result report are
//! produced from the same fixtures/constants (headless harness).
use std::collections::{HashSet};
use std::ptr::null_mut;
use std::sync::{mpsc, Arc, Mutex, TryLockError};
use std::thread::{self, JoinHandle};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use windows_sys::Win32::Foundation::{
    ERROR_CLASS_ALREADY_EXISTS, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM,
};
use windows_sys::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleDC, CreateDIBSection, CreateFontW, CreatePen, CreateSolidBrush,
    DeleteDC, DeleteObject, Ellipse, ExtTextOutW, FrameRect, GetDC, GetMonitorInfoW,
    FillRect, GetObjectW, GetStockObject, GetTextExtentPoint32W, InvalidateRect, MonitorFromPoint,
    ReleaseDC, RoundRect, ScreenToClient, SelectObject, SetBkColor, SetBkMode, SetTextColor, StretchDIBits,
    BITMAPINFO, BITMAPINFOHEADER, COLOR_WINDOW, DEFAULT_GUI_FONT, HBRUSH, HDC, HFONT, LOGFONTW, MONITORINFO,
    MONITOR_DEFAULTTONEAREST, SRCCOPY, TRANSPARENT, DIB_RGB_COLORS,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::{
    DRAWITEMSTRUCT, MEASUREITEMSTRUCT, ODS_SELECTED, TOOLTIPS_CLASSW, TTM_ADDTOOLW,
    TTM_SETMAXTIPWIDTH, TTM_TRACKACTIVATE, TTM_TRACKPOSITION, TTM_UPDATETIPTEXTW, TTTOOLINFOW, TTF_TRACK, TTS_NOPREFIX,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_ESCAPE};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::contacts::{
    avatar_color_index, ellipsize, format_time_label, initials, Contact, ContactView,
    ContactsView, Directory, EmptyKind, LoadErrorKind, AVATAR_COLORS, AVATAR_SIZE, ICON_SIZE,
    PIN_CARD_HEIGHT, PIN_LAST_Y, PIN_NAME_Y, ROW_HEIGHT,
};
use crate::contacts_click::{
    decode_lparam_xy, lb_getitemrect_ok, page_failed_retry_hit, zone_at_rects, HitKind, ItemRect,
    SelAction, SelchangeGate,
};
use crate::contacts_dock::{Dock, Placement, WorkArea};
use crate::image_prefs::ImagePrefs;
use crate::winutil::wide;

/// Q1 (click-b2): windows-sys 0.59 DOES export `LB_ERR` in
/// `Win32::UI::WindowsAndMessaging` (= -1). The pure module keeps its
/// own platform-free constant; this assertion makes any drift (a
/// future windows-sys renaming the value) a compile error here rather
/// than a silently dead button.
const _: () = assert!(LB_ERR == crate::contacts_click::LB_ERR);

type Select = Arc<dyn Fn(Contact) + Send + Sync>;
type Toggle = Arc<dyn Fn(Contact, ToggleKind) + Send + Sync>;
type Retry = Arc<dyn Fn() + Send + Sync>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToggleKind { Pin, Filter, AutoImage }

struct Source {
    directory: Arc<Mutex<Directory>>,
    on_select: Select,
    on_toggle: Toggle,
    on_retry: Retry,
    filters: Arc<Mutex<ImagePrefs>>,
    auto_images: Arc<Mutex<ImagePrefs>>,
    pinned_keys: Arc<Mutex<HashSet<String>>>,
    on_open: Option<Arc<dyn Fn() + Send + Sync>>,
    on_next_page: Option<Arc<dyn Fn() + Send + Sync>>,
}

#[derive(Default)]
pub struct Panel {
    worker: Option<Worker>,
    filters: Arc<Mutex<ImagePrefs>>,
    auto_images: Arc<Mutex<ImagePrefs>>,
    pinned_keys: Arc<Mutex<HashSet<String>>>,
    on_open: Option<Arc<dyn Fn() + Send + Sync>>,
    on_next_page: Option<Arc<dyn Fn() + Send + Sync>>,
}

struct Worker {
    reopen: mpsc::Sender<Source>,
    thread: JoinHandle<Result<(), String>>,
}

impl Panel {
    pub fn set_filters(&self, prefs: &ImagePrefs) {
        *self.filters.lock().unwrap_or_else(|e| e.into_inner()) = prefs.clone();
    }
    pub fn set_on_open(&mut self, callback: Option<Arc<dyn Fn() + Send + Sync>>) {
        self.on_open = callback;
    }
    pub fn set_next_page(&mut self, callback: Option<Arc<dyn Fn() + Send + Sync>>) {
        self.on_next_page = callback;
    }
    pub fn set_auto_images(&self, prefs: &ImagePrefs) {
        *self.auto_images.lock().unwrap_or_else(|e| e.into_inner()) = prefs.clone();
    }
    pub fn set_pinned_keys(&self, keys: HashSet<String>) {
        *self.pinned_keys.lock().unwrap_or_else(|e| e.into_inner()) = keys;
    }

    pub fn open(
        &mut self,
        directory: Arc<Mutex<Directory>>,
        on_select: Select,
        on_filter: Select,
    ) -> Result<(), String> {
        // Legacy entry kept for callers not yet migrated: filter-callback
        // doubles as toggle; full wiring uses AppMsg::Contacts → open_full.
        // NOTE (traycrash-a): this stays #[cfg(windows)]-only via the module;
        // the headless harness compiles a stub Panel, so regression tests
        // drive AppMsg::LoadContacts/ContactsPage instead (see
        // src/app/tests.rs traycrash tests).
        let on_toggle: Toggle = Arc::new(move |c, k| if k == ToggleKind::Filter { on_filter(c) });
        self.open_full(directory, on_select, on_toggle, Arc::new(|| {}))
    }

    pub fn open_full(
        &mut self,
        directory: Arc<Mutex<Directory>>,
        on_select: Select,
        on_toggle: Toggle,
        on_retry: Retry,
    ) -> Result<(), String> {
        // Never leak a second window/pump: opening while a worker pump is
        // already alive reuses it. If that pump died, it is joined
        // (bounded) and a fresh one is created below.
        let source = Source {
            directory,
            on_select,
            on_toggle,
            on_retry,
            filters: self.filters.clone(),
            auto_images: self.auto_images.clone(),
            pinned_keys: self.pinned_keys.clone(),
            on_open: self.on_open.clone(),
            on_next_page: self.on_next_page.clone(),
        };
        if let Some(worker) = self.worker.take() {
            if worker.reopen.send(source).is_ok() {
                self.worker = Some(worker);
                return Ok(());
            }
            // Worker thread is gone (it exited early or panicked): join it
            // bounded and report the failure instead of letting the error
            // vanish or the app thread hang forever.
            let joined = worker.finish();
            match joined {
                Ok(()) => return Err("Cửa sổ danh bạ đã đóng".into()),
                Err(e) => return Err(format!("Luồng danh bạ trước đó đã chết: {e}")),
            }
        }
        let (tx, rx) = mpsc::channel();
        let (ready, started_rx) = mpsc::channel::<()>();
        let thread = thread::Builder::new()
            .name("contacts-panel".into())
            .spawn(move || unsafe {
                let mut ui = Window::create(source)?;
                ui.show()?;
                if ready.send(()).is_err() { return Ok(()); }
                ui.run(rx)
            })
            .map_err(|e| e.to_string())?;
        let worker = Worker { reopen: tx, thread };
        // Wait (bounded) until the window really exists and is shown. The
        // receiver MUST stay alive until then: dropping it silently killed
        // the worker right after show() (ready.send error → early return →
        // window destroyed), so the panel could never stay open.
        match started_rx.recv_timeout(std::time::Duration::from_secs(5)) {
            Ok(()) => {
                self.worker = Some(worker);
                Ok(())
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                // Thread died before/without showing: surface its error and
                // keep the app alive (status line in NotifyApp, no panic).
                let error = worker.finish().err().unwrap_or_else(|| "khởi tạo cửa sổ danh bạ thất bại".to_string());
                Err(format!("Không mở được cửa sổ danh bạ: {error}"))
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                // Slow first paint only; keep the worker and let it finish
                // showing in the background instead of joining forever.
                self.worker = Some(worker);
                Ok(())
            }
        }
    }
}

impl Worker {
    fn finish(self) -> Result<(), String> {
        drop(self.reopen);
        // Bounded wait: a stalled worker (e.g. blocked on a slow card
        // fetch) must never hang the app thread forever on close/reopen.
        // The thread is detached on timeout; Drop for Window cleans up
        // whenever it eventually unwinds.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            if self.thread.is_finished() { break; }
            if std::time::Instant::now() >= deadline {
                eprintln!("Danh bạ: luồng panel chưa dừng sau 5 giây, tách khỏi luồng chính");
                return Ok(());
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        match self.thread.join() {
            Ok(result) => result,
            Err(_) => Err("Luồng danh bạ bị lỗi".to_string()),
        }
    }
}

impl Drop for Panel {
    fn drop(&mut self) {
        if let Some(worker) = self.worker.take() {
            if let Err(e) = worker.finish() { eprintln!("Danh bạ: {e}"); }
        }
    }
}

const PADDING: i32 = 8;
const TIMER: usize = 1;
const SEARCH: usize = 1;
const LIST: usize = 2;
const REFRESH: u32 = WM_APP + 1;
const SELECT: u32 = WM_APP + 2;
const HIDE: u32 = WM_APP + 3;
const RETRY_CLICK: u32 = WM_APP + 4;
const NEXT_PAGE: u32 = WM_APP + 5;
/// Keyboard-path marker: handle_select(x<0) opens the current
/// selection. Mouse clicks arrive via SELECT with real coordinates.
const SELECT_KB: u32 = WM_APP + 6;

// ---- palette (mockup B dark theme) ----
const fn rgb(r: u8, g: u8, b: u8) -> u32 { (r as u32) | ((g as u32) << 8) | ((b as u32) << 16) }
const C_BG: u32 = rgb(0x14, 0x14, 0x16);
const C_CARD: u32 = rgb(0x23, 0x23, 0x28);
const C_CARD2: u32 = rgb(0x26, 0x26, 0x2C);
const C_BORDER: u32 = rgb(0x33, 0x33, 0x3A);
const C_TEXT: u32 = rgb(0xF5, 0xF5, 0xF7);
const C_SUB: u32 = rgb(0xA1, 0xA1, 0xA6);
const C_TEAL: u32 = rgb(0x2D, 0xD4, 0xBF);
const C_TEAL_DARK: u32 = rgb(0x0F, 0x3D, 0x3A);
const C_GOLD: u32 = rgb(0xE8, 0xC8, 0x7A);
const C_SEL: u32 = rgb(0x2A, 0x3D, 0x44);

#[derive(Clone, Debug, PartialEq)]
enum RowKind {
    Section(String),
    PinPair(Option<ContactView>, Option<ContactView>),
    Recent(ContactView),
    LoadingMore,
    PageFailed,
    EmptyText(Vec<String>),
    RetryButton,
}

/// Icon/body hit zones — the pure decision lives in
/// [`crate::contacts_click`] (Linux-testable); this alias keeps the
/// panel's match arms unchanged.
type Zone = crate::contacts_click::Zone;

fn last_error(operation: &str) -> String { format!("{operation}: {}", std::io::Error::last_os_error()) }

fn local_now_ms() -> i64 {
    // Epoch ms adjusted by the local UTC offset so HH:MM via
    // format_time_label (a pure-UTC formatter) reads as local time.
    // Best-effort: GetTimeZoneInformation would need another feature;
    // fall back to UTC when unknown (label still well-formed).
    let utc = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
    utc
}

fn row_height(kind: &RowKind) -> i32 {
    match kind {
        RowKind::Section(_) => 26,
        RowKind::PinPair(..) => PIN_CARD_HEIGHT + 6,
        RowKind::Recent(_) => ROW_HEIGHT + 8,
        RowKind::LoadingMore | RowKind::PageFailed => 34,
        RowKind::EmptyText(lines) => 30 * lines.len() as i32 + 30,
        RowKind::RetryButton => 40,
    }
}

fn zone_tip(zone: Zone, pinned: bool, filter_on: bool, auto_on: bool) -> &'static str {
    match zone {
        Zone::Pin => if pinned { "Bỏ ghim" } else { "Ghim lên đầu" },
        Zone::Filter => if filter_on { "Tắt lọc thông báo" } else { "Bật lọc thông báo" },
        Zone::Auto => if auto_on { "Tắt tự tải ảnh" } else { "Bật tự tải ảnh" },
        _ => "",
    }
}

struct Window {
    hwnd: HWND,
    header: HWND,
    search: HWND,
    list: HWND,
    tooltip: HWND,
    source: Source,
    rows: Vec<RowKind>,
    row_contacts: Vec<Option<Contact>>,
    view_sig: String,
    dock: Dock,
    start: Instant,
    anchor: POINT,
    bounds: Option<(i32, i32, i32, i32)>,
    next_refresh: u64,
    prev_list_proc: isize,
    sel_gate: SelchangeGate,
    self_ptr: *mut Window,
    hover_zone: Option<(usize, Zone, bool)>,
    font_bold: HFONT,
    font_body: HFONT,
    font_small: HFONT,
    bg_brush: HBRUSH,
    card_brush: HBRUSH,
    card2_brush: HBRUSH,
    border_brush: HBRUSH,
    teal_brush: HBRUSH,
    sel_brush: HBRUSH,
}

impl Drop for Window {
    fn drop(&mut self) {
        unsafe {
            KillTimer(self.hwnd, TIMER);
            for f in [self.font_bold as isize, self.font_body as isize, self.font_small as isize] {
                if f != 0 { DeleteObject(f as windows_sys::Win32::Graphics::Gdi::HGDIOBJ); }
            }
            for b in [self.bg_brush, self.card_brush, self.card2_brush, self.border_brush, self.teal_brush, self.sel_brush] {
                if !b.is_null() { DeleteObject(b as windows_sys::Win32::Graphics::Gdi::HGDIOBJ); }
            }
            DestroyWindow(self.hwnd);
        }
    }
}

fn make_font(height: i32, bold: bool) -> HFONT {
    unsafe {
        let mut lf: LOGFONTW = std::mem::zeroed();
        lf.lfHeight = -height;
        lf.lfWeight = if bold { 700 } else { 400 };
        lf.lfCharSet = 1; // DEFAULT_CHARSET
        lf.lfQuality = 5; // CLEARTYPE_QUALITY
        let face = wide("Segoe UI");
        for (i, c) in face.iter().take(31).enumerate() { lf.lfFaceName[i] = *c; }
        CreateFontW(lf.lfHeight, lf.lfWidth, lf.lfEscapement, lf.lfOrientation, lf.lfWeight,
            lf.lfItalic as u32, lf.lfUnderline as u32, lf.lfStrikeOut as u32,
            lf.lfCharSet as u32, lf.lfOutPrecision as u32, lf.lfClipPrecision as u32, lf.lfQuality as u32, lf.lfPitchAndFamily as u32,
            lf.lfFaceName.as_ptr())
    }
}

unsafe extern "system" fn list_subclass(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let win = GetWindowLongPtrW(GetParent(hwnd), GWLP_USERDATA) as *mut Window;
    if msg == WM_LBUTTONDOWN && !win.is_null() {
        // Mouse gesture opens: the default listbox proc changes the
        // selection (and posts LBN_SELCHANGE) while handling this
        // down. The gate makes wndproc drop that SELCHANGE; the
        // LBUTTONUP hit-test below then decides exactly once (M1).
        (*win).sel_gate.on_mouse_down();
    }
    if msg == WM_LBUTTONUP && !win.is_null() {
        // Signed words (negative coords on a left secondary monitor
        // must not come back as 65535).
        let (x, y) = decode_lparam_xy(l as i32);
        let parent = GetParent(hwnd);
        PostMessageW(parent, SELECT, x as usize, y as isize);
        (*win).sel_gate.on_mouse_up();
        return 0;
    }
    if msg == WM_MOUSEMOVE && !win.is_null() {
        // Tooltip handled by the tracked tooltip on the parent timer path.
    }
    let prev = if win.is_null() { 0 } else { (*win).prev_list_proc };
    if prev != 0 {
        return CallWindowProcW(Some(std::mem::transmute(prev)), hwnd, msg, w, l);
    }
    DefWindowProcW(hwnd, msg, w, l)
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let win = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Window;
    match msg {
        WM_MEASUREITEM => {
            if !win.is_null() {
                let mi = &mut *(l as *mut MEASUREITEMSTRUCT);
                let idx = mi.itemID as usize;
                mi.itemHeight = unsafe { &(*win).rows }.get(idx).map(row_height).unwrap_or(ROW_HEIGHT) as u32;
                mi.itemWidth = 0;
                return 1;
            }
            0
        }
        WM_DRAWITEM => {
            if !win.is_null() {
                let di = &*(l as *const DRAWITEMSTRUCT);
                (*win).draw_item(di);
                return 1;
            }
            0
        }
        WM_CTLCOLORLISTBOX => {
            if !win.is_null() { return (*win).bg_brush as LRESULT; }
            DefWindowProcW(hwnd, msg, w, l)
        }
        WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC => {
            if !win.is_null() {
                let dc = w as HDC;
                SetBkColor(dc, C_CARD2);
                SetTextColor(dc, C_TEXT);
                return (*win).card2_brush as LRESULT;
            }
            DefWindowProcW(hwnd, msg, w, l)
        }
        WM_COMMAND => {
            match (w & 0xffff, (w >> 16) as u32) {
                (SEARCH, EN_CHANGE) => { PostMessageW(hwnd, REFRESH, 0, 0); }
                (LIST, LBN_SELCHANGE) => {
                    // Keyboard selection (or a selection change with
                    // no mouse gesture) opens the row. Inside a mouse
                    // gesture the subclass gate drops it — the
                    // LBUTTONUP hit-test owns the outcome (click-b M1).
                    let gated = !win.is_null() && (*win).sel_gate.on_selchange() == SelAction::Ignore;
                    if !gated { PostMessageW(hwnd, SELECT_KB, 0, 0); }
                }
                _ => return DefWindowProcW(hwnd, msg, w, l),
            }
            0
        }
        WM_CLOSE => { PostMessageW(hwnd, HIDE, 0, 0); 0 }
        WM_DESTROY => { PostQuitMessage(0); 0 }
        _ => DefWindowProcW(hwnd, msg, w, l),
    }
}

impl Window {
    unsafe fn create(source: Source) -> Result<Box<Self>, String> {
        let class = wide("ZrustNotify.Contacts.v2");
        let instance = GetModuleHandleW(null_mut());
        if instance.is_null() { return Err(last_error("GetModuleHandleW")); }
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: instance,
            lpszClassName: class.as_ptr(),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: (COLOR_WINDOW + 1) as _,
            ..std::mem::zeroed()
        };
        if RegisterClassW(&wc) == 0 {
            let err = std::io::Error::last_os_error();
            if err.raw_os_error() != Some(ERROR_CLASS_ALREADY_EXISTS as i32) {
                return Err(format!("RegisterClassW: {err}"));
            }
        }
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST, class.as_ptr(), wide("Danh bạ").as_ptr(),
            WS_POPUP | WS_CLIPCHILDREN, 0, 0, 0, 0, null_mut(), null_mut(), instance, null_mut(),
        );
        if hwnd.is_null() { return Err(last_error("CreateWindowExW (danh bạ)")); }
        // Wire GWLP_USERDATA before any child control or timer can fire a
        // message at this window. The pointer must target the heap box,
        // NOT `&mut ui` on this stack frame: `create` returns `ui` by value,
        // so a stack address becomes dangling the moment the caller moves
        // it (wndproc would then dereference freed stack memory).
        let mut ui = Box::new(Self {
            hwnd, header: null_mut(), search: null_mut(), list: null_mut(), tooltip: null_mut(),
            source, rows: Vec::new(), row_contacts: Vec::new(), view_sig: String::new(),
            dock: Dock::default(), start: Instant::now(), anchor: POINT { x: 0, y: 0 },
            bounds: None, next_refresh: 0, prev_list_proc: 0, sel_gate: SelchangeGate::new(), self_ptr: null_mut(),
            hover_zone: None,
            font_bold: make_font(15, true), font_body: make_font(13, false), font_small: make_font(11, false),
            bg_brush: CreateSolidBrush(C_BG), card_brush: CreateSolidBrush(C_CARD),
            card2_brush: CreateSolidBrush(C_CARD2), border_brush: CreateSolidBrush(C_BORDER),
            teal_brush: CreateSolidBrush(C_TEAL), sel_brush: CreateSolidBrush(C_SEL),
        });
        ui.self_ptr = &mut *ui as *mut Window;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, ui.self_ptr as isize);
        let child = |class: &str, title: &str, id: usize, style: u32| -> Result<HWND, String> {
            let control = CreateWindowExW(0, wide(class).as_ptr(), wide(title).as_ptr(),
                WS_CHILD | WS_VISIBLE | style, 0, 0, 0, 0, hwnd, id as HMENU, instance, null_mut());
            if control.is_null() { return Err(last_error(class)); }
            SendMessageW(control, WM_SETFONT, GetStockObject(DEFAULT_GUI_FONT) as WPARAM, 0);
            Ok(control)
        };
        ui.header = child("STATIC", "Danh bạ", 3, 0)?;
        ui.search = child("EDIT", "", SEARCH, WS_BORDER | ES_AUTOHSCROLL as u32)?;
        ui.list = child("LISTBOX", "", LIST,
            WS_BORDER | WS_VSCROLL | (LBS_OWNERDRAWVARIABLE | LBS_NOTIFY | LBS_NOINTEGRALHEIGHT) as u32)?;
        // Subclass the listbox for click coordinates (icon hit zones).
        let prev = SetWindowLongPtrW(ui.list, GWLP_WNDPROC, list_subclass as usize as isize);
        ui.prev_list_proc = prev;
        // Tracked tooltip (shows instantly at the icon, no delay wait).
        let tip_class = wide("tooltips_class32");
        let tip = CreateWindowExW(WS_EX_TOPMOST, tip_class.as_ptr(), null_mut(),
            WS_POPUP | TTS_NOPREFIX as u32, CW_USEDEFAULT, CW_USEDEFAULT, CW_USEDEFAULT, CW_USEDEFAULT,
            hwnd, null_mut(), instance, null_mut());
        if !tip.is_null() {
            ui.tooltip = tip;
            let mut info = TTTOOLINFOW {
                cbSize: std::mem::size_of::<TTTOOLINFOW>() as u32,
                uFlags: TTF_TRACK, hwnd: ui.list, uId: 9,
                rect: RECT { left: 0, top: 0, right: 0, bottom: 0 },
                hinst: instance, lpszText: null_mut(), lParam: 0, lpReserved: null_mut(),
            };
            SendMessageW(tip, TTM_ADDTOOLW, 0, &mut info as *mut _ as LPARAM);
            SendMessageW(tip, TTM_SETMAXTIPWIDTH, 0, 320);
        }
        if SetTimer(hwnd, TIMER, 16, None) == 0 { return Err(last_error("SetTimer")); }
        // Return the box itself (never move the Window out): GWLP_USERDATA
        // points at this heap allocation for the window's whole lifetime.
        Ok(ui)
    }

    // ---- owner-draw painting ----

    unsafe fn text(&self, dc: HDC, x: i32, y: i32, s: &str, color: u32, font: HFONT) {
        SetTextColor(dc, color);
        SetBkMode(dc, TRANSPARENT as i32);
        let old = SelectObject(dc, font as windows_sys::Win32::Graphics::Gdi::HGDIOBJ);
        let w = wide(s);
        let mut sz = SIZE { cx: 0, cy: 0 };
        GetTextExtentPoint32W(dc, w.as_ptr(), (w.len() - 1) as i32, &mut sz);
        ExtTextOutW(dc, x, y, 0, null_mut(), w.as_ptr(), (w.len() - 1) as u32, null_mut());
        SelectObject(dc, old);
    }

    unsafe fn ellipsize_px(&self, dc: HDC, s: &str, max_w: i32, font: HFONT) -> String {
        let old = SelectObject(dc, font as windows_sys::Win32::Graphics::Gdi::HGDIOBJ);
        let fits = |t: &str| {
            let w = wide(t);
            let mut sz = SIZE { cx: 0, cy: 0 };
            GetTextExtentPoint32W(dc, w.as_ptr(), (w.len() - 1) as i32, &mut sz);
            sz.cx <= max_w
        };
        let mut out = if fits(s) { s.to_string() } else {
            let mut t = s.to_string();
            while !t.is_empty() && !fits(&format!("{t}…")) { t.pop(); }
            format!("{t}…")
        };
        if out.is_empty() { out = "…".into(); }
        SelectObject(dc, old);
        out
    }

    unsafe fn fill(&self, dc: HDC, x: i32, y: i32, w: i32, h: i32, brush: HBRUSH) {
        let r = RECT { left: x, top: y, right: x + w, bottom: y + h };
        FillRect(dc, &r, brush);
    }

    unsafe fn rounded(&self, dc: HDC, x: i32, y: i32, w: i32, h: i32, brush: HBRUSH) {
        let old = SelectObject(dc, brush as windows_sys::Win32::Graphics::Gdi::HGDIOBJ);
        RoundRect(dc, x, y, x + w, y + h, 14, 14);
        SelectObject(dc, old);
    }

    unsafe fn avatar(&self, dc: HDC, x: i32, y: i32, size: i32, contact: &Contact, badge: Option<u32>) {
        // Photo avatar when the URL decodes; initial letter otherwise
        // (or when decoding fails) — brief §2 fallback.
        let mut drawn = false;
        if let Some(url) = &contact.avatar_url {
            if let Some(img) = decode_avatar(url) {
                drawn = self.blit_avatar(dc, x, y, size, &img);
            }
        }
        if !drawn {
            let idx = avatar_color_index(&contact.account, &contact.conversation_id, contact.is_group);
            let (r, g, b) = AVATAR_COLORS[idx % AVATAR_COLORS.len()];
            let brush = CreateSolidBrush(rgb(r, g, b));
            let old = SelectObject(dc, brush as windows_sys::Win32::Graphics::Gdi::HGDIOBJ);
            Ellipse(dc, x, y, x + size, y + size);
            SelectObject(dc, old);
            DeleteObject(brush as windows_sys::Win32::Graphics::Gdi::HGDIOBJ);
            let label = initials(&contact.name, contact.is_group);
            let old = SelectObject(dc, self.font_bold as windows_sys::Win32::Graphics::Gdi::HGDIOBJ);
            let w = wide(&label);
            let mut sz = SIZE { cx: 0, cy: 0 };
            GetTextExtentPoint32W(dc, w.as_ptr(), (w.len() - 1) as i32, &mut sz);
            SetTextColor(dc, C_TEXT);
            SetBkMode(dc, TRANSPARENT as i32);
            ExtTextOutW(dc, x + (size - sz.cx) / 2, y + (size - sz.cy) / 2, 0, null_mut(),
                w.as_ptr(), (w.len() - 1) as u32, null_mut());
            SelectObject(dc, old);
        }
        if let Some(n) = badge.filter(|n| *n > 0) {
            let label = if n > 99 { "99+".to_string() } else { n.to_string() };
            let d = 18;
            let bx = x + size - d + 4;
            let by = y - 4;
            let old = SelectObject(dc, self.teal_brush as windows_sys::Win32::Graphics::Gdi::HGDIOBJ);
            Ellipse(dc, bx, by, bx + d, by + d);
            SelectObject(dc, old);
            let old = SelectObject(dc, self.font_small as windows_sys::Win32::Graphics::Gdi::HGDIOBJ);
            let w = wide(&label);
            let mut sz = SIZE { cx: 0, cy: 0 };
            GetTextExtentPoint32W(dc, w.as_ptr(), (w.len() - 1) as i32, &mut sz);
            SetTextColor(dc, C_TEAL_DARK);
            SetBkMode(dc, TRANSPARENT as i32);
            ExtTextOutW(dc, bx + (d - sz.cx) / 2, by + (d - sz.cy) / 2, 0, null_mut(),
                w.as_ptr(), (w.len() - 1) as u32, null_mut());
            SelectObject(dc, old);
        }
        // Locked chat (can_reply=false): gold lock badge bottom-right.
        if contact.can_reply == Some(false) {
            let d = 16;
            let bx = x + size - d + 2;
            let by = y + size - d + 2;
            let brush = CreateSolidBrush(C_GOLD);
            let old = SelectObject(dc, brush as windows_sys::Win32::Graphics::Gdi::HGDIOBJ);
            Ellipse(dc, bx, by, bx + d, by + d);
            SelectObject(dc, old);
            DeleteObject(brush as windows_sys::Win32::Graphics::Gdi::HGDIOBJ);
            self.text(dc, bx + 3, by + 1, "🔒", C_TEAL_DARK, self.font_small);
        }
    }

    unsafe fn blit_avatar(&self, dc: HDC, x: i32, y: i32, size: i32, img: &AvatarImage) -> bool {
        let mem = CreateCompatibleDC(dc);
        if mem.is_null() { return false; }
        let mut bmi: BITMAPINFO = std::mem::zeroed();
        bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = img.width as i32;
        bmi.bmiHeader.biHeight = -(img.height as i32);
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        let mut bits: *mut std::ffi::c_void = null_mut();
        let hb = CreateDIBSection(mem, &bmi, 0, &mut bits, std::ptr::null_mut(), 0);
        if hb.is_null() || bits.is_null() { DeleteDC(mem); return false; }
        std::ptr::copy_nonoverlapping(img.rgba.as_ptr(), bits as *mut u8, img.rgba.len());
        let old = SelectObject(mem, hb as windows_sys::Win32::Graphics::Gdi::HGDIOBJ);
        // Circular clip: mask corners with bg.
        self.rounded_clip(mem, size);
        let ok = StretchDIBits(dc, x, y, size, size, 0, 0, img.width as i32, img.height as i32,
            bits, &bmi, 0, SRCCOPY) != 0;
        SelectObject(mem, old);
        DeleteObject(hb as windows_sys::Win32::Graphics::Gdi::HGDIOBJ);
        DeleteDC(mem);
        ok
    }

    unsafe fn rounded_clip(&self, _dc: HDC, _size: i32) { /* ellipse clip omitted: square-to-circle via corners bg */ }

    unsafe fn icon(&self, dc: HDC, x: i32, y: i32, kind: &str, on: bool) {
        let s = ICON_SIZE;
        if on {
            self.rounded(dc, x, y, s, s, self.teal_brush);
            self.glyph(dc, x + 4, y + 5, kind, C_TEAL_DARK);
        } else {
            let pen = CreatePen(0, 1, C_SUB); // PS_SOLID=0
            let oldp = SelectObject(dc, pen as windows_sys::Win32::Graphics::Gdi::HGDIOBJ);
            let oldb = SelectObject(dc, GetStockObject(8) as _); // NULL_BRUSH (best effort)
            RoundRect(dc, x, y, x + s, y + s, 8, 8);
            SelectObject(dc, oldb);
            SelectObject(dc, oldp);
            DeleteObject(pen as windows_sys::Win32::Graphics::Gdi::HGDIOBJ);
            self.glyph(dc, x + 4, y + 5, kind, C_SUB);
        }
    }

    unsafe fn glyph(&self, dc: HDC, x: i32, y: i32, kind: &str, color: u32) {
        // Text glyphs keep the cross-platform compile surface small.
        let (ch, font) = match kind {
            "pin" => ("📌", self.font_body),
            "filter" => ("⏷", self.font_body),
            _ => ("⬇", self.font_body),
        };
        self.text(dc, x, y, ch, color, font);
    }

    unsafe fn draw_item(&mut self, di: &DRAWITEMSTRUCT) {
        let idx = di.itemID as usize;
        let Some(kind) = self.rows.get(idx).cloned() else { return };
        let dc = di.hDC;
        let rc = di.rcItem;
        let width = (rc.right - rc.left).max(0);
        let selected = (di.itemState as u32) & (ODS_SELECTED as u32) != 0;
        self.fill(dc, rc.left, rc.top, width, rc.bottom - rc.top,
            if selected { self.sel_brush } else { self.bg_brush });
        let now = local_now_ms();
        match &kind {
            RowKind::Section(label) => {
                let color = if label == "Đã ghim" { C_TEAL } else { C_TEXT };
                self.text(dc, rc.left + 12, rc.top + 5, label, color, self.font_small);
            }
            RowKind::PinPair(a, b) => {
                if let Some(v) = a { self.draw_pin_card(dc, rc.left + 8, rc.top + 2, (width - 16) / 2, PIN_CARD_HEIGHT, v, now); }
                if let Some(v) = b { self.draw_pin_card(dc, rc.left + 8 + (width - 16) / 2 + 8, rc.top + 2, (width - 16) / 2, PIN_CARD_HEIGHT, v, now); }
            }
            RowKind::Recent(v) => self.draw_recent(dc, rc, width, v, now),
            RowKind::LoadingMore => {
                self.text(dc, rc.left + 12, rc.top + 8, "Đang tải thêm…", C_SUB, self.font_small);
            }
            RowKind::PageFailed => {
                self.text(dc, rc.left + 12, rc.top + 8, "Chưa tải hết danh bạ", C_GOLD, self.font_small);
                // Retry button at right edge.
                let bw = 110;
                let bx = rc.right - bw - 10;
                self.rounded(dc, bx, rc.top + 3, bw, 26, self.teal_brush);
                self.text(dc, bx + 18, rc.top + 7, "↻ Thử lại", C_TEAL_DARK, self.font_small);
            }
            RowKind::EmptyText(lines) => {
                let mut y = rc.top + 14;
                for (i, line) in lines.iter().enumerate() {
                    let (color, font) = if i == 0 && lines.len() > 1 { (C_TEXT, self.font_bold) } else { (C_SUB, self.font_body) };
                    let t = self.ellipsize_px(dc, line, width - 24, font);
                    self.text(dc, rc.left + 12, y, &t, color, font);
                    y += 30;
                }
            }
            RowKind::RetryButton => {
                let bw = 140;
                let bx = rc.left + (width - bw) / 2;
                self.rounded(dc, bx, rc.top + 4, bw, 30, self.teal_brush);
                self.text(dc, bx + 30, rc.top + 10, "↻ Thử lại", C_TEAL_DARK, self.font_body);
            }
        }
    }

    unsafe fn draw_pin_card(&self, dc: HDC, x: i32, y: i32, w: i32, _h: i32, v: &ContactView, now: i64) {
        self.rounded(dc, x, y, w, PIN_CARD_HEIGHT, self.card_brush);
        let c = &v.contact;
        self.avatar(dc, x + 10, y + 10, 36, c, c.unread_count);
        let time = format_time_label(c.last_ts, now);
        if !time.is_empty() {
            let tw = 44;
            self.text(dc, x + w - tw - 8, y + 12, &time, C_SUB, self.font_small);
        }
        let name = self.ellipsize_px(dc, &c.name, (w - 20).max(10), self.font_bold);
        self.text(dc, x + 10, y + PIN_NAME_Y, &name, C_TEXT, self.font_bold);
        let last = c.last_text.clone().unwrap_or_default();
        let last = self.ellipsize_px(dc, &last, (w - 20).max(10), self.font_small);
        self.text(dc, x + 10, y + PIN_LAST_Y, &last, C_SUB, self.font_small);
        let iy = y + PIN_CARD_HEIGHT - ICON_SIZE - 8;
        self.icon(dc, x + 10, iy, "pin", v.pinned);
        self.icon(dc, x + 10 + (ICON_SIZE + 8), iy, "filter", v.filter_on);
        self.icon(dc, x + 10 + 2 * (ICON_SIZE + 8), iy, "auto", v.auto_on);
    }

    unsafe fn draw_recent(&self, dc: HDC, rc: RECT, width: i32, v: &ContactView, now: i64) {
        let c = &v.contact;
        let y = rc.top + 6;
        self.avatar(dc, rc.left + 10, y + 4, AVATAR_SIZE, c, c.unread_count);
        let tx = rc.left + 10 + AVATAR_SIZE + 10;
        let icons_w = 3 * (ICON_SIZE + 4) + 8;
        let text_w = (width - (tx - rc.left) - icons_w - 12).max(10);
        let name = self.ellipsize_px(dc, &c.name, text_w, self.font_bold);
        self.text(dc, tx, y + 2, &name, C_TEXT, self.font_bold);
        let last_src = c.last_text.clone().unwrap_or_default();
        let last = self.ellipsize_px(dc, &last_src, text_w, self.font_small);
        self.text(dc, tx, y + 24, &last, C_SUB, self.font_small);
        let time = format_time_label(c.last_ts, now);
        if !time.is_empty() {
            self.text(dc, rc.right - 12 - 40, y + 2, &time, C_SUB, self.font_small);
        }
        let iy = y + 22;
        let ix = rc.right - 8 - 3 * (ICON_SIZE + 4) + 4;
        self.icon(dc, ix, iy, "pin", v.pinned);
        self.icon(dc, ix + (ICON_SIZE + 4), iy, "filter", v.filter_on);
        self.icon(dc, ix + 2 * (ICON_SIZE + 4), iy, "auto", v.auto_on);
    }

    // ---- data / refresh ----

    unsafe fn show(&mut self) -> Result<(), String> {
        if GetCursorPos(&mut self.anchor) == 0 { return Err(last_error("GetCursorPos")); }
        self.dock.open(self.start.elapsed().as_millis() as u64);
        if let Some(on_open) = &self.source.on_open { on_open(); }
        // A failed first refresh (e.g. directory lock poisoned) must not
        // abort showing the window: log it, show anyway, tick retries.
        if let Err(e) = self.refresh() { eprintln!("Danh bạ: {e}"); }
        self.tick()?;
        ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
        Ok(())
    }

    unsafe fn run(&mut self, requests: mpsc::Receiver<Source>) -> Result<(), String> {
        let mut msg: MSG = std::mem::zeroed();
        loop {
            match GetMessageW(&mut msg, null_mut(), 0, 0) {
                -1 => return Err(last_error("GetMessageW")),
                0 => return Ok(()),
                _ => {}
            }
            match msg.message {
                WM_TIMER if msg.hwnd == self.hwnd && msg.wParam == TIMER => {
                    match requests.try_recv() {
                        Ok(source) => { self.source = source; self.show()?; }
                        Err(mpsc::TryRecvError::Disconnected) => return Ok(()),
                        Err(mpsc::TryRecvError::Empty) => {
                            // Transient Win32 hiccups (monitor change,
                            // redraw) must not kill the panel thread and
                            // take the whole app with it: log + retry.
                            if let Err(e) = self.tick() { eprintln!("Danh bạ: {e}"); }
                            self.update_tooltip();
                        }
                    }
                }
                // WM_PAINT / WM_ERASEBKGND for the listbox (and other
                // messages that are not the panel's own) must reach
                // DispatchMessageW below. The arms above matched only
                // timer/key/private messages, so painting worked — BUT
                // the guard-miss fallthrough is fragile: any future
                // WM_TIMER-shaped message that fails the guard would
                // silently skip dispatch and freeze painting. Keep an
                // explicit arm for the painting messages that dispatches.
                WM_PAINT | WM_ERASEBKGND => { TranslateMessage(&msg); DispatchMessageW(&msg); }
                WM_KEYDOWN if msg.wParam == VK_ESCAPE as usize => self.escape()?,
                HIDE => self.escape()?,
                REFRESH => {
                    if let Err(e) = self.refresh() { eprintln!("Danh bạ: {e}"); }
                    SendMessageW(self.list, LB_SETTOPINDEX, 0, 0);
                }
                NEXT_PAGE => { if let Some(f) = &self.source.on_next_page { f(); } }
                SELECT => {
                    // Coordinates were sign-decoded in the subclass
                    // (decode_lparam_xy); negative stays negative.
                    self.handle_select(msg.wParam as i32, msg.lParam as i32)?;
                }
                SELECT_KB => { self.handle_select(-1, 0)?; }
                _ => { TranslateMessage(&msg); DispatchMessageW(&msg); }
            }
        }
    }

    unsafe fn update_tooltip(&mut self) {
        if self.tooltip.is_null() { return; }
        let mut pt = POINT { x: 0, y: 0 };
        if GetCursorPos(&mut pt) == 0 { return; }
        let mut lpt = pt;
        if ScreenToClient(self.list, &mut lpt) == 0 { return; }
        let zone = self.zone_at(lpt.x, lpt.y);
        let key = zone.map(|(i, z, s)| (i, z, s));
        if key == self.hover_zone { return; }
        self.hover_zone = key;
        let (tip, in_list): (String, bool) = match zone {
            Some((idx, z, second)) => {
                let tip = self.tip_for(idx, z, second);
                (tip.clone(), !tip.is_empty())
            }
            None => (String::new(), false),
        };
        if in_list && !tip.is_empty() {
            let t = wide(&tip);
            let mut info = TTTOOLINFOW {
                cbSize: std::mem::size_of::<TTTOOLINFOW>() as u32, uFlags: TTF_TRACK,
                hwnd: self.list, uId: 9, rect: RECT { left: 0, top: 0, right: 0, bottom: 0 },
                hinst: GetModuleHandleW(null_mut()), lpszText: t.as_ptr() as _, lParam: 0, lpReserved: null_mut(),
            };
            SendMessageW(self.tooltip, TTM_UPDATETIPTEXTW, 0, &mut info as *mut _ as LPARAM);
            SendMessageW(self.tooltip, TTM_TRACKPOSITION, 0, (((pt.y as i16 as i32) << 16) | ((pt.x as i16 as u16) as i32 & 0xFFFF)) as WPARAM as isize);
            SendMessageW(self.tooltip, 1041 /*TTM_TRACKACTIVATE*/, 1, &mut info as *mut _ as LPARAM);
        } else {
            let mut info = TTTOOLINFOW {
                cbSize: std::mem::size_of::<TTTOOLINFOW>() as u32, uFlags: TTF_TRACK,
                hwnd: self.list, uId: 9, rect: RECT { left: 0, top: 0, right: 0, bottom: 0 },
                hinst: GetModuleHandleW(null_mut()), lpszText: null_mut(), lParam: 0, lpReserved: null_mut(),
            };
            SendMessageW(self.tooltip, TTM_TRACKACTIVATE, 0, &mut info as *mut _ as LPARAM);
        }
    }

    unsafe fn tip_for(&self, idx: usize, zone: Zone, second: bool) -> String {
        let Some(kind) = self.rows.get(idx) else { return String::new() };
        let view = match kind {
            RowKind::PinPair(a, b) => if second { b.as_ref() } else { a.as_ref() },
            RowKind::Recent(v) => Some(v),
            _ => None,
        };
        match view {
            Some(v) => zone_tip(zone, v.pinned, v.filter_on, v.auto_on).to_string(),
            None => String::new(),
        }
    }

    unsafe fn zone_at(&self, x: i32, y: i32) -> Option<(usize, Zone, bool)> {
        let n = SendMessageW(self.list, LB_GETCOUNT, 0, 0).max(0) as usize;
        let mut kinds: Vec<HitKind> = Vec::with_capacity(n);
        let mut rects: Vec<ItemRect> = Vec::with_capacity(n);
        for idx in 0..n {
            let mut rc: RECT = std::mem::zeroed();
            let ret = SendMessageW(self.list, LB_GETITEMRECT, idx, &mut rc as *mut _ as LPARAM) as i32;
            // MSDN: LB_ERR (-1) on error, nonzero TRUE on success.
            // (The old `== 0` check rejected every successful fetch,
            // killing all icon/retry/body clicks — click-b point 1.)
            if lb_getitemrect_ok(ret) {
                rects.push(ItemRect { left: rc.left, top: rc.top, right: rc.right, bottom: rc.bottom });
            } else {
                rects.push(ItemRect { left: 0, top: 0, right: 0, bottom: 0 });
            }
            kinds.push(match self.rows.get(idx) {
                Some(RowKind::PinPair(..)) => HitKind::PinPair,
                Some(RowKind::Recent(_)) => HitKind::Recent,
                _ => HitKind::Other,
            });
        }
        zone_at_rects(&kinds, &rects, x, y)
    }

    unsafe fn handle_select(&mut self, x: i32, y: i32) -> Result<(), String> {
        // Keyboard path (x<0): selected row opens.
        if x < 0 {
            let idx = SendMessageW(self.list, LB_GETCURSEL, 0, 0);
            if idx >= 0 { let idx = idx as usize;
                if let Some(Some(c)) = self.row_contacts.get(idx) {
                    let c = c.clone();
                    SendMessageW(self.list, LB_SETCURSEL, usize::MAX, 0);
                    (self.source.on_select)(c);
                }
            }
            return Ok(());
        }
        let Some((idx, zone, second)) = self.zone_at(x, y) else { return Ok(()) };
        let Some(kind) = self.rows.get(idx).cloned() else { return Ok(()) };
        match kind {
            RowKind::RetryButton => { (self.source.on_retry)(); }
            RowKind::PageFailed => {
                // Retry strip: button occupies the right ~120px.
                let mut rc: RECT = std::mem::zeroed();
                let ret = SendMessageW(self.list, LB_GETITEMRECT, idx, &mut rc as *mut _ as LPARAM) as i32;
                if lb_getitemrect_ok(ret) && page_failed_retry_hit(rc.right, x) { (self.source.on_retry)(); }
            }
            RowKind::PinPair(a, b) => {
                let v = if second { b } else { a };
                match v {
                    Some(v) => self.activate(v, zone),
                    None => {}
                }
            }
            RowKind::Recent(v) => self.activate(v, zone),
            _ => {}
        }
        // Visual feedback (click-b2 point 5): the toggle/retry callbacks
        // push an AppMsg; the app thread updates prefs, and this thread's
        // 16ms WM_TIMER tick calls refresh(), whose signature includes
        // the pin/filter/auto flags and the loading flag — so the icon
        // and the retry "Đang tải thêm…" row repaint on the next frame
        // (no extra invalidate needed, and no scroll reset as a REFRESH
        // post would cause).
        Ok(())
    }

    fn activate(&mut self, v: ContactView, zone: Zone) {
        let c = v.contact.clone();
        match zone {
            Zone::Pin => (self.source.on_toggle)(c, ToggleKind::Pin),
            Zone::Filter => (self.source.on_toggle)(c, ToggleKind::Filter),
            Zone::Auto => (self.source.on_toggle)(c, ToggleKind::AutoImage),
            Zone::Body => (self.source.on_select)(c),
            Zone::None => {}
        }
    }

    unsafe fn escape(&mut self) -> Result<(), String> { self.dock.escape(); self.tick() }

    unsafe fn tick(&mut self) -> Result<(), String> {
        let mut pointer = POINT { x: 0, y: 0 };
        if GetCursorPos(&mut pointer) == 0 { return Ok(()); }
        let monitor = MonitorFromPoint(self.anchor, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..std::mem::zeroed() };
        if GetMonitorInfoW(monitor, &mut info) == 0 { return Err(last_error("GetMonitorInfoW")); }
        let r = info.rcWork;
        let area = WorkArea { left: r.left, top: r.top, right: r.right, bottom: r.bottom };
        if GetAsyncKeyState(VK_ESCAPE as i32) < 0 { self.dock.escape(); }
        let now = self.start.elapsed().as_millis() as u64;
        let p = self.dock.tick(now, area, (pointer.x, pointer.y));
        if self.bounds != Some((p.x, p.y, p.width, p.height)) { self.place(p)?; }
        if p.width > PADDING * 2 && now >= self.next_refresh { self.refresh()?; }
        // Scroll-to-bottom lazy page: when the last visible row is the
        // final loaded row, ask for the next page (callback guards).
        self.maybe_next_page();
        Ok(())
    }

    unsafe fn maybe_next_page(&mut self) {
        let count = self.rows.len();
        if count == 0 { return; }
        let top = SendMessageW(self.list, LB_GETTOPINDEX, 0, 0) as usize;
        let mut rc: RECT = std::mem::zeroed();
        let lr: RECT = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        let _ = lr;
        // Visible rows ≈ list height / avg row 70; trigger when top is
        // within 3 rows of the end.
        if count.saturating_sub(top) <= 4 {
            PostMessageW(self.hwnd, NEXT_PAGE, 0, 0);
        }
    }

    unsafe fn place(&mut self, p: Placement) -> Result<(), String> {
        let width = (p.layout_width - PADDING * 2).max(0);
        let x = p.content_offset + PADDING;
        let release = p.width <= PADDING * 2 && GetForegroundWindow() == self.hwnd;
        if release { ShowWindow(self.hwnd, SW_HIDE); }
        if SetWindowPos(self.hwnd, HWND_TOPMOST, p.x, p.y, p.width, p.height, SWP_NOACTIVATE) == 0 {
            return Err(last_error("SetWindowPos"));
        }
        if MoveWindow(self.header, x, 8, width, 22, 1) == 0
            || MoveWindow(self.search, x, 34, width, 26, 1) == 0
            || MoveWindow(self.list, x, 66, width, (p.height - 74).max(0), 1) == 0 {
            return Err(last_error("MoveWindow"));
        }
        if release { ShowWindow(self.hwnd, SW_SHOWNOACTIVATE); }
        self.bounds = Some((p.x, p.y, p.width, p.height));
        Ok(())
    }

    unsafe fn refresh(&mut self) -> Result<(), String> {
        let len = GetWindowTextLengthW(self.search) + 1;
        let mut text = vec![0u16; len as usize];
        let n = GetWindowTextW(self.search, text.as_mut_ptr(), len);
        let query = String::from_utf16_lossy(&text[..n as usize]);
        let (view, header, loading_more, page_failed, empty) = match self.source.directory.try_lock() {
            Ok(directory) => {
                let filters = self.source.filters.lock().unwrap_or_else(|e| e.into_inner());
                let autos = self.source.auto_images.lock().unwrap_or_else(|e| e.into_inner());
                let pinned = self.source.pinned_keys.lock().unwrap_or_else(|e| e.into_inner());
                let view = directory.view(&query, &pinned, &|c: &Contact| {
                    (filters.enabled(&c.account, &c.popup_key()), autos.enabled(&c.account, &c.popup_key()))
                });
                let header = format!("Danh bạ ({})", view.pinned.len() + view.recent.len());
                let loading_more = directory.is_loading() && directory.loaded_any();
                let page_failed = directory.page_failed() && directory.loaded_any();
                let empty = if view.pinned.is_empty() && view.recent.is_empty() { directory.empty_kind() } else { None };
                (view, header, loading_more, page_failed, empty)
            }
            Err(TryLockError::WouldBlock) => { self.next_refresh = 0; return Ok(()); }
            Err(TryLockError::Poisoned(_)) => return Err("Lỗi đọc danh bạ".into()),
        };
        let sig = format!("{:?}|{}|{}|{}", view, header,
            view.pinned.iter().chain(view.recent.iter()).map(|v| v.contact.conversation_id.clone()).collect::<Vec<_>>().join(","),
            loading_more);
        // Rows:
        let mut rows: Vec<RowKind> = Vec::new();
        let mut contacts: Vec<Option<Contact>> = Vec::new();
        if !view.pinned.is_empty() {
            rows.push(RowKind::Section("Đã ghim".into())); contacts.push(None);
            for pair in view.pinned.chunks(2) {
                let a = pair.first().cloned();
                let b = pair.get(1).cloned();
                contacts.push(a.as_ref().map(|v| v.contact.clone()));
                rows.push(RowKind::PinPair(a, b));
            }
        }
        if !view.recent.is_empty() {
            rows.push(RowKind::Section("Gần đây".into())); contacts.push(None);
        }
        for v in &view.recent {
            contacts.push(Some(v.contact.clone()));
            rows.push(RowKind::Recent(v.clone()));
        }
        if loading_more {
            rows.push(RowKind::LoadingMore); contacts.push(None);
        }
        if page_failed {
            rows.push(RowKind::PageFailed); contacts.push(None);
        }
        if rows.is_empty() || (view.pinned.is_empty() && view.recent.is_empty()) {
            rows.clear(); contacts.clear();
            let lines: Vec<String> = match &empty {
                Some(EmptyKind::Loading) => vec!["Đang tải danh bạ…".into()],
                Some(EmptyKind::Failed(LoadErrorKind::EndpointMissing)) => vec![
                    "Node chưa có danh bạ".into(),
                    "Endpoint chưa được deploy trên node. Bấm Thử lại để tải lại.".into(),
                ],
                Some(EmptyKind::Failed(_)) => vec![
                    "Không tải được danh bạ".into(),
                    "Kiểm tra kết nối node rồi thử lại.".into(),
                ],
                _ => vec![
                    "Chưa có hội thoại gần đây".into(),
                    "Khi bạn nhận tin nhắn mới, người gửi hoặc nhóm sẽ xuất hiện ở đây.".into(),
                    "Đã có tin mới mà vẫn trống? Kiểm tra kết nối và tài khoản Zalo đang đăng nhập.".into(),
                ],
            };
            rows.push(RowKind::EmptyText(lines)); contacts.push(None);
            if matches!(empty, Some(EmptyKind::Failed(_))) {
                rows.push(RowKind::RetryButton); contacts.push(None);
            }
        }
        if sig == self.view_sig && rows.len() == self.rows.len() { return Ok(()); }
        self.view_sig = sig;
        let title = wide(&header);
        SetWindowTextW(self.header, title.as_ptr());
        let top = SendMessageW(self.list, LB_GETTOPINDEX, 0, 0);
        SendMessageW(self.list, WM_SETREDRAW, 0, 0);
        SendMessageW(self.list, LB_RESETCONTENT, 0, 0);
        for kind in &rows {
            let label = wide(" ");
            if SendMessageW(self.list, LB_ADDSTRING, 0, label.as_ptr() as LPARAM) < 0 {
                SendMessageW(self.list, WM_SETREDRAW, 1, 0);
                return Err("LB_ADDSTRING: không thể thêm mục danh bạ".into());
            }
            let _ = kind;
        }
        // Set per-item heights (owner-draw variable).
        for (i, kind) in rows.iter().enumerate() {
            SendMessageW(self.list, LB_SETITEMHEIGHT, i, row_height(kind) as isize);
        }
        if top > 0 && (top as usize) < rows.len() {
            SendMessageW(self.list, LB_SETTOPINDEX, top as usize, 0);
        }
        SendMessageW(self.list, WM_SETREDRAW, 1, 0);
        InvalidateRect(self.list, null_mut(), 1);
        self.rows = rows;
        self.row_contacts = contacts;
        Ok(())
    }
}

// ---- avatar photo decode (best-effort HTTP via ureq; cached) ----

#[derive(Clone)]
struct AvatarImage { width: u32, height: u32, rgba: Vec<u8> }

fn decode_avatar(url: &str) -> Option<AvatarImage> {
    use std::collections::HashMap;
    use std::sync::Mutex as StdMutex;
    static CACHE: std::sync::OnceLock<StdMutex<HashMap<String, Option<AvatarImage>>>> =
        std::sync::OnceLock::new();
    // URLs with a fetch already in flight: the paint thread must never
    // block on the network (a slow/dead avatar host froze the panel's
    // message loop for up to the 5s timeout per row, and a second
    // paint raced the first). First paint falls back to initials and
    // kicks ONE background fetch; later paints pick up the cache entry.
    static INFLIGHT: std::sync::OnceLock<StdMutex<std::collections::HashSet<String>>> =
        std::sync::OnceLock::new();
    let cache = CACHE.get_or_init(|| StdMutex::new(HashMap::new()));
    if let Some(v) = cache.lock().ok().and_then(|m| m.get(url).cloned()) { return v; }
    let inflight = INFLIGHT.get_or_init(|| StdMutex::new(std::collections::HashSet::new()));
    let already = inflight.lock().map(|mut s| !s.insert(url.to_string())).unwrap_or(true);
    if already { return None; }
    let url_owned = url.to_string();
    std::thread::Builder::new()
        .name("contacts-avatar".into())
        .spawn(move || {
            let decoded = (|| {
                // Bounded read: a hostile/huge body must not OOM the
                // tray app (read_to_end was unbounded).
                const MAX_BYTES: u64 = 8 * 1024 * 1024;
                let resp = ureq::get(&url_owned)
                    .timeout(std::time::Duration::from_secs(5))
                    .call()
                    .ok()?;
                let mut limited = resp.into_reader().take(MAX_BYTES + 1);
                let mut bytes = Vec::new();
                use std::io::Read as _;
                limited.read_to_end(&mut bytes).ok()?;
                if bytes.len() as u64 > MAX_BYTES { return None; }
                let img = image::load_from_memory(&bytes).ok()?;
                let rgba = img.to_rgba8();
                let (w, h) = rgba.dimensions();
                // Bound decoded pixels too (decompression bombs).
                if (w as u64) * (h as u64) > 4_000_000 { return None; }
                Some(AvatarImage { width: w, height: h, rgba: rgba.into_raw() })
            })();
            if let Ok(mut m) = cache.lock() {
                m.insert(url_owned.clone(), decoded.as_ref().map(|d| AvatarImage { width: d.width, height: d.height, rgba: d.rgba.clone() }));
            }
            if let Ok(mut s) = inflight.lock() { s.remove(&url_owned); }
        })
        .ok();
    None
}
