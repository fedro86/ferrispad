---
id: T0133
title: Ship the third-party license notices inside the binary and the release archives
status: done            # todo | review | done
created: 2026-11-29
severity: ~
area: process
release: 0.9.11
depends-on: []
issue: 271
---

## Goal

FerrisPad is MIT, and so are most of the components it is built from, but
their licenses (MIT, BSD, Apache-2.0, FLTK's LGPL with its static-linking
exception, …) ask that their copyright and permission notices travel with
every copy of the software. Today the release assets carry only FerrisPad's
own binary, with no notice for anything else. That covers the ~230 crates in
`Cargo.lock`, the C libraries they compile in (FLTK, Lua, Oniguruma,
jemalloc), syntect's bundled default syntaxes and themes, and the syntaxes
in `assets/syntaxes/`. The raw binaries and the self-updater replace only the
executable, so the notices must live **inside the binary** to reach every
user, and also sit as a file next to it in the archives.

## In scope

- **One generated notices file**, `THIRD-PARTY-NOTICES.md` at the repo
  root, listing each component, its version, its license and the license
  text (identical texts deduplicated). The crate part is produced by a script
  run from the Nix dev shell (for example `cargo-about`; a build-time tool
  only, never a runtime dependency). The non-crate part (FLTK, Lua,
  Oniguruma, jemalloc, syntect's default packages, `assets/syntaxes/*`) is a
  hand-kept section of the same input. A test fails when `Cargo.lock`
  changes and the notices file does not cover the new set of crates.
- **The TOML syntax's provenance.** `assets/syntaxes/TOML.sublime-syntax`
  has no recorded source or license: trace it upstream, pin the commit and
  add its notice beside `PowerShell.LICENSE.txt`. If no license can be
  established, replace it with a syntax whose license is known.
- **Inside the binary:** the notices are embedded with `include_str!`,
  shown from Help → About through a "Third-party licenses" button, which
  opens them read-only in the app, and printed by `FerrisPad --licenses`.
  No network, no extra file needed at runtime.
- **In the archives:** `THIRD-PARTY-NOTICES.md` is added to the Windows
  `.zip`, to the macOS `.app` bundle's `Contents/Resources/`, and to the
  `.deb` as `/usr/share/doc/ferrispad/copyright` (Debian's standard place),
  in `.github/workflows/release.yml` and `scripts/build-releases.sh`. The
  FlatPark manifest gets the same file if it builds its own package.
- **Measure** the binary size delta (stripped, release) and report it in
  the ticket; the embedded text should cost tens of KB, not hundreds.

## Out of scope

- Changing FerrisPad's own license or the wording of `LICENSE`.
- A license-policy check (allow/deny lists of licenses, `cargo-deny`).
  It could be a follow-up, but here we only report what is already used.
- Re-signing or changing the release asset names.

## How to test

### Tests

```bash
nix develop -c cargo test notices
```

- A test checks that every crate in `Cargo.lock` that ends up in the
  binary appears in `THIRD-PARTY-NOTICES.md`. Removing one entry from the
  file makes it fail with the crate's name.
- A test checks that every file in `assets/syntaxes/*.sublime-syntax` has a
  notice.

### Manual check

1. `nix develop -c cargo run -- --licenses | head -40` prints the start of
   the notices and exits; `| grep -c "^## "` counts the components.
2. `nix develop -c cargo run`, Help → About → "Third-party licenses": the
   notices open read-only, readable in light and dark themes, with no
   clipping in the About dialog (screenshots with the new-pr skill).
3. `./scripts/build-releases.sh` (or the CI artifacts of a test tag on a
   fork): `unzip -l` on the `.zip` lists `THIRD-PARTY-NOTICES.md`;
   `dpkg -c` on the `.deb` lists `/usr/share/doc/ferrispad/copyright`.

## Acceptance criteria

- [x] `THIRD-PARTY-NOTICES.md` covers every crate compiled into the binary
      on all four targets, the bundled C libraries, syntect's default
      packages and every file in `assets/syntaxes/`.
- [x] TOML's syntax has a recorded source and license, or has been replaced.
- [x] The notices are reachable from the binary alone: About button and
      `--licenses`.
- [x] The `.zip`, `.dmg` and `.deb` carry the file.
- [x] Binary size delta measured and reported.
- [x] `cargo test`, `cargo clippy --all-targets --all-features`, and
      `cargo fmt --check` all pass with zero warnings.

## Affected files

- `THIRD-PARTY-NOTICES.md` (new), its generator script under `scripts/`
  and its template/config.
- `src/ui/dialogs/about.rs`: the "Third-party licenses" button.
- `src/main.rs`: `--licenses` in `parse_cli_args` and `print_help`.
- `assets/syntaxes/`: TOML's license file.
- `.github/workflows/release.yml`, `scripts/build-releases.sh`,
  `packaging/`: the file in each archive.

## Notes

- Origin: the review of T0132 (PowerShell highlighting, PR #270). It added
  the repo-level attribution for the PowerShell grammar and noted that the
  release archives carry no third-party notices for anything.
- Per-target crates: `Cargo.lock` lists crates for every platform; the
  notices should cover the union of the four release targets, which is
  simpler and always correct.
- `cargo-about` and similar tools only read `Cargo.lock` and the crates'
  license files: no telemetry, nothing at runtime.

## What was done

### The notices file

- **`THIRD-PARTY-NOTICES.md`** (repo root, ~275 KB, 224 `## ` components) is
  generated by **`scripts/gen-notices.sh`**, run on the host:
  `flatpak-spawn --host bash -lc "$PWD/scripts/gen-notices.sh $PWD"`. It
  assembles, in order:
  1. `scripts/notices/header.md` and FerrisPad's own `LICENSE`;
  2. `scripts/notices/components.md`, the hand-kept part: the Rust standard
     library, FLTK 1.4.5 with the libraries it bundles (libjpeg 9f, libpng
     1.6.44, zlib 1.3.1, nanosvg, libdecor, the Wayland protocol code), Lua
     5.4.7, Oniguruma 6.9.10, jemalloc 5.3.0, syntect's syntaxes
     (sublimehq/Packages at a pinned commit, with the three files that carry
     their own license) and its themes (spacegray, InspiredGitHub,
     Solarized, each at its pinned commit). Every text is quoted verbatim
     from the source the crate compiles in. Each entry names the crate that
     compiles it in (`Compiled in by: fltk-sys 1.5.24`);
  3. one entry per `assets/syntaxes/<Name>.sublime-syntax`, quoting its
     `<Name>.LICENSE.txt`;
  4. the 208 crates compiled for any target, from **cargo-about 0.9.0**
     (`scripts/notices/about.toml`, `crates.hbs`), with each crate's declared
     license expression and its license texts deduplicated word for word
     (113 distinct texts). When a crate offers a choice, MIT is preferred,
     then Apache-2.0 (the `accepted` order);
  5. the 22 crates that `Cargo.lock` lists but no target compiles with
     FerrisPad's features (wasm/wit-bindgen, pkcs8, …): checked with
     `cargo tree --target all -e all -i <crate>`, which prints nothing for
     each.
- **Quoted texts are indented by four spaces**: a Markdown code block that
  no heading inside a license (CDLA-Permissive-2.0 has `## 1.` lines) can
  break out of, and plain text in the app.
- **cargo-about is a build-time tool only.** It comes from the nixpkgs
  pinned in `flake.lock` (`nix shell --inputs-from .`), so the dev shell and
  the gates are unchanged, and it reads only `Cargo.lock` and the crates'
  own license files, offline.
- **No `targets` filter**: cargo-about covers every platform, the union of
  the four release targets and then some, which is simpler and always
  correct (the ticket's note).

### TOML's provenance

`assets/syntaxes/TOML.sublime-syntax` is byte-identical to
`jasonwilliams/sublime_toml_highlighting` at commit
`2f1d96b7218591e5f581037760895da6239331f9` (MIT, Copyright (c) 2021 Jason
Williams): checked with `cmp` against that commit and its three predecessors,
which differ. `assets/syntaxes/TOML.LICENSE.txt` records the source and the
license, in the same form as `PowerShell.LICENSE.txt`.

### Inside the binary

- **`build.rs`** raw-deflates `THIRD-PARTY-NOTICES.md` into `OUT_DIR`
  (`flate2`, `Compression::best()`), and
  **`src/app/services/notices.rs`** embeds it with `include_bytes!` and
  inflates it only when asked for. `flate2` was already compiled in through
  syntect (`dump-load`, same default features), so it adds no crate. The
  ticket asked for `include_str!`; deflate was chosen because the plain text
  would cost ~275 KB, past the ticket's "tens of KB" (see the size below). If
  the embedded copy ever failed to inflate, the text says so and points to
  the file on GitHub instead of failing.
- `build.rs` now declares `rerun-if-changed` for `build.rs`, `ferrispad.ico`
  and `THIRD-PARTY-NOTICES.md`. Before, it had no such line, so cargo reran
  it on any change in the package.
- **`FerrisPad --licenses`** prints the notices and exits, on Linux and
  macOS (listed in `--help`). It writes with `write_all`, so `| head` is not
  a panic. Windows release builds are GUI-subsystem programs
  (`windows_subsystem = "windows"`), so there, as with `--help` and
  `--version`, nothing reaches a console: About is the way on Windows.
- **Help → About → "Third-party licenses"** opens
  `src/ui/dialogs/licenses.rs`: a modal, resizable viewer, a themed read-only
  `TextDisplay` in a fixed font (the texts are aligned as their authors
  wrote them), wrapped at the window edge, with a Close button. Display
  choice: a dialog, not a read-only tab, so the notices never enter the
  session or the tab list. The window and its text buffer are deleted on
  close, so the ~275 KB are held only while it is open. The About dialog's
  Close button moved into a centered row with the new button; the dialog
  keeps its size.
- The viewer is in `tests/ui_dialogs.rs`'s layout check, in dark and light.

### In the archives

- **`.zip`** (`release.yml` Windows job, `build-releases.sh`):
  `THIRD-PARTY-NOTICES.md` at the archive root, next to `FerrisPad.exe`.
- **`.dmg`**: in the `.app` bundle's `Contents/Resources/`.
- **`.deb`**: a `[package.metadata.deb]` asset installed as
  `/usr/share/doc/ferrispad/copyright`. cargo-deb then writes no copyright
  of its own ("Not generating a default copyright, because asset … exists",
  `cargo-deb` 3.8.0 `config.rs`); the file starts with FerrisPad's own
  license, so Debian's copyright file still covers the package itself.
- **FlatPark**: the manifest installs the raw release binary as extra data
  and builds no package of its own, so the notices reach it inside the
  binary; `packaging/` is unchanged.

### Measurements

- **Binary size**, release, stripped (`strip`), Linux amd64:
  master 2d108f9 12,263,104 bytes → branch 12,304,064 bytes:
  **+40,960 bytes (+40 KB)**. The embedded deflate stream is 40,576 bytes
  (`target/release/build/FerrisPad-*/out/THIRD-PARTY-NOTICES.md.deflate`)
  for 274,581 bytes of text, after the review fixes. Before them, it was
  39,994 bytes for 265,855, with the same stripped size, since the binary
  grows in whole pages. Nothing is inflated at startup.
- **cargo-deb 3.8.0** (`cargo deb --no-build` on the branch's release
  build, at c7072ab): `dpkg -c` lists `./usr/share/doc/ferrispad/copyright`, 265,855
  bytes, and it is identical to `THIRD-PARTY-NOTICES.md` (`cmp`). There is
  no second, generated copyright. The local run warns that dpkg-shlibdeps
  has no dependency data for the Nix store's libX11. That comes from
  building on Nix rather than Ubuntu; CI's Ubuntu runner has that data.
- **The `.zip` step**: the Windows job's two `7z a` commands, run with
  p7zip on a stand-in `FerrisPad.exe`, put `FerrisPad.exe` and
  `THIRD-PARTY-NOTICES.md` side by side at the archive root (`unzip -l`).
- **`release.yml`**: `actionlint` 1.7.12 (which also runs shellcheck on the
  `run:` blocks) reports nothing, as on master. The macOS step is one `cp`
  into the `Resources/` folder that the step creates two lines above it. No
  tag was pushed.

### Red checks

On a copy of `THIRD-PARTY-NOTICES.md` with three entries broken (the file
was restored afterwards):
- the `serde_json` heading removed: `notices_cover_every_crate_in_cargo_lock`
  fails with `crates in Cargo.lock with no entry in THIRD-PARTY-NOTICES.md
  (run scripts/gen-notices.sh): ["serde_json 1.0.154"]`;
- the TOML syntax heading removed: `notices_cover_every_bundled_syntax`
  fails with `` no `## TOML syntax (assets/syntaxes/TOML.sublime-syntax)` in
  THIRD-PARTY-NOTICES.md ``;
- Lua's `Compiled in by: lua-src 547.0.0` changed to `546.0.0`, as after a
  bump: `notices_name_the_crates_that_bundle_native_code` fails with
  `"Compiled in by" versions that Cargo.lock does not have (check those
  entries in scripts/notices/components.md): ["lua-src 546.0.0"]`.

## Verification recipe (as run)

### Tests

```bash
nix develop -c cargo test notices      # on a private display, or scripts/gates.sh
```

- `tests/third_party_notices.rs`:
  - `notices_cover_every_crate_in_cargo_lock`: every registry package in
    `Cargo.lock` is a `## name version` entry or on the never-compiled list,
    and that list holds nothing stale;
  - `notices_cover_every_bundled_syntax`: every `assets/syntaxes/*.sublime-syntax`
    has its entry and a `<Name>.LICENSE.txt` with a pinned commit and a
    license text;
  - `notices_name_the_crates_that_bundle_native_code`: every `Compiled in
    by:` version is in `Cargo.lock`, and fltk-sys, lua-src, onig_sys,
    tikv-jemalloc-sys and syntect each have one;
  - `notices_parse_cargo_lock`: the parser skips the root package.
- `src/app/services/notices.rs`: `notices_round_trip` (the embedded copy
  inflates to the file byte for byte), `notices_cost_tens_of_kb` (< 100 KB
  deflated), `notices_damaged_copy_points_to_the_url`.
- Expected: all ok. The red checks above show what each failure looks like.

### Manual

1. `nix develop -c cargo run -- --licenses | head -12` prints the notices'
   header and exits with 0; `… --licenses | grep -c "^## "` prints `224`;
   `… --licenses | cmp - THIRD-PARTY-NOTICES.md` is silent.
2. `nix develop -c cargo run`, Help → About: "Third-party licenses" and
   "Close" sit side by side under the links. Click "Third-party licenses": a
   "Third-party licenses" window shows the notices, starting with
   "# Third-party notices". Ctrl+End shows the never-compiled list. Escape or
   Close returns to About. Screenshots: `docs/pr/scenarios/about-licenses.sh`.
3. After a change to `Cargo.lock`: `scripts/gen-notices.sh` rewrites
   `THIRD-PARTY-NOTICES.md`, and `git diff` shows only the crates that
   changed.

## Review fixes (ferrispad-90's review of df32a79)

1. **Generic texts instead of the crates' own files.** cargo-about did not
   recognize some license files. These are the Windows crates'
   `license-mit`/`license-apache-2.0`, indented and in lower case, the
   two-notice `LICENSE` of curve25519-dalek, and lua-src's `LICENSE`. For
   them it quoted the license's standard template, with `<year>`,
   `<owner>` and `<copyright holders>`, and so lost their real copyright
   lines ("Copyright (c) Microsoft Corporation.", isis agora lovecruft and
   Henry de Valence plus The Go Authors, Aleksandr Orlenko).
   `scripts/notices/about.toml` now names each crate's file with its
   SHA-256 (`[<crate>.clarify]`): curve25519-dalek, lua-src and the 17
   Windows crate names, 27 crate versions in all. The 8 crates that ship no
   license file at all are listed in `scripts/notices/no-license-file.txt`,
   checked in their crates.io sources: mlua-sys, objc2, objc2-encode,
   r-efi, wasip2, wasip3 and the two winapi-*-gnu crates. They keep the
   standard text, and each of their entries says so.
   - New test, `notices_quote_the_crates_own_license_files`. A text in the
     crates part that contains a placeholder may be used only by the
     listed crates. The entries that carry the "ships no license file" note
     must be exactly that list. FLTK's LGPL appendix and Apache's
     `[yyyy]` appendix are outside the crates part, or are not
     placeholders it checks.
   - Red run: the file regenerated with the old `about.toml` makes it fail,
     naming 29 crates, for example `lua-src 547.0.0: quoted with the
     template "MIT License (MIT), text 83"` and `curve25519-dalek 4.1.3:
     quoted with the template "BSD 3-Clause …"`.
2. **cfltk** (fltk-sys's C interface, compiled from its `cfltk/src`) gets a
   hand-kept entry: MIT, "Copyright (c) 2019 Mohammed Alyousef", its
   LICENSE quoted, `Compiled in by: fltk-sys 1.5.24`.
3. **FLTK as modified on Windows.** The FLTK entry now says that on
   Windows, fltk-sys 1.5.24's build script applies `cfltk/fltk.patch` to
   `src/Fl_win32.cxx`. The patch comments out the exit-time cleanup and
   sends FL_ENTER on the first WM_MOUSEMOVE. The entry also says where the
   patch and that source are published: the fltk-sys 1.5.24 crate on
   crates.io, and https://github.com/fltk-rs/fltk-rs. The wording is
   pending the user's confirmation (ferrispad-03).
4. **The scenario on master.** The click lands on master's full-width
   Close, which closes About, and the final `close` then failed: compare.sh
   exited 1 on the before run. The final close now runs only while About
   is still open. bf7ec4e's message said the scenario ran on master; it
   did not, until this fix.
5. **`--licenses` on Windows** prints nothing (GUI subsystem). The notices'
   header, this ticket and the page say "on Linux and macOS".
6. **CRLF checkouts.** `build.rs` turns CRLF into LF before deflating,
   with `to_lf` in `src/app/services/line_endings.rs`, which `build.rs`
   includes by `#[path]`. Its unit test is `notices_crlf_becomes_lf`.
   `notices_round_trip` compares with the file's LF form, and
   `notices_embedded_text_has_lf_line_endings` checks the embedded text.

## User verification

- The user approved the two points left open on the page, relayed by
  ferrispad-03 on 2026-11-29:
  - the FLTK entry's paragraph on fltk-sys's Windows patch, as written;
  - the About dialog's buttons side by side: "Third-party licenses" and a
    100 px Close, centered.
- ferrispad-90 approved d1f1ec1 after re-review.
- The user verified PR #273: "ok 273" (2026-11-29).
