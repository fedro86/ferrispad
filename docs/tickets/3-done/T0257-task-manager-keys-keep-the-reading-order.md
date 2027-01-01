---
id: T0257
title: Ctrl + Shift + Esc does not change the reading order
status: done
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

- [x] Ctrl + Shift + Esc changes no reading order, with either Shift, 5 of 5 each.
- [x] Ctrl + each Shift alone still sets its order, 5 of 5 each.
- [x] A Ctrl + Shift + key registered by another program was tried, and the result is
      written here.
- [x] The regression test failed before the fix, for the bug's reason.
- [x] `scripts/gates.sh` green, zero warnings; CI green on every platform.

## Affected files

- `src/ui/rtl_toggle.rs` (`order_after`, `ShiftToggle`)
- `docs/pr/scenarios/windows/task-manager-keys.sh`, `_rtl-helpers.sh` (Esc and K; a
  longer wait for a busy host)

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
- another key is down at that moment (`GetAsyncKeyState`), or
- the release of another key is the next keyboard message (`PeekMessageW`, which leaves
  it there): FerrisPad was late, and the key is up again.

FerrisPad asks Windows only when a Shift comes up that would set an order, with the
keyboard in the text: never in ordinary typing, and nothing runs while idle. (The first
two versions asked at every release of a key; found in the review.) There is no hook on
the keyboard and no timer. On Linux and macOS only the first rule is new.

*Why `GetAsyncKeyState`.* `GetKeyState` and `GetKeyboardState` follow the key messages
FerrisPad gets, and the press of Esc is not among them. The later release of Esc may
never come, and waiting for it needs a timer.

*Which keys.* All but Ctrl, Shift and the mouse's buttons, and without the codes 0xF0 to
0xFD. Those are states of Japanese keyboards, and one of a pair may always read as
down, which would stop the switch for good. Not tried on such a keyboard.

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

Tests added after the review: when Windows is asked, that a cancel meanwhile counts, which
key codes count, the release of Right Ctrl, and a Shift that repeats after the release of
Esc. Each of the three changes to the code that no test had found fails one now, and so
does asking at every release.

### Known limits

- A letter still held from typing when Ctrl + Shift goes down, and released before
  Shift comes up or held on, now cancels the switch. Before, it did not. Pressing
  Ctrl + Shift again works.
- A key that Windows believes to be down, though nobody holds it, stops the switch until
  that key is pressed and released. Seen in the VM, where simulated keys were dropped.
- FerrisPad late to read the keys, two short gaps. Shift, Ctrl and then Esc all up before
  it reads them: the next message is Ctrl's, and the order still changes. Ctrl + Shift
  alone and a letter right after: the letter is down by then, and the switch is lost.
- A program that takes both the press and the release of a key with a keyboard hook of
  its own: FerrisPad may learn of neither. Not tried.

The third rule came from the measurements. With the first two alone, 1 of 8 runs of
Ctrl + Right Shift + K, Shift up first, changed the order in a slow moment of the VM: K
was up again when FerrisPad read the release of Shift (`down []`).

### In the VM

How often the reading order was the right one, keys 40 ms apart, read from the status
bar. "K" is registered by another program. After: `0c99fef7`, before the
review, half of the runs with all four processors of the VM busy.

| Keys | Before | After |
|---|---|---|
| Ctrl + Right Shift + Esc | 0 of 5 | 10 of 10 |
| Ctrl + Right Shift + Esc, Shift up first | 0 of 5 | 10 of 10 |
| Ctrl + Right Shift + Esc, Ctrl up first | 0 of 5 | 10 of 10 |
| Ctrl + Left Shift + Esc | 0 of 5 | 9 of 9 |
| Ctrl + Left Shift + Esc, Shift up first | 0 of 5 | 9 of 9 |
| Ctrl + Right Shift + K | 0 of 5 | 10 of 10 |
| Ctrl + Right Shift + K, Shift up first | 0 of 5 | 10 of 10 |
| Ctrl + Left Shift + K | 0 of 5 | 10 of 10 |
| Ctrl + Left Shift + K, Shift up first | 0 of 5 | 10 of 10 |
| Ctrl + Right Shift alone | 5 of 5 | 10 of 10 |
| Ctrl + Left Shift alone | 5 of 5 | 10 of 10 |
| Ctrl + Right Shift held for a second, Ctrl up first | 5 of 5 | 10 of 10 |
| Ctrl + Left Shift held for a second, Ctrl up first | 5 of 5 | 10 of 10 |

- Two runs are left out (the 9s): Windows drops keys sent by a program while Task
  Manager, which has more rights, is in front. Esc stayed down in the VM, and the order
  to start from could not be set. The keys of a real keyboard are not dropped.
- Ctrl + each Shift alone, 30 times each, with `master` and with the first two rules:
  all right. In one earlier series, with no log and one look at the status bar, 1 of 5
  presses of Ctrl + Left Shift alone was read as not done. The cause is not known; it
  did not come back in 48 logged presses. A key left down by the step before is a
  candidate, not proven.
- `windows/reading-order-keys.sh` (T0232), on CI's build of `b4a70690`: its 13 results are
  those of T0232's ticket, also with held keys and a moving mouse.
- `windows/task-manager-keys.sh`: the eight shots, of `master` and of CI's build of
  `b4a70690`, are on the PR page. Run by itself with `winvm.sh scenario`, as above.

## Approved (2027-01-01)

The user approved the PR and its merge.
