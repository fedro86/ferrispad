---
id: T0278
title: In a file with Windows line endings the cursor never stands inside a line ending
status: done
created: 2027-01-02
severity: severe
area: robustness
release: 1.0.0
depends-on: [T0220, T0229]
issue: 575
---

## Goal

A Windows line ending is two bytes, CR and LF. The editor treats the CR as a character of the
line that is not drawn, so the cursor stops between the two. Typing at the end of a line then
breaks the line ending, and Save writes it to the file. In a file `hello` CRLF `world` CRLF:

| What is done | What is in the file after Save |
|---|---|
| End, or a click right of the text, or Right six times, then X | `hello` CR `X` LF `world` CRLF |
| End, Enter, X | `hello` CR CRLF `X` LF `world` CRLF |
| Backspace at the start of line 2 | `hello` CR `world` CRLF |
| Delete at the end of `hello`, before the CR | `hello` LF `world` CRLF |

Every file that Windows Notepad wrote is such a file.

## In scope

- CR LF is one step and one thing to delete for the editor: the Left and Right keys, End, Up
  and Down, a click, a drag, the word keys, Backspace, Delete, and the same with Shift. The
  cursor and both ends of a selection made by the user never stand between the two.
- Typing, Enter, paste and drop at the end of a line go before the line ending and leave it
  whole. The column and the count of a selection there are those of the text on screen.
- The same in the right-to-left order, in lines with right-to-left text, with and without word
  wrap, and in an editable pane of a split view.
- A position that comes from elsewhere (session restore, Undo, Find, Go To Line, a plugin,
  MCP) does not put the cursor between the two.
- A lone CR (Macintosh line endings, or one inside a line) and a lone LF act as before.

## Out of scope

- Keeping the text with LF only and converting it at Save.
- Repairing line endings that an earlier version has broken: Format → Line Endings does it.

## How to test

### Regression tests (red first)

A UI test that sends the keys and clicks of the table above, and the others of In scope, to the
real editor with `hello\r\nworld\r\n`, and compares the text. Before the fix it fails with the
texts of the table. The random tests (`tests/random_actions.rs`, `tests/rtl_random_ui.rs`) get
the rule "no cursor and no end of a selection between CR and LF", with files that have CRLF, and
"no lone CR or LF appears in a file that had none".

### By hand

1. `printf 'hello\r\nworld\r\n' > /tmp/crlf.txt`, open it in FerrisPad.
2. End: the status bar says Ln 1, Col 6. Type X, save.
3. `od -c /tmp/crlf.txt`: `hello X \r \n world \r \n`.
4. Press Delete at the end of line 1: the lines join. Undo. Backspace at the start of line 2:
   the same.

## Acceptance criteria

- [x] No way of editing in the table, or in In scope, leaves a lone CR or LF.
- [x] The cursor moves over a line ending in one step, in both directions, in both orders.
- [x] Files with LF, and with lone CRs, behave as before.
- [x] Typing and moving in a long line cost what they did (measured).
- [x] The regression tests failed before the fix, for the bug's reason.
- [x] `scripts/gates.sh` green, zero warnings (1676 tests passed, 0 failed); CI green on every platform.

## Affected files

- FerrisPad's copy of FLTK (fltk-sys-ferrispad): `Fl_Text_Buffer.cxx`, `Fl_Text_Display.cxx`,
  `Fl_Text_Editor.cxx`, and its pin in `Cargo.toml`, `Cargo.lock` and the notices
- `tests/`

## Notes

- Found on 2027-01-02 in the review of #573 (T0277): with the cursor after End, a selected
  `hello` was counted as 6 characters.
- 0.9.11 does the same: see *What was done*.

## What was done

**The rule.** One function in FerrisPad's copy of FLTK, `Fl_Text_Buffer::cursor_align()`,
takes a position between a CR and its LF to the one before the CR. A second one,
`next_cursor()`, is `next_char()` that goes over both. They are used where the cursor's
position is set or found:

- `insert_position()`: End, Up, Down, Left, the word keys, and every position from
  outside (session restore, Undo, Find, Go To Line, a plugin, MCP);
- after each edit, since an edit can put a CR before an LF;
- `xy_to_position()`: a click, a drag and a drop;
- Right, Backspace, Delete, a double click at the end of a line, and the steps by screen
  order in the right-to-left code;
- overstrike mode, which stops before a CR LF as it does before an LF, and counts a pasted
  one as one character (before, it replaced one character more than in an LF file);
- the right button: a click beside a line is told from one on a word also before a CR LF;
- Shift with a key on a selection that the application made.

**Why not in `next_char()` and `prev_char()`.** The search for a newline, the table of the
rows and the word wrap walk with them and need each newline to have a position of its
own. They count bytes as before, and so do undo, the styles, highlighting and Find.

**The fork**: tag `1.5.24-ferrispad.48` (`3f2c54a3`), two commits on `.46`, the tag master
pinned. +53 / -16 lines in five files, notices included.

**Found in review.** In the first version, a right click beside a line with CR LF selected
the line ending, and Cut or Paste in the menu joined the two lines: `xy_to_position()` gives
the place before the CR there, and `handle_rmb()` looked for an LF. On master this was so only
in right-to-left text, with half of the ending.

**What was looked at then**: every caller of `xy_to_position()` and every test for a line ending
at a position.

- `Fl_Text_Display.cxx`: the press of the left button (one, two and three clicks, with Shift, on
  a selection), the drag and its scrolling, the release, `in_selection()` (called by no one),
  the right button. Only the last one looked for an LF. The other tests for `\n` are in the row
  table and in the wrap, which need the LF's own place.
- `Fl_Text_Editor.cxx`: the middle button, a drop from outside, and the right button, which is
  the same function.
- `Fl_Text_Display_bidi.cxx`: `bidi_on_selection()` asks for the place after the CR when the
  click is beside the line: inside the selection when the whole ending is, so the answer is
  that of an LF file. The rest finds the ends of lines and leaves the CR out.
- `Fl_Text_Buffer.cxx`: the start and the end of a line or of a word. A triple click takes the
  line with its ending.
- FerrisPad: it asks FLTK for no position under the mouse. The split view passes the right
  button to the same function, and puts the text back in a read-only pane; the viewer of large
  files is a text display with FLTK's own mouse. The searches for `\n` in the current line,
  the status bar, the colours of a diff, highlighting and Go To Line find the start of a line
  or its end.

**The look.** The place before the CR and the one after it are the same on screen, in both
reading orders: the test checks it. In the shots of the End key only the column differs.

**0.9.11 does the same.** It has the FLTK of crates.io, without the fork. Shot with the same
scenario: the same columns, and the typed X is not shown there either. What is after a lone CR
in a line is not drawn, so on master too the X is in the file but not on screen. Enter in
0.9.11 types an LF, which ends the line with the CR that was there; the line typed after
it then ends with a lone LF.

**Not changed.** Find with a regular expression can still select a lone half of a line
ending (`\r` or `\n`): it is what was searched for. Typing over that selection, or
Replace, replaces that half. In an editable pane of a split view Enter types an LF, as
before; the line endings around it stay whole.

## Checks

`tests/crlf_one_step_ui.rs`: 53 cases with real keys, clicks, drags, a drop and the menu of the
right button, in Latin and Hebrew text, both paragraph directions, with and without wrap, and in
an editable pane. Then 40 pairs of 25 random steps, right clicks and overstrike mode
included: a text with LF and the same one with CR LF have to stay the same, with the cursor and
the selection at the same places (a shorter form of the reviewer's comparison). On master's FLTK
253 checks fail, 219 in the cases and 34 of the 40 pairs; the first ones have the texts of the
table:

```
"|A⏎B⏎" End, x:                    "hello\rx\nworld\r\n", not "hellox\r\nworld\r\n"
"|A⏎B⏎" a click beside it, x:      "hello\rx\nworld\r\n", not "hellox\r\nworld\r\n"
"|A⏎B⏎" End, Enter, x:             "hello\r\r\nx\nworld\r\n", not "hello\r\nx\r\nworld\r\n"
"A⏎|B⏎" Backspace:                 "hello\rworld\r\n", not "helloworld\r\n"
"A|⏎B⏎" Delete:                    "hello\nworld\r\n", not "helloworld\r\n"
```

On the first version of the fix (`.47`) 65 fail: the right button's, in this form, the paste in
overstrike mode, and 10 pairs.

```
"A⏎|B⏎" right click beside line 1, Cut:       "helloworld\r\n", not "hello\r\nworld\r\n"
"A⏎|B⏎" the same, Paste of x:                 "helloxxworld\r\n", not "hello\r\nxxworld\r\n"
"A⏎|B⏎" the same, Escape:                     the line ending is selected, not nothing
```

With the fix all pass, and 1,500 pairs once by hand (`CRLF_TWINS=1500`). Without the
alignment after an edit the case that pastes `x` CR before an LF fails, in all nine places.

The new rules of the random tests fail on master too: `random_actions` in seed 1, `3 is inside a CR LF`;
`rtl_random_ui` with 63 problems. With the fix all pass; also, once by hand, 800 other
sequences of `random_actions` (40,000 actions) and 1,500 lines of `rtl_random_ui`.

The time from a key to the drawn window (`tests/draw_timing_keys.rs`, release, the two
builds in turn, the best median of four runs), before and after:

| Text | Right | A letter typed |
|---|---|---|
| code, LF | 3.18 / 3.07 ms | 3.18 / 3.20 ms |
| code, CR LF | 3.35 / 3.04 ms | 3.34 / 3.44 ms |
| Latin, lines of 16 KB | 24.0 / 25.4 ms | 31.1 / 31.5 ms |
| Arabic, lines of 16 KB | 16.0 / 16.2 ms | 28.9 / 29.2 ms |
| Latin, one line of 1 MB | 219 / 222 ms | 394 / 402 ms |

Over all 54 measures of keys the mean is 1 % more, and the single ones go from 12 % less
to 14 % more: the noise of the machine.

The case test leaves out the arrow keys in Latin text in a right-to-left paragraph, and a click
beside a line that reads against its paragraph: they mean other places there.

Shots: `docs/pr/scenarios/crlf-one-step.sh`, light and dark, against master and 0.9.11.

## Not checked

- Windows, macOS and Wayland by hand.
- Draft PR #576.

## Approved (2027-01-02)

The user approved the PR and its merge, with the choices the page marks.
