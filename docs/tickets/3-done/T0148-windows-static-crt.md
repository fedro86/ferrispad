---
id: T0148
title: The Windows build starts on a clean Windows, with no Visual C++ runtime installed
status: done            # todo | review | done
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

## What was done

- `.cargo/config.toml` (new): `+crt-static` for `x86_64-pc-windows-msvc`.
  It applies to `ci.yml`, `release.yml` and local builds.
- `Cargo.toml`: fltk's `static-msvcrt` feature, on MSVC only
  (`cfg(all(windows, target_env = "msvc"))`). fltk-sys builds cfltk and
  FLTK with `CFLTK_MSVC_CRT_STATIC` when its build script sees
  `crt-static`, but cargo passes `rustflags` to build scripts only
  without an explicit `--target`; the feature makes it certain. Lua
  (mlua's `lua-src`) and Oniguruma (`onig_sys`) build through `cc`,
  which reads the target feature itself. `Cargo.lock` is unchanged.
- `scripts/check-windows-imports.ps1` (new): finds `dumpbin` with
  `vswhere`, lists the executable's imports, and fails on any name
  starting with `vcruntime`, `msvcp`, `msvcr`, `concrt`, `vcomp`,
  `vccorlib`, `ucrtbase` or `api-ms-win-crt-` (ignoring case): any Visual
  C++ version's runtime, OpenMP and the Universal CRT, so it asserts a
  fully static C runtime (ferrispad-90's review, note 1). It runs after the
  build in `ci.yml`'s `build (windows x64)` and in `release.yml`'s
  `build-windows`.
- `ci.yml`'s Windows job also uploads the exe as
  `FerrisPad-windows-x64-<short sha>` (3 days), the same steps as T0136
  (#276), so the build can be tried on winvm. When #276 merges master,
  those steps meet: keep one copy.
- `CHANGELOG.md`: an `[Unreleased]` section, Fixed.

### Red, then green (CI)

- **Red**, the guard alone on master's code (df00a05), run
  [46369732852](https://github.com/fedro86/ferrispad/actions/runs/46369732852/job/141683535420):
  `##[error]target/release/FerrisPad.exe needs the Visual C++ runtime,
  absent on a clean Windows: VCRUNTIME140.dll,
  api-ms-win-crt-math-l1-1-0.dll, …` (13 DLLs: `VCRUNTIME140.dll` and 12
  `api-ms-win-crt-*`).
- **Green**, with the fix (7f5f9c8), run
  [46370116176](https://github.com/fedro86/ferrispad/actions/runs/46370116176/job/141684759293):
  17 imports, all Windows system DLLs (`kernel32`, `user32`, `gdi32`,
  `gdiplus`, `comctl32`, `ws2_32`, `bcrypt`, `ntdll`, …), and "No Visual
  C++ runtime import.". Every other check is green on the same head.
- **Linker warnings:** none in the log. rustc does not print the linker's
  output when the link succeeds, so the log alone proves little; the
  import list does: an object built with `/MD` references the CRT through
  `__imp_` symbols, which would bring back `VCRUNTIME140.dll` or the
  `api-ms-win-crt-*` imports (or fail the link with LNK2038).

### Size

| `FerrisPad.exe` (CI, release) | bytes |
|---|---|
| before (df00a05) | 11,714,048 |
| after (7f5f9c8) | 12,082,176 |
| difference | +368,128 (+3.1%) |

### Clean Windows (winvm, ferrispad-3b)

On winvm's base build13, a clean Windows 11 25H2 26200.8037 with no
Visual C++ runtime (log and shots: `T0148.saved/winvm-check.log`,
`winvm-before-launch.png`, `winvm-after-start-page.png`, next to the
worktree):

- before, CI artifact of df00a05: `--version` exits 53 and prints
  nothing; after a launch the only window is "Program Manager";
- after, CI artifact of 2c160db: `--version` prints
  `FerrisPad 0.9.11-rc.1`, exit 0; `wait-window` finds "FerrisPad"
  (92,69 748×588), on the start page.

## Affected files

- `.cargo/config.toml` (new), `Cargo.toml`.
- `scripts/check-windows-imports.ps1` (new).
- `.github/workflows/ci.yml`, `.github/workflows/release.yml` (the guard).
- `CHANGELOG.md`.

## Notes

- Origin: the winvm VM's first run of the T0141 GUI work, 2026-11-30.
- #276 (T0136, Windows single instance) is verified on a build that
  contains this fix. Its branch merges master after this lands.

## Review

ferrispad-90 approved at 2c160db and confirmed 5acc633:
- the import list of the CI exe holds no C or C++ runtime DLL;
- no C object links with `/MD`: no LNK warning, and no CRT import;
- the fltk-sys `static-msvcrt` claim, checked against fltk-sys 1.5.24's
  build script;
- the guard fails closed, and in `release.yml` it runs before any
  artifact is made.

Follow-ups opened elsewhere: T0149 (the Windows-only compiler warnings,
and `-D warnings` on the Windows job). The CHANGELOG entry moves from
`[Unreleased]` into the 0.9.11 section at release prep.

## User verification

The user verified on 2026-11-30 ("ok 298"), on this page's evidence:
master's exe exits with 0xC0000135 on winvm's clean Windows 11 25H2, and
this branch's exe starts there and shows the start page.
