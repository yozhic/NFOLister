//! UTF-16 helpers for Win32 calls.

use std::path::Path;

use windows_sys::Win32::Globalization::{CP_ACP, MultiByteToWideChar};

/// NUL-terminated UTF-16.
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn wide_path(p: &Path) -> Vec<u16> {
    wide(&p.to_string_lossy())
}

/// UTF-16 without NUL, stops at the first NUL if any.
pub fn from_wide(s: &[u16]) -> String {
    let end = s.iter().position(|&c| c == 0).unwrap_or(s.len());
    String::from_utf16_lossy(&s[..end])
}

/// Read a NUL-terminated UTF-16 string from a raw pointer.
///
/// # Safety
/// `p` must be null or point to a NUL-terminated UTF-16 string.
pub unsafe fn from_wide_ptr(p: *const u16) -> String {
    if p.is_null() {
        return String::new();
    }
    let mut len = 0usize;
    unsafe {
        while *p.add(len) != 0 {
            len += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(p, len))
    }
}

/// Read a NUL-terminated ANSI (system code page) string from a raw pointer.
///
/// # Safety
/// `p` must be null or point to a NUL-terminated byte string.
pub unsafe fn from_ansi_ptr(p: *const u8) -> String {
    if p.is_null() {
        return String::new();
    }
    let mut len = 0usize;
    unsafe {
        while *p.add(len) != 0 {
            len += 1;
        }
    }
    if len == 0 {
        return String::new();
    }
    let mut buf = vec![0u16; len * 2 + 2];
    let n = unsafe { MultiByteToWideChar(CP_ACP, 0, p, len as i32, buf.as_mut_ptr(), buf.len() as i32) };
    if n <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..n as usize])
}
