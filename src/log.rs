//! Diagnostic log: [Preferences] DebugLog=1 writes the calls from Total Commander
//! (ListLoadW, ListLoadNextW, ListCloseWindow, …) and the keys that reach the
//! plugin to %TEMP%\NFOLister.log. Off by default.

use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};

static ENABLED: AtomicBool = AtomicBool::new(false);

pub fn set_enabled(on: bool) {
    ENABLED.store(on, Ordering::Relaxed);
}

pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

/// Called by `dlog!` after the `enabled()` check.
pub fn write(msg: std::fmt::Arguments) {
    let Some(dir) = std::env::var_os("TEMP").or_else(|| std::env::var_os("TMP")) else { return };
    let path = std::path::Path::new(&dir).join("NFOLister.log");
    let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) else { return };
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let bits = if cfg!(target_pointer_width = "64") { 64 } else { 32 };
    let _ = writeln!(f, "{ms} [{bits}] {msg}");
}

/// `dlog!("ListLoadW {}", x)` — writes only when the log is on.
#[macro_export]
macro_rules! dlog {
    ($($arg:tt)*) => {
        if $crate::log::enabled() {
            $crate::log::write(format_args!($($arg)*));
        }
    };
}
