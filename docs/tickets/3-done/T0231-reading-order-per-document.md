---
id: T0231
title: Switch a document to right-to-left with Ctrl + Right Shift, and remember it
status: done
created: 2026-12-27
severity: ~
area: ui
release: 1.0.0
depends-on: [T0226, T0227, T0229, T0230]
issue: 478
---

## Goal

This is the feature issue #446 asks for: Ctrl + Right Shift lays the
document out from the right, as in Windows Notepad, and Ctrl + Left Shift
goes back to the default (each line in its own direction). The choice
belongs to the document, and it is still there after a restart.

## In scope

- The direction is stored on the document and applied when its tab is
  shown, also in a split view.
- The two shortcuts, from the spike's `src/ui/rtl_toggle.rs`: which Shift
  is read at the key press, and the switch happens at its release, only if
  no other key was pressed in between (Ctrl+Shift+S must not switch).
- Format → Reading Order, two checked items: "Left to Right", the default,
  and "Right to Left". The user chose the words on 2026-12-28.
- The status bar says so when a document is right to left, and shows
  nothing for the default.
- The session keeps it: an optional field, read leniently (missing or
  unknown means the default), as for the encoding (T0221).

## Out of scope

- Guessing the direction from a file's content.
- A setting for new documents, and the direction of dialogs and menus.
- Changing or writing anything in the file itself.

## How to test

### Tests

- Unit tests of the shortcut: each Shift, another key in between, Shift
  released after Ctrl, repeated key-up events, Alt or Meta held.
- The session round trip, an old session with no field, and an unknown
  value: `nix develop -c cargo test --test session_roundtrip`.
- UI tests with real key presses, through the gates: two tabs keep
  different directions when switching between them; the menu's check
  follows.

### By hand, all five tickets

T0226, T0227, T0229, T0230 and this one, in ten steps, for somebody who does
not read Arabic: "End-to-end verification" on the page,
`docs/pr/1.0.0/PR-479-reading-order-per-document.html`.

## Acceptance criteria

- [x] Both shortcuts and the menu work, per document and in split view.
- [x] The direction survives a restart, and old sessions still load.
- [x] No Ctrl+Shift+key shortcut changes the direction.
- [x] The shortcuts are listed where FerrisPad lists its shortcuts, and
      the docs say that on Windows Ctrl+Shift may also switch the keyboard
      layout, as it does with Notepad.
- [x] `scripts/gates.sh` green, zero warnings; CI green on every platform.

## Affected files

- `src/ui/rtl_toggle.rs` (from the spike), `src/ui/editor_container.rs`,
  `src/ui/split_panel.rs`, `src/ui/menu.rs`, `src/ui/status_bar.rs`
- `src/app/domain/document.rs`, `src/app/domain/messages.rs`,
  `src/dispatch.rs`, `src/app/services/session.rs`,
  `src/app/services/shortcut_registry.rs`
- `README.md`, `CHANGELOG.md`

## Notes

- Size: M (S up to a day, M 2–4 days, L 1–2 weeks).
- T0224's ticket 5. Which Shift was pressed: `event_key() == ShiftR ||
  event_key_down(ShiftR)`, proven on Linux X11, Windows and macOS (T0222
  §3).
- Background: `docs/tickets/3-done/T0224-rtl-option-c-spike.md` (the
  spike: how it works, measurements, what does not work, the user's
  decisions) and `docs/tickets/3-done/T0222-rtl-reading-order-study.md`.
  The spike's code is branch `spike/T0224-rtl-code` (`82eb485b`, no PR).
- Issue #446: this ticket's own issue says "Part of #446" and never closes
  or comments on #446.

## What was done

**The document holds its order** (`Document::reading_order`, a new enum
`ReadingOrder` in `src/app/domain/reading_order.rs`). The text, the file and
the unsaved-changes mark do not change with it. With tabs off, New and Open
reuse the one document, and start it in the default order.

**One place applies it.** `AppState::reading_order_status` runs on every loop
iteration, as the line ending's does (T0220): the editor, the split view, the
menu's check and the status bar follow the document, and it does nothing
while nothing changed. A tab switch also applies it before the cursor is
scrolled into view.

**The shortcut** (`src/ui/rtl_toggle.rs`) keeps the spike's rule, but reads
the keys in FLTK's dispatch hook (`layout_shortcut.rs`, T0057), not in the
editor's handler. With two keyboard layouts that hook takes some
Ctrl+Shift+letter keys before the editor sees them; the editor would then
have taken the Shift for one pressed alone. It works in the editor and in
the split view's panes, not in the terminal, the search fields or a dialog.
A click, a wheel notch or leaving the window in between cancels it too, until
Shift comes up: Windows repeats a held Shift, and a repeat is not a new press.

**The split view** follows the document it shows: the file a review names, or
the tab that was active when a plugin opened it. Another tab does not change
its panes, and the shortcut pressed in a pane changes that document.

**The menu:** Format → Reading Order → Left to Right / Right to Left. The check
is kept by the code of Line Endings, made generic (`CheckedItem`). **The
status bar** says "Right to Left" after the encoding, and nothing for the
default. In a narrow window the file name is shortened first, as before, and
then this is the first item to go: at 520 px `rtl-mixed.txt` becomes
`....txt`. In "Left to Right" each line still reads in its own direction.

**The session** writes `"reading_order": "right-to-left"`, and no field for
the default. FerrisPad writes a session only with Session Restore on, and
that is off by default: without it the order is gone after a restart. The
README says so. A missing field, an unknown name or another kind of value reads
as the default.

**Where shortcuts are listed:** Edit → Key Shortcuts shows both after the
others, as text: they cannot be changed. `README.md` has a short section,
with the Windows keyboard-layout note.

**A defect found on the way**, with word wrap off: a view scrolled right to
the end of a long line showed no text at all after the switch. The test,
before the fix:

```
tests/reading_order_ui.rs:268:5:
the empty line starts at the right edge, not at -18245
```

`bidi::set_paragraph_rtl` now goes back to the lines' start edge when the
order changes, and keeps the top line. From there the editor scrolls to the
cursor, when its row is in view, in both orders. The split view's panes do
not: they are read side by side, so both stay at the lines' start.

## Checks

- Draft PR #479, the last of the five: on top of #484 (T0229), which holds
  T0226, T0227 and T0230.
- `scripts/gates.sh`: 1383 tests passed, 0 failed, zero warnings.
- Screenshots, light and dark, with `compare.sh` against `ticket/T0229`
  (`983a1adc`), font 18: `reading-order.sh`, `reading-order-split.sh` and
  `reading-order-restored.sh`. A document in the default order as opened, and
  another tab next to a right-to-left one, are the same pixel by pixel.
- Steps as a user takes them, driven in the real app and read shot by shot:
  see "Everything together".

## Review of c21b1ab9

- **A press that was cancelled could come back** (Windows): after a click or
  a wheel notch, the next repeat of the held Shift armed it again, and the
  release switched the document. Red, before the fix:

  ```
  a_cancelled_press_stays_cancelled_while_shift_is_held:
    left: Some(RightToLeft)   right: None
  tests/reading_order_ui.rs:229:9: a click in between
    left: Some("Right to Left")   right: None
  ```

  `ShiftToggle` now has three states, and "cancelled" lasts until Shift comes
  up. If it came up in another window, the next Ctrl starts afresh.
- **The cursor stayed out of view** after going back to the default order.
  Red: `tests/reading_order_ui.rs:312:5: the cursor is in view, not at 20035`.
- New tests: a click, a wheel notch and another window in between, each with
  a repeat after it; a lost release; the keyboard outside the text; the order
  saved in "Saved files" mode; the order as soon as a buffer is bound; the
  default chosen again does not scroll.

## Everything together

The merge of `ticket/T0229` (`983a1adc`), 2026-12-28:

- conflicts in the list of scenarios and in `bidi.rs`: both sides stay. Git
  did not flag that both branches had added `x11::click` to the tests;
- the tests of T0227, T0229 and T0230 set the direction on the editor. The next
  bind of a buffer applies the document's own order, so they now set that, as
  the shortcut does (`Rig::set_rtl` in `tests/support/draw_timing.rs`).

**The cursor in a long line** comes into view after a switch to right to left
too, now that T0230 can scroll there. The test, before:

```
tests/reading_order_ui.rs:348:5: not in view:
  "word at 0, Some("Right to Left"): -19095"
  "word at 2000, Some("Right to Left"): -19105"
  "كلمة at 3600, Some("Right to Left"): -12305"
```

**The split view**, found by using it: after that change one pane went to its
cursor and the other did not, and a review opened in a right-to-left document
went from its first change back to the top. The tests, before the fix:

```
tests/reading_order_ui.rs:442:9: both at the lines' start
  left: 43   right: -4649
tests/reading_order_ui.rs:457:5: the panes' top lines
  left: (1, 2)   right: (50, 50)
```

**Used as a user would**, with `shoot.sh`, in both orders, word wrap on and
off: typing, Backspace, Delete, undo and redo, the arrows with and without
Ctrl and Shift, Home and End, Up and Down through short and empty lines, Page
Up and Down, double click, selections with the mouse, the sideways scrollbar,
wheel and touchpad, zoom, line numbers, word wrap switched, a split view, tabs
in both orders, and a restart with the session restored.

What it showed, and is not from this ticket (the same in the build without it):

- with word wrap off, the cursor at the end of a long line goes out of view
  when zooming in, and when word wrap is switched on and off again;
- Edit → Redo leaves the cursor before the text it brings back.

## Third review, of 88bd33d1

Approved. Two parts of the code could be taken out with every test still green.
Each now has a check, which fails without it:

```
without the sideways scroll in bidi::set_paragraph_rtl:
  tests/reading_order_ui.rs:375:9: the empty line is at 3883
  tests/reading_order_ui.rs:475:9: the panes' columns, left: (500, 500)  right: (0, 0)
without "the cursor's row is in view" in AppState::apply_reading_order:
  tests/reading_order_ui.rs:373:9: not to the cursor, left: 282  right: 1
```

## What stays as it is

- **A press beside a line can start a text drag: T0243.** With the first
  Arabic word of a line selected, a press in the empty space right of the line
  counts as one on the word, and dragging moves it. In "Right to Left" the same
  happens left of a Latin line. Undo brings the text back. It came with T0226.
- Shift pressed before Ctrl does nothing, as in the spike.
- If an input method or the desktop takes the letter of a Ctrl+Shift+letter
  combination for itself, FerrisPad sees Shift alone and switches the order.
- A split view on a file that is not open has no document: it keeps the
  default order, and the shortcut in its panes does nothing.
- The fork has no `paragraph_rtl` call for a plain text display, which the
  split view's left pane is. The editor's is used. In C++ that is formally
  undefined; it works today because the function belongs to the base class
  and is not virtual (`bidi::set_paragraph_rtl` says more). The proper call
  goes in a later release of the fork.

## Not checked

- Windows, macOS and Wayland by hand. CI builds and tests them; the real key
  presses are tested on X11 only.
- A real keyboard with two layouts, one of them active that is not the first.

## Approved (2026-12-28)

The user approved the PR and its merge.
