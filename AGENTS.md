# AGENTS.md

The project instructions for every coding agent that works on FerrisPad
(Claude Code, Antigravity, Cursor / Grok Build) and for the people who
work with them. One file, read by all of them: *Agent harness* below says
how each agent reaches it.

## Project

FerrisPad is a single-binary, FLTK-based text editor written in Rust (2024 edition). The crate builds both a library (`ferris_pad`, `src/lib.rs`) and a binary (`FerrisPad`, `src/main.rs`); integration tests and `dispatch.rs` consume the library crate.

## Work sequence — every change lands through a ticket

Implementation changes land **through a ticket** that moves
`docs/tickets/1-todo/ → 2-review/ → 3-done/`. Work in review is committed and
pushed on its own `ticket/T<NNNN>` branch — that is how it travels between
machines and how CI sees it — but **nothing reaches `master` until the user has
verified the in-review ticket.** The binding rules live in `.agents/rules/`:

- `work-sequence.md` — the ticket state machine, the red-test-first bugfix loop,
  the `master` gate.
- `engineering-standards.md` — the design constraints (below) and the cargo
  quality gates.
- `security-fixes.md` — security defects are fixed in private and disclosed
  with the release that ships them.

Open new tickets with the `new-ticket` skill (`.agents/skills/new-ticket/`).
Open every PR with the `new-pr` skill (`.agents/skills/new-pr/`). It writes
the PR's English HTML presentation, `docs/pr/<release>/PR-<n>-<slug>.html`,
in the folder of the release the ticket is planned for (its `release:`
field). Its
`shoot.sh` and `compare.sh` launch, drive and screenshot FerrisPad in an
isolated Xvfb (on the Mac, inside the Linux container), with before|after
montages. Never hand-write an Xvfb script:
on 2026-11-27 one opened file dialogs on the user's real desktop. The skill
copies the page to the main checkout's `docs/internal/pr/<release>/` for the user. It also holds the merge
conditions: the ticket in `3-done/`, all checks green on the head SHA, and
the user's explicit consent for that PR, merged with `--match-head-commit`.
The ticket workspace (`docs/tickets/`) and the agent harness (below) are
**tracked in git**: FerrisPad is an AI-assisted project and this workflow is
part of the repo. Only personal overrides stay gitignored:
`.claude/settings.local.json`, a root `CLAUDE.md` or `GEMINI.md`, `.mcp.json`
and `.agents/mcp_config.json`. Each worked ticket also gets a GitHub issue
(see `.agents/rules/work-sequence.md` → *GitHub issue tracking*).

## Agent harness: one folder, every agent (T0199)

The instructions, rules and skills exist **once**; each agent's own location
points at them. Edit the real files, never a link.

| What | The real file | Claude Code | Antigravity | Cursor / Grok Build |
|------|---------------|-------------|-------------|---------------------|
| Instructions | `AGENTS.md` (this file) | `.claude/CLAUDE.md` imports it (`@../AGENTS.md`) | reads `AGENTS.md` | reads `AGENTS.md` |
| Rules | `.agents/rules/*.md` | `.claude/rules/*.md`, symlinks | reads `.agents/rules/` | `.cursor/rules/*.mdc`, symlinks; the Grok TUI also reads `.claude/rules/` |
| Skills | `.agents/skills/<name>/` | `.claude/skills/<name>`, symlinks | reads `.agents/skills/` | reads `.agents/skills/` (and `.claude/skills/`) |
| Commit gate | `.githooks/pre-commit` (git) | git's hook, plus its own `PreToolUse` hook | git's hook | git's hook |

- A rule's front matter is read by everyone: `trigger: always_on`
  (Antigravity, which drops a rule without it) and `alwaysApply: true`
  (Cursor). Claude Code loads a rule without `paths` at launch.
- A skill's front matter keeps `name` equal to its folder (Cursor requires
  it) and a `description` (Antigravity requires it).
- Paths in the docs and scripts may still say `.claude/skills/...`: the
  links make both spellings work.
- The links are relative and tracked as links (`git ls-files -s`: mode
  `120000`). A Windows checkout without `core.symlinks` gets text files in
  their place; no build or CI job reads them.
- What each agent reads, with the official docs quoted:
  `docs/tickets/*/T0199-one-harness-for-every-agent.md` → *Notes*.

**Adding a skill or a rule** (T0201):

1. Write the real file: a skill is `.agents/skills/<name>/SKILL.md`, with
   `name: <name>` and a `description` in its front matter; a rule is
   `.agents/rules/<rule>.md`, starting with the front matter
   `trigger: always_on` and `alwaysApply: true`.
2. Link it for the other agents: `scripts/check-harness-links.sh --fix`
   creates the relative links (`.claude/skills/<name>`, or
   `.claude/rules/<rule>.md` and `.cursor/rules/<rule>.mdc`). By hand:
   `ln -s ../../.agents/skills/<name> .claude/skills/<name>`.
3. Commit the file and its links together. Removing one is the reverse:
   remove it from `.agents/`, then `--fix` removes its dangling links.

`scripts/check-harness-links.sh` enforces this: a missing, absolute,
misdirected or dangling link, a copy where a link should be, a link
where a real file or folder should be (in `.agents/`, a harness folder
itself, `AGENTS.md`), no skill or rule, a stray entry, a
`.claude/CLAUDE.md` without `@../AGENTS.md`, or a front-matter field
above that is missing fails it, one line per problem. `scripts/gates.sh`
runs it first, before cargo (so both commit hooks do), CI runs it in the
*harness links* job, and `scripts/leftovers.sh` lists its result. `--fix`
never replaces a regular file or folder: that may be the only copy of an
edit, so it is reported for a person to merge into `.agents/`.

**Who wrote what.** "The agent" in the rules is whichever agent does the
work. Each one ends its commits and PR bodies with its own attribution
(`Co-Authored-By: <its model> <its address>`), and asks the person or the
orchestrator in its own way (Claude Code's `AskUserQuestion`, an Orca
`ask`, a chat question).

## Hosts: macOS first, Linux too

Personal development runs on an **Apple Silicon Mac** (macOS, Homebrew,
rustup, Docker Desktop, no Nix). A Linux host with Nix (the earlier Fedora
machine, reached from VSCode's Flatpak terminal) still works the same way.
Every tool below takes the right path from `uname`; the Linux-only lines are
marked as such.

| Task | macOS host | Linux host |
|------|------------|------------|
| Gates | `scripts/gates.sh` (Docker Desktop running) | `scripts/gates.sh`; from the Flatpak terminal `flatpak-spawn --host bash -lc "$PWD/scripts/gates.sh $PWD"` |
| One test | `scripts/linux-container.sh -- nix develop -c cargo test <name>` (a UI test: see below) | `nix develop -c cargo test <name>` (a UI test: only through `scripts/gates.sh`, which hides the user's X and Wayland displays) |
| Screenshots | `new-pr`'s `compare.sh` / `shoot.sh`, which run in the Linux container (T0196) | the same scripts, on the host's private Xvfb |
| Windows VM | `.agents/skills/winvm/winvm.sh` (`darwin-arm64`: ARM64 Windows under hvf, Homebrew's qemu; T0195) | the same script (`linux-x86_64`: x64 Windows under KVM) |
| Worktrees | `~/PersonalProjects/ferrispad-wt/`, or the Orca workspace folder | `~/Code/personal/ferrispad-wt/` |

**Never put a window on the user's screen.** On the Mac a bare `cargo test`
or `cargo run` builds FerrisPad for Cocoa and its windows open on the real
display; on a Linux desktop shell a bare `nix develop -c cargo test` does the
same on X or Wayland. Agents run tests only through `scripts/gates.sh` or
`scripts/linux-container.sh`, screenshots only through `shoot.sh` /
`compare.sh`, and never `winvm.sh view` or a VNC viewer. `cargo run` is for
a person at the keyboard.

One UI test on the Mac, on the container's private Xvfb (checked by the
test itself with `FERRISPAD_REQUIRE_UI_TESTS=1`):

```bash
FERRISPAD_REQUIRE_UI_TESTS=1 scripts/linux-container.sh -e FERRISPAD_REQUIRE_UI_TESTS \
  -e FLTK_BACKEND=x11 --with xvfb-run -- xvfb-run -a nix develop -c cargo test --test ui_dialogs <name>
```

**The Linux container on the Mac** (`scripts/linux-container.sh`, T0194,
T0196): `docker run --rm --init --platform linux/arm64` on the `nixos/nix`
image pinned by digest. The checkout and its shared `.git` are mounted at
their own host paths. Named volumes cache the Nix store
(`ferrispad-gates-nix-<version>` and `-cache`), cargo's registry
(`ferrispad-gates-cargo`), one target dir per checkout
(`ferrispad-gates-target-<checkout name>-<cksum>`, at
`/ferrispad-target`) and `compare.sh`'s before worktree
(`ferrispad-gates-compare`). The container is
`ferrispad-gates-<checkout name>-<cksum>` for the gates, with a suffix of
its own for each new-pr tool (`-compare`, `-shoot`, `-visual-check`), so a
commit's gates never stop a comparison in the same checkout; two runs of
one tool in one checkout replace each other. Its only display is the Xvfb
a command starts inside it. What its executors found on this Mac:

- the first run in a new checkout builds everything (several minutes); a
  warm gates run takes about 30 s;
- **Docker Desktop's file sharing can serve a stale file right after a
  host-side rename** (`sed -i`, a git index rewrite): twice a container
  saw "No such file or directory", once during the hook's run, which
  blocked the commit. Running the same command again worked both times;
- a target dir built in the container is not visible on the host: a
  Linux binary for `shoot.sh` is `/ferrispad-target/debug/FerrisPad`.

**`git push` on the Mac:** the system git's only credential helper is
Xcode's `osxkeychain`, and the first push from this Mac did not
authenticate through it. It needed gh as git's credential helper:
`gh auth setup-git` once, or per command
`git -c credential.helper= -c 'credential.helper=!gh auth git-credential' push`.

**Clean up after every merge** (`.agents/rules/work-sequence.md` step 4,
`new-pr` §8): the Mac has less RAM and disk than the Linux host, so a
merged ticket's worktree, local branch, target volume and worker go at once.

## The gates

The gates (must be green before a commit) are one script, on either host:

```bash
scripts/gates.sh                                                # macOS (Docker Desktop running) or Linux with Nix
flatpak-spawn --host bash -lc "$PWD/scripts/gates.sh $PWD"      # Linux only: from the VSCode Flatpak terminal
```

It runs `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D
warnings` and `cargo test` in the Nix dev shell. On macOS (T0194) it re-runs
itself inside the Linux container above, where the same Linux path runs
unchanged. The tests run on a private
Xvfb (`xvfb-run -a`), as in CI. The caller's `DISPLAY`, `WAYLAND_DISPLAY`,
`WAYLAND_SOCKET` and session bus are removed. `FLTK_BACKEND=x11` and an
empty private `XDG_RUNTIME_DIR` keep FLTK off a Wayland compositor.
The UI tests are required, and they check that the X display FLTK opened is
the private one. They build real windows, which must never open on the
user's screen (T0122).
Never run a bare `cargo test` on the Mac, or a bare `nix develop -c cargo
test` from a Linux desktop shell, for a gate: both have the user's display.

**Every commit goes through the gates, whoever makes it** (T0199). Git's own
hook, `.githooks/pre-commit` (and `pre-merge-commit`, a link to it, for a
`git merge` that commits), runs this script; a failing gate refuses the
commit. Enable it **once per clone**, from any checkout (every worktree
shares it):

```bash
scripts/install-git-hooks.sh               # install
scripts/install-git-hooks.sh --check       # installed, and working? (scripts/leftovers.sh runs it too)
scripts/install-git-hooks.sh --uninstall   # turn git's gate off for this clone
```

It writes a small stub, `pre-commit` and `pre-merge-commit`, into the
shared `<main checkout>/.git/hooks/`, which git runs for the main checkout
and every worktree. The stub runs the **main checkout's**
`.githooks/<hook>`, so a worktree on an old branch is gated by the current
hook and `gates.sh`. It finds the main checkout from its own place in
`.git/`, not from a stored path:

- **moving the main checkout** moves the stubs with it: commits stay gated
  (worktrees then need `git worktree repair`, as after any move);
- **the main checkout on a commit without `.githooks/`** (an old branch, a
  bisect): the stub refuses every commit, in the main checkout and in every
  worktree, and `--check` says why. Keep the main checkout on a branch that
  has `.githooks/`, or run `--uninstall` to turn the gate off.

A stub, not `core.hooksPath`: git skips hooks without a word when an
absolute `core.hooksPath` no longer exists, so a move or an old branch
would have turned the gate off silently. The install refuses to overwrite
a hook that is not its stub, or to run under another `core.hooksPath`
(which would override the stubs); an earlier install's `core.hooksPath`
is removed. `git commit --no-verify` skips every git hook: never use it.

Claude Code also runs the gates **before** the `git commit` command starts:
`.claude/hooks/pre-commit-gates.sh`, a `PreToolUse` hook on `git` commands in
`.claude/settings.json`, with a 1200 s `timeout` and `"onFailure": "block"`
(a failing gate or a timeout blocks the commit; a cold first build fits),
so a cold build does not hit the Bash tool's own time limit. After a green
run it stamps the working tree (`scripts/gates-stamp.sh`, in the worktree's
git dir), and git's hook skips a tree stamped green: one commit is gated
once; a run that does not pass removes the stamp (before it starts, so a
red run leaves none). Both hooks run under macOS's `/bin/bash` 3.2 as well
as bash 5; their tests are `.githooks/test-git-hooks.sh` and
`.claude/hooks/test-pre-commit-gates.sh`.

## Commands

These are the plain cargo commands. On the Mac, an agent runs them through
`scripts/linux-container.sh -- nix develop -c <command>` (the ones that open
no window: build, clippy, fmt, a non-UI test); `cargo run` and the UI tests
are for a person, or for the gates and `shoot.sh`. On Linux, prefix them
with `nix develop -c`.

```bash
cargo build --release          # Release build → target/release/FerrisPad
cargo run                      # Debug run
cargo test                     # All unit + integration tests
cargo test --test session_roundtrip          # One integration test file (see tests/)
cargo test <name>              # Tests matching a substring
cargo clippy --all-targets --all-features     # Lint — must be warning-free
cargo fmt --check              # Format check
```

Before submitting changes, `cargo test`, `cargo clippy`, and `cargo fmt --check` must all pass with **zero warnings**.

**Linux build deps:** `libfltk1.3-dev libfontconfig1-dev libxext-dev libxft-dev libxinerama-dev libxcursor-dev libxrender-dev libxfixes-dev libpango1.0-dev libgl1-mesa-dev libglu1-mesa-dev`. A `shell.nix` / `.envrc` (and `flake.nix`) is present for Nix users. **macOS:** Xcode's command-line tools, rustup and Homebrew's `cmake` build it natively (CI's `macos-gates.yml` does); the Linux build for the gates needs nothing on the Mac but Docker Desktop. Local distribution packaging for testing is driven by `./scripts/build-releases.sh`; see `docs/guides/BUILD_GUIDE.md`.

## Releases

Releases are **fully automated via GitHub Actions** (`.github/workflows/release.yml`) — pushing a version tag builds, signs, and publishes everything. Full details in `docs/guides/RELEASE_PROCESS.md`. The normal flow:

```bash
# 1. Edit CHANGELOG.md FIRST — add a new ## [X.Y.Z] section (CI extracts release notes from it)
# 2. Bump version everywhere + auto-commit (updates Cargo.toml, README, build script)
./scripts/bump-version.sh X.Y.Z        # add -y to skip the prompt
# 3. Push, then create and push the tag
./scripts/release.sh
```

The website (www.ferrispad.com) is **not** in this repo: it is the separate `fedro86/fedro-websites` app, which reads the latest version from the GitHub tags API, so a release needs no website step. `docs/` holds `assets/` (used by `release.yml` and the Flatpak metainfo screenshots), `guides/`, `tickets/` and `pr/` (the PR presentations; see `docs/pr/README.md`). `docs/internal/` is gitignored.

Tag/version conventions:
- **Tags have NO `v` prefix** (e.g. `0.9.5`, not `v0.9.5`) — matches the existing tagging convention.
- Tags containing `-alpha`, `-beta`, or `-rc` are auto-marked as GitHub pre-releases.
- Manual one-liner if not using `release.sh`: `VERSION="X.Y.Z" && git tag -a "$VERSION" -m "Release $VERSION" && git push origin "$VERSION"`.

What CI does on a pushed tag: builds native binaries (Linux amd64 and arm64 `.deb`+raw, Windows x64 and arm64 `.zip`+`.exe` plus the Store `.msixbundle`, macOS universal `.dmg`+raw), **signs each binary**, extracts release notes from `CHANGELOG.md`, and publishes the GitHub Release with all binaries + `.sig` files attached.

**Signing:** ed25519 signatures are produced **in CI, not locally**. The `sign-binaries` job checks out the `fedro86/ferrispad-plugins` repo, builds its `tools/signer` (`plugin-signer`), and signs using the base64-encoded `SIGNING_KEY` GitHub Actions secret. The auto-updater refuses unsigned binaries, so verify `.sig` files are attached after a release. Manual signing is only a fallback (see RELEASE_PROCESS.md). Platform identifiers must be exact: `linux-amd64`, `linux-arm64`, `macos-universal`, `windows-x64.exe`, `windows-arm64.exe`.

## Architecture

FerrisPad is a **message-passing, event-driven** app with Clean-Architecture layering under `src/app/`. Understanding three things explains most of the codebase:

**1. The Message loop.** `main.rs` owns the single FLTK event loop. Every UI action (menu item, key binding, plugin callback, MCP request, background thread) sends a `Message` (≈100-variant enum in `src/app/domain/messages.rs`) over an `fltk::app::channel`. The loop in `main.rs` matches each variant to a grouped handler in `src/dispatch.rs` (`handle_file`, `handle_tab`, `handle_edit`, `handle_view`, `handle_plugin`, `handle_terminal_view`, …). `dispatch.rs` keeps `main.rs` thin — handlers translate a Message into controller calls. Menu items and widget handlers are deliberately one-line `sender.send(...)` calls; the real work lives behind the Message. To add a feature: add a Message variant → route it in the `main.rs` match → handle it in the right `dispatch.rs` function.

**2. AppState as mediator.** `src/app/state.rs` (`AppState`) is the central coordinator holding the editor widget, `TabManager`, settings (`Rc<RefCell<AppSettings>>`), and ~10 controllers (`src/app/controllers/`): `file`, `highlight`, `tabs`, `view`, `session`, `plugin`, `widget`, `preview`, `update`, plus `hook_dispatch`. Controllers own a slice of domain logic and **return action enums** rather than mutating UI directly — e.g. `FileController` returns `Vec<FileAction>` which `AppState::dispatch_file_actions` then applies. This keeps side effects funnelled through `AppState`. Dispatch handlers in `dispatch.rs` typically: call a controller, then hand its returned actions back to `AppState`.

**3. Services vs controllers.** `src/app/services/` holds reusable, mostly UI-agnostic business logic (`syntax/` chunked highlighter, `terminal/` PTY+VTE, `session.rs` persistence, `shortcut_registry.rs`, `updater.rs`, `file_size.rs`, `font_catalog.rs`, `plugin_*`). Controllers orchestrate services in response to Messages.

Other big-picture pieces:
- **Syntax highlighting** (`services/syntax/`, `controllers/highlight.rs`): a 3-tier engine using `syntect`. Highlighting is chunked and incremental with sparse checkpoints; large files (threshold in `highlight.rs` / `file_size.rs`) are handled specially. Highlighting runs via `DoRehighlight`/`ContinueHighlight` Messages, never on a background timer (see Philosophy).
- **Plugin system** (`src/app/plugins/`): Lua 5.4 via `mlua`, statically linked. `loader.rs` discovers plugins from `~/.config/ferrispad/plugins/`; `runtime.rs` runs the VM; `security.rs` does static source analysis + sandbox enforcement; `api/` exposes the editor/filesystem/command APIs; 11 event hooks live in `hooks.rs`. Plugins are **sandboxed by default** and signature/checksum-verified (`services/plugin_verify.rs`).
- **MCP server** (`src/app/mcp/`): JSON-RPC over TCP plus a stdio bridge (`FerrisPad --mcp-server`). Lets external AI agents read editor context and propose edits (surfaced as diff/split-view reviews; see `pending_diff_reviews` in `AppState`).
- **Deferred work** (`infrastructure/defer.rs`, `Deferred*` Messages): session restore and CLI file opens are deferred via `defer_send` so the window paints instantly. The status bar and editor-context file are updated every loop iteration (not just on Messages) because mouse selection generates no Message.

UI widgets live under `src/ui/` (`main_window.rs` layout, `tab_bar.rs`, `terminal_panel.rs`, `dialogs/`, `theme.rs`, …) and are passed into dispatch handlers as `LayoutWidgets` / `HighlightWidgets` borrow structs.

## Design constraints (PHILOSOPHY.md — treat as hard requirements)

These are non-negotiable and shape what code is acceptable:
- **0% CPU when idle.** No background indexers, file watchers, daemons, polling timers, or LSP. Features must be reactive to user action, not proactive. Update/plugin-update checks run **once at startup** on a thread, then terminate.
- **Single self-contained binary, zero runtime deps.** Scripting (Lua) is statically linked. No Node/Python/JVM.
- **No telemetry** of any kind.
- **Memory frugality.** jemalloc on Linux/macOS is configured with `dirty_decay_ms`/`muzzy_decay_ms = 0` (in `main.rs`) to return freed pages to the OS immediately; there is a `MallocTrim` Message path.
- Minimize `unsafe`; treat all external input as untrusted.

When evaluating a feature or change, check it against these before implementing.

## Notable constraints / gotchas

- **Max editable file size ≈1.9 GiB.** FLTK's `Fl_Text_Buffer` uses 32-bit positions; FerrisPad hard-caps below 2 GiB. Larger files open read-only (memory-mapped) or in tail/chunk mode.
- Use `buffer_text_no_leak` (`infrastructure/buffer.rs`) instead of FLTK's buffer text getter — the raw FFI getter leaks.
- `AppSettings` is shared as `Rc<RefCell<AppSettings>>`; borrow it narrowly and `drop` the borrow before sending Messages or calling controllers that may re-borrow.
- Release signing happens in CI (see Releases), not locally. The signing key (also used for plugins) lives at `~/.config/ferrispad/signing/plugin_signing_key.bin` and is stored base64-encoded as the `SIGNING_KEY` GitHub Actions secret.
