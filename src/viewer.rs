//! The Lister child window: loading, drawing (rendered and classic), scrolling,
//! selection, search, status bar and the charset menu.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use infekt_core::nfo_data::NfoData;
use infekt_core::nfo_renderer_grid::NfoRendererBlockShape as Shape;

use windows_sys::Win32::Foundation::{GlobalFree, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
use windows_sys::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows_sys::Win32::System::Ole::CF_UNICODETEXT;
use windows_sys::Win32::UI::Controls::{SetScrollInfo, SetWindowTheme};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::config::{
    CHARSETS, Color, KEY_CHARSET, KEY_CURRENT_THEME, KEY_MODE, KEY_ZOOM, SEC_CACHE, SEC_THEMES, Settings, StatusPalette,
    ThemeId, UiTheme, ViewMode, ViewPalette, ZOOM_DEFAULT, ZOOM_FINE, ZOOM_MAX,
    ZOOM_MIN, clamp_zoom, mix, zoom_step_down, zoom_step_up,
};
use crate::i18n::{CHARSET_KEYS, tr, trf};
use crate::keyhook;
use crate::glow::Mask;
use crate::ini::{self, Store};
use crate::plugin::*;
use crate::textops::{self, Hit, Pos, SearchOptions};
use crate::wide::wide;

#[path = "export.rs"]
mod export;

const CLASS_NAME: &str = "NFOListerWindow";
/// Largest cached document picture (pixels): 16 M = 64 MB at 32 bits.
const CACHE_MAX_PIXELS: i64 = 16 * 1024 * 1024;
const MK_SHIFT_FLAG: u32 = 0x0004;
const WM_MOUSELEAVE_MSG: u32 = 0x02A3;
const MK_CONTROL_FLAG: u32 = 0x0008;
const ZOOM_CLASS_NAME: &str = "NFOListerZoomPopup";
// Context menu commands.
const CMD_COPY: usize = 1;
const CMD_SELECT_ALL_TEXT: usize = 2;
const CMD_SELECT_ALL: usize = 3;
const CMD_COPY_LINK: usize = 4;
const CMD_EXPORT_PNG: usize = 10;
const CMD_EXPORT_PNG_TRANSPARENT: usize = 11;
const CMD_EXPORT_HTML: usize = 12;
const CMD_EXPORT_HTML_CANVAS: usize = 13;
const CMD_EXPORT_PDF: usize = 14;
const CMD_EXPORT_PDF_DIN: usize = 15;
static LIVE_WINDOWS: AtomicUsize = AtomicUsize::new(0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StatusItem {
    Rendered,
    Classic,
    Theme,
    Zoom,
    Charset,
}

/// What is selected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SelMode {
    /// Mouse, search, Ctrl+Shift+A: characters from sel_a to sel_b, text and blocks.
    Stream,
    /// Ctrl+A: all text, no blocks.
    AllText,
    /// Triple click: the text of one line, no blocks.
    RowText(usize),
}

/// Parts of the zoom popup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ZoomPart {
    Minus,
    Track,
    Plus,
}

/// Work that must run after the borrow of the viewer ends, because it sends
/// messages back to our window (menus, focus, shell).
enum Deferred {
    None,
    CharsetMenu(i32, i32),
    ThemeMenu(i32, i32),
    /// Screen rectangle of the zoom item.
    ZoomPopup(RECT),
    /// Screen point, link under the mouse.
    ContextMenu(i32, i32, Option<String>),
    OpenUrl(String),
}

struct LinkSpan {
    row: usize,
    c0: usize,
    c1: usize,
    url: String,
}

struct Fonts {
    classic: HFONT,
    classic_link: HFONT,
    rendered: HFONT,
    rendered_link: HFONT,
    status: HFONT,
}

impl Fonts {
    fn delete(&mut self) {
        for f in [self.classic, self.classic_link, self.rendered, self.rendered_link, self.status] {
            if !f.is_null() {
                unsafe { DeleteObject(f) };
            }
        }
    }
}

struct Viewer {
    hwnd: HWND,
    parent: HWND,
    vbar: HWND,
    hbar: HWND,

    store: Store,
    settings: Settings,
    mode: ViewMode,
    charset: usize,
    dark: bool,
    /// Colours of the text area (current colour theme, light or dark).
    pal: ViewPalette,
    /// Colours of the status bar and the zoom slider.
    spal: StatusPalette,

    file: PathBuf,
    nfo: NfoData,
    lines: Vec<Vec<char>>,
    cols: usize,
    links: Vec<LinkSpan>,
    error: Option<String>,

    dpi: i32,
    fonts: Fonts,
    classic_cell: (i32, i32),
    rendered_cell: (i32, i32),
    status_h: i32,

    top: i32,
    left: i32,
    view: RECT,
    wheel_rest: i32,
    zoom_rest: i32,
    /// Zoom in percent.
    zoom: i32,
    /// Font smoothing of the text area: ClearType on screen, greyscale for export.
    font_quality: u8,
    /// The whole document drawn once (background, glow, blocks, text): scrolling
    /// only copies the visible part. (bitmap, width, height, pad): the picture has
    /// `pad` pixels on each side for the glow. None = draw again.
    cache: Option<(HBITMAP, i32, i32, i32)>,
    /// Values as in NFOLister.ini: Mode, Charset, Zoom, theme (see save_settings).
    saved: (ViewMode, usize, i32, ThemeId),
    /// Double click + drag: the first word (start, end); the selection grows by words.
    word_drag: Option<(Pos, Pos)>,
    sel_mode: SelMode,
    /// Time and point of the last double click (for the triple click).
    last_dblclk: Option<(u32, i32, i32)>,
    zoom_popup: HWND,
    zoom_drag: bool,
    zoom_hover: Option<ZoomPart>,

    sel_a: Pos,
    sel_b: Pos,
    selecting: bool,
    press_link: Option<String>,
    last_hit: Option<Hit>,

    status_items: Vec<(RECT, StatusItem)>,
    hover: Option<StatusItem>,
    tracking_leave: bool,
    last_percent: i32,
}

// ---------------------------------------------------------------------------
// Small helpers

fn scale(v: i32, dpi: i32) -> i32 {
    (v * dpi + 48) / 96
}

fn rect(l: i32, t: i32, r: i32, b: i32) -> RECT {
    RECT { left: l, top: t, right: r, bottom: b }
}

fn in_rect(r: &RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

fn fill(dc: HDC, r: &RECT, color: u32) {
    unsafe {
        let b = CreateSolidBrush(color);
        FillRect(dc, r, b);
        DeleteObject(b);
    }
}

fn make_font(face: &str, height: i32, underline: bool, quality: u8) -> HFONT {
    let mut lf: LOGFONTW = unsafe { std::mem::zeroed() };
    lf.lfHeight = height;
    lf.lfWeight = FW_NORMAL as i32;
    lf.lfUnderline = underline as u8;
    lf.lfCharSet = DEFAULT_CHARSET as _;
    lf.lfOutPrecision = OUT_DEFAULT_PRECIS as _;
    lf.lfClipPrecision = CLIP_DEFAULT_PRECIS as _;
    lf.lfQuality = quality;
    lf.lfPitchAndFamily = (FIXED_PITCH as u32 | FF_MODERN as u32) as u8;
    for (i, c) in face.encode_utf16().take(31).enumerate() {
        lf.lfFaceName[i] = c;
    }
    unsafe { CreateFontIndirectW(&lf) }
}

fn text_metrics(font: HFONT) -> (i32, i32) {
    unsafe {
        let dc = GetDC(std::ptr::null_mut());
        let old = SelectObject(dc, font);
        let mut tm: TEXTMETRICW = std::mem::zeroed();
        GetTextMetricsW(dc, &mut tm);
        SelectObject(dc, old);
        ReleaseDC(std::ptr::null_mut(), dc);
        (tm.tmAveCharWidth.max(1), tm.tmHeight.max(1))
    }
}

fn text_width(dc: HDC, s: &str) -> i32 {
    let w: Vec<u16> = s.encode_utf16().collect();
    let mut sz = SIZE { cx: 0, cy: 0 };
    unsafe { GetTextExtentPoint32W(dc, w.as_ptr(), w.len() as i32, &mut sz) };
    sz.cx
}

/// Down chevron (⌄) centred at (cx, cy): right angle, anti-aliased by hand
/// (each pixel = mix of `back` and `color` by its coverage).
fn draw_chevron(dc: HDC, cx: i32, cy: i32, dpi: i32, color: u32, back: u32) {
    let half = (4.5 * dpi as f32 / 96.0).max(3.0);
    let stroke = (0.5 * dpi as f32 / 96.0).max(0.5);
    for (x, y, cov) in crate::shapes::chevron(cx, cy, half, stroke) {
        unsafe { SetPixelV(dc, x, y, mix(back, color, cov as u32)) };
    }
}

fn draw_text(dc: HDC, s: &str, r: &RECT, flags: u32) {
    let mut w: Vec<u16> = s.encode_utf16().collect();
    let mut r = *r;
    unsafe { DrawTextW(dc, w.as_mut_ptr(), w.len() as i32, &mut r, flags) };
}

fn screen_dpi() -> i32 {
    unsafe {
        let dc = GetDC(std::ptr::null_mut());
        let dpi = GetDeviceCaps(dc, LOGPIXELSY as _);
        ReleaseDC(std::ptr::null_mut(), dc);
        if dpi > 0 { dpi } else { 96 }
    }
}

#[cfg(target_pointer_width = "64")]
unsafe fn set_ptr(hwnd: HWND, p: *mut Viewer) {
    unsafe { SetWindowLongPtrW(hwnd, 0, p as isize) };
}
#[cfg(target_pointer_width = "64")]
unsafe fn get_ptr(hwnd: HWND) -> *mut Viewer {
    unsafe { GetWindowLongPtrW(hwnd, 0) as *mut Viewer }
}
#[cfg(target_pointer_width = "32")]
unsafe fn set_ptr(hwnd: HWND, p: *mut Viewer) {
    unsafe { SetWindowLongW(hwnd, 0, p as i32) };
}
#[cfg(target_pointer_width = "32")]
unsafe fn get_ptr(hwnd: HWND) -> *mut Viewer {
    unsafe { GetWindowLongW(hwnd, 0) as usize as *mut Viewer }
}

fn viewer_of(hwnd: HWND) -> Option<&'static mut Viewer> {
    if hwnd.is_null() {
        return None;
    }
    let class = class_name_of(hwnd);
    if class != CLASS_NAME {
        return None;
    }
    let p = unsafe { get_ptr(hwnd) };
    if p.is_null() { None } else { Some(unsafe { &mut *p }) }
}

fn class_name_of(hwnd: HWND) -> String {
    let mut buf = [0u16; 64];
    let n = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

/// Rectangle of a block shape in the cell (x, y, cw, ch) and its density:
/// 0 = full, 1 = light shade, 2 = medium shade, 3 = dark shade.
fn block_rect(shape: &Shape, x: i32, y: i32, cw: i32, ch: i32) -> Option<(RECT, usize)> {
    let full = rect(x, y, x + cw, y + ch);
    Some(match shape {
        Shape::FullBlock => (full, 0),
        Shape::FullBlockLightShade => (full, 1),
        Shape::FullBlockMediumShade => (full, 2),
        Shape::FullBlockDarkShade => (full, 3),
        Shape::LowerHalf => (rect(x, y + ch / 2, x + cw, y + ch), 0),
        Shape::UpperHalf => (rect(x, y, x + cw, y + ch / 2), 0),
        Shape::LeftHalf => (rect(x, y, x + cw / 2, y + ch), 0),
        Shape::RightHalf => (rect(x + cw / 2, y, x + cw, y + ch), 0),
        Shape::BlackSquare | Shape::BlackSquareSmall => {
            let side = if *shape == Shape::BlackSquare { cw * 3 / 4 } else { cw / 2 }.max(1);
            let sx = x + (cw - side) / 2;
            let sy = y + (ch - side) / 2;
            (rect(sx, sy, sx + side, sy + side), 0)
        }
        _ => return None,
    })
}

/// Share of the block colour for each density (see block_rect).
const DENSITY: [u32; 4] = [255, 64, 128, 192];

/// Brushes for the block densities: `block` mixed into `back`.
fn block_brushes(back: Color, block: Color) -> [HBRUSH; 4] {
    unsafe {
        [
            CreateSolidBrush(block),
            CreateSolidBrush(mix(back, block, DENSITY[1])),
            CreateSolidBrush(mix(back, block, DENSITY[2])),
            CreateSolidBrush(mix(back, block, DENSITY[3])),
        ]
    }
}

fn delete_brushes(brushes: [HBRUSH; 4]) {
    for b in brushes {
        unsafe { DeleteObject(b) };
    }
}

/// Menu and status bar name of a colour theme: built-in names are translated.
fn theme_name(t: &crate::config::Theme) -> String {
    match t.id {
        ThemeId::Default => tr("ThemeDefault"),
        ThemeId::TcPanels => tr("ThemeTCPanels"),
        ThemeId::Ini(_) => t.name.clone(),
    }
}

fn safe_url(url: &str) -> bool {
    let u = url.to_ascii_lowercase();
    ["http://", "https://", "ftp://", "mailto:"].iter().any(|p| u.starts_with(p))
}

// ---------------------------------------------------------------------------
// Window class

fn ensure_class() -> bool {
    let name = wide(CLASS_NAME);
    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: CS_DBLCLKS,
        lpfnWndProc: Some(wnd_proc),
        cbClsExtra: 0,
        cbWndExtra: std::mem::size_of::<usize>() as i32,
        hInstance: ini::module_handle(),
        hIcon: std::ptr::null_mut(),
        hCursor: std::ptr::null_mut(),
        hbrBackground: std::ptr::null_mut(),
        lpszMenuName: std::ptr::null(),
        lpszClassName: name.as_ptr(),
        hIconSm: std::ptr::null_mut(),
    };
    let ok = |atom: u16| atom != 0 || unsafe { windows_sys::Win32::Foundation::GetLastError() } == 1410;
    // ERROR_CLASS_ALREADY_EXISTS (1410) is fine: another Lister window is open.
    if !ok(unsafe { RegisterClassExW(&wc) }) {
        return false;
    }
    let zname = wide(ZOOM_CLASS_NAME);
    let zc = WNDCLASSEXW {
        style: CS_DROPSHADOW,
        lpfnWndProc: Some(zoom_wnd_proc),
        lpszClassName: zname.as_ptr(),
        hCursor: unsafe { LoadCursorW(std::ptr::null_mut(), IDC_ARROW) },
        ..wc
    };
    ok(unsafe { RegisterClassExW(&zc) })
}

fn release_class() {
    if LIVE_WINDOWS.fetch_sub(1, Ordering::SeqCst) == 1 {
        let name = wide(CLASS_NAME);
        let zname = wide(ZOOM_CLASS_NAME);
        unsafe {
            UnregisterClassW(name.as_ptr(), ini::module_handle());
            UnregisterClassW(zname.as_ptr(), ini::module_handle());
        }
    }
}

// ---------------------------------------------------------------------------
// Public entry points used by plugin.rs

pub fn create(parent: HWND, path: &Path, show_flags: i32) -> Option<HWND> {
    let store = Store::locate();
    let settings = store.load();
    crate::log::set_enabled(settings.debug_log);
    ini::load_language(&settings.language);

    let mut nfo = NfoData::new();
    nfo.set_charset(CHARSETS[settings.charset].2);
    let error = match nfo.load_from_file(path) {
        Ok(()) => None,
        // Auto detection failed: let Lister try other plugins or its own viewer.
        Err(_) if settings.charset == 0 => return None,
        Err(e) => Some(e),
    };

    if !ensure_class() {
        return None;
    }

    let mut pr = rect(0, 0, 0, 0);
    unsafe { GetClientRect(parent, &mut pr) };
    let name = wide(CLASS_NAME);
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            name.as_ptr(),
            std::ptr::null(),
            WS_CHILD | WS_VISIBLE | WS_CLIPCHILDREN,
            0,
            0,
            pr.right - pr.left,
            pr.bottom - pr.top,
            parent,
            std::ptr::null_mut(),
            ini::module_handle(),
            std::ptr::null(),
        )
    };
    if hwnd.is_null() {
        if LIVE_WINDOWS.load(Ordering::SeqCst) == 0 {
            let name = wide(CLASS_NAME);
            unsafe { UnregisterClassW(name.as_ptr(), ini::module_handle()) };
        }
        return None;
    }
    LIVE_WINDOWS.fetch_add(1, Ordering::SeqCst);
    keyhook::add();

    let sb_class = wide("SCROLLBAR");
    let make_bar = |style: i32| unsafe {
        CreateWindowExW(
            0,
            sb_class.as_ptr(),
            std::ptr::null(),
            WS_CHILD | style as u32,
            0,
            0,
            0,
            0,
            hwnd,
            std::ptr::null_mut(),
            ini::module_handle(),
            std::ptr::null(),
        )
    };
    let vbar = make_bar(SBS_VERT);
    let hbar = make_bar(SBS_HORZ);

    let dpi = screen_dpi();
    let zoom = settings.zoom;
    let (settings_mode, settings_charset, settings_theme) = (settings.mode, settings.charset, settings.theme);
    let dark = resolve_dark(&settings, show_flags);
    let mut v = Box::new(Viewer {
        hwnd,
        parent,
        vbar,
        hbar,
        store,
        mode: settings.mode,
        charset: settings.charset,
        dark,
        pal: settings.view_palette(dark),
        spal: settings.status_palette(dark),
        settings,
        file: path.to_path_buf(),
        nfo,
        lines: Vec::new(),
        cols: 0,
        links: Vec::new(),
        error,
        dpi,
        fonts: Fonts {
            classic: std::ptr::null_mut(),
            classic_link: std::ptr::null_mut(),
            rendered: std::ptr::null_mut(),
            rendered_link: std::ptr::null_mut(),
            status: std::ptr::null_mut(),
        },
        classic_cell: (8, 16),
        rendered_cell: (7, 12),
        status_h: 22,
        top: 0,
        left: 0,
        view: rect(0, 0, 0, 0),
        wheel_rest: 0,
        zoom_rest: 0,
        zoom,
        font_quality: CLEARTYPE_QUALITY as u8,
        cache: None,
        saved: (settings_mode, settings_charset, zoom, settings_theme),
        word_drag: None,
        sel_mode: SelMode::Stream,
        last_dblclk: None,
        zoom_popup: std::ptr::null_mut(),
        zoom_drag: false,
        zoom_hover: None,
        sel_a: Pos::default(),
        sel_b: Pos::default(),
        selecting: false,
        press_link: None,
        last_hit: None,
        status_items: Vec::new(),
        hover: None,
        tracking_leave: false,
        last_percent: -1,
    });
    v.make_fonts();
    v.extract_content();
    v.apply_scrollbar_theme();
    let p = Box::into_raw(v);
    unsafe { set_ptr(hwnd, p) };
    let v = unsafe { &mut *p };
    v.layout();
    unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
    Some(hwnd)
}

pub fn load_next(hwnd: HWND, path: &Path, show_flags: i32) -> bool {
    let Some(v) = viewer_of(hwnd) else { return false };
    let mut nfo = NfoData::new();
    nfo.set_charset(CHARSETS[v.charset].2);
    match nfo.load_from_file(path) {
        Ok(()) => v.error = None,
        Err(_) if v.charset == 0 => return false,
        Err(e) => v.error = Some(e),
    }
    v.nfo = nfo;
    v.file = path.to_path_buf();
    if v.settings.ui_theme == UiTheme::Tc {
        v.set_dark(resolve_dark(&v.settings, show_flags));
    }
    v.after_load();
    true
}

pub fn close(hwnd: HWND) {
    if viewer_of(hwnd).is_none() {
        unsafe { DestroyWindow(hwnd) };
        return;
    }
    unsafe { DestroyWindow(hwnd) };
    keyhook::remove();
    release_class();
}

/// Called by the keyboard hook for every key press in the thread.
/// Returns true if the key was used and must not reach Lister / Total Commander.
pub fn hook_key(vk: u16) -> bool {
    let focus = unsafe { GetFocus() };
    let Some(v) = viewer_of(focus) else { return false };
    let ctrl = unsafe { GetKeyState(VK_CONTROL as i32) } < 0;
    let alt = unsafe { GetKeyState(VK_MENU as i32) } < 0;
    let shift = unsafe { GetKeyState(VK_SHIFT as i32) } < 0;
    dlog!("key vk={vk:#04x} ctrl={ctrl} alt={alt} shift={shift} focus={focus:?}");
    if !ctrl && !alt && !shift {
        // Plain keys of the plugin: R / C = view mode, [ / ] = previous / next colour theme,
        // + / − = zoom.
        match vk {
            0x52 => {
                v.set_mode(ViewMode::Rendered);
                return true;
            }
            0x43 => {
                v.set_mode(ViewMode::Classic);
                return true;
            }
            VK_OEM_4 => {
                v.cycle_theme(false);
                return true;
            }
            VK_OEM_6 => {
                v.cycle_theme(true);
                return true;
            }
            // + / − without Ctrl: the same zoom steps as Ctrl + plus / minus.
            VK_OEM_PLUS | VK_ADD => {
                v.zoom_step(true);
                return true;
            }
            VK_OEM_MINUS | VK_SUBTRACT => {
                v.zoom_step(false);
                return true;
            }
            _ => {}
        }
    }
    if vk == VK_ESCAPE && !ctrl && !alt {
        // Esc: close the zoom slider, else clear the selection. With nothing
        // to close or clear, Esc goes on to Lister (F3: closes the window).
        if !v.zoom_popup.is_null() {
            let p = v.zoom_popup;
            unsafe { DestroyWindow(p) };
            return true;
        }
        if v.has_selection() {
            v.clear_selection();
            return true;
        }
        return false;
    }
    if !ctrl || alt {
        // Alt+Ctrl is AltGr on many layouts: leave it alone.
        return false;
    }
    v.hotkey(vk, shift)
}

pub fn search(hwnd: HWND, needle: &str, params: i32) -> bool {
    let Some(v) = viewer_of(hwnd) else { return false };
    let opts = SearchOptions {
        match_case: params & LCS_MATCHCASE != 0,
        whole_words: params & LCS_WHOLEWORDS != 0,
        backwards: params & LCS_BACKWARDS != 0,
    };
    let from = if params & LCS_FINDFIRST != 0 {
        None
    } else {
        v.last_hit.map(|h| if opts.backwards { h.start } else { Pos::new(h.start.row, h.start.col + 1) })
    };
    match textops::search(&v.lines, needle, from, &opts) {
        Some(hit) => {
            v.last_hit = Some(hit);
            v.sel_a = hit.start;
            v.sel_b = hit.end();
            v.sel_mode = SelMode::Stream;
            v.ensure_visible(hit.start, hit.end());
            v.invalidate();
            true
        }
        None => false,
    }
}

pub fn command(hwnd: HWND, cmd: i32, param: i32) -> bool {
    let Some(v) = viewer_of(hwnd) else { return false };
    match cmd {
        LC_COPY => v.copy_selection(),
        LC_SELECTALL => v.select_all_text(),
        LC_SETPERCENT => {
            let max_top = (v.content_size().1 - v.view_h()).max(0);
            v.scroll_to(v.left, max_top * param.clamp(0, 100) / 100);
        }
        LC_NEWPARAMS => {
            // Live theme switch in Total Commander.
            if v.settings.ui_theme == UiTheme::Tc {
                v.set_dark(param & LCP_DARKMODE != 0);
            }
        }
        _ => return false,
    }
    true
}

/// Dark or light for this window. "As in TC" uses the lcp_darkmode flag (TC 10+).
fn resolve_dark(settings: &Settings, show_flags: i32) -> bool {
    match settings.ui_theme {
        UiTheme::Light => false,
        UiTheme::Dark => true,
        UiTheme::Tc => show_flags & LCP_DARKMODE != 0,
    }
}

// ---------------------------------------------------------------------------
// Viewer

impl Viewer {
    fn drop_cache(&mut self) {
        if let Some((bmp, _, _, _)) = self.cache.take() {
            unsafe { DeleteObject(bmp) };
        }
    }

    /// Draw the whole document into the cache bitmap (once per change of file,
    /// mode, theme, zoom or fonts). False if it is too large or GDI fails.
    fn build_cache(&mut self, like: HDC) -> bool {
        let (cw, chh) = self.content_size();
        // Room for the glow around the document.
        let pad = if self.mode == ViewMode::Rendered && self.settings.glow {
            scale(self.settings.glow_radius, self.content_dpi()).max(0)
        } else {
            0
        };
        let (w, h) = (cw + 2 * pad, chh + 2 * pad);
        if cw <= 0 || chh <= 0 || w as i64 * h as i64 > CACHE_MAX_PIXELS {
            return false;
        }
        unsafe {
            let bmp = CreateCompatibleBitmap(like, w, h);
            if bmp.is_null() {
                return false;
            }
            let dc = CreateCompatibleDC(like);
            let old = SelectObject(dc, bmp);
            SetBkMode(dc, TRANSPARENT as _);
            // Draw with the whole picture as the "view", no selection: the view is
            // wider than the document by 2·pad, so the centring shifts it right by pad;
            // top = −pad shifts it down by pad.
            let (top, left, view) = (self.top, self.left, self.view);
            self.top = -pad;
            self.left = 0;
            self.view = rect(0, 0, w, h);
            fill(dc, &self.view, self.pal.back);
            if self.mode == ViewMode::Rendered && self.settings.glow {
                self.paint_glow(dc);
            }
            match self.mode {
                ViewMode::Classic => self.paint_classic(dc),
                ViewMode::Rendered => self.paint_rendered(dc),
            }
            (self.top, self.left, self.view) = (top, left, view);
            SelectObject(dc, old);
            DeleteDC(dc);
            self.cache = Some((bmp, w, h, pad));
        }
        true
    }

    /// Copy the visible part of the cached document to `dc`. False: no cache.
    fn blit_cache(&mut self, dc: HDC) -> bool {
        if self.cache.is_none() && !self.build_cache(dc) {
            return false;
        }
        let Some((bmp, w, h, pad)) = self.cache else { return false };
        // Screen position of the cached picture's top left corner.
        let sx = self.center_offset() - self.left - pad;
        let sy = -self.top - pad;
        let (dst_x, src_x) = if sx >= 0 { (sx, 0) } else { (0, -sx) };
        let (dst_y, src_y) = if sy >= 0 { (sy, 0) } else { (0, -sy) };
        let cw = (self.view_w() - dst_x).min(w - src_x);
        let ch = (self.view_h() - dst_y).min(h - src_y);
        if cw > 0 && ch > 0 {
            unsafe {
                let src = CreateCompatibleDC(dc);
                let old = SelectObject(src, bmp);
                BitBlt(dc, self.view.left + dst_x, self.view.top + dst_y, cw, ch, src, src_x, src_y, SRCCOPY);
                SelectObject(src, old);
                DeleteDC(src);
            }
        }
        true
    }

    fn make_fonts(&mut self) {
        self.drop_cache();
        self.fonts.delete();
        let s = &self.settings;
        // Text is zoomed, the status bar is not.
        let cdpi = self.content_dpi();
        let pt = |size: i32, dpi: i32| -((size * dpi + 36) / 72);
        let ul = s.link_underline;
        self.fonts.classic = make_font(&s.classic_font.face, pt(s.classic_font.size, cdpi), false, self.font_quality);
        self.fonts.classic_link = make_font(&s.classic_font.face, pt(s.classic_font.size, cdpi), ul, self.font_quality);
        self.rendered_cell = (scale(s.block_width, cdpi).max(1), scale(s.block_height, cdpi).max(1));
        let rh = if s.rendered_font.size > 0 { pt(s.rendered_font.size, cdpi) } else { self.rendered_cell.1 };
        self.fonts.rendered = make_font(&s.rendered_font.face, rh, false, self.font_quality);
        self.fonts.rendered_link = make_font(&s.rendered_font.face, rh, ul, self.font_quality);
        self.fonts.status = make_font(&s.status_font.face, pt(s.status_font.size, self.dpi), false, CLEARTYPE_QUALITY as u8);
        self.classic_cell = text_metrics(self.fonts.classic);
        self.status_h = text_metrics(self.fonts.status).1 + scale(8, self.dpi);
    }

    /// DPI for the text, with zoom.
    fn content_dpi(&self) -> i32 {
        (self.dpi * self.zoom / 100).max(1)
    }

    fn set_zoom(&mut self, zoom: i32) {
        let zoom = clamp_zoom(zoom);
        if zoom == self.zoom {
            return;
        }
        // Keep the first visible line.
        let row = self.top / self.cell().1.max(1);
        self.zoom = zoom;
        self.make_fonts();
        self.top = row * self.cell().1;
        self.layout();
        self.invalidate();
    }

    /// Coarse step: Ctrl + plus / minus, slider buttons.
    fn zoom_step(&mut self, up: bool) {
        let z = if up { zoom_step_up(self.zoom) } else { zoom_step_down(self.zoom) };
        self.set_zoom(z);
    }

    fn clear_selection(&mut self) {
        self.sel_a = Pos::default();
        self.sel_b = Pos::default();
        self.sel_mode = SelMode::Stream;
        self.invalidate();
    }

    /// Ctrl+A: all text without blocks.
    fn select_all_text(&mut self) {
        self.sel_a = Pos::default();
        self.sel_b = textops::end_pos(&self.lines);
        self.sel_mode = SelMode::AllText;
        self.invalidate();
    }

    /// Ctrl+Shift+A: everything, text and blocks.
    fn select_all(&mut self) {
        self.sel_a = Pos::default();
        self.sel_b = textops::end_pos(&self.lines);
        self.sel_mode = SelMode::Stream;
        self.invalidate();
    }

    fn has_selection(&self) -> bool {
        self.sel_mode != SelMode::Stream || self.sel_a != self.sel_b
    }

    /// Ctrl shortcuts. Called from the keyboard hook (before Lister and TC see the
    /// key) and from WM_KEYDOWN. Returns true if the key was used.
    fn hotkey(&mut self, vk: u16, shift: bool) -> bool {
        match vk {
            0x41 if shift => self.select_all(),
            0x41 => self.select_all_text(),
            0x43 | VK_INSERT if !shift => self.copy_selection(),
            VK_OEM_PLUS | VK_ADD => self.zoom_step(true),
            VK_OEM_MINUS | VK_SUBTRACT => self.zoom_step(false),
            0x30 | VK_NUMPAD0 => self.set_zoom(ZOOM_DEFAULT),
            _ => return false,
        }
        true
    }

    /// Copy the character grid and the link spans out of the engine.
    fn extract_content(&mut self) {
        self.lines.clear();
        self.links.clear();
        self.cols = 0;
        if self.error.is_some() || !self.nfo.is_loaded() {
            return;
        }
        let h = self.nfo.grid_height();
        let w = self.nfo.grid_width();
        for row in 0..h {
            let mut line = Vec::new();
            for col in 0..w {
                match self.nfo.grid_char(row, col) {
                    Some('\0') | None => break,
                    Some(c) => line.push(c),
                }
            }
            while line.last() == Some(&' ') {
                line.pop();
            }
            self.cols = self.cols.max(line.len());
            self.lines.push(line);
        }
        if let Some(grid) = self.nfo.get_renderer_grid() {
            for line in &grid.lines {
                for link in &line.links {
                    self.links.push(LinkSpan {
                        row: line.row,
                        c0: link.col,
                        c1: link.col + link.text.chars().count(),
                        url: link.url.clone(),
                    });
                }
            }
        }
    }

    fn after_load(&mut self) {
        self.drop_cache();
        self.extract_content();
        self.top = 0;
        self.left = 0;
        self.sel_a = Pos::default();
        self.sel_b = Pos::default();
        self.sel_mode = SelMode::Stream;
        self.last_hit = None;
        self.last_percent = -1;
        self.layout();
        self.invalidate();
    }

    fn reload(&mut self) {
        let mut nfo = NfoData::new();
        nfo.set_charset(CHARSETS[self.charset].2);
        self.error = nfo.load_from_file(&self.file).err();
        self.nfo = nfo;
        self.after_load();
    }

    fn set_dark(&mut self, dark: bool) {
        if dark == self.dark {
            return;
        }
        self.drop_cache();
        self.dark = dark;
        self.pal = self.settings.view_palette(dark);
        self.spal = self.settings.status_palette(dark);
        self.apply_scrollbar_theme();
        self.invalidate();
    }

    /// System scroll bars. Dark: the per-window "DarkMode_Explorer" theme,
    /// no global hooks (see README, section "Scroll bars").
    fn apply_scrollbar_theme(&self) {
        let theme = wide(if self.dark { "DarkMode_Explorer" } else { "Explorer" });
        for bar in [self.vbar, self.hbar] {
            if bar.is_null() {
                continue;
            }
            unsafe {
                SetWindowTheme(bar, theme.as_ptr(), std::ptr::null());
                InvalidateRect(bar, std::ptr::null(), 1);
            }
        }
    }

    fn cell(&self) -> (i32, i32) {
        match self.mode {
            ViewMode::Rendered => self.rendered_cell,
            ViewMode::Classic => self.classic_cell,
        }
    }

    fn margin(&self) -> i32 {
        scale(6, self.dpi)
    }

    fn content_size(&self) -> (i32, i32) {
        let (cw, ch) = self.cell();
        let m = self.margin();
        (m * 2 + self.cols as i32 * cw, m * 2 + self.lines.len() as i32 * ch)
    }

    fn view_h(&self) -> i32 {
        self.view.bottom - self.view.top
    }

    fn view_w(&self) -> i32 {
        self.view.right - self.view.left
    }

    fn client(&self) -> RECT {
        let mut r = rect(0, 0, 0, 0);
        unsafe { GetClientRect(self.hwnd, &mut r) };
        r
    }

    fn status_rect(&self) -> RECT {
        let c = self.client();
        rect(0, (c.bottom - self.status_h).max(0), c.right, c.bottom)
    }

    fn invalidate(&self) {
        unsafe { InvalidateRect(self.hwnd, std::ptr::null(), 0) };
    }

    fn layout(&mut self) {
        let c = self.client();
        let avail_w = c.right;
        let avail_h = (c.bottom - self.status_h).max(0);
        let sbw = unsafe { GetSystemMetrics(SM_CXVSCROLL) };
        let sbh = unsafe { GetSystemMetrics(SM_CYHSCROLL) };
        let (cw, chh) = self.content_size();

        let (mut show_v, mut show_h) = (false, false);
        let (mut w, mut h) = (avail_w, avail_h);
        for _ in 0..2 {
            show_v = chh > h;
            w = avail_w - if show_v { sbw } else { 0 };
            show_h = cw > w;
            h = avail_h - if show_h { sbh } else { 0 };
        }
        self.view = rect(0, 0, w.max(0), h.max(0));
        unsafe {
            MoveWindow(self.vbar, w, 0, sbw, h.max(0), 1);
            MoveWindow(self.hbar, 0, h, w.max(0), sbh, 1);
            ShowWindow(self.vbar, if show_v { SW_SHOWNA } else { SW_HIDE });
            ShowWindow(self.hbar, if show_h { SW_SHOWNA } else { SW_HIDE });
        }
        self.scroll_to(self.left, self.top);
    }

    fn update_bar(&self, bar: HWND, max: i32, page: i32, pos: i32) {
        let si = SCROLLINFO {
            cbSize: std::mem::size_of::<SCROLLINFO>() as u32,
            fMask: SIF_RANGE | SIF_PAGE | SIF_POS,
            nMin: 0,
            nMax: (max - 1).max(0),
            nPage: page.max(0) as u32,
            nPos: pos,
            nTrackPos: 0,
        };
        unsafe { SetScrollInfo(bar, SB_CTL, &si, 1) };
    }

    fn scroll_to(&mut self, left: i32, top: i32) {
        let (cw, chh) = self.content_size();
        let max_top = (chh - self.view_h()).max(0);
        let max_left = (cw - self.view_w()).max(0);
        let top = top.clamp(0, max_top);
        let left = left.clamp(0, max_left);
        let moved = top != self.top || left != self.left;
        self.top = top;
        self.left = left;
        self.update_bar(self.vbar, chh, self.view_h(), top);
        self.update_bar(self.hbar, cw, self.view_w(), left);
        if moved {
            self.invalidate();
        }
        self.report_percent();
    }

    fn report_percent(&mut self) {
        let chh = self.content_size().1.max(1);
        let pct = (((self.top + self.view_h()) as i64 * 100) / chh as i64).clamp(0, 100) as i32;
        if pct != self.last_percent {
            self.last_percent = pct;
            let wparam = ((ITM_PERCENT << 16) | pct as u32) as usize;
            unsafe { PostMessageW(self.parent, WM_COMMAND, wparam, self.hwnd as isize) };
        }
    }

    fn ensure_visible(&mut self, a: Pos, b: Pos) {
        let (cw, ch) = self.cell();
        let m = self.margin();
        let y0 = m + a.row as i32 * ch;
        let y1 = m + (b.row as i32 + 1) * ch;
        let x0 = m + a.col as i32 * cw;
        let x1 = m + b.col as i32 * cw;
        let mut top = self.top;
        let mut left = self.left;
        if y0 < top || y1 > top + self.view_h() {
            top = y0 - self.view_h() / 3;
        }
        if x0 < left {
            left = x0 - m;
        } else if x1 > left + self.view_w() {
            left = x1 - self.view_w() + m;
        }
        self.scroll_to(left, top);
    }

    /// Grid position (caret) under a client point.
    fn pos_at(&self, x: i32, y: i32) -> Pos {
        let (cw, ch) = self.cell();
        let m = self.margin();
        if self.lines.is_empty() {
            return Pos::default();
        }
        let ry = (y + self.top - m).max(0) / ch;
        let row = (ry as usize).min(self.lines.len() - 1);
        let rx = (x - self.origin_x() + cw / 2).max(0) / cw;
        let col = (rx as usize).min(self.lines[row].len());
        Pos::new(row, col)
    }

    /// URL of the link under a client point.
    fn link_at(&self, x: i32, y: i32) -> Option<String> {
        if !in_rect(&self.view, x, y) {
            return None;
        }
        let (cw, ch) = self.cell();
        let m = self.margin();
        let gy = y + self.top - m;
        let gx = x - self.origin_x();
        if gy < 0 || gx < 0 {
            return None;
        }
        let row = (gy / ch) as usize;
        let col = (gx / cw) as usize;
        self.links.iter().find(|l| l.row == row && col >= l.c0 && col < l.c1).map(|l| l.url.clone())
    }

    fn copy_selection(&self) {
        let text = match self.sel_mode {
            SelMode::AllText => textops::text_only(&self.lines),
            SelMode::RowText(row) => self.lines.get(row).map(|l| textops::row_text(l)).unwrap_or_default(),
            SelMode::Stream => textops::selection_text(&self.lines, self.sel_a, self.sel_b),
        };
        self.copy_text(&text);
    }

    fn copy_text(&self, text: &str) {
        if text.is_empty() {
            return;
        }
        let w = wide(text);
        unsafe {
            if OpenClipboard(self.hwnd) == 0 {
                return;
            }
            EmptyClipboard();
            let bytes = w.len() * 2;
            let h = GlobalAlloc(GMEM_MOVEABLE, bytes);
            if !h.is_null() {
                let p = GlobalLock(h) as *mut u16;
                if !p.is_null() {
                    std::ptr::copy_nonoverlapping(w.as_ptr(), p, w.len());
                    GlobalUnlock(h);
                    if SetClipboardData(CF_UNICODETEXT as u32, h).is_null() {
                        GlobalFree(h);
                    }
                } else {
                    GlobalFree(h);
                }
            }
            CloseClipboard();
        }
    }

    fn set_mode(&mut self, mode: ViewMode) {
        if mode == self.mode {
            return;
        }
        self.drop_cache();
        // Keep the first visible line.
        let (_, ch_old) = self.cell();
        let row = (self.top / ch_old.max(1)) as i32;
        self.mode = mode;
        let (_, ch_new) = self.cell();
        self.top = row * ch_new;
        self.layout();
        self.invalidate();
    }

    fn set_charset(&mut self, index: usize) {
        if index >= CHARSETS.len() {
            return;
        }
        self.charset = index;
        self.reload();
    }

    /// Write Mode, Charset, Zoom and the colour theme to NFOLister.ini — once,
    /// when the plugin window closes (WM_DESTROY), and only values that changed.
    fn save_settings(&mut self) {
        let (mode, charset, zoom, theme) = self.saved;
        if self.mode != mode {
            self.store.set(SEC_CACHE, KEY_MODE, self.mode.key());
        }
        if self.charset != charset {
            self.store.set(SEC_CACHE, KEY_CHARSET, CHARSETS[self.charset].0);
        }
        if self.zoom != zoom {
            self.store.set(SEC_CACHE, KEY_ZOOM, &self.zoom.to_string());
        }
        if self.settings.theme != theme {
            self.store.set(SEC_THEMES, KEY_CURRENT_THEME, &self.settings.theme.key());
        }
        self.saved = (self.mode, self.charset, self.zoom, self.settings.theme);
    }

    /// Next (`forward`) or previous colour theme of the menu, round.
    fn cycle_theme(&mut self, forward: bool) {
        let n = self.settings.themes.len();
        if n < 2 {
            return;
        }
        let i = self.settings.themes.iter().position(|t| t.id == self.settings.theme).unwrap_or(0);
        let j = if forward { (i + 1) % n } else { (i + n - 1) % n };
        let id = self.settings.themes[j].id;
        self.set_theme(id);
    }

    fn set_theme(&mut self, id: ThemeId) {
        if !self.settings.themes.iter().any(|t| t.id == id) {
            return;
        }
        self.drop_cache();
        self.settings.theme = id;
        self.pal = self.settings.view_palette(self.dark);
        self.invalidate();
    }

    // -----------------------------------------------------------------------
    // Painting

    fn paint(&mut self, dc: HDC) {
        let c = self.client();
        let (w, h) = (c.right.max(1), c.bottom.max(1));
        unsafe {
            let mem = CreateCompatibleDC(dc);
            let bmp = CreateCompatibleBitmap(dc, w, h);
            let old_bmp = SelectObject(mem, bmp);
            SetBkMode(mem, TRANSPARENT as _);

            fill(mem, &c, self.pal.back);

            let save = SaveDC(mem);
            IntersectClipRect(mem, self.view.left, self.view.top, self.view.right, self.view.bottom);
            if let Some(err) = &self.error {
                let old = SelectObject(mem, self.fonts.status);
                SetTextColor(mem, self.pal.text);
                let m = self.margin() * 2;
                let r = rect(m, m, self.view.right - m, self.view.bottom - m);
                draw_text(
                    mem,
                    &format!("{err}\n\n{}", tr("ErrChooseCharset")),
                    &r,
                    DT_LEFT | DT_WORDBREAK,
                );
                SelectObject(mem, old);
            } else {
                // Normally a copy from the document cache; a too large
                // document is drawn here, visible rows only.
                if !self.blit_cache(mem) {
                    if self.mode == ViewMode::Rendered && self.settings.glow {
                        self.paint_glow(mem);
                    }
                    match self.mode {
                        ViewMode::Classic => self.paint_classic(mem),
                        ViewMode::Rendered => self.paint_rendered(mem),
                    }
                }
                self.paint_selection(mem);
            }
            RestoreDC(mem, save);

            self.paint_status(mem);

            BitBlt(dc, 0, 0, w, h, mem, 0, 0, SRCCOPY);
            SelectObject(mem, old_bmp);
            DeleteObject(bmp);
            DeleteDC(mem);
        }
    }

    fn visible_rows(&self) -> (usize, usize) {
        let (_, ch) = self.cell();
        let m = self.margin();
        let first = ((self.top - m).max(0) / ch) as usize;
        let last = (((self.top + self.view_h() - m) / ch + 1).max(0) as usize).min(self.lines.len());
        (first.min(last), last)
    }

    /// Free space left of the text when it is narrower than the window: the text is centred.
    fn center_offset(&self) -> i32 {
        ((self.view_w() - self.content_size().0) / 2).max(0)
    }

    /// Client x of column 0.
    fn origin_x(&self) -> i32 {
        self.margin() - self.left + self.center_offset()
    }

    fn cell_x(&self, col: usize) -> i32 {
        self.origin_x() + col as i32 * self.cell().0
    }

    fn cell_y(&self, row: usize) -> i32 {
        self.margin() - self.top + row as i32 * self.cell().1
    }

    /// Selected cells, row by row, as client rectangles.
    fn selection_rects(&self) -> Vec<(usize, RECT)> {
        let (first, last) = self.visible_rows();
        let (cw, ch) = self.cell();
        let mut out = Vec::new();
        let spans = |row: usize, out: &mut Vec<(usize, RECT)>| {
            let y = self.cell_y(row);
            for (c0, c1) in textops::text_spans(&self.lines[row]) {
                out.push((row, rect(self.cell_x(c0), y, self.cell_x(c1), y + ch)));
            }
        };
        match self.sel_mode {
            SelMode::AllText => (first..last).for_each(|row| spans(row, &mut out)),
            SelMode::RowText(row) => {
                if (first..last).contains(&row) {
                    spans(row, &mut out);
                }
            }
            SelMode::Stream => {
                for row in first..last {
                    if let Some((c0, c1)) = textops::row_range(self.sel_a, self.sel_b, row) {
                        let len = self.lines[row].len();
                        // A selected line break is shown as one extra cell.
                        let c1 = if c1 == usize::MAX { len + 1 } else { c1.min(len) };
                        if c1 > c0 {
                            let y = self.cell_y(row);
                            out.push((row, rect(self.cell_x(c0), y, self.cell_x(c0) + (c1 - c0) as i32 * cw, y + ch)));
                        }
                    }
                }
            }
        }
        out
    }

    /// Selection on top of the drawn text: inside each selected rectangle,
    /// SelectionBack background and the row drawn again in SelectionText colour.
    fn paint_selection(&self, dc: HDC) {
        let rects = self.selection_rects();
        if rects.is_empty() {
            return;
        }
        let p = &self.pal;
        unsafe {
            let brushes = block_brushes(p.selection_back, p.selection_text);
            for (row, r) in rects {
                let save = SaveDC(dc);
                IntersectClipRect(dc, r.left, r.top, r.right, r.bottom);
                fill(dc, &r, p.selection_back);
                match self.mode {
                    ViewMode::Classic => self.draw_classic_row(dc, row, p.selection_text, p.selection_text),
                    ViewMode::Rendered => {
                        if let Some(line) = self.rendered_line(row) {
                            self.draw_rendered_line(dc, line, &brushes, p.selection_text, p.selection_text);
                        }
                    }
                }
                RestoreDC(dc, save);
            }
            delete_brushes(brushes);
        }
    }

    fn draw_run(&self, dc: HDC, row: usize, col: usize, chars: &[char], color: u32) {
        if chars.is_empty() {
            return;
        }
        let (text, dx) = textops::utf16_with_advances(chars, self.cell().0);
        unsafe {
            SetTextColor(dc, color);
            ExtTextOutW(
                dc,
                self.cell_x(col),
                self.cell_y(row),
                0,
                std::ptr::null(),
                text.as_ptr(),
                text.len() as u32,
                dx.as_ptr(),
            );
        }
    }

    fn paint_classic(&self, dc: HDC) {
        let (first, last) = self.visible_rows();
        for row in first..last {
            self.draw_classic_row(dc, row, self.pal.text, self.pal.link);
        }
    }

    /// One line in classic mode: text runs and link runs (link font).
    fn draw_classic_row(&self, dc: HDC, row: usize, text: Color, link: Color) {
        let line = &self.lines[row];
        unsafe {
            let old = SelectObject(dc, self.fonts.classic);
            let mut col = 0usize;
            let mut spans: Vec<&LinkSpan> = self.links.iter().filter(|l| l.row == row).collect();
            spans.sort_by_key(|l| l.c0);
            for span in spans {
                let c0 = span.c0.min(line.len());
                let c1 = span.c1.min(line.len());
                if c0 > col {
                    self.draw_run(dc, row, col, &line[col..c0], text);
                }
                if c1 > c0 {
                    SelectObject(dc, self.fonts.classic_link);
                    self.draw_run(dc, row, c0, &line[c0..c1], link);
                    SelectObject(dc, self.fonts.classic);
                }
                col = col.max(c1);
            }
            if col < line.len() {
                self.draw_run(dc, row, col, &line[col..], text);
            }
            SelectObject(dc, old);
        }
    }

    fn rendered_line(&self, row: usize) -> Option<&infekt_core::nfo_renderer_grid::NfoRendererLine> {
        let grid = self.nfo.get_renderer_grid()?;
        grid.lines.binary_search_by_key(&row, |l| l.row).ok().map(|i| &grid.lines[i])
    }

    /// One line in rendered mode: blocks, text, links.
    fn draw_rendered_line(
        &self,
        dc: HDC,
        line: &infekt_core::nfo_renderer_grid::NfoRendererLine,
        brushes: &[HBRUSH; 4],
        text: Color,
        link: Color,
    ) {
        let (cw, ch) = self.cell();
        let y = self.cell_y(line.row);
        unsafe {
            for group in &line.block_groups {
                for (i, shape) in group.blocks.iter().enumerate() {
                    let x = self.cell_x(group.col + i);
                    if let Some((r, density)) = block_rect(shape, x, y, cw, ch) {
                        FillRect(dc, &r, brushes[density]);
                    }
                }
            }
            let old = SelectObject(dc, self.fonts.rendered);
            for t in &line.text_flights {
                let chars: Vec<char> = t.text.chars().collect();
                self.draw_run(dc, line.row, t.col, &chars, text);
            }
            SelectObject(dc, self.fonts.rendered_link);
            for l in &line.links {
                let chars: Vec<char> = l.text.chars().collect();
                self.draw_run(dc, line.row, l.col, &chars, link);
            }
            SelectObject(dc, old);
        }
    }

    fn paint_rendered(&self, dc: HDC) {
        let Some(grid) = self.nfo.get_renderer_grid() else { return };
        let (first, last) = self.visible_rows();
        let p = &self.pal;
        let brushes = block_brushes(p.back, p.block);
        let start = grid.lines.partition_point(|l| l.row < first);
        for line in grid.lines[start..].iter().take_while(|l| l.row < last) {
            self.draw_rendered_line(dc, line, &brushes, p.text, p.link);
        }
        delete_brushes(brushes);
    }

    /// Glow under the blocks: block mask of the visible area (plus the radius
    /// on each side), blurred and alpha-blended in the glow colour.
    fn paint_glow(&self, dc: HDC) {
        if let Some((mask, pad)) = self.glow_mask() {
            self.blend_mask(dc, &mask, pad, self.pal.glow, self.pal.glow_alpha as u32);
        }
    }

    /// Blurred block mask of the view area, with `pad` pixels around it.
    fn glow_mask(&self) -> Option<(Mask, usize)> {
        let grid = self.nfo.get_renderer_grid()?;
        if !grid.has_blocks {
            return None;
        }
        let r = scale(self.settings.glow_radius, self.content_dpi());
        let (vw, vh) = (self.view_w(), self.view_h());
        if r <= 0 || vw <= 0 || vh <= 0 {
            return None;
        }
        let (cw, ch) = self.cell();
        let (mw, mh) = ((vw + 2 * r) as usize, (vh + 2 * r) as usize);
        let mut mask = Mask::new(mw, mh);

        // Rows that can throw glow into the window.
        let (first, last) = self.visible_rows();
        let extra = (r / ch.max(1) + 1) as usize;
        let first = first.saturating_sub(extra);
        let last = last + extra;
        let start = grid.lines.partition_point(|l| l.row < first);
        let (ox, oy) = (self.view.left - r, self.view.top - r);
        for line in grid.lines[start..].iter().take_while(|l| l.row < last) {
            let y = self.cell_y(line.row);
            for group in &line.block_groups {
                for (i, shape) in group.blocks.iter().enumerate() {
                    let x = self.cell_x(group.col + i);
                    if let Some((b, density)) = block_rect(shape, x, y, cw, ch) {
                        mask.fill_rect(b.left - ox, b.top - oy, b.right - ox, b.bottom - oy, DENSITY[density] as u8);
                    }
                }
            }
        }
        mask.blur(r as usize);
        Some((mask, r as usize))
    }

    /// Alpha-blend the part of `mask` that covers the window (offset `pad`) in `color`,
    /// with the extra opacity `alpha` (0..=255).
    fn blend_mask(&self, dc: HDC, mask: &Mask, pad: usize, color: Color, alpha: u32) {
        let (vw, vh) = (self.view_w(), self.view_h());
        let (cr, cg, cb) = (color & 0xFF, (color >> 8) & 0xFF, (color >> 16) & 0xFF);
        unsafe {
            let mut bmi: BITMAPINFO = std::mem::zeroed();
            bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            bmi.bmiHeader.biWidth = vw;
            bmi.bmiHeader.biHeight = -vh; // top-down
            bmi.bmiHeader.biPlanes = 1;
            bmi.bmiHeader.biBitCount = 32;
            bmi.bmiHeader.biCompression = BI_RGB as u32;
            let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
            let bmp = CreateDIBSection(dc, &bmi, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
            if bmp.is_null() || bits.is_null() {
                return;
            }
            let px = std::slice::from_raw_parts_mut(bits as *mut u32, (vw * vh) as usize);
            for y in 0..vh as usize {
                let row = &mask.data[(y + pad) * mask.width + pad..];
                for x in 0..vw as usize {
                    let a = row[x] as u32 * alpha / 255;
                    // Premultiplied BGRA.
                    px[y * vw as usize + x] = (a << 24) | ((cr * a / 255) << 16) | ((cg * a / 255) << 8) | (cb * a / 255);
                }
            }
            let src = CreateCompatibleDC(dc);
            let old = SelectObject(src, bmp);
            let bf = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            AlphaBlend(dc, self.view.left, self.view.top, vw, vh, src, 0, 0, vw, vh, bf);
            SelectObject(src, old);
            DeleteDC(src);
            DeleteObject(bmp);
        }
    }

    fn charset_label(&self) -> String {
        if self.charset == 0 {
            if self.error.is_none() && self.nfo.is_loaded() {
                trf("CharsetAutoDetected", &[self.nfo.get_charset_name()])
            } else {
                tr("CharsetAuto")
            }
        } else {
            tr(CHARSET_KEYS[self.charset])
        }
    }

    fn paint_status(&mut self, dc: HDC) {
        let sr = self.status_rect();
        let p = self.spal;
        let pad = scale(8, self.dpi);
        let gap = scale(2, self.dpi);
        unsafe {
            fill(dc, &sr, p.back);
            fill(dc, &rect(sr.left, sr.top, sr.right, sr.top + 1), p.border);

            // Corner between the two scroll bars.
            if IsWindowVisible(self.vbar) != 0 && IsWindowVisible(self.hbar) != 0 {
                fill(dc, &rect(self.view.right, self.view.bottom, sr.right, sr.top), p.back);
            }

            let old = SelectObject(dc, self.fonts.status);
            SetTextColor(dc, p.text);
            self.status_items.clear();

            let top = sr.top + 1 + gap;
            let bottom = sr.bottom - gap;
            let hover = self.hover;
            let mut items: Vec<(RECT, StatusItem)> = Vec::new();
            // Width of the chevron area of a menu button (text … ⌄).
            let chev_w = scale(12, self.dpi);
            let dpi = self.dpi;
            let mut item_box = |dc: HDC, r: RECT, item: StatusItem, label: &str, active: bool, chevron: bool| {
                if active {
                    fill(dc, &r, p.active_back);
                } else if hover == Some(item) {
                    fill(dc, &r, mix(p.back, p.active_back, 140));
                }
                let color = if active { p.active_text } else { p.text };
                let back = if active {
                    p.active_back
                } else if hover == Some(item) {
                    mix(p.back, p.active_back, 140)
                } else {
                    p.back
                };
                SetTextColor(dc, color);
                let text_r = if chevron { rect(r.left, r.top, r.right - chev_w, r.bottom) } else { r };
                draw_text(dc, label, &text_r, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
                if chevron {
                    // Text ends at right − chev_w − pad; chevron after pad / 2, then pad to the edge.
                    let half = scale(4, dpi).max(3);
                    draw_chevron(dc, r.right - chev_w - pad / 2 + half, (r.top + r.bottom) / 2 - 1, dpi, color, back);
                }
                items.push((r, item));
            };

            // Left: view mode.
            let mut x = sr.left + gap;
            for (item, label, active) in [
                (StatusItem::Rendered, tr("Rendered"), self.mode == ViewMode::Rendered),
                (StatusItem::Classic, tr("Classic"), self.mode == ViewMode::Classic),
            ] {
                let w = text_width(dc, &label) + pad * 2;
                item_box(dc, rect(x, top, x + w, bottom), item, &label, active, false);
                x += w + gap;
            }

            // Separator, then the colour theme menu button.
            x += pad / 2;
            fill(dc, &rect(x, top + gap * 2, x + 1, bottom - gap * 2), p.border);
            x += pad / 2 + gap;
            let tl = trf("Theme", &[&theme_name(self.settings.current_theme())]);
            let tw = text_width(dc, &tl) + pad * 2 + chev_w;
            item_box(dc, rect(x, top, x + tw, bottom), StatusItem::Theme, &tl, false, true);
            x += tw + gap;

            // Right: zoom, then charset.
            let label = self.charset_label();
            let w = text_width(dc, &label) + pad * 2 + chev_w;
            let right = sr.right - gap;
            let left = (right - w).max(x + pad);
            item_box(dc, rect(left, top, right, bottom), StatusItem::Charset, &label, false, true);

            let zl = format!("{} %", self.zoom);
            // Fixed width (widest value) so the item does not jump while zooming.
            let zw = text_width(dc, "400 %") + pad * 2;
            // Separator between zoom and charset.
            let sep = left - pad / 2;
            let zr = left - pad;
            let popup_open = !self.zoom_popup.is_null();
            if zr - zw > x + pad {
                fill(dc, &rect(sep, top + gap * 2, sep + 1, bottom - gap * 2), p.border);
                item_box(dc, rect(zr - zw, top, zr, bottom), StatusItem::Zoom, &zl, popup_open, false);
            }
            self.status_items = items;
            SelectObject(dc, old);
        }
    }

    fn status_item_at(&self, x: i32, y: i32) -> Option<StatusItem> {
        self.status_items.iter().find(|(r, _)| in_rect(r, x, y)).map(|(_, i)| *i)
    }

    // -----------------------------------------------------------------------
    // Input

    fn on_scroll(&mut self, vertical: bool, code: i32) {
        let (cw, ch) = self.cell();
        let (line, page, pos, bar) = if vertical {
            (ch, (self.view_h() - ch).max(ch), self.top, self.vbar)
        } else {
            (cw * 4, (self.view_w() - cw).max(cw), self.left, self.hbar)
        };
        let new = match code {
            SB_LINEUP => pos - line,
            SB_LINEDOWN => pos + line,
            SB_PAGEUP => pos - page,
            SB_PAGEDOWN => pos + page,
            SB_TOP => 0,
            SB_BOTTOM => i32::MAX / 2,
            SB_THUMBTRACK | SB_THUMBPOSITION => {
                let mut si = SCROLLINFO {
                    cbSize: std::mem::size_of::<SCROLLINFO>() as u32,
                    fMask: SIF_TRACKPOS,
                    nMin: 0,
                    nMax: 0,
                    nPage: 0,
                    nPos: 0,
                    nTrackPos: 0,
                };
                unsafe { GetScrollInfo(bar, SB_CTL, &mut si) };
                si.nTrackPos
            }
            _ => return,
        };
        if vertical { self.scroll_to(self.left, new) } else { self.scroll_to(new, self.top) }
    }

    fn on_wheel(&mut self, delta: i32, horizontal: bool) {
        let mut lines: u32 = 3;
        unsafe {
            SystemParametersInfoW(SPI_GETWHEELSCROLLLINES, 0, &mut lines as *mut u32 as *mut _, 0);
        }
        let lines = if lines == u32::MAX { 3 } else { lines.max(1) as i32 };
        self.wheel_rest += delta;
        let steps = self.wheel_rest / 120 * 120;
        if steps == 0 {
            return;
        }
        self.wheel_rest -= steps;
        let (cw, ch) = self.cell();
        if horizontal {
            self.scroll_to(self.left + steps / 120 * lines * cw * 2, self.top);
        } else {
            self.scroll_to(self.left, self.top - steps / 120 * lines * ch);
        }
    }

    fn cursor_over_zoom_popup(&self) -> bool {
        if self.zoom_popup.is_null() {
            return false;
        }
        let mut pt = POINT { x: 0, y: 0 };
        let mut r = rect(0, 0, 0, 0);
        unsafe {
            GetCursorPos(&mut pt);
            GetWindowRect(self.zoom_popup, &mut r);
        }
        in_rect(&r, pt.x, pt.y)
    }

    fn on_zoom_wheel(&mut self, delta: i32) {
        self.zoom_rest += delta;
        let steps = self.zoom_rest / 120;
        if steps != 0 {
            self.zoom_rest -= steps * 120;
            self.set_zoom(self.zoom + steps * ZOOM_FINE);
        }
    }

    fn on_key(&mut self, vk: u16) {
        let ctrl = unsafe { GetKeyState(VK_CONTROL as i32) } < 0;
        let (cw, ch) = self.cell();
        let page = (self.view_h() - ch).max(ch);
        match vk {
            VK_UP => self.scroll_to(self.left, self.top - ch),
            VK_DOWN => self.scroll_to(self.left, self.top + ch),
            VK_PRIOR => self.scroll_to(self.left, self.top - page),
            VK_NEXT => self.scroll_to(self.left, self.top + page),
            VK_HOME => self.scroll_to(0, 0),
            VK_END => self.scroll_to(0, i32::MAX / 2),
            VK_LEFT => self.scroll_to(self.left - cw * 4, self.top),
            VK_RIGHT => self.scroll_to(self.left + cw * 4, self.top),
            _ if ctrl => {
                let shift = unsafe { GetKeyState(VK_SHIFT as i32) } < 0;
                self.hotkey(vk, shift);
            }
            _ => {}
        }
    }

    fn on_lbutton_down(&mut self, x: i32, y: i32) -> Deferred {
        if let Some(item) = self.status_item_at(x, y) {
            match item {
                StatusItem::Rendered => self.set_mode(ViewMode::Rendered),
                StatusItem::Classic => self.set_mode(ViewMode::Classic),
                StatusItem::Theme => {
                    let r = self.status_items.iter().find(|(_, i)| *i == item).map(|(r, _)| *r).unwrap();
                    let mut pt = POINT { x: r.left, y: r.top };
                    unsafe { ClientToScreen(self.hwnd, &mut pt) };
                    return Deferred::ThemeMenu(pt.x, pt.y);
                }
                StatusItem::Charset => {
                    let r = self.status_items.iter().find(|(_, i)| *i == item).map(|(r, _)| *r).unwrap();
                    let mut pt = POINT { x: r.right, y: r.top };
                    unsafe { ClientToScreen(self.hwnd, &mut pt) };
                    return Deferred::CharsetMenu(pt.x, pt.y);
                }
                StatusItem::Zoom => {
                    if !self.zoom_popup.is_null() {
                        return Deferred::None;
                    }
                    let r = self.status_items.iter().find(|(_, i)| *i == item).map(|(r, _)| *r).unwrap();
                    let mut a = POINT { x: r.left, y: r.top };
                    let mut b = POINT { x: r.right, y: r.bottom };
                    unsafe {
                        ClientToScreen(self.hwnd, &mut a);
                        ClientToScreen(self.hwnd, &mut b);
                    }
                    return Deferred::ZoomPopup(rect(a.x, a.y, b.x, b.y));
                }
            }
            return Deferred::None;
        }
        if in_rect(&self.view, x, y) {
            // Third click soon after a double click at the same place: the line text.
            if let Some((t, px, py)) = self.last_dblclk.take() {
                let now = unsafe { GetMessageTime() } as u32;
                let (dx, dy) = unsafe { (GetSystemMetrics(SM_CXDOUBLECLK), GetSystemMetrics(SM_CYDOUBLECLK)) };
                if now.wrapping_sub(t) <= unsafe { GetDoubleClickTime() } && (x - px).abs() <= dx && (y - py).abs() <= dy {
                    if let Some((row, _)) = self.cell_at(x, y) {
                        if row < self.lines.len() && !textops::text_spans(&self.lines[row]).is_empty() {
                            self.sel_mode = SelMode::RowText(row);
                            self.sel_a = Pos::new(row, 0);
                            self.sel_b = Pos::new(row, self.lines[row].len());
                            self.invalidate();
                            return Deferred::None;
                        }
                    }
                }
            }
            let pos = self.pos_at(x, y);
            self.sel_a = pos;
            self.sel_b = pos;
            self.sel_mode = SelMode::Stream;
            self.selecting = true;
            self.press_link = self.link_at(x, y);
            self.invalidate();
        }
        Deferred::None
    }

    /// Scroll when the mouse leaves the text area while selecting.
    fn autoscroll(&mut self, x: i32, y: i32) {
        let (cw, ch) = self.cell();
        let mut top = self.top;
        let mut left = self.left;
        if y < self.view.top {
            top -= ch;
        } else if y >= self.view.bottom {
            top += ch;
        }
        if x < self.view.left {
            left -= cw * 2;
        } else if x >= self.view.right {
            left += cw * 2;
        }
        if top != self.top || left != self.left {
            self.scroll_to(left, top);
        }
    }

    /// Double click + drag: extend the selection word by word from the first word.
    fn drag_words(&mut self, x: i32, y: i32, first: (Pos, Pos)) {
        self.autoscroll(x, y);
        let (cx, cy) = (x.clamp(0, (self.view.right - 1).max(0)), y.clamp(0, (self.view.bottom - 1).max(0)));
        let caret = self.pos_at(cx, cy);
        let Some(line) = self.lines.get(caret.row) else { return };
        // Character under the mouse (not the caret between characters).
        let col = self.cell_at(cx, cy).map(|(_, c)| c).unwrap_or(caret.col).min(line.len());
        let (wa, wb) = textops::word_at(line, col).unwrap_or((caret.col, caret.col));
        let (a0, b0) = first;
        let (a, b) = if Pos::new(caret.row, wa) < a0 { (b0, Pos::new(caret.row, wa)) } else { (a0, Pos::new(caret.row, wb)) };
        if (a, b) != (self.sel_a, self.sel_b) {
            self.sel_a = a;
            self.sel_b = b;
            self.invalidate();
        }
    }

    fn on_mouse_move(&mut self, x: i32, y: i32) {
        if let Some(first) = self.word_drag {
            self.drag_words(x, y, first);
            return;
        }
        if self.selecting {
            self.autoscroll(x, y);
            let pos = self.pos_at(x.clamp(0, self.view.right), y.clamp(0, self.view.bottom.max(1) - 1));
            if pos != self.sel_b {
                self.sel_b = pos;
                self.invalidate();
            }
            return;
        }
        let hover = self.status_item_at(x, y);
        if hover != self.hover {
            self.hover = hover;
            self.invalidate();
        }
        if !self.tracking_leave {
            let mut tme = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: self.hwnd,
                dwHoverTime: 0,
            };
            unsafe { TrackMouseEvent(&mut tme) };
            self.tracking_leave = true;
        }
    }

    fn on_lbutton_up(&mut self, x: i32, y: i32) -> Deferred {
        if self.word_drag.take().is_some() {
            return Deferred::None;
        }
        if !self.selecting {
            return Deferred::None;
        }
        self.selecting = false;
        let link = self.press_link.take();
        if self.sel_a == self.sel_b {
            if let Some(url) = link {
                if self.link_at(x, y).as_deref() == Some(url.as_str()) && safe_url(&url) {
                    return Deferred::OpenUrl(url);
                }
            }
        }
        Deferred::None
    }

    /// Double click: select the word under the mouse.
    fn on_double_click(&mut self, x: i32, y: i32) {
        self.selecting = false;
        let Some((row, col)) = self.cell_at(x, y) else { return };
        let Some(line) = self.lines.get(row) else { return };
        if let Some((a, b)) = textops::word_at(line, col) {
            self.sel_mode = SelMode::Stream;
            self.sel_a = Pos::new(row, a);
            self.sel_b = Pos::new(row, b);
            self.word_drag = Some((self.sel_a, self.sel_b));
            self.invalidate();
        }
        self.last_dblclk = Some((unsafe { GetMessageTime() } as u32, x, y));
    }

    /// Grid cell (row, col) under a client point, if inside the text area.
    fn cell_at(&self, x: i32, y: i32) -> Option<(usize, usize)> {
        if !in_rect(&self.view, x, y) {
            return None;
        }
        let (cw, ch) = self.cell();
        let gy = y + self.top - self.margin();
        let gx = x - self.origin_x();
        if gy < 0 || gx < 0 {
            return None;
        }
        Some(((gy / ch) as usize, (gx / cw) as usize))
    }

    /// Hand over links and status bar buttons, I-beam over text, arrow elsewhere.
    fn cursor_at(&self, x: i32, y: i32) -> *const u16 {
        if self.status_item_at(x, y).is_some() || self.link_at(x, y).is_some() {
            return IDC_HAND;
        }
        match self.cell_at(x, y) {
            Some((row, col)) if row < self.lines.len() && textops::is_text_at(&self.lines[row], col) => IDC_IBEAM,
            _ => IDC_ARROW,
        }
    }

    /// Right click or the menu key: `screen` = None means keyboard.
    fn on_context_menu(&mut self, screen: Option<(i32, i32)>) -> Deferred {
        let (sx, sy, link) = match screen {
            Some((sx, sy)) => {
                let mut pt = POINT { x: sx, y: sy };
                unsafe { ScreenToClient(self.hwnd, &mut pt) };
                if !in_rect(&self.view, pt.x, pt.y) {
                    return Deferred::None;
                }
                (sx, sy, self.link_at(pt.x, pt.y))
            }
            None => {
                let mut pt = POINT { x: self.view.left + self.margin(), y: self.view.top + self.margin() };
                unsafe { ClientToScreen(self.hwnd, &mut pt) };
                (pt.x, pt.y, None)
            }
        };
        Deferred::ContextMenu(sx, sy, link)
    }
}

impl Drop for Viewer {
    fn drop(&mut self) {
        self.drop_cache();
        self.fonts.delete();
    }
}

// ---------------------------------------------------------------------------
// Context menu of the text area (system popup menu, like the charset menu).

fn show_context_menu(hwnd: HWND, x: i32, y: i32, link: Option<String>) {
    let has_selection = match viewer_of(hwnd) {
        Some(v) => v.has_selection(),
        None => return,
    };
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        let menu_text = |key: &str, keys: &str| {
            let t = tr(key).replace('&', "&&");
            wide(&if keys.is_empty() { t } else { format!("{t}\t{keys}") })
        };
        let copy = menu_text("Copy", "Ctrl+C");
        let all_text = menu_text("SelectAllText", "Ctrl+A");
        let all = menu_text("SelectAll", "Ctrl+Shift+A");
        let copy_link = menu_text("CopyShortcut", "");
        AppendMenuW(menu, MF_STRING | if has_selection { 0 } else { MF_GRAYED }, CMD_COPY, copy.as_ptr());
        AppendMenuW(menu, MF_STRING, CMD_SELECT_ALL_TEXT, all_text.as_ptr());
        AppendMenuW(menu, MF_STRING, CMD_SELECT_ALL, all.as_ptr());
        if link.is_some() {
            AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
            AppendMenuW(menu, MF_STRING, CMD_COPY_LINK, copy_link.as_ptr());
        }
        // Export submenu.
        let export = CreatePopupMenu();
        let labels = [
            (CMD_EXPORT_PNG, "ExportPng", true),
            (CMD_EXPORT_PNG_TRANSPARENT, "ExportPngTransparent", true),
            (CMD_EXPORT_HTML, "ExportHtml", true),
            (CMD_EXPORT_HTML_CANVAS, "ExportHtmlCanvas", true),
            (CMD_EXPORT_PDF, "ExportPdf", true),
            (CMD_EXPORT_PDF_DIN, "ExportPdfDin", true),
        ];
        let texts: Vec<Vec<u16>> = labels.iter().map(|(_, k, _)| menu_text(k, "")).collect();
        for ((id, _, enabled), text) in labels.iter().zip(&texts) {
            AppendMenuW(export, MF_STRING | if *enabled { 0 } else { MF_GRAYED }, *id, text.as_ptr());
        }
        let export_label = menu_text("Export", "");
        AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
        AppendMenuW(menu, MF_POPUP, export as usize, export_label.as_ptr());
        let cmd = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_LEFTALIGN | TPM_TOPALIGN | TPM_RIGHTBUTTON | TPM_NONOTIFY,
            x,
            y,
            0,
            hwnd,
            std::ptr::null(),
        );
        DestroyMenu(menu);
        let Some(v) = viewer_of(hwnd) else { return };
        match cmd as usize {
            CMD_COPY => v.copy_selection(),
            CMD_SELECT_ALL_TEXT => v.select_all_text(),
            CMD_SELECT_ALL => v.select_all(),
            CMD_COPY_LINK => {
                if let Some(url) = &link {
                    v.copy_text(url);
                }
            }
            CMD_EXPORT_PNG => export::export_png(hwnd, false),
            CMD_EXPORT_PNG_TRANSPARENT => export::export_png(hwnd, true),
            CMD_EXPORT_PDF => export::export_pdf(hwnd, false),
            CMD_EXPORT_PDF_DIN => export::export_pdf(hwnd, true),
            CMD_EXPORT_HTML => export_html(hwnd, false),
            CMD_EXPORT_HTML_CANVAS => export_html(hwnd, true),
            _ => {}
        }
    }
}

// Export (infekt-core: nfo_html_exporter)

/// Save dialog. Returns the chosen path.
fn save_file_dialog(hwnd: HWND, filter: &str, def_ext: &str, file_name: &str, dir: Option<&Path>) -> Option<PathBuf> {
    use windows_sys::Win32::UI::Controls::Dialogs::*;
    // Filter: "Name\0*.ext\0\0".
    let filter: Vec<u16> = filter.encode_utf16().map(|c| if c == '|' as u16 { 0 } else { c }).chain([0, 0]).collect();
    let mut buf = vec![0u16; 1024];
    for (i, c) in file_name.encode_utf16().take(buf.len() - 1).enumerate() {
        buf[i] = c;
    }
    let ext = wide(def_ext);
    let dir_w = dir.map(|d| wide(&d.to_string_lossy()));
    let mut ofn: OPENFILENAMEW = unsafe { std::mem::zeroed() };
    ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    ofn.hwndOwner = hwnd;
    ofn.lpstrFilter = filter.as_ptr();
    ofn.lpstrFile = buf.as_mut_ptr();
    ofn.nMaxFile = buf.len() as u32;
    ofn.lpstrDefExt = ext.as_ptr();
    ofn.lpstrInitialDir = dir_w.as_ref().map(|d| d.as_ptr()).unwrap_or(std::ptr::null());
    ofn.Flags = OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_HIDEREADONLY;
    if unsafe { GetSaveFileNameW(&mut ofn) } == 0 {
        return None;
    }
    Some(PathBuf::from(crate::wide::from_wide(&buf)))
}

fn message_box(hwnd: HWND, text: &str, error: bool) {
    let t = wide(text);
    let caption = wide("NFOLister");
    let icon = if error { MB_ICONEXCLAMATION } else { MB_ICONINFORMATION };
    unsafe { MessageBoxW(hwnd, t.as_ptr(), caption.as_ptr(), MB_OK | icon) };
}

fn html_color(c: Color) -> infekt_core::nfo_html_exporter::NfoHtmlColor {
    infekt_core::nfo_html_exporter::NfoHtmlColor::rgb(c as u8, (c >> 8) as u8, (c >> 16) as u8)
}

/// HTML export with the colours of the current theme. `canvas`: the canvas
/// variant (blocks drawn by JavaScript, like the rendered mode).
fn export_html(hwnd: HWND, canvas: bool) {
    use infekt_core::nfo_html_exporter::{NfoHtmlExporter, NfoHtmlSettings};
    let (file_name, dir) = match viewer_of(hwnd) {
        Some(v) if v.error.is_none() => {
            let stem = v.file.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "nfo".into());
            (format!("{stem}.html"), v.file.parent().map(Path::to_path_buf))
        }
        _ => return,
    };
    // The dialog runs a message loop: no borrow of the viewer while it is open.
    let filter = format!("{}|*.html;*.htm|", tr("FileHtml"));
    let Some(path) = save_file_dialog(hwnd, &filter, "html", &file_name, dir.as_deref()) else {
        return;
    };
    let html = {
        let Some(v) = viewer_of(hwnd) else { return };
        let s = &v.settings;
        let p = &v.pal;
        let settings = NfoHtmlSettings {
            block_width: s.block_width as usize,
            block_height: s.block_height as usize,
            font_size: s.block_height as usize,
            font_face: s.rendered_font.face.clone(),
            title: v.file.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
            color_back: html_color(p.back),
            color_text: html_color(p.text),
            color_art: html_color(p.block),
            font_bold: false,
            shadow_enable: s.glow && p.glow_alpha > 0,
            shadow_radius: s.glow_radius as usize,
            shadow_color: html_color(p.glow),
            hyperlinks_highlight: true,
            hyperlinks_color: html_color(p.link),
            hyperlinks_underline: s.link_underline,
        };
        let exporter = NfoHtmlExporter::new(&v.nfo, settings);
        if canvas { exporter.export_canvas_html() } else { exporter.export_html() }
    };
    if html.is_empty() {
        message_box(hwnd, &tr("ErrNothingToExport"), true);
        return;
    }
    if let Err(e) = std::fs::write(&path, html.as_bytes()) {
        message_box(hwnd, &format!("{}\n{}\n\n{e}", tr("ErrWriteFile"), path.display()), true);
    }
}

// Charset menu: the system popup menu. Hypothesis (to check in TC): Total Commander
// in dark mode switches its process to dark menus, so this menu follows the TC theme.
// The plugin does not change the process-wide menu mode itself.

/// `x`, `y`: screen point at the right top corner of the status bar item.
/// Colour theme menu: Default, TC Panels, separator, [ThemeN] themes.
/// `x`, `y`: screen point at the left top corner of the status bar item.
fn show_theme_menu(hwnd: HWND, x: i32, y: i32) {
    const FIRST_ID: usize = 100;
    let (items, current) = match viewer_of(hwnd) {
        Some(v) => (
            v.settings.themes.iter().map(|t| (t.id, theme_name(t))).collect::<Vec<_>>(),
            v.settings.theme,
        ),
        None => return,
    };
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        let mut separated = false;
        for (i, (id, name)) in items.iter().enumerate() {
            if matches!(id, ThemeId::Ini(_)) && !separated && i > 0 {
                AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
                separated = true;
            }
            // '&' would become a keyboard accelerator in a menu.
            let text = wide(&name.replace('&', "&&"));
            AppendMenuW(menu, MF_STRING, FIRST_ID + i, text.as_ptr());
            if *id == current {
                let cmd = (FIRST_ID + i) as u32;
                CheckMenuRadioItem(menu, cmd, cmd, cmd, MF_BYCOMMAND);
            }
        }
        let cmd = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_NONOTIFY,
            x,
            y,
            0,
            hwnd,
            std::ptr::null(),
        );
        DestroyMenu(menu);
        let idx = (cmd as usize).wrapping_sub(FIRST_ID);
        if cmd > 0 && idx < items.len() {
            if let Some(v) = viewer_of(hwnd) {
                v.set_theme(items[idx].0);
            }
        }
    }
}

fn show_charset_menu(hwnd: HWND, x: i32, y: i32) {
    let current = match viewer_of(hwnd) {
        Some(v) => v.charset,
        None => return,
    };
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        for (i, key) in CHARSET_KEYS.iter().enumerate() {
            let text = wide(&tr(key).replace('&', "&&"));
            AppendMenuW(menu, MF_STRING, i + 1, text.as_ptr());
            if i == 0 {
                AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
            }
        }
        let last = CHARSETS.len() as u32;
        CheckMenuRadioItem(menu, 1, last, current as u32 + 1, MF_BYCOMMAND);
        let cmd = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTALIGN | TPM_BOTTOMALIGN | TPM_NONOTIFY,
            x,
            y,
            0,
            hwnd,
            std::ptr::null(),
        );
        DestroyMenu(menu);
        if cmd > 0 {
            if let Some(v) = viewer_of(hwnd) {
                v.set_charset(cmd as usize - 1);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Zoom popup: a horizontal slider [−] ——o—— [+] above the zoom item.
// The popup keeps the mouse capture; a click outside or Esc closes it.

fn open_zoom_popup(hwnd: HWND, item: RECT) {
    let Some(v) = viewer_of(hwnd) else { return };
    let w = scale(240, v.dpi);
    let h = v.status_h + scale(4, v.dpi);
    let x = (item.left + item.right) / 2 - w / 2;
    let y = item.top - h - scale(2, v.dpi);
    let name = wide(ZOOM_CLASS_NAME);
    let popup = unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
            name.as_ptr(),
            std::ptr::null(),
            WS_POPUP,
            x,
            y,
            w,
            h,
            hwnd,
            std::ptr::null_mut(),
            ini::module_handle(),
            std::ptr::null(),
        )
    };
    if popup.is_null() {
        return;
    }
    unsafe { set_ptr(popup, hwnd as *mut Viewer) };
    v.zoom_popup = popup;
    v.zoom_drag = false;
    v.zoom_hover = None;
    v.invalidate();
    unsafe {
        ShowWindow(popup, SW_SHOWNOACTIVATE);
        SetCapture(popup);
    }
}

/// Owner viewer of a zoom popup (its HWND is stored in the extra bytes).
fn popup_viewer(popup: HWND) -> Option<&'static mut Viewer> {
    let owner = unsafe { get_ptr(popup) } as HWND;
    viewer_of(owner)
}

struct ZoomLayout {
    minus: RECT,
    track: RECT,
    plus: RECT,
}

fn zoom_layout(popup: HWND) -> ZoomLayout {
    let mut c = rect(0, 0, 0, 0);
    unsafe { GetClientRect(popup, &mut c) };
    let h = c.bottom;
    let pad = h / 4;
    ZoomLayout {
        minus: rect(0, 0, h, h),
        track: rect(h + pad, 0, c.right - h - pad, h),
        plus: rect(c.right - h, 0, c.right, h),
    }
}

fn zoom_part_at(l: &ZoomLayout, x: i32, y: i32) -> Option<ZoomPart> {
    if in_rect(&l.minus, x, y) {
        Some(ZoomPart::Minus)
    } else if in_rect(&l.plus, x, y) {
        Some(ZoomPart::Plus)
    } else if x >= l.track.left - 4 && x <= l.track.right + 4 && y >= 0 && y < l.track.bottom {
        Some(ZoomPart::Track)
    } else {
        None
    }
}

/// Slider position -> zoom, in 5 % steps.
fn zoom_from_x(l: &ZoomLayout, x: i32) -> i32 {
    let w = (l.track.right - l.track.left).max(1);
    let range = ZOOM_MAX - ZOOM_MIN;
    let raw = ZOOM_MIN + (x - l.track.left) * range / w;
    clamp_zoom((raw + ZOOM_FINE / 2) / ZOOM_FINE * ZOOM_FINE)
}

fn zoom_to_x(l: &ZoomLayout, zoom: i32) -> i32 {
    l.track.left + (l.track.right - l.track.left) * (clamp_zoom(zoom) - ZOOM_MIN) / (ZOOM_MAX - ZOOM_MIN)
}

fn paint_zoom_popup(popup: HWND, v: &Viewer, dc: HDC) {
    let p = &v.spal;
    let l = zoom_layout(popup);
    let mut c = rect(0, 0, 0, 0);
    unsafe {
        GetClientRect(popup, &mut c);
        fill(dc, &c, p.back);
        // 1 px border.
        fill(dc, &rect(0, 0, c.right, 1), p.border);
        fill(dc, &rect(0, c.bottom - 1, c.right, c.bottom), p.border);
        fill(dc, &rect(0, 0, 1, c.bottom), p.border);
        fill(dc, &rect(c.right - 1, 0, c.right, c.bottom), p.border);

        SetBkMode(dc, TRANSPARENT as _);
        let old = SelectObject(dc, v.fonts.status);
        for (part, r, label) in [(ZoomPart::Minus, l.minus, "\u{2212}"), (ZoomPart::Plus, l.plus, "+")] {
            let inner = rect(r.left + 2, r.top + 2, r.right - 2, r.bottom - 2);
            if v.zoom_hover == Some(part) {
                fill(dc, &inner, mix(p.back, p.active_back, 140));
            }
            SetTextColor(dc, p.text);
            draw_text(dc, label, &r, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        }
        SelectObject(dc, old);

        // Track (no scale) and the thumb.
        let cy = (l.track.top + l.track.bottom) / 2;
        fill(dc, &rect(l.track.left, cy - 1, l.track.right, cy + 1), p.border);
        let x = zoom_to_x(&l, v.zoom);
        let th = (c.bottom / 2).max(6);
        let tw2 = (th / 3).max(3);
        fill(dc, &rect(x - tw2, cy - th / 2, x + tw2 + 1, cy + th / 2), p.active_back);
    }
}

unsafe extern "system" fn zoom_wnd_proc(popup: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match catch_unwind(AssertUnwindSafe(|| zoom_handle(popup, msg, wparam, lparam))) {
        Ok(Some(r)) => r,
        _ => unsafe { DefWindowProcW(popup, msg, wparam, lparam) },
    }
}

fn zoom_handle(popup: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
    match msg {
        WM_MOUSEACTIVATE => Some(MA_NOACTIVATE as LRESULT),
        WM_ERASEBKGND => Some(1),
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = unsafe { std::mem::zeroed() };
            let dc = unsafe { BeginPaint(popup, &mut ps) };
            if let Some(v) = popup_viewer(popup) {
                paint_zoom_popup(popup, v, dc);
            }
            unsafe { EndPaint(popup, &ps) };
            Some(0)
        }
        WM_LBUTTONDOWN => {
            let (x, y) = lparam_xy(lparam);
            let l = zoom_layout(popup);
            let v = popup_viewer(popup)?;
            match zoom_part_at(&l, x, y) {
                Some(ZoomPart::Minus) => v.zoom_step(false),
                Some(ZoomPart::Plus) => v.zoom_step(true),
                Some(ZoomPart::Track) => {
                    v.zoom_drag = true;
                    v.set_zoom(zoom_from_x(&l, x));
                }
                None => {
                    // Click outside: close.
                    unsafe { DestroyWindow(popup) };
                    return Some(0);
                }
            }
            unsafe { InvalidateRect(popup, std::ptr::null(), 0) };
            Some(0)
        }
        WM_MOUSEMOVE => {
            let (x, y) = lparam_xy(lparam);
            let l = zoom_layout(popup);
            let v = popup_viewer(popup)?;
            if v.zoom_drag {
                v.set_zoom(zoom_from_x(&l, x));
            }
            let hover = zoom_part_at(&l, x, y);
            if hover != v.zoom_hover || v.zoom_drag {
                v.zoom_hover = hover;
                unsafe { InvalidateRect(popup, std::ptr::null(), 0) };
            }
            Some(0)
        }
        WM_LBUTTONUP => {
            if let Some(v) = popup_viewer(popup) {
                v.zoom_drag = false;
            }
            Some(0)
        }
        WM_MOUSEWHEEL => {
            // Windows 10/11 sends the wheel to the window under the mouse
            // ("scroll inactive windows"), here the slider itself: 5 % per notch.
            let delta = ((wparam >> 16) & 0xFFFF) as u16 as i16 as i32;
            popup_viewer(popup)?.on_zoom_wheel(delta);
            unsafe { InvalidateRect(popup, std::ptr::null(), 0) };
            Some(0)
        }
        WM_CAPTURECHANGED => {
            // Lost the mouse (another window took it): close.
            if lparam as HWND != popup {
                unsafe { PostMessageW(popup, WM_CLOSE, 0, 0) };
            }
            Some(0)
        }
        WM_DESTROY => {
            if let Some(v) = popup_viewer(popup) {
                if v.zoom_popup == popup {
                    v.zoom_popup = std::ptr::null_mut();
                    v.zoom_drag = false;
                    v.invalidate();
                }
            }
            None
        }
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Window procedure

fn lparam_xy(lparam: LPARAM) -> (i32, i32) {
    let x = (lparam & 0xFFFF) as u16 as i16 as i32;
    let y = ((lparam >> 16) & 0xFFFF) as u16 as i16 as i32;
    (x, y)
}

fn run_deferred(hwnd: HWND, d: Deferred) {
    match d {
        Deferred::None => {}
        Deferred::CharsetMenu(x, y) => show_charset_menu(hwnd, x, y),
        Deferred::ThemeMenu(x, y) => show_theme_menu(hwnd, x, y),
        Deferred::ZoomPopup(r) => open_zoom_popup(hwnd, r),
        Deferred::ContextMenu(x, y, link) => show_context_menu(hwnd, x, y, link),
        Deferred::OpenUrl(url) => {
            let op = wide("open");
            let u = wide(&url);
            unsafe {
                ShellExecuteW(hwnd, op.as_ptr(), u.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL);
            }
        }
    }
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match catch_unwind(AssertUnwindSafe(|| handle(hwnd, msg, wparam, lparam))) {
        Ok(Some(r)) => r,
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

fn handle(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
    match msg {
        WM_ERASEBKGND => Some(1),
        // Arrows only: character keys (N, P, …) stay with Lister. With
        // DLGC_WANTCHARS Lister in F3 left N / P to the plugin.
        WM_GETDLGCODE => Some(DLGC_WANTARROWS as LRESULT),
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = unsafe { std::mem::zeroed() };
            let dc = unsafe { BeginPaint(hwnd, &mut ps) };
            if let Some(v) = viewer_of(hwnd) {
                v.paint(dc);
            }
            unsafe { EndPaint(hwnd, &ps) };
            Some(0)
        }
        WM_SIZE => {
            if let Some(v) = viewer_of(hwnd) {
                v.layout();
                v.invalidate();
            }
            Some(0)
        }
        WM_VSCROLL | WM_HSCROLL => {
            let v = viewer_of(hwnd)?;
            v.on_scroll(msg == WM_VSCROLL, (wparam & 0xFFFF) as i32);
            Some(0)
        }
        WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
            let v = viewer_of(hwnd)?;
            let delta = ((wparam >> 16) & 0xFFFF) as u16 as i16 as i32;
            let keys = (wparam & 0xFFFF) as u32;
            if msg == WM_MOUSEWHEEL && (keys & MK_CONTROL_FLAG != 0 || v.cursor_over_zoom_popup()) {
                v.on_zoom_wheel(delta);
            } else {
                v.on_wheel(delta, msg == WM_MOUSEHWHEEL || keys & MK_SHIFT_FLAG != 0);
            }
            Some(0)
        }
        WM_KEYDOWN => {
            dlog!("WM_KEYDOWN vk={wparam:#04x}");
            let v = viewer_of(hwnd)?;
            v.on_key(wparam as u16);
            Some(0)
        }
        WM_LBUTTONDOWN => {
            unsafe { SetFocus(hwnd) };
            let (x, y) = lparam_xy(lparam);
            let d = {
                let v = viewer_of(hwnd)?;
                let d = v.on_lbutton_down(x, y);
                if v.selecting {
                    unsafe { SetCapture(hwnd) };
                }
                d
            };
            run_deferred(hwnd, d);
            Some(0)
        }
        WM_LBUTTONDBLCLK => {
            let (x, y) = lparam_xy(lparam);
            let v = viewer_of(hwnd)?;
            v.on_double_click(x, y);
            if v.word_drag.is_some() {
                unsafe { SetCapture(hwnd) };
            }
            Some(0)
        }
        WM_DESTROY => {
            let popup = match viewer_of(hwnd) {
                Some(v) => {
                    v.save_settings();
                    v.zoom_popup
                }
                None => std::ptr::null_mut(),
            };
            if !popup.is_null() {
                unsafe { DestroyWindow(popup) };
            }
            None
        }
        WM_MOUSEMOVE => {
            let (x, y) = lparam_xy(lparam);
            viewer_of(hwnd)?.on_mouse_move(x, y);
            Some(0)
        }
        WM_LBUTTONUP => {
            let (x, y) = lparam_xy(lparam);
            let d = viewer_of(hwnd)?.on_lbutton_up(x, y);
            unsafe { ReleaseCapture() };
            run_deferred(hwnd, d);
            Some(0)
        }
        WM_CAPTURECHANGED => {
            if let Some(v) = viewer_of(hwnd) {
                v.selecting = false;
                v.word_drag = None;
            }
            Some(0)
        }
        WM_MOUSELEAVE_MSG => {
            let v = viewer_of(hwnd)?;
            v.tracking_leave = false;
            if v.hover.take().is_some() {
                v.invalidate();
            }
            Some(0)
        }
        WM_SETCURSOR => {
            if (lparam & 0xFFFF) as u32 != HTCLIENT {
                return None;
            }
            let v = viewer_of(hwnd)?;
            let mut pt = POINT { x: 0, y: 0 };
            unsafe {
                GetCursorPos(&mut pt);
                ScreenToClient(hwnd, &mut pt);
                SetCursor(LoadCursorW(std::ptr::null_mut(), v.cursor_at(pt.x, pt.y)));
            }
            Some(1)
        }
        WM_CONTEXTMENU => {
            let screen = if lparam == -1 { None } else { Some(lparam_xy(lparam)) };
            let d = viewer_of(hwnd)?.on_context_menu(screen);
            run_deferred(hwnd, d);
            Some(0)
        }
        WM_NCDESTROY => {
            let p = unsafe { get_ptr(hwnd) };
            if !p.is_null() {
                unsafe {
                    set_ptr(hwnd, std::ptr::null_mut());
                    drop(Box::from_raw(p));
                }
            }
            None
        }
        _ => None,
    }
}
