//! Plugin settings: names of ini keys, default values and parsing.
//! Platform independent. Reading and writing of ini files is in `ini.rs`.

use infekt_core::nfo_data::NfoCharset;

/// Section name in every settings file.
pub const SECTION: &str = "NFOLister";

pub const KEY_MODE: &str = "Mode";
pub const KEY_CHARSET: &str = "Charset";
pub const KEY_THEME: &str = "Theme";
pub const KEY_ZOOM: &str = "Zoom";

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeChoice {
    /// As in Total Commander: the lcp_darkmode flag from Lister (TC 10+).
    Tc,
    Light,
    Dark,
}

impl ThemeChoice {
    pub fn parse(s: &str) -> Option<ThemeChoice> {
        match s.trim().to_ascii_lowercase().as_str() {
            "tc" | "auto" => Some(ThemeChoice::Tc),
            "light" => Some(ThemeChoice::Light),
            "dark" => Some(ThemeChoice::Dark),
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

/// Colour as 0x00BBGGRR (Windows COLORREF).
pub type Color = u32;

pub const fn rgb(r: u8, g: u8, b: u8) -> Color {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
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

/// Mix two colours: `t` = 0..=255 share of `b`.
pub fn mix(a: Color, b: Color, t: u32) -> Color {
    let ch = |c: Color, shift: u32| (c >> shift) & 0xFF;
    let m = |shift: u32| (ch(a, shift) * (255 - t) + ch(b, shift) * t) / 255;
    m(0) | (m(8) << 8) | (m(16) << 16)
}

/// Colours of one theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    pub back: Color,
    pub text: Color,
    pub block: Color,
    pub link: Color,
    pub selection_back: Color,
    pub selection_text: Color,
    pub status_back: Color,
    pub status_text: Color,
    pub status_active_back: Color,
    pub status_active_text: Color,
    pub status_border: Color,
    pub glow: Color,
    /// Glow intensity: alpha of the CSS colour #RRGGBBAA.
    pub glow_alpha: u8,
}

/// Ini key suffixes, the same for both themes: LightBack, DarkBack, ...
pub const PALETTE_KEYS: &[&str] = &[
    "Back",
    "Text",
    "Block",
    "Link",
    "SelectionBack",
    "SelectionText",
    "StatusBack",
    "StatusText",
    "StatusActiveBack",
    "StatusActiveText",
    "StatusBorder",
];

impl Palette {
    pub const LIGHT: Palette = Palette {
        back: rgb(0xFF, 0xFF, 0xFF),
        text: rgb(0x00, 0x00, 0x00),
        block: rgb(0x20, 0x20, 0x20),
        link: rgb(0x06, 0x45, 0xAD),
        selection_back: rgb(0xAD, 0xD6, 0xFF),
        selection_text: rgb(0x00, 0x00, 0x00),
        status_back: rgb(0xF0, 0xF0, 0xF0),
        status_text: rgb(0x1A, 0x1A, 0x1A),
        status_active_back: rgb(0xD0, 0xD8, 0xE4),
        status_active_text: rgb(0x00, 0x00, 0x00),
        status_border: rgb(0xC8, 0xC8, 0xC8),
        // iNFekt default blur colour: 50 % grey (crates/infekt/src/settings.rs:32).
        glow: rgb(0x80, 0x80, 0x80),
        glow_alpha: 0xFF,
    };

    pub const DARK: Palette = Palette {
        back: rgb(0x1E, 0x1E, 0x1E),
        text: rgb(0xD4, 0xD4, 0xD4),
        block: rgb(0xC8, 0xC8, 0xC8),
        link: rgb(0x6C, 0xB4, 0xFF),
        selection_back: rgb(0x26, 0x4F, 0x78),
        selection_text: rgb(0xFF, 0xFF, 0xFF),
        status_back: rgb(0x2B, 0x2B, 0x2B),
        status_text: rgb(0xE0, 0xE0, 0xE0),
        status_active_back: rgb(0x3F, 0x4A, 0x5A),
        status_active_text: rgb(0xFF, 0xFF, 0xFF),
        status_border: rgb(0x3A, 0x3A, 0x3A),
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
            5 => &mut self.selection_text,
            6 => &mut self.status_back,
            7 => &mut self.status_text,
            8 => &mut self.status_active_back,
            9 => &mut self.status_active_text,
            _ => &mut self.status_border,
        }
    }
}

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
    pub theme: ThemeChoice,
    pub light: Palette,
    pub dark: Palette,
    pub classic_font: FontSpec,
    pub rendered_font: FontSpec,
    pub status_font: FontSpec,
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
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            mode: ViewMode::Rendered,
            charset: 0,
            theme: ThemeChoice::Tc,
            light: Palette::LIGHT,
            dark: Palette::DARK,
            classic_font: FontSpec { face: "Consolas".into(), size: 10 },
            rendered_font: FontSpec { face: "Consolas".into(), size: 0 },
            status_font: FontSpec { face: "Segoe UI".into(), size: 9 },
            block_width: 7,
            block_height: 12,
            glow: true,
            // iNFekt default blur radius (crates/infekt/src/settings.rs:33).
            glow_radius: 15,
            zoom: ZOOM_DEFAULT,
            link_underline: true,
        }
    }
}

impl Settings {
    /// Build settings from a key lookup. Unknown or bad values fall back to defaults.
    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Settings {
        let mut s = Settings::default();
        let int = |key: &str, min: i32, max: i32| -> Option<i32> {
            get(key)
                .and_then(|v| v.trim().parse::<i32>().ok())
                .filter(|v| (min..=max).contains(v))
        };

        if let Some(m) = get(KEY_MODE).and_then(|v| ViewMode::parse(&v)) {
            s.mode = m;
        }
        if let Some(c) = get(KEY_CHARSET).and_then(|v| charset_index(&v)) {
            s.charset = c;
        }
        if let Some(t) = get(KEY_THEME).and_then(|v| ThemeChoice::parse(&v)) {
            s.theme = t;
        }

        for (prefix, palette) in [("Light", &mut s.light), ("Dark", &mut s.dark)] {
            // Names of 0.3.0 and earlier, still read (the new names win).
            if let Some(c) = get(&format!("{prefix}Selection")).and_then(|v| parse_color(&v)) {
                palette.selection_back = c;
            }
            if let Some(c) = get(&format!("{prefix}StatusActive")).and_then(|v| parse_color(&v)) {
                palette.status_active_back = c;
            }
            for (i, suffix) in PALETTE_KEYS.iter().enumerate() {
                if let Some(c) = get(&format!("{prefix}{suffix}")).and_then(|v| parse_color(&v)) {
                    *palette.slot(i) = c;
                }
            }
            if let Some((c, a)) = get(&format!("{prefix}Glow")).and_then(|v| parse_rgba(&v)) {
                palette.glow = c;
                palette.glow_alpha = a;
            }
        }

        for (prefix, font) in [
            ("ClassicFont", &mut s.classic_font),
            ("RenderedFont", &mut s.rendered_font),
            ("StatusFont", &mut s.status_font),
        ] {
            if let Some(face) = get(prefix).map(|v| v.trim().to_string()).filter(|v| !v.is_empty() && v.len() < 32) {
                font.face = face;
            }
            if let Some(size) = int(&format!("{prefix}Size"), 0, 72) {
                font.size = size;
            }
        }
        if s.classic_font.size == 0 {
            s.classic_font.size = 10;
        }
        if s.status_font.size == 0 {
            s.status_font.size = 9;
        }

        if let Some(v) = int("BlockWidth", 2, 64) {
            s.block_width = v;
        }
        if let Some(v) = int("BlockHeight", 2, 128) {
            s.block_height = v;
        }
        if let Some(v) = int("Glow", 0, 1) {
            s.glow = v == 1;
        }
        if let Some(v) = int("GlowRadius", 0, 64) {
            s.glow_radius = v;
        }
        if let Some(v) = int(KEY_ZOOM, 1, 10_000) {
            s.zoom = clamp_zoom(v);
        }
        if let Some(v) = int("LinkUnderline", 0, 1) {
            s.link_underline = v == 1;
        }
        s
    }

    pub fn palette(&self, dark: bool) -> Palette {
        if dark { self.dark } else { self.light }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn settings(pairs: &[(&str, &str)]) -> Settings {
        let map: HashMap<String, String> = pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        Settings::from_lookup(|k| map.get(k).cloned())
    }

    #[test]
    fn defaults() {
        let s = settings(&[]);
        assert_eq!(s.mode, ViewMode::Rendered);
        assert_eq!(s.charset, 0);
        assert_eq!(s.theme, ThemeChoice::Tc);
        assert_eq!(s.light, Palette::LIGHT);
    }

    #[test]
    fn parse_values() {
        let s = settings(&[
            ("Mode", "Classic"),
            ("Charset", "UTF-8"),
            ("Theme", "dark"),
            ("DarkBack", "#102030"),
            ("LightText", "bad"),
            ("ClassicFont", "Lucida Console"),
            ("ClassicFontSize", "12"),
            ("BlockWidth", "8"),
            ("BlockHeight", "1000"),
            ("Glow", "0"),
            ("GlowRadius", "20"),
            ("LightGlow", "#01020380"),
            ("DarkGlow", "#0a0b0c"),
            ("LinkUnderline", "0"),
            ("Zoom", "120"),
            ("LightSelection", "#111111"),
            ("DarkSelection", "#222222"),
            ("DarkSelectionBack", "#333333"),
            ("LightStatusActiveText", "#444444"),
        ]);
        assert_eq!(s.mode, ViewMode::Classic);
        assert_eq!(CHARSETS[s.charset].0, "utf-8");
        assert_eq!(s.theme, ThemeChoice::Dark);
        assert_eq!(s.dark.back, rgb(0x10, 0x20, 0x30));
        assert_eq!(s.light.text, Palette::LIGHT.text);
        assert_eq!(s.classic_font, FontSpec { face: "Lucida Console".into(), size: 12 });
        assert_eq!(s.block_width, 8);
        assert_eq!(s.block_height, 12);
        assert!(!s.glow);
        assert_eq!(s.glow_radius, 20);
        assert_eq!((s.light.glow, s.light.glow_alpha), (rgb(1, 2, 3), 0x80));
        assert_eq!((s.dark.glow, s.dark.glow_alpha), (rgb(10, 11, 12), 0xFF));
        assert!(!s.link_underline);
        assert_eq!(s.zoom, 120);
        assert_eq!(s.light.selection_back, rgb(0x11, 0x11, 0x11));
        assert_eq!(s.dark.selection_back, rgb(0x33, 0x33, 0x33));
        assert_eq!(s.light.status_active_text, rgb(0x44, 0x44, 0x44));
        assert_eq!(settings(&[("Zoom", "5000")]).zoom, ZOOM_MAX);
        assert_eq!(settings(&[("Zoom", "bad")]).zoom, ZOOM_DEFAULT);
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
