---
trigger: always_on
alwaysApply: true
---

# Engineering standards — constraints, testing, gates

Source of truth: `AGENTS.md` and `PHILOSOPHY.md`. These are enforced,
not aspirational.

## Design constraints (from PHILOSOPHY.md — hard requirements)

- **0% CPU when idle.** No background indexers, file watchers, daemons, polling
  timers, or LSP. Features are reactive to user action. Update/plugin-update
  checks run **once at startup** on a thread, then terminate.
- **Single self-contained binary, zero runtime deps.** Lua is statically
  linked. No Node/Python/JVM.
- **No telemetry** of any kind.
- **Memory frugality.** jemalloc tuned to return freed pages immediately.
- **Minimize `unsafe`; treat all external input as untrusted** — this includes
  plugin source, plugin hook return values, terminal byte streams, session
  files, and registry JSON. Most audit findings live exactly here.

Check any change against these before implementing.

## Rust quality bars

- **Zero warnings.** `cargo clippy --all-targets --all-features` and
  `cargo fmt --check` must be clean. Do not silence a lint with `#[allow(...)]`
  as the fix — restructure. Reach for `#[allow]` only with a one-line comment
  justifying why the lint is a false positive here.
- **No panics on untrusted or ordinary user input.** No raw slicing of `&str`
  by byte offsets without a char-boundary guard (`floor_char_boundary` exists
  in `services/text_ops.rs` — reuse it). No `a - 1` where `a` can be zero — use
  `saturating_sub`. No unbounded recursion on externally-shaped data — bound
  the depth.
- **`.unwrap()`/`.expect()`** only where infallibility is local and obvious;
  otherwise `?`, `let-else`, or `match`. A `.unwrap()` on a lock, a `RefCell`
  borrow, a Lua conversion, or an FLTK widget handle reachable from a callback
  is a bug, not a shortcut.
- **`Rc<RefCell<AppSettings>>`**: borrow narrowly and `drop` the borrow before
  sending Messages or calling controllers that may re-borrow.
- **Security boundaries fail closed.** A validator that can't prove a path /
  command / plugin is safe rejects it. Canonicalize before comparing; never
  hand a `..`-containing path to `create_dir_all`/`fs::write`.

## Testing

- **`cargo test` is the runner of record.** Unit tests in `#[cfg(test)]`
  modules next to the code; integration tests in `tests/`.
- **Regression test first for every defect** (see `work-sequence.md`). The test
  must fail before the fix, for the bug's reason.
- Prefer testing the pure/business logic (controllers return action enums,
  services are UI-agnostic) over driving FLTK widgets. For UI-only bugs where a
  unit test is impractical, document a concrete manual repro in the ticket and
  say so explicitly.

## Gates (all green before a commit)

```bash
scripts/gates.sh                                                # macOS (Docker Desktop running) or Linux with Nix
flatpak-spawn --host bash -lc "$PWD/scripts/gates.sh $PWD"      # Linux only: from the VSCode Flatpak terminal
```

It runs `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D
warnings` and `cargo test` in the Nix dev shell. On macOS (T0194) there is
no Nix and no Xvfb: the script re-runs itself in an arm64 Linux container
(`scripts/linux-container.sh`, Docker Desktop), where the same Linux path
runs unchanged. The tests run on a private
Xvfb (`xvfb-run -a`), as in CI. The caller's `DISPLAY`, `WAYLAND_DISPLAY`,
`WAYLAND_SOCKET` and session bus are removed. `FLTK_BACKEND=x11` and an
empty private `XDG_RUNTIME_DIR` keep FLTK off a Wayland compositor.
The UI tests are required, and they check that the X display FLTK opened is
the private one. They build real windows, which must never open on the
user's screen (T0122).
Never run a bare `cargo test` on the Mac, or a bare `nix develop -c cargo
test` from a Linux desktop shell, for a gate: both have the user's display.

CI runs them too (`ci.yml`, T0036, on pull requests and on pushes to
`master`; `macos-gates.yml` on pull requests), but only after the push. The
pre-commit hook is the gate before a commit: never bypass it
(`--no-verify`). It is git's own hook (`.githooks/`, T0199), so it gates
every committer once `scripts/install-git-hooks.sh` has run in the clone
(`--check` says whether it works).
