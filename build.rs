use std::io::Write;

// CRLF → LF before deflating the notices (T0133); also unit-tested in the lib.
// The editor's line-ending detection and conversion (T0220) live in the
// same file and are unused here.
#[allow(dead_code)]
#[path = "src/app/services/line_endings.rs"]
mod line_endings;

fn main() {
    // An explicit list: without one, any file change reruns this script.
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=ferrispad.ico");
    println!("cargo:rerun-if-changed=THIRD-PARTY-NOTICES.md");
    println!("cargo:rerun-if-changed=packaging/windows/FerrisPad.exe.manifest");

    embed_notices();

    #[cfg(target_os = "windows")]
    {
        let mut res = winres::WindowsResource::new();

        // Icon shown in Explorer, taskbar, Alt+Tab
        res.set_icon("ferrispad.ico");

        // "Details" tab in file Properties
        res.set("ProductName", "FerrisPad");
        res.set("FileDescription", "FerrisPad — A minimalist text editor");
        res.set("CompanyName", "Federico Conticello");
        res.set(
            "LegalCopyright",
            "\u{00a9} 2025-2026 Federico Conticello — MIT License",
        );
        res.set("OriginalFilename", "FerrisPad.exe");

        // Auto-sync version from Cargo.toml
        let version = env!("CARGO_PKG_VERSION");
        res.set("FileVersion", version);
        res.set("ProductVersion", version);

        // The application manifest: per-monitor DPI awareness, the mode FLTK
        // sets at startup, declared so Windows and the App Certification
        // Kit see it before the first window (T0193).
        res.set_manifest(include_str!("packaging/windows/FerrisPad.exe.manifest"));

        res.compile().expect("Failed to compile Windows resources");
    }
}

/// Deflate THIRD-PARTY-NOTICES.md, with LF line endings even from a CRLF
/// checkout, into `OUT_DIR` for `include_bytes!`
/// (T0133): its license texts repeat, so the binary carries ~40 KB instead
/// of ~260 KB. `app::services::notices` inflates it on demand.
fn embed_notices() {
    let text = line_endings::to_lf(
        &std::fs::read("THIRD-PARTY-NOTICES.md").expect("THIRD-PARTY-NOTICES.md is readable"),
    );
    let mut encoder = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
    encoder.write_all(&text).expect("deflate into memory");
    let deflated = encoder.finish().expect("deflate into memory");
    let out_dir = std::env::var("OUT_DIR").expect("cargo sets OUT_DIR");
    std::fs::write(
        std::path::Path::new(&out_dir).join("THIRD-PARTY-NOTICES.md.deflate"),
        deflated,
    )
    .expect("OUT_DIR is writable");
}
