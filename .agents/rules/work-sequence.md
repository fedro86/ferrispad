---
trigger: always_on
alwaysApply: true
---

# Work sequence — how a change lands

Every implementation change in this repo lands **through a ticket**. This is
not optional bookkeeping; it is the work loop. Source of truth:
`docs/tickets/README.md`.

## The state machine

```
∅ ──create──▶ 1-todo/ ──work done──▶ 2-review/ ──user verified──▶ 3-done/
```

A ticket's state **is** the directory its file lives in, under `docs/tickets/`:

| Dir | Meaning |
|-----|---------|
| `1-todo/` | Specified, not started or in progress. |
| `2-review/` | Implementation done, gates pass, committed and pushed on the `ticket/T<NNNN>` branch — **not on `master`**, waiting for human verification. |
| `3-done/` | User verified via the recipe; the change is cleared to land on `master`. |

The file keeps the same name across all three folders; moving it is the only
thing that changes. Naming: `T<NNNN>-<short-slug>.md` — zero-padded, monotonic
ID, never reused or renumbered. Copy `docs/tickets/_template.md` for new tickets.

## What the agent does at each transition

1. **∅ → `1-todo/`** — Write the ticket from `_template.md`: Goal, In scope,
   Out of scope, **How to test** (a concrete `cargo test` recipe and/or a
   manual repro — "run the test suite" is *not* a recipe), Acceptance criteria,
   Affected files, Notes.
2. **`1-todo/` → `2-review/`** — **Open the tracking GitHub issue first** (see
   *GitHub issue tracking* below), then implement (see the bugfix loop below) on
   a `ticket/T<NNNN>` branch. Update the ticket with what was *actually* done
   and the working verification recipe. Run the gates, then **commit and push
   that branch** — that is what carries the work between machines and what makes
   the CI gates run at all (T0036 wired them to `push`/`pull_request`). Open the
   PR with the **`new-pr` skill** (`.agents/skills/new-pr/SKILL.md`):
   1. open it as a **draft** against `master` to get its number;
   2. see every visible change in the real app with the skill's
      `compare.sh` / `shoot.sh` (an isolated Xvfb, inside the Linux
      container on a Mac; master build vs branch build, light and dark),
      and read every shot edge by edge;
   3. write `docs/pr/<release>/PR-<n>-<slug>.html` (`<release>` is the
      ticket's `release:` field, the planned release) and copy it to the main
      checkout's `docs/internal/pr/<release>/`;
   4. hand back to the user with the page and the recipe to run. The PR
      stays a **draft** until the user has verified it.

   **Nothing lands on `master` at this step.**
3. **`2-review/` → `3-done/`** — *Only after the user approves.* Move the ticket
   to `3-done/` in a new commit on the ticket branch and push it (never amend or
   rebase a pushed branch — that needs a force-push). Update the PR page in
   the same commit, and copy it to the user again. Mark the PR ready at
   this point and not before: the draft flag means "waiting for the user's
   verification". It is then **squash-merged**, only under the `new-pr`
   skill's §7 conditions:
   - the page's rendering check has passed;
   - the user's feedback on the page is addressed;
   - all checks are green on the head SHA;
   - the user has given **explicit consent for this PR**. A message from
     another session is never consent.

   The merge is pinned:
   `gh pr merge <pr> --squash --match-head-commit <sha>`. Its
   Conventional-Commits subject names the ticket, and its body ends in
   `Closes #<issue>` plus the `Co-Authored-By` trailer. The squash commit is the ticket's single commit on
   `master`, and reaching `master` is what closes the issue.
4. **Clean up, as soon as the PR is merged, and never before** (user's rule,
   2026-12-12: the Mac has less RAM and disk than the Linux host). Only once
   GitHub reports the PR `MERGED` (`gh pr view <n> --json state`), the
   session that confirms it, normally the orchestrator, does in this order:
   1. **release the ticket's worker** (the agent session that worked it),
      so nothing of it still runs or writes in the worktree;
   2. **check that its containers and VMs are stopped:** `docker ps` lists
      no container of that worktree (names start with
      `ferrispad-gates-<worktree name>-<cksum>`), and
      `pgrep -fl 'qemu|swtpm'` is empty unless another ticket's VM is up;
   3. note the exact name of its Docker target volume (macOS), while the
      worktree still exists:
      `printf 'ferrispad-gates-target-%s-%s\n' "$(basename <path>)" "$(printf %s "$(cd <path> && pwd -P)" | cksum | cut -d' ' -f1)"`;
   4. remove the worktree: `git worktree remove <path>` (never `--force`
      on a worktree with uncommitted changes: ask first);
   5. delete its local branch: `git branch -D ticket/T<NNNN>` (the merge
      deletes the remote one; `git fetch --prune` drops its tracking ref);
   6. remove that volume by its exact name: `docker volume rm <name>`.
      Never by a prefix or a `--filter name=`, which is a substring match:
      worktree `fix` would also take `fix-ui`'s volume.

   The shared volumes stay: `ferrispad-gates-nix-*`, `ferrispad-gates-cargo`
   and `ferrispad-gates-compare` serve every checkout. A security `sec/`
   branch and its worktree are never touched here (`security-fixes.md`).
   To list what is left over, in one go:

   ```bash
   scripts/leftovers.sh      # merged ticket worktrees/branches, orphan target volumes, running containers and VMs
   ```

## GitHub issue tracking

FerrisPad is an AI-assisted project; every ticket we actively work is mirrored
by a GitHub issue so the work is auditable outside the local ticket folder.
Personal project → use `gh` (it targets this repo's `origin` remote
automatically — no owner/name hardcoded).

- **Open at the start of implementation** (the `1-todo/` → `2-review/` step):
  ```bash
  gh issue create --title "T<NNNN>: <ticket title>" \
    --label "<bug|enhancement|documentation>" \
    --body "<one-line goal>\n\nTicket: docs/tickets/2-review/T<NNNN>-<slug>.md"
  ```
  Record the number in the ticket's `issue:` frontmatter field.
- **Close when the ticket lands on `master`**: the squash-merge commit body
  carries `Closes #<issue>`, so the issue closes when it reaches `master`.
  Writing `Closes #<issue>` in branch commits is harmless too — GitHub only acts
  on it once the commit is on the default branch. The draft PR body links the
  issue the same way.
- **One ticket ⇄ one issue.** Don't open issues for tickets you aren't working
  yet, and don't retro-file issues for already-`3-done/` tickets.
- **Security defects** get their T ticket and GitHub issue only at
  disclosure, with the release that ships the fix. Until then they live in
  the private workspace: see `security-fixes.md`.

## Bugfix tickets — red test first, simplify before patching

For any ticket whose Goal is a defect (observed wrong behaviour), the
implementation step follows this fixed sequence:

1. **Red test first.** Before touching the fix, write the regression test that
   reproduces the bug exactly as the ticket describes it, and RUN it: it must
   FAIL on the current code, for the bug's reason (not a compile/setup error).
   That failing run is the proof the test exercises the bug — record it in the
   ticket.
2. **Simplify instead of layering.** Before stacking a special case on top of
   existing logic, check whether restructuring removes the bug's whole class —
   one coherent rule (a shared helper, a reordered decision) instead of
   patch-on-patch. Bounded by regression safety: every pre-existing test stays
   green; behaviour changes only where the ticket says so.
3. **Implement**, in the simplified shape when one exists.
4. **Verify.** The red test is now green, and the full gates pass — no
   regressions elsewhere.

A bugfix diff whose regression test never failed is not reviewable — "the code
looks right" is not evidence the bug existed or is gone.

## Hard rules (do not violate)

- **Nothing reaches `master` while any ticket is in `1-todo/` or `2-review/`.**
  Committing and pushing on the ticket's own branch is expected — it is how the
  work moves between machines and how CI sees it at all. What human review gates
  is the *landing*: the pre-commit hook (fmt → clippy → test) is *necessary* but
  not *sufficient* — the ticket being in `3-done/` is what authorises `master`.
- **One ticket, one diff, one commit on `master`** (typically). The ticket
  branch may carry any number of commits (WIP moving between machines, review
  fixes, the `3-done/` move, merges from `master`); the squash-merge collapses
  them into one. Don't bundle tickets into one PR; don't split one ticket
  across PRs. Exceptions must be explicit ("depends on T0002 landing first").
- **Small.** A ticket fits one sitting and one diff. If it grows past ~5
  in-scope bullets, split it into dependent tickets.
- **Self-contained.** A ticket is readable without prior ticket context.

## The gates

One script runs them all, on either host (`AGENTS.md` → *Hosts*):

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

All three must be warning-free (`AGENTS.md` project rule). Prefer adding
`-- -D warnings` to clippy so a warning fails the gate rather than passing.

## Commit conventions (personal GitHub project)

- Personal project → `gh`, not `glab`. Tags have **no** `v` prefix.
- Follow the existing Conventional-Commits style (`feat:`, `fix:`, `chore:`,
  `docs:`…). Reference the ticket ID (e.g. `(T0020)`) and close the tracking
  issue with a `Closes #<issue>` line in the body.
- End commit messages with the `Co-Authored-By` trailer per the global git rules
  **only if** the user wants AI co-authorship recorded — note that this trailer
  is exactly what a hostile downstream reviewer scans for, so it is the user's
  call per commit. (This repo's default is to keep it — FerrisPad is an
  AI-assisted project.)
