---
id: T0129
title: shoot.sh gives the keyboard focus without a click, so a shot shows the app's own cursor
status: done
created: 2026-11-29
severity: minor
area: process
release: 0.9.11
depends-on: []
issue: 262
---

## Goal

A screenshot made with the new-pr skill's `shoot.sh` must show what
FerrisPad did, not what the tool did to it. Today, before every scenario,
`shoot.sh` clicks near the bottom-right corner of the main window to give
it the keyboard focus. With a document open that spot is in the editor's
text area, below the text, so the click moves the cursor to the end of the
file. A montage that shows a cursor, a current line or the status bar's
`Ln`/`Col` then shows the click, not the app.

## Cause (found while T0129 was a session-restore ticket)

T0129 was opened as "session restore puts the cursor at the end of the
file", after T0128's montages showed `Ln 6` on a restored `hello.rs` whose
session said `cursor_position: 0`. The investigation found no defect in
FerrisPad:

- A UI probe, built like `tests/active_doc_menus.rs` (real window and
  `AppState`, throwaway XDG dirs, private Xvfb), restored a session of two
  50-line files with saved cursors at bytes 152 and 40. It then showed the
  window, ran `start_queued_highlights` and 40 loop iterations of the
  highlight messages, and switched tabs. The cursor stayed at 152, then 40,
  then 152. The probe is saved in
  `~/Code/personal/ferrispad-wt/T0129.saved/probe_t0129.rs`.
- A trace of the real binary under `shoot.sh` (a temporary `eprintln` in
  `main.rs`'s loop, reverted) printed every message. None of them moved
  the cursor; it went `0 -> 60` (the end of `notes.txt`) inside
  `app.wait()`, on an FLTK event (`T0129.saved/trace-shoot.txt`).
- That event is `shoot.sh`'s own
  `click "$((win_w - 40))" "$((win_h - 60))"`, run before every scenario.
  `_dialog-helpers.sh`'s `editor()` does the same (`click 600 400`) to
  give the keyboard back after a dialog.

The orchestrator, ferrispad-03, repurposed T0129 for the tooling fix on
2026-11-29.

## In scope

- `shoot.sh` gives the main window the keyboard focus with X input focus
  (`xdotool windowfocus --sync`), not a click, through one helper,
  `focus_main`. It runs before the scenario, and a failure stops the run.
- `_dialog-helpers.sh`'s `editor()` uses `focus_main` too.
- The scenarios README says that nothing in the app changes before a
  scenario's first step, and lists `focus_main`.
- A scenario, `docs/pr/scenarios/session-cursor.sh`, restores a session
  with saved cursors, as the proof.

## Out of scope

- FerrisPad itself: no Rust change.
- Clicks a scenario makes on purpose.

## What was done

- `shoot.sh`:
  - the click before the scenario is gone, and so is the early
    `windowfocus ... || true`;
  - a helper, `focus_main`, runs `xdotool windowfocus --sync "$wid"` (X
    input focus; no widget is touched) and then `wait_idle`. If the focus
    cannot be given, the run stops with "could not give the main window
    the keyboard focus";
  - `focus_main` runs before the scenario, and the header lists it among
    the helpers.
- `_dialog-helpers.sh`: `editor()` is `focus_main` instead of
  `click 600 400`.
- `docs/pr/scenarios/README.md`: a paragraph (nothing in the app changes
  before the first step) and a helper-table row for `focus_main`.
- `docs/pr/scenarios/session-cursor.sh`, new. At source time it writes two
  50-line files into the run's files dir and a saved session into the
  run's `XDG_DATA_HOME`: `long-a.txt` with its cursor at line 5, and
  `long-b.txt`, active and last (so the shot does not depend on T0128's
  active-tab fix), at line 20. It shoots the restored window, clicks the
  first tab, and shoots again.

### Evidence

Shots in `~/Code/personal/ferrispad-wt/uitest-T0129/`, binary built from
master (fd02f86):

| Run | `restored` | `first-tab` |
|---|---|---|
| master's `shoot.sh` (`before2/`) | `Ln 28, Col 8`: where the click fell | `Ln 5, Col 1` |
| this branch (`after2/`) | `Ln 20, Col 1`: the saved cursor | `Ln 5, Col 1` |

Probes before the choice, with the click removed
(`uitest-T0129/none*`). On a document, typing and Ctrl+F reached the app.
On the start page, Ctrl+T opened a tab, and typing reached it.

Regression run with this `shoot.sh` (`uitest-T0129/regress/`):

- `--selftest`: no `FAIL`.
- `editor.sh`: Ctrl+F opened Find.
- `tab-labels.sh`: Ctrl+T opened the new tab.
- `start-page-recent.sh`: four Ctrl+W reached the start page and its four
  recent files.
- `recent-files.sh`: ok.
- `dialogs.sh`: every dialog appeared, a missing one fails the run. Find,
  Replace, Go To Line and New Session opened from their shortcuts after
  `editor()`, and "9 9 Return" in Go To Line gave "Line number must be
  between 1 and 6".

### Review (ferrispad-90, on 1ff31a9): **APPROVE**

90 ran the branch's `shoot.sh`:
- `session-cursor`: `Ln 20, Col 1`, then `Ln 5, Col 1`;
- `dialogs`, `editor` and `tab-labels`: all ok;
- `--selftest`: 0 `FAIL`.

No scenario types into the editor after the old click; the rest are
shortcuts, menus, explicit clicks or dialog input after `focus`. `die` in
place of `|| true` fails closed, with teardown.

Two optional nits, both done in the next commit:
- `timeout 10` on `windowfocus --sync`, so a focus that never lands fails
  the run instead of hanging it;
- the README's `focus_main` row says that keys reach the shortcuts and the
  widget that last had the focus, and that typing into the editor after a
  dialog needs a click on its text on purpose.

Rechecked on the result: `--selftest` 0 `FAIL`; `session-cursor`,
`dialogs` and `tab-labels` ok, `restored` at `Ln 20, Col 1`.

## User verification

- Approved by the user on 2026-11-29 ("ok per tutti e tre", relayed by the
  orchestrator, ferrispad-03).
- Reviewer: ferrispad-90, APPROVE on 1ff31a9, confirmed on 8a42d04. CI
  green on 8a42d04.

## How to test

1. `.claude/skills/new-pr/shoot.sh target/debug/FerrisPad <outdir>
   docs/pr/scenarios/session-cursor.sh`: `restored` reads `Ln 20, Col 1`
   (on master's `shoot.sh`: the end of the click, `Ln 28, Col 8`), and
   `first-tab` reads `Ln 5, Col 1`.
2. `.claude/skills/new-pr/shoot.sh --selftest <outdir>`: no `FAIL`.
3. The key-driven scenarios still receive keys: `editor.sh`,
   `tab-labels.sh`, `start-page-recent.sh`, `recent-files.sh` and
   `dialogs.sh`, as listed under Evidence.
4. `scripts/gates.sh`: green (nothing in Rust changes).

## Acceptance criteria

- [x] No click before the scenario; the shot shows the restored cursor.
- [x] Every key-driven scenario still works, on a document and on the
      start page.
- [x] `--selftest` passes.

## Affected files

- `.claude/skills/new-pr/shoot.sh`
- `docs/pr/scenarios/_dialog-helpers.sh`
- `docs/pr/scenarios/README.md`
- `docs/pr/scenarios/session-cursor.sh` (new)

## Notes

- The click came with `shoot.sh` itself (T0117), with no other reason
  recorded than "FLTK takes keyboard focus only from a click"; the probes
  above show that X input focus is enough here.
- T0128's scenario `session-active-tab.sh` was shot with the old click;
  its point (which tab is active) does not depend on the cursor.
