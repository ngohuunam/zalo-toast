//! Small Win32 helpers shared by the app and tray modules:
//! single-instance mutex, window lookup, the primary work area,
//! local-time formatting and the process integrity level (used by
//! the tray-failure hint).

use std::ffi::c_void;
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, FILETIME, HANDLE, RECT, SYSTEMTIME,
};
use windows_sys::Win32::Security::{GetTokenInformation, TokenIntegrityLevel, TOKEN_QUERY};
use windows_sys::Win32::Storage::FileSystem::FileTimeToLocalFileTime;
use windows_sys::Win32::System::Threading::{CreateMutexW, GetCurrentProcess, OpenProcessToken};
use windows_sys::Win32::System::Time::FileTimeToSystemTime;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowW, PostMessageW, SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION, SPI_GETWORKAREA,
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

/// Create the named mutex. The returned flag is true when another
/// instance already owns it.
pub fn create_mutex(name: &str) -> (HANDLE, bool) {
    let w = wide(name);
    unsafe {
        let h = CreateMutexW(null_mut(), 0, w.as_ptr());
        let exists = GetLastError() == ERROR_ALREADY_EXISTS;
        (h, exists)
    }
}

/// Post a message to the (hidden) window of the given class, if it
/// exists. Used by a second instance to activate the first.
pub fn post_to_window(class: &str, msg: u32) -> bool {
    let w = wide(class);
    unsafe {
        let h = FindWindowW(w.as_ptr(), null_mut());
        if h.is_null() {
            false
        } else {
            PostMessageW(h, msg, 0, 0) != 0
        }
    }
}

/// The primary monitor's work area in physical pixels:
/// (left, top, right, bottom).
pub fn work_area() -> Option<(i32, i32, i32, i32)> {
    let mut rc = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    let ok = unsafe {
        SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut rc as *mut RECT as *mut c_void, 0)
    };
    if ok == 0 {
        None
    } else {
        Some((rc.left, rc.top, rc.right, rc.bottom))
    }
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
