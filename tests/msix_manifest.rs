//! The Microsoft Store package's manifest (T0159): one committed template,
//! `packaging/msix/AppxManifest.xml.in`, filled by
//! `packaging/msix/render-appx-manifest.sh` for `release.yml`. These tests
//! render it with that same script and read the result back, so no Windows
//! is needed.
#![cfg(unix)]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

const ROOT: &str = env!("CARGO_MANIFEST_DIR");

/// The identity Partner Center gave the reserved name "FerrisPad"
/// (2026-12-10), as the ticket records it. The Store rejects a package
/// whose identity differs by one character.
const IDENTITY_NAME: &str = "FedericoConticello.FerrisPad";
const PUBLISHER: &str = "CN=406FBC67-0F1F-47C3-8A41-B5C10F8BBA84";
const PUBLISHER_DISPLAY_NAME: &str = "Federico Conticello";

fn script() -> PathBuf {
    Path::new(ROOT).join("packaging/msix/render-appx-manifest.sh")
}

/// Run the render script for `version` and the processor architecture
/// `arch`; the exit status and, on success, the manifest.
fn try_render_arch(version: &str, arch: &str) -> (bool, String) {
    let dir = tempfile::tempdir().expect("temp dir");
    let out = dir.path().join("AppxManifest.xml");
    let output = Command::new("bash")
        .arg(script())
        .arg(version)
        .arg(arch)
        .arg(&out)
        .output()
        .expect("bash runs");
    let text = std::fs::read_to_string(&out).unwrap_or_default();
    (output.status.success(), text)
}

/// The x64 package, the one every version-only test checks.
fn try_render(version: &str) -> (bool, String) {
    try_render_arch(version, "x64")
}

fn render(version: &str) -> String {
    let (ok, text) = try_render(version);
    assert!(ok, "{} refused {version}", script().display());
    text
}

/// The value of `attr="…"` inside the first `<tag …>` element.
fn attr(xml: &str, tag: &str, attr: &str) -> String {
    let open = format!("<{tag}");
    let start = xml
        .match_indices(&open)
        .map(|(i, _)| i)
        .find(|&i| {
            xml[i + open.len()..].starts_with(|c: char| c.is_whitespace() || c == '>' || c == '/')
        })
        .unwrap_or_else(|| panic!("no <{tag}> element"));
    let element = &xml[start..start + xml[start..].find('>').expect("element closes")];
    let key = format!("{attr}=\"");
    let at = element
        .find(&key)
        .unwrap_or_else(|| panic!("<{tag}> has no {attr}"))
        + key.len();
    element[at..at + element[at..].find('"').expect("value closes")].to_string()
}

/// The text of every `<tag>…</tag>` element.
fn texts(xml: &str, tag: &str) -> Vec<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    xml.match_indices(&open)
        .map(|(i, _)| {
            let from = i + open.len();
            xml[from..from + xml[from..].find(&close).expect("element closes")].to_string()
        })
        .collect()
}

#[test]
fn msix_identity_is_the_partner_center_one() {
    let xml = render("0.9.11");
    assert_eq!(attr(&xml, "Identity", "Name"), IDENTITY_NAME);
    assert_eq!(attr(&xml, "Identity", "Publisher"), PUBLISHER);
    assert_eq!(
        texts(&xml, "PublisherDisplayName"),
        [PUBLISHER_DISPLAY_NAME]
    );
    assert_eq!(attr(&xml, "Identity", "ProcessorArchitecture"), "x64");
}

/// T0187: one package per architecture, for the Store bundle. The script
/// takes the architecture and writes it into the identity; anything but
/// the two built ones is refused.
#[test]
fn msix_architecture_is_the_builds_own() {
    for arch in ["x64", "arm64"] {
        let (ok, xml) = try_render_arch("0.9.12", arch);
        assert!(ok, "{arch} was refused");
        assert_eq!(attr(&xml, "Identity", "ProcessorArchitecture"), arch);
        assert_eq!(attr(&xml, "Identity", "Name"), IDENTITY_NAME);
    }
    for bad in ["x86", "ARM64", "neutral", "", "arm64\"/>"] {
        let (ok, _) = try_render_arch("0.9.12", bad);
        assert!(!ok, "{bad:?} was accepted");
    }
}

#[test]
fn msix_version_is_the_release_with_revision_zero() {
    let xml = render("0.9.11");
    assert_eq!(attr(&xml, "Identity", "Version"), "0.9.11.0");
    assert!(!xml.contains('@'), "a placeholder is left:\n{xml}");
}

/// A pre-release, a build suffix or a malformed version gets no package:
/// the Store wants X.Y.Z.0, each field at most 65535.
#[test]
fn msix_version_refuses_anything_but_a_stable_release() {
    for bad in [
        "0.9.11-rc.2",
        "0.9.11+abc",
        "0.9",
        "0.9.11.1",
        "01.9.11",
        "0.9.65536",
        "0.9.x",
        "",
        "0.9.11/../x",
    ] {
        let (ok, _) = try_render(bad);
        assert!(!ok, "{bad:?} was accepted");
    }
}

#[test]
fn msix_runs_full_trust_with_a_terminal_alias() {
    let xml = render("1.0.0");
    assert_eq!(
        attr(&xml, "Application", "EntryPoint"),
        "Windows.FullTrustApplication"
    );
    assert_eq!(attr(&xml, "Application", "Executable"), "FerrisPad.exe");
    assert_eq!(attr(&xml, "rescap:Capability", "Name"), "runFullTrust");
    assert_eq!(
        attr(&xml, "desktop:ExecutionAlias", "Alias"),
        "FerrisPad.exe"
    );
}

/// The package offers FerrisPad in "Open with" for the same extensions the
/// macOS app declares (packaging/macos/Info.plist.in), whose list a test
/// already keeps in step with the bundled syntaxes.
#[test]
fn msix_file_types_match_the_macos_app() {
    let xml = render("1.0.0");
    let msix: BTreeSet<String> = texts(&xml, "uap:FileType")
        .into_iter()
        .map(|t| {
            t.strip_prefix('.')
                .unwrap_or_else(|| panic!("{t} has no leading dot"))
                .to_string()
        })
        .collect();

    let plist = std::fs::read_to_string(Path::new(ROOT).join("packaging/macos/Info.plist.in"))
        .expect("Info.plist.in reads");
    let block = &plist[plist
        .find("<key>CFBundleTypeExtensions</key>")
        .expect("the plist has an extension list")..];
    let block = &block[..block.find("</array>").expect("the list closes")];
    let macos: BTreeSet<String> = texts(block, "string").into_iter().collect();

    assert!(!macos.is_empty());
    assert_eq!(msix, macos);
}

/// Every logo the manifest names exists, at scale 100 and 200 (the Store's
/// asset sizes), and the taskbar sizes exist for the app list icon.
#[test]
fn msix_logos_exist_in_the_store_sizes() {
    let xml = render("1.0.0");
    let mut named = texts(&xml, "Logo");
    for (tag, a) in [
        ("uap:VisualElements", "Square150x150Logo"),
        ("uap:VisualElements", "Square44x44Logo"),
        ("uap:DefaultTile", "Wide310x150Logo"),
    ] {
        named.push(attr(&xml, tag, a));
    }
    let assets = Path::new(ROOT).join("packaging/msix");
    let mut missing = Vec::new();
    for logo in &named {
        let stem = logo
            .strip_suffix(".png")
            .unwrap_or_else(|| panic!("{logo} is not a .png"))
            .replace('\\', "/");
        for scale in ["scale-100", "scale-200"] {
            let file = assets.join(format!("{stem}.{scale}.png"));
            if !file.is_file() {
                missing.push(file);
            }
        }
    }
    for size in [16, 24, 32, 48, 256] {
        for form in ["", "_altform-unplated"] {
            let file = assets.join(format!(
                "Assets/Square44x44Logo.targetsize-{size}{form}.png"
            ));
            if !file.is_file() {
                missing.push(file);
            }
        }
    }
    assert!(missing.is_empty(), "missing logos: {missing:?}");
}
