---
id: T0136
title: On Windows, files open in the running window through a per-user named pipe
status: done
created: 2026-11-29
severity: ~
area: ui
release: 0.9.11
depends-on: [T0134]
issue: 274
---

## Goal

T0134 makes a second launch forward its files to the running FerrisPad
on Linux and macOS, through a Unix socket. On Windows each double-click
still opens a new window, and the reporter of #268 is on Windows. This
ticket gives Windows the same behaviour, with an endpoint that only the
current user can reach.

## In scope

- **The endpoint:** a named pipe whose name includes the current user's
  SID and the session key from T0134. It is created with a DACL that
  grants access to the current user only, and with
  `FILE_FLAG_FIRST_PIPE_INSTANCE`, so that a second listener on the same
  name fails.
- **Squatting:** the pipe namespace is shared by all users. Before
  sending, the client checks the server's identity:
  `GetNamedPipeServerProcessId`, then that process's token user SID must
  equal its own. A mismatch means no forwarding and a normal new window.
- **Waiting costs no CPU:** a blocking `ConnectNamedPipe` thread sends a
  `Message`, as on Unix. No polling.
- **Bringing the window to the front:** the client calls
  `AllowSetForegroundWindow` for the server's process before sending, so
  the running window may take the foreground.
- **The same format and checks as T0134:** the message format and its
  bounds are shared, not copied.
- The `windows` crate gets the features this needs (Pipes, Security,
  Authorization, UI_WindowsAndMessaging), nothing else.

## Out of scope

- The setting (T0135) and the macOS document events (T0137).
- Changes to the installer or to "Open with" registration.

## What was done

- **The branch** is cut from `ticket/T0134`, whose format, CLI rules and
  main.rs wiring it reuses. It lands after T0134; once #272 merges,
  `master` is merged into it.
- **`src/app/services/single_instance/windows_pipe.rs`** (new,
  `cfg(windows)`), with the same API as the Unix endpoint (`endpoint`,
  `forward`, `listen`, `Listener::serve`, `Cleanup`), so `main.rs` only
  widens its `cfg(unix)` to `cfg(any(unix, windows))`:
  - **The name** is `\\.\pipe\ferrispad-<user>-<key>`: `<user>` is
    16 hex digits of the SHA-256 of the current user's SID, and `<key>`
    is T0134's session key.
  - **The DACL:** the SDDL `D:P(A;;GA;;;<user SID>)`, a protected DACL
    with one entry, full access for the current user.
  - **The pipe** is created with `FILE_FLAG_FIRST_PIPE_INSTANCE` on its
    first instance and `PIPE_REJECT_REMOTE_CLIENTS`, in byte mode.
  - **Before creating it,** `listen` tries to open the pipe and backs
    off (`AddrInUse`) if a server answers. This is defence in depth:
    Wine was seen ignoring `FILE_FLAG_FIRST_PIPE_INSTANCE`, and two
    servers on one name would split the launches between two windows.
  - **The client** opens the pipe with `SECURITY_IDENTIFICATION`, so the
    server can identify it but never impersonate it, and waits once for
    a busy pipe (`WaitNamedPipeW`, 2 s).
  - **The server-user check:** the client reads
    `GetNamedPipeServerProcessId`, then that process's token user SID,
    which must equal its own (`sids_match`, which fails closed). Then it
    calls `AllowSetForegroundWindow(server_pid)`.
  - **Framing:** a 4-byte little-endian length, refused over 64 KiB,
    then the bytes, then the same `decode` as on Unix. The answer is one
    byte. The client's exchange runs on a helper thread with a 2 s
    timeout.
  - **Waiting costs no CPU:** a thread blocked in `ConnectNamedPipe`.
    It creates the next instance before reading a request, so launches
    that arrive together each find one. After 3 connect failures in a
    row it stops (no busy loop), and later launches open their own
    windows.
- **`ui::main_window::bring_to_front`:** `show()`, then on Windows
  `IsIconic` → `ShowWindow(SW_RESTORE)` and `SetForegroundWindow`.
  `Message::ShowMainWindow` calls it.
- **`Cargo.toml`:** the `windows` features `Win32_Security`,
  `Win32_Security_Authorization`, `Win32_Storage_FileSystem`,
  `Win32_System_IO`, `Win32_System_Pipes` and
  `Win32_UI_WindowsAndMessaging`.
- **CI artifact:** the `windows-build` job uploads its
  `target/release/FerrisPad.exe` as `FerrisPad-windows-x64-<short sha of
  the head>` (`actions/upload-artifact@v7`, kept 3 days), so the user can
  test a pull request on Windows without a toolchain (the orchestrator's
  request; it was planned for T0141).
- **CI:** the `windows-build` job runs
  `cargo test --locked --lib single_instance` after its release build.
  `--lib` leaves out `tests/` and the doctests; the filter keeps only the
  single_instance unit tests, none of which builds an FLTK widget.
- **Tests:**
  - shared: `sids_match`;
  - Windows (`windows_pipe::tests`): the pipe name per user and
    session; a second listener refused, by `listen` and by
    `FILE_FLAG_FIRST_PIPE_INSTANCE` alone; a request taken, declined, an
    oversized frame dropped and the next one served; the server's SID
    is this process's.

### T0134's review, carried to Windows

`ticket/T0134` was merged in after ferrispad-90's review of #272
(c6e8065). Its fixes reach the pipe too:

- **A deadline per connection.** A synchronous pipe read has no
  timeout. Each exchange (read, then write the answer) runs on a thread
  of its own, and the listener waits at most 2 s for its request. A client
  that stalls or trickles keeps only its own thread until it disconnects.
  Test: `single_instance_pipe_trickling_client_does_not_hold_the_listener`.
- **The client's user.** After a connect, `GetNamedPipeClientProcessId`
  and the client's token user SID must equal ours, or the connection is
  dropped unanswered. This is the counterpart of the Unix peer-uid check.
- **Connect errors** use the shared `accept_backoff`: pauses of 100 ms
  doubling, then the listener stops after five in a row. Before, it
  stopped after three, with no pause.
- **`listen`'s liveness probe** (open, then close) is not logged.
- **From a terminal or a console** (the user's choices for #272 and,
  on Windows, of 2026-11-30): a launch forwards only when it comes from
  neither. On Linux and macOS, standard input tells
  (`std::io::IsTerminal`). On Windows it does not, and the first
  version wrongly assumed it would: a release build is a GUI-subsystem
  program, so its standard input is no console even when typed in cmd.
  Found in the winvm VM (ferrispad-3b, 2026-11-30, recipe step 9 on
  9eac516): with an instance running, `git -c core.editor=… commit` was
  forwarded from cmd in Windows Terminal, from cmd in conhost and from
  Git Bash; `COMMIT_EDITMSG` opened as a tab, git returned at once and
  aborted on an empty message.
  **The user decided:** Windows follows the Linux rule. A launch from a
  console (cmd, PowerShell, Git Bash, or any console program that starts
  FerrisPad, such as git) opens its own window, and its caller can wait.
  Explorer, shortcuts and the Run dialog, with no console, forward. So
  `FerrisPad file` typed in cmd opens a new window, as on Linux.
  **How:** `windows_pipe::launched_from_console` asks for the parent
  process's console: `AttachConsole(ATTACH_PARENT_PROCESS)` succeeds when
  the parent has one, and is undone at once (`FreeConsole`, the standard
  handles put back), so no console stays attached and nothing flashes.
  It fails toward not forwarding: only `ERROR_INVALID_HANDLE` ("the
  parent has no console") lets a launch forward; "already attached", a
  parent that has exited, or any other error keep a window of its own.
  `is_terminal` is kept as well.
  **Measured** (ferrispad-3b's console probe in the winvm VM, a
  GUI-subsystem exe on the clean base with Git for Windows; log
  `T0141.saved/conprobe/conprobe-run1/run.log`): `AttachConsole` succeeds,
  with a console window, from cmd in Windows Terminal and in conhost,
  PowerShell in both, Git Bash (mintty: `bash.exe` has a hidden console),
  and git's `core.editor` launch from all three hosts (parent `sh.exe` ←
  `git.exe`). It fails with `ERROR_INVALID_HANDLE` from an Explorer
  double-click and a desktop shortcut. The standard handles could not
  have told: null from cmd and PowerShell, msys pty pipes from Git Bash,
  and from git's editor launch the same as from Explorer. No console
  window flashed in the shots, and nothing stays attached. The Run dialog
  (Win+R) was not in the probe: the recipe's step 4 checks it.
  **Two cases that follow from the rule** (ferrispad-90's review of
  f7a26c9):
  - a file association that goes through a console launcher (a `.bat` or
    `.cmd` wrapper, a package manager's console shim) makes even an
    Explorer double-click open a window of its own: the launcher's
    console is the parent's;
  - FerrisPad's own terminal panel (ConPTY) is a console, so
    `FerrisPad x.txt` typed there opens a new window, as it does on
    Linux from a pty.
  The check swaps the process-global standard handles for a moment, so it
  runs before any thread starts. A Ctrl+C in the parent's console during
  those few calls would reach FerrisPad too; `SetConsoleCtrlHandler(NULL,
  TRUE)` is not used against it, because child processes (the terminal
  panel's shells) would inherit it and lose their Ctrl+C.

### ferrispad-90's notes (approved at a2b7909)

1. **CI:** the Windows `cargo test single_instance` step has
   `timeout-minutes: 10`, so a hung pipe test cannot hold the runner for
   the 6-hour default.
2. **A silent client.** A client that connected and never wrote kept its
   reader thread and pipe instance alive until it disconnected. At the
   deadline the listener now cancels the blocked read
   (`CancelSynchronousIo` on the reader thread). The cancel is repeated
   until the reader reports back, at most 10 times 50 ms, since a cancel
   that lands between two reads aborts nothing. `DisconnectNamedPipe` was
   not used: on a synchronous handle it would wait behind the pending
   read. Test: `single_instance_pipe_silent_client_is_cut_off_at_the_deadline`.
3. **A failed next instance** goes through `accept_backoff` like a connect
   error, instead of ending the listener at once.
4. **The SID string** is built from a `u32`-aligned copy of the SID.

### T0135 on Windows (merged from master, 1590df5)

T0135 landed first: the setting "Open files in the running window",
applied at once when Settings is saved, and the socket bound early at
startup. Merging it (fe6356b) gives Windows the same:

- **`main.rs`** keeps both sides, under `cfg(any(unix, windows))` with
  `single_instance::Endpoint`:
  - the settings parameter and `setting_off` in the forwarding decision;
  - the early bind, gated on tabs and the setting;
  - the controller, synced at startup and stopped at exit;
  - T0136's `bring_to_front`.

  Checked by eye after the merge.
- **The controller** (`SingleInstanceController`) and its `AppState`
  field are `cfg(any(unix, windows))`. They use one API on both
  platforms: `endpoint`, `prepare` (the private-directory check on Unix,
  nothing on Windows), `listen`, `serve`, `Server::stop` and
  `Listener::discard`.
- **The pipe's `Server::stop`** sets a stop flag, then wakes the blocking
  `ConnectNamedPipe` by opening our own pipe as a client. The listener
  checks the flag right after `ConnectNamedPipe` returns and ends.
  `stop` joins the thread, and the pipe goes with its last instance
  handle. No timer, no polling.
- **A stop during the next instance's creation** (ferrispad-90, approved
  at 18724f7): the listener checks the stop flag again right after the
  next instance is created, its back-off included, and returns, dropping
  it. No orphan instance holds the name, so a later restart's probe does
  not take it for a live instance. A comment says why; a test cannot make
  `CreateNamedPipeW` fail on demand.
- **Test on windows-latest:**
  `single_instance_pipe_stops_and_restarts_in_process`. It is Sent, then
  stopped and NoServer; the name can be claimed again, and after the
  restart it is Sent.
- **The Settings toggle on Windows** is pending the user: recipe step 10.

### What ran where

- **Linux:**
  - `cargo test single_instance`: 11 tests, green (the Unix endpoint and
    the shared format);
  - full gates, green.
- **The Windows target, compile only:**
  - The tool: a check crate (`T0136.saved/wincheck`) that holds only the
    two `single_instance` files and the `bring_to_front` block.
  - The run: `cargo clippy --target x86_64-pc-windows-gnu --all-targets
    -- -D warnings`, clean (`T0136.saved/windows-clippy.txt`).
  - A type error planted in `windows_pipe.rs` was reported, so the
    module is really compiled.
- **Real Windows:** the new CI step. On cf00512, before the merge, its 9 tests passed
  (`T0136.saved/ci-windows-tests.txt`), the pipe tests among them. A
  test of the flag alone was added afterwards, since `listen`'s probe
  would hide a flag that does nothing.
- **Wine (one run, 2026-11-29):**
  - it ran the check crate's tests and showed two things: two
    Unix-path format tests (now `cfg(unix)`), and Wine ignoring
    `FILE_FLAG_FIRST_PIPE_INSTANCE`, which led to the `AddrInUse` probe;
  - that run opened a Wine dialog on the user's desktop, because the
    real `XDG_RUNTIME_DIR` was kept. The orchestrator stopped it, the
    prefix is deleted, and Wine is no longer run;
  - the evidence is CI.
- **Pending the user, on Windows:** Explorer double-clicks, restoring a
  minimized window, the foreground hand-over, and idle CPU in Task
  Manager.

## How to test

### Tests

```bash
nix develop -c cargo test single_instance          # Linux: 11 tests
cargo test --locked --lib single_instance          # Windows (CI step)
```

On Windows, beside the shared ones:
`single_instance_pipe_name_is_per_user_and_session`,
`single_instance_pipe_second_listener_is_refused`,
`single_instance_pipe_first_instance_flag_refuses_a_second`,
`single_instance_pipe_request_reaches_the_handler` and
`single_instance_pipe_server_is_this_user`.

### Manual check (pending the user on Windows)

Use the **release** build from this PR's latest CI run: on GitHub, the PR
→ Checks → `build (windows x64)` → Artifacts →
`FerrisPad-windows-x64-<short sha>` (kept 3 days). Unzip it and use that
`FerrisPad.exe`; no Rust or MSVC toolchain is needed. A debug build would
not do: it is a console program, so the terminal rule behaves differently
there. Set FerrisPad as the handler of `.txt` files, and put three text
files `a.txt`, `b.txt`, `c.txt` in one folder.

1. Double-click `a.txt` in Explorer, then minimize the window.
   Expected: one FerrisPad window with `a.txt`.
2. Double-click `b.txt`. Expected: `b.txt` opens as a second tab in the
   same window, which is restored and comes to the front. Before: a
   second window.
3. In `cmd`, in that folder: `FerrisPad.exe c.txt`. Expected: a window
   of its own with `c.txt`, as on Linux (a launch from a console never
   forwards: the user's decision, 2026-11-30). Close it. The same from
   PowerShell and from Git Bash.
4. Win+R (the Run dialog, which has no console):
   `C:\path\to\FerrisPad.exe --line 2 C:\path\to\a.txt`. Expected:
   the `a.txt` tab in the running window is active, the cursor on line 2.
5. `FerrisPad.exe --new-window b.txt`. Expected: a second window. Close
   it.
6. `FerrisPad.exe --session work c.txt`. Expected: a separate window for
   session `work`. Close it.
7. Task Manager → Details → `FerrisPad.exe`: CPU stays at 0 while
   nothing happens.
8. Close the window, then double-click `b.txt`. Expected: one new
   window (nothing left from the closed instance).
9. With that window still open, in a git repository, from cmd and then
   from Git Bash, run git's commit command with FerrisPad as the editor:
   `git -c core.editor="'C:/path/to/FerrisPad.exe'"` followed by
   `commit --allow-empty`. Expected: a window of its own with
   `COMMIT_EDITMSG`, and git waits until it is closed. Write a message,
   save, close: the commit is made. Before the console check (9eac516)
   git returned at once with "Aborting commit due to empty commit
   message": the launch was forwarded. Run it from cmd in Windows
   Terminal, from cmd in conhost, from PowerShell and from Git Bash.
10. With FerrisPad running: File → Settings… → Opening Files → untick
    "Open files in the running window" → Save. Double-click `c.txt`.
    Expected: a window of its own. Close it, tick the option again →
    Save, double-click `c.txt`: a tab in the running window. No restart
    in between.

## Acceptance criteria

- [ ] A second launch on Windows opens its files in the running window
      and exits (pending the user).
- [x] Only the current user can open the pipe (DACL), and a pipe owned
      by another user is never written to (the CI step runs the tests on
      real Windows).
- [x] 0% CPU when idle; no polling (a blocking `ConnectNamedPipe`).
- [x] `cargo test`, `cargo clippy --all-targets --all-features`, and
      `cargo fmt --check` all pass with zero warnings (CI Windows build
      green).

## Affected files

- The T0134 service under `src/app/services/`: a Windows module beside
  the Unix one.
- `Cargo.toml`: `windows` features.
- `src/main.rs`: the Windows path uses the endpoint instead of the cfg
  fallback.

## Notes

- Part of #268 (split from T0134 by the orchestrator, ferrispad-03).
- Order: after T0134, before T0135.
- None of this can run on Linux; the CI Windows build compiles it and
  the user verifies it on Windows.
- **Found in the winvm VM, 2026-11-30 (ferrispad-3b): a forwarded open
  from cmd left the window on top but inactive.** `FerrisPad c.txt` typed
  into cmd (Windows Terminal, the Windows 11 default) was forwarded; the
  window became the foreground window, but `GetGUIThreadInfo` reported
  `active=(none) focus=(none)`: a grey caption, and typed keys went
  nowhere, neither to FerrisPad nor to cmd. From Explorer the same
  forward worked. Logs: `T0141.saved/probe-before/run.log` (master: a new
  process, active and focused) and `probe-after/run.log` (this branch at
  cea0e5c). Likely cause: the console launch is not the foreground process
  (the terminal is), so its `AllowSetForegroundWindow(server_pid)` grants
  nothing, and FLTK's `show()` on a shown window calls `BringWindowToTop`,
  which raises the window even when the foreground is refused.
  Fix (`main_window::bring_to_front`, `windows_raise`): on Windows the
  shown window is no longer passed to `show()`. It is activated in three
  steps: `SetForegroundWindow`, then `SetActiveWindow`/`SetFocus` in its
  own thread, checked with `GetActiveWindow`/`GetFocus`; if refused,
  `AttachThreadInput` to the foreground thread for that one call, as a
  last resort, detached at once; if still refused, `FlashWindowEx` flashes
  the taskbar button and the window stays where it was. Once activated,
  the editor takes the keyboard (`take_focus`). No unit test can drive
  Windows' foreground rules: the red evidence is the probe above, the
  green is the same probe on this fix, in both console hosts (Windows
  Terminal, and conhost via `HKCU\Console\%%Startup`).
- Review (ferrispad-90, 8da19c9): the last-resort `AttachThreadInput` is
  skipped when the foreground window is hung (`IsHungAppWindow`), so a
  hung terminal cannot freeze FerrisPad's UI thread; the detach is an RAII
  guard (`Attached`). Accepted limit: a forward that arrives after the
  user has switched to another app takes the keyboard from it; forwards
  are near-instant, so the window is short.

## Review

ferrispad-90 approved the code and the page at a02ebc1 (the raise fix, the
console rule, the std-handle restore, and the VM evidence on f7a26c9).

## User verification

The user verified the recipe on 2026-11-30 ("ok 276"), by hand in the
winvm VM through `winvm.sh view` (T0152): Explorer double-clicks with the
mouse forwarded as tabs to the running window. Native Windows hardware was
not part of this check.
