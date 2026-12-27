---
id: T0225
title: Build FerrisPad on its own fork of fltk-sys, with nothing changed on screen
status: review          # todo | review | done
created: 2026-12-27
severity: ~
area: process
release: 1.0.0
depends-on: [T0224]
issue: 464
---

## Goal

Full right-to-left support in 1.0.0 (the user's decision, T0222 and T0224)
needs changes inside FLTK's text widget. They live in the public fork
`fedro86/fltk-sys-ferrispad` (fltk-sys 1.5.24, FLTK 1.4.5). This ticket
makes `master` build on that fork, licensed and documented properly, while
the app looks and behaves exactly as before: the fork's new layout only
runs when FerrisPad installs a hook, and that is the next ticket (T0226).

## In scope

- `Cargo.toml`: `[patch.crates-io] fltk-sys = { git = "...", rev = "..." }`,
  a full commit, never a branch. Each pinned commit also gets a tag in the
  fork, so it can always be fetched.
- A test that `Cargo.lock` takes `fltk-sys` from the fork: an `fltk` bump
  that needs another version would otherwise drop the patch with only a
  cargo warning.
- Licence: `THIRD-PARTY-NOTICES.md`'s FLTK section names the fork as the
  source of the modified FLTK, and each modified FLTK file
  (`Fl_Text_Display.cxx`, `Fl_Text_Display.H`, `Fl_Text_Editor.cxx`) gets
  the prominent "changed by FerrisPad, and when" header of LGPL 2 §2(b).
- `docs/guides/BUILD_GUIDE.md`: how to change the fork (branch, tag, new
  rev) and how to rebase it at an fltk-sys bump, starting from the
  pristine unpacked `.crate`, not from a cargo registry copy.

## Out of scope

- The Rust hook, `unicode-bidi` and any right-to-left drawing: T0226.
- Sending the patch upstream.

## How to test

```bash
scripts/linux-container.sh -- nix develop -c cargo test --test third_party_notices   # macOS host
nix develop -c cargo test --test third_party_notices                                 # Linux host
```

- Before: the new test on `Cargo.lock`'s `fltk-sys` source fails, the
  source is crates.io. After: it passes.
- `compare.sh`, `master` against the branch, light and dark:
  `ltr-unchanged.sh`, `rtl-today.sh` and `rtl-today-sans-arabic.sh`.
  Every pair is identical (`magick compare -metric AE` gives 0).
- `cargo build` in a fresh clone with an empty cargo home finds the pinned
  commit.

## Acceptance criteria

- [ ] `master` builds on the pinned fork on Linux x64 and arm64, Windows
      and macOS (CI), and the release builds do too.
- [ ] No pixel changes in the three scenarios above.
- [ ] The notices name the fork; the modified FLTK files carry the notice.
- [ ] The guide's recipe was followed once, for this ticket's own fork
      commit.
- [ ] `scripts/gates.sh` green, zero warnings; CI green on every platform.

## Affected files

- `Cargo.toml`, `Cargo.lock`
- `THIRD-PARTY-NOTICES.md`, `scripts/gen-notices.sh`,
  `tests/third_party_notices.rs`
- `docs/guides/BUILD_GUIDE.md`
- The fork: headers in the three FLTK files, README

## Notes

- Size: S (S up to a day, M 2–4 days, L 1–2 weeks).
- T0224 listed `unicode-bidi` here. It moves to T0226, with the code that
  uses it.
- The spike pins `40312b76ed4719a05035a5349d77870968dc5e3b`; this ticket
  pins a newer commit, with the licence headers.
