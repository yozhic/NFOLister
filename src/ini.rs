//! Windows side of the settings: find wincmd.ini, lsplugin.ini and
//! NFOLister.ini, read and write keys, detect the theme of Total Commander.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_WRITE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE,
    GetFileAttributesW, INVALID_FILE_ATTRIBUTES, OPEN_EXISTING,
};
use windows_sys::Win32::System::Environment::{ExpandEnvironmentStringsW, GetEnvironmentVariableW};
use windows_sys::Win32::System::LibraryLoader::{
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, GetModuleFileNameW,
    GetModuleHandleExW,
};
use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows_sys::Win32::System::WindowsProgramming::{GetPrivateProfileStringW, WritePrivateProfileStringW};

use crate::config::{SECTION, Settings, tc_dark_mode};
use crate::paths;
use crate::wide::{from_wide, wide, wide_path};

pub const PLUGIN_INI_NAME: &str = "NFOLister.ini";

/// DefaultIniName from ListSetDefaultParams (normally lsplugin.ini).
static DEFAULT_INI: Mutex<Option<PathBuf>> = Mutex::new(None);

pub fn set_default_ini(path: Option<PathBuf>) {
    if let Ok(mut g) = DEFAULT_INI.lock() {
        *g = path;
    }
}

fn default_ini() -> Option<PathBuf> {
    DEFAULT_INI.lock().ok().and_then(|g| g.clone())
}

pub fn module_handle() -> windows_sys::Win32::Foundation::HMODULE {
    let mut h = std::ptr::null_mut();
    unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            module_handle as *const () as *const u16,
            &mut h,
        );
    }
    h
}

fn plugin_dir() -> Option<PathBuf> {
    let mut buf = vec![0u16; 1024];
    let n = unsafe { GetModuleFileNameW(module_handle(), buf.as_mut_ptr(), buf.len() as u32) } as usize;
    if n == 0 || n >= buf.len() {
        return None;
    }
    PathBuf::from(from_wide(&buf[..n])).parent().map(Path::to_path_buf)
}

fn env(name: &str) -> Option<String> {
    let name = wide(name);
    let mut buf = vec![0u16; 1024];
    let n = unsafe { GetEnvironmentVariableW(name.as_ptr(), buf.as_mut_ptr(), buf.len() as u32) } as usize;
    if n == 0 || n >= buf.len() {
        return None;
    }
    Some(from_wide(&buf[..n]))
}

fn expand_env(s: &str) -> String {
    let src = wide(s);
    let mut buf = vec![0u16; 2048];
    let n = unsafe { ExpandEnvironmentStringsW(src.as_ptr(), buf.as_mut_ptr(), buf.len() as u32) } as usize;
    if n == 0 || n > buf.len() {
        return s.to_string();
    }
    // n includes the terminating NUL.
    from_wide(&buf[..n.saturating_sub(1)])
}

pub fn file_exists(path: &Path) -> bool {
    let p = wide_path(path);
    let attr = unsafe { GetFileAttributesW(p.as_ptr()) };
    attr != INVALID_FILE_ATTRIBUTES && attr & FILE_ATTRIBUTE_DIRECTORY == 0
}

fn file_writable(path: &Path) -> bool {
    let p = wide_path(path);
    unsafe {
        let h = CreateFileW(
            p.as_ptr(),
            GENERIC_WRITE,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            std::ptr::null_mut(),
        );
        if h == INVALID_HANDLE_VALUE {
            false
        } else {
            CloseHandle(h);
            true
        }
    }
}

/// wincmd.ini that Total Commander uses: %COMMANDER_INI%, then fallbacks.
pub fn wincmd_ini() -> Option<PathBuf> {
    if let Some(p) = env("COMMANDER_INI").map(|v| PathBuf::from(expand_env(&v))) {
        if file_exists(&p) {
            return Some(p);
        }
    }
    if let Some(p) = default_ini().and_then(|d| d.parent().map(|dir| dir.join("wincmd.ini"))) {
        if file_exists(&p) {
            return Some(p);
        }
    }
    if let Some(p) = env("APPDATA").map(|a| PathBuf::from(a).join("GHISLER").join("wincmd.ini")) {
        if file_exists(&p) {
            return Some(p);
        }
    }
    None
}

/// lsplugin.ini: %APPDATA%\GHISLER\lsplugin.ini, then wincmd.ini
/// [ListerPlugins] RedirectSection, then DefaultIniName from Total Commander.
fn lsplugin_ini(wincmd: Option<&Path>) -> Option<PathBuf> {
    if let Some(p) = env("APPDATA").map(|a| PathBuf::from(a).join("GHISLER").join("lsplugin.ini")) {
        if file_exists(&p) {
            return Some(p);
        }
    }
    if let Some(w) = wincmd {
        if let Some(v) = read_string(w, "ListerPlugins", "RedirectSection") {
            if let Some(p) = paths::resolve_redirect(&expand_env(&v), w) {
                if file_exists(&p) {
                    return Some(p);
                }
            }
        }
    }
    default_ini().filter(|p| file_exists(p))
}

pub fn read_string(file: &Path, section: &str, key: &str) -> Option<String> {
    let f = wide_path(file);
    let s = wide(section);
    let k = wide(key);
    let def = wide("");
    let mut buf = vec![0u16; 1024];
    let n = unsafe {
        GetPrivateProfileStringW(s.as_ptr(), k.as_ptr(), def.as_ptr(), buf.as_mut_ptr(), buf.len() as u32, f.as_ptr())
    } as usize;
    if n == 0 {
        return None;
    }
    Some(from_wide(&buf[..n]))
}

fn write_string(file: &Path, section: &str, key: &str, value: &str) -> bool {
    let f = wide_path(file);
    let s = wide(section);
    let k = wide(key);
    let v = wide(value);
    unsafe { WritePrivateProfileStringW(s.as_ptr(), k.as_ptr(), v.as_ptr(), f.as_ptr()) != 0 }
}

/// Settings files for one Lister window.
#[derive(Clone, Debug, Default)]
pub struct Store {
    pub read: Vec<PathBuf>,
    pub target: Option<PathBuf>,
    /// All candidates in priority order, used if writing to `target` fails.
    fallbacks: Vec<PathBuf>,
}

impl Store {
    pub fn locate() -> Store {
        let wincmd = wincmd_ini();
        let plugin = plugin_dir().map(|d| d.join(PLUGIN_INI_NAME));
        let ls = lsplugin_ini(wincmd.as_deref());
        let side = wincmd.as_ref().and_then(|w| w.parent().map(|d| d.join(PLUGIN_INI_NAME)));
        let (read, target) = paths::plan(plugin, ls.clone(), side.clone(), file_exists, file_writable);
        let fallbacks = [ls, side].into_iter().flatten().collect();
        Store { read, target, fallbacks }
    }

    pub fn get(&self, key: &str) -> Option<String> {
        self.read.iter().find_map(|f| read_string(f, SECTION, key))
    }

    pub fn load(&self) -> Settings {
        Settings::from_lookup(|k| self.get(k))
    }

    /// Write one key. On failure, try the next candidates and remember the one that worked.
    pub fn set(&mut self, key: &str, value: &str) {
        let mut tried: Vec<PathBuf> = Vec::new();
        let candidates: Vec<PathBuf> = self.target.iter().chain(self.fallbacks.iter()).cloned().collect();
        for f in candidates {
            if tried.contains(&f) {
                continue;
            }
            if write_string(&f, SECTION, key, value) {
                if self.target.as_ref() != Some(&f) {
                    self.target = Some(f.clone());
                }
                if !self.read.contains(&f) {
                    self.read.insert(0, f);
                } else if self.read.first() != Some(&f) {
                    self.read.retain(|x| x != &f);
                    self.read.insert(0, f);
                }
                return;
            }
            tried.push(f);
        }
    }
}

/// Windows app theme: HKCU\...\Themes\Personalize AppsUseLightTheme = 0 means dark.
pub fn system_is_dark() -> bool {
    let key = wide("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
    let name = wide("AppsUseLightTheme");
    let mut value: u32 = 1;
    let mut size = std::mem::size_of::<u32>() as u32;
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            &mut value as *mut u32 as *mut _,
            &mut size,
        )
    };
    rc == 0 && value == 0
}

/// Theme of Total Commander from wincmd.ini [Configuration] DarkMode.
pub fn tc_is_dark() -> bool {
    let value = wincmd_ini()
        .and_then(|w| read_string(&w, "Configuration", "DarkMode"))
        .and_then(|v| v.trim().parse::<i32>().ok());
    tc_dark_mode(value, system_is_dark)
}
