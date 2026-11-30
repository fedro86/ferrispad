---
id: T0151
title: Prepare the 0.9.11-rc.2 release candidate
status: todo            # todo | review | done
created: 2026-11-30
severity: ~
area: process
release: 0.9.11
depends-on: [T0136]
issue: ~
---

## Goal

Ship what has landed on `master` since 0.9.11-rc.1 as the **pre-release**
0.9.11-rc.2, for testers only: the GitHub pre-release and the updater's
beta channel. Stable users, the website and FlatPark stay on 0.9.10.
The reporters of #268 (single instance) and #269 (PowerShell) are told
they can try it.

## In scope

- `CHANGELOG.md`: a `## [0.9.11-rc.2]` section (Added / Changed / Fixed),
  in the style of the rc.1 section: plain, user-facing sentences and no
  marketing words. `release.yml` extracts the release notes from it. The
  entries now under `## [Unreleased]` (T0148, T0147, and any others) move
  into it, and `[Unreleased]` is removed.
- What goes in: the user-visible changes in
  `git log 0.9.11-rc.1..origin/master`, plus T0136 when it lands. For
  example:
  - PowerShell highlighting (T0132);
  - the third-party license notices: the About button and `--licenses`
    (T0133);
  - files open in the running window on Linux, macOS and Windows (T0134,
    T0136), the setting that turns it off (T0135), and Finder opens on
    macOS (T0137, T0139);
  - with tabs off, New and Open ask before discarding (T0138);
  - live resize (T0142), the window's minimum size (T0143, T0146), and
    the window opening at its saved size (T0150: say nothing if the bug
    never shipped, since T0143 came after rc.1);
  - settings.json kept when unreadable (T0144), and font sizes that can be
    typed digit by digit (T0145);
  - the tab bar text size setting (T0147);
  - the Windows build starting with no Visual C++ runtime (T0148).
  Process, CI and test-only tickets (T0140, T0141) are left out.
- Version `0.9.11-rc.2` in `Cargo.toml`, `Cargo.lock` and
  `scripts/build-releases.sh`, through `scripts/bump-version.sh` (its
  commit lands on this ticket branch, not on `master`).
- Start-page changelog card: the newest entries on top, the same count as
  rc.1, each fitting inside the card.

## Out of scope

- Creating and pushing the tag. The orchestrator does that after this
  ticket lands on `master`, with the user's consent.
- The comments on #268 and #269 (the orchestrator, after the tag).
- The stable 0.9.11 release.

## Where the RC must not appear

The same channels as T0131. Re-check each one before tagging:

| Channel | Expected for an `-rc` tag |
|---|---|
| GitHub Release | pre-release |
| `flatpark` job | skipped |
| updater, stable channel (`/releases/latest`) | ignored |
| updater, beta channel (`/releases`) | offered |
| ferrispad.com (`/releases/latest`) | stays on 0.9.10 |

## How to test

1. `awk '/^## \[0.9.11-rc.2\]/{f=1;next} /^## \[/{f=0} f' CHANGELOG.md`
   prints the section. This is release.yml's extraction.
2. compare.sh with the start-page scenario: the start page shows
   `v0.9.11-rc.2` and the new entries without clipping, light and dark.
3. `scripts/gates.sh` green.
4. After the tag:
   - the GitHub Release `0.9.11-rc.2` is a pre-release with all assets and
     `.sig` files;
   - the Windows exe starts on winvm's clean base (T0148);
   - the `flatpark` job is skipped;
   - `/releases/latest` still prints `0.9.10`.

## Acceptance criteria

- [ ] The rc.2 section lists every user-visible change since rc.1, in
      plain words.
- [ ] `[Unreleased]` is gone; the version reads 0.9.11-rc.2 everywhere.
- [ ] `cargo test`, `cargo clippy --all-targets --all-features`, and
      `cargo fmt --check` all pass with zero warnings.

## Affected files

- `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`, `scripts/build-releases.sh`,
  `README.md` (if bump-version touches it).

## Notes

- The user, 2026-11-29: "aspettiamo anche T0135 e T0143 per la rc.2" (both
  landed), and #268's comment needs T0136 in rc.2.
