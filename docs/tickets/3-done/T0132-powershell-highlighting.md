---
id: T0132
title: PowerShell scripts open with syntax highlighting
status: done
created: 2026-11-29
severity: minor
area: ui
release: 0.9.11
depends-on: []
issue: 269
---

## Goal

A PowerShell script (`.ps1`, a module `.psm1` or a data file `.psd1`) opens
as plain text, with no colors (GitHub #269). FerrisPad highlights with
`syntect`'s default syntax set, which is Sublime Text's default packages,
and PowerShell is not among them. A user who edits PowerShell gets no
highlighting at all.

## In scope

- Bundle a PowerShell `.sublime-syntax` under a compatible license in
  `assets/syntaxes/`, with its license and the upstream commits it was
  taken from.
- Replace the TOML-only side set (`toml_syntax_set`) with one set of
  bundled extra syntaxes (TOML and PowerShell). The defaults keep loading
  as they are, without being rebuilt.
- `ps1`, `psm1` and `psd1` resolve to PowerShell. The language reaches the
  MCP `get_active_file` and the plugin `editor:get_language()` through
  the same detection, with no list of its own to update.
- Measure the cost: release binary size, the time to load the syntax sets
  and the memory after highlighting a script.

## Out of scope

- Other languages that the defaults lack (Dockerfile, Kotlin, Swift,
  …): each one would be its own ticket, now one file plus one line in
  `EXTRA_SYNTAXES`.
- The `MimeType=` list of the `.desktop` files. It does not list TOML
  either; adding PowerShell there would be a packaging change.
- Where `TOML.sublime-syntax` came from: its commit (36342ba) does not
  say, and no license file sits next to it. Recording that is a ticket of
  its own.

## What was done

- **The grammar.** `assets/syntaxes/PowerShell.sublime-syntax` is bat's
  file (`sharkdp/bat`, `assets/syntaxes/02_Extra/PowerShell.sublime-syntax`
  at `c758b4dd06e5618fa40248e1d9d1900217982d1a`), copied unchanged. It is
  the `.sublime-syntax` conversion of Microsoft's grammar
  (`PowerShell/EditorSyntax` at `a08b55bf1146c210f58e844be53c2aa78fd5e610`,
  MIT). `assets/syntaxes/PowerShell.LICENSE.txt` names both sources and
  carries both MIT notices (bat is MIT or Apache-2.0).
- **Why not the SublimeText/PowerShell package**, the first candidate
  (MIT): its current syntax (`2938700`) is a Sublime Text 4 syntax that
  `syntect` 5.3 cannot run as written. It uses `pop: 2` twelve times, and
  `syntect` reads any `pop:` as a single pop, so the parser's stack drifts
  after those rules. It also embeds `scope:source.regexp` and a C# syntax
  from its own `syntax/embed/` folder, which a side set does not have:
  `syntect` fails those lines with `MissingContext`, which the
  highlighter drops silently. bat's file has none of these: no `pop: N`,
  no embed, and bat ships it on `syntect`.
- **One extra set.** `src/app/services/syntax/mod.rs`: `TOML_SYNTAX` and
  `toml_syntax_set` became `EXTRA_SYNTAXES` (TOML, PowerShell) and
  `extra_syntax_set`, built by `build_extra_syntax_set()`. The defaults
  are still loaded as they are (`load_defaults_newlines`, no rebuild).
- **Built only when needed.** The extra set is a `OnceCell`, built on the
  first lookup that the defaults miss. The lookup order is now defaults
  first, then extras. Before, TOML was built on every first highlight,
  even for a `.rs` file. A test checks that no extra syntax's name or
  extension is also a default's, so the order hides none of them.
- **The language everywhere else.** The MCP `get_active_file` (`language`)
  and the plugin `editor:get_language()` read `Document::syntax_name`,
  which `detect_syntax` sets. They show `PowerShell` with no change. The
  status bar shows no language, and there is no language picker; nothing
  else lists languages.
- **Tests** (`src/app/services/syntax/mod.rs`, unit):
  - `powershell_extensions_are_detected`: `deploy.ps1`, `Tools.psm1` and
    `Tools.psd1` are `PowerShell`.
  - `powershell_sample_is_highlighted`: a sample with a comment,
    variables, a cmdlet pipeline, both string kinds and a here-string
    gets at least 4 styles, the chunked path agrees with the full one,
    and no line has a parse error.
  - `every_extra_syntax_loads_and_links`: every source in
    `EXTRA_SYNTAXES` loads, the set has no unresolved context
    (`find_unlinked_contexts`), and the defaults claim none of their
    names or extensions.
  - `powershell_incremental_and_resume_match_full` (added in review): a
    PowerShell text past the incremental budget, highlighted from no
    checkpoint, pauses and continues to exactly the full highlight. So
    the incremental and resume paths are proven to use PowerShell's own
    set. Checked by mutation: with `highlight_resume` given the default
    set, the test fails (a panic inside `syntect`'s parser).
  - `extra_syntaxes_are_built_only_when_the_defaults_miss`: detecting
    `main.rs` builds no extra set; detecting `Cargo.toml` builds it.
- **Screenshots**: scenario `docs/pr/scenarios/powershell.sh` with the
  fixture `docs/pr/scenarios/fixtures/sample.ps1`.

### Red run (before the fix)

`cargo test --lib powershell` on the code of `origin/master` (3af4f4c),
saved in `~/Code/personal/ferrispad-wt/T0132.saved/red-run.txt`:

```
---- app::services::syntax::tests::powershell_extensions_are_detected stdout ----
assertion `left == right` failed: deploy.ps1
  left: None
 right: Some("PowerShell")

---- app::services::syntax::tests::powershell_sample_is_highlighted stdout ----
only 1 styles: "AAAAAAAA…"

test result: FAILED. 0 passed; 2 failed
```

### Measurements

Release builds (`cargo build --release`, Linux x86-64), measured with a
throwaway example that is not committed
(`T0132.saved/measure_t0132.rs`; raw runs in `T0132.saved/measure-*.txt`).
Each figure is the median of 20 fresh processes, on the fixture
`sample.ps1` (26 lines).

| | `master` (3af4f4c) | this branch |
|---|---|---|
| `FerrisPad` binary | 15 241 272 B | 15 278 048 B (+36 776 B) |
| stripped | 12 238 528 B | 12 267 200 B (+28 672 B) |
| first highlight setup, a `.rs` file | 2.68 ms | 1.08 ms |
| RSS after that setup | 11 206 KiB | 10 780 KiB (−426 KiB) |
| first `.ps1` lookup (builds the extra set) | — (plain text) | 6.71 ms, once |
| highlighting `sample.ps1` | — | 3.70 ms |
| RSS after highlighting `sample.ps1` | — | 12 198 KiB (+1 418 KiB over the setup) |

- The setup runs on the first highlight, not at startup, as before.
- A user whose files all have extensions that `syntect`'s defaults know
  now pays less than on `master`: TOML is no longer built for every file.
- The first file whose extension the defaults do not know pays 6.7 ms
  once, to load and link both extra syntaxes. That is a PowerShell or
  TOML file, but also, say, a `.log` file. A file with no extension
  builds nothing. The regexes compile lazily, as they are met.
- Nothing runs when idle: the set is built in reaction to a file being
  opened, and never again.
- Larger input: the 2 470-line upstream test file
  `syntax_test_PowerShell.ps1` highlights in 36 ms.

### Robustness check

The four largest test files of SublimeText/PowerShell
(`syntax_test_PowerShell.ps1`, `_strings`, `_Function`, `_Class`: 4 430
lines in all) and the fixture parse with **0 errors** under `syntect`'s
`onig` (`T0132.saved/stress/`).

## How to test

### Regression test

```bash
nix develop -c cargo test --lib syntax
```

- Before the fix: `powershell_extensions_are_detected` and
  `powershell_sample_is_highlighted` fail (`None` instead of
  `Some("PowerShell")`; 1 style).
- After the fix: all `syntax` tests pass (24), and the full suite stays
  green.

### Manual repro

1. `nix develop -c cargo run -- docs/pr/scenarios/fixtures/sample.ps1`
2. Expect, with the default theme:
   - the `<# … #>` block and the `#` line in the comment color;
   - `$Path`, `$cutoff`, `$env:USERNAME` in the variable color;
   - `"C:\logs"`, `'*.log'` and the here-string body in the string
     color.
   - Before: everything in the default text color.
3. Open any `.rs` file: it is highlighted as before.
4. Open a `Cargo.toml`: it is highlighted as before (TOML).

## Acceptance criteria

- [x] `x.ps1`, `x.psm1` and `x.psd1` are detected as `PowerShell`.
- [x] A PowerShell sample gets more than one style, and the extra set
      builds without dropping either syntax.
- [x] The license and the upstream commits are in the repo.
- [x] Size, load time and memory are measured and recorded above.
- [x] Regression tests added and green; they failed before the fix.
- [x] `cargo test`, `cargo clippy --all-targets --all-features`, and
      `cargo fmt --check` all pass with zero warnings.

## Affected files

- `src/app/services/syntax/mod.rs`: `EXTRA_SYNTAXES`, the lazy
  `extra_syntax_set`, its lookup order, the tests.
- `assets/syntaxes/PowerShell.sublime-syntax`,
  `assets/syntaxes/PowerShell.LICENSE.txt`.
- `docs/pr/scenarios/powershell.sh`, `docs/pr/scenarios/fixtures/sample.ps1`,
  `docs/pr/scenarios/README.md`.

## Review

ferrispad-90 approved 55f91e5 with two optional notes, both applied in a
new commit at the orchestrator's request:

1. The one-time 6.7 ms is paid by the first file whose extension the
   defaults do not know, not only by a PowerShell or TOML file (wording
   under *Measurements* and on the page).
2. A committed test for the incremental and resume paths on PowerShell:
   `powershell_incremental_and_resume_match_full`.

A third note, third-party notices in the release archives, stays out of
scope; the orchestrator takes it to the user.

## User verification

The user verified PR #270 on 2026-11-29 and approved it ("ok 270",
relayed by the orchestrator, ferrispad-03). The ticket moves to
`3-done/`.

## Notes

- Origin: GitHub #269, reported by johtoGit. The orchestrator answers
  the reporter.
- Orchestrator's direction: one set of bundled extra syntaxes in place
  of a second special case next to TOML; the source to be under a
  compatible license, with the cost measured.
