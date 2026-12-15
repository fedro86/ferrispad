---
id: T0203
title: Plan the next release as 1.0.0 in the tickets and PR pages
status: review
created: 2026-12-14
severity: ~
area: process
release: 1.0.0
depends-on: [T0202]
issue: 416
---

## Goal

The release after 0.9.11 will be **1.0.0** (the user's decision, 2026-12-14),
not 0.9.12. The tickets planned for it and their PR presentation pages still
say 0.9.12, so `new-pr`'s `page_dir.sh` puts new pages in the wrong folder
and the release's history is split across two names.

## In scope

- `git mv docs/pr/0.9.12 docs/pr/1.0.0` (every `PR-*.html` in it), and fix
  any link to those pages that names the folder (`grep -rn "pr/0.9.12"`).
- Every ticket whose front matter says `release: 0.9.12` (in `1-todo/`,
  `2-review/`, `3-done/`) says `release: 1.0.0`. Only that field: body text
  that mentions 0.9.12 as history stays.
- Any doc or skill that names `0.9.12` as the current release folder
  (`docs/pr/README.md`, `.agents/skills/new-pr/`, `docs/tickets/README.md`):
  1.0.0. Check with `grep -rn "0\.9\.12" docs/pr docs/tickets .agents`.

## Out of scope

- The crate version (`Cargo.toml` 0.9.11): `scripts/bump-version.sh 1.0.0`
  at release time, with the CHANGELOG.
- `0.9.12` that is not FerrisPad's release: crate versions in `Cargo.lock`
  and `THIRD-PARTY-NOTICES.md` (memmap2, parking_lot_core), and the version
  string in `tests/msix_manifest.rs`, a test input.
- The user's gitignored `docs/internal/pr/0.9.12/` copies: the coordinator
  moves them on the main checkout.
- Any public announcement of 1.0.

## How to test

1. `grep -rn "^release: 0\.9\.12" docs/tickets` prints nothing;
   `grep -rln "^release: 1\.0\.0" docs/tickets | wc -l` equals the number of
   tickets that said 0.9.12 before (record both counts).
2. `ls docs/pr/0.9.12` fails; `ls docs/pr/1.0.0` lists the same files as
   before (record the count).
3. `.agents/skills/new-pr/page_dir.sh docs/tickets/3-done/T0201-check-harness-links.md`
   prints `docs/pr/1.0.0` (or what the script prints for that release).
4. Open two moved pages in a browser from the new folder: their images
   and links still resolve (they are self-contained; check nothing points
   at `../0.9.12/`).
5. `scripts/gates.sh` green (the harness links check and cargo; no Rust
   changes expected).

## Acceptance criteria

- [x] No ticket says `release: 0.9.12`; the PR pages are in `docs/pr/1.0.0/`.
- [x] Nothing in docs or skills points at `docs/pr/0.9.12/`.
- [x] Crate versions, the msix test input and history text are unchanged.
- [x] `scripts/gates.sh` green.

## Affected files

- `docs/pr/0.9.12/` → `docs/pr/1.0.0/`: 21 pages, next to #415's page,
  which T0202 had already put in `docs/pr/1.0.0/`.
- `docs/tickets/3-done/T*.md` with `release: 0.9.12`: 21 tickets
  (T0165, T0182–T0201).
- Paths that named the old folder: `docs/pr/1.0.0/PR-384-…`, `PR-403-…`,
  `PR-411-…` and `docs/tickets/3-done/T0188-screenshots-folder.md`.
- `docs/pr/README.md`, `docs/tickets/README.md` and `.agents/skills/new-pr/`
  did not name 0.9.12: unchanged.

## Notes

- Lands after T0202 (PR #415), which already puts its own page in
  `docs/pr/1.0.0/`, to avoid moving a page under an open PR.
- No visible change in the app: the PR page says "No visible change".

## What was done

- Each page moved with its own `git mv docs/pr/0.9.12/<page> docs/pr/1.0.0/`
  (the folder already existed with #415's page). `docs/pr/0.9.12/` is gone.
- The `release:` field of the 21 tickets that said `0.9.12` (all in
  `3-done/`) now says `1.0.0`; only that front-matter line changed.
- Four paths that named the moved folder now name `1.0.0`:
  - `PR-403-new-pr-shots-on-macos.html`: the two `visual_check.sh
    docs/pr/0.9.12/PR-403-…` recipe lines, which would no longer run;
  - `PR-384-screenshots-folder.html` and `T0188-screenshots-folder.md`: the
    example path `docs/pr/0.9.12/PR-380-…`;
  - `PR-411-winvm-arm64-virtio-gpu-screen.html`: the full-size shots in
    `docs/internal/pr/0.9.12/PR-411-shots/`, which the coordinator moves to
    `docs/internal/pr/1.0.0/` with the other copies.
- Left as they are, on purpose: every other `0.9.12` in ticket and page
  bodies (history: test bundles built as `0.9.12`, "before 0.9.12",
  `msix_test_version=0.9.12`), the example in
  `docs/pr/0.9.11/PR-247-pr-pages-by-release.html` (it uses 0.9.12 as a
  sample value), `Cargo.toml` (0.9.11), `Cargo.lock`,
  `THIRD-PARTY-NOTICES.md` and `tests/msix_manifest.rs`.

## Verification (2026-12-15)

1. `grep -rn "^release: 0\.9\.12" docs/tickets`: nothing (21 before).
   `grep -rln "^release: 1\.0\.0" docs/tickets | wc -l`: 23 = the 21 moved
   + T0202 + this ticket (1 before: T0202).
2. `ls docs/pr/0.9.12`: "No such file or directory". `ls docs/pr/1.0.0 | wc -l`:
   22 = the 21 moved pages + PR-415.
3. `.agents/skills/new-pr/page_dir.sh docs/tickets/3-done/T0201-check-harness-links.md`:
   `docs/pr/1.0.0`.
4. The pages are self-contained: every `src=`/`href=` in `docs/pr/1.0.0/*.html`
   is a `data:` URI, an `https:` link or an in-page `#anchor`
   (`grep -ohE '(src|href)="[^"#][^"]{0,60}' docs/pr/1.0.0/*.html | grep -v
   '^src="data:' | grep -v 'href="https\?:'` prints nothing), so nothing points
   at `../0.9.12/`. `git grep -n "0\.9\.12/" -- ':!docs/tickets/*/T0203-*'
   ':!docs/pr/1.0.0/PR-418-*'` lists only the PR-247 sample (this ticket and
   PR #418's page quote the old folder on purpose).
5. `scripts/gates.sh`: green.
