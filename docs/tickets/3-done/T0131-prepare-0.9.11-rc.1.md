---
id: T0131
title: Prepare the 0.9.11-rc.1 release candidate
status: done
created: 2026-11-29
severity: ~
area: process
release: 0.9.11
depends-on: [T0130]
issue: 265
---

## Goal

Ship what has landed on `master` since 0.9.10 as the **pre-release**
0.9.11-rc.1, for testers only: the GitHub pre-release and the updater's
beta channel. Stable users, the website and FlatPark stay on 0.9.10.

## In scope

- `CHANGELOG.md`: a `## [0.9.11-rc.1]` section (Added / Changed / Fixed),
  in the style of the 0.9.10 sections: plain, user-facing sentences and no
  marketing words. `release.yml` extracts the release notes from it.
- What goes in: the user-visible changes on `master` since the `0.9.10` tag
  (`git log 0.9.10..origin/master`), including T0130. For example:
  - the new tab bar, with working hover (T0127);
  - recent files (T0116);
  - the responsive start page (T0108);
  - session fixes: the right active tab (T0128), no lost text with two
    windows (T0101);
  - the Markdown preview inside the Flatpak (T0119);
  - the tree's selected row, git colours and expander icons (T0104, T0109,
    T0126);
  - dialog label sizing (T0110);
  - unique tab labels (T0112);
  - the status-bar crash on long non-ASCII paths (T0124);
  - restyle repaint (T0095);
  - the group names in the tab menu (T0130).
  Process, CI and test-only tickets are left out, or kept to one line
  if they change something for users.
- 0.9.10's "Known Issue, Unsaved Text After Closing One of Two Windows" is
  resolved by T0101: say so under Fixed.
- Version `0.9.11-rc.1` in `Cargo.toml`, `Cargo.lock` and
  `scripts/build-releases.sh`, through `scripts/bump-version.sh` (its
  commit lands on this ticket branch, not on `master`).
- Start-page changelog card: the newest entries on top, the same count as
  today, each fitting inside the card.

## Out of scope

- Creating and pushing the tag. The orchestrator does that after this
  ticket lands on `master`, with the user's consent.
- The stable 0.9.11 release, its FlatPark description update and the
  closing of feature issues.

## Where the RC must not appear

The same channels as T0084. Re-check each one before tagging:

| Channel | Expected for an `-rc` tag |
|---|---|
| GitHub Release | pre-release |
| `flatpark` job | skipped |
| updater, stable channel (`/releases/latest`) | ignored |
| updater, beta channel (`/releases`) | offered |
| ferrispad.com (`/releases/latest`) | stays on 0.9.10 |

## How to test

1. `awk '/^## \[0.9.11-rc.1\]/{f=1;next} /^## \[/{f=0} f' CHANGELOG.md`
   prints the section. This is release.yml's extraction.
2. compare.sh with the start-page scenario: the start page shows
   `v0.9.11-rc.1` and the new entries without clipping, light and dark.
3. `scripts/gates.sh` green.
4. After the tag:
   - the GitHub Release `0.9.11-rc.1` is a pre-release with all assets and
     `.sig` files;
   - the `flatpark` job is skipped;
   - `/releases/latest` still prints `0.9.10`.

## What was done (2026-11-29)

- `CHANGELOG.md` `## [0.9.11-rc.1] - 2026-11-29`. It opens with the same
  one-line pre-release note as 0.9.10-rc.1. It has these sections:
  - **Added:** Recent Files (T0116);
  - **Changed:**
    - Tab Bar (T0127);
    - Start Page (T0108);
    - File Tree (T0104, T0109, T0126);
    - Large Files (T0095, with the instruction counts T0095 measured:
      −39 % per key on `min8.js`, −45 % to open `multi8.js`);
  - **Fixed:**
    - Unsaved Text With Two Windows (T0101; it says that 0.9.10's known
      issue is resolved);
    - Active Tab After Restore (T0128);
    - Markdown Preview in Flatpak (T0119);
    - Status Bar Crash (T0124);
    - Tab Labels (T0112);
    - Dialog Labels (T0110);
    - Tab Group Names (T0130).
- Left out: process, CI, docs and test-only tickets (T0073, T0106, T0111,
  T0115, T0117, T0118, T0120–T0123, T0125, T0129).
- The T0130 line was written from its ticket's goal, before T0130's PR
  existed. Master 76b8d8c (T0130, #267) was merged in as 516b156, with no
  conflicts. The line was re-checked against what landed: names show as
  typed, `/`, `&` and a leading `_` included. It is unchanged. Gates on
  516b156: lib 732 passed (1 ignored), saved in
  `ferrispad-wt/T0131.saved/gates-T0131-merge.txt`.
- `scripts/bump-version.sh -y 0.9.11-rc.1`, committed by the script
  (3d25920): `Cargo.toml` and `scripts/build-releases.sh`. README uses
  `<version>` placeholders, so the script changes nothing there. A build
  updated `Cargo.lock`'s `FerrisPad` entry (827e33c).
- Start page: the six changelog lines are now
  - "New compact tab bar"
  - "File → Open Recent"
  - "Responsive start page"
  - "Markdown preview in Flatpak"
  - "Session restore fixes"
  - "Readable file tree colors"
  
  They replace the six 0.9.10 lines; the count stays the same.
- Seen in the app: `compare.sh` on `start-page.sh`, tag 0.9.10 vs the
  branch, light and dark, at font 16 and 18
  (`ferrispad-wt/uitest-T0131/start*`). The page shows `v0.9.11-rc.1`, and
  every line fits inside the card with room to spare.
- `awk` extraction (release.yml's) prints the section.
- Gates green, saved in `ferrispad-wt/T0131.saved/gates-T0131.txt`: lib
  729 passed (1 ignored), every integration binary ok.

## Acceptance criteria

- The user approved the CHANGELOG text and the PR.
- The version is 0.9.11-rc.1 in the three files.
- The start page shows the right version and entries, with no clipping.

## Affected files

- `CHANGELOG.md`
- `Cargo.toml`, `Cargo.lock`, `scripts/build-releases.sh`
- the start-page changelog entries (wherever T0084 put them)

## User verification

The user approved PR #266 on 2026-11-29 ("ok, poi puoi procedere anche
con 266"), relayed by the orchestrator (ferrispad-03). The approval covers
the CHANGELOG text as the page quotes it. The Tab Group Names line stayed
as approved: the orchestrator chose not to add a sentence about groups
with the same name for rc.1, and keeps it for the stable 0.9.11 section.

The reviewer (ferrispad-90):
- approved 7b03b70 after one text trim (7bc5586);
- approved the master merge 516b156.

The tag `0.9.11-rc.1` and the checks of "Where the RC must not appear"
follow after the merge; they are the orchestrator's.

This commit only moves the ticket and updates the page.
