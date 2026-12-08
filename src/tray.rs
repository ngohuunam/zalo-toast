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
    Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIM_ADD, NIM_DELETE,
    NIM_MODIFY, NIN_BALLOONUSERCLICK, NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DispatchMessageW,
    GetCursorPos, GetMessageW, LoadIconW, PostQuitMessage, RegisterClassExW, SetForegroundWindow,
    TrackPopupMenu, TranslateMessage, IDI_ASTERISK, MF_GRAYED, MF_SEPARATOR, MF_STRING, MSG,
    TPM_RIGHTBUTTON, WM_COMMAND, WM_DESTROY, WNDCLASSEXW, WNDPROC,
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
/// Ask the tray thread to announce the successful startup connection.
const MSG_CONNECTED: u32 = WM_APP + 5;

const ID_DEMO: usize = 102;
const ID_OPEN: usize = 103;
const ID_EXIT: usize = 104;
const ID_UPDATE: usize = 107;
const ID_VERSION: usize = 105;
const ID_NEXT_MONITOR: usize = 106;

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

pub fn notify_connected() -> bool {
    crate::winutil::post_to_window(TRAY_CLASS, MSG_CONNECTED)
}

fn run(ready: mpsc::Sender<Result<(), String>>) {
    let class = wide(TRAY_CLASS);
    let title = wide(crate::APP_TITLE);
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
    let tip = wide(&format!("{} — nhấp đúp để mở", crate::APP_TITLE));
    let n = tip.len().saturating_sub(1).min(data.szTip.len() - 1);
    data.szTip[..n].copy_from_slice(&tip[..n]);
    data
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        MSG_TRAY => {
            match lparam as usize {
                WM_LBUTTONDBLCLK => push(AppMsg::TrayOpen),
                event if event == NIN_BALLOONUSERCLICK as usize => push(AppMsg::TrayOpen),
                WM_RBUTTONUP => show_menu(hwnd),
                _ => {}
            }
            0
        }
        WM_COMMAND => {
            match wparam & 0xffff {
                ID_OPEN => push(AppMsg::TrayOpen),
                ID_DEMO => push(AppMsg::TrayDemo),
                ID_UPDATE => push(AppMsg::TrayCheckUpdate),
                ID_NEXT_MONITOR => push(AppMsg::TrayNextMonitor),
                ID_EXIT => push(AppMsg::TrayQuit),
                _ => {}
            }
            0
        }
        MSG_OPEN => {
            push(AppMsg::TrayOpen);
            0
        }
        MSG_CONNECTED => {
            let mut data = icon_data(hwnd);
            data.uFlags = NIF_INFO;
            data.dwInfoFlags = NIIF_INFO;
            let title = wide(crate::APP_TITLE);
            let n = title
                .len()
                .saturating_sub(1)
                .min(data.szInfoTitle.len() - 1);
            data.szInfoTitle[..n].copy_from_slice(&title[..n]);
            let text = wide("Đã tự kết nối thành công từ .env. Ứng dụng đang chạy nền.");
            let n = text.len().saturating_sub(1).min(data.szInfo.len() - 1);
            data.szInfo[..n].copy_from_slice(&text[..n]);
            if Shell_NotifyIconW(NIM_MODIFY, &data) == 0 {
                push(AppMsg::StatusLine(
                    "Đã kết nối, nhưng Windows không nhận thông báo khay.".to_string(),
                ));
            }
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
    AppendMenuW(
        menu,
        MF_STRING | MF_GRAYED,
        ID_VERSION,
        wide(crate::APP_TITLE).as_ptr(),
    );
    AppendMenuW(menu, MF_SEPARATOR, 0, null_mut());
    AppendMenuW(menu, MF_STRING, ID_DEMO, wide("Thử thông báo").as_ptr());
    let monitor_flags = if crate::winutil::monitors().len() < 2 {
        MF_GRAYED
    } else {
        0
    };
    AppendMenuW(
        menu,
        MF_STRING | monitor_flags,
        ID_NEXT_MONITOR,
        wide("Chuyển màn hình thông báo").as_ptr(),
    );
    AppendMenuW(
        menu,
        MF_STRING,
        ID_OPEN,
        wide("Mở Zrust Notify CPUI").as_ptr(),
    );
    AppendMenuW(
        menu,
        MF_STRING,
        ID_UPDATE,
        wide("Kiểm tra cập nhật").as_ptr(),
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
