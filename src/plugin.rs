//! Exported WLX functions (Lister plugin interface 2.13, listplug.h).

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;

use windows_sys::Win32::Foundation::HWND;

use crate::ini;
use crate::viewer;
use crate::wide::{from_ansi_ptr, from_wide_ptr};

pub const LISTPLUGIN_OK: i32 = 0;
pub const LISTPLUGIN_ERROR: i32 = 1;

pub const LC_COPY: i32 = 1;
pub const LC_NEWPARAMS: i32 = 2;
pub const LC_SELECTALL: i32 = 3;
pub const LC_SETPERCENT: i32 = 4;

pub const LCP_DARKMODE: i32 = 128;

pub const LCS_FINDFIRST: i32 = 1;
pub const LCS_MATCHCASE: i32 = 2;
pub const LCS_WHOLEWORDS: i32 = 4;
pub const LCS_BACKWARDS: i32 = 8;

pub const ITM_PERCENT: u32 = 0xFFFE;

const DETECT_STRING: &str = "EXT=\"NFO\" | EXT=\"DIZ\"";

#[repr(C)]
pub struct ListDefaultParamStruct {
    pub size: i32,
    pub plugin_interface_version_low: u32,
    pub plugin_interface_version_hi: u32,
    pub default_ini_name: [u8; 260],
}

fn guard<T>(fallback: T, f: impl FnOnce() -> T) -> T {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or(fallback)
}

#[unsafe(no_mangle)]
pub extern "system" fn ListLoadW(parent: HWND, file_to_load: *const u16, show_flags: i32) -> HWND {
    guard(std::ptr::null_mut(), || {
        let path = PathBuf::from(unsafe { from_wide_ptr(file_to_load) });
        let r = viewer::create(parent, &path, show_flags).unwrap_or(std::ptr::null_mut());
        dlog!("ListLoadW parent={parent:?} file={} flags={show_flags:#x} -> {r:?}", path.display());
        r
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn ListLoadNextW(parent: HWND, list_win: HWND, file_to_load: *const u16, show_flags: i32) -> i32 {
    guard(LISTPLUGIN_ERROR, || {
        let _ = parent;
        let path = PathBuf::from(unsafe { from_wide_ptr(file_to_load) });
        let r = if viewer::load_next(list_win, &path, show_flags) { LISTPLUGIN_OK } else { LISTPLUGIN_ERROR };
        dlog!("ListLoadNextW parent={parent:?} win={list_win:?} file={} flags={show_flags:#x} -> {r}", path.display());
        r
    })
}

// ANSI functions. 32-bit Total Commander requires ListLoad: a plugin with only
// the W functions is "not a valid plugin" (help: unicode_support.htm). On NT
// systems TC calls the W functions; these are a fallback and convert the path.

#[unsafe(no_mangle)]
pub extern "system" fn ListLoad(parent: HWND, file_to_load: *const u8, show_flags: i32) -> HWND {
    guard(std::ptr::null_mut(), || {
        let path = PathBuf::from(unsafe { from_ansi_ptr(file_to_load) });
        let r = viewer::create(parent, &path, show_flags).unwrap_or(std::ptr::null_mut());
        dlog!("ListLoad (ANSI) file={} flags={show_flags:#x} -> {r:?}", path.display());
        r
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn ListLoadNext(parent: HWND, list_win: HWND, file_to_load: *const u8, show_flags: i32) -> i32 {
    guard(LISTPLUGIN_ERROR, || {
        let _ = parent;
        let path = PathBuf::from(unsafe { from_ansi_ptr(file_to_load) });
        let r = if viewer::load_next(list_win, &path, show_flags) { LISTPLUGIN_OK } else { LISTPLUGIN_ERROR };
        dlog!("ListLoadNext (ANSI) win={list_win:?} file={} flags={show_flags:#x} -> {r}", path.display());
        r
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn ListSearchText(list_win: HWND, search_string: *const u8, search_parameter: i32) -> i32 {
    guard(LISTPLUGIN_ERROR, || {
        let needle = unsafe { from_ansi_ptr(search_string) };
        if viewer::search(list_win, &needle, search_parameter) { LISTPLUGIN_OK } else { LISTPLUGIN_ERROR }
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn ListCloseWindow(list_win: HWND) {
    guard((), || {
        dlog!("ListCloseWindow win={list_win:?}");
        viewer::close(list_win)
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn ListGetDetectString(detect_string: *mut u8, maxlen: i32) {
    guard((), || {
        if detect_string.is_null() || maxlen <= 0 {
            return;
        }
        let bytes = DETECT_STRING.as_bytes();
        let n = bytes.len().min(maxlen as usize - 1);
        unsafe {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), detect_string, n);
            *detect_string.add(n) = 0;
        }
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn ListSearchTextW(list_win: HWND, search_string: *const u16, search_parameter: i32) -> i32 {
    guard(LISTPLUGIN_ERROR, || {
        let needle = unsafe { from_wide_ptr(search_string) };
        if viewer::search(list_win, &needle, search_parameter) { LISTPLUGIN_OK } else { LISTPLUGIN_ERROR }
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn ListSendCommand(list_win: HWND, command: i32, parameter: i32) -> i32 {
    guard(LISTPLUGIN_ERROR, || {
        let r = if viewer::command(list_win, command, parameter) { LISTPLUGIN_OK } else { LISTPLUGIN_ERROR };
        dlog!("ListSendCommand win={list_win:?} cmd={command} param={parameter:#x} -> {r}");
        r
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn ListSetDefaultParams(dps: *const ListDefaultParamStruct) {
    guard((), || {
        if dps.is_null() {
            return;
        }
        let name = unsafe { &(*dps).default_ini_name };
        if name.contains(&0) {
            let path = unsafe { from_ansi_ptr(name.as_ptr()) };
            if !path.is_empty() {
                ini::set_default_ini(Some(PathBuf::from(path)));
            }
        }
    })
}
