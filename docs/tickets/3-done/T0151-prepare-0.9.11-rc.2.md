---
id: T0151
title: Prepare the 0.9.11-rc.2 release candidate
status: done            # todo | review | done
created: 2026-11-30
severity: ~
area: process
release: 0.9.11
depends-on: [T0136, T0149, T0153, T0154, T0156]
issue: 304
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

## What was done (2026-11-30)

- `CHANGELOG.md` `## [0.9.11-rc.2] - 2026-11-30` (e0ef74c). It opens with
  rc.1's one-line pre-release note. It has these sections:
  - **Added:** Files Open in the Running Window, Linux, macOS and
    Windows (T0134, T0136, with T0135's setting in the same entry);
    Finder on macOS (T0137, T0139); PowerShell Highlighting (T0132);
    Third-Party Licenses (T0133);
  - **Changed:** Tab Bar Text Size (T0147, moved from `[Unreleased]`);
    Unsaved-Changes Dot (T0154);
  - **Fixed:**
    - Windows Without the Visual C++ Runtime (T0148, moved from
      `[Unreleased]`);
    - Window Minimum Size (T0143, T0146);
    - Live Resize (T0142);
    - Unsaved Text With Tabs Off (T0138);
    - Unreadable Settings (T0144);
    - Typing a Font Size (T0145);
    - Ctrl+Tab While Typing (T0156);
    - Tab Bar Corners on Windows (T0153).
  `[Unreleased]` is gone.
- Left out:
  - T0150: its bug came with T0143, after rc.1, and never shipped;
  - process, CI and test-only tickets: T0140, T0141, T0152 and T0155
    (winvm), T0149 (the Windows CI job's clippy).
- T0136 (#276) landed as f48b8e5. Master was merged here (cabe89c), and
  the Added entry now says "Linux, macOS and Windows", with the
  "where the desktop allows it" and Wayland caveat kept. Checked against
  `git log 0.9.11-rc.1..origin/master` at f48b8e5: every user-facing
  ticket has its entry.
- The rest of rc.2 (2026-12-01): master 37a0076 merged here, with T0149
  (#311), T0153 (#309), T0156 (#316) and T0154 (#313). T0153 and T0156
  go under Fixed and T0154 under Changed. The start page's six lines stay:
  the count is unchanged.
- Start page: the six changelog lines are now
  - "Files open in one window"
  - "Tab bar text size setting"
  - "PowerShell highlighting"
  - "New compact tab bar"
  - "File → Open Recent"
  - "Responsive start page"

  The three rc.2 highlights are on top, the three newest rc.1 lines stay,
  and the count is unchanged.
- `scripts/bump-version.sh -y 0.9.11-rc.2`, committed by the script
  (0273ab5): `Cargo.toml` and `scripts/build-releases.sh`. README uses
  `<version>` placeholders, so the script changed nothing there. A build
  updated `Cargo.lock`'s `FerrisPad` entry (56a1a36).
- Seen in the app: `compare.sh` on `start-page.sh`, tag 0.9.11-rc.1 vs the
  branch, light and dark, at font 16 and 18. The page shows
  `v0.9.11-rc.2`, and every line fits inside the card with room to spare.
- release.yml's `awk` extraction prints the section.
- Gates green through the pre-commit hook on e0ef74c and 56a1a36. The
  script's own commit (0273ab5) skips the hook; 56a1a36 is its tree plus
  `Cargo.lock`, so the gates cover it.

## Affected files

- `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`, `scripts/build-releases.sh`,
  `README.md` (if bump-version touches it).

## Notes

- The user, 2026-11-29: "aspettiamo anche T0135 e T0143 per la rc.2" (both
  landed), and #268's comment needs T0136 in rc.2.
- The user, 2026-11-30: rc.2 waits for T0149, T0153 and T0154 too, and
  then for T0156 (both relayed by ferrispad-03).

## Review

- ferrispad-90 approved the branch at 3452eae, and again at 75fb776 after
  master 37a0076 was merged in and the T0153, T0154 and T0156 entries were
  added. CI green on 75fb776.

## User verification

- 2026-12-01: the user verified the PR ("ok 305") and gave consent for the
  `0.9.11-rc.2` tag.
