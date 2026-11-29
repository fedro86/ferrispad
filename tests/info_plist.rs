//! The macOS app's Info.plist (T0139): one committed template,
//! `packaging/macos/Info.plist.in`, filled by `packaging/macos/render-info-plist.sh`
//! for both `release.yml` and `scripts/build-releases.sh`. These tests render
//! it with that same script and read it back with the `plist` crate, so no
//! Mac is needed.
#![cfg(unix)]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

const ROOT: &str = env!("CARGO_MANIFEST_DIR");

/// Render the template the way the release scripts do, into a temp dir.
fn render(executable: &str, version: &str) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().expect("temp dir");
    let out = dir.path().join("Info.plist");
    let script = Path::new(ROOT).join("packaging/macos/render-info-plist.sh");
    let status = std::process::Command::new("bash")
        .arg(&script)
        .arg(executable)
        .arg(version)
        .arg(&out)
        .status()
        .expect("bash runs");
    assert!(status.success(), "{} failed: {status}", script.display());
    (dir, out)
}

fn dict(path: &Path) -> plist::Dictionary {
    plist::Value::from_file(path)
        .expect("the rendered Info.plist parses")
        .into_dictionary()
        .expect("the top level is a dictionary")
}

fn string<'a>(d: &'a plist::Dictionary, key: &str) -> &'a str {
    d.get(key)
        .and_then(plist::Value::as_string)
        .unwrap_or_else(|| panic!("{key} is a string"))
}

/// The one document type FerrisPad declares.
fn document_type(d: &plist::Dictionary) -> plist::Dictionary {
    let types = d
        .get("CFBundleDocumentTypes")
        .and_then(plist::Value::as_array)
        .expect("CFBundleDocumentTypes is an array");
    assert_eq!(types.len(), 1, "one \"Text Document\" entry");
    types[0]
        .as_dictionary()
        .expect("a document type is a dictionary")
        .clone()
}

fn strings(d: &plist::Dictionary, key: &str) -> BTreeSet<String> {
    d.get(key)
        .and_then(plist::Value::as_array)
        .unwrap_or_else(|| panic!("{key} is an array"))
        .iter()
        .map(|v| v.as_string().expect("a string").to_string())
        .collect()
}

#[test]
fn info_plist_fills_name_identifier_and_version() {
    let (_dir, out) = render("FerrisPad", "9.8.7-rc.6");
    let d = dict(&out);
    assert_eq!(string(&d, "CFBundleExecutable"), "FerrisPad");
    assert_eq!(string(&d, "CFBundleName"), "FerrisPad");
    assert_eq!(string(&d, "CFBundleIdentifier"), "com.ferrispad.editor");
    assert_eq!(string(&d, "CFBundleVersion"), "9.8.7-rc.6");
    assert_eq!(string(&d, "CFBundleShortVersionString"), "9.8.7-rc.6");
    assert_eq!(string(&d, "CFBundlePackageType"), "APPL");
    assert_eq!(string(&d, "CFBundleIconFile"), "icon.icns");
    let text = std::fs::read_to_string(&out).expect("read");
    assert!(!text.contains('@'), "a placeholder was left unfilled");
}

#[test]
fn info_plist_offers_ferrispad_as_an_alternate_text_editor() {
    let (_dir, out) = render("FerrisPad", "1.0.0");
    let doc = document_type(&dict(&out));
    assert_eq!(string(&doc, "CFBundleTypeName"), "Text Document");
    assert_eq!(string(&doc, "CFBundleTypeRole"), "Editor");
    assert_eq!(
        string(&doc, "LSHandlerRank"),
        "Alternate",
        "FerrisPad is offered, never made the default"
    );
    let types = strings(&doc, "LSItemContentTypes");
    for uti in [
        "public.text",
        "public.plain-text",
        "public.source-code",
        "public.script",
        "public.shell-script",
        "public.json",
        "public.xml",
        "public.yaml",
        "net.daringfireball.markdown",
    ] {
        assert!(types.contains(uti), "LSItemContentTypes lacks {uti}");
    }
}

/// The extensions of a bundled syntax: its `file_extensions` entries that
/// are extensions, not whole file names (`Cargo.lock`, `Pipfile`).
fn syntax_extensions(path: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(path).expect("syntax is readable");
    text.lines()
        .skip_while(|l| !l.starts_with("file_extensions:"))
        .skip(1)
        .map_while(|l| l.trim_start().strip_prefix("- "))
        .map(|e| e.trim().to_string())
        .filter(|e| !e.contains('.') && !e.chars().any(|c| c.is_ascii_uppercase()))
        .collect()
}

#[test]
fn info_plist_lists_every_bundled_syntax_extension() {
    let (_dir, out) = render("FerrisPad", "1.0.0");
    let listed = strings(&document_type(&dict(&out)), "CFBundleTypeExtensions");
    let mut missing = Vec::new();
    let mut seen = 0;
    for entry in std::fs::read_dir(Path::new(ROOT).join("assets/syntaxes")).expect("dir") {
        let path = entry.expect("entry").path();
        if path.extension().and_then(|e| e.to_str()) != Some("sublime-syntax") {
            continue;
        }
        for ext in syntax_extensions(&path) {
            seen += 1;
            if !listed.contains(&ext) {
                missing.push(format!("{ext} ({})", path.display()));
            }
        }
    }
    assert!(seen >= 5, "found {seen} bundled syntax extensions");
    assert!(
        missing.is_empty(),
        "extensions of bundled syntaxes missing from CFBundleTypeExtensions: {missing:?}"
    );
}

/// Both release paths fill the template through the one script; neither
/// writes a plist of its own.
#[test]
fn info_plist_has_one_source() {
    for file in [".github/workflows/release.yml", "scripts/build-releases.sh"] {
        let text = std::fs::read_to_string(Path::new(ROOT).join(file)).expect("read");
        assert!(
            text.contains("packaging/macos/render-info-plist.sh"),
            "{file} does not render the template"
        );
        assert!(
            !text.contains("<plist") && !text.contains("CFBundleExecutable"),
            "{file} still writes an inline Info.plist"
        );
    }
}
