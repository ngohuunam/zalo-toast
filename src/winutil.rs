//! Small Win32 helpers shared by the app and tray modules:
//! window lookup, monitor bounds/work areas,
//! local-time formatting and the process integrity level (used by
//! the tray-failure hint).

use std::ffi::c_void;
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::{
    CloseHandle, BOOL, FILETIME, HANDLE, LPARAM, RECT,
    SYSTEMTIME,
};
use windows_sys::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFOEXW,
};
use windows_sys::Win32::Security::{GetTokenInformation, TokenIntegrityLevel, TOKEN_QUERY};
use windows_sys::Win32::Storage::FileSystem::FileTimeToLocalFileTime;
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows_sys::Win32::System::Time::FileTimeToSystemTime;
use windows_sys::Win32::UI::HiDpi::GetDpiForSystem;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, FindWindowW, GetCursorPos, PostMessageW, SystemParametersInfoW, HWND_MESSAGE,
    MONITORINFOF_PRIMARY, SPI_GETCLIENTAREAANIMATION,
};

/// UTF-16 string with a terminating NUL, for Win32 W APIs. Embedded
/// NULs are replaced, like the Go build's `replaceNUL`.
pub fn wide(s: &str) -> Vec<u16> {
    let mut v: Vec<u16> = s
        .encode_utf16()
        .map(|u| if u == 0 { 0xFFFD } else { u })
        .collect();
    v.push(0);
    v
}


/// Post a message to the (hidden) window of the given class, if it
/// exists. Used by a second instance to activate the first.
pub fn post_to_window(class: &str, msg: u32) -> bool {
    let w = wide(class);
    unsafe {
        let mut h = FindWindowExW(HWND_MESSAGE, null_mut(), w.as_ptr(), null_mut());
        if h.is_null() {
            h = FindWindowW(w.as_ptr(), null_mut());
        }
        if h.is_null() {
            false
        } else {
            PostMessageW(h, msg, 0, 0) != 0
        }
    }
}

/// Current screen cursor position (physical px) for edge-hover detection.
pub fn cursor_pos() -> Option<(i32, i32)> {
    unsafe {
        let mut point: windows_sys::Win32::Foundation::POINT = std::mem::zeroed();
        if GetCursorPos(&mut point) != 0 {
            Some((point.x, point.y))
        } else {
            None
        }
    }
}

pub struct Monitor {
    pub device: String,
    /// Real monitor rectangle (rcMonitor) in physical px: (left, top, right, bottom).
    pub bounds: (i32, i32, i32, i32),
    pub work_area: (i32, i32, i32, i32),
    pub primary: bool,
}

/// Enumerate current displays rather than retaining handles across hot-plug/DPI changes.
pub fn monitors() -> Vec<Monitor> {
    unsafe extern "system" fn collect(
        monitor: HMONITOR,
        _: HDC,
        _: *mut RECT,
        data: LPARAM,
    ) -> BOOL {
        let mut info: MONITORINFOEXW = std::mem::zeroed();
        info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(monitor, &mut info.monitorInfo) != 0 {
            let end = info
                .szDevice
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(info.szDevice.len());
            let rc = info.monitorInfo.rcMonitor;
            let work = info.monitorInfo.rcWork;
            if rc.right > rc.left
                && rc.bottom > rc.top
                && work.left >= rc.left
                && work.top >= rc.top
                && work.right <= rc.right
                && work.bottom <= rc.bottom
                && work.right > work.left
                && work.bottom > work.top
            {
                (*(data as *mut Vec<Monitor>)).push(Monitor {
                    device: String::from_utf16_lossy(&info.szDevice[..end]),
                    bounds: (rc.left, rc.top, rc.right, rc.bottom),
                    work_area: (work.left, work.top, work.right, work.bottom),
                    primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
                });
            }
        }
        1
    }
    let mut result: Vec<Monitor> = Vec::new();
    let ok = unsafe {
        EnumDisplayMonitors(
            null_mut(),
            std::ptr::null(),
            Some(collect),
            &mut result as *mut Vec<Monitor> as LPARAM,
        )
    };
    if ok == 0 {
        result.clear();
    }
    result.sort_by(|a, b| a.device.cmp(&b.device));
    result
}

/// A missing/disconnected selection falls back to primary without losing the saved choice.
pub fn selected_monitor<'a>(monitors: &'a [Monitor], device: &str) -> Option<&'a Monitor> {
    monitors
        .iter()
        .find(|m| m.device == device)
        .or_else(|| monitors.iter().find(|m| m.primary))
        .or_else(|| monitors.first())
}

pub fn next_monitor<'a>(monitors: &'a [Monitor], device: &str) -> Option<&'a Monitor> {
    let current = selected_monitor(monitors, device)?;
    let index = monitors.iter().position(|m| m.device == current.device)?;
    Some(&monitors[(index + 1) % monitors.len()])
}

/// Bootstrap only; use the actual window scale once CPUI reports it.
pub fn system_scale_factor() -> f32 {
    let dpi = unsafe { GetDpiForSystem() };
    if dpi == 0 {
        1.0
    } else {
        dpi as f32 / 96.0
    }
}

/// Selected monitor work area in physical pixels: (left, top, right, bottom).
pub fn work_area(device: &str) -> Option<(i32, i32, i32, i32)> {
    selected_monitor(&monitors(), device).map(|m| m.work_area)
}

/// Windows' Accessibility → Animation effects preference. Fail closed: if the
/// setting cannot be read, present the final state without decorative motion.
pub fn animations_enabled() -> bool {
    let mut enabled: i32 = 0;
    unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            &mut enabled as *mut i32 as *mut c_void,
            0,
        ) != 0
            && enabled != 0
    }
}

/// Format a Unix-milliseconds timestamp as local "HH:MM".
pub fn local_hhmm(timestamp_ms: i64) -> String {
    // FILETIME ticks are 100 ns intervals since 1601-01-01.
    let ticks = (timestamp_ms + 11_644_473_600_000) * 10_000;
    let ft = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    let mut local = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let mut st = SYSTEMTIME {
        wYear: 0,
        wMonth: 0,
        wDayOfWeek: 0,
        wDay: 0,
        wHour: 0,
        wMinute: 0,
        wSecond: 0,
        wMilliseconds: 0,
    };
    unsafe {
        if FileTimeToLocalFileTime(&ft, &mut local) != 0
            && FileTimeToSystemTime(&local, &mut st) != 0
        {
            return format!("{:02}:{:02}", st.wHour, st.wMinute);
        }
    }
    String::new()
}

/// The process integrity RID (SECURITY_MANDATORY_*_RID), or None when
/// it cannot be read. Mirrors the Go build's `processDiagnostics`.
pub fn integrity_rid() -> Option<u32> {
    unsafe {
        let mut token: HANDLE = null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return None;
        }
        let mut len: u32 = 0;
        GetTokenInformation(token, TokenIntegrityLevel, null_mut(), 0, &mut len);
        if len == 0 {
            CloseHandle(token);
            return None;
        }
        let mut buf = vec![0u8; len as usize];
        let ok = GetTokenInformation(
            token,
            TokenIntegrityLevel,
            buf.as_mut_ptr() as *mut c_void,
            len,
            &mut len,
        );
        CloseHandle(token);
        if ok == 0 {
            return None;
        }
        // TOKEN_MANDATORY_LABEL begins with a SID_AND_ATTRIBUTES
        // whose first field is the SID pointer (into this buffer).
        let sid = *(buf.as_ptr() as *const *const u8);
        if sid.is_null() {
            return None;
        }
        // SID: Revision(1), SubAuthorityCount(1),
        // IdentifierAuthority(6), SubAuthority[count] as LE u32s.
        let count = *sid.add(1) as usize;
        if count == 0 {
            return None;
        }
        let rid_ptr = sid.add(8 + 4 * (count - 1)) as *const u32;
        Some(u32::from_le(*rid_ptr))
    }
}

/// User Downloads folder: Known Folder FOLDERID_Downloads, falling back to
/// `%USERPROFILE%\Downloads` when the shell lookup fails. Never the install
/// directory or the app's state/config folder.
pub fn downloads_dir() -> Result<std::path::PathBuf, String> {
    unsafe {
        let mut raw: windows_sys::core::PWSTR = std::ptr::null_mut();
        let hr = windows_sys::Win32::UI::Shell::SHGetKnownFolderPath(
            &windows_sys::Win32::UI::Shell::FOLDERID_Downloads,
            windows_sys::Win32::UI::Shell::KF_FLAG_DEFAULT as u32,
            std::ptr::null_mut(),
            &mut raw,
        );
        if hr >= 0 && !raw.is_null() {
            let mut len = 0usize;
            while *raw.add(len) != 0 {
                len += 1;
            }
            let path = String::from_utf16_lossy(std::slice::from_raw_parts(raw, len));
            windows_sys::Win32::System::Com::CoTaskMemFree(raw as *const c_void);
            if !path.is_empty() {
                return Ok(std::path::PathBuf::from(path));
            }
        } else if !raw.is_null() {
            windows_sys::Win32::System::Com::CoTaskMemFree(raw as *const c_void);
        }
    }
    match std::env::var_os("USERPROFILE") {
        Some(profile) if !profile.is_empty() => {
            Ok(std::path::PathBuf::from(profile).join("Downloads"))
        }
        _ => Err("Không xác định được thư mục Downloads của Windows.".into()),
    }
}

/// Open Explorer with the downloaded file selected (never executes the file).
pub fn reveal_in_explorer(path: &std::path::Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let arg = format!("/select,\"{}\"", path.display());
    std::process::Command::new("explorer.exe")
        .raw_arg(arg)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Không mở được thư mục Downloads: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn monitor_selection_cycles_and_falls_back_without_using_enumeration_indices() {
        let mut displays = vec![
            Monitor {
                device: "left".to_string(),
                bounds: (-1920, -200, 0, 840),
                work_area: (-1920, -200, 0, 840),
                primary: false,
            },
            Monitor {
                device: "primary".to_string(),
                bounds: (0, 0, 2560, 1400),
                work_area: (0, 0, 2560, 1400),
                primary: true,
            },
        ];
        assert_eq!(selected_monitor(&displays, "").unwrap().device, "primary");
        assert_eq!(next_monitor(&displays, "").unwrap().device, "left");
        assert_eq!(next_monitor(&displays, "left").unwrap().device, "primary");
        assert_eq!(
            selected_monitor(&displays, "left").unwrap().work_area,
            (-1920, -200, 0, 840)
        );
        displays.reverse();
        assert_eq!(selected_monitor(&displays, "left").unwrap().device, "left");
        displays.retain(|m| m.primary);
        assert_eq!(
            selected_monitor(&displays, "left").unwrap().device,
            "primary"
        );
        assert_eq!(next_monitor(&displays, "left").unwrap().device, "primary");
        displays[0].primary = false;
        assert_eq!(
            selected_monitor(&displays, "missing").unwrap().device,
            "primary"
        );
        assert!(selected_monitor(&[], "left").is_none());
        assert!(next_monitor(&[], "left").is_none());
    }

    #[test]
    fn native_monitor_enumeration_has_valid_device_names_and_work_areas() {
        assert!(system_scale_factor().is_finite() && system_scale_factor() > 0.0);
        let displays = monitors();
        assert!(!displays.is_empty(), "Windows returned no displays");
        assert_eq!(displays.iter().filter(|m| m.primary).count(), 1);
        for monitor in &displays {
            let (left, top, right, bottom) = monitor.work_area;
            assert!(!monitor.device.is_empty());
            assert!(right > left && bottom > top);
            println!(
                "{}: work_area={:?}, primary={}",
                monitor.device, monitor.work_area, monitor.primary
            );
            assert_eq!(work_area(&monitor.device), Some(monitor.work_area));
        }
    }

    #[test]
    fn posts_to_message_only_windows_used_by_the_tray() {
        use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DestroyWindow, PeekMessageW, RegisterClassExW,
            UnregisterClassW, MSG, PM_REMOVE, WM_APP, WNDCLASSEXW,
        };
        let name = format!("ZrustNotifyCpui.TestPost.{}", std::process::id());
        let class = wide(&name);
        unsafe {
            let instance = GetModuleHandleW(null_mut());
            let mut wc: WNDCLASSEXW = std::mem::zeroed();
            wc.cbSize = std::mem::size_of::<WNDCLASSEXW>() as u32;
            wc.lpfnWndProc = Some(DefWindowProcW);
            wc.hInstance = instance;
            wc.lpszClassName = class.as_ptr();
            assert_ne!(RegisterClassExW(&wc), 0);
            let hwnd = CreateWindowExW(
                0,
                class.as_ptr(),
                class.as_ptr(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                null_mut(),
                instance,
                null_mut(),
            );
            assert!(!hwnd.is_null());
            let posted = post_to_window(&name, WM_APP + 100);
            let mut msg: MSG = std::mem::zeroed();
            let received = PeekMessageW(&mut msg, hwnd, WM_APP + 100, WM_APP + 100, PM_REMOVE);
            DestroyWindow(hwnd);
            UnregisterClassW(class.as_ptr(), instance);
            assert!(posted, "message-only tray window was not found");
            assert_ne!(received, 0);
            assert_eq!(msg.message, WM_APP + 100);
        }
    }
}
