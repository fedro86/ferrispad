---
id: T0251
title: Save As asks before it replaces another file
status: done
created: 2026-12-29
severity: severe
area: files
release: 1.0.0
depends-on: [T0236]
issue: 521
---

## Goal

On Linux, Save As onto a file that already exists replaces it and asks nothing. The
file chooser is never told to ask, and FerrisPad's own chooser, used where neither GTK nor
zenity is there, has no question either. Windows and macOS ask.

## In scope

- With each of the three choosers (GTK, zenity, FerrisPad's own), Save As onto an
  existing file asks once, and only once, before it replaces it. The default answer keeps
  the file.
- After No the user can choose another name, or cancel; nothing was written.
- Every other place that asks for a name to save to (a theme, a session, an export, if
  any) follows the same rule.

## Out of scope

- Save As onto the tab's own file changed by another program: T0236 asks there, and the
  two questions must not both come up.

## How to test

### Regression test (red first)

A test of the rule that decides whether to ask, and a UI test with FerrisPad's own
chooser: a file that exists, Save As onto it, No.

- Before: the file has the new text. After: it has the old one until the user says yes.

### By hand

1. `echo old > /tmp/a.txt`, then in FerrisPad a new document, Save As, `/tmp/a.txt`.
2. Expect a question. No: `cat /tmp/a.txt` still says `old`.

## Acceptance criteria

- [x] One question with GTK, zenity and FerrisPad's own chooser; none for a new name.
- [x] A name to which FerrisPad adds an extension is checked with the extension.
- [x] The regression test failed before the fix, for the bug's reason.
- [x] `scripts/gates.sh` green, zero warnings; CI green on every platform.

## Affected files

- `src/ui/file_dialogs.rs`, `src/app/controllers/file.rs`

## Notes

- Read in the code in the review of T0236 (PR #497).
- In 1.0.0 by the user's decision of 2026-12-29.

## What each dialog did before this ticket

FLTK 1.4.5 tells a dialog to ask only when its `SAVEAS_CONFIRM` option is set, and
FerrisPad never set it.

| Dialog | Onto an existing file | How it was found |
|--------|-----------------------|------------------|
| GTK 3 | replaced, no question: FLTK calls `gtk_file_chooser_set_do_overwrite_confirmation(FALSE)` | FLTK's source; run on master in the container: replaced |
| zenity 4 (GTK 4) | zenity asks, always. `--confirm-overwrite` is "DEPRECATED; does nothing" | `zenity --help-file-selection` of 4.2.2; run on master and on the branch |
| zenity 3 (GTK 3) | replaced, no question without `--confirm-overwrite`, which FLTK leaves out | FLTK's source; not run |
| FerrisPad's own chooser | replaced, no question: `Fl_File_Chooser` has none | the red test; run on master in the container: replaced |
| Windows | **replaced, no question** for the name the dialog returns. FerrisPad asked only when it had added `.txt` | run in the Windows VM on master `a2cd624d`: `a.rs` held "old", then "first" |
| macOS | **replaced, no question**: without the option FLTK gives the panel another name, so that it does not ask, and takes it back afterwards | FLTK's source (`Fl_Native_File_Chooser_MAC.mm`); not run |

So the Goal is wrong about Windows and macOS: they did not ask either. The fix is the
same line of code for all of them, so it covers all of them.

## What was done

- `may_replace_existing` in `controllers/file.rs`: FerrisPad's own question, after the
  dialog returned and right before the write. It is the question Windows had for an added
  `.txt`, with its words and buttons: "Confirm Save As", "a.txt already exists. Do you want
  to replace it?", Replace and Cancel. Enter is Cancel. The Windows copy of it is gone.
- One question of FerrisPad's own, and not the dialogs' own: they would come in five looks
  and in the desktop's language, FerrisPad's own chooser has none, and Windows' would be
  asked before `.txt` is added, for the wrong name.
- zenity 4 cannot be told not to ask. FerrisPad then does not repeat the question
  (`save_dialog_confirms`, from the version the zenity probe reads already). A version it
  cannot read counts as one that does not ask.
- **The tab's own file.** Unchanged since the tab read it: the same question. T0236's
  table took for granted that the dialog asks there, and every desktop does. Changed by
  another program: only T0236's question, which says more. Never both.
- **The name that is checked is the one that is written.** With the added `.txt`; through a
  link, the file it leads to (a link to a file that is gone asks nothing); in a folder that
  ignores case, the file under another spelling, since the file system is asked and not a
  list of names. A folder or a FIFO is refused before, as it was. A file that cannot be read
  is there, so it is asked about. Where it cannot be told (a folder that cannot be entered),
  nothing is written and the error is shown.
- **After No** Save As is cancelled, as Windows' question here did, and as Cancel in T0236's
  does. Nothing is written, the tab keeps its name and its unsaved text, and the next Save
  As starts in the folder that was chosen.

## Every caller of a save dialog

`native_save_dialog` has three callers, all in `controllers/file.rs`, and all of them reach
the one place that asks, `save_as_with`:

| Caller | Now |
|--------|-----|
| File > Save As | asks |
| File > Save of a document without a file, also from the questions at closing a tab and at quitting | asks; No leaves the tab unsaved, so the closing or quitting stops |
| File > Save with Encoding of a document without a file | asks; No also keeps the old encoding |

Nothing else asks for a name to save to: the theme manager only opens files, a session has
no file dialog, and there is no export.

## Limits, on purpose

- With zenity 4 and the tab's own file changed by another program, zenity asks about the
  name and then FerrisPad says that the file changed. zenity's question cannot be turned
  off, and it does not say that there are changes to lose. This was so before the ticket.
- A document with bytes that are not UTF-8 still asks about those before the dialog (T0210).
- Another program can create the file between the look and the write, as in T0236.
- Another program can change the tab's own file while the "already exists" question is
  open: Replace then writes over that change, without T0236's question.
- FLTK's own preferences `UseZenity` and `UseKdialog`, both off by default, can make FLTK
  open zenity or kdialog while `backend()` says `Native`. Then two questions can come, the
  dialog's and FerrisPad's.

## The red tests (on `a2cd624d`, before the fix)

```
a_save_as_onto_a_file_that_exists_asks_once
  assertion `left == right` failed: Save As onto an existing file
  left: ["other, false: asked [], file Some(\"xmine\\n\")", "other, true: asked [], ...",
         "own, false: asked [], ...", "own, true: ...", "link, false: ...", "link, true: ..."]
  right: []
a_save_as_in_ferrispads_own_chooser_asks
  assertion `left == right` failed: Cancel: what a.txt holds
  left: "xmine\n"   right: "old\n"
```

The second one opens FerrisPad's own chooser and the real question on the private display
and presses their buttons. Its first version failed in CI, where the preferences are new:
with its preview on, the chooser handles events while it is still opening, and an OK
pressed then does not close it. The check now presses OK until it closes; it was run with
an empty `HOME` too.

Two older checks changed with the behaviour: `a_save_as_onto_its_own_changed_file_asks`
and `a_save_cut_short_keeps_the_text_and_asks_nothing` now answer the new question.

## After the review: the rule has its own tests

The review changed the code in four ways that no test noticed. What a save asks is now an
enum, `SaveQuestion`, and not the popup's title compared as text; when a question is left
out is a pure function, `SaveQuestion::answer`; which dialogs ask by themselves is
`Backend::confirms`. The words, the buttons and the look are the same. Each change, made
again, now fails a test:

| Change to the code | The test that fails |
|--------------------|---------------------|
| every dialog but zenity 3 counts as one that asks | `only_zenity_4_asks_before_it_replaces` |
| with zenity 4 the other two questions are left out too | `only_the_dialogs_own_question_is_not_repeated` |
| FerrisPad asks again after zenity 4 | `only_the_dialogs_own_question_is_not_repeated` |
| where it cannot be told whether a file is there, the save goes on | `a_save_as_to_where_a_file_cannot_be_looked_for_is_refused` |

Not covered: the one line in `ask_unless_the_dialog_did` that joins the two functions, since
the dialog is looked for once in the running system.

## How to test (as run)

1. `FERRISPAD_GATES_CMD='nix develop -c cargo test --test fltk_main_thread a_save_as' scripts/gates.sh`
   and `... cargo test --lib -- only_ backend_prefers a_save_as_to_where`.
2. Each Linux dialog in the real app, `save-as-replace.sh`, `-gtk.sh` and `-zenity.sh`, light
   and dark, on master and on the branch: `compare.sh`, unchanged, in the Linux container of
   `scripts/linux-container.sh`, which has only its own Xvfb. That script asks for arm64; on
   this x86_64 host a copy of it outside the repository asked for amd64, on a clone of the
   branch. Nothing opened on the user's screen.

   | Dialog | Master | Branch |
   |--------|--------|--------|
   | FerrisPad's own | replaced | asks; Enter: the old text; Save As again, Replace: the new text |
   | GTK 3.24.52 | replaced | the same |
   | zenity 4.2.2 | zenity asks; its Replace: the new text | the same, and FerrisPad asks nothing more |

3. Windows 11 x64 in the test VM, `windows/save-as-replace.sh`, with CI's builds of master
   `a2cd624d` and of the branch `deb681dc`: saved as `a.rs`, which held "old", master wrote
   it at once; the branch asks, and the file still holds "old". Saved as `notes` (`.txt`
   added), both ask once.
4. Not run: macOS, zenity 3, and a real GNOME or KDE desktop.

## Approved (2026-12-30)

The user approved the PR and its merge, with the choices the page marks.
