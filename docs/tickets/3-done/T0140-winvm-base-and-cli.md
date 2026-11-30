---
id: T0140
title: A headless Windows 11 VM for tests: unattended base image, throwaway runs, commands over SSH
status: done            # todo | review | done
created: 2026-11-29
severity: ~
area: process
release: 0.9.11
depends-on: []
issue: 295
---

## Goal

Windows behaviour (the single-instance pipe of T0136, file associations,
installers, GUI looks) is checked today only by the CI's Windows **build**
and by the user on a real PC. We want a Windows 11 virtual machine on the
development host, under KVM/QEMU, that a Claude session can start, use and
throw away **without ever touching the user's desktop**: copy a binary in,
run it, read its output and exit code, shut down. This ticket delivers the
machine and the command channel. T0141 adds screenshots and input.

The tooling lives in the repo as a skill, `.claude/skills/winvm/`, in a
self-contained folder with no FerrisPad paths in it, so it can be copied
into another project or another Claude setup as is (the user's choice,
2026-11-29).

## In scope

- **Base image, unattended.** `winvm.sh build-base --iso <Win11.iso>`
  installs Windows 11 from the user's ISO (today
  `~/Downloads/os-windows/Win11_25H2_English_x64_v2.iso`) into a qcow2
  base under `$WINVM_HOME` (default `~/.local/share/winvm`, outside every
  repo). It uses OVMF with Secure Boot and an swtpm TPM 2.0 from nixpkgs,
  and an `autounattend.xml` on a generated ISO. The machine is **not
  activated**: no product key anywhere. It gets one local account with a
  random password stored `0600` in `$WINVM_HOME`, and the OpenSSH server
  with a generated ed25519 key, key login only. The base is read-only once
  built.
- **Throwaway runs.** `winvm.sh up` boots a fresh qcow2 overlay on the base
  and `winvm.sh down` deletes it, so every run starts from the same clean
  machine. QEMU runs **headless**: `-display none`, no VNC, no SPICE, no
  stdio monitor. QMP is on a Unix socket in the run's private directory.
  User-mode networking forwards only `127.0.0.1:<free port>` to the
  guest's port 22. There are no shared folders. QEMU runs with a private
  empty `XDG_RUNTIME_DIR`, without `DISPLAY`, `WAYLAND_DISPLAY`,
  `WAYLAND_SOCKET` or the session bus, in its own process group. `down`
  verifies that no process of the run is left.
- **Commands.** `winvm.sh put <local> <remote>`, `get`, and
  `run <command…>` over SSH with the generated key. `run` returns the
  remote exit code and output, and every call has a timeout.
- **`winvm.sh --selftest`**, like `shoot.sh --selftest`. It checks the
  barriers without booting Windows: the QEMU command line has
  `-display none` and no other display, the forward is bound to 127.0.0.1
  only, the disk is an overlay and never the base, and the environment
  carries none of the display variables.
- **`SKILL.md`.** When to use it, the commands, the barriers, the disk and
  RAM cost, and how long a base build takes. A FerrisPad example runs a
  Windows test binary cross-built on the host
  (`cargo test --no-run --target x86_64-pc-windows-gnu`) inside the VM, so
  real Windows runs the tests without a Rust toolchain in the guest.

## Out of scope

- Screenshots, keyboard and mouse input, GUI apps in the interactive
  session: T0141.
- A Rust or MSVC toolchain inside the guest.
- Running the VM in GitHub Actions.
- Activation, Windows Update policy, macOS guests.

## How to test

### Self-test (no Windows boot)

```bash
.claude/skills/winvm/winvm.sh --selftest
```

- Exits 0 and prints every barrier as ok. Removing `-display none` from
  the command line it builds makes it fail.

### Manual run (host with KVM; the first build takes a while)

1. `winvm.sh build-base --iso ~/Downloads/os-windows/Win11_25H2_English_x64_v2.iso`:
   finishes with "base ready". No window opens on the desktop at any
   moment.
2. `winvm.sh up`, then `winvm.sh run ver`: prints
   "Microsoft Windows [Version 10.0.2…]", exit code 0.
3. `winvm.sh run exit 3`: exit code 3.
4. `winvm.sh put <a cross-built test .exe> C:\t\t.exe`, then
   `winvm.sh run C:\t\t.exe`: the tests run on Windows and report their
   result, and the exit code is libtest's. `winvm.sh get` copies a file
   back. (FerrisPad's own Windows pipe tests are T0136's; T0141 runs them.)
5. `winvm.sh down`: no `qemu-system`, `swtpm` or `ssh` process of the run
   is left (`pgrep`), the overlay is gone, and the base's checksum is
   unchanged.
6. `ss -ltn` during a run shows the SSH forward only on 127.0.0.1.

## Acceptance criteria

- [x] A base image is built unattended from the user's ISO, with no key
      and no window on the desktop.
- [x] `up` / `run` / `put` / `get` / `down` work, and every run starts
      from the clean base.
- [x] `--selftest` passes and fails when a barrier is removed.
- [x] The skill folder has no FerrisPad-specific paths. FerrisPad appears
      only in `SKILL.md`'s example.
- [x] `cargo test`, `cargo clippy --all-targets --all-features`, and
      `cargo fmt --check` all pass with zero warnings.

## Affected files

- `.claude/skills/winvm/SKILL.md`, `winvm.sh`, `autounattend.xml.in`
  (new).
- `flake.nix`, only if QEMU/OVMF/swtpm/xorriso are better pinned there
  than run with `nix shell` from the flake's nixpkgs.

## Notes

- Origin: the user, 2026-11-29: "una pipeline di test usando kvm qemu",
  exportable to other Claude instances.
- Desktop safety is the first requirement. On 2026-11-29 a Wine run
  opened a dialog on the user's real desktop through Wine's Wayland
  driver. QEMU's default display would do the same, hence the barriers
  and the self-test.
- Host: `/dev/kvm` is usable by the user (group `kvm`), 16 CPUs, 31 GB RAM.
  Give the guest 4 vCPUs and 6–8 GB by default. The base needs about
  30–40 GB.

## What was done

### The skill: `.claude/skills/winvm/`

It has no FerrisPad paths; FerrisPad appears only in `SKILL.md`'s example.

- **`winvm.sh`**: `build-base --iso <ISO> [--force]`, `up`, `down`,
  `status`, `run <cmd…>`, `put`, `get`, `verify-base`, `print-cmd
  build|up [iso]` and `--selftest`.
  - Tools missing from `PATH` come from nixpkgs through `nix shell`:
    `qemu_kvm`, `swtpm`, `xorriso`, `socat`, `jq`, `openssh`, and OVMF from
    `nixpkgs#OVMFFull.fd`.
  - `WINVM_NIX_FLAGS="--inputs-from <checkout>"` pins them to the flake's
    nixpkgs.
- **`autounattend.xml.in`**: an unattended Windows 11 install.
  - Disk: UEFI GPT on a qcow2 over AHCI.
  - The edition is picked by name (`WINVM_EDITION`, "Windows 11 Pro") with
    an empty `<ProductKey>`. **No key at all**, not even Microsoft's generic
    ones, and Windows stays unactivated.
  - The `specialize` pass creates the test account `winvm` as SYSTEM, with
    a random password (`$WINVM_HOME/base/password`, 0600), and adds it to
    Administrators.
  - Autologon once; FirstLogonCommands runs `winvm-setup.ps1`.
- **`winvm-setup.ps1`**, run in the guest at first logon:
  - it checks elevation;
  - installs the OpenSSH server (`Add-WindowsCapability`, through the NAT)
    with key login only (`administrators_authorized_keys` with a generated
    ed25519 key, `PasswordAuthentication no`);
  - adds a firewall rule and turns sleep off;
  - shuts down.
  - It logs to `%USERPROFILE%\winvm-setup.log`.
- **`SKILL.md`**: when to use it, the commands, the barriers, the cost, and
  the FerrisPad example (a test binary cross-built on the host).

### The barriers

`qemu_args` builds every QEMU command line and `start_vm` starts every run;
`--selftest` checks both.
- `-nodefaults -display none -monitor none -serial none -parallel none`;
  no VNC, SPICE, GTK or SDL.
- QMP only on `<run>/qmp.sock`.
- QEMU and swtpm start under `env -i`: no `DISPLAY`, `WAYLAND_*` or session
  bus, and a private, empty `XDG_RUNTIME_DIR`.
- `setsid`: one process group, killed by `down`, which then checks
  `pgrep -g`.
- User-mode NAT with a single forward, `127.0.0.1:<port>` to guest port
  22; no shared folders.
- A run writes only to a qcow2 overlay. The base is chmod 444 with a
  sha256 (`verify-base`).
- `--selftest` passes, and each `WINVM_SELFTEST_MUTATE=display|fwd|disk|env`
  makes it fail on the right barrier.
- On the first real start, `/proc/<qemu>/environ` held no display or bus
  variables (only nix's QEMU wrapper adds `GIO_EXTRA_MODULES`,
  `GDK_PIXBUF_MODULE_FILE`, `XDG_DATA_DIRS`), and QEMU's pgid and sid
  equalled `group.pid`.

### Problems met on the first build, and their fixes

1. **Late key presses.** "Press any key to boot from CD" was first answered
   by a fixed 40 s of Enter presses. The late ones landed in Setup's
   window: they opened its Support link and its "quit?" dialog. I closed
   them over QMP, and the install went on. `build-base` now presses Enter
   only until `query-blockstats` shows the CD drive read more than 50 MB
   (Windows PE loading), then never again. On the second build: "read
   98314240 bytes; no more key presses".
2. **A standard user instead of an administrator.** On Windows 11 25H2
   (build 26200), the oobeSystem `LocalAccount` with
   `<Group>Administrators</Group>` came out a standard user. FirstLogonCommands
   ran unelevated, and `Start-Transcript` to `C:\` failed under
   `ErrorActionPreference Stop`. sshd never came up.
   - Found over QMP: PowerShell typed into the guest showed no log, UAC
     asking for another admin's credentials, and `net localgroup
     Administrators` listing only `Administrator`.
   - Fix: the account is created in the `specialize` pass as SYSTEM (`net
     user`, `net localgroup Administrators … /add`, `Set-LocalUser
     -PasswordNeverExpires`). The setup script logs to the profile and
     fails loudly if it is unelevated.
   - On the second build, `net user` stopped the `specialize` pass with
     "The password entered is longer than 14 characters … continue? (Y/N)".
     I answered it over QMP, and the template now passes `/y`.
3. **A failed setup would have been marked ready.** QEMU's exit counted as
   success. `build-base` now boots the installed base once from a
   throwaway overlay, and requires `ssh … ver` within 15 min before
   it chmods, checksums and reports "base ready". Otherwise it dies with a
   screendump, and the base stays unmarked.
4. **No upper bound worth the name.** `WINVM_BUILD_HOURS` now defaults to 2.
   The first, broken build was stopped by hand after 80 min: first its
   build script, so it couldn't mark the base ready, then only its own
   process group.

5. **The verification itself was wrong.** The second build's verification
   boot ran `ssh … cmd /c ver`. OpenSSH on Windows already runs a command
   through `cmd.exe`, and the nested `cmd /c` broke the quoting
   (`'ver"' is not recognized`, exit 1). The guest was fine: `up` reached
   SSH in 28 s. The verification now runs `ver`, and SKILL.md says to
   write `run ver`, not `run cmd /c ver`.
6. **BitLocker.** Windows 11 24H2 and later turn on device encryption by
   themselves on a machine with a TPM and Secure Boot. The second base was
   partly encrypted (libguestfs: "Activation of partially decrypted BITLK
   device is not supported"), and every run went on encrypting: 70.7 %
   a minute after boot, and the verification overlay grew to 24 GB in
   15 min. The `specialize` pass now sets `PreventDeviceEncryption=1`
   first. `winvm-setup.ps1` refuses to finish on a disk that is not
   "Fully Decrypted", and the verification requires both "Fully
   Decrypted" and the registry value.
7. **`put` used PowerShell syntax** (`New-Item … | Out-Null`) in a
   `cmd.exe` shell, so the folder was never made. It now runs
   `if not exist "<dir>" mkdir "<dir>"` on the path with backslashes, and
   a failed `mkdir` stops `put`.

### Nothing left behind (ferrispad-03's request)

- `remove_tree` deletes only paths below `$WINVM_HOME`. `down`,
  `--force` and the failure path all use it. `--force` now checks that no
  run is up *before* it deletes the old base.
- `build-base` sets an EXIT trap once its build directory exists. On any
  failure it stops both VMs, keeps only `$WINVM_HOME/failed-build.ppm`,
  and deletes `build/` (the unattend CD with the password, and the
  verification overlay) and the unready base. `WINVM_KEEP_FAILED=1` keeps
  the base for diagnosis.
- `--selftest` checks `down`, a failed build, `--force` on a read-only
  base and the refusal outside `$WINVM_HOME`, on dummy files in a
  throwaway `WINVM_HOME`. A mutation (no removal in `down` or in
  `build_cleanup`) makes exactly those two checks FAIL.

### The third build and the manual run (2026-11-30)

- `build-base --force --iso Win11_25H2_English_x64_v2.iso`: "base ready"
  after 58 min, with no screen on the host at any point. The base takes
  21 GB, sha256 `fae534792824ba161433d2d801ed9ba6703567216ef0400bb8273317e2b52a72`.
  `pgrep` found no `qemu-system` or `swtpm` afterwards, and `build/` was
  gone.
- `--selftest`: all barriers and cleanup checks ok. `verify-base`: "base
  unchanged".
- `up`: SSH on 127.0.0.1:22200 in 27 s. `ss -ltnp`: the only listener is
  `127.0.0.1:22200`, owned by QEMU.
- `run ver`: "Microsoft Windows [Version 10.0.26200.8037]", exit 0.
  `run exit 3`: exit 3. `manage-bde -status C:`: "Fully Decrypted". The
  overlay was 52 MB.
- `put` of a cross-built test binary (`winvm-hello`'s `on_windows` test)
  to `C:\t\deep\t.exe`, which also made the nested folder, then `run`:
  "test result: ok. 2 passed", exit 0. `get` copied back a file written
  in the guest. `put` of a missing local file: exit 255.
- `down`: under 1 s. No process left, `run/` gone, the base's checksum
  unchanged. `du -sh ~/.local/share/winvm`: 21G.

### Cross-building for the example

The dev shell's `rustc` has no `x86_64-pc-windows-gnu` std. The example
uses nixpkgs' mingw cross toolchain, which is fetched from the cache, not
built: `pkgsCross.mingwW64.buildPackages.{rustc,cargo}` and
`pkgsCross.mingwW64.stdenv.cc`, with `-L native=<pkgsCross.mingwW64.windows.pthreads>/lib`
for `libpthread.a`. A small test crate (`winvm-hello`, outside the repo)
cross-builds this way.

## Review fixes (ferrispad-90 on 428f703)

1. **Network.** Every mode (the build, its verification boot, `up`) gets
   `-netdev user,…,restrict=on`: the guest reaches nothing outward, not
   the internet, the LAN or the host's services through 10.0.2.2. The SSH
   forward still comes in. The review allowed the build an outbound path
   for the OpenSSH download from Windows Update; build7 showed why it
   should not have one (below). OpenSSH is now PowerShell's Win32-OpenSSH
   MSI, at a pinned URL and sha256 (`OPENSSH_URL`, `OPENSSH_SHA256`,
   10.4.0.0p1). `build-base` downloads it on the host into
   `$WINVM_HOME/cache` before the old base is touched, checks the sha256
   (a mismatch deletes the file and stops), and puts it on the unattend
   CD; `winvm-setup.ps1` installs it with `msiexec /qn`. autounattend sets
   `BypassNRO`, so OOBE does not wait for a network. Selftest lines "up:
   restrict=on", "build: restrict=on", "OpenSSH MSI: pinned"; with
   `WINVM_SELFTEST_MUTATE=net` both network lines fail. SKILL.md says the
   guest reaches nothing, and that run inputs are downloaded on the host
   and `put` in.
2. **setsid, tested by behaviour.** The old check grepped text that also
   appeared in `cmd_print` and in the check itself. Now one `launcher`
   builds `LAUNCH=(env -i … setsid)`, `start_vm` uses it, and the selftest
   starts `sleep 30` through it and requires its pgid to equal its pid.
   With `WINVM_SELFTEST_MUTATE=setsid`: "FAIL start: the launcher's child
   is in group 1552598, not its own (1552799)".
3. **Host key pinned.** The verification boot `ssh-keyscan`s the guest's
   ed25519 key into `$BASE/known_hosts` under the alias `winvm`. Runs use
   `HostKeyAlias=winvm`, `UserKnownHostsFile=$BASE/known_hosts` and
   `StrictHostKeyChecking=yes`; `up` refuses a base without it. Selftest
   line "ssh: the host key is pinned".
4. **Hygiene.**
   - The previous base had no registry `DefaultPassword`: autologon reads
     an LSA secret. The password was in plaintext in
     `Panther\unattend.xml`, `Panther\unattend-original.xml` and
     `Panther\UnattendGC\setupact.log` (found with `findstr`).
     `winvm-setup.ps1` deletes them, and `DefaultPassword` if present.
   - The verification boot runs `findstr` for the password over Panther,
     Sysprep, Setup and debug (it must find nothing), and requires an
     active `winvm` console session (GUI tests need it, T0141).
   - `WINVM_EDITION` must match `^[A-Za-z0-9 ._-]+$`.
   - `remove_tree` refuses a symlink (selftest line).

Every mutation (`display`, `fwd`, `disk`, `env`, `net`, `setsid`) fails
exactly its own barrier. The base is rebuilt with these changes.

### Rebuilding the base: builds 4 to 8 (2026-11-30)

- **build4** stopped right after "verifying the base". `ssh-keyscan`
  returns non-zero while sshd is not up yet, and under `set -o pipefail`
  the failing `$(… | awk …)` assignment ended the script. Fix: `||
  scanned=""`, and an `ERR` trap that logs the line and the command of
  any unexpected stop.
- **build5 and build6** passed the install but failed the new `findstr`
  check: the password was still in `Panther\UnattendGC\setupact.log`.
  Setup logs every `specialize` command line there (the account was made
  by an inline `net user … <password>`), and writes the log again at
  shutdown, after `winvm-setup.ps1` had deleted it. Fix:
  `winvm-account.ps1` makes the account, reading the name and the
  password from `winvm-user.txt` and `winvm-password.txt` beside it on
  the CD, so no logged command line holds the password.
- **build7** timed out at 2 h on a black screen. Read-only diagnosis of
  the kept disk with `guestfish --ro` (no boot): the account and its
  profile existed, but there was no `winvm-setup.log` and no `sshd.exe`.
  `C:\Windows.old` existed. The System log had "2026-11 Critical Update
  (KB5135000)" and a winlogon restart "Operating System: Upgrade
  (Planned)". The UnattendGC log showed OOBE's zero-day-patch step
  finding, downloading and installing an update ("Detected Reboot
  Required after ZDP install"). The restart swallowed the first logon, so
  the setup script never ran. Builds 1 to 6 had not met this update
  because it is new. Fix: no outbound network in the build either (point
  1 above).
- **build8**, with no network, reached the desktop but never shut down.
  Screenshots through the build's QMP socket showed `winvm` logged on,
  with no `winvm-setup.log`, and `net user winvm` listed no group at all
  (not even Users) and a password that expires: `winvm-account.ps1` had
  run for 6 s (UnattendGC log) but had not completed. Fix: the account
  and its group are made inline again, as in the builds that worked
  (`net user winvm /add`, `net localgroup Administrators`,
  `Set-LocalUser -PasswordNeverExpires`); none of these lines holds a
  secret, because the account starts without a password. The script now
  only sets the password (ADSI `SetPassword`, no child process) and logs
  each step, never the password, to `C:\Windows\Temp\winvm-account.log`;
  `winvm-setup.ps1` copies that log into its transcript.
- **Stopping build8 found a cleanup gap.** A `kill -TERM` of
  `build-base` exited 143 and left the build's QEMU and swtpm running
  (stopped by hand through the run's `group.pid`). Why (found later, and
  corrected here): bash does run the EXIT trap when TERM kills it, but
  inside the trap `$?` is the last completed command's status, not 143.
  A script `trap 'echo status=$?' EXIT; true; while :; do sleep 30;
  done`, given an external TERM, exits 143 and prints "status=0".
  `build_cleanup` begins with `(( status == 0 )) && return 0`, so it took
  the TERM for a success. Fix: `build_traps` also traps TERM, INT and HUP
  into `exit 143/130/129`, so the EXIT cleanup sees a failure. Selftest line "clean: a build stopped
  by TERM cleans up too"; without the TERM trap it reads "FAIL clean: a
  TERM skips the build's cleanup".
- **ferrispad-03's follow-ups (during build9):**
  - *No administrator without a password.* The verification boot runs
    `password_check`: through SSH, with the script on stdin (the password
    is on no command line), `LogonUser` (interactive) must succeed with
    the password `build-base` set, and fail with an empty one with error
    1326 (wrong password). An account that has no password answers 1327
    (blank password restriction) instead, so the check tells a missing
    password from any other refusal. Anything else stops the build, not
    marked ready.
  - *A killed `up`.* `up_traps`: from the moment `up` made its run folder
    until SSH answers, a failure or TERM/INT/HUP stops the run's group
    and removes the run (a boot timeout keeps only its screenshot, outside
    the run). Selftest line "clean: an up stopped by TERM stops its group
    and removes the run", with a real `sleep` started through the
    launcher as the run's group; without the traps it reads "FAIL clean:
    a TERM on up leaves the run". `run`, `put` and `get` start no VM
    process; their `ssh`/`scp` is bounded by `WINVM_TIMEOUT`.
- **build9** was stopped at 3 min (its code predated `password_check`),
  with a TERM: the run's VM stopped and the build folder went, as the new
  traps say.
- **build10** was stopped too, at ferrispad-03's request: ferrispad-90's
  notes below change `winvm-setup.ps1`, which goes on the CD at build
  start, and the base must come from the reviewed commit.

### ferrispad-90's preliminary notes (on the uncommitted tree)

- **B1** `password_check` is called in the verification boot (it was
  defined before it was wired in); a wrong verdict stops the build.
- **B2** `winvm-setup.ps1` throws before installing sshd unless
  `winvm-account.log` has "password set": Setup ignores a specialize
  command's exit code, and Windows may sign in a sole local account that
  has no password. The elevation check runs first, because only an
  elevated process reads SYSTEM's files in `C:\Windows\Temp`.
- **B3** `password_check`'s comment says it runs only in the verification
  boot, whose overlay is thrown away: script block logging may record the
  script, password included, in the guest's event log.
- **B4** `findstr` also scans `C:\Windows\Temp` and the test user's
  profile.
- **B5** The account log no longer gives the password's length.
- **A1** The MSI copied onto the unattend CD is checked against the pinned
  sha256 too. **A2** `curl --proto-redir '=https'`. **A3** Selftest line
  "OpenSSH MSI: a wrong cached file is refused and removed", behavioural
  (a wrong file at the cache name, no network); with the sha256 check
  removed it reads "FAIL OpenSSH MSI: a wrong cached file is accepted,
  kept".
- **C1** `build_cleanup` and `up_cleanup` start with `trap '' TERM INT
  HUP`: a second signal cannot cut the cleanup short. **C2** `set -E`:
  the ERR diagnostic now fires inside the functions build-base calls;
  checked that guarded substitutions (`x=$(…) || x=""`, `if ! y=$(f)`)
  give no false line. **C3** `up`'s own boot-timeout `die` runs after
  `up_traps`, so it stops the group and removes the run.
- **C4 (optional), not done:** `cmd_run`, `cmd_put` and `cmd_get` are
  called in-process (by `put`, and in T0141 by the GUI helpers and the
  scenarios), where `exec` would end the caller. Their `ssh`/`scp` holds
  no VM process and is bounded by `WINVM_TIMEOUT`.

Selftest: all lines ok; each mutation fails only its own barrier
(`display` 4 lines, `fwd` 2, `disk` 1, `env` 1, `net` 2, `setsid` 1), and
nothing is left running afterwards.

- **build11**, from b90e0c1: "base ready" in 15 min (no network, so no
  updates to fetch), "password check: password=True empty=False/1326",
  base sha256 `d0591a72…5945e95`, 14 GB. ferrispad-90 approved the code at
  b90e0c1 and accepted C4.

### After build11: the password scan was blind (2026-11-30)

ferrispad-90's later notes asked for the selftest's cleanup test to run
in a subshell (its `trap '' TERM INT HUP` leaked into the signal tests),
a `-KILL` fallback, and the password on stdin rather than in the host's
`ssh` argv. While checking the stdin form on a throwaway run of build11's
base, a positive control (the password planted in `C:\Windows\Temp`)
was **not** found. Step by step on that run: `findstr /g:/` reads stdin
fine, and finds a canary with `C:\Windows\Temp\*` alone, but given the
whole list of folders it found nothing and exited 1, as on a clean disk.
It also skips UTF-16 files ("is in Unicode format"). So build11's
"clean" scan proved nothing (the base is still fine: see below).

Fix: `password_scan` sends `winvm-scan.ps1` on stdin, after two lines
that set the password and a fresh random canary. The script writes the
canary into `C:\Windows\Temp`, reads every file under Panther, Sysprep,
Setup, debug, `C:\Windows\Temp` and the test user's profile as bytes
(shared read, so logs held open for writing are read too), and looks for
both strings in ASCII/UTF-8 and UTF-16LE. The canary's file must be the
only hit; files it cannot read are listed. Replayed on build11's base
(harness `T0140.saved/scan-check*.sh`, output `scan-check*.out`):

- clean: green, `hit C:\Windows\Temp\winvm-canary.txt`, `scan
  files=597 skipped=36`; the skipped files are loaded registry hives
  (`NTUSER.DAT`, `UsrClass.dat`, app `settings.dat`), `LOCK` files, the
  WebCache database, cookies and app aliases: files open exclusively,
  where the setup password never goes (autologon keeps it as an LSA
  secret, in the SECURITY hive);
- the password planted as UTF-16 in `Documents\planted.txt`: red, with
  that file among the hits;
- the canary's write blocked (a folder in its place): red, no hit.

The verification also logs the guest setup's account and MSI lines.
`winvm.sh` runs `main` only when executed, so a harness can source it.
The base must come from the code that verified it, so it is rebuilt.

- **build12** (from b07493d, which ferrispad-90 approved) was stopped
  during the install with a TERM: the two changes below alter the
  verification, so its base would not have counted.

### Autologon's password, and what the scan could not list

- **The LSA secret stays.** ferrispad-90 and ferrispad-03: every run
  boots the frozen base, and the verification needs an Active console
  session through autologon, so autologon must keep its password. It is
  the LSA secret `DefaultPassword`, encrypted in the SECURITY hive,
  readable by SYSTEM only (the test account is an administrator, so
  nothing above its own level). It is not cleared, and `AutoAdminLogon`
  stays 1.
- **No plaintext copy in the Winlogon key** (fails the build):
  `winlogon_check` requires the guest itself to answer "absent" to `reg
  query … Winlogon /v DefaultPassword` (an ssh failure is no answer), and
  logs `AutoAdminLogon`, `AutoLogonCount`, `DefaultUserName` (never a
  password value). `winvm-scan.ps1` also reads every value of that key
  for the password and the canary.
- **Folders the scan cannot list**: `winvm-scan.ps1` collects
  `Get-ChildItem`'s errors (`-ErrorVariable`) and prints each as `skip
  <target>`, and prints `root <path> files=<n>` per root, so a root that
  is empty or denied shows in the log.

- **build13**, from 9545900: "base ready" in 15 min, base sha256
  `8c0be79d7cec7f1c6eda899689388bad6e30b38974b14b97f56c2e1c47a6ced9`,
  14 GB; log `ferrispad-wt/T0140-build13.log`. Its lines: "password scan:"
  with six roots counted (Panther 25 files, Sysprep 6, Setup 1, debug 3,
  Temp 5, the profile 595), the canary as the only hit, 37 files skipped
  (all open exclusively: registry hives, `LOCK` files, WebCache, cookies,
  app aliases); "password check: password=True empty=False/1326";
  "winlogon: DefaultUserName=winvm AutoLogonCount=0x0 AutoAdminLogon=1
  DefaultPassword=absent"; "guest:" lines with "password set", "groups:
  Administrators", "sshd: Running", "Fully Decrypted" and the MSI's
  "Installation success or error status: 0".
- **Red and green on build13's base** (a throwaway run; harness
  `T0140.saved/winlogon-check.sh`, output `winlogon-check.out`): clean,
  both checks green; a plaintext `DefaultPassword` planted in the Winlogon
  key, `winlogon_check` red ("DefaultPassword=PRESENT") and the scan red
  (`hit HKLM:\…\Winlogon\DefaultPassword`); no SSH answer (a closed
  port), `winlogon_check` red. `verify-base` afterwards: base unchanged.
- **After build13**, one host-side message only: `winlogon_check` prints
  "no answer from the guest" when it gets none (it said
  "DefaultPassword=absent" while failing). Nothing that goes into the
  guest or decides a verdict changed, so build13's base stands.


## User verification

The user verified on 2026-11-30 ("ok 296"), on build13's base
(sha256 8c0be79d…a6ced9) and the page's evidence. ferrispad-90's final
review approved the code at a31b8fb and confirmed 296a5cc, a change to a
comment only.
