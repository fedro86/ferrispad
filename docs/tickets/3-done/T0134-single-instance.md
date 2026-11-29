---
id: T0134
title: Open files in the already running FerrisPad window instead of a new instance
status: done  
created: 2026-11-29
severity: ~
area: ui
release: 0.9.11
depends-on: []
issue: 268
---

## Goal

Today every double-click on a file in a file manager starts a new
FerrisPad process with its own window, even when one is already open and
minimized (issue #268). The user wants the file to open as a new tab in the
window that is already running, as Notepad++ does. This is also the
groundwork for opening a file at a line from another tool
(`FerrisPad --line N file`), which then lands in the open window.

This ticket covers Linux and macOS processes started with file arguments,
through a Unix socket. Windows, the setting and macOS Finder events follow
in T0136, T0135 and T0137.

## In scope

- **A per-user endpoint (Unix).** The first instance listens on a Unix
  domain socket in a user-private directory: `$XDG_RUNTIME_DIR/ferrispad`,
  or else `ferrispad/ipc` under the user's cache directory. The directory
  is created `0700`. Before every use, its owner must be the current user
  and its mode must allow nobody else; otherwise nothing listens or
  forwards (fail closed). The socket is keyed by the session the instance
  started with. Waiting for a client is a blocking thread that sends
  `Message`s, which wake the FLTK loop: **no polling, no timer.** A stale
  socket left by a crashed instance is detected (nothing accepts) and
  replaced.
- **Forwarding.** A launch with files, or with `--new`, started outside
  a terminal (standard input is not a terminal: a file manager, a
  desktop launcher, another GUI program), connects to the
  socket of its session, sends its arguments and its working directory,
  waits for the answer, and exits without opening a window. The running
  instance opens each file as a tab through the same path as CLI files
  (`DeferredOpenCliFile`: the checks of `resolve_cli_open_target`), then
  honours `--line` and `--new`, then shows its window, restoring it if
  minimized, as far as the platform allows.
- **Untrusted input.** Everything read from the socket is untrusted:
  - a bounded message size and file count;
  - a versioned format, parsed strictly (unknown fields rejected);
  - relative paths joined to the sender's absolute working directory, as
    the CLI does today (no lexical `..` folding, which symlinks would
    make wrong);
  - then the checks of a CLI open, which canonicalize.

  A malformed message is dropped and logged, never a panic.
- **Opting out and sessions.**
  - `--new-window` never forwards.
  - A launch with an explicit `--session <name>` goes to the instance
    started with that session, and only while it still has that session
    open. Otherwise it starts its own instance.
  - A launch without `--session` goes to the instance started without one,
    whatever session it has switched to since.
  - `--mcp-server`, `--help`, `--version` and `--list-sessions` never
    forward.
  - Default on, with the CLI opt-out only; the setting is T0135.
- **Windows** keeps today's behaviour: one window per launch (T0136).

## Out of scope

- The setting "Open files in the running window" and its Settings
  checkbox: **T0135**.
- The Windows endpoint, a named pipe limited to the current user:
  **T0136**.
- macOS Finder opens (open-document events, at launch and while
  running): **T0137**. A process started from a terminal on macOS uses
  this ticket's socket.
- A launch with no file and no `--new`: it opens its own window, as
  today.
- Forwarding to an instance of another user or another machine.
- Remote control beyond opening files (no commands, no editing).
- Changing the "Open with" registration in the `.desktop` file or the
  Windows installer.

## What was done

- **`src/app/services/single_instance.rs`** (new):
  - **The format, on every platform.** One JSON object per connection:
    `v` (1), `cwd`, `files`, `line`, `new_tab`, `session`, with unknown
    fields refused.
  - **Its bounds:** 64 KiB, 256 files, 4096 bytes per path, 256 per
    session name.
  - **`decode` refuses** a relative `cwd`, an empty path, a NUL, another
    version, and anything over the bounds. It joins relative paths to
    `cwd`.
  - **`encode`** builds nothing the receiver would refuse: such a launch
    opens its own window.
  - **`forwarded_files`:** a launch from a terminal (added in review)
    and `--new-window` never forward; a launch
    forwards only with a file or `--new`; folders are left out, as at
    startup.
  - **`endpoint_key`:** `main` without `--session`, else `s-` plus 16
    hex digits of the name's SHA-256 (`sha2` is already a dependency).
- **The Unix endpoint** (`cfg(unix)`, same file):
  - **The directory** is `$XDG_RUNTIME_DIR/ferrispad`, else
    `<cache>/ferrispad/ipc`. It is created `0700`, then checked with
    `symlink_metadata`: a real directory, owned by the effective uid, with
    no group or other bit. Anything else is refused, not repaired.
  - **The socket path** must be at most 100 bytes (`sockaddr_un`).
  - **`listen`:** a bind that finds the path in use connects to it. If
    something answers, the endpoint stays its; if not, the stale file is
    removed and the bind retried. The socket is then made `0600`.
  - **At exit,** the socket is removed only if its device and inode are
    still ours.
  - **`serve`** is a thread blocked in `accept`. Per connection: a
    2-second timeout, at most 64 KiB + 1 byte read, then one byte back
    (`1` taken, `0` declined). A message that fails to decode is logged
    and gets no answer.
  - **`forward`** is the client: it connects, writes, half-closes and
    reads the answer, with 2-second timeouts. No answer counts as no
    server.
- **`src/main.rs`:**
  - **`--new-window`**, in `--help` too.
  - **`single_instance_forward`** runs right after `--list-sessions` and
    before FLTK starts. `Sent` exits with status 0.
  - **The listener** binds after the settings load, and **only with tabs
    on**. With tabs off, opening a file replaces the open document and
    marks it saved (`open_file_content`), so a forwarded file would
    silently drop unsaved work. Such an instance does not listen, and a
    later launch opens its own window, as before.
  - **`forwarded_request_handler`:** a request that names a session is
    taken only while that session is open here. The files then go out as
    `DeferredOpenCliFile`, in order, then `DeferredGotoLine` and
    `FileNew`, then `Message::ShowMainWindow`, which calls
    `wind.show()`.
- **`SessionController::shared_name`:** an `Arc<Mutex<String>>` copy of
  the current session name, kept in step by `set_session_name`. The
  listener thread reads it.
- **Tests:**
  - `cargo test single_instance`: 10 tests at first, 15 after the
    review.
  - The format: round-trip; malformed, oversized, wrong version, extra
    field, bad paths, empty session.
  - `forwarded_files` and `endpoint_key`.
  - The directory: `0700`, a `0755` directory refused, a symlink
    refused; `is_private`.
  - The listener: a second listener refused, the socket `0600`, a stale
    socket replaced, removal at exit.
  - End to end: taken, declined, and a malformed message ignored while
    the listener lives on.
  - The shared session name.
- **Seen in the real app** (isolated Xvfb, `shoot.sh`/`compare.sh`):
  - `docs/pr/scenarios/single-instance.sh`. On master the second launch
    keeps running with a window of its own; on the branch it exits with
    status 0, and `notes.txt` is a second tab in the first window.
  - The first instance's CPU time over 10 s of idle after that: 0 ticks,
    in 3 of 3 runs.
  - `docs/pr/scenarios/single-instance-flags.sh`: `--line 2 notes.txt` is
    forwarded and the cursor is at Ln 2; `--new-window` and `--session
    work` each get a window of their own.

### Not shown here

- Restoring a minimized window: Xvfb runs no window manager, so a
  window cannot be minimized there. `wind.show()` maps an iconified
  window again on X11 and on Windows. Pending the user on a desktop
  (GNOME on Wayland may only highlight the window).
- macOS from a terminal: pending the user.

## Review (ferrispad-90, changes requested at ef4c535)

1. **FerrisPad as `$EDITOR`** (`git commit`, `crontab -e`, `sudoedit`,
   `git rebase -i`). With a window open, the launch forwarded and
   returned at once, so the calling program took the file as unchanged.
   - **The user's choice (option c):** no forwarding when standard input
     is a terminal (`std::io::IsTerminal`).
   - **What forwards:** file-manager double-clicks and other GUI
     launches.
   - **What keeps its own blocking window, as before:** git, crontab,
     sudoedit, and a typed `fpad file`.
   - **The rule** is a field of the pure decision (`Launch::from_terminal`
     in `forwarded_files`), tested with the bit injected:
     `single_instance_launch_from_a_terminal_is_not_forwarded`.
   - **`--help`** says it, and that `--new-window` always opens a
     separate window.
   - **In the real app:** `single-instance-flags.sh` launches through
     `script`, so with a pseudo-terminal as stdin (`/dev/pts/9` in the
     log). That launch keeps a window of its own.
2. **A total deadline per connection.** The 2 s timeout was per
   `read()`, so a client sending a byte now and then held the listener,
   which serves one connection at a time, indefinitely. `read_message`
   now stops 2 s after the accept, whatever arrives. Red first:
   `single_instance_trickling_client_is_dropped_at_the_deadline` (a
   client writing a byte every 100 ms; with a 300 ms deadline the next
   launch must be served within 1 s). Before the fix: `left: NoServer,
   right: Sent` after 2.16 s (`T0134.saved/review/red-trickle.txt`).
3. **Accept errors do not spin.** A failed `accept` (no file descriptors
   left, say) pauses 100, 200, 400, 800, 1600 ms; the sixth failure in a
   row stops the listener. Later launches then find nothing accepting and
   open their own windows. Test: `single_instance_accept_errors_back_off_then_stop`.
4. **The peer's uid, and the socket's owner.** After `accept`, the peer's
   effective uid (`SO_PEERCRED` on Linux, `getpeereid` on macOS, through
   `libc`, which the build already had) must be ours, or the connection
   is dropped unanswered. Before connecting, a launch checks that the
   path is a socket owned by its user (`is_own_socket`). nix's `socket`
   feature would have added a crate (`memoffset`), so it was not used.
   Test: `single_instance_peer_and_socket_owner_are_this_user`.
5. **Nits:**
   - `--session default` counts as no `--session`: it goes to
     `main.sock` (`named_session`, test
     `single_instance_default_session_is_no_session`).
   - The startup order of `-l` and `-n` now matches a forwarded launch:
     the line in the last file, then the new tab. Before, the new tab
     opened first and the line applied to it.
   - `--help` says what `--new-window` is for: a program that waits for
     the editor to close, or a remote X session.
   - The stale-socket race, below under *Notes*.

## How to test

### Tests

```bash
nix develop -c cargo test single_instance
```

- Message format: round-trip; oversized, truncated, wrong-version,
  unknown-field and too-many-files messages are rejected without
  panicking; relative paths are resolved against the sender's directory.
- Endpoint: a second listener on the same socket is refused while the
  first is alive; a stale socket (no listener) is replaced; a request
  reaches the listener's handler and is answered.
- The directory is created `0700`; a directory with group or other
  access, or owned by someone else, is refused.

### Manual check (Linux; macOS terminal pending the user)

1. With a throwaway config (`XDG_CONFIG_HOME`, `XDG_DATA_HOME`,
   `XDG_CACHE_HOME` and `XDG_RUNTIME_DIR` in a fresh temp folder):
   `cargo run -- a.txt`, then minimize the window.
2. In another terminal, with the same variables, launch as a file
   manager would, with stdin not a terminal:
   `target/debug/FerrisPad b.txt </dev/null`. Expected: the command
   exits at once; `b.txt` opens as a new tab in the first window, which
   comes back. Before: a second window.
3. `target/debug/FerrisPad --line 5 c.rs </dev/null` opens `c.rs` in the
   same window at line 5.
4. `target/debug/FerrisPad --new-window d.txt </dev/null` opens a second
   window.
5. From the terminal, as a shell or `git commit` would:
   `target/debug/FerrisPad e.txt` (no redirection). Expected: a window
   of its own, and the command waits until it is closed.
6. Close every window, run step 2 again: a new window opens normally
   (no stale endpoint).
7. Kill the running instance (`kill -9`), then run step 2: a new window
   opens; the stale socket is replaced.
8. In the first window's settings, turn tabs off and restart it. Then
   step 2 opens a second window: an instance without tabs does not
   listen.
9. The idle CPU of the running instance stays at 0% (`top`) with the
   endpoint open.
10. On a Mac: start FerrisPad, minimize it to the Dock, then double-click
    a text file associated with FerrisPad in Finder. Expected: the file
    opens as a tab, and the window comes back from the Dock.

## Acceptance criteria

- [x] On Linux, a second launch with files opens them as tabs in the
      running window and exits.
- [x] The socket is reachable only by the current user.
- [x] Malformed or oversized input is rejected without a panic.
- [x] `--new-window` turns the behaviour off; an explicit different
      `--session` starts its own instance.
- [x] A launch from a terminal (a shell, `$EDITOR`) keeps its own
      window.
- [x] 0% CPU when idle with the endpoint open; no polling.
- [x] `cargo test`, `cargo clippy --all-targets --all-features`, and
      `cargo fmt --check` all pass with zero warnings.

## Affected files

- `src/main.rs`: CLI parsing (`--new-window`), forwarding before the
  window is built, the listener after the channel exists.
- `src/app/services/single_instance.rs` (new): the endpoint and the
  message format.
- `src/app/domain/messages.rs`, `src/dispatch.rs`: a `Message` that shows
  the window after forwarded files.

## Notes

- Origin: issue #268, from johtoGit.
- Split by the orchestrator, ferrispad-03, on 2026-11-29: T0134 (this),
  T0136 (Windows), T0135 (setting), T0137 (macOS Finder), in that order.
- Default on is the user's call at review time. It matches Notepad++ and
  the request; `--new-window` restores today's behaviour per launch.
- **Tabs off, since T0138.** With tabs off, New and Open now ask before
  discarding unsaved changes (T0138, on master since 24ac4cf). This
  ticket still keeps an instance with tabs off from listening: the
  prompt would come up in a window the user may not be looking at, which
  is worse than a second window (the orchestrator's call). Revisiting
  the rule is a possible follow-up.
- **T0137's follow-up.** T0137 (macOS Finder opens, 9a5afd9) left one:
  an open-document event did not bring back a minimized window.
  `open_document_event` now queues `Message::ShowMainWindow` after the
  open, inside its existing `catch_unwind`. The two paths do not clash
  in `main.rs`: forwarding runs before FLTK starts, and a process that
  forwards exits there. A Finder launch has no file in `argv`, so it
  never forwards; it registers the open-document handler once the
  channel exists, as before. Pending the user on a Mac (step 10 of the
  manual check).
- **A rare race on a stale socket.** Two launches start at the same
  moment after an instance crashed. Both find the stale socket, both
  remove it and bind, and the second removal can take the first's fresh
  socket away. The first instance then keeps a listener nobody can
  reach, and later launches go to the second. Nothing is lost: at worst
  one more window opens. A lock file would close the race; it was left
  out as not worth the extra file.
- Bringing a window to the front is limited by the platform: Wayland
  compositors may only flash or highlight it. Report what each platform
  actually does.

## Decisions at the 3-done step (ferrispad-03)

- **The accept back-off stops serving.** After 5 accept errors in a row
  (100 → 1600 ms apart, about 3.1 s in all) the listener stops for the
  rest of the session, and later launches open their own windows. That
  happens only in an extreme state, such as the process running out of
  file descriptors. The alternative, retrying at the 1.6 s cap while the
  error lasts, was weighed. Stopping is simpler and already reviewed.
  Revisit it if it is ever seen in practice.
- **Known gap of the terminal rule.** A program that runs `$EDITOR`
  without a terminal on stdin (a GUI git client, for example) still gets
  the forward and an immediate exit. `--new-window` covers that case.

## User verification

ferrispad-90 approved 3d88202. The user ran the Linux recipe (forward
from a non-terminal launch, `--line`, `--new-window`, a terminal launch
keeping its own window, relaunch after close, stale socket after
`kill -9`) and approved: "ok 272" (2026-11-29). The macOS steps (a
launch outside a terminal, and a Finder double-click restoring a window
minimized to the Dock) stay with the user's Mac.
