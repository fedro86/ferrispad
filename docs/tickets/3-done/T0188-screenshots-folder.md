---
id: T0188
title: Keep the screenshots together in assets/screenshots/
status: done
created: 2026-12-11
severity: ~
area: process
release: 0.9.12
depends-on: [T0184]
issue: 382
---

## Goal

FerrisPad's screenshots are spread over three places:
- `assets/` holds `screenshot-adv-1-{dark,light}.png`, byte-identical
  copies of the files in `docs/assets/screenshots/`, used nowhere;
- `docs/assets/screenshots/` holds those two again, plus
  `screenshot-{light,dark}.png`;
- `docs/assets/store/` holds the Microsoft Store shots (T0184).

T0184 also took two more themes of the Store shots, Solarized Light and
InspiredGitHub, which the user wants to keep. This ticket gathers the
screenshots in one folder, `assets/screenshots/`, without breaking a
published link.

## In scope

- Create `assets/screenshots/`, with this layout:

  ```
  assets/screenshots/
    app/     screenshot-adv-1-light.png, screenshot-adv-1-dark.png
    store/   README.md (from docs/assets/store/, paths updated)
      solarized-dark/   1-welcome.png 2-highlighting.png 3-tabs.png   (the Store set)
      solarized-light/  1-welcome.png 2-highlighting.png 3-tabs.png
      inspired-github/  1-welcome.png 2-highlighting.png 3-tabs.png
  ```

  Use `git mv` for the tracked files.
- Delete the duplicates `assets/screenshot-adv-1-{dark,light}.png`, and
  move `docs/assets/screenshots/screenshot-adv-1-*.png` and
  `docs/assets/store/` to their new places.
- The Solarized Light and InspiredGitHub sets come from T0184's candidates.
  They are in the main checkout at
  `docs/internal/T0184-store/candidates/{1-welcome,2-highlighting,3-tabs}-{SolarizedLight,InspiredGitHub}.png`,
  all 1920×1080. T0184's older `*-SolarizedDark.png` candidates are
  **not** kept: the Store set from `docs/assets/store/` replaces them.
- Update every reference to a moved file: `git grep` for each old path,
  for example in the store README recipe and T0184's scenario output note.
  The README says which set is the one uploaded to the Store.

## Out of scope

- `docs/assets/screenshots/screenshot-{light,dark}.png` **stay where they
  are**. The FlatPark metainfo of the published 0.9.11 links to them
  through `raw.githubusercontent.com/.../master/docs/assets/screenshots/...`,
  so moving them would remove FlatPark's screenshots until 0.9.12. A
  later ticket moves them after 0.9.12, with the metainfo pointing to the
  new path. The user chose this on 2026-12-11.
- `docs/assets/logo*.png` and `favicon.png` (used by `release.yml` and
  scripts) and `assets/crab-notepad-emoji-8bit.png` (README logo): they
  are not screenshots.
- `assets/videos/` stays as it is.
- New screenshots: no image is retaken or edited.

## How to test

No code change, so no unit test. The checks:

```bash
# 1. Layout: 3 sets of 3 PNGs, 1920x1080; 2 app shots
file assets/screenshots/store/*/*.png assets/screenshots/app/*.png
# 2. The Store set is byte-identical to the one T0184 landed
git diff --stat <T0184 squash>..HEAD -M -- docs/assets/store assets/screenshots   # renames only, 100%
# 3. No reference to a moved or deleted path is left
git grep -nE 'assets/screenshot-adv|docs/assets/store|docs/assets/screenshots/screenshot-adv' -- . ':!docs/pr' ':!docs/tickets/3-done'
#    expect: no output
# 4. The FlatPark links still resolve on the branch
grep -o 'docs/assets/screenshots/[a-z-]*\.png' packaging/flatpark/*/*.metainfo.xml | xargs ls
```

Then run `scripts/gates.sh` (the pre-commit hook does).

## Acceptance criteria

- [x] `assets/screenshots/` holds `app/` (2 files) and `store/` (README
      plus 3 sets of 3 shots); the Solarized Dark set is T0184's, unchanged.
- [x] `assets/screenshot-adv-1-*.png`, `docs/assets/store/` and
      `docs/assets/screenshots/screenshot-adv-1-*.png` are gone.
- [x] `docs/assets/screenshots/screenshot-{light,dark}.png` are unchanged.
- [x] Check 3 prints nothing; check 4 lists both files.
- [x] The gates pass.

## As built

- **The layout** is the one above. Every tracked file moved with `git mv`.
  The two `screenshot-adv-1-*.png` pairs were byte-identical (same md5),
  so git records the `assets/` pair as renamed to `app/` and the
  `docs/assets/screenshots/` pair as deleted. The result is the same: one
  copy, in `app/`.
- **The two kept sets** are T0184's candidates, copied unchanged from the
  main checkout's `docs/internal/T0184-store/candidates/`:
  `*-SolarizedLight.png` → `solarized-light/`, `*-InspiredGitHub.png` →
  `inspired-github/`.
- **A blemish in those two sets, left as is.** They were taken before
  T0184's scenario hid the pointer. Each of their six shots has a 1×17 px
  dark line at the right edge (x 1919, y 540–556): the tip of the parked
  pointer. The Solarized Dark set has none. This ticket retakes and edits
  nothing, so the line stays, and the store README says so. A new run of
  the scenario with `STORE_THEMES=light:SolarizedLight` (or
  `InspiredGitHub`) would give clean shots, but that is a winvm boot,
  which is the user's call.
- **References updated:**
  - `assets/screenshots/store/README.md`: a table of the three sets that
    names `solarized-dark/` as the one uploaded to the Store, the note
    above, the recipe's `cp` lines and the `file` check;
  - `docs/guides/RELEASE_PROCESS.md` §8: the path to upload;
  - `docs/pr/scenarios/README.md`: the scenario row's README path.

  Pages and tickets of merged PRs (`docs/pr/0.9.12/PR-380-…`,
  `docs/tickets/3-done/T0184-…`) keep the old paths: they record what was
  true when they landed.

## Verification (2026-12-11)

1. `file assets/screenshots/store/*/*.png assets/screenshots/app/*.png`:
   the nine store shots are `1920 x 1080`, the two app shots `1021 x 788`.
2. `git diff -M --summary d5b084d -- docs/assets assets` (d5b084d is
   T0184's squash):
   - the three Solarized Dark shots: `rename {docs/assets/store =>
     assets/screenshots/store/solarized-dark}/… (100%)`;
   - the two app shots: renames (100%);
   - the README: a rename (64%), edited;
   - the six new shots: created;
   - the `docs/assets/screenshots/screenshot-adv-1-*.png` pair: deleted.
3. Check 3 prints nothing (the ticket file itself, untracked when it ran,
   names those paths on purpose).
4. Check 4 lists `docs/assets/screenshots/screenshot-dark.png` and
   `screenshot-light.png`; `git ls-files docs/assets/screenshots` lists
   only those two.

## Affected files

- `assets/screenshots/**` (new)
- `assets/screenshot-adv-1-{dark,light}.png` (deleted)
- `docs/assets/screenshots/screenshot-adv-1-{dark,light}.png` (moved)
- `docs/assets/store/**` (moved)
- Any file that `git grep` finds naming the old paths.

## User verification

2026-12-11: the user approved PR #384 at `a86068b` ("ok 384"), keeping
the Solarized Light and InspiredGitHub sets as they are, with the 1×17 px
pointer line at the right edge (no retake). The reviewer (f5) approved the
same head: every PNG byte-identical to its source, no reference left to a
moved path, the FlatPark links still resolve; CI 4/4.

## Notes

- Raised by the user on 2026-12-11, when approving T0184 (#380): "save the
  three sets in assets/screenshots, reorganise the existing screenshots,
  check where they are used; drop the old Solarized Dark, keep the others".
- Follow-up after 0.9.12: move `screenshot-{light,dark}.png` too, and point
  the metainfo at a tag-pinned URL, so that a later move cannot break a
  published listing.
