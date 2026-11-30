---
id: T0148
title: The Windows build starts on a clean Windows, with no Visual C++ runtime installed
status: todo            # todo | review | done
created: 2026-11-30
severity: major
area: build
release: 0.9.11
depends-on: []
issue: 297
---

## Goal

FerrisPad's Windows executable does not start on a clean Windows 11. It
imports `VCRUNTIME140.dll`, the Visual C++ 2015–2022 runtime, which a
fresh Windows 11 25H2 does not ship. Without the redistributable the
program exits at once with `0xC0000135` (STATUS_DLL_NOT_FOUND), or shows
the system's "VCRUNTIME140.dll was not found" dialog. Many PCs already
have the runtime from other apps, which is why this went unnoticed.

Found on 2026-11-30 in the winvm test VM (T0140), on a clean 25H2
(build 26200.8037): `FerrisPad.exe --version` exits 53, the low byte of
0xC0000135. `System32` has only `vcruntime140_clr0400.dll`. The import is
in the published 0.9.10 and 0.9.11-rc.1 executables and in every CI build:
`ci.yml` and `release.yml` both run a plain `cargo build --release`, with
the CRT linked dynamically.

This contradicts "single self-contained binary, zero runtime deps"
(PHILOSOPHY.md).

## In scope

- Link the C runtime statically for `x86_64-pc-windows-msvc`: a
  `.cargo/config.toml` with
  `[target.x86_64-pc-windows-msvc] rustflags = ["-C", "target-feature=+crt-static"]`.
  It covers `ci.yml`, `release.yml` and local builds alike. Check that
  the C/C++ parts are built with the matching runtime (`/MT`), with no
  LNK2038/LNK4098 runtime-mismatch warning: FLTK through cmake in
  `fltk-sys`, and Lua through `cc` in `mlua`.
- **A CI guard, red first:** a step in `ci.yml`'s `build (windows x64)`
  job, after the build, that fails if `target/release/FerrisPad.exe`
  imports `VCRUNTIME140*.dll`, `MSVCP140*.dll` or any `api-ms-win-crt-*`
  DLL. Use `dumpbin /dependents` from the MSVC tools on the runner. It
  must fail on master's build (push it first, see it red) and pass with
  the fix. The same guard goes into `release.yml`'s `build-windows` job,
  so a tag can never ship the dependency again.
- Measure the executable's size before and after, and record it in the
  ticket and on the page.

## Out of scope

- Bundling or installing the VC++ redistributable.
- An installer (MSI/MSIX).
- ARM64 Windows (not built today).

## How to test

### CI

- The new guard step on `build (windows x64)`: red on a branch commit
  with only the guard (the log lists `VCRUNTIME140.dll`), green with
  `.cargo/config.toml`. Link both runs in the ticket.

### Clean Windows (winvm, T0140)

```bash
W=.claude/skills/winvm/winvm.sh
$W up
$W put <this PR's CI FerrisPad.exe> 'C:\app\FerrisPad.exe'
$W run 'C:\app\FerrisPad.exe --version'; echo "exit=$?"
$W down
```

- Expected: prints the version, exit 0. Before (master's artifact or
  0.9.10's exe): exit 53, nothing printed.
- The GUI starts on the clean base (T0141's `launch` + `shot`, once
  available): the start page is shown.

### Manual (the user, optional)

- On any Windows PC, the exe runs as before: open a file, type, save.

## Acceptance criteria

- [ ] The CI executable imports no VC++ runtime DLL (guard green, and it
      was red before the fix).
- [ ] The executable starts on winvm's clean base, with no
      redistributable installed.
- [ ] No runtime-mismatch linker warning in the Windows build log.
- [ ] `cargo test`, `cargo clippy --all-targets --all-features`, and
      `cargo fmt --check` all pass with zero warnings.
- [ ] CHANGELOG (0.9.11, Fixed): the Windows build no longer needs the
      Visual C++ runtime installed.

## Affected files

- `.cargo/config.toml` (new).
- `.github/workflows/ci.yml`, `.github/workflows/release.yml` (the guard).
- `CHANGELOG.md`.

## Notes

- Origin: the winvm VM's first run of the T0141 GUI work, 2026-11-30.
- #276 (T0136, Windows single instance) is verified on a build that
  contains this fix. Its branch merges master after this lands.
