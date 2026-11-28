// Version resource (VERSIONINFO) of NFOLister.wlx / NFOLister.wlx64.
// The .rc file is generated from Cargo.toml (version) and compiled with the
// Windows SDK resource compiler (crate embed-resource). Only on a Windows
// host: the build workflow runs on windows-latest; a cross check on Linux
// skips the resource.

use std::env;
use std::fs;
use std::path::PathBuf;

const COMMENTS: &str = "Based on iNFekt NFO Viewer.";
const FILE_DESCRIPTION: &str =
    "Lister plugin for Total Commander, for viewing ASCII art files. Updates: github.com/yozhic/NFOLister.";
const LEGAL_COPYRIGHT: &str = "GNU GPL 2.0";
const COMPANY_NAME: &str = "Claude Opus 5.5 noreply@anthropic.com";
const INTERNAL_NAME: &str = "ASCII Art Viewer";
const PRODUCT_NAME: &str = "NFOLister";

/// Quote for a .rc string: double quotes are doubled.
fn rc_str(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "\"\""))
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=Cargo.toml");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") || !cfg!(windows) {
        return;
    }

    let version = env::var("CARGO_PKG_VERSION").unwrap();
    let parts: Vec<u16> = version
        .split(['.', '-', '+'])
        .take(3)
        .map(|p| p.parse().unwrap_or(0))
        .collect();
    let (major, minor, patch) = (parts[0], parts.get(1).copied().unwrap_or(0), parts.get(2).copied().unwrap_or(0));
    let original = if env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("x86") {
        "NFOLister.wlx"
    } else {
        "NFOLister.wlx64"
    };

    let rc = format!(
        r#"1 VERSIONINFO
FILEVERSION {major},{minor},{patch},0
PRODUCTVERSION {major},{minor},{patch},0
FILEFLAGSMASK 0x3F
FILEFLAGS 0x0
FILEOS 0x40004
FILETYPE 0x2
FILESUBTYPE 0x0
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "Comments", {comments}
      VALUE "CompanyName", {company}
      VALUE "FileDescription", {description}
      VALUE "FileVersion", "{major}.{minor}.{patch}.0"
      VALUE "InternalName", {internal}
      VALUE "LegalCopyright", {copyright}
      VALUE "OriginalFilename", {original}
      VALUE "ProductName", {product}
      VALUE "ProductVersion", "{major}.{minor}.{patch}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#,
        comments = rc_str(COMMENTS),
        company = rc_str(COMPANY_NAME),
        description = rc_str(FILE_DESCRIPTION),
        internal = rc_str(INTERNAL_NAME),
        copyright = rc_str(LEGAL_COPYRIGHT),
        original = rc_str(original),
        product = rc_str(PRODUCT_NAME),
    );

    let path = PathBuf::from(env::var("OUT_DIR").unwrap()).join("nfolister.rc");
    fs::write(&path, rc).unwrap();
    // Fails the build if the resource cannot be compiled: a release without
    // version information is not acceptable.
    embed_resource::compile_for_cdylib(&path, embed_resource::NONE)
        .manifest_required()
        .expect("version resource");
}
