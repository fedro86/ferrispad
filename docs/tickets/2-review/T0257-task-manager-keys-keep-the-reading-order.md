---
id: T0257
title: Ctrl + Shift + Esc does not change the reading order
status: review
created: 2026-12-30
severity: moderate
area: editor
release: 1.0.0
depends-on: [T0232]
issue: 549
---

## Goal

On Windows, opening Task Manager with Ctrl + Right Shift + Esc while the text has the
keyboard also turns the document right to left. Nobody asked for that: only Ctrl + Right
Shift pressed alone should do it.

## In scope

- Find out which messages FerrisPad gets for these keys, and record them here.
- Ctrl + Shift + Esc, with either Shift, leaves the reading order as it was.
- The same for a Ctrl + Shift + key that another program has registered for the whole
  system, if it has the same cause.
- Ctrl + Right Shift and Ctrl + Left Shift alone still work, also with the mouse moving
  and with the keys held (T0232).

## Out of scope

- Other keys for the reading order, or a setting to turn them off.
- A hook on the whole system's keyboard, or a timer.

## How to test

### Regression test (red first)

Add a unit test in `src/ui/rtl_toggle.rs` that replays the events recorded in the VM
for these keys, and run it:

```bash
nix develop -c cargo test rtl_toggle                                 # Linux host
scripts/linux-container.sh -- nix develop -c cargo test rtl_toggle   # macOS host
```

- Before: the release of Shift sets an order. After: it sets none.
- If the fix asks Windows for the state of a key, the test gives that answer itself.

### On Windows (the `winvm` skill, real scan codes)

1. Open a text file and click in the text. The document is left to right.
2. Hold Ctrl, hold Right Shift, press and release Esc, release both. Close Task Manager.
3. Expect the document still left to right (before: right to left).
4. Turn it right to left with Ctrl + Right Shift, then do step 2 with Left Shift.
5. Expect the document still right to left.
6. Ctrl + Left Shift alone: left to right again.

## Acceptance criteria

- [ ] Ctrl + Shift + Esc changes no reading order, with either Shift, 5 of 5 each.
- [ ] Ctrl + each Shift alone still sets its order, 5 of 5 each.
- [ ] A Ctrl + Shift + key registered by another program was tried, and the result is
      written here.
- [ ] The regression test failed before the fix, for the bug's reason.
- [ ] `scripts/gates.sh` green, zero warnings; CI green on every platform.

## Affected files

- `src/ui/rtl_toggle.rs` (`order_after`, `ShiftToggle`), `src/ui/layout_shortcut.rs`

## Notes

- Found in the review of PR #514 (T0232), in the Windows VM: Right Shift, 3 of 3 with
  eecf9697 and 1 of 1 with 59cbf7f8. Not caused by that PR's last change.
- Left Shift was not tried. By the same logic it would put a right-to-left document back
  to left to right.
- Likely cause, not traced: Windows keeps the press of Esc for itself, so FerrisPad sees
  Ctrl + Shift go down and come up with nothing in between.
- In 1.0.0 by the user's decision of 2026-12-30.

## What was done

### What Windows sends

Recorded in the Windows 11 VM with a build of `master` that wrote down each window
message, each FLTK event and the state of the keys. Keys were sent by scan code
(`SendInput`). Ctrl, Right Shift, Esc, in that order, and then:

| Message | FLTK event | Remark |
|---|---|---|
| `WM_KEYDOWN` Ctrl, `WM_KEYDOWN` Shift | `KeyDown` twice | as for Ctrl + Shift alone |
| none for the press of Esc | none | Windows keeps it |
| `WM_SYSKEYUP` Esc (`lParam` `80010001`) | `KeyUp` Escape | the release does come |
| `WM_KEYUP` Shift | `KeyUp` ShiftL | here the order changed |
| `WM_KEYUP` Ctrl | `KeyUp` ControlL | |
| `WM_ACTIVATE` 0, `WM_KILLFOCUS` | `Unfocus` | most often 0.5 to 1.5 s later, when Task Manager is up |

- When Shift comes up before Esc, the release of Esc comes after the release of Shift,
  or never, if Task Manager has the keyboard by then. At the release of Shift,
  `GetAsyncKeyState` says that Esc is down (`8001`).
- When Task Manager has the keyboard before Shift comes up, FerrisPad gets no release.
  The `Focus` event on the way back already cancelled such a press.
- *A key another program registered.* Tried with Ctrl + Shift + K and `RegisterHotKey`:
  the same cause and the same messages, with `WM_KEYUP` for K. The order changed too.

### The fix

In `src/ui/rtl_toggle.rs`, the release of Shift sets no order when

- another key than Ctrl or Shift came up since Shift went down, or
- another key is down at that moment. FerrisPad asks Windows
  (`GetAsyncKeyState`) at the release of a key, so nothing runs while idle.

No hook on the keyboard and no timer. On Linux and macOS only the first rule is new.

### The red test

Two tests replay the recorded events; the second gives Windows' answer itself. On the
old logic:

```
a_key_whose_press_windows_kept_cancels ... FAILED
  assertion `left == right` failed: Key::Escape [false, true]
  left: Some(RightToLeft)
 right: None
shift_up_while_a_kept_key_is_down_sets_no_order ... FAILED
  left: Some(RightToLeft)
 right: None
```

### Known limits

- A letter still held from typing when Ctrl + Shift goes down, and released before
  Shift comes up or held on, now cancels the switch. Before, it did not. Pressing
  Ctrl + Shift again works.
- Shift released first, and Esc within the few milliseconds FerrisPad takes to read
  that release: Esc is up again when FerrisPad asks, so the order changes. Seen only
  with all six key events sent at once, with no time between them.
