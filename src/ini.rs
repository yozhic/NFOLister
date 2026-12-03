//! Windows side of the settings: find wincmd.ini and NFOLister.ini, read and write keys.
//! NFOLister.ini is read and written in UTF-8 by our own code (inifile.rs);
//! wincmd.ini (a Total Commander file) is read with the Windows ini functions.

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
use windows_sys::Win32::Globalization::{CP_ACP, MultiByteToWideChar};
use windows_sys::Win32::System::WindowsProgramming::GetPrivateProfileStringW;

use crate::config::Settings;
use crate::inifile::{self, IniFile};
use crate::paths;
use crate::wide::{from_wide, wide, wide_path};

pub const PLUGIN_INI_NAME: &str = "NFOLister.ini";

/// DefaultIniName from ListSetDefaultParams (normally lsplugin.ini); used only to
/// find wincmd.ini when %COMMANDER_INI% is not set.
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

/// Load the interface language (`code` = three letters; "eng" = built-in).
pub fn load_language(code: &str) {
    let map = if code == "eng" {
        None
    } else {
        let path = plugin_dir().map(|d| d.join("langs").join(format!("{code}.lng")));
        match path.as_ref().and_then(|p| std::fs::read(p).ok()) {
            Some(bytes) => Some(crate::i18n::parse(&String::from_utf8_lossy(&bytes))),
            None => {
                dlog!("language file not found: {:?}", path);
                None
            }
        }
    };
    crate::i18n::set(map);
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

pub const SAMPLE_INI_NAME: &str = "NFOLister.sample.ini";

/// No NFOLister.ini anywhere: copy NFOLister.sample.ini from the plugin folder,
/// first to the plugin folder, then (read-only folder) next to wincmd.ini.
fn create_from_sample(plugin_ini: Option<&Path>, side_ini: Option<&Path>) {
    let exists = |p: Option<&Path>| p.is_some_and(file_exists);
    if exists(plugin_ini) || exists(side_ini) {
        return;
    }
    let Some(sample) = plugin_dir().map(|d| d.join(SAMPLE_INI_NAME)).filter(|p| file_exists(p)) else { return };
    for target in [plugin_ini, side_ini].into_iter().flatten() {
        if std::fs::copy(&sample, target).is_ok() {
            dlog!("created {} from {}", target.display(), sample.display());
            return;
        }
    }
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

/// Bytes in the system ANSI code page to text (old NFOLister.ini files).
fn ansi_to_string(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return String::new();
    }
    let n = unsafe { MultiByteToWideChar(CP_ACP, 0, bytes.as_ptr(), bytes.len() as i32, std::ptr::null_mut(), 0) };
    if n <= 0 {
        return String::from_utf8_lossy(bytes).into_owned();
    }
    let mut buf = vec![0u16; n as usize];
    unsafe { MultiByteToWideChar(CP_ACP, 0, bytes.as_ptr(), bytes.len() as i32, buf.as_mut_ptr(), n) };
    String::from_utf16_lossy(&buf)
}

/// NFOLister.ini parsed; None if the file can't be read.
fn read_ini(file: &Path) -> Option<IniFile> {
    let bytes = std::fs::read(file).ok()?;
    Some(IniFile::parse(&inifile::decode(&bytes, &ansi_to_string)))
}

/// Change one key and save the file in UTF-8 (a missing file is created).
fn write_string(file: &Path, section: &str, key: &str, value: &str) -> bool {
    let mut ini = if file_exists(file) {
        match read_ini(file) {
            Some(f) => f,
            None => return false,
        }
    } else {
        IniFile::empty()
    };
    ini.set(section, key, value);
    match std::fs::write(file, ini.to_bytes()) {
        Ok(()) => true,
        Err(e) => {
            dlog!("write {} failed: {e}", file.display());
            false
        }
    }
}

/// Settings files for one Lister window.
#[derive(Clone, Debug, Default)]
pub struct Store {
    pub read: Vec<PathBuf>,
    pub target: Option<PathBuf>,
    /// Used if writing to `target` fails.
    fallback: Option<PathBuf>,
    wincmd: Option<PathBuf>,
}

impl Store {
    pub fn locate() -> Store {
        let wincmd = wincmd_ini();
        let plugin = plugin_dir().map(|d| d.join(PLUGIN_INI_NAME));
        let side = wincmd.as_ref().and_then(|w| w.parent().map(|d| d.join(PLUGIN_INI_NAME)));
        create_from_sample(plugin.as_deref(), side.as_deref());
        let (read, target) = paths::plan(plugin, side.clone(), file_exists, file_writable);
        Store { read, target, fallback: side, wincmd }
    }

    /// Settings from NFOLister.ini; the theme "TC Panels" from wincmd.ini.
    pub fn load(&self) -> Settings {
        let files: Vec<IniFile> = self.read.iter().filter_map(|f| read_ini(f)).collect();
        Settings::from_lookup(
            |s, k| files.iter().find_map(|f| f.get(s, k)),
            |s, k| self.wincmd.as_ref().and_then(|w| read_string(w, s, k)),
        )
    }

    /// Write one key. On failure, try the fallback and remember the one that worked.
    pub fn set(&mut self, section: &str, key: &str, value: &str) {
        let candidates: Vec<PathBuf> = self.target.iter().chain(self.fallback.iter()).cloned().collect();
        for f in candidates {
            if write_string(&f, section, key, value) {
                self.target = Some(f.clone());
                self.read.retain(|x| x != &f);
                self.read.insert(0, f);
                return;
            }
        }
    }
}
