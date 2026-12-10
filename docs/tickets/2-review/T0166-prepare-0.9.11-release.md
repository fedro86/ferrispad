---
id: T0166
title: Prepare the 0.9.11 stable release
status: review          # todo | review | done
created: 2026-12-10
severity: ~
area: process
release: 0.9.11
depends-on: []
issue: ~
---

## Goal

Ship 0.9.11 as a **stable** release: the GitHub release (not a
pre-release), the updater's stable channel, the website (which reads the
latest tag), FlatPark and, for the first time, an `.msix` for the Microsoft
Store (T0159). This ticket prepares what the tag needs on `master`: the
changelog entry, the version, and the start page's changelog card.

## In scope

- `CHANGELOG.md`: a `## [0.9.11] - <release date>` section above
  `## [0.9.11-rc.2]`, in the style of `## [0.9.10]`:
  - a one-paragraph summary of the release under the heading, plain and
    without marketing words;
  - then Added / Changed / Fixed (and Note if needed), collecting everything
    a 0.9.10 user gets: the rc.1 and rc.2 entries, merged and de-duplicated
    (an item fixed again after rc.1 is described once, in its final form),
    plus the user-visible changes in `git log 0.9.11-rc.2..origin/master`:
    - the tab bar's rounded corners on Windows (T0157);
    - the Microsoft Store package, and updates left to the Store when
      FerrisPad runs from it (T0158, T0159). Word it so it stays true even
      if the Store listing isn't live on release day;
    - the start page and Help link to star FerrisPad on GitHub (T0160);
    - the update boxes in Settings shown greyed and unchecked when the
      Store or Flatpak delivers updates (T0161);
    - dialog text that no longer gets cut off: About, File Too Large and the
      community install review (T0162);
    - long file names shortened with "…" in File Too Large and Loading File
      (T0164).
  - Process, CI and test-only tickets (T0163 and the like) are left out.
  - The rc sections stay below, unchanged, as they did for 0.9.10.
- Version `0.9.11` in `Cargo.toml`, `Cargo.lock` and
  `scripts/build-releases.sh`, through `scripts/bump-version.sh 0.9.11 -y`.
  Its commit lands on this ticket branch, not on `master`.
- The start page's changelog card shows the newest 0.9.11 entries, the same
  count as before, each fitting inside the card (a shot via new-pr).

## Out of scope

- More release sections. The orchestrator adds them to this branch before
  it lands, and the summary paragraph may be extended then.
- `SECURITY.md` (the orchestrator).
- Creating and pushing the tag, the Partner Center upload, FlatPark, and
  closing issues such as #221. The orchestrator and the user do these after
  this ticket lands.

## How to test

- `scripts/gates.sh` is green (the changelog and version tests included).
- `awk '/^## \[0.9.11\]/{f=1;next} /^## \[/{f=0} f' CHANGELOG.md` prints
  the section that `release.yml` will publish as the release notes. Read it
  as a 0.9.10 user would: every item is something they can see, each said
  once.
- `grep -n '0.9.11' Cargo.toml scripts/build-releases.sh` shows `0.9.11`
  with no `-rc`.
- The start page shot (light and dark) shows the card with 0.9.11's
  entries, none cut off.

## Acceptance criteria

- [x] `## [0.9.11]` section with a summary paragraph and Added / Changed /
      Fixed, covering rc.1, rc.2 and T0157–T0164's user-visible changes,
      each item once.
- [x] Version 0.9.11 everywhere `bump-version.sh` sets it.
- [x] Start page card shot, light and dark, with nothing cut off.
- [x] `scripts/gates.sh` is green.

## What was done (2026-12-10)

Local only, on `ticket/T0166` in `ferrispad-wt/T0166`. The branch has no
upstream and is not pushed. No issue or PR yet: the orchestrator decides
when it goes out. `issue:` stays `~` until then.

- `CHANGELOG.md` `## [0.9.11] - 2026-12-10` (8609d3c), above
  `## [0.9.11-rc.2]`. The rc sections below are unchanged.
  - **The summary paragraph:** files open in the running window, recent
    files, PowerShell, the redesigned tab bar and its text size, and the
    Microsoft Store package. Fixed: dialog text, unsaved text between two
    windows, and the status bar crash.
  - **Added (7):**
    - Files Open in the Running Window and Finder on macOS (rc.2);
    - Recent Files (rc.1);
    - PowerShell Highlighting (rc.2);
    - Microsoft Store Package (T0158, T0159). It is worded "is also built
      as an MSIX package for the Microsoft Store", so it holds whether or
      not the listing is live;
    - Star on GitHub (T0160);
    - Third-Party Licenses (rc.2).
  - **Changed (7):**
    - Tab Bar, Start Page, File Tree and Large Files (rc.1);
    - Tab Bar Text Size and Unsaved-Changes Dot (rc.2);
    - Update Settings in the Flatpak and the Store (T0161, with T0158's
      greyed boxes). In 0.9.10 the Flatpak's two update boxes could be
      changed but had no effect (checked at tag 0.9.10: the settings
      dialog had no Flatpak case).
  - **Fixed (16):** all of rc.1's and rc.2's fixes, plus:
    - Long File Names (T0164);
    - Dialog Text: rc.1's "Dialog Labels" in its final form, with T0162's
      About text, File Too Large message and community plugin install
      warnings;
    - Tab Bar Corners on Windows: rc.2's pale dots (T0153) and T0157's
      roundness, described once.
  - Left out: T0163 (skill), and the process, CI and test-only commits.
  - Count check: rc.1 has 12 items and rc.2 has 14, and 4 more are new
    since rc.2. Two pairs merged into single items, so the section has
    30 items (7 + 7 + 16). Every one of the 30 source items is in it.
- Start page card (`CHANGELOG_ENTRIES`), same count of six:
  "Files open in one window", "File → Open Recent", "New compact tab
  bar", "Tab bar text size setting", "PowerShell highlighting", "Microsoft
  Store package". "Responsive start page" gave way to the Store package.
- `scripts/bump-version.sh 0.9.11 -y` (9f849ab, the script's own commit):
  `Cargo.toml` and `scripts/build-releases.sh`. The gates' build updated
  `Cargo.lock` (60640c1).
- Seen in the app: `compare.sh` on `start-page.sh`, tag 0.9.11-rc.2 vs the
  branch, light and dark, at font 16 and 18. The page shows `v0.9.11`, and
  the six lines fit inside the card.
- `scripts/gates.sh` is green on 9f849ab's tree with `Cargo.lock`. The
  pre-commit hook ran the gates on 8609d3c and 60640c1. The script's own
  commit skips the hook, and 60640c1 is its tree plus `Cargo.lock`.

## Affected files

- `CHANGELOG.md`
- `Cargo.toml`, `Cargo.lock`, `scripts/build-releases.sh`
  (`bump-version.sh`)
- The start page's changelog card data, if it is not read from
  `CHANGELOG.md`.

## Notes

- Models: T0151 (0.9.11-rc.2 prep) and the `## [0.9.10]` entry.
- This ticket lands last before the tag. The orchestrator decides when
  its branch is pushed.
