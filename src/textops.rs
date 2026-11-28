//! Text operations on the character grid: search and selection.
//! Platform independent, covered by unit tests.

/// A position in the grid: row (line) and column (character index).
/// For selections, `col` is a caret position *between* characters.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Pos {
    pub row: usize,
    pub col: usize,
}

impl Pos {
    pub fn new(row: usize, col: usize) -> Pos {
        Pos { row, col }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SearchOptions {
    pub match_case: bool,
    pub whole_words: bool,
    pub backwards: bool,
}

/// A search hit: `start` is the first character, `len` is the number of characters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hit {
    pub start: Pos,
    pub len: usize,
}

impl Hit {
    pub fn end(&self) -> Pos {
        Pos::new(self.start.row, self.start.col + self.len)
    }
}

fn fold(c: char, match_case: bool) -> char {
    if match_case {
        c
    } else {
        c.to_lowercase().next().unwrap_or(c)
    }
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn matches_at(line: &[char], at: usize, needle: &[char], opts: &SearchOptions) -> bool {
    if at + needle.len() > line.len() {
        return false;
    }
    let ok = line[at..at + needle.len()]
        .iter()
        .zip(needle)
        .all(|(&a, &b)| fold(a, opts.match_case) == fold(b, opts.match_case));
    if !ok {
        return false;
    }
    if opts.whole_words {
        if at > 0 && is_word_char(line[at - 1]) {
            return false;
        }
        let end = at + needle.len();
        if end < line.len() && is_word_char(line[end]) {
            return false;
        }
    }
    true
}

/// Find `needle` in `lines`.
///
/// Forward search starts at `from` (inclusive). Backward search finds the last
/// hit that starts before `from`. `from = None` means: from the top (forward)
/// or from the bottom (backward). Matches do not span lines.
pub fn search(lines: &[Vec<char>], needle: &str, from: Option<Pos>, opts: &SearchOptions) -> Option<Hit> {
    let needle: Vec<char> = needle.chars().collect();
    if needle.is_empty() || lines.is_empty() {
        return None;
    }
    let n = needle.len();

    if !opts.backwards {
        let start = from.unwrap_or_default();
        for row in start.row..lines.len() {
            let line = &lines[row];
            let first_col = if row == start.row { start.col } else { 0 };
            if line.len() < n {
                continue;
            }
            for col in first_col..=(line.len() - n) {
                if matches_at(line, col, &needle, opts) {
                    return Some(Hit { start: Pos::new(row, col), len: n });
                }
            }
        }
        None
    } else {
        let start = from.unwrap_or(Pos::new(lines.len() - 1, usize::MAX));
        let last_row = start.row.min(lines.len() - 1);
        for row in (0..=last_row).rev() {
            let line = &lines[row];
            if line.len() < n {
                continue;
            }
            let mut max_col = line.len() - n;
            if row == start.row {
                if start.col == 0 {
                    continue;
                }
                max_col = max_col.min(start.col - 1);
            }
            for col in (0..=max_col).rev() {
                if matches_at(line, col, &needle, opts) {
                    return Some(Hit { start: Pos::new(row, col), len: n });
                }
            }
        }
        None
    }
}

/// Order two positions.
pub fn ordered(a: Pos, b: Pos) -> (Pos, Pos) {
    if a <= b { (a, b) } else { (b, a) }
}

/// Selected column range on `row` for the selection [a, b), or None.
/// The end of the range is clamped to `line_len` only by the caller when drawing.
pub fn row_range(a: Pos, b: Pos, row: usize) -> Option<(usize, usize)> {
    let (s, e) = ordered(a, b);
    if row < s.row || row > e.row || s == e {
        return None;
    }
    let c0 = if row == s.row { s.col } else { 0 };
    let c1 = if row == e.row { e.col } else { usize::MAX };
    if c1 <= c0 { None } else { Some((c0, c1)) }
}

/// Text of the selection [a, b). Lines are joined with CRLF, trailing spaces are kept
/// inside the selection but not beyond the end of a line.
pub fn selection_text(lines: &[Vec<char>], a: Pos, b: Pos) -> String {
    let (s, e) = ordered(a, b);
    let mut out = String::new();
    if s == e || lines.is_empty() {
        return out;
    }
    let last = e.row.min(lines.len() - 1);
    for row in s.row..=last {
        let line = &lines[row];
        let c0 = if row == s.row { s.col.min(line.len()) } else { 0 };
        let c1 = if row == e.row { e.col.min(line.len()) } else { line.len() };
        if c1 > c0 {
            out.extend(&line[c0..c1]);
        }
        if row != last {
            // Trim spaces at the end of full lines: NFO lines are often padded.
            let trimmed = out.trim_end_matches(' ').len();
            out.truncate(trimmed);
            out.push_str("\r\n");
        }
    }
    out
}

/// Position at the end of the content (after the last character).
pub fn end_pos(lines: &[Vec<char>]) -> Pos {
    match lines.last() {
        Some(line) => Pos::new(lines.len() - 1, line.len()),
        None => Pos::default(),
    }
}

/// Convert grid text to UTF-16 and build the per-code-unit advance array for
/// ExtTextOutW: every character advances by `cell_width`, a surrogate pair
/// counts as one character.
pub fn utf16_with_advances(chars: &[char], cell_width: i32) -> (Vec<u16>, Vec<i32>) {
    let mut text = Vec::with_capacity(chars.len());
    let mut dx = Vec::with_capacity(chars.len());
    let mut buf = [0u16; 2];
    for &c in chars {
        let units = c.encode_utf16(&mut buf);
        for (i, &u) in units.iter().enumerate() {
            text.push(u);
            dx.push(if i == 0 { cell_width } else { 0 });
        }
    }
    (text, dx)
}

/// Block graphics: Block Elements U+2580–U+259F and the squares ■ ▪ that the
/// engine draws as blocks (infekt-core nfo_renderer_grid.rs, get_block_shape).
/// Box drawing (─│┌…) counts as text, as in the engine.
pub fn is_block_char(c: char) -> bool {
    matches!(c as u32, 0x2580..=0x259F | 0x25A0 | 0x25AA)
}

/// Text parts of a line: runs between block characters, without spaces at
/// their ends. Returns [c0, c1) column ranges.
pub fn text_spans(line: &[char]) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut start = 0;
    for i in 0..=line.len() {
        if i == line.len() || is_block_char(line[i]) {
            let mut a = start;
            let mut b = i;
            while a < b && line[a].is_whitespace() {
                a += 1;
            }
            while b > a && line[b - 1].is_whitespace() {
                b -= 1;
            }
            if b > a {
                spans.push((a, b));
            }
            start = i + 1;
        }
    }
    spans
}

/// Is `col` inside a text part of the line (not a block, not blank)?
pub fn is_text_at(line: &[char], col: usize) -> bool {
    col < line.len() && text_spans(line).iter().any(|&(a, b)| col >= a && col < b)
}

/// The whole text without block graphics: blocks become spaces, trailing
/// spaces and empty lines at the start and end are removed. Lines are joined with CRLF.
pub fn text_only(lines: &[Vec<char>]) -> String {
    let out: Vec<String> = lines
        .iter()
        .map(|l| {
            let s: String = l.iter().map(|&c| if is_block_char(c) { ' ' } else { c }).collect();
            s.trim_end().to_string()
        })
        .collect();
    let first = out.iter().position(|l| !l.is_empty());
    let last = out.iter().rposition(|l| !l.is_empty());
    match (first, last) {
        (Some(a), Some(b)) => out[a..=b].join("\r\n"),
        _ => String::new(),
    }
}

#[derive(PartialEq, Eq, Clone, Copy)]
enum CharClass {
    Word,
    Space,
    Block,
    Other,
}

fn class_of(c: char) -> CharClass {
    if is_block_char(c) {
        CharClass::Block
    } else if c.is_whitespace() {
        CharClass::Space
    } else if is_word_char(c) {
        CharClass::Word
    } else {
        CharClass::Other
    }
}

/// Word under `col` for a double click: a run of letters/digits, or a run of
/// punctuation. None on blocks, spaces and after the end of the line.
pub fn word_at(line: &[char], col: usize) -> Option<(usize, usize)> {
    let c = *line.get(col)?;
    let cls = class_of(c);
    if cls == CharClass::Block || cls == CharClass::Space {
        return None;
    }
    let mut a = col;
    while a > 0 && class_of(line[a - 1]) == cls {
        a -= 1;
    }
    let mut b = col + 1;
    while b < line.len() && class_of(line[b]) == cls {
        b += 1;
    }
    Some((a, b))
}

/// Text of one line for a triple click: blocks become spaces, spaces at both ends removed.
pub fn row_text(line: &[char]) -> String {
    let s: String = line.iter().map(|&c| if is_block_char(c) { ' ' } else { c }).collect();
    s.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(s: &str) -> Vec<Vec<char>> {
        s.split('\n').map(|l| l.chars().collect()).collect()
    }

    #[test]
    fn search_forward_and_next() {
        let l = lines("Hello World\nworld of NFO\nWORLD");
        let o = SearchOptions::default();
        let h1 = search(&l, "world", None, &o).unwrap();
        assert_eq!(h1.start, Pos::new(0, 6));
        let h2 = search(&l, "world", Some(Pos::new(0, 7)), &o).unwrap();
        assert_eq!(h2.start, Pos::new(1, 0));
        let h3 = search(&l, "world", Some(Pos::new(1, 1)), &o).unwrap();
        assert_eq!(h3.start, Pos::new(2, 0));
        assert!(search(&l, "world", Some(Pos::new(2, 1)), &o).is_none());
    }

    #[test]
    fn search_match_case() {
        let l = lines("Hello World\nworld");
        let o = SearchOptions { match_case: true, ..Default::default() };
        assert_eq!(search(&l, "world", None, &o).unwrap().start, Pos::new(1, 0));
    }

    #[test]
    fn search_whole_words() {
        let l = lines("worldwide world");
        let o = SearchOptions { whole_words: true, ..Default::default() };
        assert_eq!(search(&l, "world", None, &o).unwrap().start, Pos::new(0, 10));
    }

    #[test]
    fn search_backwards() {
        let l = lines("ab ab\nab");
        let o = SearchOptions { backwards: true, ..Default::default() };
        let h1 = search(&l, "ab", None, &o).unwrap();
        assert_eq!(h1.start, Pos::new(1, 0));
        let h2 = search(&l, "ab", Some(h1.start), &o).unwrap();
        assert_eq!(h2.start, Pos::new(0, 3));
        let h3 = search(&l, "ab", Some(h2.start), &o).unwrap();
        assert_eq!(h3.start, Pos::new(0, 0));
        assert!(search(&l, "ab", Some(h3.start), &o).is_none());
    }

    #[test]
    fn search_cyrillic_case_insensitive() {
        let l = lines("Привет МИР");
        let o = SearchOptions::default();
        assert_eq!(search(&l, "мир", None, &o).unwrap().start, Pos::new(0, 7));
    }

    #[test]
    fn selection_multi_line() {
        let l = lines("abc   \ndef\nghi");
        let t = selection_text(&l, Pos::new(2, 2), Pos::new(0, 1));
        assert_eq!(t, "bc\r\ndef\r\ngh");
    }

    #[test]
    fn selection_all() {
        let l = lines("ab\ncd");
        assert_eq!(selection_text(&l, Pos::default(), end_pos(&l)), "ab\r\ncd");
    }

    #[test]
    fn row_ranges() {
        let a = Pos::new(1, 2);
        let b = Pos::new(3, 1);
        assert_eq!(row_range(a, b, 0), None);
        assert_eq!(row_range(a, b, 1), Some((2, usize::MAX)));
        assert_eq!(row_range(a, b, 2), Some((0, usize::MAX)));
        assert_eq!(row_range(b, a, 3), Some((0, 1)));
        assert_eq!(row_range(a, a, 1), None);
    }

    #[test]
    fn advances_for_surrogates() {
        let chars: Vec<char> = "a😀b".chars().collect();
        let (t, dx) = utf16_with_advances(&chars, 8);
        assert_eq!(t.len(), 4);
        assert_eq!(dx, vec![8, 8, 0, 8]);
    }

    #[test]
    fn spans_skip_blocks() {
        let l: Vec<char> = "██ Hello  World ▓▓ x ░".chars().collect();
        assert_eq!(text_spans(&l), vec![(3, 15), (19, 20)]);
        assert!(is_text_at(&l, 3));
        assert!(is_text_at(&l, 8)); // space between words
        assert!(!is_text_at(&l, 0));
        assert!(!is_text_at(&l, 16));
        let blank: Vec<char> = "   ".chars().collect();
        assert!(text_spans(&blank).is_empty());
    }

    #[test]
    fn text_only_removes_blocks() {
        let l = lines("████\n██ Group ██\n  ▀▀\n Release info  \n▄▄▄");
        assert_eq!(text_only(&l), "   Group\r\n\r\n Release info");
    }

    #[test]
    fn box_drawing_is_text() {
        assert!(!is_block_char('─'));
        assert!(is_block_char('█'));
        assert!(is_block_char('■'));
    }

    #[test]
    fn words() {
        let l: Vec<char> = "██ foo_bar, x.y ".chars().collect();
        assert_eq!(word_at(&l, 4), Some((3, 10)));
        assert_eq!(word_at(&l, 10), Some((10, 11)));
        assert_eq!(word_at(&l, 0), None);
        assert_eq!(word_at(&l, 11), None);
        assert_eq!(word_at(&l, 99), None);
    }

    #[test]
    fn row_text_trims_and_drops_blocks() {
        let l: Vec<char> = "  ██ Group ▓▓ 2026  ".chars().collect();
        assert_eq!(row_text(&l), "Group    2026");
        let b: Vec<char> = "███".chars().collect();
        assert_eq!(row_text(&b), "");
    }
}
