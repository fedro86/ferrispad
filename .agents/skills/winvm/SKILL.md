---
name: winvm
description: A headless Windows 11 test VM under QEMU (KVM on a Linux x86_64 host, Apple's hvf on an Apple Silicon Mac). Build an unattended base image once from a Windows 11 ISO, then boot throwaway copies of it, copy files in and out, and run commands over SSH, without ever showing anything on the host's desktop (`view`, for a person at a terminal, is the one exception). Use when a change must be checked on real Windows (a Windows-only code path, a cross-built test binary, an installer), not only built for it.
---

# winvm: a throwaway Windows 11 VM for tests

`winvm.sh` (next to this file) gives an agent session a Windows 11 machine
it can boot, use and throw away, headless, on a Linux x86_64 host with
KVM (an x64 Windows) or on an Apple Silicon Mac with Apple's Hypervisor
framework (an ARM64 Windows; see *macOS host* below). It
knows nothing about the project that uses it: copy this folder into any
project or agent setup as is.

**`view` is for a person only. Agents never call `view` and never
start `vncviewer`**: they put a window on the person's desktop. `view`
refuses with no TTY on stdin, or with an agent marker set (`WINVM_AGENT`,
which `scenario` exports, or Claude Code's `CLAUDECODE`). An agent may
run `up --view` for a headless check of the display, since it opens no
window, as FerrisPad's
`docs/pr/scenarios/windows/view-headless-check.sh` does. An agent that needs the screen uses `shot`. See *view*
below.

## When to use it

- A change touches Windows-only code (`#[cfg(windows)]`, a named pipe, a
  registry key, a file association) and CI only **builds** for Windows.
- A test binary cross-built on the host must run on real Windows.
- A GUI change must be seen on Windows: start the app in the guest's
  desktop, press keys, click and take screenshots (see *GUI* below).

## Commands

```bash
W=.agents/skills/winvm/winvm.sh            # on the host: Linux with /dev/kvm, or an Apple Silicon Mac
$W --selftest                              # the barriers below, without booting anything
$W build-base --iso ~/Downloads/Win11.iso  # once: unattended install into the base image
$W up                                      # boot a throwaway copy, wait for SSH
$W run ver                                 # output and exit code of a command
$W put ./t.exe 'C:\t\t.exe'                # copy in (the folder is created)
$W get 'C:\t\out.txt' ./out.txt            # copy out
$W down                                    # stop it; the copy is deleted
$W status | verify-base | print-cmd up
$W upgrade-base                            # macOS: add viogpudo to an older ARM64 base (below)
$W view                                    # a person only: see and use the VM (below)
```

On a Mac, run them straight from the terminal (Homebrew's tools; see
*macOS host*). On Linux, from a sandbox without `/dev/kvm` (for example
a Flatpak terminal), run them on the host:
`flatpak-spawn --host bash -lc '<checkout>/.agents/skills/winvm/winvm.sh …'`.

- `run` passes its arguments as one command line to the guest's default
  shell, `cmd.exe`. Its exit code is the remote one. Every call is limited
  to `WINVM_TIMEOUT` seconds (600), after which it exits with 124. Since
  the shell is `cmd.exe` already, write `run ver`, not `run cmd /c ver`:
  a nested `cmd /c` gets the quoting wrong and fails.
- One run at a time. `up` refuses while one is up.
- Missing tools (`qemu-system-x86_64`, `qemu-img`, `swtpm`, `xorriso`,
  `socat`, OpenSSH, `curl`) come from nixpkgs through `nix shell`, and OVMF from
  `nixpkgs#OVMFFull.fd`. `WINVM_NIX_FLAGS="--inputs-from ."` takes them from
  the current flake's pinned nixpkgs instead of the registry's. On macOS
  they come from Homebrew (see *macOS host*).

## GUI: the guest's desktop, still headless on the host

A command over SSH runs in a session with no desktop, so a GUI program
started there never appears. These commands work on the **logged-on
desktop session** (autologon brings it up at every boot) and on the
guest's screen, which exists only inside QEMU. Each is one line, usable by
hand while a run is up:

```bash
$W launch 'C:\Windows\System32\notepad.exe'      # start a program in the desktop session
$W explorer-open 'C:\t\a.txt'                     # what a double-click in Explorer does
$W windows                                         # visible windows: "win<TAB>title<TAB>L,T,R,B" ("min…" if minimized)
$W wait-window 'Notepad' 30                        # until a title matches (bash ERE), or fail
$W focus 'Notepad' 30                              # click its title bar: keys go there
$W foreground                                      # who has the keyboard (active, focus)
$W close '^c\.txt - FerrisPad$'                    # WM_CLOSE to the first matching window
$W console-host terminal|conhost                   # where cmd windows open
$W key ctrl+s   |   $W key super+m Return          # key combos, xdotool names
$W type 'hello world'                              # ASCII text, US layout
$W click 640 400 | dclick X Y | rclick X Y | move X Y   # screen pixels
$W shot /tmp/out/desktop.png                       # the screen, as PNG (1280x800)
```

- **A bigger screen.** `WINVM_SCREEN=1920x1080 $W up` (or `scenario`)
  boots the VGA at that mode: QEMU's `xres`/`yres`, which OVMF takes as
  its resolution. Windows' basic display driver still shows the base's
  1280x800 desktop, scaled with black bars, until a program in the
  session calls `ChangeDisplaySettings` for the new size. FerrisPad's
  `docs/pr/scenarios/windows/store-desktop.ps1` does it, started with
  `launch` (T0184). Without `WINVM_SCREEN` the command line is unchanged.
  On the macOS profile it sets virtio-gpu's `xres`/`yres` (1280x800
  without it), and Windows' viogpudo driver follows that mode by itself:
  the desktop comes up at the new size, with no `ChangeDisplaySettings`
  (T0200).
- **Shoot an app both widened and narrowed.** When FerrisPad (or any
  app) is checked in a run, take one shot of its window widened and one
  narrowed: at its default size the window is a bit narrow and some
  elements reflow, as they should. There is no resize command: widen it
  with `focus` then `key super+Up` (maximize) or a large `WINVM_SCREEN`,
  and narrow it again with `key super+Down` or its default size (the
  user's rule, T0200).

- **`launch`** registers a scheduled task with an *Interactive* principal
  for the test user, unelevated, and starts it: the program runs in the
  desktop session the way a user's start would. Its working folder is the
  program's own. Arguments are quoted as Windows' `CommandLineToArgvW`
  reads them back (backslashes before a quote and at the end doubled).
  Each `launch` and `explorer-open` registers a task of its own
  (`winvm-<time>`); they stay registered until `down` removes the run. The task's
  user is `WINVM\winvm`: the base's computer is named WINVM, so a bare
  `winvm` does not resolve.
- **A launched program does not get the keyboard.** Windows keeps the
  foreground from a program started by a task, so keys typed right after
  `launch` go elsewhere. **`focus REGEX`** waits for the window and clicks
  the middle of its title bar: QMP input is real input, so the click
  brings it forward and keys reach it. Use it before `type`/`key`. It
  clicks a part of the title bar that no window above covers (a click on
  a covering window once sent cmd's keys into FerrisPad), or, when the
  whole bar is covered, an uncovered point inside the window; with none,
  it fails.
- **By hand, chain the steps with `&&`.** A scenario stops at its first
  failing helper; a hand-typed sequence does not. After a failed `focus`,
  `key alt+F4` closes whatever has the keyboard: once, the main FerrisPad
  window instead of a second one.
- **`foreground`** prints the foreground window and, from
  `GetGUIThreadInfo` on its thread, the active window and the one with
  the keyboard focus. A window can be the foreground one yet have no
  active or focus window (raised but not activated): keys typed then are
  lost. That told T0136's raise gap apart from a scenario artifact.
- **Two regex dialects.** `wait-window` and `focus` match titles in bash
  (`=~`, POSIX ERE). `close` matches inside the guest, with a .NET regex
  (2 s timeout; an invalid pattern is reported as such). Plain text and
  `^`, `$`, `.`, `\.`, `|` read the same in both.
- **`close REGEX`** posts `WM_CLOSE` (what the close button does) to the
  first visible window whose title matches, from inside the desktop
  session. Over SSH the session's window titles cannot be seen, so
  `taskkill /fi "windowtitle eq …"` finds nothing; and `focus` + `alt+F4`
  closes whatever has the keyboard if the focus fails.
- **`console-host terminal|conhost`** pins where a console program opens
  for the test user (`HKCU\Console\%%Startup`): Windows Terminal, Windows
  11's default, or the classic console. "Let Windows decide" changed
  between runs on the same base, and the two behave differently for
  foreground rules (the terminal is its own process).
- **`windows`** reads the window list inside the session through a task
  run by `conhost --headless`, so it opens no window and takes no focus.
  Each line ends with the window's rectangle in screen pixels, the same
  coordinates `click` takes. Windows without a title (some system popups,
  the "Select an app" dialog) are not listed: take a `shot`.
- PowerShell scripts go to the guest on stdin (`run_ps`), not as
  `-EncodedCommand`: the window lister's encoded form went past cmd's
  8191-character command line.
- **`shot`, `key`, `type`, `click`** and the other pointer commands talk
  only to the run's QMP socket (`$WINVM_HOME/run/qmp.sock`); the pointer
  is the absolute `usb-tablet`, so coordinates are screen pixels of the
  size the guest reports (read once per run from a screendump).
  QEMU serves one QMP session at a time, so a pointer command computes
  its events (and reads the screen size) before it opens its session
  (`pointer_at`); piping a producer that itself needs QMP into
  `qmp_session` hangs (T0155).
- **`scenario <scenario.sh> <outdir> [--app <local exe>]`** boots a run,
  copies the app in as `$APP` (`C:\app\<name>`), runs the file's
  `scenario()` with the helpers `shot NAME`, `key`, `type_text`, `click`,
  `dclick`, `rclick`, `move`, `launch`, `explorer_open`, `wait_window`,
  `focus`, `windows`, `run`, `put` and `get`, writes `scenario.log`, and
  shuts the run down, even on failure or a TERM/INT/HUP. (`type_text`, not `type`, so bash's own
  `type` keeps working.)
- **`montage <before> <after> <outdir> [labels]`** makes one labelled
  before|after PNG per shot found in both folders.
- **`fetch-build <branch | sha | pr/N> <outdir>`** downloads the Windows
  build a successful CI run made, with `gh run download`
  (`WINVM_FETCH_WORKFLOW`, default `ci.yml`; `WINVM_FETCH_ARTIFACT`,
  default `*windows*`). It always resolves one commit first (a PR's head,
  a SHA, or a branch's head now) and takes that commit's successful run,
  never an older run of the branch; with none yet, it fails. It prints
  `run <id> for <sha>` and each matching artifact's digest, so a caption
  can name the build, and it wants an empty (or new) outdir. A run has no
  network, so builds are fetched on the host and `put` in, never
  downloaded by the guest.
- **File associations.** Windows 11 protects the default app of a type
  (`UserChoice`, with a hash, guarded by the UCPD driver): a script cannot
  delete or write it. A scenario registers the app as a possible handler
  (`HKCU\Software\Classes\.txt\OpenWithProgids`) and makes the user's
  choice in the "Select an app" dialog that the first `explorer_open`
  shows: the new app is the first "Suggested apps" row, then "Always".
  The dialog draws its frame seconds before its content, so wait (15 s)
  and `shot` it before clicking.
- **The base is a clean Windows.** It has no Visual C++ runtime
  (`VCRUNTIME140.dll`): a build that needs one fails to start there, as it
  would on a user's fresh install (found with this VM, T0148).

Autologon keeps the test user's password in the guest, as an LSA secret.
The account exists only in throwaway VMs, and the password is random per
base image, so that is acceptable here.

## view: a person sees and uses the VM

`view` shows a run's screen in a window on the person's desktop, with
mouse and keyboard, for trying a build by hand. For a person at a
terminal only. Agents and scenarios never use it, and it refuses them:

- **No TTY on stdin, refused.** This guard catches the agents: a Claude
  Code command has no TTY, and `flatpak-spawn --host` passes none
  through either.
- **An agent marker, refused.** `WINVM_AGENT` is exported by `scenario`
  for everything its scenario starts, and any automation may set it.
  `CLAUDECODE` is set by Claude Code in the commands it runs.
  `flatpak-spawn --host` drops both, so the TTY test stays the main guard.
- **No desktop in the shell, refused.** Without `DISPLAY` or
  `WAYLAND_DISPLAY` there is nowhere to show the window.

```bash
$W view          # with no run up: boots one with a display (up --view), then opens the viewer
$W up --view     # boot with the display, but open nothing yet
$W down          # also closes the viewer
```

- **The display.** QEMU can't add a display to a running VM:
  `display-update` answers "Can not find vnc display" (QEMU 11.1). So
  the run must start with one: `view` boots it with `up --view`. A run
  started with plain `up` has none. `view` then says so: `down`, then
  `view`.
- **The VNC server.** `up --view` adds one, `-vnc
  unix:$RUN/vnc.sock`, and nothing else. It listens on a Unix socket
  (mode 0600) in the run's 0700 folder, **never on TCP**, not even
  127.0.0.1. `-display none` stays.
- **Who can connect.** Only the person's own user can reach the
  socket, and that user can already drive the screen through
  `qmp.sock`.
- **The viewer** is TigerVNC's `vncviewer`, from `nix shell
  nixpkgs#tigervnc` (`WINVM_NIX_FLAGS` applies). It takes a Unix socket
  path as its server. `remote-viewer` and `gvncviewer` take only
  `host:port` for VNC.
- **The viewer's options.** `-RemoteResize=0` keeps the guest's
  resolution, which shots and scenarios rely on.
  `-ReconnectOnError=0 -AlertOnFatalError=0` let it end quietly when the
  VM goes down.
- **In the viewer.** F8 opens TigerVNC's menu, for example to send
  Ctrl+Alt+Del. TigerVNC keeps its connection history in
  `~/.config/tigervnc/`.
- **Without nix,** `view` prints the `vncviewer` command to run.
- **Closing.** Closing the viewer leaves the VM running. `down` closes
  the viewer, the process whose command line names this run's socket,
  then stops the run as always.

## macOS host (Apple Silicon)

On an Apple Silicon Mac (T0195), `winvm.sh` picks the `darwin-arm64`
profile from `uname`: an **ARM64 Windows 11** under
`qemu-system-aarch64 -M virt -accel hvf`, at native speed. An x64
Windows would be fully emulated there (TCG) and unusable, so an x64 base
from a Linux host is of no use on a Mac: build an ARM64 base from a
Windows 11 ARM64 ISO. Every command and every barrier is the same.
`WINVM_PROFILE=linux-x86_64|darwin-arm64 print-cmd up` prints the other
host's command line (it starts nothing).

**A fresh Mac needs:**

```bash
brew install bash qemu swtpm xorriso socat   # jq, curl, OpenSSH, perl and script are in macOS
brew install imagemagick                     # optional: only for `montage`
```

- **bash 4 or later.** macOS's `/bin/bash` is 3.2; the script re-runs
  itself with Homebrew's (`/opt/homebrew/bin/bash`) when started by an
  old one.
- No nix: `ensure_tools` names the missing formulae instead.
- **No setsid, timeout or flock** on macOS: the system perl stands in
  (`POSIX::setsid` for the launcher, which Linux uses too, an `alarm`
  for the time limit, which passes a TERM, INT or HUP on, a
  `flock` for the self-test's QMP stub). `--selftest` tries the launcher
  and the time limit on this host. Hashes use `shasum -a 256` (macOS's
  `sha256sum` has no `-c`).
- **Short paths.** A Unix socket's path has room for 103 bytes on macOS:
  the default `WINVM_HOME` is fine, a deep one is refused with a message.
- The firmware is the edk2 aarch64 build that Homebrew's qemu ships
  (`share/qemu/edk2-aarch64-code.fd`, `edk2-arm-vars.fd`;
  `WINVM_OVMF_DIR` overrides it).

**What differs from the x64 guest:**

- **Devices**, all driven by Windows' own drivers except the NIC and
  the screen: NVMe
  for the disk, the two CDs as SCSI CD-ROMs on USB (`usb-bot`), a USB
  keyboard (the virt machine has no PS/2 one) and the USB tablet, a
  TPM 2.0 from swtpm on the sysbus (`tpm-tis-device,ppi=off`: hvf
  refuses the PPI's RAM region, which is not 16 KiB aligned), and
  **virtio-net**, and **virtio-gpu** for the screen.
- **The NIC driver.** Windows ARM64 has no driver for any of QEMU's
  emulated NICs. `build-base` downloads the virtio-win ISO (pinned by
  version and sha256, cached in `$WINVM_HOME/cache`), puts its
  `NetKVM\w11\ARM64` folder (Microsoft-signed) on the unattend CD, and
  `winvm-setup.ps1` installs it with `pnputil` before sshd.
- **OpenSSH** is the ARM64 MSI of the same Win32-OpenSSH release, pinned
  by its own sha256.
- **No Secure Boot.** The edk2 aarch64 firmware has no Microsoft keys
  enrolled; the unattend's `LabConfig` bypass covers Windows 11's check.
  Device encryption, which needs Secure Boot, does not start either;
  `PreventDeviceEncryption` is set and checked all the same.
- **The screen** (T0200) is `virtio-gpu-pci`, sized by `WINVM_SCREEN`
  (`xres`/`yres`, which its EDID offers; 1280x800 by default). edk2
  drives it with its VirtioGpuDxe, and Windows with **viogpudo**, the
  virtio-win ISO's Microsoft-signed display-only driver
  (`viogpudo\w11\ARM64`, from the same pinned ISO as NetKVM): no
  signing prompt. QMP's `screendump` reads it as on the x64 guest.
  Measured: "Red Hat VirtIO GPU DOD controller" at 1280x800, and at
  1920x1080 under `WINVM_SCREEN=1920x1080`, by
  `Win32_VideoController` and by `shot`. Without viogpudo, Windows has
  no driver for it and `shot` shows only QEMU's "Display output is not
  active".
- **`build-base` keeps `ramfb` as well, during the install only.** The
  install CD's boot loader stops after reading 1.4 MB on virtio-gpu
  alone (no key gets it further), so a build has `-device ramfb,id=fb0`
  next to virtio-gpu. Setup draws on ramfb, at 800x600, and the build's
  progress and failure screendumps read `fb0`. The specialize pass
  installs viogpudo from the unattend CD (`pnputil`), bound to the
  build's virtio-gpu, the device every run boots with; `winvm-setup.ps1`
  checks that it drives the screen before it installs sshd. A run (`up`,
  `view`, `scenario`) has virtio-gpu only, never ramfb; the self-test
  checks both rules.
- **`upgrade-base`** puts viogpudo into an ARM64 base built before
  T0200, without a rebuild (2 min 32 s on the M1 Pro, against 46 min for
  a build). The base itself is never booted: a run boots an overlay on
  it, installs the driver over SSH and shuts Windows down cleanly; the
  overlay is committed into an APFS clone of the base (`cp -c`), which
  takes the base's place by a rename, with a new `base.sha256`. A
  verification boot must then show the VirtIO GPU and the desktop
  session, or the old base is put back. It does nothing to a base that
  has viogpudo already. **Autologon** is why it is careful: the base
  holds `AutoLogonCount=1`, each boot from it uses that one logon (a run
  sees 0), and a boot from a state with 0 turns autologon off for good
  (`AutoAdminLogon=0`). A committed boot would leave every later run at
  the lock screen, so `upgrade-base` sets the count back (the count it
  sees, plus one) before the shutdown.
- **view** opens TigerVNC's `vncviewer` from PATH
  (`brew install tiger-vnc`), and prints the command without one. A
  macOS shell has a desktop unless it came in over SSH. The TTY and
  agent-marker guards are the same.
- FerrisPad's `windows-arm64` build runs natively; its x64 build runs
  through Windows' own x64 emulation.

**Cost**, measured with Windows 11 Pro 26H2 (`10.0.26300.9457`, retail
Client ARM64 ISO — General Availability, not an Insider/preview build;
one annual release ahead of the Linux x86_64 base's 25H2 build 26200 on
the same `ge_release` servicing branch, matching what Windows 11 26H2
users run) on an Apple M1 Pro (10 cores, 16 GB RAM), with `WINVM_CPUS`
(4) and `WINVM_MEM=4G` (the default is 6G):

- disk: the base takes 12.4 GiB (`base.qcow2`, 13.3 GB), and can grow
  sparsely up to `WINVM_DISK` (64G). The pinned downloads take about
  0.9 GB in `$WINVM_HOME/cache` (`virtio-win`, 840 MB; the OpenSSH MSI,
  6 MB). A run's overlay starts empty and holds only that run's writes:
  about 110 MB for a short SSH smoke run, up to ~1 GB for a GUI run;
- `build-base`: 46 min (46m 54s wall: ~45 min unattended install from
  the 8.5 GB ISO over USB-BOT plus ~1.5 min verification boot; with no
  network, Windows fetches no updates). T0200's build, with viogpudo
  and ramfb next to virtio-gpu, took 34 min (12:17 to 12:51 wall) for a
  base of the same size (`base.qcow2`, 13.3 GB);
- `upgrade-base` (an older base): 2 min 32 s, verification boot
  included;
- `up`: 21 s to SSH (`21–22 s` wall; 13–21 s on virtio-gpu, T0200);
  `down`: under 1 s (`0.06–0.10 s`);
- while a run is up, the guest has `WINVM_CPUS` (4) vCPUs and
  `WINVM_MEM` (6G default; 4G works well when memory is shared) of RAM.
  Nothing runs while it is down.

## The barriers: nothing reaches the host's desktop

A Wine run once opened a dialog on a user's real desktop through Wine's
Wayland driver, and QEMU's default display would do the same. So every
QEMU start goes through one function, which `--selftest` checks:

1. **No display.** `-nodefaults -display none -monitor none -serial none`;
   no VNC, SPICE, GTK or SDL. The guest's screen exists only inside QEMU,
   reachable through QMP on a Unix socket in the run's own folder. The
   one exception is `up --view`, for `view`. It adds a VNC server on a
   Unix socket in that folder, never on TCP. The self-test checks that
   `build` and `up` name no display, that `view` adds exactly that one,
   and that a scenario boots plain `up`.
2. **No desktop in the environment.** QEMU and swtpm start under `env -i`,
   with no `DISPLAY`, `WAYLAND_DISPLAY`, `WAYLAND_SOCKET` or session bus,
   and a private, empty `XDG_RUNTIME_DIR`.
3. **One process group.** swtpm and QEMU start through one launcher,
   the cleared environment then perl's `POSIX::setsid`, on both hosts:
   macOS has no `setsid`, and util-linux's forks away from the recorded
   pid when the caller has job control on (`set -m`). Under `set -m` the
   launched process already leads its own group and keeps it. `down`
   kills the group, and the recorded pid itself (stopped before its
   setsid, it leads no group yet), and fails
   if anything of it is left. A failed or killed (TERM, INT, HUP) `up` or
   `build-base` stops its group and removes its folder too. The self-test starts a `sleep` through the
   same launcher and checks that it leads a group of its own.
4. **One way in, nothing out.** User-mode networking with a single
   forward, `127.0.0.1:<port>` to the guest's SSH, and no shared folders.
   Every mode (the build, its verification boot, `up`) has `restrict=on`:
   the guest reaches nothing, not the internet, the LAN, or the host's own
   services through 10.0.2.2. Only the SSH forward comes in. What the
   guest needs from outside is downloaded on the host: the build puts
   OpenSSH on the unattend CD, and a run gets the rest (Git for Windows, a
   CI artifact) by `put`. A build with a way out met Windows Update during
   setup: it installed an update and restarted, and the first-logon setup
   never ran. Without a network, the build is the same every time and
   Windows sends nothing.
5. **A clean machine every time.** A run boots a qcow2 overlay on the
   base, and `down` deletes it. The base is read-only once built;
   only `upgrade-base` (macOS) replaces it, from a clone, after a
   verification boot. `verify-base` checks it against its sha256.

`--selftest` exits 0 with every barrier "ok". Its test seam
`WINVM_SELFTEST_MUTATE=display|fwd|disk|env|net|setsid` removes one barrier,
and the self-test must then fail. It checks the QEMU command lines of
both host profiles, whichever host it runs on, and the rest (the
launcher, the time limit, the cleanup paths, `view`'s guards) on this
host's own. The `view` guards have no seam, since a
seam would be a way around them. Ticket T0152 lists the edits to a copy
of `winvm.sh` that turn each of their lines red. `print-cmd build|up|view` prints the exact environment
and QEMU command line a start would use, without starting anything.

## The base image

`build-base --iso <ISO>` installs Windows 11 unattended, headless, into
`$WINVM_HOME/base/` (default `~/.local/share/winvm`, outside every repo):

- the firmware is OVMF with Secure Boot and Microsoft's keys
  (`OVMF_VARS.ms.fd`), with a TPM 2.0 from swtpm;
- the edition is picked by name (`WINVM_EDITION`, default "Windows 11
  Pro"; letters, digits, spaces and `. _ -` only, since it goes into the
  unattend file). **No product key**: Windows stays unactivated;
- there is one local administrator, `winvm`, with a random password in
  `$WINVM_HOME/base/password` (mode 0600). It is created in the
  `specialize` pass as SYSTEM, with `net user` and `net localgroup`: on
  Windows 11 25H2 an oobeSystem `LocalAccount` in the Administrators group
  came out a standard user. Setup logs every `specialize` command line, so
  the account starts without a password, and `winvm-account.ps1` from the
  unattend CD sets it (ADSI `SetPassword`), reading it from a file beside
  it. That script logs its steps, never the password, to
  `C:\Windows\Temp\winvm-account.log`, which `winvm-setup.ps1` copies
  into its own log. At first logon,
  `winvm-setup.ps1` installs the OpenSSH server with key login only. The
  server is PowerShell's Win32-OpenSSH MSI, at a version and sha256 pinned
  in `winvm.sh` (`OPENSSH_URL`, `OPENSSH_SHA256`): `build-base` downloads
  it on the host into `$WINVM_HOME/cache`, checks it, and puts it on the
  CD. The key is an ed25519 key made for this base
  (`$WINVM_HOME/base/id_ed25519`). It also turns sleep off and shuts down.
  It logs to `%USERPROFILE%\winvm-setup.log`, and fails loudly when it is
  not elevated;
- the base counts as ready only after a **verification boot**: a throwaway
  overlay on the new base must answer `ssh … ver` within 15 min, with C:
  fully decrypted and `PreventDeviceEncryption` set, no copy of the
  password in Setup's folders, the temp folder or the profile
  (`password_scan`), the test account logging on
  with its password and not with an empty one (`LogonUser`, the script
  on stdin), and its console session active. Otherwise
  `build-base` fails, and nothing is marked ready. The install itself is
  bounded by `WINVM_BUILD_HOURS` (2 h);
- **no BitLocker**: Windows 11 24H2 and later turn on device encryption by
  themselves on a machine with a TPM and Secure Boot, and every run would
  then rewrite the whole disk into its overlay (about 20 GB, seen on the
  second build). The `specialize` pass sets `PreventDeviceEncryption`
  before that can start, and `winvm-setup.ps1` refuses to finish on an
  encrypting disk;
- the only input is QMP. Enter is sent every 0.5 s to get past "Press any
  key to boot from CD", and **only until** the CD drive has read 50 MB, the
  sign that Windows PE is loading. Later presses would land in Setup's
  window: the first build's late presses opened Setup's Support link and
  its Cancel dialog. A screendump to `$WINVM_HOME/build/progress.ppm` every
  5 min shows the progress;
- the empty product key (`<Key></Key>`, `WillShowUI Never`) is enough.
  Setup picks the edition by name and asks for no key, so no key is used,
  not even Microsoft's generic installation keys.

The unattend CD holds the password, so it is deleted after the build.
The account exists only in this throwaway VM. **No plaintext secret stays
in the base**: no `specialize` command line holds the password (Setup
logs them in `Panther\UnattendGC\setupact.log`, and writes that log again
at shutdown, after any script could delete it). Setup's copies of the
unattend file in `C:\Windows\Panther` hold the autologon password, and
`winvm-setup.ps1` deletes them (and a registry `DefaultPassword`, if any). Autologon reads the password from an LSA
secret. The verification boot's `password_scan` (`winvm-scan.ps1`, sent
on stdin with the password and a fresh canary) reads every file under
Panther, Sysprep, Setup, debug, `C:\Windows\Temp` and the test user's
profile as bytes, shared-read so open logs are read too, and looks for
the password in ASCII/UTF-8 and UTF-16LE. The canary, which it writes
into the temp folder, must be the only hit: a scan that reads nothing
fails. It lists the files it could not read (loaded registry hives,
lock files) and the folders it could not list, counts the files of each
root, and also reads the values of the Winlogon key. `findstr` was dropped: given several folders it stopped
early without an error, and it skips UTF-16 files.

**The host key is pinned.** The verification boot records the guest's
SSH host key in `$WINVM_HOME/base/known_hosts`, under the alias `winvm`.
Every later connection checks it (`StrictHostKeyChecking=yes`), so another
process listening on the forwarded port, after a crash say, is refused. A
rebuild replaces it.

**The desktop session.** Autologon logs `winvm` on at the console at every
boot; the verification boot checks that the session is active. GUI tests
need it. So the password stays in the base in one place: the LSA secret
`DefaultPassword`, encrypted in the SECURITY hive and readable by SYSTEM
only, which autologon reads at every boot (a run boots the frozen base,
so it cannot be removed after the first logon). A plaintext
`DefaultPassword` value in the Winlogon key must not exist: the
verification fails the build if it does (`winlogon_check`), and logs
`AutoAdminLogon`, `AutoLogonCount` and `DefaultUserName`.

**Nothing is left behind.** `down` deletes the run's overlay, and
`build-base --force` deletes the old base before it starts. A build that
fails, for any reason, deletes its build directory (the unattend CD and
the verification overlay, which BitLocker once grew to 24 GB) and the
unready base. It keeps only the last screen, `$WINVM_HOME/failed-build.ppm`.
With `WINVM_KEEP_FAILED=1` the failed base stays for diagnosis, and the
next `--force` replaces it. `--selftest` checks these three paths on
dummy files, and checks that nothing outside `$WINVM_HOME` is ever removed.

**Cost**, measured with Windows 11 25H2 (build 26200) on a 16-CPU host:

- disk: the base takes 14 GB, and can grow sparsely up to `WINVM_DISK`
  (64G). A run's overlay starts empty and holds only that run's writes:
  about 50 MB for a short run of tests;
- `build-base`: 15 min, the unattended install plus the verification
  boot (with no network, Windows fetches no updates);
- `up`: 25–29 s to SSH; `down`: under 1 s;
- while a run is up, the guest has `WINVM_CPUS` (4) vCPUs and `WINVM_MEM`
  (6G) of RAM. Nothing runs while it is down.

## Example: run a project's Windows tests on real Windows

The guest needs no Rust toolchain. Cross-build the test binary on the host,
copy it in, and run it. For FerrisPad, on a Linux host:

```bash
nix develop -c cargo test --no-run --target x86_64-pc-windows-gnu --test <name>
# prints the path of the .exe under target/x86_64-pc-windows-gnu/debug/deps/
W=.agents/skills/winvm/winvm.sh
$W up
$W put target/x86_64-pc-windows-gnu/debug/deps/<name>-<hash>.exe 'C:\t\t.exe'
$W run 'C:\t\t.exe' <filter>        # libtest output; exit code 0 when all pass
$W down
```

On a Mac this cross-build is not set up: the guest is an ARM64 Windows
and the Mac has no Windows toolchain. Test a Windows **build** there with
`fetch-build`: CI's `FerrisPad-windows-x64-<sha>` artifact runs through
Windows' own x64 emulation.
