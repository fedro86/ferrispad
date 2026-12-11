---
id: T0170
title: The community install review shows the plugin's name, version, author, source and commands in full
status: done            # todo | review | done
created: 2026-12-10
severity: severe
area: security
release: 0.9.11
depends-on: [T0169]
issue: 344
---

## Goal

Before a community or manual plugin is installed, FerrisPad shows a review:
name, version, author, source and the commands it will ask to run. These
come from the registry or the manifest and were drawn as FLTK labels
(`ui/dialogs/community_install.rs`). Some characters, or a long value,
could hide part of a field, including the source's owner and repository.
The user consented to text they could not fully read.

Now the review shows every field whole and exactly as written, hidden
characters are shown as codes such as `<U+202E>`, and the source line shows
the GitHub repository and ref that will be downloaded. A plugin with an
over-long field, too many commands or a source that is not a GitHub
repository is refused before anything is installed.

## In scope

- `review_labels(review, measure)`: every registry or manifest field (name,
  version, author, source, each command) is shown whole and literally:
  - control and invisible characters become `<U+XXXX>`
    (`dialogs::reveal_invisible`, new and shared);
  - FLTK label symbols are escaped (T0167's `escape_symbols`);
  - the text wraps with T0167's `wrap_lines`; nothing is cut.
- `review_refusal(review)` refuses the install before the dialog, with a
  message, fail closed:
  - a name over 64 characters (it could never load, T0167);
  - a version over 32 characters, or an author over 64;
  - a source that is not a GitHub owner/repository;
  - a ref that is not a plain name;
  - more than 8 commands, or one over 96 characters.
- **The source shows what is fetched:** `github.com/{owner}/{repo} @
  {ref}`, built with `parse_github_url`, not the raw string.
  `parse_github_url` accepts only GitHub's charset for owner and repository
  (`is_github_name`), and a ref must pass `is_git_ref_name`. The URL
  install path's ref is "main".
- **Layout** (pure `review_layout`, used by the dialog):
  - "Permissions requested" and the commands come right under the header,
    before Plugin, Author and Source;
  - the dialog grows to show a field on one line, up to 640 px wide (from
    a fixed 460) and 640 px tall (from 550). Its content still scrolls,
    with the buttons pinned below;
  - a command's bullet is joined to it with no-break spaces, so it never
    takes a line of its own;
  - one-line rows keep their old height; only wrapped text grows.
- Both install paths fetch the code before the review (T0169), and
  `review_refusal` runs first, before any dialog is shown.

## Out of scope

- Which plugins need a review, and signatures: unchanged.
- The Plugin Manager rows (T0176) and its trust badge (T0171).
- Scan warnings are FerrisPad's own fixed strings: unchanged.

## How to test

### Regression tests

```bash
scripts/gates.sh            # fmt, clippy -D warnings, cargo test on a private Xvfb
```

Each of these failed before its fix, for the defect's reason, and passes
now:

- `community_install::tests::review_shows_every_untrusted_field_whole`
- `community_install::tests::review_lines_fit_the_column`
- `community_install::tests::review_reveals_hidden_characters`
- `community_install::tests::review_shows_the_repository_fetched`
- `plugin_registry::tests::parse_github_url_rejects_names_outside_githubs_charset`
- `community_install::tests::worst_accepted_review_keeps_the_commands_in_view`:
  for the worst accepted review at 16 px a character, the last command
  ends inside the visible scroll area.

### Manual check (isolated, through the new-pr skill's shoot.sh)

Open the review for a plugin with two commands, and for one with eight
long commands. Expect the commands first, the source as
`github.com/<owner>/<repo> @ <ref>`, every field whole, and nothing
clipped or under the fold.

## Acceptance criteria

- [x] Every untrusted field of the review is drawn whole and literally.
- [x] No line is wider than the column; the dialog fits the screen.
- [x] A review over the limits is refused before anything is installed.
- [x] Each regression test failed before its fix.
- [x] `scripts/gates.sh` is green.

## Affected files

- `src/ui/dialogs/community_install.rs`: `review_labels`, `review_refusal`,
  `review_layout`, the dialog.
- `src/ui/dialogs/mod.rs`: `reveal_invisible`.
- `src/app/services/plugin_registry.rs`: `parse_github_url`,
  `is_github_name`, `is_git_ref_name`.
- `src/ui/dialogs/plugin_manager.rs`: the URL path's ref.
- `tests/ui_dialogs.rs`.

## Behaviour changes

- The requested commands come first, right under the header, and the
  dialog grows up to 640 × 640 px to show each field on one line.
- A plugin with a field over its limit (name 64 characters, version 32,
  author 64), more than 8 commands, or a source other than a GitHub
  repository cannot be installed.

## Review

Reviewed privately before disclosure by the project's reviewer session;
the integration with the other fixes was reviewed and gated as one branch.
Round 1 asked for the refusal before the dialog, so the commands cannot be
pushed out of view, and for the source line to show the repository
fetched. Round 2 approved. Rendering the reviews offscreen (typical,
manual, eight long commands, wrapped fields; light and dark) found one more
fix: one-line rows had grown 3 px taller. Every montage was read edge by
edge: no clipping or overlap.

## User verification

2026-11-28: the user approved the new look of the review.
2026-12-11: verified by the user privately on the build with all twelve 0.9.11 security fixes applied together:
a GitHub URL outside GitHub's name rules is refused before any download,
with the whole URL shown. The review of a downloaded plugin (it needs the
network) rests on the review and the regression tests, by the user's choice.

## Notes

- Fixed privately and disclosed with 0.9.11.
- Affects 0.9.10 and earlier.
