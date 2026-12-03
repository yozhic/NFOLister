//! Plugin settings: ini sections and keys, default values, colour themes and parsing.
//! Platform independent. Reading and writing of ini files is in `ini.rs`.
//!
//! NFOLister.ini:
//!   [Cache]        written by the plugin: Mode, Charset, Zoom
//!   [Preferences]  edited by hand: UITheme, fonts, block size, glow, links, DebugLog
//!   [UIStatusBar]  status bar font and colours
//!   [Themes]     Current (the selected colour theme)
//!   [TCPanels]   Show; optional Light*/Dark* colours over the computed ones
//!   [Theme1]…[Theme8]  user colour themes: Name, Show, Light*/Dark* colours

use infekt_core::nfo_data::NfoCharset;

/// Values the plugin writes itself: Mode, Charset, Zoom.
pub const SEC_CACHE: &str = "Cache";
/// Settings edited by hand.
pub const SEC_PREFS: &str = "Preferences";
pub const SEC_STATUS: &str = "UIStatusBar";
pub const SEC_THEMES: &str = "Themes";
pub const SEC_TC_PANELS: &str = "TCPanels";

pub const KEY_MODE: &str = "Mode";
pub const KEY_CHARSET: &str = "Charset";
pub const KEY_UI_THEME: &str = "UITheme";
pub const KEY_ZOOM: &str = "Zoom";
/// [Themes] Current = default | tc-panels | 1…8
pub const KEY_CURRENT_THEME: &str = "Current";

/// Number of [ThemeN] sections read from the ini.
pub const MAX_INI_THEMES: u8 = 8;

/// Zoom limits and steps, in percent.
pub const ZOOM_MIN: i32 = 30;
pub const ZOOM_MAX: i32 = 400;
pub const ZOOM_DEFAULT: i32 = 100;
/// Fine step: Ctrl + wheel, slider drag, wheel over the slider.
pub const ZOOM_FINE: i32 = 5;
/// Coarse steps: Ctrl + plus / minus and the slider buttons.
pub const ZOOM_STEPS: &[i32] = &[30, 50, 67, 80, 90, 100, 110, 125, 150, 175, 200, 250, 300, 400];

pub fn clamp_zoom(percent: i32) -> i32 {
    percent.clamp(ZOOM_MIN, ZOOM_MAX)
}

/// Next coarse step above `percent`.
pub fn zoom_step_up(percent: i32) -> i32 {
    ZOOM_STEPS.iter().copied().find(|&z| z > percent).unwrap_or(ZOOM_MAX)
}

/// Next coarse step below `percent`.
pub fn zoom_step_down(percent: i32) -> i32 {
    ZOOM_STEPS.iter().rev().copied().find(|&z| z < percent).unwrap_or(ZOOM_MIN)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewMode {
    Rendered,
    Classic,
}

impl ViewMode {
    pub fn key(self) -> &'static str {
        match self {
            ViewMode::Rendered => "rendered",
            ViewMode::Classic => "classic",
        }
    }

    pub fn parse(s: &str) -> Option<ViewMode> {
        match s.trim().to_ascii_lowercase().as_str() {
            "rendered" => Some(ViewMode::Rendered),
            "classic" => Some(ViewMode::Classic),
            _ => None,
        }
    }
}

/// Light or dark user interface ([Main] UITheme).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiTheme {
    /// As in Total Commander: the lcp_darkmode flag from Lister (TC 10+).
    Tc,
    Light,
    Dark,
}

impl UiTheme {
    pub fn parse(s: &str) -> Option<UiTheme> {
        match s.trim().to_ascii_lowercase().as_str() {
            "tc" | "auto" => Some(UiTheme::Tc),
            "light" => Some(UiTheme::Light),
            "dark" => Some(UiTheme::Dark),
            _ => None,
        }
    }
}

/// Charsets offered in the status bar: ini key, menu label, engine value.
pub const CHARSETS: &[(&str, &str, NfoCharset)] = &[
    ("auto", "Auto", NfoCharset::Auto),
    ("cp437", "CP 437", NfoCharset::Cp437),
    ("utf-8", "UTF-8", NfoCharset::Utf8),
    ("utf-16", "UTF-16", NfoCharset::Utf16),
    ("windows-1252", "Windows-1252", NfoCharset::Windows1252),
    ("cp437-in-utf8", "CP 437 in UTF-8", NfoCharset::Cp437InUtf8),
    ("cp437-in-utf16", "CP 437 in UTF-16", NfoCharset::Cp437InUtf16),
    ("cp437-double", "CP 437 double encoded", NfoCharset::Cp437InCp437),
    ("cp437-strict", "CP 437 strict", NfoCharset::Cp437Strict),
];

pub fn charset_index(key: &str) -> Option<usize> {
    let key = key.trim().to_ascii_lowercase();
    CHARSETS.iter().position(|(k, _, _)| *k == key)
}

// ---------------------------------------------------------------------------
// Colours

/// Colour as 0x00BBGGRR (Windows COLORREF).
pub type Color = u32;

pub const fn rgb(r: u8, g: u8, b: u8) -> Color {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

fn channels(c: Color) -> (u8, u8, u8) {
    (c as u8, (c >> 8) as u8, (c >> 16) as u8)
}

/// Parse "#RRGGBB" or "RRGGBB".
pub fn parse_color(s: &str) -> Option<Color> {
    let s = s.trim().trim_start_matches('#');
    if s.len() != 6 || !s.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let v = u32::from_str_radix(s, 16).ok()?;
    Some(rgb((v >> 16) as u8, (v >> 8) as u8, v as u8))
}

/// Parse CSS "#RRGGBBAA" (or "#RRGGBB" = opaque): colour and alpha 0..=255.
pub fn parse_rgba(s: &str) -> Option<(Color, u8)> {
    let t = s.trim().trim_start_matches('#');
    match t.len() {
        6 => parse_color(t).map(|c| (c, 255)),
        8 if t.chars().all(|c| c.is_ascii_hexdigit()) => {
            let a = u8::from_str_radix(&t[6..8], 16).ok()?;
            parse_color(&t[..6]).map(|c| (c, a))
        }
        _ => None,
    }
}

/// Colour from wincmd.ini: a COLORREF (0x00BBGGRR) written as a decimal number
/// ("2105376") or as Delphi hex ("$0000EA"). Negative values ("-1") mean "not set".
pub fn parse_tc_color(s: &str) -> Option<Color> {
    let t = s.trim();
    let v = if let Some(h) = t.strip_prefix('$').or_else(|| t.strip_prefix("0x")).or_else(|| t.strip_prefix("0X")) {
        i64::from_str_radix(h, 16).ok()?
    } else {
        t.parse::<i64>().ok()?
    };
    (0..=0xFF_FFFF).contains(&v).then_some(v as Color)
}

/// Mix two colours: `t` = 0..=255 share of `b`.
pub fn mix(a: Color, b: Color, t: u32) -> Color {
    let ch = |c: Color, shift: u32| (c >> shift) & 0xFF;
    let m = |shift: u32| (ch(a, shift) * (255 - t) + ch(b, shift) * t) / 255;
    m(0) | (m(8) << 8) | (m(16) << 16)
}

/// HSL luminance on the Windows scale 0…240 (as in the Windows colour dialog).
pub fn luminance(c: Color) -> i32 {
    let (r, g, b) = channels(c);
    let max = r.max(g).max(b) as i32;
    let min = r.min(g).min(b) as i32;
    ((max + min) * 240 + 255) / 510
}

/// Change the HSL luminance by `delta` on the Windows scale 0…240 (the scale
/// of the Windows colour dialog and of ColorRGBToHLS). Hue and saturation stay.
pub fn shift_luminance(c: Color, delta: i32) -> Color {
    let (r, g, b) = channels(c);
    let (r, g, b) = (r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) / 2.0;
    let d = max - min;
    let (h, s) = if d == 0.0 {
        (0.0, 0.0)
    } else {
        let s = if l > 0.5 { d / (2.0 - max - min) } else { d / (max + min) };
        let h = if max == r {
            (g - b) / d + if g < b { 6.0 } else { 0.0 }
        } else if max == g {
            (b - r) / d + 2.0
        } else {
            (r - g) / d + 4.0
        } / 6.0;
        (h, s)
    };
    let l = (l + delta as f64 / 240.0).clamp(0.0, 1.0);

    let to_byte = |v: f64| (v * 255.0).round().clamp(0.0, 255.0) as u8;
    if s == 0.0 {
        let v = to_byte(l);
        return rgb(v, v, v);
    }
    let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
    let p = 2.0 * l - q;
    let hue = |mut t: f64| {
        if t < 0.0 {
            t += 1.0;
        }
        if t > 1.0 {
            t -= 1.0;
        }
        if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        }
    };
    rgb(to_byte(hue(h + 1.0 / 3.0)), to_byte(hue(h)), to_byte(hue(h - 1.0 / 3.0)))
}

/// Colours of the text area for one UI theme (light or dark).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ViewPalette {
    pub back: Color,
    pub text: Color,
    pub block: Color,
    pub link: Color,
    pub selection_back: Color,
    pub selection_text: Color,
    pub glow: Color,
    /// Glow intensity: alpha of the CSS colour #RRGGBBAA.
    pub glow_alpha: u8,
}

/// Ini key suffixes of ViewPalette (after "Light" / "Dark"); Glow is parsed separately.
const VIEW_KEYS: &[&str] = &["Back", "Text", "Block", "Link", "SelectionBack", "SelectionText"];

impl ViewPalette {
    /// Theme "Default", light.
    pub const LIGHT: ViewPalette = ViewPalette {
        back: rgb(0xFF, 0xFF, 0xFF),
        text: rgb(0x00, 0x00, 0x00),
        block: rgb(0x20, 0x20, 0x20),
        link: rgb(0x06, 0x45, 0xAD),
        selection_back: rgb(0xAD, 0xD6, 0xFF),
        selection_text: rgb(0x00, 0x00, 0x00),
        // iNFekt default blur colour: 50 % grey (crates/infekt/src/settings.rs:32).
        glow: rgb(0x80, 0x80, 0x80),
        glow_alpha: 0xFF,
    };

    /// Theme "Default", dark.
    pub const DARK: ViewPalette = ViewPalette {
        back: rgb(0x1E, 0x1E, 0x1E),
        text: rgb(0xD4, 0xD4, 0xD4),
        block: rgb(0xC8, 0xC8, 0xC8),
        link: rgb(0x6C, 0xB4, 0xFF),
        selection_back: rgb(0x26, 0x4F, 0x78),
        selection_text: rgb(0xFF, 0xFF, 0xFF),
        glow: rgb(0x4A, 0x6A, 0x8A),
        glow_alpha: 0xFF,
    };

    fn slot(&mut self, i: usize) -> &mut Color {
        match i {
            0 => &mut self.back,
            1 => &mut self.text,
            2 => &mut self.block,
            3 => &mut self.link,
            4 => &mut self.selection_back,
            _ => &mut self.selection_text,
        }
    }

    /// Overlay the keys `{prefix}Back`, … of one section on this palette.
    fn read(&mut self, prefix: &str, get: &dyn Fn(&str) -> Option<String>) {
        for (i, suffix) in VIEW_KEYS.iter().enumerate() {
            if let Some(c) = get(&format!("{prefix}{suffix}")).and_then(|v| parse_color(&v)) {
                *self.slot(i) = c;
            }
        }
        if let Some((c, a)) = get(&format!("{prefix}Glow")).and_then(|v| parse_rgba(&v)) {
            self.glow = c;
            self.glow_alpha = a;
        }
    }
}

/// Colours of the status bar (and of the zoom slider) for one UI theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StatusPalette {
    pub back: Color,
    pub text: Color,
    pub active_back: Color,
    pub active_text: Color,
    pub border: Color,
}

const STATUS_KEYS: &[&str] = &["Back", "Text", "ActiveBack", "ActiveText", "Border"];

impl StatusPalette {
    pub const LIGHT: StatusPalette = StatusPalette {
        back: rgb(0xF0, 0xF0, 0xF0),
        text: rgb(0x1A, 0x1A, 0x1A),
        active_back: rgb(0xD0, 0xD8, 0xE4),
        active_text: rgb(0x00, 0x00, 0x00),
        border: rgb(0xC8, 0xC8, 0xC8),
    };

    pub const DARK: StatusPalette = StatusPalette {
        back: rgb(0x2B, 0x2B, 0x2B),
        text: rgb(0xE0, 0xE0, 0xE0),
        active_back: rgb(0x3F, 0x4A, 0x5A),
        active_text: rgb(0xFF, 0xFF, 0xFF),
        border: rgb(0x3A, 0x3A, 0x3A),
    };

    fn slot(&mut self, i: usize) -> &mut Color {
        match i {
            0 => &mut self.back,
            1 => &mut self.text,
            2 => &mut self.active_back,
            3 => &mut self.active_text,
            _ => &mut self.border,
        }
    }
}

// ---------------------------------------------------------------------------
// Colour themes

/// Which colour theme: built-in "Default", "TC Panels" from wincmd.ini, or [ThemeN].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeId {
    Default,
    TcPanels,
    Ini(u8),
}

impl ThemeId {
    pub fn key(self) -> String {
        match self {
            ThemeId::Default => "default".into(),
            ThemeId::TcPanels => "tc-panels".into(),
            ThemeId::Ini(n) => n.to_string(),
        }
    }

    pub fn parse(s: &str) -> Option<ThemeId> {
        match s.trim().to_ascii_lowercase().as_str() {
            "default" => Some(ThemeId::Default),
            "tc-panels" | "tcpanels" => Some(ThemeId::TcPanels),
            v => v.parse::<u8>().ok().filter(|n| (1..=MAX_INI_THEMES).contains(n)).map(ThemeId::Ini),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Theme {
    pub id: ThemeId,
    pub name: String,
    pub light: ViewPalette,
    pub dark: ViewPalette,
}

/// Block colour of "TC Panels" from the text colour: dark text gets lighter
/// (+22), light text gets darker (−10), middle text stays (Lum 0…240).
pub fn tc_block_color(fore: Color) -> Color {
    match luminance(fore) {
        l if l <= 100 => shift_luminance(fore, 22),
        l if l >= 140 => shift_luminance(fore, -10),
        _ => fore,
    }
}

/// Theme "TC Panels": colours of Total Commander's file panels from wincmd.ini.
/// `tc(section, key)` reads wincmd.ini, `user(key)` reads [TCPanels] in
/// NFOLister.ini: user colours win over the computed ones.
///
/// Light from [Colors] and [Lister], dark from [ColorsDark] and [ListerDark]:
///   Back = BackColor, Text = ForeColor, Block = tc_block_color(ForeColor),
///   Link = LinkColor, Glow = Block with alpha AA,
///   InverseSelection=0: SelectionBack = BackColor, SelectionText = MarkColor;
///   InverseSelection=1: SelectionBack = MarkColor, SelectionText = CursorText.
/// A missing value takes the default of the table (see the tests).
pub fn tc_panels_theme(tc: &dyn Fn(&str, &str) -> Option<String>, user: &dyn Fn(&str) -> Option<String>) -> Theme {
    const GLOW_ALPHA: u8 = 0xAA;
    let part = |colors: &str, lister: &str, d: &ViewPalette| -> ViewPalette {
        let col = |sec: &str, k: &str| tc(sec, k).and_then(|v| parse_tc_color(&v));
        let back = col(colors, "BackColor");
        let fore = col(colors, "ForeColor");
        let mark = col(colors, "MarkColor");
        let cursor_text = col(colors, "CursorText");
        let inverse = tc(colors, "InverseSelection").and_then(|v| v.trim().parse::<i32>().ok());
        let (sel_back, sel_text) = match inverse {
            Some(0) => (back, mark),
            Some(1) => (mark, cursor_text),
            _ => (None, None),
        };
        let block = fore.map(tc_block_color).unwrap_or(d.block);
        ViewPalette {
            back: back.unwrap_or(d.back),
            text: fore.unwrap_or(d.text),
            block,
            link: col(lister, "LinkColor").unwrap_or(d.link),
            selection_back: sel_back.unwrap_or(d.selection_back),
            selection_text: sel_text.unwrap_or(d.selection_text),
            glow: block,
            glow_alpha: GLOW_ALPHA,
        }
    };
    // Defaults when wincmd.ini has no value.
    let light_default = ViewPalette {
        back: rgb(0xFF, 0xFF, 0xFF),
        text: rgb(0x00, 0x00, 0x00),
        block: rgb(0x17, 0x17, 0x17),
        link: rgb(0x00, 0x80, 0xFF),
        selection_back: rgb(0x00, 0x00, 0x00),
        selection_text: rgb(0xFF, 0xFF, 0xFF),
        glow: rgb(0x17, 0x17, 0x17),
        glow_alpha: GLOW_ALPHA,
    };
    let dark_default = ViewPalette {
        back: rgb(0x20, 0x20, 0x20),
        text: rgb(0xDC, 0xDC, 0xDC),
        block: rgb(0xD1, 0xD1, 0xD1),
        link: rgb(0x80, 0x80, 0xFF),
        selection_back: rgb(0xDC, 0xDC, 0xDC),
        selection_text: rgb(0x20, 0x20, 0x20),
        glow: rgb(0xD1, 0xD1, 0xD1),
        glow_alpha: GLOW_ALPHA,
    };
    let mut light = part("Colors", "Lister", &light_default);
    let mut dark = part("ColorsDark", "ListerDark", &dark_default);
    light.read("Light", user);
    dark.read("Dark", user);
    // Glow follows the block colour (also a user's block colour) unless the user set a glow.
    for (prefix, p) in [("Light", &mut light), ("Dark", &mut dark)] {
        if user(&format!("{prefix}Glow")).and_then(|v| parse_rgba(&v)).is_none() {
            p.glow = p.block;
            p.glow_alpha = GLOW_ALPHA;
        }
    }
    // The name is fixed: a Name key in [TCPanels] is ignored.
    Theme { id: ThemeId::TcPanels, name: "TC Panels".into(), light, dark }
}

// ---------------------------------------------------------------------------
// Settings

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FontSpec {
    pub face: String,
    /// Size in points. 0 = automatic (only for the rendered text font).
    pub size: i32,
}

#[derive(Clone, Debug)]
pub struct Settings {
    pub mode: ViewMode,
    /// Index in CHARSETS.
    pub charset: usize,
    pub ui_theme: UiTheme,
    pub classic_font: FontSpec,
    pub rendered_font: FontSpec,
    /// Size of one character cell in rendered mode, in pixels at 96 DPI.
    pub block_width: i32,
    pub block_height: i32,
    /// Glow around blocks in rendered mode.
    pub glow: bool,
    /// Glow radius in pixels at 96 DPI.
    pub glow_radius: i32,
    /// Zoom in percent.
    pub zoom: i32,
    /// Underline links.
    pub link_underline: bool,
    /// [Preferences] DebugLog=1: write %TEMP%\NFOLister.log.
    pub debug_log: bool,
    /// [Preferences] Language: three letters (langs\<code>.lng); "eng" = built-in English.
    pub language: String,

    pub status_font: FontSpec,
    pub status_light: StatusPalette,
    pub status_dark: StatusPalette,

    /// Themes shown in the menu, in menu order: Default, TC Panels (if shown),
    /// then [Theme1]…[Theme8] with Show=1.
    pub themes: Vec<Theme>,
    /// Selected theme; always one of `themes`.
    pub theme: ThemeId,
}

fn default_theme() -> Theme {
    Theme { id: ThemeId::Default, name: "Default".into(), light: ViewPalette::LIGHT, dark: ViewPalette::DARK }
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            mode: ViewMode::Rendered,
            charset: 0,
            ui_theme: UiTheme::Tc,
            classic_font: FontSpec { face: "Consolas".into(), size: 10 },
            rendered_font: FontSpec { face: "Consolas".into(), size: 0 },
            block_width: 7,
            block_height: 12,
            glow: true,
            // iNFekt default blur radius (crates/infekt/src/settings.rs:33).
            glow_radius: 15,
            zoom: ZOOM_DEFAULT,
            link_underline: true,
            debug_log: false,
            language: "eng".into(),
            status_font: FontSpec { face: "Segoe UI".into(), size: 9 },
            status_light: StatusPalette::LIGHT,
            status_dark: StatusPalette::DARK,
            themes: vec![default_theme()],
            theme: ThemeId::Default,
        }
    }
}

impl Settings {
    /// Build settings. `get(section, key)` reads NFOLister.ini, `tc(section, key)`
    /// reads wincmd.ini. Missing, empty or bad values fall back to defaults.
    pub fn from_lookup(get: impl Fn(&str, &str) -> Option<String>, tc: impl Fn(&str, &str) -> Option<String>) -> Settings {
        let get = |sec: &str, key: &str| get(sec, key).filter(|v| !v.trim().is_empty());
        let mut s = Settings::default();
        let int = |sec: &str, key: &str, min: i32, max: i32| -> Option<i32> {
            get(sec, key)
                .and_then(|v| v.trim().parse::<i32>().ok())
                .filter(|v| (min..=max).contains(v))
        };
        let font = |sec: &str, face_key: &str, size_key: &str, f: &mut FontSpec| {
            if let Some(face) = get(sec, face_key).map(|v| v.trim().to_string()).filter(|v| v.len() < 32) {
                f.face = face;
            }
            if let Some(size) = int(sec, size_key, 0, 72) {
                f.size = size;
            }
        };

        // [Cache] and [Preferences]
        if let Some(m) = get(SEC_CACHE, KEY_MODE).and_then(|v| ViewMode::parse(&v)) {
            s.mode = m;
        }
        if let Some(c) = get(SEC_CACHE, KEY_CHARSET).and_then(|v| charset_index(&v)) {
            s.charset = c;
        }
        if let Some(t) = get(SEC_PREFS, KEY_UI_THEME).and_then(|v| UiTheme::parse(&v)) {
            s.ui_theme = t;
        }
        font(SEC_PREFS, "ClassicFont", "ClassicFontSize", &mut s.classic_font);
        font(SEC_PREFS, "RenderedFont", "RenderedFontSize", &mut s.rendered_font);
        if s.classic_font.size == 0 {
            s.classic_font.size = 10;
        }
        if let Some(v) = int(SEC_PREFS, "BlockWidth", 2, 64) {
            s.block_width = v;
        }
        if let Some(v) = int(SEC_PREFS, "BlockHeight", 2, 128) {
            s.block_height = v;
        }
        if let Some(v) = int(SEC_PREFS, "Glow", 0, 1) {
            s.glow = v == 1;
        }
        if let Some(v) = int(SEC_PREFS, "GlowRadius", 0, 64) {
            s.glow_radius = v;
        }
        if let Some(v) = int(SEC_CACHE, KEY_ZOOM, 1, 10_000) {
            s.zoom = clamp_zoom(v);
        }
        if let Some(v) = int(SEC_PREFS, "LinkUnderline", 0, 1) {
            s.link_underline = v == 1;
        }
        if let Some(v) = int(SEC_PREFS, "DebugLog", 0, 1) {
            s.debug_log = v == 1;
        }
        if let Some(code) = get(SEC_PREFS, "Language").and_then(|v| crate::i18n::valid_code(&v)) {
            s.language = code;
        }

        // [UIStatusBar]
        font(SEC_STATUS, "Font", "FontSize", &mut s.status_font);
        if s.status_font.size == 0 {
            s.status_font.size = 9;
        }
        for (prefix, pal) in [("Light", &mut s.status_light), ("Dark", &mut s.status_dark)] {
            for (i, suffix) in STATUS_KEYS.iter().enumerate() {
                if let Some(c) = get(SEC_STATUS, &format!("{prefix}{suffix}")).and_then(|v| parse_color(&v)) {
                    *pal.slot(i) = c;
                }
            }
        }

        // [Themes] and [ThemeN]
        if int(SEC_TC_PANELS, "Show", 0, 1) != Some(0) {
            s.themes.push(tc_panels_theme(&tc, &|k: &str| get(SEC_TC_PANELS, k)));
        }
        for n in 1..=MAX_INI_THEMES {
            let sec = format!("Theme{n}");
            let show = match int(&sec, "Show", 0, 1) {
                Some(v) => v == 1,
                // No Show key: shown if the section has a name.
                None => get(&sec, "Name").is_some() || get(&sec, &format!("Name-{}", s.language)).is_some(),
            };
            if !show {
                continue;
            }
            let g = |k: &str| get(&sec, k);
            let mut light = ViewPalette::LIGHT;
            let mut dark = ViewPalette::DARK;
            light.read("Light", &g);
            dark.read("Dark", &g);
            // Name-<lng> (e.g. Name-rus for Language=rus) wins over Name; English: Name only.
            let localized = (s.language != "eng").then(|| g(&format!("Name-{}", s.language))).flatten();
            let name = localized
                .or_else(|| g("Name"))
                .map(|v| v.trim().to_string())
                .unwrap_or_else(|| format!("Theme {n}"));
            s.themes.push(Theme { id: ThemeId::Ini(n), name, light, dark });
        }
        if let Some(id) = get(SEC_THEMES, KEY_CURRENT_THEME).and_then(|v| ThemeId::parse(&v)) {
            if s.themes.iter().any(|t| t.id == id) {
                s.theme = id;
            }
        }
        s
    }

    pub fn current_theme(&self) -> &Theme {
        self.themes.iter().find(|t| t.id == self.theme).unwrap_or(&self.themes[0])
    }

    pub fn view_palette(&self, dark: bool) -> ViewPalette {
        let t = self.current_theme();
        if dark { t.dark } else { t.light }
    }

    pub fn status_palette(&self, dark: bool) -> StatusPalette {
        if dark { self.status_dark } else { self.status_light }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    type Ini = HashMap<(String, String), String>;

    fn ini(pairs: &[(&str, &str, &str)]) -> Ini {
        pairs.iter().map(|(s, k, v)| ((s.to_string(), k.to_string()), v.to_string())).collect()
    }

    fn settings_with(main: &[(&str, &str, &str)], tc: &[(&str, &str, &str)]) -> Settings {
        let m = ini(main);
        let t = ini(tc);
        Settings::from_lookup(
            |s, k| m.get(&(s.to_string(), k.to_string())).cloned(),
            |s, k| t.get(&(s.to_string(), k.to_string())).cloned(),
        )
    }

    fn settings(main: &[(&str, &str, &str)]) -> Settings {
        settings_with(main, &[])
    }

    #[test]
    fn defaults() {
        let s = settings(&[]);
        assert_eq!(s.mode, ViewMode::Rendered);
        assert_eq!(s.charset, 0);
        assert_eq!(s.ui_theme, UiTheme::Tc);
        assert_eq!(s.theme, ThemeId::Default);
        // Default + TC Panels (shown by default).
        assert_eq!(s.themes.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), ["Default", "TC Panels"]);
        assert_eq!(s.view_palette(false), ViewPalette::LIGHT);
        assert_eq!(s.status_palette(true), StatusPalette::DARK);
    }

    #[test]
    fn main_and_status_bar() {
        let s = settings(&[
            ("Cache", "Mode", "Classic"),
            ("Cache", "Charset", "UTF-8"),
            ("Preferences", "UITheme", "dark"),
            ("Preferences", "ClassicFont", "Lucida Console"),
            ("Preferences", "ClassicFontSize", "12"),
            ("Preferences", "BlockWidth", "8"),
            ("Preferences", "BlockHeight", "1000"),
            ("Preferences", "Glow", "0"),
            ("Preferences", "GlowRadius", "20"),
            ("Preferences", "LinkUnderline", "0"),
            ("Preferences", "Language", "RUS"),
            ("Cache", "Zoom", "120"),
            ("UIStatusBar", "Font", "Tahoma"),
            ("UIStatusBar", "FontSize", "11"),
            ("UIStatusBar", "LightActiveText", "#444444"),
            ("UIStatusBar", "DarkBorder", "#010203"),
            // Old sections are not read any more.
            ("NFOLister", "Mode", "rendered"),
            ("Main", "Glow", "1"),
        ]);
        assert_eq!(s.mode, ViewMode::Classic);
        assert_eq!(CHARSETS[s.charset].0, "utf-8");
        assert_eq!(s.ui_theme, UiTheme::Dark);
        assert_eq!(s.classic_font, FontSpec { face: "Lucida Console".into(), size: 12 });
        assert_eq!((s.block_width, s.block_height), (8, 12));
        assert!(!s.glow);
        assert_eq!(s.glow_radius, 20);
        assert!(!s.link_underline);
        assert_eq!(s.language, "rus");
        assert_eq!(settings(&[("Preferences", "Language", "..\\x")]).language, "eng");
        assert_eq!(s.zoom, 120);
        assert_eq!(s.status_font, FontSpec { face: "Tahoma".into(), size: 11 });
        assert_eq!(s.status_light.active_text, rgb(0x44, 0x44, 0x44));
        assert_eq!(s.status_dark.border, rgb(1, 2, 3));
        assert_eq!(settings(&[("Cache", "Zoom", "5000")]).zoom, ZOOM_MAX);
        assert_eq!(settings(&[("Cache", "Zoom", "bad")]).zoom, ZOOM_DEFAULT);
    }

    #[test]
    fn ini_themes() {
        let s = settings(&[
            ("TCPanels", "Show", "0"),
            ("Themes", "Current", "3"),
            ("Theme1", "Name", "DOS"),
            ("Theme1", "Show", "1"),
            ("Theme1", "LightBack", "#102030"),
            ("Theme1", "DarkGlow", "#01020380"),
            ("Theme1", "DarkText", ""),
            ("Theme2", "Name", "Hidden"),
            ("Theme2", "Show", "0"),
            ("Theme3", "Show", "1"),
            ("Theme9", "Name", "Too far"),
        ]);
        let names: Vec<&str> = s.themes.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["Default", "DOS", "Theme 3"]);
        assert_eq!(s.theme, ThemeId::Ini(3));
        let dos = &s.themes[1];
        assert_eq!(dos.light.back, rgb(0x10, 0x20, 0x30));
        // Missing or empty keys come from Default.
        assert_eq!(dos.light.text, ViewPalette::LIGHT.text);
        assert_eq!(dos.dark.text, ViewPalette::DARK.text);
        assert_eq!((dos.dark.glow, dos.dark.glow_alpha), (rgb(1, 2, 3), 0x80));
    }

    #[test]
    fn localized_theme_names() {
        let ini = [
            ("Theme1", "Name", "Cyberdisco"),
            ("Theme1", "Name-rus", "Кибердиско"),
            ("Theme1", "Show", "1"),
            ("Theme2", "Name", "CRT"),
            ("Theme2", "Show", "1"),
        ];
        let names = |lang: &str| {
            let mut v = ini.to_vec();
            v.push(("Preferences", "Language", lang));
            settings(&v).themes.iter().map(|t| t.name.clone()).collect::<Vec<_>>()
        };
        // Name-rus for Language=rus; no Name-deu: Name; English and empty: Name.
        assert_eq!(names("rus")[2..], ["Кибердиско", "CRT"]);
        assert_eq!(names("deu")[2..], ["Cyberdisco", "CRT"]);
        assert_eq!(names("eng")[2..], ["Cyberdisco", "CRT"]);
        assert_eq!(names("")[2..], ["Cyberdisco", "CRT"]);
    }

    #[test]
    fn current_theme_must_exist() {
        let s = settings(&[("Themes", "Current", "2"), ("Theme2", "Name", "X"), ("Theme2", "Show", "0")]);
        assert_eq!(s.theme, ThemeId::Default);
        let s = settings(&[("Themes", "Current", "tc-panels"), ("TCPanels", "Show", "0")]);
        assert_eq!(s.theme, ThemeId::Default);
        let s = settings(&[("Themes", "Current", "tc-panels")]);
        assert_eq!(s.theme, ThemeId::TcPanels);
    }

    fn tc_panels(main: &[(&str, &str, &str)], tc: &[(&str, &str, &str)]) -> Theme {
        let s = settings_with(main, tc);
        s.themes.into_iter().find(|t| t.id == ThemeId::TcPanels).unwrap()
    }

    #[test]
    fn tc_panels_defaults_match_the_table() {
        let t = tc_panels(&[], &[]);
        assert_eq!(t.light.back, rgb(0xFF, 0xFF, 0xFF));
        assert_eq!(t.light.text, rgb(0, 0, 0));
        assert_eq!(t.light.block, rgb(0x17, 0x17, 0x17));
        assert_eq!(t.light.link, rgb(0x00, 0x80, 0xFF));
        assert_eq!(t.light.selection_back, rgb(0, 0, 0));
        assert_eq!(t.light.selection_text, rgb(0xFF, 0xFF, 0xFF));
        assert_eq!((t.light.glow, t.light.glow_alpha), (rgb(0x17, 0x17, 0x17), 0xAA));
        assert_eq!(t.dark.back, rgb(0x20, 0x20, 0x20));
        assert_eq!(t.dark.text, rgb(0xDC, 0xDC, 0xDC));
        assert_eq!(t.dark.block, rgb(0xD1, 0xD1, 0xD1));
        assert_eq!(t.dark.link, rgb(0x80, 0x80, 0xFF));
        assert_eq!(t.dark.selection_back, rgb(0xDC, 0xDC, 0xDC));
        assert_eq!(t.dark.selection_text, rgb(0x20, 0x20, 0x20));
        assert_eq!((t.dark.glow, t.dark.glow_alpha), (rgb(0xD1, 0xD1, 0xD1), 0xAA));
    }

    #[test]
    fn tc_panels_computed_from_wincmd() {
        let t = tc_panels(
            &[],
            &[
                ("Colors", "BackColor", "16777215"),
                ("Colors", "ForeColor", "0"),
                ("Colors", "MarkColor", "255"),
                ("Colors", "CursorText", "$00FF00"),
                ("Colors", "InverseSelection", "1"),
                ("Lister", "LinkColor", "$800000"),
                ("ColorsDark", "ForeColor", "14474460"),
                ("ColorsDark", "BackColor", "2105376"),
                ("ColorsDark", "MarkColor", "$00FFFF"),
                ("ColorsDark", "InverseSelection", "0"),
            ],
        );
        // The values computed from black and #DCDCDC equal the table defaults.
        assert_eq!(t.light.block, rgb(0x17, 0x17, 0x17));
        assert_eq!(t.dark.block, rgb(0xD1, 0xD1, 0xD1));
        // $800000 is BGR: blue 0x80.
        assert_eq!(t.light.link, rgb(0x00, 0x00, 0x80));
        // InverseSelection=1: MarkColor / CursorText.
        assert_eq!(t.light.selection_back, rgb(0xFF, 0x00, 0x00));
        assert_eq!(t.light.selection_text, rgb(0x00, 0xFF, 0x00));
        // InverseSelection=0: BackColor / MarkColor ($00FFFF is BGR: yellow).
        assert_eq!(t.dark.selection_back, rgb(0x20, 0x20, 0x20));
        assert_eq!(t.dark.selection_text, rgb(0xFF, 0xFF, 0x00));
    }

    #[test]
    fn tc_panels_user_colours_win_and_name_is_fixed() {
        let t = tc_panels(
            &[("TCPanels", "Name", "Mine"), ("TCPanels", "LightBlock", "#010203"), ("TCPanels", "DarkGlow", "#04050680")],
            &[("Colors", "ForeColor", "0")],
        );
        assert_eq!(t.name, "TC Panels");
        assert_eq!(t.light.block, rgb(1, 2, 3));
        // Without a user glow, the glow follows the user's block, alpha AA.
        assert_eq!((t.light.glow, t.light.glow_alpha), (rgb(1, 2, 3), 0xAA));
        assert_eq!((t.dark.glow, t.dark.glow_alpha), (rgb(4, 5, 6), 0x80));
    }

    #[test]
    fn block_rule() {
        // Middle luminance (101…139) stays.
        let grey = rgb(0x80, 0x80, 0x80);
        assert_eq!(super::luminance(grey), 120);
        assert_eq!(tc_block_color(grey), grey);
        assert_eq!(super::luminance(rgb(0, 0, 0)), 0);
        assert_eq!(super::luminance(rgb(255, 255, 255)), 240);
    }

    #[test]
    fn luminance() {
        assert_eq!(shift_luminance(rgb(0, 0, 0), 240), rgb(255, 255, 255));
        assert_eq!(shift_luminance(rgb(255, 255, 255), -240), 0);
        // Hue stays: a darker red is still red.
        let c = shift_luminance(rgb(200, 50, 50), -20);
        let (r, g, b) = channels(c);
        assert!(r > g && g == b && r < 200, "{r} {g} {b}");
    }

    #[test]
    fn tc_colors() {
        assert_eq!(parse_tc_color("2105376"), Some(0x202020));
        assert_eq!(parse_tc_color("$0000EA"), Some(0x0000EA));
        assert_eq!(parse_tc_color("-1"), None);
        assert_eq!(parse_tc_color("x"), None);
        assert_eq!(parse_tc_color("16777216"), None);
    }

    #[test]
    fn theme_ids() {
        for id in [ThemeId::Default, ThemeId::TcPanels, ThemeId::Ini(1), ThemeId::Ini(8)] {
            assert_eq!(ThemeId::parse(&id.key()), Some(id));
        }
        assert_eq!(ThemeId::parse("9"), None);
        assert_eq!(ThemeId::parse("0"), None);
    }

    /// The sample ini shipped with the plugin is read without surprises.
    #[test]
    fn shipped_sample_ini() {
        let text = include_str!("../NFOLister.sample.ini");
        let mut map = Ini::new();
        let mut sec = String::new();
        for line in text.lines() {
            let line = line.trim();
            if line.starts_with(';') || line.is_empty() {
                continue;
            }
            if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                sec = name.to_string();
            } else if let Some((k, v)) = line.split_once('=') {
                map.insert((sec.clone(), k.trim().to_string()), v.trim().to_string());
            }
        }
        let s = Settings::from_lookup(|a, b| map.get(&(a.to_string(), b.to_string())).cloned(), |_, _| None);
        let names: Vec<&str> = s.themes.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["Default", "TC Panels", "DOS", "CRT", "Cyberdisco"]);
        assert_eq!(s.theme, ThemeId::Default);
        assert_eq!(s.mode, ViewMode::Rendered);
        assert_eq!(s.ui_theme, UiTheme::Tc);
        assert_eq!(s.status_light, StatusPalette::LIGHT);
        assert_eq!(s.status_dark, StatusPalette::DARK);
        let dos = &s.themes[2];
        assert_eq!(dos.light.back, rgb(0xDF, 0xE3, 0xE7));
        assert_eq!((dos.light.glow, dos.light.glow_alpha), (rgb(0x00, 0x38, 0x71), 0xAA));
        assert_eq!(dos.dark.text, rgb(0x00, 0xFF, 0xFF));
        assert_eq!((dos.dark.glow, dos.dark.glow_alpha), (rgb(0x00, 0xFF, 0xFF), 0xAA));
        // [TCPanels] has only Show=1: the colours come from wincmd.ini / table defaults.
        assert_eq!(s.themes[1].light.block, rgb(0x17, 0x17, 0x17));
    }

    #[test]
    fn zoom_steps() {
        assert_eq!(zoom_step_up(100), 110);
        assert_eq!(zoom_step_up(105), 110);
        assert_eq!(zoom_step_down(105), 100);
        assert_eq!(zoom_step_down(100), 90);
        assert_eq!(zoom_step_up(400), ZOOM_MAX);
        assert_eq!(zoom_step_down(30), ZOOM_MIN);
    }

    #[test]
    fn colors() {
        assert_eq!(parse_color("#FF0000"), Some(0x0000FF));
        assert_eq!(parse_color("00ff00"), Some(0x00FF00));
        assert_eq!(parse_color("#12345"), None);
        assert_eq!(parse_rgba("#FF000080"), Some((0x0000FF, 0x80)));
        assert_eq!(parse_rgba("#00ff00"), Some((0x00FF00, 0xFF)));
        assert_eq!(parse_rgba("#00ff00f"), None);
        assert_eq!(parse_rgba("#00ff00zz"), None);
        assert_eq!(mix(rgb(0, 0, 0), rgb(255, 255, 255), 255), rgb(255, 255, 255));
        assert_eq!(mix(rgb(0, 0, 0), rgb(255, 255, 255), 0), 0);
    }
}
