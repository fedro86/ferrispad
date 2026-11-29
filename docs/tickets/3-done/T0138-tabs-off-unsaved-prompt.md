---
id: T0138
title: With tabs off, File → New and File → Open ask before discarding unsaved changes
status: done            # todo | review | done
created: 2026-11-29
severity: moderate
area: robustness
release: 0.9.11
depends-on: []
issue: 275
---

## Goal

With tabs turned off (Settings → tabs disabled), FerrisPad has a single
document. Typing in it and then choosing File → New or File → Open replaces
the document's text at once, with **no prompt**, and the edits are lost.
`FileController::file_new` (tabs-off branch) and `open_file_content`
(tabs-off branch, reached from File → Open, the CLI open path and the
deferred opens) call `buffer.set_text` and `has_unsaved_changes.set(false)`
without checking `is_dirty()`. With tabs on, the same actions open a new tab,
and closing a dirty tab asks "Save / Discard / Cancel" (`AppState::close_tab`).

Found while reviewing T0134 (single instance), which keeps its listener off
when tabs are off for this reason.

## In scope

- Before the tabs-off replace in File → New and File → Open (and every other
  path that ends in the tabs-off replace), a dirty document triggers the
  same themed "Unsaved Changes" prompt as `close_tab`: Save, Discard,
  Cancel. Save that fails or is cancelled (Save As dialog closed) keeps the
  document and drops the action. Cancel drops the action.
- One shared decision point. The controller returns an action that asks
  first (or a pure helper decides "needs confirmation") instead of copying
  the prompt into each caller. That way a later path can't forget it.
- File → Open shows the file dialog **after** the prompt, so Cancel never
  shows a dialog for nothing.

## Out of scope

- Behaviour with tabs on (unchanged).
- Reload from disk (File → Reload), which already has its own flow.
- T0134's choice to keep the single-instance listener off with tabs off.
  Revisiting it is a follow-up once this lands.

## How to test

### Regression test

```bash
nix develop -c cargo test tabs_off_dirty
```

- A controller-level test: with tabs off and a dirty active document,
  `file_new` and the tabs-off open return the confirmation action (or the
  helper says "confirm") and leave the buffer untouched.
- Before the fix: the buffer is replaced and `is_dirty()` is false (the red
  run is recorded here).
- A clean document still gets replaced with no prompt.

### Manual repro

1. With a throwaway config, `cargo run`, then Settings → turn tabs off.
2. Type "hello" in the document. Do not save.
3. File → New. Expect the "Unsaved Changes" prompt. Before: the text
   vanishes.
4. Cancel: "hello" is still there. Discard: an empty document. Save: the
   Save As dialog, then an empty document.
5. Repeat with File → Open: the prompt comes before the file dialog.

## Acceptance criteria

- [ ] With tabs off, no path replaces a dirty document without the prompt.
- [ ] Regression test added and green; it failed before the fix.
- [ ] `cargo test`, `cargo clippy --all-targets --all-features`, and
      `cargo fmt --check` all pass with zero warnings.

## Affected files

- `src/app/controllers/file.rs`: `file_new`, `file_open` and
  `open_file_content` (tabs-off branches).
- `src/app/state.rs`: the prompt, shared with `close_tab`.
- `src/dispatch.rs`: `FileNew` and `FileOpen` handling, if the prompt is
  applied there.

## Notes

- Origin: noted by ferrispad-39 during T0134 (PR #272).
- The prompt is the existing themed choice dialog, so there is no new UI
  look. A screenshot of the prompt over a tabs-off window is still taken
  with shoot.sh.

## What was done

### One decision point, enforced by the types

- **`src/app/controllers/file.rs`**:
  - **The decision.** `replace_needs_consent(tab_manager, tabs_enabled)`
    is true when tabs are off and the one document is dirty.
    `clear_replace` turns that into either a `Cleared` proof or
    `vec![FileAction::ConfirmReplace(Replace::…)]`, and the controller
    returns that action without touching the document.
  - **The proof.** `Cleared` has a private field, so only `clear_replace`
    and `replace_with_consent` can make one. `replace_active(tab_manager,
    &Cleared)` is now the only way to the document that a tabs-off New or
    open overwrites. All five tabs-off branches go through it:
    `new_document`, `open_file_content`, `open_large_file_buffer`,
    `open_tail_content` and `open_chunk_content`. A future path that
    forgets to ask does not compile.
  - **The entry points keep their signatures.** `file_new`, `file_open`,
    `open_file` and `open_cli_path` each start with `clear_replace`. The
    requests they return are `Replace::New`, `Replace::OpenDialog`,
    `Replace::OpenPath { path, remember }` and `Replace::OpenCliPath`.
    `file_open` asks before the file dialog, so Cancel never shows one.
  - **After the answer.** `replace_with_consent(request, …)` runs the
    request: New, the dialog, the path or the CLI path.
    `without_recent` also turns an agent's pending
    `OpenPath { remember: true }` into `remember: false`, so an MCP open
    stays out of the recent files after the prompt too.
  - `open_tail_content` now derives the file name from `path` instead of
    taking it as a parameter, which keeps it at seven arguments rather
    than adding an `#[allow]`.
- **`src/app/state.rs`**: `save_or_discard(id)` is `close_tab`'s Save /
  Discard / Cancel prompt, moved out unchanged. It returns true when the
  caller may go on. `close_tab` and the new
  `FileAction::ConfirmReplace` handling in `dispatch_file_actions` share
  it. On Save or Discard the handler runs `replace_with_consent` and
  dispatches its actions. A Save that fails or is cancelled (Save As
  closed) keeps the document, and the request is dropped.
- **Every path is covered** because they all reach these four entry
  points: File → New (`dispatch.rs` FileNew), File → Open (FileOpen), Open
  Recent (`AppState::open_recent`), deferred and CLI opens
  (DeferredOpenFile, DeferredOpenCliFile) and the MCP `open_file` tool.
  The callers are unchanged.
- **MCP `open_file`** now reports `"opened"` from what is shown after
  dispatch: the active document's path equals the requested one. Before,
  it always said `true`, even when the user kept their text or cancelled
  a large-file dialog.

### Red checks (before the fix)

These are main-thread checks in `file::main_thread_checks`, registered in
`tests/fltk_main_thread.rs`, because documents hold FLTK text buffers.
`cargo test --test fltk_main_thread tabs_off` on the unchanged controller
(`~/Code/personal/ferrispad-wt/T0138.saved/red.txt`):

```
assertion `left == right` failed: File → New replaced the unsaved text without asking
test tabs_off_dirty_file_new_keeps_the_text ... FAILED
assertion `left == right` failed: Opening a file replaced the unsaved text without asking
test tabs_off_dirty_open_keeps_the_text ... FAILED
assertion `left == right` failed: A new file from the command line replaced the unsaved text without asking
test tabs_off_dirty_cli_new_file_keeps_the_text ... FAILED
test tabs_off_clean_document_is_replaced_at_once ... ok
```

### After the fix

The same checks now also assert the exact `ConfirmReplace` request, plus
three more checks, all ok (`T0138.saved/green.txt`):
- `tabs_off_dirty_file_open_asks_before_the_dialog`: File → Open returns
  `ConfirmReplace(OpenDialog)` and shows no dialog.
- `tabs_off_dirty_new_after_consent_empties_it`.
- `tabs_on_dirty_file_new_adds_a_tab`: with tabs on, no prompt, and a new
  tab.

`tabs_off_dirty_open_keeps_the_text` also checks two things. An agent's
open asks with `remember: false`. After consent, the file opens,
`is_dirty()` is false, and `RememberRecent` is returned.

### Screenshots

`docs/pr/scenarios/tabs-off-unsaved.sh` sets tabs off, types
"// unsaved edit" into `hello.rs`, then presses Ctrl+N. With
`compare.sh` (master 2d108f9 vs branch, light and dark): before, the text
is gone and there is no prompt. After, the "Unsaved Changes" prompt
(Cancel / Discard / Save) shows, and after Cancel the text is still
there. Xvfb has no window manager, so the prompt is centered on the
screen rather than over the window, as with `close_tab`'s prompt.

## Review

ferrispad-90 approved 8f7f977: it reproduced the three red main-thread
checks on master 2d108f9, checked that every tabs-off replace goes through
`replace_active(&Cleared)`, that `save_or_discard` is `close_tab`'s prompt
unchanged, that File → Open asks before its dialog, the MCP `open_file`
change and the montages. Master 5d4d16d was then merged in (89dce7a; the
only conflict was the scenarios README, both rows kept).

## User verification

The user ran the manual repro with tabs off and approved: "ok 277"
(2026-11-29).
