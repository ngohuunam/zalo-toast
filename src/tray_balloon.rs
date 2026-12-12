//! Startup-balloon compatibility only. cpui-desktop has no balloon API and
//! exposes no native icon handle. This temporary Shell owner has NO menu, tooltip
//! or primary-icon interactions and is deleted on dismissal/click/30s watchdog.
//! Windows may briefly show a second notification-area icon while the balloon is
//! alive; there is never a second persistent tray. Native behavior needs Windows QA.

use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Once};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIIF_INFO, NIM_ADD, NIM_DELETE,
    NIN_BALLOONHIDE, NIN_BALLOONTIMEOUT, NIN_BALLOONUSERCLICK, NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
    GetWindowLongPtrW, KillTimer, PostQuitMessage, RegisterClassExW, SetTimer, SetWindowLongPtrW,
    TranslateMessage, GWLP_USERDATA, MSG, WM_TIMER, WNDCLASSEXW,
};

use crate::app::{AppMsg, Bus};
use crate::winutil::wide;

const CLASS: &str = "ZaloToastStartupBalloon.v1";
const CALLBACK: u32 = 0x8000 + 20;
const TIMER: usize = 1;
const MAX_LIFETIME_MS: u32 = 30_000;
static ACTIVE: AtomicBool = AtomicBool::new(false);

struct Active;
impl Drop for Active {
    fn drop(&mut self) {
        ACTIVE.store(false, Ordering::Release);
    }
}

/// True means queued (or an existing startup balloon is still alive), like the
/// old PostMessage path; shell failure is reported asynchronously through Bus.
pub(super) fn notify(bus: Arc<Bus>) -> bool {
    if ACTIVE.swap(true, Ordering::AcqRel) {
        return true;
    }
    let active = Active;
    std::thread::Builder::new()
        .name("startup-balloon".into())
        .spawn(move || {
            let _active = active;
            if !run(&bus) {
                bus.push(AppMsg::StatusLine(
                    "Đã kết nối, nhưng Windows không nhận thông báo khay.".to_string(),
                ));
            }
        })
        .is_ok()
}

fn run(bus: &Arc<Bus>) -> bool {
    static REGISTER: Once = Once::new();
    let class = wide(CLASS);
    // SAFETY: class/title buffers live through creation; Win32 copies the class
    // name at registration. This worker owns its HWND and message queue entirely.
    unsafe {
        let instance = GetModuleHandleW(null_mut());
        REGISTER.call_once(|| {
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(wndproc),
                hInstance: instance,
                lpszClassName: class.as_ptr(),
                ..std::mem::zeroed()
            };
            RegisterClassExW(&wc);
        });
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            wide("").as_ptr(),
            0,
            0,
            0,
            0,
            0,
            -3isize as HWND,
            null_mut(),
            instance,
            null_mut(),
        );
        if hwnd.is_null() {
            return false;
        }
        // bus stays alive until after DestroyWindow; callbacks never retain it.
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, Arc::as_ptr(bus) as isize);
        if SetTimer(hwnd, TIMER, MAX_LIFETIME_MS, None) == 0 {
            DestroyWindow(hwnd);
            return false;
        }
        let mut data: NOTIFYICONDATAW = std::mem::zeroed();
        data.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        data.hWnd = hwnd;
        data.uID = 1;
        data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_INFO;
        data.uCallbackMessage = CALLBACK;
        data.hIcon = crate::app_icon::tray_icon(); // borrowed, never destroyed here
        data.dwInfoFlags = NIIF_INFO;
        copy_text(&mut data.szInfoTitle, crate::APP_TITLE);
        copy_text(
            &mut data.szInfo,
            "Đã tự kết nối thành công từ .env. Ứng dụng đang chạy nền.",
        );
        let added = Shell_NotifyIconW(NIM_ADD, &data) != 0;
        if added {
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            Shell_NotifyIconW(NIM_DELETE, &data);
        }
        KillTimer(hwnd, TIMER);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        DestroyWindow(hwnd);
        added
    }
}

fn copy_text<const N: usize>(out: &mut [u16; N], text: &str) {
    for (to, unit) in out
        .iter_mut()
        .take(N.saturating_sub(1))
        .zip(text.encode_utf16())
    {
        *to = unit;
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        CALLBACK => {
            let event = lparam as u32;
            if event == NIN_BALLOONUSERCLICK {
                // SAFETY: run retains this Arc<Bus> until this window is destroyed.
                let bus = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Bus;
                if let Some(bus) = bus.as_ref() {
                    bus.push(AppMsg::TrayOpen);
                }
            }
            if matches!(
                event,
                NIN_BALLOONHIDE | NIN_BALLOONTIMEOUT | NIN_BALLOONUSERCLICK
            ) {
                PostQuitMessage(0);
            }
            0
        }
        WM_TIMER if wparam == TIMER => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn balloon_text_remains_terminated_and_bounded() {
        let mut text = [0u16; 4];
        copy_text(&mut text, "abcdef");
        assert_eq!(text, [97, 98, 99, 0]);
        let mut empty = [];
        copy_text(&mut empty, "ignored");
    }
}
