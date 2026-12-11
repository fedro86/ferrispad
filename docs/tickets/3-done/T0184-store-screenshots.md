---
id: T0184
title: Colorful Microsoft Store screenshots, taken on real Windows 11, from the basic editor to the tabs
status: done            # todo | review | done
created: 2026-12-11
severity: ~
area: process
release: 0.9.12
depends-on: []
issue: 373
---

## Goal

The Microsoft Store listing needs screenshots. The ones in
`docs/assets/screenshots/` date from May 2026:
- a plain light or dark window on Ubuntu, with an ASCII-art file;
- no tab bar, no colour;
- taglines like "Lightning-fast".

The user wants pictures in the style of current Store listings: the app
window on a colourful Windows 11 wallpaper, a theme with real colour, and
content that looks like the editor preview on ferrispad.com. They should be
taken from FerrisPad itself, running on Windows 11 in winvm.

## In scope

- **The content.** Fixture files, under `docs/pr/scenarios/fixtures/store/`
  or similar:
  - The welcome file. The ASCII art of the old screenshots (Ferris, the
    FerrisPad banner, www.ferrispad.com) with its text lines rewritten for
    0.9.11, plain and true. No "Lightning-fast" or "blazingly": say what
    it does. For example: opens files up to ~1.9 GiB, Markdown preview,
    Lua plugins, syntax highlighting, single binary, no telemetry.
  - The code tabs of ferrispad.com's preview (`editor.rs`, `tabs.rs`,
    `theme.rs`, with the `Editor` struct snippet). The source is in the
    website repo, `sites/ferrispad/templates/home_partial.html`.
- **The theme.** Pick 2 or 3 colourful built-in themes, at least one dark
  and one light. Show the user a quick contact sheet (one shot per
  candidate) and let them choose before the final shots.
- **The shot list**, from the basics up to the tabs:
  1. the welcome file in the plain editor;
  2. syntax highlighting on the Rust code;
  3. the tab bar with several tabs, a tab group with its colours, and the
     new-tab button;
  4. optional: a split or Markdown preview, if it reads at Store size.
- **How they are taken.** In winvm (the `winvm` skill), on the Windows 11
  desktop with a colourful built-in wallpaper (e.g. Bloom). The FerrisPad
  window sits in the middle with a margin of wallpaper around it, as in
  the user's reference pictures. Use the 0.9.11 `.exe`, or the Store test
  package. Resolution: 1920×1080, a PNG per shot. The Store accepts
  1366×768 to 3840×2160. Nothing is ever shown on the user's desktop.
- **Delivery.** The final PNGs go to `docs/assets/store/`, together with a
  short `README.md` that says how they were made (theme, wallpaper,
  fixtures, commands). This is for the next release.

## Out of scope

- Changing the app's look or any theme.
- The Store description text and the upload itself (the user does it in
  Partner Center; RELEASE_PROCESS.md §8).
- Replacing `docs/assets/screenshots/`. The Flatpak metainfo and README use
  them; that is a separate decision.

## How to test

1. Look at each PNG edge to edge:
   - nothing is clipped;
   - no stray dialog is open;
   - the window title, the tab bar and the text all read at 100%;
   - nothing from the host shows (no Linux chrome, no hostname).
2. `file docs/assets/store/*.png` gives 1920 x 1080 for each.
3. `scripts/gates.sh` is green (docs and fixtures only).
4. The user approves the theme and the final set.

## Acceptance criteria

- [x] The user chose the theme from the candidates.
- [x] 3 or 4 PNGs at 1920×1080 in `docs/assets/store/`, read edge by edge.
- [x] The welcome text is updated and contains no hype taglines.
- [x] `docs/assets/store/README.md` makes the shots reproducible.

## As built

- **The theme.** All seven built-in themes were shot first. A contact
  sheet of three candidates went to the user: Solarized Dark, Solarized
  Light and Inspired GitHub. The Base16 themes were left out: their Rust
  keywords (`use`, `pub`, `let`) looked plain. T0185 (#377) then found that
  FerrisPad draws them in the theme's own keyword colour, which is close
  to the plain text colour in those themes, so nothing was lost. **The user chose Solarized Dark on the light Bloom
  wallpaper, with Windows in light mode, and that set only** (relayed by
  the orchestrator, 2026-12-11).
- **Three shots, not four.** In 0.9.11 the Markdown preview opens in the
  browser, and the VM has no network and no browser set up, so the
  optional fourth shot was skipped (the orchestrator agreed).
- **The content**, in `docs/pr/scenarios/fixtures/store/`:
  - `welcome.txt`: the old screenshot's ASCII art, 80 columns, indented
    to sit in the middle of the window.
    - The braille Ferris was decoded from the old screenshot's pixels,
      since the original file is not in git.
    - The banner is figlet's `big_money-ne`, the same font.
    - The new lines are plain: one binary, no runtime, no telemetry;
      0% CPU when idle; highlighting for 50+ languages, tabs and tab
      groups; Markdown preview in the browser, a terminal, Lua plugins;
      files up to ~1.9 GiB, larger ones read-only.
  - `editor.rs`: the `Editor` struct of ferrispad.com's preview, filled
    out. The site's doc comment "keeping RAM flat regardless of file
    size" is not true of FerrisPad, so it became a plain one.
  - `tabs.rs` and `theme.rs`: new, in the same style.
  - `main.rs`, `state.rs`, `settings.rs`, `init.lua` and `hooks.lua`: the
    collapsed groups' files.
- **The shots** come from one winvm scenario,
  `docs/pr/scenarios/windows/store-screenshots.sh`, on the 0.9.11
  release `.exe`. Each stage writes its own `settings.json` and session:
  1. the welcome file, tab bar off, opened on the command line;
  2. the welcome file and `editor.rs` in two tabs;
  3. the groups "core" (blue) and "plugins" (green) collapsed, then
     `welcome.txt`, then the "ui" group (orange) open with `editor.rs`,
     `tabs.rs` and `theme.rs`, and the "+" button.

  It waits for the file's own window title: the first start of a run
  showed "Untitled", because Defender scans the new `.exe`. The window is
  1440×860, centred; the font is Consolas 18.
- **The desktop** comes from `docs/pr/scenarios/windows/store-desktop.ps1`,
  run in the logged-on session:
  - the screen at 1920×1080;
  - the wallpaper, and Windows' light or dark mode;
  - no desktop icons;
  - a blank arrow cursor, because the screendump contains Windows'
    software cursor.

  `SPI_SETCURSORS` returns False there, yet the blank arrow takes
  effect: no pixel of the pointer is left at its spot in any final shot.
  Windows refuses the registry value that hides the Widgets button
  (`TaskbarDa`, "unauthorized"). Without a network that button can show
  a spinner, so every shot is checked for it.
- **winvm, `WINVM_SCREEN`.** The VM always booted at OVMF's 1280×800.
  `WINVM_SCREEN=WIDTHxHEIGHT` (opt-in, validated) gives the VGA
  `xres`/`yres`, which OVMF uses as its mode, plus `vgamem_mb`: one
  frame at 4 bytes a pixel, at least 32 and a power of two in MiB
  (32 up to 3840×2160, 64 at 5120×2880; review nit from f5).
  Without it, the QEMU command line is unchanged, and `--selftest` passes.
  Windows' basic display driver then still shows the base image's 1280×800
  desktop, scaled with black bars, until `ChangeDisplaySettings` sets
  1920×1080 in the session (the desktop script does it).
- **Windows' mode.** The orchestrator asked for light mode, unless dark
  looked clearly better. A comparison run with `STORE_WINMODE=dark` on
  the light wallpaper still showed a light taskbar (on the dark wallpaper
  the same script had made it dark). Light mode was what had been asked
  for, so the set uses it.
- `docs/guides/RELEASE_PROCESS.md` §8 points at `docs/assets/store/`.

## Verification (2026-12-11)

- `file docs/assets/store/*.png`: `PNG image data, 1920 x 1080` for each
  of the three.
- Read edge to edge, each at full size, with the tab bar and the taskbar
  also cropped and enlarged:
  - the window is centred, with 240 px of wallpaper left and right, 70 px
    above and 72 px down to the taskbar;
  - nothing is clipped: the title, the menus, the tab labels with their
    × marks, the "+" and the status bar;
  - no dialog, tooltip or pointer;
  - no Widgets spinner at the taskbar's left end;
  - the status bar shows `C:\store\…`, the tray shows only Windows'
    own icons, and nothing from the host appears.
- The winvm scenario log of the final run lists only the FerrisPad
  window(s) of each stage, Program Manager and a zero-size "Widgets"
  window, which is not visible.
- `winvm.sh --selftest`: every barrier ok, with the `WINVM_SCREEN`
  change. No qemu or swtpm process is left on the host after the runs.

## Affected files

- `docs/assets/store/` (new): three PNGs and `README.md`
- `docs/pr/scenarios/fixtures/store/` (new)
- `docs/pr/scenarios/windows/store-screenshots.sh`, `store-desktop.ps1` (new)
- `.claude/skills/winvm/winvm.sh`, `SKILL.md` (`WINVM_SCREEN`)
- `docs/guides/RELEASE_PROCESS.md`

## User verification

2026-12-11: the user approved the three shots of PR #380 ("ok 380"). They
asked to keep the Solarized Light and InspiredGitHub sets as well, and to
gather all the screenshots in `assets/screenshots/`: that is T0188. The
reviewer (f5) approved `0d28062`, after the `vgamem_mb` fix; CI 4/4.

## Notes

- The user's request, 2026-12-11: "something more colourful, like the
  app on ferrispad.com; update the old screenshots' text; a screenshot
  from the VM, like the attached one (a desktop app window on the Windows
  11 Bloom wallpaper); find a nice theme; start from the basics up to the
  tabs".
- ferrispad.com's preview cycles through these themes:
  - Inspired GitHub;
  - Base16 Ocean Dark and Ocean Light;
  - Eighties Dark;
  - Mocha Dark;
  - Solarized Dark and Solarized Light.
