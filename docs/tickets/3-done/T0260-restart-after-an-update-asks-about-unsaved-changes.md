---
id: T0260
title: The restart after an update asks about unsaved changes
status: done
created: 2026-12-30
severity: severe
area: update
release: 1.0.0
depends-on: []
issue: 531
---

## Goal

After "Update installed", FerrisPad restarts at once. It does not ask about unsaved
changes, as closing the window does, so the edits of the open documents are lost.

## In scope

- The restart goes the way of an ordinary quit: the same question, the same saving of
  the session and of the window's place.
- Cancel in that question keeps FerrisPad open. The update is installed, and the new
  version runs at the next start; a message says so.
- The new version starts only when the old one is really closing.
- What starts is the new version, on every platform (added 2026-12-31).
- A window on a named session comes back on that session (added 2026-12-31).
- What FerrisPad starts, or names in a file, after the user kept it open is the
  new version too (added in the review).

## Out of scope

- How an update is downloaded, checked and installed.
- A new look of the update window.

## How to test

### Regression test (red first)

The restart's decision, without starting a program: a state with an unsaved document
and the answers Save, Don't Save and Cancel.

- Before: it quits without the question. After: it asks, and Cancel stops the restart.

### By hand

With a build that says it is an older version: type a letter, install the update, and
expect the question before FerrisPad closes.

## Acceptance criteria

- [x] No unsaved edit is lost by an update without a question.
- [x] Cancel leaves the documents as they are.
- [x] The restart starts the new file, on the session that was open.
- [x] The regression test failed before the fix, for the bug's reason.
- [x] `scripts/gates.sh` green, zero warnings; CI green on every platform.

## Affected files

- `src/ui/dialogs/update.rs` (around line 322), `src/app/controllers/update.rs`,
  `src/app/state.rs` (`file_quit`), `src/dispatch.rs`

## Notes

- Found by reading the code while working on T0253 (PR #524).
- In 1.0.0 by the user's decision of 2026-12-30.

## What was done

**The cause.** Once the update was installed, the update window itself started
the program again and told FLTK to quit. Nothing in that path knew the open
documents: no question, and no saving of the window's place. The program was
started first, while the old one was still open.

**The fix.**

- The update window closes and sends a new message, `RestartAfterUpdate`. It
  is handled in the same `match` arm of `handle_file` as `FileQuit` and
  `WindowClose`: the same question, the same saving of the session and of the
  window's place.
- When that arm confirms, it returns `DispatchResult::Restart` instead of
  `Quit`. `main.rs` leaves its loop and cleans up as for a quit. The body of
  `main` is now `run()`, and `main` starts the program only after `run()` has
  returned, with everything saved and dropped.
- When the user cancels, or a save does not go through, FerrisPad stays open
  and says: "The update is installed. The new version runs the next time you
  start FerrisPad."
- After that, Help > Check for Updates and the update banner show the same
  message until FerrisPad closes. The open program still has the old version
  number, so it would otherwise offer the same update again. This was not in
  the ticket; it follows from Cancel, since before nothing could stay open.

If another dialog is open when the update finishes, the question comes when
that dialog closes.

How the update is downloaded, checked and installed is unchanged.

**What starts is the new version.** The restart asked the system for the
running program's path after the install. On Linux the answer follows the
running file, which the install has moved aside: the restart ran the old
version. `main` now asks first thing, before anything can be installed
(`program_path`), and `session_command` starts that path. After an install in
the test, `std::env::current_exe()` named:

| System | File | Where Rust reads it |
|---|---|---|
| Linux | `app.old`, the old one | the link `/proc/self/exe` |
| macOS | `app` | `_NSGetExecutablePath` |
| Windows | `app.exe` | `GetModuleFileNameW` |

The documentation of the three does not say what happens after a rename; Rust's
says only that platforms "may return the path at the time it was loaded". With
the path remembered at the start, the answer does not matter.

**The named session.** `session_command` passes `--session <name>` for the
session open at the quit, the option FerrisPad already has. For the default
session it passes nothing, as before.

**After a Cancel.** The session windows (File > Sessions, New Session Window)
and the `.mcp.json` a plugin asks for also took the running file's path from
the system, so on Linux they got the old version. They now take
`program_path()` as well. The session windows use the same `session_command`
as the restart: for the default session it passes no `--session`, which opens
the same session. Only the updater still calls `current_exe()`, and a test
keeps it so.

**Known limit.** If the folder of the program is renamed or moved while
FerrisPad runs, the restart looks for the old path: FerrisPad closes and does
not come back. It has to be started by hand.

### The regression test

`the_restart_after_an_update_asks_as_a_quit_does`, in
`tests/update_restart.rs`: the real window and `AppState`, a file with an
unsaved edit, tabs on and off, and each of the three answers. The test watches
`DispatchResult::Restart`, the only value for which `main.rs` starts a program;
nothing is downloaded, installed or started. When it is returned, the file, the
session and the window's place must already be on disk.

The old code started a program and quit inside a button's callback, where no
test can watch. So the red run is on the old behaviour moved behind the
message: `RestartAfterUpdate` returned `Restart` at once. It gave 22 wrong
results, among them:

```
tabs true, Cancel: asks about the unsaved changes first; the dialogs: []
tabs true, Cancel: starts the new version or not; the dialogs: []
tabs true, Quit Without Saving: the session is saved before the start; the dialogs: []
tabs true, Quit Without Saving: the window's place is saved before the start; the dialogs: []
tabs true, Save All: the file on disk; the dialogs: []
```

The test also checks that an ordinary File > Quit gives `Quit`, not `Restart`,
also after a Cancel: with the restart always on, it fails. Check for Updates
after a Cancel has no test: its handler needs every widget of the window, and a
failing test would ask the real server.

To run it: `FERRISPAD_GATES_CMD='nix develop -c cargo test --test update_restart' scripts/gates.sh`

### The test of what starts

`tests/restart_program.rs`. A copy of the test program stands in for FerrisPad.
It installs a second copy over itself with the real `install_update`, then
restarts with `session_command`; what starts prints its file and arguments. It
also checks that `main` asks for the path first. It opens no window, and CI
runs it on Linux, macOS and Windows (a new step there). Before the fix, on
Linux:

```
expected: started app []
got: after the install current_exe() is app.old
started app.old []

expected: started app ["--session", "work"]
got: after the install current_exe() is app.old
started app.old []
```

A third run opens a session window after the install instead of restarting.
Before its fix:

```
window, expected: started app ["--session", "work"]
got: after the install current_exe() is app.old
started app.old ["--session", "work"]
```

The same test reads the sources and fails when anything but the updater, or a
test, calls `current_exe`.

To run it: `FERRISPAD_GATES_CMD='nix develop -c cargo test --test restart_program' scripts/gates.sh`

### Seen in the real program

A throwaway build, not in the branch, whose Check for Updates goes straight to
the steps after the install, and which starts a small script in the place of
the program. Driven with `shoot.sh`:

- Cancel keeps the edited document, and Check for Updates then shows the
  message (light and dark);
- Quit Without Saving: when the script started, the session was already on
  disk, and at its first look the old process was gone.

Not checked: a real update from the server, and Windows and macOS by hand.

## Approved (2026-12-31)

The user approved the PR and its merge, with the choices the page marks.
