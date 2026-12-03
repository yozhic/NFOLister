//! NFOLister.ini read and written by the plugin itself, in UTF-8.
//!
//! The Windows ini functions (GetPrivateProfileStringW) read a file without a
//! UTF-16 BOM in the system ANSI code page, so UTF-8 text such as
//! `Name-rus=Кибердиско` came out garbled. Here:
//! - reading: UTF-8 (with or without BOM); UTF-16 LE with BOM; anything else is
//!   decoded with `ansi` (the system code page, for old files);
//! - writing: UTF-8 with BOM, CRLF; comments, empty lines and the order of
//!   lines stay as they are; only the changed value is replaced.
//!
//! Sections and keys are case-insensitive (as in Windows). A value is the text
//! after the first `=`, trimmed; matching quotes around it are removed.
//! Platform independent, covered by tests.

pub struct IniFile {
    lines: Vec<String>,
}

const BOM: &str = "\u{FEFF}";

fn section_name(line: &str) -> Option<&str> {
    let t = line.trim();
    t.strip_prefix('[').and_then(|r| r.strip_suffix(']')).map(str::trim)
}

fn key_value(line: &str) -> Option<(&str, &str)> {
    let t = line.trim_start();
    if t.starts_with(';') || t.starts_with('#') || t.starts_with('[') {
        return None;
    }
    let (k, v) = t.split_once('=')?;
    Some((k.trim(), v.trim()))
}

fn unquote(v: &str) -> &str {
    for q in ['"', '\''] {
        if v.len() >= 2 && v.starts_with(q) && v.ends_with(q) {
            return &v[1..v.len() - 1];
        }
    }
    v
}

/// Text of an ini file from its bytes. `ansi` decodes bytes that are not UTF-8.
pub fn decode(bytes: &[u8], ansi: &dyn Fn(&[u8]) -> String) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(rest).into_owned();
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let units: Vec<u16> = rest.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        return String::from_utf16_lossy(&units);
    }
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => ansi(bytes),
    }
}

impl IniFile {
    pub fn parse(text: &str) -> IniFile {
        let text = text.strip_prefix(BOM).unwrap_or(text);
        let mut lines: Vec<String> = text.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l).to_string()).collect();
        // A final line break gives one empty element: drop it (to_bytes adds it back).
        if lines.last().is_some_and(String::is_empty) {
            lines.pop();
        }
        IniFile { lines }
    }

    pub fn empty() -> IniFile {
        IniFile { lines: Vec::new() }
    }

    /// Value of `key` in `section`; None if missing or empty.
    pub fn get(&self, section: &str, key: &str) -> Option<String> {
        let mut inside = false;
        for line in &self.lines {
            if let Some(name) = section_name(line) {
                inside = name.eq_ignore_ascii_case(section);
                continue;
            }
            if inside {
                if let Some((k, v)) = key_value(line) {
                    if k.eq_ignore_ascii_case(key) {
                        let v = unquote(v);
                        return (!v.is_empty()).then(|| v.to_string());
                    }
                }
            }
        }
        None
    }

    /// Set `key` in `section`: replace the value in place, or add the key after
    /// the last key of the section, or add the section at the end.
    pub fn set(&mut self, section: &str, key: &str, value: &str) {
        let mut inside = false;
        let mut section_found = false;
        let mut last_key_line: Option<usize> = None;
        let mut section_line: Option<usize> = None;
        for i in 0..self.lines.len() {
            if let Some(name) = section_name(&self.lines[i]) {
                if inside {
                    break; // end of our section
                }
                inside = name.eq_ignore_ascii_case(section);
                if inside {
                    section_found = true;
                    section_line = Some(i);
                }
                continue;
            }
            if inside {
                if let Some((k, _)) = key_value(&self.lines[i]) {
                    if k.eq_ignore_ascii_case(key) {
                        // Keep the indentation and the spelling of the key.
                        let indent: String = self.lines[i].chars().take_while(|c| c.is_whitespace()).collect();
                        self.lines[i] = format!("{indent}{k}={value}");
                        return;
                    }
                    last_key_line = Some(i);
                }
            }
        }
        let new_line = format!("{key}={value}");
        if section_found {
            let at = last_key_line.or(section_line).unwrap() + 1;
            self.lines.insert(at, new_line);
        } else {
            if self.lines.last().is_some_and(|l| !l.trim().is_empty()) {
                self.lines.push(String::new());
            }
            self.lines.push(format!("[{section}]"));
            self.lines.push(new_line);
        }
    }

    /// UTF-8 with BOM, CRLF line ends.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut s = String::from(BOM);
        for line in &self.lines {
            s.push_str(line);
            s.push_str("\r\n");
        }
        s.into_bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "; comment\r\n[Cache]\r\nMode=rendered\r\n; note\r\nZoom = 100\r\n\r\n[Theme3]\r\nName=Cyberdisco\r\nName-rus=Кибердиско\r\nShow=\"1\"\r\nEmpty=\r\n";

    #[test]
    fn get_values() {
        let f = IniFile::parse(TEXT);
        assert_eq!(f.get("cache", "MODE").as_deref(), Some("rendered"));
        assert_eq!(f.get("Cache", "Zoom").as_deref(), Some("100"));
        assert_eq!(f.get("Theme3", "Name-rus").as_deref(), Some("Кибердиско"));
        assert_eq!(f.get("Theme3", "Show").as_deref(), Some("1"));
        assert_eq!(f.get("Theme3", "Empty"), None);
        assert_eq!(f.get("Theme3", "Mode"), None);
        assert_eq!(f.get("Nope", "Mode"), None);
    }

    #[test]
    fn set_keeps_everything_else() {
        let mut f = IniFile::parse(TEXT);
        f.set("Cache", "zoom", "125");
        f.set("Cache", "Charset", "utf-8");
        f.set("Themes", "Current", "3");
        let out = String::from_utf8(f.to_bytes()).unwrap();
        let expected = "\u{FEFF}; comment\r\n[Cache]\r\nMode=rendered\r\n; note\r\nZoom=125\r\nCharset=utf-8\r\n\r\n[Theme3]\r\nName=Cyberdisco\r\nName-rus=Кибердиско\r\nShow=\"1\"\r\nEmpty=\r\n\r\n[Themes]\r\nCurrent=3\r\n";
        assert_eq!(out, expected);
        // Round trip.
        let g = IniFile::parse(&out);
        assert_eq!(g.get("Cache", "Zoom").as_deref(), Some("125"));
        assert_eq!(g.get("Themes", "Current").as_deref(), Some("3"));
    }

    #[test]
    fn set_in_empty_section_and_file() {
        let mut f = IniFile::parse("[Cache]\r\n[Preferences]\r\nGlow=1\r\n");
        f.set("Cache", "Mode", "classic");
        assert_eq!(f.get("Cache", "Mode").as_deref(), Some("classic"));
        assert_eq!(f.lines[1], "Mode=classic");
        let mut e = IniFile::empty();
        e.set("Cache", "Mode", "classic");
        assert_eq!(String::from_utf8(e.to_bytes()).unwrap(), "\u{FEFF}[Cache]\r\nMode=classic\r\n");
    }

    #[test]
    fn decodings() {
        let ansi = |b: &[u8]| format!("ANSI:{}", b.len());
        // UTF-8 with and without BOM.
        assert_eq!(decode("Name=Кибер".as_bytes(), &ansi), "Name=Кибер");
        let mut bom = vec![0xEF, 0xBB, 0xBF];
        bom.extend_from_slice("A=Б".as_bytes());
        assert_eq!(decode(&bom, &ansi), "A=Б");
        // UTF-16 LE with BOM.
        let mut u16le = vec![0xFF, 0xFE];
        for u in "A=Б".encode_utf16() {
            u16le.extend_from_slice(&u.to_le_bytes());
        }
        assert_eq!(decode(&u16le, &ansi), "A=Б");
        // Windows-1251 bytes are not UTF-8: the ANSI decoder is used.
        assert_eq!(decode(&[b'N', b'=', 0xDD, 0xCB, 0xD2], &ansi), "ANSI:5");
    }
}
