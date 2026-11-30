---
id: T0149
title: The Windows build is warning-free, and CI fails on a Windows-only warning
status: done            # todo | review | done
created: 2026-11-30
severity: minor
area: build
release: 0.9.11
depends-on: [T0136, T0148]
issue: 310
---

## Goal

The project rule is zero warnings, but it is only enforced where clippy
runs with `-D warnings`: the Linux job. The Windows job (`build (windows
x64)` in `ci.yml`) runs a plain `cargo build --release`, so code behind
`cfg(unix)` / `cfg(not(windows))` can leave warnings that only Windows
sees. On 2026-11-30 the Windows job log of #298 showed four, in the
library:

- an unused import `TerminalViewRequest`;
- an unused variable `grid_before` (`src/ui/main_window.rs`);
- `ACCEPTED` and `DECLINED` never used (`src/app/services/single_instance.rs`).

## In scope

- Fix every warning the Windows build reports at the time of the work,
  after T0136 (#276) and T0148 (#298) have landed. T0136 changes
  `single_instance.rs` on Windows, so the list may change. Fix by
  moving the item under the right `cfg`, not with `#[allow]`.
- Make the Windows job fail on a warning: run
  `cargo clippy --locked --all-targets -- -D warnings` in `build (windows
  x64)` before the release build. Red first: push the clippy step alone
  and see it fail on the warnings above.
- Same for macOS if its job does not already run clippy with
  `-D warnings` (check `ci.yml`).

## Out of scope

- New lints beyond the existing clippy defaults.
- `release.yml` (it builds the same code that CI has already checked).

## How to test

- CI: the new clippy step on `build (windows x64)` is red on the branch
  commit that only adds the step (the log lists the warnings), and green
  after the fix. Link both runs in the ticket.
- Locally: `scripts/gates.sh` stays green on Linux.

## Acceptance criteria

- [x] The Windows job runs clippy with `-D warnings`, and it was red before
      the fix.
- [x] No `#[allow]` added for these warnings.
- [x] `cargo test`, `cargo clippy --all-targets --all-features`, and
      `cargo fmt --check` all pass with zero warnings.

## What was done (2026-11-30)

- `ci.yml`, job `build (windows x64)`: a step `cargo clippy (-D warnings)`
  runs `cargo clippy --locked --all-targets --all-features -- -D warnings`
  before the release build, the same command as the Linux and macOS jobs.
  The comment on `--locked` (it fails on `Cargo.lock` drift) moves to
  this step, now the job's first cargo step; the build keeps the flag.
- macOS: `macos-gates.yml` already runs that clippy command. No change.
- **Red** (d398135, the step alone, CI run
  [46525823756](https://github.com/fedro86/ferrispad/actions/runs/46525823756)):
  `build (windows x64)` failed in the clippy step with three errors, all in
  `src/ui/main_window.rs`, in the `main_thread_checks` module:
  ```
  error: unused import: `crate::app::plugins::widgets::terminal_view::TerminalViewRequest`
     --> src\ui\main_window.rs:731:9
  error: unused variable: `grid_before`
     --> src\ui\main_window.rs:767:13
  error: unused variable: `lay_out`
     --> src\ui\main_window.rs:812:13
  error: could not compile `FerrisPad` (lib) due to 3 previous errors
  error: could not compile `FerrisPad` (lib test) due to 3 previous errors
  ```
  The list differs from the one this ticket was opened with. T0136 (#276)
  rewrote `single_instance.rs`, and `ACCEPTED`/`DECLINED` are used on
  Windows now. `lay_out` came with T0150 (#303).
- **Fix** (df80399): the three items serve only the `cfg(unix)` terminal
  parts of `live_resize_relayouts_without_the_main_loop` and
  `min_window_editor_size_fits_the_bars`. They move under `cfg(unix)`:
  the import and `grid_before` get `#[cfg(unix)]`, and the `lay_out`
  closure moves into the `#[cfg(unix)]` block that is its only user. No
  `#[allow]`.
- **Green** (df80399, CI run
  [46526462880](https://github.com/fedro86/ferrispad/actions/runs/46526462880)):
  all four checks pass. The Windows clippy step checks every target (lib,
  bin, tests) with no warning.
- Gates green on Linux through the pre-commit hook.

## How to verify

1. Open run 46525823756 → `build (windows x64)` → `cargo clippy (-D
   warnings)`: it fails with the three errors above.
2. Open run 46526462880 → the same step: it ends in `Finished`, with no
   `warning:` line, and the job is green.
3. On Linux: `scripts/gates.sh` is green (from the VSCode Flatpak terminal:
   `flatpak-spawn --host bash -lc "$PWD/scripts/gates.sh $PWD"`).

## Affected files

- `.github/workflows/ci.yml`.
- `src/ui/main_window.rs`.

## Notes

- Origin: ferrispad-90's review of #298 (T0148), 2026-11-30.

## Review

ferrispad-90 approved 71af291 with no findings: the red run (d398135) fails
only on Windows, with exactly the 3 errors named; the fix puts every use
under `cfg(unix)` with no `#[allow]`, so the Unix checks are unchanged.

## User verification

The user verified it on 2026-12-01 ("ok 311").
