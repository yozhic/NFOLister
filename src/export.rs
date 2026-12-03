//! PNG and PDF export (child module of viewer.rs).
//!
//! iNFekt 2.x (Rust) has no PNG / PDF export yet (crates/infekt-cli/src/main.rs,
//! first_unimplemented_output_option); iNFekt 1.x drew them with Cairo. Here:
//! - PNG: the whole file drawn by the same code as the window (theme, mode,
//!   glow, links), at 100 % zoom and 96 DPI, with greyscale text smoothing.
//!   Transparent PNG: drawn twice, on black and on white; alpha and colour
//!   come from the difference.
//! - PDF: vector page. Blocks = rectangles, text = text in the embedded
//!   TrueType font, glow = image with an alpha mask under them. "DIN size":
//!   the smallest of A5…2A0 that holds the picture. If the font cannot be
//!   embedded (license, not TrueType), the page is one image instead.

use super::*;
use crate::pdf;

/// Largest picture side and size for PNG / raster export.
const MAX_SIDE: i32 = 32_767;
const MAX_PIXELS: i64 = 64 * 1024 * 1024;

/// View state changed for an export and restored afterwards.
struct Saved {
    dpi: i32,
    zoom: i32,
    font_quality: u8,
    top: i32,
    left: i32,
    view: RECT,
    sel: (SelMode, Pos, Pos),
}

impl Viewer {
    /// Switch to export geometry: 96 DPI, 100 %, greyscale smoothing, the
    /// whole content as the "view", no selection.
    fn begin_export(&mut self) -> Saved {
        let saved = Saved {
            dpi: self.dpi,
            zoom: self.zoom,
            font_quality: self.font_quality,
            top: self.top,
            left: self.left,
            view: self.view,
            sel: (self.sel_mode, self.sel_a, self.sel_b),
        };
        self.dpi = 96;
        self.zoom = 100;
        self.font_quality = ANTIALIASED_QUALITY as u8;
        self.make_fonts();
        let (w, h) = self.content_size();
        self.view = rect(0, 0, w, h);
        self.top = 0;
        self.left = 0;
        self.sel_mode = SelMode::Stream;
        self.sel_a = Pos::default();
        self.sel_b = Pos::default();
        saved
    }

    fn end_export(&mut self, s: Saved) {
        self.dpi = s.dpi;
        self.zoom = s.zoom;
        self.font_quality = s.font_quality;
        self.make_fonts();
        self.top = s.top;
        self.left = s.left;
        self.view = s.view;
        (self.sel_mode, self.sel_a, self.sel_b) = s.sel;
        self.invalidate();
    }

    /// Draw the whole content (export geometry) on `back`; returns BGRA rows.
    fn render_bgra(&mut self, back: Color) -> Option<Vec<u8>> {
        let (w, h) = (self.view_w(), self.view_h());
        let old_back = self.pal.back;
        self.pal.back = back;
        let mut out = None;
        unsafe {
            let screen = GetDC(std::ptr::null_mut());
            let mut bmi: BITMAPINFO = std::mem::zeroed();
            bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            bmi.bmiHeader.biWidth = w;
            bmi.bmiHeader.biHeight = -h;
            bmi.bmiHeader.biPlanes = 1;
            bmi.bmiHeader.biBitCount = 32;
            bmi.bmiHeader.biCompression = BI_RGB as u32;
            let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
            let bmp = CreateDIBSection(screen, &bmi, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
            if !bmp.is_null() && !bits.is_null() {
                let dc = CreateCompatibleDC(screen);
                let old = SelectObject(dc, bmp);
                SetBkMode(dc, TRANSPARENT as _);
                fill(dc, &rect(0, 0, w, h), back);
                self.paint_document(dc);
                GdiFlush();
                out = Some(std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize).to_vec());
                SelectObject(dc, old);
                DeleteDC(dc);
                DeleteObject(bmp);
            }
            ReleaseDC(std::ptr::null_mut(), screen);
        }
        self.pal.back = old_back;
        out
    }

    /// RGBA of the whole content. `transparent`: background alpha 0.
    fn render_rgba(&mut self, transparent: bool) -> Result<(u32, u32, Vec<u8>), String> {
        let (w, h) = (self.view_w(), self.view_h());
        if w <= 0 || h <= 0 {
            return Err(tr("ErrNothingToExport"));
        }
        if w > MAX_SIDE || h > MAX_SIDE || w as i64 * h as i64 > MAX_PIXELS {
            return Err(trf("ErrTooLargePng", &[&w.to_string(), &h.to_string()]));
        }
        let fail = || tr("ErrNoMemory");
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        if !transparent {
            let bgra = self.render_bgra(self.pal.back).ok_or_else(fail)?;
            for p in bgra.chunks_exact(4) {
                rgba.extend_from_slice(&[p[2], p[1], p[0], 255]);
            }
        } else {
            let black = self.render_bgra(0x000000).ok_or_else(fail)?;
            let white = self.render_bgra(0xFFFFFF).ok_or_else(fail)?;
            for (b, wh) in black.chunks_exact(4).zip(white.chunks_exact(4)) {
                // On black a pixel is c·a, on white c·a + (1 − a): a = 1 − (white − black).
                let diff: i32 = (0..3).map(|i| wh[i] as i32 - b[i] as i32).sum::<i32>() / 3;
                let a = (255 - diff).clamp(0, 255) as u32;
                let un = |v: u8| if a == 0 { 0 } else { ((v as u32 * 255 + a / 2) / a).min(255) as u8 };
                rgba.extend_from_slice(&[un(b[2]), un(b[1]), un(b[0]), a as u8]);
            }
        }
        Ok((w as u32, h as u32, rgba))
    }
}

fn file_stem(v: &Viewer) -> String {
    v.file.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "nfo".into())
}

fn wait_cursor() {
    unsafe { SetCursor(LoadCursorW(std::ptr::null_mut(), IDC_WAIT)) };
}

/// Ask for a file name: (stem.ext in the folder of the NFO). No viewer borrow
/// while the dialog is open.
fn ask_path(hwnd: HWND, filter: &str, ext: &str) -> Option<PathBuf> {
    let (name, dir) = match viewer_of(hwnd) {
        Some(v) if v.error.is_none() => (format!("{}.{ext}", file_stem(v)), v.file.parent().map(Path::to_path_buf)),
        _ => return None,
    };
    save_file_dialog(hwnd, filter, ext, &name, dir.as_deref())
}

fn write_or_report(hwnd: HWND, path: &Path, data: Result<Vec<u8>, String>) {
    let result = data.and_then(|bytes| {
        std::fs::write(path, bytes).map_err(|e| format!("{}\n{}\n\n{e}", tr("ErrWriteFile"), path.display()))
    });
    if let Err(e) = result {
        message_box(hwnd, &e);
    }
}

pub fn export_png(hwnd: HWND, transparent: bool) {
    let Some(path) = ask_path(hwnd, &format!("{}|*.png|", tr("FilePng")), "png") else { return };
    let data = {
        let Some(v) = viewer_of(hwnd) else { return };
        wait_cursor();
        let saved = v.begin_export();
        let r = v.render_rgba(transparent);
        v.end_export(saved);
        r.map(|(w, h, px)| crate::png::encode_rgba(w, h, &px))
    };
    write_or_report(hwnd, &path, data);
}

pub fn export_pdf(hwnd: HWND, din: bool) {
    let Some(path) = ask_path(hwnd, &format!("{}|*.pdf|", tr("FilePdf")), "pdf") else { return };
    let data = {
        let Some(v) = viewer_of(hwnd) else { return };
        wait_cursor();
        let saved = v.begin_export();
        let r = build_pdf(v, din);
        v.end_export(saved);
        r
    };
    write_or_report(hwnd, &path, data);
}

// ---------------------------------------------------------------------------
// PDF

/// Font data and metrics of an HFONT, if it can be embedded as TrueType.
struct FontInfo {
    font: pdf::Font,
    /// Em size in pixels (= points at 96 DPI export) and ascent in pixels.
    em: f32,
    ascent: f32,
}

const fn table_tag(t: &[u8; 4]) -> u32 {
    // GetFontData wants the tag as a little-endian DWORD of the four letters.
    (t[0] as u32) | ((t[1] as u32) << 8) | ((t[2] as u32) << 16) | ((t[3] as u32) << 24)
}

fn font_info(face: &str, font: HFONT) -> Option<FontInfo> {
    unsafe {
        let dc = CreateCompatibleDC(std::ptr::null_mut());
        let old = SelectObject(dc, font);
        let result = (|| {
            // The font file.
            let size = GetFontData(dc, 0, 0, std::ptr::null_mut(), 0);
            if size == GDI_ERROR as u32 || size < 12 {
                return None;
            }
            let mut data = vec![0u8; size as usize];
            if GetFontData(dc, 0, 0, data.as_mut_ptr() as *mut _, size) != size {
                return None;
            }
            // TrueType outlines only (not CFF "OTTO", not a collection).
            if data[..4] != [0, 1, 0, 0] && &data[..4] != b"true" {
                return None;
            }
            // Embedding rights: OS/2 fsType at offset 8.
            let mut fs = [0u8; 2];
            if GetFontData(dc, table_tag(b"OS/2"), 8, fs.as_mut_ptr() as *mut _, 2) == 2
                && !pdf::embedding_allowed(u16::from_be_bytes(fs))
            {
                return None;
            }
            let mut tm: TEXTMETRICW = std::mem::zeroed();
            GetTextMetricsW(dc, &mut tm);
            Some((data, tm))
        })();
        SelectObject(dc, old);

        let (data, tm) = match result {
            Some(r) => r,
            None => {
                DeleteDC(dc);
                return None;
            }
        };
        // Metrics in 1/1000 em: the same face at 1000 px.
        let big = make_font(face, -1000, false, ANTIALIASED_QUALITY as u8);
        let old = SelectObject(dc, big);
        let mut otm: OUTLINETEXTMETRICW = std::mem::zeroed();
        let ok = GetOutlineTextMetricsW(dc, std::mem::size_of::<OUTLINETEXTMETRICW>() as u32, &mut otm) != 0;
        let mut abc_w = [0i32; 1];
        GetCharWidth32W(dc, '0' as u32, '0' as u32, abc_w.as_mut_ptr());
        SelectObject(dc, old);
        DeleteObject(big);
        DeleteDC(dc);
        if !ok {
            return None;
        }
        let r = otm.otmrcFontBox;
        Some(FontInfo {
            font: pdf::Font {
                name: face.to_string(),
                data,
                // TMPF_FIXED_PITCH set means *variable* pitch.
                fixed_pitch: otm.otmTextMetrics.tmPitchAndFamily & 1 == 0,
                ascent: otm.otmAscent,
                descent: otm.otmDescent,
                cap_height: otm.otmsCapEmHeight as i32,
                bbox: [r.left, r.bottom, r.right, r.top],
                width: abc_w[0],
                to_unicode: Vec::new(),
            },
            em: (tm.tmHeight - tm.tmInternalLeading) as f32,
            ascent: tm.tmAscent as f32,
        })
    }
}

/// Glyph ids for `chars` in `font`; 0xFFFF = no glyph.
fn glyph_ids(font: HFONT, chars: &[char]) -> Vec<u16> {
    let text: Vec<u16> = chars.iter().map(|&c| if (c as u32) < 0x10000 { c as u32 as u16 } else { 0xFFFF }).collect();
    let mut out = vec![0xFFFFu16; text.len()];
    if text.is_empty() {
        return out;
    }
    unsafe {
        let dc = CreateCompatibleDC(std::ptr::null_mut());
        let old = SelectObject(dc, font);
        GetGlyphIndicesW(dc, text.as_ptr(), text.len() as i32, out.as_mut_ptr(), GGI_MARK_NONEXISTING_GLYPHS);
        SelectObject(dc, old);
        DeleteDC(dc);
    }
    for (g, &c) in out.iter_mut().zip(chars) {
        if c as u32 >= 0x10000 {
            *g = 0xFFFF;
        }
    }
    out
}

struct TextCollector<'a> {
    info: &'a FontInfo,
    font: HFONT,
    layers: Vec<pdf::Layer>,
    seen: std::collections::BTreeMap<u16, char>,
}

impl TextCollector<'_> {
    /// One run of characters starting at cell `col` of `row`.
    fn run(&mut self, v: &Viewer, ox: f32, oy: f32, row: usize, col: usize, chars: &[char], color: Color, underline: bool) {
        let gids = glyph_ids(self.font, chars);
        let mut glyphs = Vec::new();
        for (i, (&gid, &c)) in gids.iter().zip(chars).enumerate() {
            if gid == 0xFFFF || c == ' ' {
                continue;
            }
            glyphs.push(pdf::Glyph { x: ox + v.cell_x(col + i) as f32, gid });
            self.seen.entry(gid).or_insert(c);
        }
        let baseline = oy + v.cell_y(row) as f32 + self.info.ascent;
        if !glyphs.is_empty() {
            self.layers.push(pdf::Layer::Text(pdf::TextRun { baseline, size: self.info.em, color, glyphs }));
        }
        if underline {
            let first = chars.iter().position(|&c| c != ' ').unwrap_or(0);
            let last = chars.iter().rposition(|&c| c != ' ').map(|i| i + 1).unwrap_or(0);
            if last > first {
                let x0 = ox + v.cell_x(col + first) as f32;
                let x1 = ox + v.cell_x(col + last) as f32;
                let t = (self.info.em / 14.0).max(0.6);
                self.layers.push(pdf::Layer::Rect { x: x0, y: baseline + t * 1.5, w: x1 - x0, h: t, color });
            }
        }
    }
}

fn build_pdf(v: &mut Viewer, din: bool) -> Result<Vec<u8>, String> {
    let (w, h) = (v.view_w() as f32, v.view_h() as f32);
    if w <= 0.0 || h <= 0.0 {
        return Err(tr("ErrNothingToExport"));
    }
    let (pw, ph) = if din {
        pdf::din_page(w, h).ok_or_else(|| tr("ErrLargerThanDin"))?
    } else {
        (w + pdf::PAGE_PADDING, h + pdf::PAGE_PADDING)
    };
    if pw > pdf::MAX_PAGE_SIDE || ph > pdf::MAX_PAGE_SIDE {
        return Err(trf("ErrTooLargePdf", &[&(w as i32).to_string(), &(h as i32).to_string()]));
    }
    let (ox, oy) = ((pw - w) / 2.0, (ph - h) / 2.0);
    let p = v.pal;
    let mut page = pdf::Page { width: pw, height: ph, images: Vec::new(), layers: Vec::new(), font: None };
    // Background: the whole page on a normal page (margins in the theme colour),
    // only the picture on a DIN page.
    if din {
        page.layers.push(pdf::Layer::Rect { x: ox, y: oy, w, h, color: p.back });
    } else {
        page.layers.push(pdf::Layer::Rect { x: 0.0, y: 0.0, w: pw, h: ph, color: p.back });
    }

    let (face, font) = match v.mode {
        ViewMode::Rendered => (v.settings.rendered_font.face.clone(), v.fonts.rendered),
        ViewMode::Classic => (v.settings.classic_font.face.clone(), v.fonts.classic),
    };
    let Some(mut info) = font_info(&face, font) else {
        // The font cannot be embedded: the page is one picture.
        let (iw, ih, rgba) = v.render_rgba(false)?;
        let rgb: Vec<u8> = rgba.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
        page.images.push(pdf::Image { width: iw, height: ih, rgb: Some(rgb), color: 0, alpha: None });
        page.layers.push(pdf::Layer::Image { index: 0, x: ox, y: oy, w, h });
        return Ok(pdf::write(&page));
    };
    // Default glyph width: one cell.
    info.font.width = (v.cell().0 as f32 * 1000.0 / info.em.max(1.0)).round() as i32;

    // Glow: alpha-masked image under the blocks.
    if v.mode == ViewMode::Rendered && v.settings.glow && p.glow_alpha > 0 {
        if let Some((mask, pad)) = v.glow_mask() {
            let (iw, ih) = (w as usize, h as usize);
            let mut alpha = Vec::with_capacity(iw * ih);
            for y in 0..ih {
                let row = &mask.data[(y + pad) * mask.width + pad..];
                alpha.extend(row[..iw].iter().map(|&a| (a as u32 * p.glow_alpha as u32 / 255) as u8));
            }
            page.images.push(pdf::Image { width: iw as u32, height: ih as u32, rgb: None, color: p.glow, alpha: Some(alpha) });
            page.layers.push(pdf::Layer::Image { index: 0, x: ox, y: oy, w, h });
        }
    }

    let underline = v.settings.link_underline;
    let mut tc = TextCollector { info: &info, font, layers: Vec::new(), seen: Default::default() };
    match v.mode {
        ViewMode::Rendered => {
            let (cw, ch) = v.cell();
            let grid = v.nfo.get_renderer_grid().ok_or_else(|| tr("ErrNothingToExport"))?;
            // Blocks, with runs of equal rectangles merged.
            let mut last: Option<(f32, f32, f32, f32, Color)> = None;
            let flush = |r: Option<(f32, f32, f32, f32, Color)>, layers: &mut Vec<pdf::Layer>| {
                if let Some((x, y, rw, rh, color)) = r {
                    layers.push(pdf::Layer::Rect { x, y, w: rw, h: rh, color });
                }
            };
            for line in &grid.lines {
                let y = v.cell_y(line.row);
                for group in &line.block_groups {
                    for (i, shape) in group.blocks.iter().enumerate() {
                        let x = v.cell_x(group.col + i);
                        let Some((r, density)) = block_rect(shape, x, y, cw, ch) else { continue };
                        let color = mix(p.back, p.block, DENSITY[density]);
                        let cur = (ox + r.left as f32, oy + r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32, color);
                        match last {
                            Some(l) if l.1 == cur.1 && l.3 == cur.3 && l.4 == cur.4 && (l.0 + l.2 - cur.0).abs() < 0.01 => {
                                last = Some((l.0, l.1, l.2 + cur.2, l.3, l.4));
                            }
                            _ => {
                                flush(last.take(), &mut page.layers);
                                last = Some(cur);
                            }
                        }
                    }
                }
            }
            flush(last, &mut page.layers);
            for line in &grid.lines {
                for t in &line.text_flights {
                    let chars: Vec<char> = t.text.chars().collect();
                    tc.run(v, ox, oy, line.row, t.col, &chars, p.text, false);
                }
                for l in &line.links {
                    let chars: Vec<char> = l.text.chars().collect();
                    tc.run(v, ox, oy, line.row, l.col, &chars, p.link, underline);
                }
            }
        }
        ViewMode::Classic => {
            for row in 0..v.lines.len() {
                let line = v.lines[row].clone();
                let mut col = 0usize;
                let mut spans: Vec<(usize, usize)> =
                    v.links.iter().filter(|l| l.row == row).map(|l| (l.c0, l.c1)).collect();
                spans.sort();
                for (a, b) in spans {
                    let (a, b) = (a.min(line.len()), b.min(line.len()));
                    if a > col {
                        tc.run(v, ox, oy, row, col, &line[col..a], p.text, false);
                    }
                    if b > a {
                        tc.run(v, ox, oy, row, a, &line[a..b], p.link, underline);
                    }
                    col = col.max(b);
                }
                if col < line.len() {
                    tc.run(v, ox, oy, row, col, &line[col..], p.text, false);
                }
            }
        }
    }
    let seen = std::mem::take(&mut tc.seen);
    page.layers.extend(tc.layers);
    info.font.to_unicode = seen.into_iter().collect();
    page.font = Some(info.font);
    Ok(pdf::write(&page))
}

fn html_color(c: Color) -> infekt_core::nfo_html_exporter::NfoHtmlColor {
    let (r, g, b) = crate::config::channels(c);
    infekt_core::nfo_html_exporter::NfoHtmlColor::rgb(r, g, b)
}

/// HTML export with the colours of the current theme. `canvas`: the canvas
/// variant (blocks drawn by JavaScript, like the rendered mode).
pub fn export_html(hwnd: HWND, canvas: bool) {
    use infekt_core::nfo_html_exporter::{NfoHtmlExporter, NfoHtmlSettings};
    let filter = format!("{}|*.html;*.htm|", tr("FileHtml"));
    let Some(path) = ask_path(hwnd, &filter, "html") else { return };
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
    let data = if html.is_empty() { Err(tr("ErrNothingToExport")) } else { Ok(html.into_bytes()) };
    write_or_report(hwnd, &path, data);
}
