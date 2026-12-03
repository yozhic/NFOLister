//! NFOLister — Total Commander Lister plugin (WLX) for .nfo and .diz files.
//! The text engine is infekt-core from iNFekt (vendor/infekt-core, GPL-2.0).

pub mod config;
pub mod glow;
pub mod i18n;
pub mod inifile;
pub mod paths;
pub mod pdf;
pub mod png;
pub mod shapes;
pub mod textops;

#[cfg(windows)]
#[macro_use]
mod log;
#[cfg(windows)]
mod ini;
#[cfg(windows)]
mod keyhook;
#[cfg(windows)]
mod plugin;
#[cfg(windows)]
mod viewer;
#[cfg(windows)]
mod wide;

#[cfg(test)]
mod engine_patch_tests {
    use infekt_core::nfo_data::{NfoCharset, NfoData};

    fn temp_file(name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("nfolister-test-{}-{name}", std::process::id()));
        std::fs::write(&p, bytes).unwrap();
        p
    }

    #[test]
    fn forced_charset_is_used() {
        // 0xDB is a full block in CP 437 and "Û" in Windows-1252.
        let p = temp_file("a.nfo", b"\xDB\xDB test\r\n");

        let mut auto = NfoData::new();
        auto.load_from_file(&p).unwrap();
        assert_eq!(auto.get_charset(), NfoCharset::Cp437);
        assert_eq!(auto.grid_char(0, 0), Some('\u{2588}'));

        let mut forced = NfoData::new();
        forced.set_charset(NfoCharset::Windows1252);
        forced.load_from_file(&p).unwrap();
        assert_eq!(forced.get_charset(), NfoCharset::Windows1252);
        assert_eq!(forced.grid_char(0, 0), Some('\u{00DB}'));

        // The requested charset survives the next load.
        forced.load_from_file(&p).unwrap();
        assert_eq!(forced.get_charset(), NfoCharset::Windows1252);
        let _ = std::fs::remove_file(p);
    }

    #[test]
    fn html_export_works() {
        use infekt_core::nfo_html_exporter::{NfoHtmlColor, NfoHtmlExporter, NfoHtmlSettings};
        let p = temp_file("b.nfo", b"\xDB\xDB Group http://example.com\r\n");
        let mut nfo = NfoData::new();
        nfo.load_from_file(&p).unwrap();
        let settings = NfoHtmlSettings { color_back: NfoHtmlColor::rgb(0x12, 0x34, 0x56), ..Default::default() };
        let exporter = NfoHtmlExporter::new(&nfo, settings);
        let html = exporter.export_html();
        assert!(html.contains("123456"), "{html}");
        assert!(html.contains("Group"));
        assert!(html.contains("http://example.com"));
        let canvas = exporter.export_canvas_html();
        assert!(canvas.contains("<canvas") || canvas.contains("canvas"), "{canvas}");
        let _ = std::fs::remove_file(p);
    }
}
