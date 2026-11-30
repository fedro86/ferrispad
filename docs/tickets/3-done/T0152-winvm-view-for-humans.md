---
id: T0152
title: winvm view, so a person can see and use the test VM with mouse and keyboard
status: done            # todo | review | done
created: 2026-11-30
severity: minor
area: process
release: 0.9.11
depends-on: [T0141]
issue: 306
---

## Goal

The winvm test VM (T0140, T0141) is headless by design. Its first barrier
is "no display at all": `-display none`, no VNC, no SPICE, and a selftest
that fails if any display backend is named. That is right for agents and
scenarios, which must never put a window on the user's desktop. But the
user wants to try a build in the VM by hand: see Windows, click, type
(the user, 2026-11-30). Today the only way is a series of `shot`s.

Add `winvm.sh view`: an opt-in command for a person at the keyboard that
shows a running VM in a viewer window. Agents and scenarios never use it,
and the headless barriers stay as they are for every other command.

## In scope

- **`winvm.sh view`**, for a VM that is already `up`, which:
  - enables a display on that run only. Prefer the run's QMP socket to
    add a VNC server bound to a **unix socket** inside `$RUN` (mode 0600,
    in the 0700 tree). If QEMU can't add it at runtime, `up --view`
    starts the run with that display instead. No TCP listener, not even
    on 127.0.0.1;
  - opens a viewer on that socket (`remote-viewer`, `gvncviewer` or
    `vncviewer` from the nix profile; the ticket names the one chosen and
    how it is found). If none is found, it prints the command to run;
  - closing the viewer leaves the VM running; `down` ends everything as
    today.
- **Guards, so it can't leak into automation:**
  - `view` refuses to run without a TTY on stdin, or when an agent
    marker is set. The ticket names the variable, for example one the
    scenario runner and the new-pr skill export. It refuses inside
    `scenario` as well;
  - the selftest keeps "no display" for `up`, `run`, `scenario` and
    `build-base`. A new line proves that `view` is the only path that
    names a display, and that it refuses with no TTY. Both are red under
    a mutation;
  - SKILL.md states in its first section that `view` is for a person
    only, and that agents must never call it.
- The viewer gets keyboard and mouse. The guest's resolution stays at its
  current size (shots and scenarios rely on it).

## Out of scope

- RDP (needs a Pro edition and gives a different session than the
  console one the scenarios use).
- Clipboard or file sharing through the viewer (use `put` / `get`).
- Any change to how agents and scenarios drive the VM.

## How to test

### Selftest (no Windows boot)

```bash
.claude/skills/winvm/winvm.sh --selftest
```

- Every existing barrier stays green. New lines: "view: the only display
  path", "view: refuses without a TTY", "view: refuses an agent marker".
  Each is red when its guard is removed (*Mutations* below).

### Headless check of the display (an agent may run it; no window)

```bash
env -u DISPLAY -u WAYLAND_DISPLAY -u WAYLAND_SOCKET -u DBUS_SESSION_BUS_ADDRESS \
  nix shell nixpkgs#python3 nixpkgs#socat nixpkgs#qemu_kvm nixpkgs#swtpm nixpkgs#xorriso \
  nixpkgs#jq nixpkgs#openssh nixpkgs#curl nixpkgs#util-linux \
  --command bash docs/pr/scenarios/windows/view-headless-check.sh <outdir>
```

It runs `up --view` and checks, with no viewer:

- the socket: `srw-------`, in a `drwx------` run folder;
- QMP `query-vnc`: `enabled: true, family: unix, service: <run>/vnc.sock`;
- `ss`: QEMU listens on TCP only at `127.0.0.1:<ssh port>`, and on
  `qmp.sock` and `vnc.sock`;
- `view < /dev/null`: refused, exit 1;
- `rfb-check.py`, a VNC client with no GUI: the RFB 3.8 handshake with
  security type None, then ServerInit "1280x800 QEMU (winvm)". It types
  "vnc ok 123" as RFB KeyEvents into a focused Notepad, then reads one
  Raw frame. That frame shows the text, and it matches QMP's screendump
  of the same moment pixel for pixel, except a few (the caret);
- `down`, then no `qemu-system`, `swtpm` or `vncviewer` process left.

### Mutations (each guard removed from a copy; its line must go red)

Copy `.claude/skills/winvm/` to a temp folder, apply one `sed -i` to the
copy's `winvm.sh`, and run the copy's `--selftest`:

| Mutation | `sed -i` expression | Red line(s) |
|---|---|---|
| VNC leaks into `up` | `/if \[\[ \$mode == view \]\]; then/{N;/QEMU_ARGS+=(-vnc/s/\$mode == view/$mode == view \|\| $mode == up/}` | "up: a display backend is named", "view: a display outside view…" |
| VNC on TCP | `s/-vnc "unix:\$rundir\/vnc.sock"/-vnc "127.0.0.1:0"/` | "view: a display outside view…" |
| a scenario boots with the display | `/export WINVM_AGENT=1/{n;s/^  cmd_up$/  cmd_up --view/}` | "view: a display outside view…" |
| no TTY guard | `/\[\[ -t 0 \]\] \|\| die/d` | "view: without a TTY it is not refused… (person:opened notty:opened …)" |
| no marker guard | `s/for m in WINVM_AGENT CLAUDECODE; do/for m in; do/` | "view: an agent marker is not refused… (agent:opened claude:opened)" |
| scenario without the marker | `/^  export WINVM_AGENT=1$/d` | "view: an agent marker is not refused… (scenario marker 0)" |

### Manual (the user, from a terminal on the host's desktop)

1. `winvm.sh view`: with no run up, it boots one (`up --view`, about
   30 s to 2 min), then a TigerVNC window shows the Windows desktop at
   1280×800. Mouse and keyboard work: open Notepad and type.
2. Close the viewer: `winvm.sh run ver` still answers, so the VM is up.
   `winvm.sh view` again opens a new viewer on the same run.
3. `ss -ltnp | grep qemu`: still only the SSH forward on 127.0.0.1, with
   no VNC port.
4. `winvm.sh view < /dev/null`: refuses, and no window opens.
5. With the viewer open, `winvm.sh down` in another terminal: the viewer
   closes, and no qemu, swtpm or viewer process is left
   (`pgrep -a -x '.qemu-system-x8|swtpm|vncviewer'` prints nothing).
6. `winvm.sh up`, then `winvm.sh view`: refuses ("started without a
   display: down, then view"). `winvm.sh down`.

## Acceptance criteria

- [ ] `view` shows the VM with working mouse and keyboard, through a unix
      socket only.
- [ ] Agents and scenarios cannot reach it: the TTY and marker guards,
      and the selftest lines red under mutation.
- [ ] All existing winvm barriers unchanged and green.
- [ ] `scripts/gates.sh` green.

## Affected files

- `.claude/skills/winvm/winvm.sh`, `.claude/skills/winvm/SKILL.md`.
- `docs/pr/scenarios/windows/view-headless-check.sh`, `rfb-check.py`,
  `ppm-tools.py`: the headless check.

## Notes

- Origin: the user, 2026-11-30 ("poi posso provarlo anche io su qemu?").
- Depends on T0141 (#301) landing, which reshapes `up` and adds the
  scenario runner.

## What was done

- **The display can't be added at runtime, so `up --view` starts the run
  with it.** Probe on QEMU 11.1.2: a QEMU started with `-display none`
  and no `-vnc` answers `display-update` (type vnc, a unix address) with
  "Can not find vnc display", and `query-vnc` with `enabled: false`.
  `add_client` also needs an existing VNC display. So:
  - `qemu_args` has a third mode, `view`: `up` plus one pair,
    `-vnc unix:$RUN/vnc.sock`. `-display none` stays. It is the only
    display in the file.
  - `up --view` boots in that mode, waits for the socket and sets it to
    0600 (the run's folder is 0700). It opens nothing. `status` shows
    the socket.
  - `view` boots a run with `up --view` when none is up, then opens the
    viewer. A run started with plain `up` has no display, and `view`
    says so: `down`, then `view`.
  - `print-cmd view` prints the command line.
- **The viewer is TigerVNC's `vncviewer`**, run as `nix shell
  "${WINVM_NIX_FLAGS[@]}" nixpkgs#tigervnc --command vncviewer
  -RemoteResize=0 -ReconnectOnError=0 -AlertOnFatalError=0
  $RUN/vnc.sock`.
  - Its man page (1.16.2) takes a Unix socket path as the server.
  - `remote-viewer` can't: virt-viewer 11.0's VNC `open_uri` passes
    only host and port to `vnc_display_open_host`, and its `unix-path`
    is for SPICE. `gvncviewer` also takes only host:display.
  - No viewer from PATH: one from another vendor may not take a socket.
    Without nix, `view` prints the command instead.
  - `-RemoteResize=0` keeps the guest's resolution.
  - The viewer runs in the foreground, and its pid goes to
    `$RUN/viewer.pid`. `down` closes it first (TERM, then KILL after
    2 s), but only if `/proc/<pid>/cmdline` names this run's socket.
    Closing the viewer leaves the VM up.
- **The guards** (`require_person`, run first by both `main` and
  `cmd_view`):
  - stdin must be a TTY. This is the main guard: a Claude Code command
    has none, and neither does its child through `flatpak-spawn --host`
    (checked: `[ -t 0 ]` is false in both).
  - No agent marker. `WINVM_AGENT` is exported by `cmd_scenario` before
    its `up`, and other automation can export it too. `CLAUDECODE=1`
    is set by Claude Code in every command it runs; `flatpak-spawn
    --host` does not pass it, which is why the TTY comes first.
  - Then a desktop: `DISPLAY` or `WAYLAND_DISPLAY`, or a clear error.
  - **`up --view` itself is not guarded.** It opens nothing: the socket
    sits in the 0700 run folder, next to `qmp.sock`, which already gives
    the same user the screen and the input. It is how this ticket's
    display was checked headless (below). The reviewer may want it
    guarded too; then the headless check needs a TTY.
- **No test seam for the guards.** A `WINVM_SELFTEST_MUTATE` value that
  turned off a guard would be a way around it. The guards are proven red
  by edits to a copy of the script instead (below).
- **Selftest**, three new lines:
  - "view: the only display path": `build` and `up` name no `-vnc`,
    SPICE or websocket. `view`'s arguments are exactly `up`'s plus
    ` -vnc unix:<run>/vnc.sock `, one `-vnc`, still `-display none`. A
    scenario (up and down stubbed) calls `cmd_up` with no arguments.
  - "view: refuses without a TTY": `cmd_view`, with the viewer and the
    desktop check stubbed and a socat listener as the socket, runs four
    times. With a TTY from `script -qec`, no marker: the viewer is
    reached (the positive control). With stdin `/dev/null`: refused.
  - "view: refuses an agent marker": with a TTY and `WINVM_AGENT=1`, or
    `CLAUDECODE=1`: refused. The stubbed scenario sees `WINVM_AGENT=1`.
  - `script` joins `TOOLS` (`nixpkgs#util-linux` in the nix fallback).
- **SKILL.md**:
  - The first section says `view` is for a person only and that agents
    never call it.
  - A new section, *view*, gives the guards, the socket, the viewer and
    F8 for TigerVNC's menu.
  - Barrier 1 names the one exception.

## Verification

- **Red first.** The three selftest lines, run on `4dc545d` before any
  code: "FAIL view: a display outside view, a TCP VNC, or a scenario that
  boots with one", "FAIL view: without a TTY it is not refused, or a
  person is refused too (person:refused …)" and "FAIL view: an agent
  marker is not refused … (scenario marker 0)". Exit 1, "3 barrier(s)
  missing".
- **Green.** `--selftest`: 43 lines "ok", "selftest: all barriers in
  place".
- **Mutations.** Each of the six in the table makes exactly the line(s)
  it names fail ("1 barrier(s) missing"; 2 for the VNC leak into `up`).
- **shellcheck** (`-S warning`): the same two warnings as on master
  (`win_arg`'s `a` and `main`'s `cmd`), none new.
- **Headless, on the real VM** (`view-headless-check.sh`, Windows 11
  25H2 base). It ran twice, once from a draft copy and once as
  committed, with the same results:
  - `up --view` gave SSH in 29 s and 32 s. The socket was `srw-------` in a
    `drwx------` folder.
  - `query-vnc` returned `{"enabled": true, "auth": "none", "family":
    "unix", "service": ".../run/vnc.sock"}`.
  - `ss`: QEMU's only TCP listener was `127.0.0.1:22200`; its Unix ones
    were `qmp.sock` and `vnc.sock`.
  - `view < /dev/null` and `WINVM_AGENT=1 view < /dev/null`: refused,
    exit 1.
  - RFB: version "RFB 003.008", security types [1], result 0, "1280x800
    name='QEMU (winvm)'". "vnc ok 123" typed through VNC appears in
    Notepad in the frame read back over VNC. That frame equals QMP's
    screendump in 1023982 of 1024000 pixels (99.998 %).
  - After `down`: no qemu, swtpm or vncviewer process.
- **Not checked by me:** a real viewer window, and the mouse through
  VNC. The viewer is for the user only (manual steps 1–6). The RFB check
  covers the keyboard path and the frame.

## Review fixes (ferrispad-90 on f96da06)

ferrispad-90 approved the `winvm.sh` code and blocked on the Python
helpers, which trusted what they read. The orchestrator and ferrispad-90
accepted `up --view` without a guard.

- **`rfb-check.py` no longer trusts the server:**
  - the frame must be 1..4096 on each side, checked before anything is
    allocated;
  - the desktop name, a refusal reason and ServerCutText are capped at
    64 KiB;
  - a rectangle must be non-empty and inside the frame;
  - a pixel counts as covered once, through a per-pixel mask, so an
    overlap can't stand in for the whole frame;
  - one 30 s deadline covers the whole run (each read and send gets the
    time left), plus caps of 10,000 messages and 100,000 rectangles;
  - a lost connection is an error message, not a traceback.
- **`ppm-tools.py` no longer trusts the file:**
  - the header parse stops at the end of the data;
  - the size is 1..4096 on each side;
  - the pixel data must be exactly w*h*3 bytes.
- **`close_viewer`** matches one argv element exactly
  (`tr '\0' '\n' | grep -qxF`), so a process that names
  `$RUN/vnc.sock.bak` is left alone.
- **SKILL.md:**
  - the first section now says that agents may use `up --view` for a
    headless check, since it opens no window, but never call `view` and
    never start `vncviewer`;
  - the description names `view` as the one exception.
- **The page:** the "End" card gives TERM, then KILL after 2 s, and the
  size chip counts the whole diff.

Red then green against a hostile server: `fake-rfb2.py`, built from
ferrispad-90's `fake-rfb.py` (its `oob` and `empty` cases, plus eight
more). Each run had at most 60 s and 2 GiB (`ulimit -v`). The old
helpers are those of f96da06.

| Case | f96da06 | now |
|---|---|---|
| `oob`: a 4x4 rect at (3,3) in a 4x4 frame | exit 0, a 104-byte PPM (59 expected) | exit 1, "rectangle 4x4 at (3,3) is empty or leaves the 4x4 frame" |
| `empty`: endless 0x0 rects | killed by `timeout` after 60 s | exit 1 at once, "rectangle 0x0 … is empty" |
| `overlap`: the top half twice, the bottom never | exit 0, a PPM with the bottom half never read | exit 1, "connection lost after 0/1 bytes" (no full frame) |
| `bigframe`: 65535x65535 | exit 1, MemoryError | exit 1, "frame 65535x65535 outside 1..4096" |
| `bigname`: a ~4 GiB name, streamed | exit 1, MemoryError | exit 1, "desktop name of 4294967280 bytes (cap 65536)" |
| `bigreason`: no security types, a ~4 GiB reason | exit 1, MemoryError | exit 1, "refusal reason of 4294967280 bytes" |
| `bigcut`: a ~4 GiB ServerCutText | exit 1, MemoryError | exit 1, "cut text of 4294967280 bytes" |
| `bells`: endless Bell messages | killed after 60 s | exit 1, "more than 10000 server messages" |
| `trickle`: a rect's pixels, one byte per second | killed after 60 s | exit 1 at 30 s, "not done within 30 s" |
| `good`: a full frame in two halves | exit 0, 59-byte PPM | exit 0, 59-byte PPM |
| PPM `P6\n10 10\n255`, no newline | hangs, killed after 20 s | exit 1, "the header ends early" |
| PPM 100x100 with 3 bytes of pixels | exit 0, "1/10000 identical" | exit 1, "3 bytes of pixels, 30000 expected" |
| PPM 100000x100000 | exit 0, "1/10000000000 identical" | exit 1, "size … outside 1..4096" |
| PPM 2x1, complete | exit 0, 2/2 | exit 0, 2/2 |

`close_viewer`, with ferrispad-90's `cv-test2.sh`:
- f96da06: "other-socket:alive **prefix-match:KILLED**
  this-run-ignoring-TERM:killed after 3 s this-run:killed";
- now: "other-socket:alive **prefix-match:alive** …", with the rest the
  same.

(The harness's stand-in that ignores TERM leaves a `sleep 299` holding
its output pipe, so each run waits until that sleep ends or is killed.
That is the harness, not `close_viewer`.)

With the new helpers, `view-headless-check.sh` ran again on the real VM.
SSH came up in 32 s, the RFB handshake and "vnc ok 123" in Notepad
worked as before, and the VNC frame equalled QMP's screendump in all
1024000 pixels. After `down`, nothing was left. `--selftest`: 43 ok.
shellcheck: no new warning in `winvm.sh`. `view-headless-check.sh` is
clean once `$qpid` is written `${qpid}` before `[,)]` (SC1087).

## Review

ferrispad-90 approved 485c952: the display paths (three selftest layers,
ten mutations red), `close_viewer` (exact argv match, unrelated processes
kept), and the bounded helpers against its fake RFB server (eight hostile
cases end at once with exit 1, the good frame passes). `up --view` without
a guard accepted: it gives nothing beyond `qmp.sock`.

## User verification

The user verified the manual steps on 2026-11-30 ("ok 307"), using the
viewer by hand to run #276's recipe in the VM.
