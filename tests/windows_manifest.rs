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

/// One element of the manifest: its path from the root, and its `xmlns`.
#[derive(Debug, PartialEq)]
struct Element {
    path: String,
    xmlns: Option<String>,
}

/// The value of the attribute `key` in a tag's text (`name a="1" b='2'`).
fn attribute(tag: &str, key: &str) -> Option<String> {
    let mut rest = tag.split_once(char::is_whitespace)?.1;
    while let Some(eq) = rest.find('=') {
        let name = rest[..eq].trim();
        let after = rest[eq + 1..].trim_start();
        let quote = after.chars().next().filter(|&q| q == '"' || q == '\'')?;
        let end = after[1..].find(quote)?;
        if name == key {
            return Some(after[1..1 + end].to_string());
        }
        rest = &after[1 + end + 1..];
    }
    None
}

/// Every element of `text`, in document order, found by walking its tags
/// with a stack (comments removed first, `<x/>` handled). An `Err` says
/// why the text is not one well-formed element: a tag that never closes or
/// closes out of order, a second root, text outside the root, or a `<?…?>`
/// or `<!…>` that has no place here. Windows refuses to start an exe whose
/// manifest is malformed, and Linux CI only reads this file as text.
fn elements(text: &str) -> Result<Vec<Element>, String> {
    let body = without_comments(text);
    let mut rest = body.as_str();
    let mut stack: Vec<String> = Vec::new();
    let mut found = Vec::new();
    let mut roots = 0;
    loop {
        let lt = rest.find('<').unwrap_or(rest.len());
        if stack.is_empty() && !rest[..lt].trim().is_empty() {
            return Err(format!("text outside the root: {:?}", rest[..lt].trim()));
        }
        if lt == rest.len() {
            break;
        }
        let Some(gt) = rest[lt..].find('>') else {
            return Err("a tag without its '>'".into());
        };
        let tag = &rest[lt + 1..lt + gt];
        rest = &rest[lt + gt + 1..];
        if let Some(name) = tag.strip_prefix('/') {
            let name = name.trim();
            match stack.pop() {
                Some(open) if open == name => continue,
                Some(open) => return Err(format!("</{name}> closes <{open}>")),
                None => return Err(format!("</{name}> closes nothing")),
            }
        }
        if tag.starts_with('?') || tag.starts_with('!') {
            return Err(format!("<{tag}> has no place in this manifest"));
        }
        let self_closing = tag.ends_with('/');
        let tag = tag.trim_end_matches('/');
        let name = tag
            .split_whitespace()
            .next()
            .unwrap_or_default()
            .to_string();
        if name.is_empty() {
            return Err("a tag without a name".into());
        }
        if stack.is_empty() {
            roots += 1;
        }
        let mut path = stack.clone();
        path.push(name.clone());
        found.push(Element {
            path: path.join("/"),
            xmlns: attribute(tag, "xmlns"),
        });
        if !self_closing {
            stack.push(name);
        }
    }
    if let Some(open) = stack.last() {
        return Err(format!("<{open}> never closes"));
    }
    if roots != 1 {
        return Err(format!("{roots} root elements, not 1"));
    }
    Ok(found)
}

/// The walker itself rejects the broken shapes it exists to catch.
#[test]
fn the_walker_rejects_broken_structure() {
    for (broken, why) in [
        ("<a><b></b>", "<a> never closes"),
        ("<a><b></a></b>", "</a> closes <b>"),
        ("<a></a><a></a>", "2 root elements, not 1"),
        ("<a></a></a>", "</a> closes nothing"),
        ("x<a></a>", "text outside the root: \"x\""),
        (
            "<?xml version=\"1.0\"?><a></a>",
            "<?xml version=\"1.0\"?> has no place in this manifest",
        ),
    ] {
        assert_eq!(elements(broken), Err(why.to_string()), "{broken}");
    }
    assert_eq!(
        elements("<a x='1'><b/></a>"),
        Ok(vec![
            Element {
                path: "a".into(),
                xmlns: None
            },
            Element {
                path: "a/b".into(),
                xmlns: None
            },
        ])
    );
}

/// The manifest is one well-formed element: a malformed one makes Windows
/// refuse to start FerrisPad.exe ("side-by-side configuration is
/// incorrect").
#[test]
fn the_manifest_is_well_formed() {
    if let Err(why) = elements(&manifest()) {
        panic!("the manifest is not well formed: {why}");
    }
}

/// The side-by-side loader takes only `manifestVersion="1.0"` on the root
/// `<assembly>`; another value stops the exe from starting.
#[test]
fn the_manifest_version_is_1_0() {
    let body = without_comments(&manifest());
    let start = body.find("<assembly").expect("an <assembly> root");
    let end = start + body[start..].find('>').expect("the tag closes");
    assert_eq!(
        attribute(&body[start + 1..end], "manifestVersion").as_deref(),
        Some("1.0")
    );
}

/// XML forbids "--" inside a comment, and a comment ending in "-" (as in
/// "--->"): the manifest would be malformed, and the exe would not start.
/// `without_comments` cannot see this, so the comments are checked here.
#[test]
fn the_comments_have_no_double_dash() {
    let text = manifest();
    let mut rest = text.as_str();
    while let Some(start) = rest.find("<!--") {
        let after = &rest[start + 4..];
        let end = after.find("-->").expect("the comment closes");
        let comment = &after[..end];
        assert!(
            !comment.contains("--") && !comment.ends_with('-'),
            "a comment with \"--\": {comment:?}"
        );
        rest = &after[end + 3..];
    }
}

/// Windows reads the DPI settings only at these paths and on these
/// namespaces: anywhere else they are silently ignored. Each element
/// appears once.
#[test]
fn the_dpi_settings_sit_where_windows_reads_them() {
    let found = elements(&manifest()).expect("a well-formed manifest");
    let expected: Vec<Element> = [
        ("assembly", Some("urn:schemas-microsoft-com:asm.v1")),
        (
            "assembly/application",
            Some("urn:schemas-microsoft-com:asm.v3"),
        ),
        ("assembly/application/windowsSettings", None),
        (
            "assembly/application/windowsSettings/dpiAware",
            Some("http://schemas.microsoft.com/SMI/2005/WindowsSettings"),
        ),
        (
            "assembly/application/windowsSettings/dpiAwareness",
            Some("http://schemas.microsoft.com/SMI/2016/WindowsSettings"),
        ),
    ]
    .into_iter()
    .map(|(path, xmlns)| Element {
        path: path.into(),
        xmlns: xmlns.map(String::from),
    })
    .collect();
    assert_eq!(found, expected);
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
