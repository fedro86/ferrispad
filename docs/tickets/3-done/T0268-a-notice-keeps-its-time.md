---
id: T0268
title: A new notice is not hidden by the timer of the one before
status: done
created: 2026-12-31
severity: moderate
area: ui
release: 1.0.0
depends-on: []
issue: 552
---

## Goal

A notice at the top of the window hides after 4 seconds. The timer of an earlier notice is
never stopped, so it hides a later one too early: after a start with a restored session, a
plugin's message was gone after 0.1 seconds. Messages such as "Not reloaded" can go
unseen.

## In scope

- Each notice stays its whole time, whatever was shown before it.
- One timer at most is running, and none when no notice is shown.
- The same check for the other place that hides something after a time, if there is one.

## Out of scope

- How long a notice stays, how it looks, or a queue of several notices.

## How to test

### Regression test (red first)

A notice, then a second one shortly before the first would hide.

- Before: the second is hidden by the first one's timer. After: it is there until its own
  time is over. The test tells the time itself, or uses short times, so that a busy
  machine does not make it red.

### By hand

1. Save a session, start FerrisPad with it and do at once something that shows a notice.
2. Expect the notice to stay about 4 seconds.

## Acceptance criteria

- [x] A notice is never hidden before its own time.
- [x] No timer runs when no notice is shown.
- [x] The regression test failed before the fix, for the bug's reason.
- [x] `scripts/gates.sh` green, zero warnings; CI green on every platform.

## Affected files

- `src/app/infrastructure/defer.rs` (`HideTimer`)
- `src/ui/toast.rs`, `src/ui/diagnostic_panel.rs`, `src/dispatch.rs`
- `tests/notice_time_ui.rs`
- `docs/pr/scenarios/notice-time.sh`, its plugin `plugins/notice-demo` and its
  line in the README

## Notes

- Found while working on T0262 (PR #546).
- In 1.0.0 by the user's decision of 2026-12-31.

## What was done

**The cause.** Every notice started a timer of 4 seconds and nothing stopped it.
"Restoring session..." is hidden as soon as the restore is done, but its timer
went on and hid the notice shown next.

**The other place.** The green "All checks passed" bar of the diagnostics panel
hides after 5 seconds in the same way, and had the same defect. It has the same
cure. No other timer in the app hides something.

**The fix.** `HideTimer`, a small type in `defer.rs`, holds the one timer of a
notice or of the bar.

- A new notice stops the timer of the one before and starts its own.
- Hiding the notice stops its timer, so none runs when nothing is shown. For the
  bar, a list of problems that takes its place stops it too.
- A timer sends a message, and on a busy machine that message can be handled
  after a newer notice was shown. While the timer of the notice on the screen
  still runs, such a message is from an earlier one, and is ignored. When that
  timer goes off, however late, the notice is hidden.

**The red test**, `a_notice_stays_its_whole_time`, in the real main window with
the real times. It shows and hides a first notice as the session restore does,
then shows two more, 0.4 seconds apart, and the same for the bar. Before the fix:

```
the notice was hidden after 3.2 s of 4
the notice: 3 timers went off, not 1
the green bar was hidden after 4.2 s of 5
a late message of an earlier notice hid the new one
a late message of an earlier green bar hid the new one
```

With the timers stopped but the late message not ignored, the last two lines
still fail. After the fix the test passes, in 5.8 seconds. It fails only when
something is hidden too early, so a slow machine does not make it red.

**After the review.** The test took the time after the last timers had started,
so a pause of the process just there made it red: with a sleep of 150 ms, "the
notice was hidden after 3.9 s of 4". It now takes the time before they start, and
the same sleep before or after that line leaves it green. The test also asks
whether a timer still runs once nothing needs it. These faults, put into the code
one at a time, each make it fail:

| Fault | What the test says |
|---|---|
| no `stop()` in `Toast::hide` | a timer runs after the notice is hidden |
| no `stop()` in `DiagnosticPanel::hide` | a timer runs after the bar is hidden |
| no `stop()` for a list of problems | a timer runs after a list took the bar's place |
| `stop()` removes no timer | 3 timers of the notice went off and 4 of the bar, not 1 |
| the same, and late messages not ignored | also the notice and the bar hidden too early |

**A small change of the bar.** When the user hides the green bar with View >
Diagnostics Panel and shows it again within the 5 seconds, it now stays until it
is hidden again. It already did when shown again later. Before, the old timer
hid it.

**In the app** (`notice-time.sh`, X11, light and dark, font 16 and 18): 3 seconds
after a second notice, which came 3 seconds after the first, both the notice and
the bar are there; before the fix both were gone. When their time is over the
window is, byte by byte, the same picture before and after the fix.

## Approved (2027-01-01)

The user approved the PR and its merge.
