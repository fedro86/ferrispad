---
id: T0235
title: Drive the editor with random actions and check rules that must always hold
status: review
created: 2026-12-27
severity: ~
area: process
release: 1.0.0
depends-on: [T0223, T0226]
issue: 499
---

## Goal

The UI tests follow paths someone thought of. Defects that need an unusual
mix of actions slip through: in the review of T0223, a word retyped and then
undone left a wrong column in the status bar, and only a reviewer's
reasoning found it. A test that performs random actions on the real editor,
and checks after each one the rules that must always hold, finds that kind
of defect by itself. It matters most for right-to-left text, where Latin,
Arabic, wrapping and selections combine in many ways.

## In scope

- A UI test on the real main window that performs a random sequence of
  actions: type, delete, move, select, click, undo and redo, paste, switch
  tab, change zoom, toggle word wrap. The text mixes Latin, accents, Arabic,
  Hebrew, digits, emoji, tabs and both line endings.
- Rules checked after each action:
  - the status bar's line, column and selection count match a plain count
    over the buffer's text;
  - the cursor and the selection's ends are inside the text and on a
    character boundary;
  - after a move or an edit, the cursor is inside the visible text area;
  - a click at the cursor's place on screen puts the cursor back there, or
    at the other position that shares that place.
- Rules checked at the end of a sequence: undoing everything gives the first
  text back, and saving then opening gives the same text.
- Fixed seeds in the gates, so a run is repeatable, and a bounded time
  (about 20 seconds). A failure prints its seed and its list of actions,
  shortened by leaving out the actions it does not need.
- An ignored variant that takes a seed count from the environment, for long
  runs by hand.

## Out of scope

- An external tool: Bombadil and the like drive web pages or terminals, not
  a native FLTK window.
- Plugins, the terminal panel, dialogs, files over the large-file limits.
- Fixing what it finds: each defect gets its own ticket. A rule that fails
  on a known defect is left out by name, with that ticket's number.
- The right-to-left reading order of T0231.

## How to test

```bash
FERRISPAD_GATES_CMD='nix develop -c cargo test --test random_actions' scripts/gates.sh
```

- Green on the head, twice, with the same actions both times.
- It can fail: for each rule, break the code on purpose (for example, count
  bytes in `src/ui/status_bar.rs`), run it, and record in the ticket the
  seed and the shortened list of actions it prints. Then undo the break.
- It finds a real one: with the column refresh of T0223 reduced to the text's
  length only, it finds the undo case by itself in a long run. Record how
  many sequences that took.
- One long run (at least 10 minutes) on the final head: record the number
  of actions, and every defect found.

## Acceptance criteria

- [x] Each rule was seen failing on code broken on purpose.
- [x] The same seed gives the same actions, on the Linux host and in CI.
- [ ] The run in the gates takes about 20 seconds at most.
- [x] No new dependency in the released binary.
- [ ] The long run is recorded (done), and each defect it found has a ticket
      (the coordinator opens them).
- [ ] `scripts/gates.sh` green, zero warnings; CI green on every platform.

## Affected files

- `tests/random_actions.rs` (new), `tests/support/`
- `tests/rtl_random_ui.rs`: uses the shared helpers

## What was done

`tests/random_actions.rs` builds the real main window (640x300), the app's
state and its editor as `main.rs` does, opens two small files in two tabs, and
performs 50 random actions on them. Keys, clicks and drags are X events sent to
the window. The menu commands are the app's own Messages, and the test handles
all messages with the code of the app's loop, `src/dispatch.rs`. Nothing in
`src/` changed and there is no new dependency.

- **Letters with no key** (Arabic, Hebrew, an emoji, a mark) are typed too: the
  test gives them a free key of its private X server.
- **A sequence is made from its seed before it runs**, so the same seed gives the
  same texts and actions everywhere. The highlighting that the app starts 50 ms
  after an edit runs at once in the test: with the wait, a run could not be
  repeated.
- **Eight rules**: STATUS, INSIDE, VIEW, CLICK and ARROW after each action; UNDO,
  REDO and SAVE at the end, in each tab.
- ARROW is `arrow_problem` from T0229 ("Left always goes left on screen"). T0229
  landed first, so its rule is used here.
- CLICK is checked twice: with real clicks at the cursor, and after each action
  with FLTK's function that says where a click would go.
- **A failure is made shorter** by leaving out actions, lines and characters, for
  at most a minute, and is printed with its seed.
- The generator of random lines and the steps of composed characters moved from
  `tests/rtl_random_ui.rs` to `tests/support/`, where both tests use them.
- The gates run 30 sequences (1500 actions). `rules_hold_after_many_random_actions`
  is ignored, and takes FERRISPAD_RANDOM_SEQUENCES and FERRISPAD_RANDOM_SEED.

**What is left out** has a comment at its place in the test, with the ticket's
number where there is one: T0239 (the cursor of a new tab), T0242 (Undo and Redo
of the menu) and T0243 (a press beside a line). The reading order of T0231 stays
left to right here; the right-to-left one is left for later.

### Each rule was seen failing

Each break was a change of one place in the app, undone after the run. The
output is that of `rules_hold_after_random_actions`.

| Rule | The break | Seed | What it printed, shortened by the test |
|------|-----------|------|------------------------------|
| STATUS | the column counts bytes (`status_bar.rs`) | 1 | `Type('،')`: "Ln 1, Col 3", not "Ln 1, Col 2" |
| INSIDE | Enter puts the cursor one byte too far (`editor_container.rs`) | 7 | text "ـ"; `Key("Ctrl+Tab")`, `Key("Return")`: 2 is not between two of the 3 bytes |
| VIEW | Enter does not scroll to the cursor | 30 | 7 empty lines; `Return`, `WordWrap`, `Shift+Page_Down`, `Return`, `Ctrl+z`, `Return`: the row of the cursor, at 9, is out of view |
| CLICK | releasing the button moves the cursor right | 1 | text "e"; `ClickCursor`: a click on the cursor, at 0, puts it at 1 |
| ARROW | Left is FLTK's own move, in the file's order | 2 | text "\u{64f}ح"; `Key("Left")`: Left goes from position 0 to 2, both at x 56 |
| UNDO | Enter is not recorded | 1 | `Key("Return")`: the text is "\n", not "" |
| REDO | Ctrl+Shift+Z does nothing | 1 | `Type('"')`: the text is "", not "\"" |
| SAVE | saving writes LF for CRLF (`text_ops.rs`) | 1 | text "\r\n", no action: the text is "\n", not "\r\n" |

**A real one, found alone.** With the status bar's refresh of T0223 reduced to the
text's length (`(id, buf.length())` in place of the text's version), the long run
from seed 1 found the undo case at sequence 161, about 8,000 actions:

```
STATUS, seed 161: after action 6: "... Ln 1, Col 3 ...", not "Ln 2, Col 2"
  a.txt: ""
  b.rs: "\u{200f}\n"
  1. DoubleClick(74, 435)
  2. Type('(')
  3. Key("Right")
  4. ShiftClick(8, 898)
  5. Type('ם')
  6. Key("Ctrl+z")
```

It then found it again at seeds 314 and 326.

### Long runs

On the committed test, with `master` at 34d23641 merged in, on the Linux host under
a 4 GB memory limit, while other builds ran on the same machine:

| Seeds | Actions | By Left and Right | Time | Failures |
|-------|---------|-------------------|------|----------|
| 31001–31600 | 30,000 | 2,379 | 674 s | 0 |
| 32001–32600 | 30,000 | 2,394 | 576 s | 0 |
| 33001–33600 | 30,000 | 2,359 | 902 s | 0 |

Before them the test ran for about two hours on earlier versions of itself, in
runs of a few minutes to half an hour. What those runs found is reported to the
coordinator, for tickets of their own. The test leaves these cases out, each
with a comment. The case of seed 26 (the cursor beyond the edge in a scrolled
line with right-to-left text) is gone with T0230.

The 1500 actions of the gates took 12 s with the machine free, and 16 to 50 s
with other builds running. Two runs in a row did the same 1500 actions.

## Notes

- Size: M (2–4 days).
- Asked by the user on 2026-12-27, after asking whether Bombadil is used
  here. The idea is property-based testing.
- FLTK pins its UI thread to the first thread that creates a window: one
  test function, as in the other UI tests.
- A small seeded generator in `tests/support/` is enough; a crate such as
  `proptest` is worth it only if shortening the failures by hand gets
  complicated.
- If a finding looks like a security defect, `.agents/rules/security-fixes.md`
  applies: it is not written in this ticket.
