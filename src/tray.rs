//! System-tray icon on a hidden message-only window, ported from
//! the Go build's tray_windows.go. CPUI (winit) owns the main
//! thread's event loop, so — exactly like the Go build — the tray
//! lives on its own thread with its own message pump and talks to
//! the app through the shared [`Bus`]. The `tray-icon` crate was not
//! used: it expects to own an event loop or a tao/winit pump, which
//! does not compose with CPUI's runner.

use std::ptr::null_mut;
use std::sync::mpsc;
use std::sync::{Arc, OnceLock};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DispatchMessageW,
    GetCursorPos, GetMessageW, LoadIconW, PostQuitMessage, RegisterClassExW, SetForegroundWindow,
    TrackPopupMenu, TranslateMessage, IDI_ASTERISK, MF_SEPARATOR, MF_STRING, MSG, TPM_RIGHTBUTTON,
    WM_COMMAND, WM_DESTROY, WNDCLASSEXW, WNDPROC,
};

use crate::app::{AppMsg, Bus};
use crate::winutil::wide;

pub const TRAY_CLASS: &str = "ZrustNotifyCpuiWindow.v1";

const WM_APP: u32 = 0x8000;
/// Tray callback message (Shell_NotifyIcon uCallbackMessage).
const MSG_TRAY: u32 = WM_APP + 2;
/// Posted by a second instance to activate the first.
pub const MSG_OPEN: u32 = WM_APP + 3;
/// Ask the tray window to remove its icon and stop pumping.
const MSG_EXIT: u32 = WM_APP + 4;

const ID_DEMO: usize = 102;
const ID_OPEN: usize = 103;
const ID_EXIT: usize = 104;

const WM_LBUTTONDBLCLK: usize = 0x203;
const WM_RBUTTONUP: usize = 0x205;

static BUS: OnceLock<Arc<Bus>> = OnceLock::new();

fn push(msg: AppMsg) {
    if let Some(bus) = BUS.get() {
        bus.push(msg);
    }
}

/// Start the tray on its own thread. Returns once the window exists
/// and the icon was accepted, or with the failure reason.
pub fn start(bus: Arc<Bus>) -> Result<(), String> {
    let _ = BUS.set(bus);
    let (tx, rx) = mpsc::channel::<Result<(), String>>();
    std::thread::spawn(move || run(tx));
    rx.recv()
        .unwrap_or_else(|_| Err("thread khay hệ thống đã dừng".to_string()))
}

fn run(ready: mpsc::Sender<Result<(), String>>) {
    let class = wide(TRAY_CLASS);
    let title = wide("Zrust Notify CPUI");
    unsafe {
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(wndproc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: GetModuleHandleW(null_mut()),
            hIcon: null_mut(),
            hCursor: null_mut(),
            hbrBackground: null_mut(),
            lpszMenuName: null_mut(),
            lpszClassName: class.as_ptr(),
            hIconSm: null_mut(),
        };
        // A zero return also covers "class already registered".
        RegisterClassExW(&wc);
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            title.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            -3isize as HWND, // HWND_MESSAGE: message-only window
            null_mut(),
            GetModuleHandleW(null_mut()),
            null_mut(),
        );
        if hwnd.is_null() {
            let _ = ready.send(Err(format!(
                "CreateWindowEx cho cửa sổ khay lỗi {}",
                std::io::Error::last_os_error().raw_os_error().unwrap_or(0)
            )));
            return;
        }
        let mut data = icon_data(hwnd);
        if Shell_NotifyIconW(NIM_ADD, &data) == 0 {
            let _ = ready.send(Err(format!(
                "Shell_NotifyIcon bị từ chối (lỗi {})",
                std::io::Error::last_os_error().raw_os_error().unwrap_or(0)
            )));
            return;
        }
        let _ = ready.send(Ok(()));
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        Shell_NotifyIconW(NIM_DELETE, &mut data);
    }
}

fn icon_data(hwnd: HWND) -> NOTIFYICONDATAW {
    let mut data: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    data.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    data.hWnd = hwnd;
    data.uID = 1;
    data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    data.uCallbackMessage = MSG_TRAY;
    data.hIcon = unsafe { LoadIconW(null_mut(), IDI_ASTERISK) };
    let tip = wide("Zrust Notify CPUI — nhấp đúp để mở");
    let n = tip.len().saturating_sub(1).min(data.szTip.len() - 1);
    data.szTip[..n].copy_from_slice(&tip[..n]);
    data
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        MSG_TRAY => {
            match lparam as usize {
                WM_LBUTTONDBLCLK => push(AppMsg::TrayOpen),
                WM_RBUTTONUP => show_menu(hwnd),
                _ => {}
            }
            0
        }
        WM_COMMAND => {
            match wparam & 0xffff {
                ID_OPEN => push(AppMsg::TrayOpen),
                ID_DEMO => push(AppMsg::TrayDemo),
                ID_EXIT => push(AppMsg::TrayQuit),
                _ => {}
            }
            0
        }
        MSG_OPEN => {
            push(AppMsg::TrayOpen);
            0
        }
        MSG_EXIT => {
            let mut data = icon_data(hwnd);
            Shell_NotifyIconW(NIM_DELETE, &mut data);
            PostQuitMessage(0);
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn show_menu(hwnd: HWND) {
    let menu = CreatePopupMenu();
    if menu.is_null() {
        return;
    }
    AppendMenuW(menu, MF_STRING, ID_DEMO, wide("Thử thông báo").as_ptr());
    AppendMenuW(
        menu,
        MF_STRING,
        ID_OPEN,
        wide("Mở Zrust Notify CPUI").as_ptr(),
    );
    AppendMenuW(menu, MF_SEPARATOR, 0, null_mut());
    AppendMenuW(menu, MF_STRING, ID_EXIT, wide("Thoát").as_ptr());
    let mut pt = POINT { x: 0, y: 0 };
    GetCursorPos(&mut pt);
    SetForegroundWindow(hwnd);
    TrackPopupMenu(menu, TPM_RIGHTBUTTON, pt.x, pt.y, 0, hwnd, null_mut());
    DestroyMenu(menu);
}

// Keep the WNDPROC type referenced so the signature stays checked
// against the windows-sys definition.
#[allow(dead_code)]
const _WNDPROC_CHECK: WNDPROC = Some(wndproc);
