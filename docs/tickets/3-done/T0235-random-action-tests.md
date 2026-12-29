---
id: T0235
title: Drive the editor with random actions and check rules that must always hold
status: done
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
- [x] The run in the gates takes about 20 seconds at most.
- [x] No new dependency in the released binary.
- [x] The long run is recorded (done), and each defect it found has a ticket
      (the coordinator opens them).
- [x] `scripts/gates.sh` green, zero warnings; CI green on every platform.

## Affected files

- `tests/random_actions.rs` (new), `tests/support/`
- `tests/rtl_random_ui.rs`: uses the shared helpers
- `tests/edit_menu_ui.rs`: T0242's test, moved here from `src/dispatch.rs`

## What was done

`tests/random_actions.rs` builds the real main window (640x300), the app's
state and its editor as `main.rs` does, opens two small files in two tabs, and
performs 50 random actions on them. Keys, clicks and drags are X events sent to
the window. The menu commands are the app's own Messages, and the test handles
all messages with the code of the app's loop, `src/dispatch.rs`. No code of the app in
`src/` changed and there is no new dependency.

- **Letters with no key** (Arabic, Hebrew, an emoji, a mark) are typed too: the
  test gives them a free key of its private X server.
- **A sequence is made from its seed before it runs**, so the same seed gives the
  same texts and actions everywhere. The highlighting that the app starts 50 ms
  after an edit runs at once in the test: with the wait, a run could not be
  repeated.
- **Ten rules**: STATUS, INSIDE, VIEW, CLICK, ARROW, EDIT and PANIC after each
  action; UNDO, REDO and SAVE at the end, in each tab.
- EDIT: Cut, Copy, Paste and Select All, by key and from the menu, do to the text
  and the selection what their names say.
- PANIC: fltk-rs catches a panic in a callback and drops it, so the test records
  every panic with a hook and looks for one after each action.
- ARROW is `arrow_problem` from T0229 ("Left always goes left on screen"). T0229
  landed first, so its rule is used here.
- CLICK is checked twice: with real clicks at the cursor, and after each action
  with FLTK's function that says where a click would go.
- **A failure is made shorter** by leaving out actions, lines and characters, for
  at most a minute, and is printed with its seed. The whole list is printed
  before that, so that nothing that happens while it is made shorter can lose it.
- **Nothing runs for ever**: 200 undos in a tab and 10,000 messages for one action
  are failures.
- The generator of random lines and the steps of composed characters moved from
  `tests/rtl_random_ui.rs` to `tests/support/`, where both tests use them.
- **Only on a private display**: `display_available()` now says no without
  FERRISPAD_REQUIRE_UI_TESTS=1, which the gates and CI set, so a bare `cargo test`
  on a desktop skips every UI test that asks it instead of opening windows there.
  `add_keys` refuses to run too: it changes the keyboard of the X server.
- **One sequence in four starts with word wrap off and long lines** (the seeds that
  divide by 4). Without them the 30 sequences of the gates never scrolled the view
  sideways; now it is scrolled after 60 of their 1500 actions.
- The gates run 30 sequences (1500 actions), and CI, where the variable CI is set,
  100. `rules_hold_after_many_random_actions`
  is ignored, and takes FERRISPAD_RANDOM_SEQUENCES and FERRISPAD_RANDOM_SEED.

**What is left out** has a comment at its place in the test, with the ticket's
number where there is one: Redo after an Undo and new typing (T0248), and the
selection that the menu's Undo and Redo leave (T0256: the test drops the selection
first). An exemption goes when its ticket lands. With no ticket yet: the Tab key does
not scroll to the cursor; with wrap off, neither does a click that leaves it beside the
text area; and a mark typed after a digit can leave it a few pixels left of a view
scrolled sideways. The end of a line with right-to-left text or with some emoji may be
up to two rows' heights beside the view: how much depends on the fonts. The 100
sequences of CI hold with this host's fonts, with DejaVu alone, and with Noto Sans and
Noto Sans Mono alone. The reading order of T0231 stays left to right here; the
right-to-left one is left for later.

### Since the review: merged with the tickets that landed before it

T0239, T0242, T0243 and T0246 cured what the test left out, so their exemptions are
gone. Each case now runs. In seeds 1–120:

| Ticket | What runs now | Times | With the cure taken out |
|--------|---------------|-------|-------------------------|
| T0239 | a tab opens with the cursor of the last one wherever it is | every sequence | INSIDE, seed 1 |
| T0242 | the menu's Undo and Redo show the change | 54 | VIEW, seed 4: `WordWrap`, `Paste`, `MenuUndo` |
| T0243 | a drag that starts in the selection drags its text | 8 | not tried: the cure is in the fork of FLTK |
| T0246 | zoom keeps the cursor in view | 186 | VIEW, seed 59: `Page_Down`, `Ctrl+equal` |
| T0246 | word wrap keeps the cursor in view | 196 | VIEW, seed 13: `WordWrap`, `Paste`, `WordWrap` |
| T0246 | a page, a paste, a change of tab, Undo and Redo in a view scrolled sideways | 37 | not tried: the cure is in the fork of FLTK |

- The random lines have the bidi controls that T0228 added to `rtl_random_ui`, so a seed
  gives another sequence than before. The tables below were made again.
- T0242's test was a module of `src/dispatch.rs`. This test includes that file, and
  would have run it in a second thread, which FLTK does not allow: it is now
  `tests/edit_menu_ui.rs`, unchanged.

**What no rule sees:** that a key does nothing (the menu's Undo, for one), that
Enter types LF in a CRLF file, or that Enter leaves the selected text. The rules
compare the parts of the app with each other; only EDIT knows what a command is
for.

### Each rule was seen failing

Each break was a change of one place in the app, undone after the run. The
output is that of the 30 sequences of the gates, or for seeds 32 and 42 of a longer
run: CI's 100 sequences include them.

| Rule | The break | Seed | What it printed, shortened by the test |
|------|-----------|------|------------------------------|
| STATUS | the column counts bytes (`status_bar.rs`) | 1 | `Type('،')`: "Ln 1, Col 3", not "Ln 1, Col 2" |
| INSIDE | Enter puts the cursor one byte too far (`editor_container.rs`) | 1 | text "👧"; `Key("Return")`: 2 is not between two of the 5 bytes |
| INSIDE | a tab opens with its cursor one byte too far (`state.rs`) | 1 | text " ا"; `Key("Ctrl+Tab")`: 2 is not between two of the 3 bytes |
| VIEW | Enter does not scroll to the cursor, always or only when the view is scrolled sideways | 32 | a long line; `WordWrap`, `Key("Ctrl+Tab")`, `Type('ح')`, `Key("Return")`: the cursor, at 3, is at x -5, out of 40..640 |
| VIEW | a change of tab does not scroll to the cursor (`state.rs`) | 1 | no action; opening the files: the row of the cursor, at 0, is out of view |
| CLICK | releasing the button moves the cursor right | 1 | text "e"; `ClickCursor`: a click on the cursor, at 0, puts it at 1 |
| ARROW | Left is FLTK's own move, in the file's order | 2 | a mark, then "ح"; `Key("Left")`: Left goes from position 0 to 2, at the same place |
| EDIT | the menu's Cut only copies (`dispatch.rs`) | 23 | text "\nا"; `Drag(...)`, `MenuCut`: the text is "\nا", not "\n" |
| EDIT | Select All leaves the last byte out (`dispatch.rs`) | 3 | text "!"; `MenuSelectAll`: selected None, not Some((0, 1)) |
| UNDO | Enter is not recorded | 1 | `Key("Return")`: the text is "\n", not "" |
| UNDO | Ctrl+Z does nothing | 1 | `Type('"')`: something to undo after 200 times |
| REDO | Ctrl+Shift+Z does nothing | 1 | `Type('"')`: the text is "", not "\"" |
| SAVE | saving writes LF for CRLF (`text_ops.rs`) | 1 | text "\r\n", no action: the text is "\n", not "\r\n" |

**Panics, one of each kind.** Before the review the first left the test green, the
second and the third printed no seed, and with Ctrl+Z dead (above) the test never
ended.

| Where | The break | Seed | What it printed |
|-------|-----------|------|-----------------|
| in a callback | `panic!` in the editor's handler, on Page Down | 2 | PANIC, after action 1: panicked at src/ui/editor_container.rs:96:13: in a callback. `Key("Page_Down")` |
| in the app's own code | `assert!` in the status bar, for a cursor at 7 | 1 | PANIC, at the end, b.rs: panicked at src/ui/status_bar.rs:151:9: outside a callback. `Ctrl+v`, `BackSpace`, `Ctrl+z`, `Delete` |
| while a failure is made shorter | a wrong column in texts over 100 bytes, and an `assert!` that fails in the shorter ones | 1 | STATUS, the failure found first, kept: "Ln 1, Col 1", not "Ln 1, Col 2". A text of just over 100 bytes, `Type('"')` |
| where nothing can unwind | `assert!` in FLTK's event hook (`layout_shortcut.rs`), on Page Down | 2 | the process ends: "a panic in seed 2: panicked at src/ui/layout_shortcut.rs:70:5". No list: the seed gives it |
| messages without end | Word Wrap sends itself again | 2 | PANIC, after action 11: the messages never end: ToggleWordWrap. The list is not shortened: the app stays broken |

A crash inside FLTK ends the process with no message of the test. With
`--nocapture` the last seed printed is the one that ran.

**A real one, found alone.** With the status bar's refresh of T0223 reduced to the
text's length (`(id, buf.length())` in place of the text's version), the run from
seed 1 finds the undo case at sequence 42, after about 2,100 actions: within the
100 of CI, not within the 30 of the gates.

```
STATUS, seed 42: after action 4: "... Ln 1, Col 2 ...", not "Ln 2, Col 1"
  a.txt: ""
  b.rs: ""
  1. Key("Return")
  2. Key("BackSpace")
  3. Key("Tab")
  4. Key("Ctrl+z")
```

### Long runs

On the final test, merged with T0234 and T0237, on the Linux host under a 4 GB memory
limit, while other builds ran on the same machine:

| Seeds | Actions | By Left and Right | Scrolled sideways | Failures |
|-------|---------|-------------------|-------------------|----------|
| 5001–6200 | 60,000 | 5,982 | 3,524 | 0 |
| 1–100, only DejaVu installed | 5,000 | 567 | 358 | 0 |
| 1–100, only Noto Sans and Noto Sans Mono installed | 5,000 | 568 | 487 | 0 |

The long run was split in eight parts at the same time, of four minutes each. Before the
merge, 120,000 actions had no failure either; with the two Noto fonts alone, 2 of 400
sequences failed the VIEW rule, on long lines that FLTK measures much shorter than it
draws them. So a long run needs fonts for the scripts it types.

The versions before it ran for about three hours. What they found is reported to
the coordinator, for tickets of their own. The test leaves these cases out, each
with a comment. The case of seed 26 (the cursor beyond the edge in a scrolled
line with right-to-left text) is gone with T0230.

The 1500 actions of the gates took 9 s, and up to a minute with many other
builds running. Two runs in a row did the same 1500 actions.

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

## Approved (2026-12-29)

The user approved the PR and its merge.
