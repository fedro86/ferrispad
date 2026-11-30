---
id: T0149
title: The Windows build is warning-free, and CI fails on a Windows-only warning
status: todo            # todo | review | done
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

- [ ] The Windows job runs clippy with `-D warnings`, and it was red before
      the fix.
- [ ] No `#[allow]` added for these warnings.
- [ ] `cargo test`, `cargo clippy --all-targets --all-features`, and
      `cargo fmt --check` all pass with zero warnings.

## Affected files

- `.github/workflows/ci.yml`.
- `src/app/services/single_instance.rs`, `src/ui/main_window.rs`, and
  wherever the unused import is.

## Notes

- Origin: ferrispad-90's review of #298 (T0148), 2026-11-30.
