---
id: T0155
title: winvm move works as a run's first pointer command
status: done            # todo | review | done
created: 2026-11-30
severity: minor
area: process
release: 0.9.11
depends-on: []
issue: 314
---

## Goal

`winvm.sh move X Y`, used as the first pointer command of a run, hangs and
fails with "QEMU wrote no …/size.png" (ferrispad-3b, 2026-11-30, while
shooting T0153). `cmd_move` runs `abs_json "$1" "$2" | qmp_session`: the
right side's `socat` opens the run's single QMP connection while the left
side's `screen_size` still needs one for its screendump, so the screendump
never runs. `click_at` computes its coordinates before it opens the session,
so it is not affected.

## In scope

- `cmd_move` computes the absolute coordinates (and the screen size) before
  it opens the QMP session, as `click_at` does. Better still, both share one
  helper, so no pointer command pipes a QMP-using producer into
  `qmp_session`.
- A selftest line, red on the current code: with QMP stubbed as a socket
  that accepts one connection at a time, `move` as the first pointer command
  finishes and sends one absolute move. Name the line and its failure in the
  ticket.

## Out of scope

- Other winvm commands, unless they share the same pipe shape (then list
  them and fix them the same way).

## How to test

1. `.claude/skills/winvm/winvm.sh --selftest` (on the host; from the VSCode
   Flatpak terminal through `flatpak-spawn --host bash -lc '…'`). The new
   line is `gui: move as a run's first pointer command reads the screen
   size, then moves`. Its QMP stub serves one connection at a time, as
   QEMU does (socat `fork` with every handler under one `flock`), answers
   every command, and writes a 1280x800 PNG header for a screendump; no
   screen size is cached, so `move 639 399` needs a screendump first.
   - On master: `FAIL  gui: move as a run's first pointer command: move:
     failed: winvm: QEMU wrote no /tmp/tmp.UXdHH92q0r/run/size.png (0 moves
     sent)`, exit 1 (`T0155.saved/selftest-red.txt`).
   - On the branch: `ok`, 44 lines ok and none failed, exit 0
     (`T0155.saved/selftest-green.txt`). No stub process is left behind.
2. Live, once: `up`, `move 640 400` as the first pointer command, `shot`,
   `down`. Expected: `move` exits 0 and the pointer's tip is at (640, 400)
   in the shot (`T0155.saved/after-move.png`, `live.log`); nothing left.
3. `scripts/gates.sh` green.

## Acceptance criteria

- [x] `move` as the first pointer command works.
- [x] The selftest line is red before the fix and green after it.
- [x] `scripts/gates.sh` green.

## As built

- `click_at` became `pointer_at X Y [BUTTON [COUNT]]`: it computes every
  line (the absolute move, then COUNT clicks) before it opens the QMP
  session, as `click_at` did. `cmd_move` is `pointer_at X Y left 0`;
  `click`, `dclick`, `rclick` and `focus` call it as before. No command
  pipes a producer into `qmp_session` any more.
- Other pipes into `qmp_session` checked: `screen_size` and `cmd_shot`
  pipe a `printf` (no QMP); `cmd_key` and `cmd_type` compute their lines
  first and use `<<<`. None has the shape.
- `SKILL.md` says why (QEMU serves one QMP session at a time).
- `docs/pr/scenarios/windows/tab-bar-shapes.sh` (T0153): its comment said
  `move` blocks; it now says the click stays as when T0153 was shot.

## Affected files

- `.claude/skills/winvm/winvm.sh`: `pointer_at`, `cmd_move`, the selftest
  line.
- `.claude/skills/winvm/SKILL.md`: the one-session note.
- `docs/pr/scenarios/windows/tab-bar-shapes.sh`: a comment.

## Notes

- Process only: not in the CHANGELOG, and it does not hold 0.9.11-rc.2.

## Review

ferrispad-90 approved 1495b05 with no findings: its selftest gives 44 ok;
with only the old `cmd_move` put back the new line fails ("QEMU wrote no
…/size.png (0 moves sent)"); `move` now goes through the same
compute-first path as `click`.

## User verification

The user verified it on 2026-12-01 ("ok 317").
