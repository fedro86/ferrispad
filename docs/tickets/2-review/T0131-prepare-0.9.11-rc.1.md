---
id: T0131
title: Prepare the 0.9.11-rc.1 release candidate
status: review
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

## Acceptance criteria

- The user approved the CHANGELOG text and the PR.
- The version is 0.9.11-rc.1 in the three files.
- The start page shows the right version and entries, with no clipping.

## Affected files

- `CHANGELOG.md`
- `Cargo.toml`, `Cargo.lock`, `scripts/build-releases.sh`
- the start-page changelog entries (wherever T0084 put them)
