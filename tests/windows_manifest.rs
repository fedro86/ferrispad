//! FerrisPad.exe's application manifest (T0193):
//! `packaging/windows/FerrisPad.exe.manifest`, embedded by `build.rs`
//! through winres. It declares only per-monitor DPI awareness, the mode
//! FLTK sets at startup. These tests read the committed file, so no Windows
//! is needed; the embedded copy is checked on the CI build (see the ticket).

use std::collections::BTreeSet;
use std::path::Path;

const ROOT: &str = env!("CARGO_MANIFEST_DIR");

fn manifest() -> String {
    std::fs::read_to_string(Path::new(ROOT).join("packaging/windows/FerrisPad.exe.manifest"))
        .expect("the manifest is committed")
}

/// `text` without its `<!-- … -->` comments.
fn without_comments(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find("<!--") {
        out.push_str(&rest[..start]);
        let Some(end) = rest[start..].find("-->") else {
            panic!("an unclosed comment in the manifest");
        };
        rest = &rest[start + end + 3..];
    }
    out.push_str(rest);
    out
}

/// The names of the elements opened in `text` (comments removed first).
fn element_names(text: &str) -> BTreeSet<String> {
    without_comments(text)
        .split('<')
        .skip(1)
        .filter(|tag| !tag.starts_with('/') && !tag.starts_with('?') && !tag.starts_with('!'))
        .map(|tag| {
            tag.split(|c: char| c.is_whitespace() || c == '>' || c == '/')
                .next()
                .unwrap_or_default()
                .to_string()
        })
        .collect()
}

/// The text of the one `<name …>text</name>` element in `text`.
fn element_text(text: &str, name: &str) -> String {
    let body = without_comments(text);
    let close = format!("</{name}>");
    // "<name" followed by a space or '>': "<dpiAware" is also how
    // "<dpiAwareness" starts.
    let opens: Vec<usize> = body
        .match_indices(&format!("<{name}"))
        .map(|(i, _)| i)
        .filter(|&i| {
            body[i + name.len() + 1..].starts_with(|c: char| c.is_whitespace() || c == '>')
        })
        .collect();
    assert_eq!(opens.len(), 1, "one <{name}>, not {}", opens.len());
    let after = &body[opens[0]..];
    let content = &after[after.find('>').expect("the tag closes") + 1..];
    content[..content.find(&close).unwrap_or_else(|| panic!("no {close}"))]
        .trim()
        .to_string()
}

/// Only DPI awareness: any other entry (supportedOS, requestedExecutionLevel,
/// a common-controls dependency…) changes other behaviour and needs its own
/// reason in a ticket.
#[test]
fn the_manifest_declares_only_dpi_awareness() {
    let names = element_names(&manifest());
    let expected: BTreeSet<String> = [
        "assembly",
        "application",
        "windowsSettings",
        "dpiAware",
        "dpiAwareness",
    ]
    .into_iter()
    .map(String::from)
    .collect();
    assert_eq!(names, expected);
}

/// The mode FLTK sets when the process is not aware yet
/// (`Fl_WinAPI_Screen_Driver::open_display_platform`): per monitor, V2.
/// `true/pm` is the same mode for Windows before 10 1607.
#[test]
fn the_mode_is_per_monitor_v2() {
    let text = manifest();
    assert_eq!(element_text(&text, "dpiAwareness"), "PerMonitorV2");
    assert_eq!(element_text(&text, "dpiAware"), "true/pm");
    assert!(text.contains(
        r#"<dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">"#
    ));
    assert!(
        text.contains(
            r#"<dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">"#
        )
    );
}

/// winres writes every line into the resource with a space in front, so an
/// `<?xml?>` declaration would no longer be the first bytes, and Windows
/// could refuse to start the program.
#[test]
fn the_manifest_has_no_xml_declaration() {
    assert!(!without_comments(&manifest()).contains("<?xml"));
}

/// `build.rs` embeds this file, and reruns when it changes.
#[test]
fn build_rs_embeds_the_manifest() {
    let build = std::fs::read_to_string(Path::new(ROOT).join("build.rs")).expect("build.rs");
    assert!(build.contains(
        r#"res.set_manifest(include_str!("packaging/windows/FerrisPad.exe.manifest"));"#
    ));
    assert!(build.contains(
        r#"println!("cargo:rerun-if-changed=packaging/windows/FerrisPad.exe.manifest");"#
    ));
}
