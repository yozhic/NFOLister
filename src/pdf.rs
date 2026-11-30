//! Minimal PDF writer for the NFO export: one page, filled rectangles, images
//! with an alpha mask, and text in one embedded TrueType font (Identity-H,
//! with a ToUnicode map, so the text can be selected and searched).
//! Platform independent. Coordinates in the structs: points, origin at the
//! top left, y down (as on screen); the writer flips them for PDF.

use crate::config::Color;

/// Page sizes of "PDF (DIN size)": A5 … A0 and 2A0, portrait, in millimetres.
/// The smallest one that holds the picture is used (as in iNFekt 1.x,
/// legacy/cpp/src/lib/nfo_to_pdf.cpp, CalcPageDimensions).
const DIN_MM: [(f32, f32); 8] = [
    (148.0, 210.0),
    (210.0, 297.0),
    (297.0, 420.0),
    (420.0, 594.0),
    (594.0, 841.0),
    (841.0, 1189.0),
    (1189.0, 1682.0),
    (1682.0, 2378.0),
];

/// Extra space around the picture on a non-DIN page, as in iNFekt 1.x.
pub const PAGE_PADDING: f32 = 50.0;

/// Largest page side most PDF readers accept (200 inches).
pub const MAX_PAGE_SIDE: f32 = 14_400.0;

pub fn din_page(width: f32, height: f32) -> Option<(f32, f32)> {
    DIN_MM
        .iter()
        .map(|&(w, h)| (w * 72.0 / 25.4, h * 72.0 / 25.4))
        .find(|&(w, h)| w >= width && h >= height)
}

pub struct Image {
    pub width: u32,
    pub height: u32,
    /// RGB bytes (width × height × 3), or None for one colour everywhere.
    pub rgb: Option<Vec<u8>>,
    pub color: Color,
    /// Alpha mask (width × height), or None for opaque.
    pub alpha: Option<Vec<u8>>,
}

pub struct Glyph {
    pub x: f32,
    pub gid: u16,
}

pub struct TextRun {
    /// Baseline, from the top of the page.
    pub baseline: f32,
    pub size: f32,
    pub color: Color,
    pub glyphs: Vec<Glyph>,
}

pub enum Layer {
    Rect { x: f32, y: f32, w: f32, h: f32, color: Color },
    /// Index in `Page::images`, placed at (x, y) with size (w, h).
    Image { index: usize, x: f32, y: f32, w: f32, h: f32 },
    Text(TextRun),
}

/// An embedded TrueType font. Metrics in 1/1000 em.
pub struct Font {
    pub name: String,
    pub data: Vec<u8>,
    pub fixed_pitch: bool,
    pub ascent: i32,
    pub descent: i32,
    pub cap_height: i32,
    pub bbox: [i32; 4],
    /// Default glyph width.
    pub width: i32,
    /// Glyph id → text, for copy and search.
    pub to_unicode: Vec<(u16, char)>,
}

pub struct Page {
    pub width: f32,
    pub height: f32,
    pub images: Vec<Image>,
    pub layers: Vec<Layer>,
    pub font: Option<Font>,
}

fn num(v: f32) -> String {
    let s = format!("{:.3}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() || s == "-" { "0".into() } else { s.to_string() }
}

fn rgb_op(c: Color, op: &str) -> String {
    let ch = |shift: u32| num(((c >> shift) & 0xFF) as f32 / 255.0);
    format!("{} {} {} {op}", ch(0), ch(8), ch(16))
}

fn pdf_name(s: &str) -> String {
    let n: String = s.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
    if n.is_empty() { "Font".into() } else { n }
}

fn deflate(data: &[u8]) -> Vec<u8> {
    miniz_oxide::deflate::compress_to_vec_zlib(data, 6)
}

struct Writer {
    objects: Vec<Vec<u8>>,
}

impl Writer {
    /// Reserve an object number (1-based).
    fn reserve(&mut self) -> usize {
        self.objects.push(Vec::new());
        self.objects.len()
    }

    fn set(&mut self, id: usize, body: Vec<u8>) {
        self.objects[id - 1] = body;
    }

    fn add(&mut self, body: Vec<u8>) -> usize {
        let id = self.reserve();
        self.set(id, body);
        id
    }

    fn stream(dict: &str, data: &[u8]) -> Vec<u8> {
        let z = deflate(data);
        let mut out = format!("<< {dict} /Filter /FlateDecode /Length {} >>\nstream\n", z.len()).into_bytes();
        out.extend_from_slice(&z);
        out.extend_from_slice(b"\nendstream");
        out
    }

    fn finish(self, root: usize) -> Vec<u8> {
        let mut out = b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n".to_vec();
        let mut offsets = Vec::with_capacity(self.objects.len());
        for (i, body) in self.objects.iter().enumerate() {
            offsets.push(out.len());
            out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
            out.extend_from_slice(body);
            out.extend_from_slice(b"\nendobj\n");
        }
        let xref = out.len();
        out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", self.objects.len() + 1).as_bytes());
        for off in offsets {
            out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
        }
        out.extend_from_slice(
            format!("trailer\n<< /Size {} /Root {root} 0 R >>\nstartxref\n{xref}\n%%EOF\n", self.objects.len() + 1)
                .as_bytes(),
        );
        out
    }
}

fn to_unicode_cmap(map: &[(u16, char)]) -> String {
    let mut s = String::from(
        "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n\
         /CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n\
         /CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n\
         1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n",
    );
    for chunk in map.chunks(100) {
        s.push_str(&format!("{} beginbfchar\n", chunk.len()));
        for (gid, ch) in chunk {
            let mut buf = [0u16; 2];
            let units: String = ch.encode_utf16(&mut buf).iter().map(|u| format!("{u:04X}")).collect();
            s.push_str(&format!("<{gid:04X}> <{units}>\n"));
        }
        s.push_str("endbfchar\n");
    }
    s.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
    s
}

/// Build the PDF file.
pub fn write(page: &Page) -> Vec<u8> {
    let mut w = Writer { objects: Vec::new() };
    let catalog = w.reserve();
    let pages = w.reserve();
    let page_id = w.reserve();
    let h = page.height;

    // Images.
    let mut image_ids = Vec::new();
    for img in &page.images {
        let n = img.width as usize * img.height as usize;
        let smask = img.alpha.as_ref().map(|a| {
            w.add(Writer::stream(
                &format!(
                    "/Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceGray /BitsPerComponent 8",
                    img.width, img.height
                ),
                a,
            ))
        });
        let rgb = img.rgb.clone().unwrap_or_else(|| {
            let (r, g, b) = (img.color as u8, (img.color >> 8) as u8, (img.color >> 16) as u8);
            [r, g, b].repeat(n)
        });
        let dict = format!(
            "/Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceRGB /BitsPerComponent 8{}",
            img.width,
            img.height,
            smask.map(|id| format!(" /SMask {id} 0 R")).unwrap_or_default()
        );
        image_ids.push(w.add(Writer::stream(&dict, &rgb)));
    }

    // Font.
    let font_id = page.font.as_ref().map(|f| {
        let name = pdf_name(&f.name);
        let file = {
            let z = deflate(&f.data);
            let mut body = format!("<< /Length1 {} /Filter /FlateDecode /Length {} >>\nstream\n", f.data.len(), z.len())
                .into_bytes();
            body.extend_from_slice(&z);
            body.extend_from_slice(b"\nendstream");
            w.add(body)
        };
        let flags = 32 | if f.fixed_pitch { 1 } else { 0 };
        let desc = w.add(
            format!(
                "<< /Type /FontDescriptor /FontName /{name} /Flags {flags} /FontBBox [{} {} {} {}] /ItalicAngle 0 \
                 /Ascent {} /Descent {} /CapHeight {} /StemV 80 /FontFile2 {file} 0 R >>",
                f.bbox[0], f.bbox[1], f.bbox[2], f.bbox[3], f.ascent, f.descent, f.cap_height
            )
            .into_bytes(),
        );
        let cid = w.add(
            format!(
                "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /{name} \
                 /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> \
                 /FontDescriptor {desc} 0 R /DW {} /CIDToGIDMap /Identity >>",
                f.width
            )
            .into_bytes(),
        );
        let tu = w.add(Writer::stream("", to_unicode_cmap(&f.to_unicode).as_bytes()));
        w.add(
            format!(
                "<< /Type /Font /Subtype /Type0 /BaseFont /{name} /Encoding /Identity-H \
                 /DescendantFonts [{cid} 0 R] /ToUnicode {tu} 0 R >>"
            )
            .into_bytes(),
        )
    });

    // Content.
    let mut c = String::new();
    for layer in &page.layers {
        match layer {
            Layer::Rect { x, y, w: rw, h: rh, color } => {
                c.push_str(&format!(
                    "{}\n{} {} {} {} re f\n",
                    rgb_op(*color, "rg"),
                    num(*x),
                    num(h - y - rh),
                    num(*rw),
                    num(*rh)
                ));
            }
            Layer::Image { index, x, y, w: iw, h: ih } => {
                c.push_str(&format!(
                    "q {} 0 0 {} {} {} cm /Im{} Do Q\n",
                    num(*iw),
                    num(*ih),
                    num(*x),
                    num(h - y - ih),
                    index
                ));
            }
            Layer::Text(run) if font_id.is_some() => {
                c.push_str(&format!("BT /F1 {} Tf {}\n", num(run.size), rgb_op(run.color, "rg")));
                let y = num(h - run.baseline);
                for g in &run.glyphs {
                    c.push_str(&format!("1 0 0 1 {} {y} Tm <{:04X}> Tj\n", num(g.x), g.gid));
                }
                c.push_str("ET\n");
            }
            Layer::Text(_) => {}
        }
    }
    let content = w.add(Writer::stream("", c.as_bytes()));

    let mut res = String::from("<< ");
    if let Some(id) = font_id {
        res.push_str(&format!("/Font << /F1 {id} 0 R >> "));
    }
    if !image_ids.is_empty() {
        res.push_str("/XObject << ");
        for (i, id) in image_ids.iter().enumerate() {
            res.push_str(&format!("/Im{i} {id} 0 R "));
        }
        res.push_str(">> ");
    }
    res.push_str(">>");
    w.set(
        page_id,
        format!(
            "<< /Type /Page /Parent {pages} 0 R /MediaBox [0 0 {} {}] /Resources {res} /Contents {content} 0 R >>",
            num(page.width),
            num(page.height)
        )
        .into_bytes(),
    );
    w.set(pages, format!("<< /Type /Pages /Kids [{page_id} 0 R] /Count 1 >>").into_bytes());
    w.set(catalog, format!("<< /Type /Catalog /Pages {pages} 0 R >>").into_bytes());
    w.finish(catalog)
}

/// Can a font with this OS/2 fsType be embedded in a document?
/// Restricted license (bit 1) without Preview & Print / Editable rights, or
/// bitmap-only embedding (bit 9): no.
pub fn embedding_allowed(fs_type: u16) -> bool {
    let restricted = fs_type & 0x000E == 0x0002;
    let bitmap_only = fs_type & 0x0200 != 0;
    !restricted && !bitmap_only
}

#[cfg(test)]
mod tests {
    use super::*;

    fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
        hay.windows(needle.len()).position(|w| w == needle)
    }

    fn sample() -> Page {
        Page {
            width: 200.0,
            height: 100.0,
            images: vec![Image { width: 2, height: 2, rgb: None, color: 0x0000FF, alpha: Some(vec![0, 64, 128, 255]) }],
            layers: vec![
                Layer::Rect { x: 0.0, y: 0.0, w: 200.0, h: 100.0, color: 0xFFFFFF },
                Layer::Image { index: 0, x: 10.0, y: 10.0, w: 20.0, h: 20.0 },
                Layer::Rect { x: 5.0, y: 10.0, w: 7.0, h: 12.0, color: 0x202020 },
                Layer::Text(TextRun {
                    baseline: 30.0,
                    size: 9.0,
                    color: 0,
                    glyphs: vec![Glyph { x: 12.0, gid: 0x24 }, Glyph { x: 19.0, gid: 0x25 }],
                }),
            ],
            font: Some(Font {
                name: "Consolas Regular".into(),
                data: b"\x00\x01\x00\x00fake-font".to_vec(),
                fixed_pitch: true,
                ascent: 743,
                descent: -257,
                cap_height: 638,
                bbox: [-100, -300, 600, 900],
                width: 550,
                to_unicode: vec![(0x24, 'A'), (0x25, '█')],
            }),
        }
    }

    #[test]
    fn structure_and_xref() {
        let pdf = write(&sample());
        assert!(pdf.starts_with(b"%PDF-1.4"));
        assert!(pdf.ends_with(b"%%EOF\n"));
        // Every xref offset points at "N 0 obj".
        let xref = find(&pdf, b"\nxref\n").unwrap() + 1;
        let table = std::str::from_utf8(&pdf[xref..]).unwrap();
        let lines: Vec<&str> = table.lines().collect();
        let count: usize = lines[1].split(' ').nth(1).unwrap().parse().unwrap();
        for (i, line) in lines[3..3 + count - 1].iter().enumerate() {
            let off: usize = line[..10].parse().unwrap();
            let head = format!("{} 0 obj", i + 1);
            assert!(pdf[off..].starts_with(head.as_bytes()), "object {}", i + 1);
        }
        let startxref = find(&pdf, b"startxref\n").unwrap() + 10;
        let v: usize = std::str::from_utf8(&pdf[startxref..]).unwrap().lines().next().unwrap().parse().unwrap();
        assert_eq!(v, xref);
        assert!(find(&pdf, b"/BaseFont /ConsolasRegular").is_some());
        assert!(find(&pdf, b"/SMask").is_some());
        assert!(find(&pdf, b"/MediaBox [0 0 200 100]").is_some());
    }

    #[test]
    fn content_is_flipped_and_has_text() {
        let pdf = write(&sample());
        // Find the content stream: the one with "re f".
        let mut pos = 0;
        let mut found = false;
        while let Some(s) = find(&pdf[pos..], b">>\nstream\n") {
            let start = pos + s + 10;
            let end = start + find(&pdf[start..], b"\nendstream").unwrap();
            if let Ok(data) = miniz_oxide::inflate::decompress_to_vec_zlib(&pdf[start..end]) {
                let text = String::from_utf8_lossy(&data);
                if text.contains("re f") {
                    // Rect at y=10, h=12 on a 100 pt page: bottom at 78.
                    assert!(text.contains("5 78 7 12 re f"), "{text}");
                    assert!(text.contains("1 0 0 1 12 70 Tm <0024> Tj"), "{text}");
                    assert!(text.contains("/Im0 Do"));
                    found = true;
                }
                if text.contains("beginbfchar") {
                    assert!(text.contains("<0025> <2588>"));
                }
            }
            pos = end;
        }
        assert!(found);
    }

    #[test]
    fn din_sizes() {
        let (w, h) = din_page(560.0, 700.0).unwrap();
        // A4: 595 × 842 pt.
        assert_eq!((w.round(), h.round()), (595.0, 842.0));
        let (w, _) = din_page(600.0, 100.0).unwrap();
        assert_eq!(w.round(), 842.0); // A3
        assert!(din_page(5000.0, 100.0).is_none());
    }

    #[test]
    fn font_embedding_rights() {
        assert!(embedding_allowed(0)); // installable
        assert!(!embedding_allowed(0x0002)); // restricted
        assert!(embedding_allowed(0x0004)); // preview & print
        assert!(embedding_allowed(0x0008)); // editable
        assert!(!embedding_allowed(0x0208)); // bitmap only
    }

    /// Glyph id of `c` from a TrueType cmap (format 4), for the real-font test.
    fn gid_of(font: &[u8], c: char) -> u16 {
        let u16_at = |o: usize| u16::from_be_bytes([font[o], font[o + 1]]);
        let u32_at = |o: usize| u32::from_be_bytes([font[o], font[o + 1], font[o + 2], font[o + 3]]);
        let tables = u16_at(4) as usize;
        let cmap = (0..tables)
            .map(|i| 12 + i * 16)
            .find(|&o| &font[o..o + 4] == b"cmap")
            .map(|o| u32_at(o + 8) as usize)
            .unwrap();
        let n = u16_at(cmap + 2) as usize;
        let sub = (0..n)
            .map(|i| cmap + 4 + i * 8)
            .find(|&o| u16_at(o) == 3 && u16_at(o + 2) == 1)
            .map(|o| cmap + u32_at(o + 4) as usize)
            .unwrap();
        assert_eq!(u16_at(sub), 4);
        let seg2 = u16_at(sub + 6) as usize;
        let ends = sub + 14;
        let starts = ends + seg2 + 2;
        let deltas = starts + seg2;
        let ranges = deltas + seg2;
        let code = c as u32 as u16;
        for i in 0..seg2 / 2 {
            if code <= u16_at(ends + i * 2) && code >= u16_at(starts + i * 2) {
                let ro = u16_at(ranges + i * 2) as usize;
                if ro == 0 {
                    return code.wrapping_add(u16_at(deltas + i * 2));
                }
                let addr = ranges + i * 2 + ro + 2 * (code - u16_at(starts + i * 2)) as usize;
                return u16_at(addr).wrapping_add(u16_at(deltas + i * 2));
            }
        }
        0
    }

    /// Writes a PDF with a real embedded font to $NFOLISTER_PDF_OUT, for checks
    /// with pdftotext / Ghostscript. Run: cargo test real_font_pdf -- --ignored
    #[test]
    #[ignore]
    fn real_font_pdf() {
        let font = std::fs::read("/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf").unwrap();
        let text = "Hello NFO \u{2554}\u{2550}";
        let glyphs: Vec<Glyph> =
            text.chars().enumerate().map(|(i, c)| Glyph { x: 20.0 + i as f32 * 7.0, gid: gid_of(&font, c) }).collect();
        let to_unicode = text.chars().map(|c| (gid_of(&font, c), c)).collect();
        let mut page = sample();
        page.layers.push(Layer::Text(TextRun { baseline: 60.0, size: 11.0, color: 0x0000C0, glyphs }));
        page.font = Some(Font {
            name: "DejaVu Sans Mono".into(),
            data: font,
            fixed_pitch: true,
            ascent: 760,
            descent: -240,
            cap_height: 729,
            bbox: [-558, -375, 718, 1042],
            width: 602,
            to_unicode,
        });
        // The sample text run uses glyph ids of another font: drop it.
        page.layers.retain(|l| !matches!(l, Layer::Text(r) if r.baseline == 30.0));
        let out = std::env::var("NFOLISTER_PDF_OUT").unwrap_or_else(|_| "/tmp/nfolister-test.pdf".into());
        std::fs::write(out, write(&page)).unwrap();
    }
}
