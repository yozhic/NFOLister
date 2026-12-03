//! Interface translations: langs\<code>.lng next to the plugin, selected with
//! [Preferences] Language=<code> (three letters, e.g. rus). English is built in.
//!
//! File format (UTF-8, BOM allowed): `Key=Text` per line, `;` starts a comment,
//! `[Section]` lines are allowed and ignored. An empty or missing text falls
//! back to English. `%1`, `%2` are replaced with values; `\n` is a line break.
//! Platform independent, covered by tests.

use std::collections::HashMap;
use std::sync::RwLock;

/// (group, key, English text). The order is the order in the .lng files.
pub const STRINGS: &[(&str, &str, &str)] = &[
    ("Status bar", "Rendered", "Rendered"),
    ("Status bar", "Classic", "Classic"),
    ("Status bar", "Theme", "Theme: %1"),
    ("Themes", "ThemeDefault", "Default"),
    ("Themes", "ThemeTCPanels", "TC Panels"),
    ("Charsets", "CharsetAuto", "Auto"),
    ("Charsets", "CharsetAutoDetected", "Auto: %1"),
    ("Charsets", "CharsetCp437", "CP 437"),
    ("Charsets", "CharsetUtf8", "UTF-8"),
    ("Charsets", "CharsetUtf16", "UTF-16"),
    ("Charsets", "CharsetWindows1252", "Windows-1252"),
    ("Charsets", "CharsetCp437InUtf8", "CP 437 in UTF-8"),
    ("Charsets", "CharsetCp437InUtf16", "CP 437 in UTF-16"),
    ("Charsets", "CharsetCp437Double", "CP 437 double encoded"),
    ("Charsets", "CharsetCp437Strict", "CP 437 strict"),
    ("Context menu", "Copy", "Copy"),
    ("Context menu", "SelectAllText", "Select All Text"),
    ("Context menu", "SelectAll", "Select All"),
    ("Context menu", "CopyShortcut", "Copy shortcut"),
    ("Context menu", "Export", "Export"),
    ("Context menu", "ExportPng", "As PNG..."),
    ("Context menu", "ExportPngTransparent", "As PNG (transparent)..."),
    ("Context menu", "ExportHtml", "As HTML..."),
    ("Context menu", "ExportHtmlCanvas", "As HTML (Canvas)..."),
    ("Context menu", "ExportPdf", "As PDF..."),
    ("Context menu", "ExportPdfDin", "As PDF (DIN size)..."),
    ("Save dialog", "FileHtml", "HTML File"),
    ("Save dialog", "FilePng", "PNG File"),
    ("Save dialog", "FilePdf", "PDF File"),
    ("Messages", "ErrChooseCharset", "Choose another charset in the status bar."),
    ("Messages", "ErrNothingToExport", "Nothing to export."),
    ("Messages", "ErrWriteFile", "Unable to write the file:"),
    ("Messages", "ErrNoMemory", "Not enough memory to draw the picture."),
    ("Messages", "ErrTooLargePng", "The picture is too large to export (%1 × %2 pixels)."),
    ("Messages", "ErrLargerThanDin", "The picture is larger than DIN 2A0."),
    ("Messages", "ErrTooLargePdf", "The picture is too large for one PDF page (%1 × %2 pt)."),
];

/// Translation keys of the charsets, in the order of config::CHARSETS.
pub const CHARSET_KEYS: &[&str] = &[
    "CharsetAuto",
    "CharsetCp437",
    "CharsetUtf8",
    "CharsetUtf16",
    "CharsetWindows1252",
    "CharsetCp437InUtf8",
    "CharsetCp437InUtf16",
    "CharsetCp437Double",
    "CharsetCp437Strict",
];

/// Parse a .lng file: Key=Text lines.
pub fn parse(text: &str) -> HashMap<String, String> {
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    let mut map = HashMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('[') {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            let v = v.trim().replace("\\n", "\n");
            if !v.is_empty() {
                map.insert(k.trim().to_string(), v);
            }
        }
    }
    map
}

/// A valid language code: three ASCII letters. "eng" means built-in English.
pub fn valid_code(code: &str) -> Option<String> {
    let c = code.trim().to_ascii_lowercase();
    (c.len() == 3 && c.chars().all(|ch| ch.is_ascii_lowercase())).then_some(c)
}

static CURRENT: RwLock<Option<HashMap<String, String>>> = RwLock::new(None);

/// Use these translations (None = English).
pub fn set(map: Option<HashMap<String, String>>) {
    if let Ok(mut g) = CURRENT.write() {
        *g = map;
    }
}

fn english(key: &str) -> &'static str {
    STRINGS.iter().find(|(_, k, _)| *k == key).map(|(_, _, t)| *t).unwrap_or("?")
}

fn lookup(map: Option<&HashMap<String, String>>, key: &str) -> String {
    map.and_then(|m| m.get(key).cloned()).unwrap_or_else(|| english(key).to_string())
}

/// Text for `key` in the current language.
pub fn tr(key: &str) -> String {
    let g = CURRENT.read().ok();
    lookup(g.as_ref().and_then(|g| g.as_ref()), key)
}

/// Text for `key` with %1, %2, … replaced by `args`.
pub fn trf(key: &str, args: &[&str]) -> String {
    let mut s = tr(key);
    for (i, a) in args.iter().enumerate().rev() {
        s = s.replace(&format!("%{}", i + 1), a);
    }
    s
}

/// Contents of a .lng file: every key with its English text as a comment;
/// `with_english` = the English text as the value (template), else empty.
pub fn make_file(header: &str, with_english: bool) -> String {
    let mut out = String::from(header);
    let mut group = "";
    for (g, k, t) in STRINGS {
        if *g != group {
            out.push_str(&format!("\n; --- {g} ---\n"));
            group = g;
        }
        out.push_str(&format!("; {t}\n{k}={}\n", if with_english { *t } else { "" }));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_fallback() {
        let m = parse("\u{FEFF}; comment\n[Strings]\nRendered = Визуализация\nClassic=\nTheme=Тема: %1\nBad line\n");
        assert_eq!(lookup(Some(&m), "Rendered"), "Визуализация");
        // Empty value and missing key: English.
        assert_eq!(lookup(Some(&m), "Classic"), "Classic");
        assert_eq!(lookup(Some(&m), "Copy"), "Copy");
        assert_eq!(lookup(None, "Copy"), "Copy");
        assert_eq!(m.get("Theme").unwrap(), "Тема: %1");
    }

    #[test]
    fn codes() {
        assert_eq!(valid_code("RUS"), Some("rus".into()));
        assert_eq!(valid_code("ru"), None);
        assert_eq!(valid_code("../x"), None);
        assert_eq!(valid_code("r1s"), None);
    }

    #[test]
    fn keys_unique_and_charsets_covered() {
        let mut keys: Vec<&str> = STRINGS.iter().map(|s| s.1).collect();
        keys.sort();
        let n = keys.len();
        keys.dedup();
        assert_eq!(keys.len(), n, "duplicate keys");
        assert_eq!(CHARSET_KEYS.len(), crate::config::CHARSETS.len());
        for k in CHARSET_KEYS {
            assert_ne!(english(k), "?", "{k}");
        }
    }

    /// The shipped .lng files contain exactly the plugin's keys.
    #[test]
    fn shipped_files_in_sync() {
        for (name, text) in [("template.lng", include_str!("../langs/template.lng")), ("rus.lng", include_str!("../langs/rus.lng"))] {
            let mut file_keys: Vec<String> = text
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty() && !l.starts_with(';') && !l.starts_with('[') && !l.starts_with('\u{FEFF}'))
                .filter_map(|l| l.split_once('=').map(|(k, _)| k.trim().to_string()))
                .collect();
            file_keys.sort();
            let mut keys: Vec<String> = STRINGS.iter().map(|s| s.1.to_string()).collect();
            keys.sort();
            assert_eq!(file_keys, keys, "{name}");
        }
        // The template's values are the English texts.
        let t = parse(include_str!("../langs/template.lng"));
        for (_, k, e) in STRINGS {
            assert_eq!(t.get(*k).map(String::as_str), Some(*e), "{k}");
        }
    }

    /// Writes langs/template.lng and langs/rus.lng (rus only if missing or empty).
    /// Run: cargo test write_lang_files -- --ignored
    #[test]
    #[ignore]
    fn write_lang_files() {
        let head = "\u{FEFF}; NFOLister interface language file (UTF-8).\n\
                    ; Use: copy this file to langs\\<code>.lng (three letters, e.g. deu.lng),\n\
                    ; write the translations after \"=\" and set [Preferences] Language=<code>\n\
                    ; in NFOLister.ini. Lines starting with \";\" are comments.\n\
                    ; An empty or missing text uses the built-in English.\n\
                    ; %1, %2 = values inserted by the plugin. \\n = line break.\n\
                    ;\n; Language: English\n; Author:\n";
        let crlf = |s: String| s.replace('\n', "\r\n");
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("langs");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("template.lng"), crlf(make_file(head, true))).unwrap();
        let rus = dir.join("rus.lng");
        if std::fs::metadata(&rus).map(|m| m.len() == 0).unwrap_or(true) {
            let head = head
                .replace("; Use: copy this file to langs\\<code>.lng (three letters, e.g. deu.lng),\n; write the translations after \"=\" and set [Preferences] Language=<code>\n; in NFOLister.ini.", "; Russian. Set [Preferences] Language=rus in NFOLister.ini.")
                .replace("; Language: English", "; Language: Русский");
            std::fs::write(rus, crlf(make_file(&head, false))).unwrap();
        }
    }
}
