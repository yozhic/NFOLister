// On 32-bit Windows, __stdcall functions get decorated names (_ListLoadW@12).
// Total Commander looks for undecorated names (ListLoadW), so we add aliases.
// The build workflow checks the export table of both DLLs.

const EXPORTS_X86: &[(&str, u32)] = &[
    ("ListLoadW", 12),
    ("ListLoadNextW", 16),
    ("ListCloseWindow", 4),
    ("ListGetDetectString", 8),
    ("ListSearchTextW", 12),
    ("ListSendCommand", 12),
    ("ListSetDefaultParams", 4),
];

fn main() {
    println!("cargo:rerun-if-changed=build.rs");

    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let arch = std::env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    let env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();

    if os == "windows" && arch == "x86" && env == "msvc" {
        for (name, bytes) in EXPORTS_X86 {
            println!("cargo:rustc-cdylib-link-arg=/EXPORT:{name}=_{name}@{bytes}");
        }
    }
}
