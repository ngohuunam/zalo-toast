//! Thread-owned Win32 directory. Only data and callbacks cross the thread boundary.
use std::ptr::null_mut;
use std::sync::{mpsc, Arc, Mutex, TryLockError};
use std::thread::{self, JoinHandle};
use std::time::Instant;

use windows_sys::Win32::Foundation::{
    ERROR_CLASS_ALREADY_EXISTS, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM,
};
use windows_sys::Win32::Graphics::Gdi::{
    GetDC, GetMonitorInfoW, GetStockObject, GetTextExtentPoint32W, InvalidateRect,
    MonitorFromPoint, ReleaseDC, SelectObject, COLOR_WINDOW, DEFAULT_GUI_FONT, MONITORINFO,
    MONITOR_DEFAULTTONEAREST,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_ESCAPE};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::contacts::{Contact, Directory};
use crate::image_prefs::ImagePrefs;
use crate::contacts_dock::{Dock, Placement, WorkArea};
use crate::winutil::wide;

type Select = Arc<dyn Fn(Contact) + Send + Sync>;
struct Source {
    directory: Arc<Mutex<Directory>>,
    on_select: Select,
    on_filter: Select,
    filters: Arc<Mutex<ImagePrefs>>,
}

#[derive(Default)]
pub struct Panel {
    worker: Option<Worker>,
    filters: Arc<Mutex<ImagePrefs>>,
}

struct Worker {
    reopen: mpsc::Sender<Source>,
    thread: JoinHandle<Result<(), String>>,
}

impl Panel {
    pub fn set_filters(&self, prefs: &ImagePrefs) {
        *self.filters.lock().unwrap_or_else(|e| e.into_inner()) = prefs.clone();
    }

    pub fn open(
        &mut self,
        directory: Arc<Mutex<Directory>>,
        on_select: Select,
        on_filter: Select,
    ) -> Result<(), String> {
        let source = Source {
            directory,
            on_select,
            on_filter,
            filters: self.filters.clone(),
        };
        if let Some(worker) = self.worker.take() {
            if worker.reopen.send(source).is_ok() {
                self.worker = Some(worker);
                return Ok(());
            }
            return worker.finish().and(Err("Cửa sổ danh bạ đã đóng".into()));
        }
        let (tx, rx) = mpsc::channel();
        let (ready, started) = mpsc::channel();
        let thread = thread::Builder::new()
            .name("contacts-panel".into())
            .spawn(move || {
                // SAFETY: all HWNDs, controls, and their destruction stay on this thread.
                unsafe {
                    let mut ui = Window::create(source)?;
                    ui.show()?;
                    if ready.send(()).is_err() {
                        return Ok(());
                    }
                    ui.run(rx)
                }
            })
            .map_err(|e| e.to_string())?;
        let worker = Worker { reopen: tx, thread };
        if started.recv().is_err() {
            return worker.finish().and(Err("Không thể mở danh bạ".into()));
        }
        self.worker = Some(worker);
        Ok(())
    }
}

impl Worker {
    fn finish(self) -> Result<(), String> {
        // The next timer tick sees disconnection, even when the panel is hidden.
        drop(self.reopen);
        self.thread
            .join()
            .map_err(|_| "Luồng danh bạ bị lỗi".to_string())?
    }
}

impl Drop for Panel {
    fn drop(&mut self) {
        if let Some(worker) = self.worker.take() {
            if let Err(e) = worker.finish() {
                eprintln!("Danh bạ: {e}");
            }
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

// Child notifications are synchronous. Defer work to the pump to avoid giving
// Win32 a mutable Rust pointer that it could re-enter during SendMessageW.
unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let action = match msg {
        WM_COMMAND => match (w & 0xffff, (w >> 16) as u32) {
            (SEARCH, EN_CHANGE) => REFRESH,
            (LIST, LBN_SELCHANGE) => SELECT,
            _ => return DefWindowProcW(hwnd, msg, w, l),
        },
        WM_CLOSE => HIDE,
        WM_DESTROY => {
            PostQuitMessage(0);
            return 0;
        }
        _ => return DefWindowProcW(hwnd, msg, w, l),
    };
    PostMessageW(hwnd, action, 0, 0);
    0
}

fn last_error(operation: &str) -> String {
    format!("{operation}: {}", std::io::Error::last_os_error())
}

struct Window {
    hwnd: HWND,
    header: HWND,
    filter_mode: HWND,
    search: HWND,
    list: HWND,
    source: Source,
    rows: Vec<Contact>,
    labels: Vec<String>,
    dock: Dock,
    start: Instant,
    anchor: POINT,
    bounds: Option<(i32, i32, i32, i32)>,
    next_refresh: u64,
}

impl Drop for Window {
    fn drop(&mut self) {
        // Destroying the parent also releases all its child controls.
        unsafe {
            KillTimer(self.hwnd, TIMER);
            DestroyWindow(self.hwnd);
        }
    }
}

impl Window {
    unsafe fn create(source: Source) -> Result<Self, String> {
        let class = wide("ZrustNotify.Contacts.v1");
        let instance = GetModuleHandleW(null_mut());
        if instance.is_null() {
            return Err(last_error("GetModuleHandleW"));
        }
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
        // Omit WS_EX_NOACTIVATE so an explicit click can focus the search box.
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            class.as_ptr(),
            wide("Danh bạ").as_ptr(),
            WS_POPUP | WS_CLIPCHILDREN,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            instance,
            null_mut(),
        );
        if hwnd.is_null() {
            return Err(last_error("CreateWindowExW (danh bạ)"));
        }
        let mut ui = Self {
            hwnd,
            header: null_mut(),
            filter_mode: null_mut(),
            search: null_mut(),
            list: null_mut(),
            source,
            rows: Vec::new(),
            labels: Vec::new(),
            dock: Dock::default(),
            start: Instant::now(),
            anchor: POINT { x: 0, y: 0 },
            bounds: None,
            next_refresh: 0,
        };
        let child = |class: &str, title: &str, id: usize, style: u32| {
            let control = CreateWindowExW(
                0,
                wide(class).as_ptr(),
                wide(title).as_ptr(),
                WS_CHILD | WS_VISIBLE | style,
                0,
                0,
                0,
                0,
                hwnd,
                id as HMENU,
                instance,
                null_mut(),
            );
            if control.is_null() {
                return Err(last_error(class));
            }
            SendMessageW(
                control,
                WM_SETFONT,
                GetStockObject(DEFAULT_GUI_FONT) as WPARAM,
                0,
            );
            Ok(control)
        };
        ui.header = child("STATIC", "Danh bạ (0)  •  Tìm kiếm", 3, 0)?;
        ui.filter_mode = child("BUTTON", "Bấm dòng để bật/tắt lọc", 4, BS_AUTOCHECKBOX as u32)?;
        ui.search = child("EDIT", "", SEARCH, WS_BORDER | ES_AUTOHSCROLL as u32)?;
        ui.list = child(
            "LISTBOX",
            "",
            LIST,
            WS_BORDER | WS_HSCROLL | WS_VSCROLL | (LBS_NOTIFY | LBS_NOINTEGRALHEIGHT) as u32,
        )?;
        if SetTimer(hwnd, TIMER, 16, None) == 0 {
            return Err(last_error("SetTimer"));
        }
        Ok(ui)
    }

    unsafe fn show(&mut self) -> Result<(), String> {
        // Pin the monitor chosen at tray-open. Following the cursor across
        // monitors every frame would move the strip out from under the user.
        if GetCursorPos(&mut self.anchor) == 0 {
            return Err(last_error("GetCursorPos"));
        }
        self.dock.open(self.start.elapsed().as_millis() as u64);
        self.refresh()?;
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
                        Ok(source) => {
                            self.source = source;
                            self.show()?;
                        }
                        Err(mpsc::TryRecvError::Disconnected) => return Ok(()),
                        Err(mpsc::TryRecvError::Empty) => self.tick()?,
                    }
                }
                WM_KEYDOWN if msg.wParam == VK_ESCAPE as usize => self.escape()?,
                HIDE => self.escape()?,
                REFRESH => {
                    self.refresh()?;
                    SendMessageW(self.list, LB_SETTOPINDEX, 0, 0);
                }
                SELECT => {
                    let index = SendMessageW(self.list, LB_GETCURSEL, 0, 0) as usize;
                    if let Some(contact) = self.rows.get(index).cloned() {
                        // Clear selection so the same item can be clicked again.
                        SendMessageW(self.list, LB_SETCURSEL, usize::MAX, 0);
                        if SendMessageW(self.filter_mode, BM_GETCHECK, 0, 0) == 1 {
                            (self.source.on_filter)(contact);
                        } else {
                            (self.source.on_select)(contact);
                        }
                    }
                }
                _ => {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }
    }

    unsafe fn escape(&mut self) -> Result<(), String> {
        self.dock.escape();
        self.tick()
    }

    unsafe fn tick(&mut self) -> Result<(), String> {
        let mut pointer = POINT { x: 0, y: 0 };
        // A temporarily inaccessible input desktop (e.g. lock screen) is not
        // a reason to destroy the contacts panel.
        if GetCursorPos(&mut pointer) == 0 {
            return Ok(());
        }
        let monitor = MonitorFromPoint(self.anchor, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..std::mem::zeroed()
        };
        if GetMonitorInfoW(monitor, &mut info) == 0 {
            return Err(last_error("GetMonitorInfoW"));
        }
        let r = info.rcWork;
        let area = WorkArea {
            left: r.left,
            top: r.top,
            right: r.right,
            bottom: r.bottom,
        };
        // The foreground window receives WM_KEYDOWN during a hover reveal.
        // Observe Escape without registering a global hotkey or consuming it.
        if GetAsyncKeyState(VK_ESCAPE as i32) < 0 {
            self.dock.escape();
        }
        let now = self.start.elapsed().as_millis() as u64;
        let p = self.dock.tick(now, area, (pointer.x, pointer.y));
        if self.bounds != Some((p.x, p.y, p.width, p.height)) {
            self.place(p)?;
        }
        if p.width > PADDING * 2 && now >= self.next_refresh {
            self.refresh()?;
        }
        Ok(())
    }

    unsafe fn place(&mut self, p: Placement) -> Result<(), String> {
        debug_assert!(!p.activate);
        let width = (p.layout_width - PADDING * 2).max(0);
        let x = p.content_offset + PADDING;
        // Release focus once the visible clip is only the edge strip.
        let release = p.width <= PADDING * 2 && GetForegroundWindow() == self.hwnd;
        if release {
            ShowWindow(self.hwnd, SW_HIDE);
        }
        if SetWindowPos(
            self.hwnd,
            HWND_TOPMOST,
            p.x,
            p.y,
            p.width,
            p.height,
            SWP_NOACTIVATE,
        ) == 0
        {
            return Err(last_error("SetWindowPos"));
        }
        if MoveWindow(self.header, x, 8, width, 18, 1) == 0
            || MoveWindow(self.search, x, 30, width, 25, 1) == 0
            || MoveWindow(self.filter_mode, x, 59, width, 22, 1) == 0
            || MoveWindow(self.list, x, 85, width, (p.height - 93).max(0), 1) == 0
        {
            return Err(last_error("MoveWindow"));
        }
        if release {
            ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
        }
        self.bounds = Some((p.x, p.y, p.width, p.height));
        Ok(())
    }

    unsafe fn refresh(&mut self) -> Result<(), String> {
        let len = GetWindowTextLengthW(self.search) + 1;
        let mut text = vec![0u16; len as usize];
        let n = GetWindowTextW(self.search, text.as_mut_ptr(), len);
        let query = String::from_utf16_lossy(&text[..n as usize]);
        let rows = match self.source.directory.try_lock() {
            Ok(directory) => directory.search(&query),
            Err(TryLockError::WouldBlock) => {
                self.next_refresh = 0;
                return Ok(());
            }
            Err(TryLockError::Poisoned(_)) => return Err("Lỗi đọc danh bạ".into()),
        };
        self.next_refresh = self.start.elapsed().as_millis() as u64 + 500;
        let labels: Vec<_> = {
            let filters = self.source.filters.lock().unwrap_or_else(|e| e.into_inner());
            rows.iter().map(|contact| {
                let state = if filters.enabled(&contact.account, &contact.popup_key()) { "Lọc bật" } else { "Lọc tắt" };
                format!("[{state}] {}", contact.label())
            }).collect()
        };
        self.rows = rows;
        if labels == self.labels {
            return Ok(());
        }
        let title = wide(&format!("Danh bạ ({})  •  Tìm kiếm", labels.len()));
        if SetWindowTextW(self.header, title.as_ptr()) == 0 {
            return Err(last_error("SetWindowTextW"));
        }
        let top = SendMessageW(self.list, LB_GETTOPINDEX, 0, 0);
        SendMessageW(self.list, WM_SETREDRAW, 0, 0);
        SendMessageW(self.list, LB_RESETCONTENT, 0, 0);
        // LISTBOX copies strings synchronously. No sorting style: the displayed
        // index is exactly the index in the matching directory snapshot.
        let dc = GetDC(self.list);
        if dc.is_null() {
            return Err(last_error("GetDC"));
        }
        let old = SelectObject(dc, GetStockObject(DEFAULT_GUI_FONT));
        let mut width = 0;
        let mut failed = false;
        for label in &labels {
            let text = wide(label);
            if SendMessageW(self.list, LB_ADDSTRING, 0, text.as_ptr() as LPARAM) < 0 {
                failed = true;
                break;
            }
            let mut size = SIZE { cx: 0, cy: 0 };
            if GetTextExtentPoint32W(dc, text.as_ptr(), (text.len() - 1) as i32, &mut size) != 0 {
                width = width.max(size.cx + 12);
            }
        }
        SelectObject(dc, old);
        ReleaseDC(self.list, dc);
        if failed {
            return Err("LB_ADDSTRING: không thể thêm mục danh bạ".into());
        }
        SendMessageW(self.list, LB_SETHORIZONTALEXTENT, width as usize, 0);
        if top > 0 && (top as usize) < labels.len() {
            SendMessageW(self.list, LB_SETTOPINDEX, top as usize, 0);
        }
        SendMessageW(self.list, WM_SETREDRAW, 1, 0);
        InvalidateRect(self.list, null_mut(), 1);
        self.labels = labels;
        Ok(())
    }
}
