---
id: T0140
title: A headless Windows 11 VM for tests: unattended base image, throwaway runs, commands over SSH
status: review          # todo | review | done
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

1. **Network.** A run (`up`, and the verification boot) gets
   `-netdev user,…,restrict=on`: the guest reaches nothing outward, not
   the internet, the LAN or the host's services through 10.0.2.2. The SSH
   forward still comes in. The build keeps outbound access, for the
   OpenSSH download. Selftest: "up: restrict=on", "build: outbound
   network", seam `WINVM_SELFTEST_MUTATE=net`. SKILL.md says what each mode
   reaches; run inputs are downloaded on the host and `put` in.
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
