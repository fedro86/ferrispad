//! THIRD-PARTY-NOTICES.md stays in step with what FerrisPad is built from
//! (T0133). When one of these fails, run `scripts/gen-notices.sh` (and, for
//! a bundled C library or a syntax, check its hand-kept entry).

use std::collections::BTreeSet;
use std::path::Path;

const ROOT: &str = env!("CARGO_MANIFEST_DIR");

fn read(relative: &str) -> String {
    std::fs::read_to_string(Path::new(ROOT).join(relative))
        .unwrap_or_else(|e| panic!("{relative} is readable: {e}"))
}

/// Every package with a source in Cargo.lock as "name version" (the root package,
/// FerrisPad itself, has no `source`).
fn lock_packages(lock: &str) -> BTreeSet<String> {
    let mut packages = BTreeSet::new();
    for block in lock.split("[[package]]").skip(1) {
        let field = |key: &str| {
            block.lines().find_map(|line| {
                line.strip_prefix(key)
                    .and_then(|rest| rest.strip_prefix(" = \""))
                    .and_then(|rest| rest.strip_suffix('"'))
            })
        };
        if let (Some(name), Some(version), Some(_)) =
            (field("name"), field("version"), field("source"))
        {
            packages.insert(format!("{name} {version}"));
        }
    }
    packages
}

/// The `## ` component headings of the notices.
fn components(notices: &str) -> BTreeSet<&str> {
    notices
        .lines()
        .filter_map(|line| line.strip_prefix("## "))
        .collect()
}

/// The "- name version" lines of the notices' never-compiled list.
fn never_compiled(notices: &str) -> BTreeSet<&str> {
    notices
        .split("\n# Listed in Cargo.lock, never compiled\n")
        .nth(1)
        .unwrap_or("")
        .lines()
        .filter_map(|line| line.strip_prefix("- "))
        .collect()
}

#[test]
fn notices_cover_every_crate_in_cargo_lock() {
    let notices = read("THIRD-PARTY-NOTICES.md");
    let listed = components(&notices);
    let unbuilt = never_compiled(&notices);
    let lock = lock_packages(&read("Cargo.lock"));
    assert!(
        lock.len() > 100,
        "Cargo.lock parsed: {} packages",
        lock.len()
    );
    let missing: Vec<&String> = lock
        .iter()
        .filter(|p| !listed.contains(p.as_str()) && !unbuilt.contains(p.as_str()))
        .collect();
    assert!(
        missing.is_empty(),
        "crates in Cargo.lock with no entry in THIRD-PARTY-NOTICES.md \
         (run scripts/gen-notices.sh): {missing:?}"
    );
    // And nothing stale: every crate entry or never-compiled line is in Cargo.lock.
    let stale: Vec<&str> = unbuilt
        .iter()
        .copied()
        .filter(|p| !lock.contains(*p))
        .collect();
    assert!(
        stale.is_empty(),
        "never-compiled crates no longer in Cargo.lock: {stale:?}"
    );
}

#[test]
fn notices_cover_every_bundled_syntax() {
    let notices = read("THIRD-PARTY-NOTICES.md");
    let listed = components(&notices);
    let dir = Path::new(ROOT).join("assets/syntaxes");
    let mut failures = Vec::new();
    let mut count = 0;
    for entry in std::fs::read_dir(&dir).expect("assets/syntaxes is readable") {
        let path = entry.expect("a directory entry").path();
        if path.extension().and_then(|e| e.to_str()) != Some("sublime-syntax") {
            continue;
        }
        count += 1;
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        let heading = format!("{stem} syntax (assets/syntaxes/{stem}.sublime-syntax)");
        if !listed.contains(heading.as_str()) {
            failures.push(format!("no `## {heading}` in THIRD-PARTY-NOTICES.md"));
        }
        let license = dir.join(format!("{stem}.LICENSE.txt"));
        match std::fs::read_to_string(&license) {
            Ok(text) if text.contains("commit") && text.contains("Permission") => {}
            Ok(_) => failures.push(format!(
                "{} names no pinned commit or no license text",
                license.display()
            )),
            Err(e) => failures.push(format!("{}: {e}", license.display())),
        }
    }
    assert!(count >= 2, "assets/syntaxes holds {count} syntaxes");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The hand-kept entries name the crate that compiles each bundled library
/// in, at the version they were checked against: a bump of that crate fails
/// here until the entry is checked again.
#[test]
fn notices_name_the_crates_that_bundle_native_code() {
    let notices = read("THIRD-PARTY-NOTICES.md");
    let lock = lock_packages(&read("Cargo.lock"));
    let bundlers: BTreeSet<&str> = notices
        .lines()
        .filter_map(|line| line.strip_prefix("Compiled in by: "))
        .collect();
    let unknown: Vec<&&str> = bundlers.iter().filter(|b| !lock.contains(**b)).collect();
    assert!(
        unknown.is_empty(),
        "\"Compiled in by\" versions that Cargo.lock does not have (check those \
         entries in scripts/notices/components.md): {unknown:?}"
    );
    for crate_name in [
        "fltk-sys",
        "lua-src",
        "onig_sys",
        "tikv-jemalloc-sys",
        "syntect",
    ] {
        assert!(
            bundlers
                .iter()
                .any(|b| b.split(' ').next() == Some(crate_name)),
            "no hand-kept entry is \"Compiled in by: {crate_name} …\""
        );
    }
}

/// fltk-sys is FerrisPad's fork (T0225), pinned by a full commit in
/// Cargo.toml's `[patch.crates-io]`, and its notices name that commit. An
/// `fltk` bump that needs another fltk-sys version drops the patch with only
/// a cargo warning: Cargo.lock then takes fltk-sys from crates.io, and this
/// fails. The recipe is docs/guides/BUILD_GUIDE.md, "The FLTK fork".
#[test]
fn fltk_sys_comes_from_the_pinned_fork() {
    let lock = read("Cargo.lock");
    let sources: Vec<&str> = lock
        .split("[[package]]")
        .filter(|block| block.lines().any(|line| line == "name = \"fltk-sys\""))
        .map(|block| {
            block
                .lines()
                .find_map(|line| line.strip_prefix("source = "))
                .unwrap_or("no source (a path patch?)")
        })
        .collect();
    let fork = "\"git+https://github.com/fedro86/fltk-sys-ferrispad?rev=";
    let commit = match sources[..] {
        [source] => source
            .strip_prefix(fork)
            .and_then(|rest| rest.strip_suffix('"'))
            .and_then(|rest| rest.split_once('#'))
            .filter(|(rev, commit)| rev == commit && commit.len() == 40)
            .map(|(_, commit)| commit),
        _ => None,
    };
    let Some(commit) = commit else {
        panic!("Cargo.lock takes fltk-sys from {sources:?}, not from {fork}<full commit>");
    };
    assert!(
        read("THIRD-PARTY-NOTICES.md").contains(commit),
        "THIRD-PARTY-NOTICES.md does not name the fork's pinned commit {commit} \
         (edit scripts/notices/components.md, then run scripts/gen-notices.sh)"
    );
}

#[test]
fn notices_parse_cargo_lock() {
    let lock = "version = 4\n\n[[package]]\nname = \"FerrisPad\"\nversion = \"1.0.0\"\n\n\
                [[package]]\nname = \"serde\"\nversion = \"1.0.1\"\n\
                source = \"registry+https://github.com/rust-lang/crates.io-index\"\n";
    let packages: Vec<String> = lock_packages(lock).into_iter().collect();
    assert_eq!(packages, vec!["serde 1.0.1".to_string()]);
}

/// The placeholders of the licenses' standard texts: a crate's own license
/// file names its holders instead.
const PLACEHOLDERS: [&str; 3] = ["<year>", "<owner>", "<copyright holders>"];

/// A crate's license text is quoted from its own file, with its copyright
/// lines, never the license's generic template. The only exceptions are
/// the crates that ship no license file (scripts/notices/no-license-file.txt):
/// a text with a placeholder may be used by them alone, and each of their
/// entries says so.
#[test]
fn notices_quote_the_crates_own_license_files() {
    let notices = read("THIRD-PARTY-NOTICES.md");
    let crates_part = notices
        .split("\n# Rust crates\n")
        .nth(1)
        .expect("a `# Rust crates` part");
    let (entries, texts) = crates_part
        .split_once("\n# License texts of the Rust crates\n")
        .expect("a `# License texts of the Rust crates` part");
    let note = "This crate ships no license file of its own";
    let bare: BTreeSet<&str> = entries
        .split("\n## ")
        .skip(1)
        .filter(|entry| entry.contains(note))
        .filter_map(|entry| entry.lines().next())
        .collect();
    let listed: BTreeSet<String> = read("scripts/notices/no-license-file.txt")
        .lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .map(|l| l.trim().to_string())
        .collect();
    assert_eq!(
        bare,
        listed.iter().map(String::as_str).collect(),
        "the entries that say they have no license file, against no-license-file.txt"
    );
    let mut failures = Vec::new();
    for block in texts.split("\n### ").skip(1) {
        if !PLACEHOLDERS.iter().any(|p| block.contains(p)) {
            continue;
        }
        let title = block.lines().next().unwrap_or("");
        let users = block
            .lines()
            .find_map(|l| l.strip_prefix("Used by: "))
            .unwrap_or("");
        for user in users.split(", ") {
            if !bare.contains(user) {
                failures.push(format!("{user}: quoted with the template \"{title}\""));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "crates quoted with a license template instead of their own file \
         (name the file with [<crate>.clarify] in scripts/notices/about.toml): {failures:#?}"
    );
}
