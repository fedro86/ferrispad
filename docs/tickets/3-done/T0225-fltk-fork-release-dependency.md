---
id: T0225
title: Build FerrisPad on its own fork of fltk-sys, with nothing changed on screen
status: done          # todo | review | done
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
FERRISPAD_GATES_CMD='nix develop -c cargo test --test third_party_notices' scripts/gates.sh   # Linux host
```

- Before: the new test on `Cargo.lock`'s `fltk-sys` source fails, the
  source is crates.io. After: it passes.
- `compare.sh`, `master` against the branch, light and dark:
  `ltr-unchanged.sh`, `rtl-today.sh` and `rtl-today-sans-arabic.sh`.
  Every pair is identical (`magick compare -metric AE` gives 0), except
  that a pair can differ, light or dark, in the editor frame's four
  rounded corners, where `master` also differs from itself (see
  *Measurements*).
- `cargo build` in a fresh clone with an empty cargo home finds the pinned
  commit.

## Acceptance criteria

- [x] `master` builds on the pinned fork on Linux x64 and arm64, Windows
      and macOS (CI), and the release builds do too.
- [x] No pixel changes in the three scenarios above (the frame corners'
      own variation on `master` aside, see *Measurements*).
- [x] The notices name the fork; the modified FLTK files carry the notice.
- [x] The guide's recipe was followed once, for this ticket's own fork
      commit.
- [x] `scripts/gates.sh` green, zero warnings; CI green on every platform.

## Affected files

- `Cargo.toml`, `Cargo.lock`
- `THIRD-PARTY-NOTICES.md`, `scripts/gen-notices.sh`,
  `scripts/notices/components.md`, `tests/third_party_notices.rs`
- `docs/guides/BUILD_GUIDE.md`
- `tests/support/draw_timing.rs` (one comment)
- The fork: headers in four FLTK files (`Fl_win32.cxx` too), README

## What was done

**The fork.** Commit `2fbcb1cac5be77821e50f04f7efeb40dff222265`, on the new
branch `T0225-licence-notices` (from `main`, `7141dc8`), tag
`1.5.24-ferrispad.1`. It changes comments and the README only. The bidi
code in it is the spike's; nothing in FerrisPad installs its hook.

**The licence.** What the fork's `fltk-sys/cfltk/fltk/COPYING` asks:

- FLTK's exception 3: "If you link the application or widget to a modified
  version of FLTK, then the changes to FLTK must be provided under the
  terms of the LGPL in sections 1, 2, and 4."
- LGPL 2, section 2(b): "You must cause the files modified to carry
  prominent notices stating that you changed the files and the date of any
  change."

So each changed FLTK file says at its top that it is changed, by whom, on
which date (2026-12-20), what changes, and where the source is. **Four
files, not three:** the fork also carries `src/Fl_win32.cxx` with
fltk-sys's own `cfltk/fltk.patch` applied, so that file is changed too.
The notices (`scripts/notices/components.md`) name the fork, the tag, the
commit and the four files.

**`Fl_win32.cxx` has to stay patched in the fork.** fltk-sys's build
script runs `git apply ../fltk.patch` in `cfltk/fltk` on Windows. Checked
with the pristine crate: outside a git repository the patch applies;
inside one, where cargo puts a git dependency, git says "Skipped patch
'src/Fl_win32.cxx'", exits 0 and changes nothing. With the crate's own
file in the fork, Windows builds would lose the patch in silence. The
fork's first commit already had it applied; its README gave the wrong
reason, now corrected, and the guide has it as a rule.

**The test.** `fltk_sys_comes_from_the_pinned_fork` in
`tests/third_party_notices.rs`: exactly one `fltk-sys` in `Cargo.lock`,
from the fork's URL, at a full 40-character `rev`, and the notices name
that commit. Red before the pin:

```
Cargo.lock takes fltk-sys from ["\"registry+https://github.com/rust-lang/crates.io-index\""], not from "git+https://github.com/fedro86/fltk-sys-ferrispad?rev=<full commit>
test result: FAILED. 5 passed; 1 failed
```

**The guide.** `BUILD_GUIDE.md`, *The FLTK fork*: the rules, *Change the
fork* (followed for this commit) and *Move the fork to a new fltk-sys*.
The second was run up to its cherry-pick as a dry run with 1.5.24 itself,
from the `.crate` (sha256 `1c4875e0…`, as crates.io's index says): no
conflict, and the result is the pinned tree plus the 13 `Makefile`s the
fork's first commit lacks (the build reads none of them).

## Measurements

- **Gates:** 1313 passed, 0 failed, 5 ignored, no warning.
- **Screenshots:** `compare.sh`, `master` `463c7bff` against `c543b762`,
  font 18: 38 pairs. 34 give AE 0. Four, in this run all light
  (`ltr-cursor-cjk`, and `cursor-ar-3`, `cursor-ar-end`, `select-ar-word`
  of `rtl-today-sans-arabic`), differ in 10 to 14 pixels, all in the four
  rounded corners of the editor's frame. With those corners masked, all
  38 give AE 0.
- **The corners are not this change, and not the light theme's alone:** in
  the review, two `master` runs differed from each other in dark too
  (`cursor-ar-3-dark`, `cursor-ar-end-dark`: the same corner pixels, very
  small values). In light, `master` shot again several times
  differs from itself in the same four shots and pixels, with values that
  vary with the machine's load. The likely cause is the number of full
  redraws before the shot, each blending the frame's soft corner over
  itself (not traced further). With those extra `master` runs, each of
  the 82 branch shots taken has a `master` shot with AE 0 over the whole
  picture.
- **Fresh clone, empty `CARGO_HOME`:** `cargo build --locked` fetched
  `2fbcb1ca` and finished in 2 min 31 s.
- **Release builds:** `release.yml`, run by hand on the branch at
  `c543b762` (run 52131299515: it builds, and signs and publishes
  nothing), is green for Linux amd64 and arm64, Windows x64 and arm64,
  and macOS universal.
- **Not measured:** binary size and drawing time (T0224 has them for the
  hook installed). With no hook, Up/Down also look up the end of the
  cursor's visual line, which stock FLTK does not do; T0226 reworks that
  code. The review timed it, word wrap off: the first Up after a click takes
  16 ms on a 1 MB line and about 0.2 s on a 10 MB line (stock: under
  0.1 ms). With word wrap on, a 1 MB line stays under 0.1 ms.

## Review (PR #467, at `eb319f72`)

One blocking point, in the guide: trying an uncommitted change through a
path patch loses it at the first Windows build, because fltk-sys's build
script ends with `git reset --hard` in the clone. The guide now says to
commit there first, and why. It also names the address the fork's commits
use, and this ticket and the page say that the frame corners vary in both
themes. The fork and the pin did not change.

## Notes

- Size: S (S up to a day, M 2–4 days, L 1–2 weeks).
- T0224 listed `unicode-bidi` here. It moves to T0226, with the code that
  uses it.
- The spike pins `40312b76ed4719a05035a5349d77870968dc5e3b`; this ticket
  pins a newer commit, with the licence headers.

## Approved (2026-12-28)

The user approved the PR and its merge.
