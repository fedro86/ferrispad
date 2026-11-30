---
id: T0141
title: Drive and screenshot Windows GUI apps in the test VM, and shoot FerrisPad scenarios on Windows
status: done              # todo | review | done
created: 2026-11-29
severity: ~
area: process
release: 0.9.11
depends-on: [T0140]
issue: 299
---

## Goal

T0140 gives a headless Windows 11 VM with commands over SSH. But SSH
commands run in a non-interactive session, so a GUI app started from them
never appears on the guest's desktop. This ticket lets a Claude session do
on Windows what `shoot.sh` does on Linux: start an app in the logged-in
desktop session, press keys, click, and take screenshots. It is still
headless on the host, through QEMU's QMP. The first users are the Windows
checks of #268 (T0136): two launches, Explorer double-click, a minimized
window restored.

## In scope

- **Interactive session.** The base image (T0140) logs the test user on
  automatically at boot. `winvm.sh launch <exe> [args…]` starts a program
  in that desktop session (a scheduled task with `/IT`, or an equivalent
  documented in `SKILL.md`). `winvm.sh explorer-open <path>` opens a file
  the way an Explorer double-click does (`explorer.exe <path>`, run in the
  session).
- **Screenshots.** `winvm.sh shot <out.png>` uses QMP `screendump`,
  converted to PNG, at a fixed guest resolution (1280×800 by default).
- **Input.** `winvm.sh key <combo>`, `type <text>`,
  `click X Y`, `dclick X Y`, `rclick X Y`, `move X Y`, through QMP
  `input-send-event` with an absolute `usb-tablet` pointer and screen-pixel
  coordinates. `winvm.sh wait-window <title regex>` asks the guest over SSH
  (PowerShell) for visible window titles until one matches or a timeout
  expires.
- **Scenarios and montages.** `winvm.sh scenario <scenario.sh> <outdir>`
  runs a bash scenario with these helpers, like `shoot.sh`, between `up`
  and `down`. The new-pr skill's `compare.sh` or a small wrapper makes
  before|after montages from two runs, a master build against a branch
  build. The first scenario is `docs/pr/scenarios/windows/single-instance.sh`:
  FerrisPad with `a.txt`, minimize, open `b.txt` from Explorer and then
  from `cmd`, one shot after each step.
- **The Windows builds to shoot.** CI's `build (windows x64)` job in
  `ci.yml` runs `cargo build --release --locked`, the same build as
  `release.yml`, and uploads `FerrisPad.exe` as a short-retention artifact
  (added by T0136 for the user's Windows check). `winvm.sh fetch-build
  <ref>` downloads the build of a branch or of master with
  `gh run download`, so a before|after montage compares two real MSVC
  release builds, with no toolchain on the host or in the guest.
- **The new-pr skill** gets a short section: when a change is visible on
  Windows, shoot it with winvm, and say on the page which shots come from
  the VM.

## Out of scope

- The base image, SSH and the barriers themselves: T0140.
- Pixel-exact comparison between Windows versions or DPI settings.
- macOS: the user tests on their Mac.

## How to test

### Self-test

```bash
.claude/skills/winvm/winvm.sh --selftest
```

- It still passes, and it also checks that `shot` and the input commands
  talk only to the run's own QMP socket.

### Manual run

1. `winvm.sh up`, then `winvm.sh shot /tmp/…/desktop.png`: the guest's
   desktop, logged in, 1280×800. Nothing appears on the host's desktop.
2. `winvm.sh launch notepad.exe`, `focus Notepad`, `type hello`, `shot`:
   the Notepad window shows "hello". (Without `focus`, the keys go
   elsewhere: a launched program does not get the keyboard by itself.)
3. `winvm.sh scenario docs/pr/scenarios/windows/single-instance.sh <out>
   --app <FerrisPad.exe>` with a FerrisPad Windows build that starts on a
   clean Windows (T0148): the first shot is Windows' "Select an app"
   dialog with FerrisPad as "New"; the later ones show b.txt and c.txt as
   tabs of the first window. That needs T0136. On master each file opens
   a window of its own.
4. `winvm.sh down`: nothing is left running.

## Acceptance criteria

- [ ] GUI apps start in the guest's desktop session, and `shot` captures
      them.
- [ ] Keys, text and clicks reach the guest at the given coordinates.
- [ ] The Windows single-instance scenario runs end to end and produces
      before|after montages.
- [ ] Still nothing on the host's desktop: `--selftest` covers the new
      commands.
- [ ] `cargo test`, `cargo clippy --all-targets --all-features`, and
      `cargo fmt --check` all pass with zero warnings.

## Affected files

- `.claude/skills/winvm/winvm.sh`, `SKILL.md`, the autounattend template
  (autologon).
- `docs/pr/scenarios/windows/` (new) and its README line.
- `.claude/skills/new-pr/SKILL.md`: the Windows section.

## Notes

- Origin: the user, 2026-11-29, with T0140.
- Autologon keeps the test account's password in the guest as the LSA
  secret `DefaultPassword` (encrypted, SYSTEM only; T0140 checks that no
  plaintext copy is left). The account exists only in throwaway VMs and
  its password is random per base image, so that is acceptable here.

## What was done

### The commands (`.claude/skills/winvm/winvm.sh`)

`launch`, `explorer-open`, `windows`, `wait-window`, `focus`, `shot`,
`key`, `type`, `click`, `dclick`, `rclick`, `move`, `scenario`, `montage`
and `fetch-build`, each usable by hand while a run is up; SKILL.md's
"GUI" section documents them.

- **The desktop session.** `launch` registers a scheduled task with an
  Interactive, unelevated principal for `WINVM\winvm` and starts it.
  `explorer-open` launches `explorer.exe <path>` the same way.
- **The window list.** `windows` runs a small Win32 lister
  (`EnumWindows`) inside the session through `conhost --headless`, so it
  opens no window and takes no focus. It prints
  `win|min<TAB>title<TAB>left,top,right,bottom`.
- **Screen and input** go only through the run's QMP socket:
  `screendump` as PNG, `send-key` for keys and text (US layout),
  `input-send-event` with the absolute `usb-tablet` for the pointer.
- **`scenario`** boots a run, puts `--app` in as `$APP`, runs the file's
  `scenario()` with the helpers, writes `scenario.log`, and ends with
  `down` on success, failure, or TERM/INT/HUP (`scenario_traps`).

### Found by running it on build13's base

- **cmd's 8191-character command line.** The window lister as
  `-EncodedCommand` was too long ("The command line is too long"). PowerShell
  scripts now go to the guest on stdin (`run_ps`), and the lister is
  written to a file and run with `-File`.
- **"winvm" did not resolve** for the task principal ("The parameter is
  incorrect. (10,8):UserId"): the computer is named WINVM too. The
  principal is `$env:COMPUTERNAME\winvm`.
- **A launched program does not get the keyboard**: text typed right
  after `launch` was lost (Windows' foreground lock). `focus REGEX` clicks
  the middle of the window's title bar (real input through QMP), and keys
  then reach it. Checked with Notepad and with cmd (`echo … & ver` ran).
- **The default app is protected.** `reg delete …\.txt\UserChoice` is
  "Access is denied" (UCPD running). The scenario registers FerrisPad
  under `HKCU\Software\Classes\.txt\OpenWithProgids` and makes the
  user's choice in the "Select an app" dialog: FerrisPad (listed as
  "New") then "Always". The dialog draws its frame seconds before its
  content: at 5 s the clicks fell through to Notepad, so the scenario
  waits 15 s and shoots it first. "Always" set `UserChoice` to the new
  ProgId with a valid hash (checked with a probe handler).
- **`fetch-build pr/N`** took the branch's latest successful run; it now
  takes the PR's head commit.
- **FerrisPad's Windows build did not start on the clean base**: `--version`
  exited 53 (0xC0000135, STATUS_DLL_NOT_FOUND) because the MSVC build
  imports `VCRUNTIME140.dll`, which a fresh Windows 11 lacks (0.9.10 and
  0.9.11-rc.1 alike). Reported; fixed by T0148 (#298), checked on this
  base: before `--version` exit 53 and no window, after exit 0 and the
  start page.

### The #276 scenario, end to end

`docs/pr/scenarios/windows/single-instance.sh`, run with local
`x86_64-pc-windows-gnu` builds with a static CRT (dev aids, not
committed; the evidence of record for #276 is the MSVC CI artifact after
T0148): master 24d7136 against ticket/T0136 cea0e5c, both exit 0.

- master: each open is a window of its own; after c.txt the window list
  holds three FerrisPad windows (a.txt still minimized), one tab each;
- T0136: one window, restored after the minimize, with tabs a.txt |
  b.txt | c.txt, in front of cmd.

The montages are labelled "local gnu build".

### The keyboard after a forwarded open (#276)

ferrispad-03 saw an inactive-looking title bar on FerrisPad after c.txt
was typed into cmd. `foreground` now reports the active and focus windows
(`GetGUIThreadInfo`), and the scenario's step 5 types a command that
writes a file if cmd gets it, or lands in c.txt if FerrisPad does.

- On ticket/T0136 cea0e5c with cmd in **Windows Terminal**, after the
  forward FerrisPad's window was the foreground window but its thread had
  `active=(none) focus=(none)`: raised, never activated. The keys went
  nowhere. With **conhost**, active and focus were FerrisPad's and the
  keys landed in c.txt. On master each open is a new process, activated.
- Handed to T0136 (ferrispad-39). Its fix (8da19c9, then 57cf480 with a
  hung-window skip and a detach guard) activates the window, or else
  flashes its taskbar button; checked in this VM with both hosts, and a
  forward to a minimized window from cmd (results in the PR page).
- `console-host` pins the host per scenario (`CONSOLE_HOST`), since
  "Let Windows decide" opened cmd in conhost in some runs and in Windows
  Terminal in others, on the same base.
- `focus` once clicked the middle of cmd's title bar where FerrisPad's
  window covered it, so cmd's keys went into FerrisPad. It now clicks a
  part of the title bar that no window above covers.

### Scenario limits

- `explorer_open` starts `explorer.exe <path>` from a scheduled task, not
  from a real double-click. On master, after b.txt from Explorer, the new
  window was not activated (the foreground stayed Program Manager); with
  T0136 the forwarded open was. Probably the task launch, not FerrisPad:
  not chased.
- The "Select an app" choice is made by coordinates (first "Suggested
  apps" row, "Always") on the 1280x800 screen, after a 15 s wait.

### Checks

`--selftest`: all lines ok, including the GUI commands' QMP JSON (on a
fake socket) and "clean: a scenario stopped by TERM ends with down" (red
without the EXIT trap). Mutations: `display` 4 lines, `fwd` 2, `disk` 1,
`env` 1, `net` 2, `setsid` 1. Nothing left running after any run.

## Review fixes (ferrispad-90 on 8e3c280)

1. **`fetch-build` is pinned.** It resolves one commit first (a PR's
   head, a SHA, or a branch's head through the API) and takes that
   commit's successful run; with none yet it fails ("no successful ci.yml
   run for pr/276 at f7a26c9… (yet)", seen live while 39's push was in
   CI). It prints `run <id> for <sha>` and the artifact's digest
   (`sha256:…` from the API), and refuses a non-empty outdir.
2. **`ps_quote` and the typographic quotes.** PowerShell also ends a
   single-quoted string at U+2018–U+201B; all four are doubled like `'`.
   Selftest line "ps_quote: ' and U+2018–U+201B are doubled"; without the
   fix: "FAIL ps_quote: a typographic quote ends the string".
3. **A TERM during a scenario** no longer waits for the scenario: it runs
   in the background and `wait` is interrupted; the EXIT trap kills its
   process tree (`kill_tree`) before `down`. Live: TERM to winvm.sh's pid
   while the scenario slept 300 s, exit after 1 s, nothing left.
4. **`win_arg`** follows `CommandLineToArgvW`: backslashes before a `"`
   and at the end are doubled. Selftest line, red with the old quoting.
5. **`focus`** says in a comment that untitled windows (menus, flyouts)
   are not in its "above" list.
6. (in 1) the outdir must be empty or new.
7. **SKILL.md** says each `launch`/`explorer-open` task stays registered
   until `down` removes the run.

## ferrispad-90's nits (on 13cb4d7, approved)

- **A TERM to `cmd_scenario`**: selftest line "clean: cmd_scenario stopped
  by TERM runs down and kills the scenario's processes" (up and down
  stubbed, a scenario sleeping `sleep 61.7`, TERM to its shell); without
  `kill_tree` in the EXIT trap it reads "FAIL clean: a TERM on
  cmd_scenario leaves the scenario's processes".
- **`close REGEX`**, new: WM_CLOSE to the first visible window whose title
  matches, posted from inside the desktop session (over SSH the session's
  window titles are invisible, so `taskkill /fi "windowtitle eq …"` found
  nothing in #276's recipe run). The pattern keeps its spaces; only the
  line end is stripped.
- The page's 1a4352a row and its footer.

## ferrispad-90's last notes (on 7bb5f08, approved)

- **`close` and conprobe.** In #276's activation trials, 13 closes of the
  probe window missed ("no visible window matches /^conprobe /"). A timed
  rerun (`T0141.saved/close-probe2/run.log`) showed why: under load each
  of `foreground`, `windows` and `close` takes 10–20 s, so the close came
  about 50 s after the launch, after the probe's own 30 s timer had shut
  its window. With a 300 s timer (`close-probe3/run.log`) `close` finds
  and closes it in both rounds, plus a FerrisPad control.
- **A bug I added in 7bb5f08**, found while checking that:
  `[WinvmClose]::First((… ) -replace '[\r\n]+$', '')` split the method's
  argument at the comma, so the closer failed every time. Fixed with one
  more pair of parentheses (7ef5df1). The closer's PowerShell now comes
  from `close_script`, and a selftest line checks that `First` gets one
  argument (a quote- and paren-aware scan): "close: the closer calls First
  with one argument"; with 7bb5f08's line it reads "FAIL close: the closer
  calls First with 2 arguments".
- `close`'s regex has a 2 s timeout, and an invalid one is reported
  ("invalid regex: parsing "[" - Unterminated [] set."). SKILL.md says
  `close` takes a .NET regex, `wait-window` and `focus` bash ERE.


## Review

ferrispad-90 approved 90ba07f: the selftest passes (with the closer's
argument check red on 7bb5f08's line), a PowerShell parse of the closer
counts one argument to `First`, and the closer run with stubs returns the
title intact. The awk line stays; pwsh is not a dependency.

## User verification

The user verified the recipe on 2026-11-30 ("ok 301").
