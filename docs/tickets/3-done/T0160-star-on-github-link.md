---
id: T0160
title: The start page and the Help menu offer a link to star FerrisPad on GitHub
status: done            # todo | review | done
created: 2026-12-10
severity: ~
area: ui
release: 0.9.11
depends-on: []
issue: 328
---

## Goal

Give people who like FerrisPad an easy way to star the project on GitHub
(the user, 2026-12-10). It must keep the philosophy:

- no network traffic of its own;
- nothing shown that the user didn't ask for;
- no counting.

So it is a plain link. FerrisPad opens the repository page in the default
browser only when the link is clicked, as the start page's other links
(Wiki, "more...") already do with `open::that`.

## In scope

- **Start page.** A link "★ Star FerrisPad on GitHub", centred below the
  cards.
  - Its font, size and muted colour are those of the changelog card's
    "more..." link, and it turns bold on hover like the other
    `hoverable_item`s.
  - A click opens `https://github.com/fedro86/ferrispad` with
    `open::that`. The URL goes in a `const` next to `WIKI_FERRISPAD`.
  - This is the user's choice of placement, variant A of the mock in the
    main checkout's `docs/internal/mock/` (`star-A-light.png`,
    `star-A-hover-light.png`, `star-A-dark.png`).
- **Help menu.** A "Star FerrisPad on GitHub..." entry, after "Check for
  Updates...". It sends a new Message that opens the same URL.
- **Layout.** In the two-column and the one-column layout (T0114), the
  link fits with no clipping or overlap.
  - `min_page_height()` and the column-switch thresholds include its row,
    so a small window never cuts it off.
  - The start page's existing layout tests extend to the new row.
- **The star glyph.** The UI font (Noto Sans on the test host) has no
  U+2605, and the mock took it from another font.
  - Shoot the real app first. If FLTK draws a box or nothing, draw the
    star as a small filled shape in the link's colour.
  - If that doesn't look right next to the text, drop the star and keep
    the text. Say which way it went, with shots.

## Out of scope

- A live star count, or any badge fetched from a server. It would be a
  network request at every start.
- Starring from inside the app (GitHub login, OAuth).
- Reminders or pop-ups asking for a star, and any counting of starts.
- Changing the existing links or cards.

## How to test

1. **Shots** with the new-pr skill:
   ```bash
   .claude/skills/new-pr/compare.sh docs/pr/scenarios/start-page.sh \
       ~/Code/personal/ferrispad-wt/uitest-T0160/start
   ```
   Run it light and dark, at the default size and at the smallest window
   (the `min-window` scenarios), and at text sizes 13 and 20 if the start
   page follows them.
   - Expect the link centred below the cards, as in the mock, and the
     rest of the page identical to master's.
   - Also shoot the link in its hover state, and the Help menu open.
2. **The click.** Run a scenario that clicks the link and the Help entry.
   - Expect shoot.sh's stub log to show one `xdg-open` call (or the
     opener `open::that` uses) with
     `https://github.com/fedro86/ferrispad` for each click.
   - Expect no other network or opener call: shoot.sh's stubs log every
     call.
3. **Unit tests.** `nix develop -c cargo test start_page` is green,
   including the layout tests that cover the new row. Run it through
   `scripts/gates.sh`, which uses a private Xvfb.
4. **Windows.** In winvm (no network), click the link.
   - Expect the default-browser prompt or Edge to start, and no crash.
   - Shoot the start page at 100 %.
5. `scripts/gates.sh` green.

## Acceptance criteria

- [x] The start page shows the link as in mock A, light and dark, with no
      clipping in any layout (montages, the user's OK).
- [x] Help → "Star FerrisPad on GitHub..." opens the same URL.
- [x] Nothing reaches the network until the user clicks (shoot.sh stub
      log).
- [x] `scripts/gates.sh` green.

## As built

- **The star glyph:** the real app draws U+2605 (FLTK's font fallback
  finds it on the test host), so the star stays as text: no shape, no
  drop. Shot with `start-page.sh`.
- `src/ui/start_page.rs`:
  - `FERRISPAD_REPO`, next to the wiki URLs, and `STAR_LABEL`;
  - the row below the cards: a gap of `STAR_GAP` (14), then a centred
    `hoverable_item` `STAR_H` (25) tall, as wide as its label in bold
    (its hover look) plus the buttons' label padding, so hovering never
    clips it; a click runs `open::that(FERRISPAD_REPO)`;
  - `page_frame_h()`: the margins, the title block and the star row.
    The two- and one-column heights (`two_h`, `one_h`) are built from
    it, so the column switch and the scrollbar count the row.
    `min_page_height()` stays the title and the first button rows: below
    that, the page scrolls, and the star row scrolls with the cards.
  - test `start_page_layout_frame_holds_the_star_row`.
- Help → "Star FerrisPad on GitHub...", after "Check for Updates...":
  `Message::OpenStarPage`, routed with the Settings & Help messages in
  `main.rs`, handled in `dispatch.rs` (`handle_settings`) with
  `open::that(FERRISPAD_REPO)`.

## Verification

Outputs in `~/Code/personal/ferrispad-wt/T0160.saved/`, shots in
`~/Code/personal/ferrispad-wt/uitest-T0160/`.

- **Gates:** `scripts/gates.sh` green (`gates-3.log`), and the pre-commit
  hook again on `db04c48`.
- **Start page** (`compare.sh docs/pr/scenarios/star-link.sh`, light and
  dark, 1100x740): the link is centred below the cards, muted, and the
  star is drawn. On hover it turns bold, and the tooltip shows the URL,
  as with the other links. The rest of the page moves up by half the
  new row, which is how the page centres its content.
- **Help menu** (same scenario): "Star FerrisPad on GitHub..." is the
  last item, after "Check for Updates...".
- **Sizes** (`compare.sh docs/pr/scenarios/star-sizes.sh`):
  - one column at 600x900: the link below the changelog, whole;
  - 600x560, 1100x520 and 300x260, scrolled to the end: the link is the
    last row, whole, with no overlap.
  - At 600x900 the page now has a scroll bar where master's had none:
    the page is 39 px taller.
- **No network before a click.** The `start-page.sh`, `star-link.sh` and
  `star-sizes.sh` runs ended with exit 0, which shoot.sh gives only when
  no shim was called.
- **The clicks** (`shoot.sh … docs/pr/scenarios/star-click.sh`, which is
  expected to exit 1). The shim log (`star-click-shim.log`) has two
  rounds, one per click: `xdg-open`, `gio open`, `gnome-open`,
  `kde-open5 --`, `kde-open --`. Every one carries
  `https://github.com/fedro86/ferrispad` and nothing else. `open::that`
  tries the next opener because each shim fails.
- **Windows 11** (winvm, `docs/pr/scenarios/windows/star-link.sh`, CI's
  build of `db04c48`, artifact sha256 `267ec90a…`): the link is drawn
  below the cards at 100 %. The star is a glyph, not a box, but smaller
  than on Linux (Windows' fallback font). The hover makes it bold and
  shows the URL's tooltip. A click starts Edge on "github.com" (its
  first-run page, since the guest has no network), and FerrisPad stays
  up. Shots: `uitest-T0160/win1/`, `uitest-T0160/win2/`.
- **Text size:** the start page's sizes are fixed and don't follow the
  editor or tab-bar text sizes, so no other size was shot.

## Affected files

- `src/ui/start_page.rs` — the link row, the URL constant, the layout
  heights.
- `src/ui/menu.rs`, `src/app/domain/messages.rs`, `src/main.rs`,
  `src/dispatch.rs` — the Help entry and its Message.

## Notes

- The user, 2026-12-10: "mettere la possibilità di dare una stella su
  github al mio progetto con un badge dentro l'app ... nella schermata
  iniziale", asking whether it fits the no-telemetry philosophy. The
  answer: yes, as a click-only link.
- The Microsoft Store build (T0158/T0159) shows the same link. Store
  policies allow external links that don't lead to payments outside the
  Store.

## Review

- ferrispad-3a approved the branch at c4ba073, CI 4/4 green. The user accepted the smaller star glyph on Windows and the scroll bar of the one-column page at 600x900.

## User verification

- 2026-12-10: the user verified the PR ("ok 327, 329 e 330").
