//! Keyboard hook for the current thread (WH_KEYBOARD).
//!
//! Why: Lister and Total Commander handle some shortcuts before the key reaches
//! the plugin window (Ctrl+0, Ctrl+A in Quick View with Ctrl+Q). A thread hook
//! sees the key when it is taken from the message queue, before TC's own
//! shortcut handling. The hook acts only when the focus is in a NFOLister
//! window and only on the plugin shortcuts (viewer::hook_key); every other key
//! goes on unchanged. One hook per thread, removed with the last plugin window.

use std::sync::Mutex;

use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, HC_ACTION, SetWindowsHookExW, UnhookWindowsHookEx, WH_KEYBOARD,
};

use crate::viewer;

/// (thread id, hook handle, number of plugin windows in that thread)
static HOOKS: Mutex<Vec<(u32, isize, usize)>> = Mutex::new(Vec::new());

pub fn add() {
    let tid = unsafe { GetCurrentThreadId() };
    let Ok(mut hooks) = HOOKS.lock() else { return };
    if let Some(h) = hooks.iter_mut().find(|h| h.0 == tid) {
        h.2 += 1;
        return;
    }
    let hook = unsafe { SetWindowsHookExW(WH_KEYBOARD, Some(hook_proc), std::ptr::null_mut(), tid) };
    if !hook.is_null() {
        hooks.push((tid, hook as isize, 1));
    }
}

pub fn remove() {
    let tid = unsafe { GetCurrentThreadId() };
    let Ok(mut hooks) = HOOKS.lock() else { return };
    if let Some(i) = hooks.iter().position(|h| h.0 == tid) {
        hooks[i].2 -= 1;
        if hooks[i].2 == 0 {
            unsafe { UnhookWindowsHookEx(hooks[i].1 as _) };
            hooks.remove(i);
        }
    }
}

unsafe extern "system" fn hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // Bit 31 of lParam: 0 = key pressed, 1 = key released.
    if code == HC_ACTION as i32 && (lparam as u32) & 0x8000_0000 == 0 {
        let used = std::panic::catch_unwind(|| viewer::hook_key(wparam as u16)).unwrap_or(false);
        if used {
            return 1;
        }
    }
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
}
