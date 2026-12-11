---
id: T0185
title: Rust keywords are coloured in the Base16 themes, as the theme files define
status: done            # todo | review | done
created: 2026-12-11
severity: moderate
area: ui
release: 0.9.12
depends-on: []
issue: 376
---

## Goal

In FerrisPad 0.9.11, with any Base16 theme, the Rust keywords `use`, `pub`,
`struct` and `let` are drawn in the plain text colour. The affected themes
are Base16 Ocean Dark (the default dark theme), Ocean Light, Eighties Dark
and Mocha Dark. In Solarized Dark the same file colours most of them.
ferrispad.com's preview shows them in the theme's keyword colour, and so do
the Base16 theme files: base16-ocean.dark gives `keyword` and `storage`
#b48ead. So FerrisPad seems to lose a colour that the theme defines. It was
seen on Windows while taking the Store screenshots (T0184). The fixture
is `editor.rs` in T0184's `docs/pr/scenarios/fixtures/store/`.

## Outcome: not a defect

FerrisPad loses no colour. It draws `use`, `pub`, `struct`, `fn` and
`let` in exactly the colour the theme defines. The keywords only *look*
plain because the Base16 keyword colour is close to the plain text
colour. No code changed, so there is no red test: no test can fail on
the current code for this reason. Four probes, all at `origin/master`
5eb0252 (the 0.9.11 code):

1. **syntect alone.** A throwaway test highlighted this snippet with
   syntect's bundled Rust syntax and themes:

   ```rust
   use std::fmt;
   pub struct Foo { a: u8 }
   fn main() { let x = 1; }
   ```

   `base16-ocean.dark` gives all five keywords #b48ead. The scopes are
   `keyword.other.rust` (`use`), `storage.modifier.rust` (`pub`) and
   `storage.type.*.rust` (`struct`, `fn`, `let`).
2. **FerrisPad's highlighter.** The same snippet went through
   `SyntaxHighlighter::new(theme, …)`, `set_theme`, `highlight_full(…,
   "Rust")` and `style_table()`, for every theme in `SyntaxTheme::all()`.
   Each keyword's style char points at a table entry with the theme's
   colour:

   | Theme | Plain text | `use` | `pub` | `struct`, `fn`, `let` |
   |-------|-----------|-------|-------|-----------------------|
   | Base16 Ocean Dark | #c0c5ce | #b48ead | #b48ead | #b48ead |
   | Base16 Ocean Light | #4f5b66 | #b48ead | #b48ead | #b48ead |
   | Base16 Eighties Dark | #d3d0c8 | #cc99cc | #cc99cc | #cc99cc |
   | Base16 Mocha Dark | #d0c8c6 | #a89bb9 | #a89bb9 | #a89bb9 |
   | Solarized Dark | #839496 | #859900 | #93a1a1 | #268bd2 |
   | Solarized Light | #657b83 | #859900 | #586e75 | #268bd2 |
   | InspiredGitHub | #323232 | #a71d5d | #a71d5d | #a71d5d |

   The table is both the "before" and the "after": nothing changed.
3. **The real app on Linux.** The `editor.rs` fixture was shot with the
   new-pr skill's `shoot.sh` in the dark theme (Base16 Ocean Dark). The
   glyph pixels of `use`, `pub`, `struct`, `impl`, `fn` and `let`
   measure #B48EAD. The plain identifier `Editor` measures #C0C5CE.
4. **e6's Windows shot** (T0184, Base16 Ocean Dark), measured the same
   way: `use`, `struct`, `let` and `Self` are #B48EAD. `pub` and `impl`
   are #B48EAD with ClearType's coloured fringes. `Editor` is #C0C5CE.

Why they read as plain: WCAG contrast ratios, keyword against plain
text, and each against the background:

| Theme | keyword / plain text | keyword / background | plain text / background |
|-------|---------------------|----------------------|-------------------------|
| Base16 Ocean Dark | 1.63 | 4.67 | 7.63 |
| Base16 Ocean Light | 2.45 | 2.51 | 6.15 |
| Base16 Eighties Dark | 1.51 | 5.90 | 8.94 |
| Base16 Mocha Dark | 1.58 | 4.81 | 7.63 |
| Solarized Dark, `use` #859900 | 1.01 | 4.69 | 4.75 |
| Solarized Dark, `pub` #93a1a1 | 1.18 | 5.61 | 4.75 |

The Base16 keyword colour is a muted lavender close in lightness to the
plain grey, so at a thin font it looks plain. Lightness alone does not
decide it: Solarized's green `use` has the same lightness as its plain
text (1.01) but a clearly different hue, so it reads as coloured. Its
`pub`, #93a1a1, is the same blue-grey as the plain text #839496, only a
little lighter, so it looks plain. This is the "most of them" seen
there: `use` is green, `struct`, `fn` and `let` are blue, `pub` looks
plain.

The probe outputs, the screenshot, the pixel measurements and the
contrast script are kept outside the repository, in
`~/Code/personal/ferrispad-wt/T0185.saved/`:
- `probe-1.log` (probe 1);
- `probe-2.log` and `probe_t0185.rs` (probe 2);
- `kw/editor-dark.png` (probe 3);
- `lum.py` and `lum.log` (the contrast table);
- `findings.md` (a summary).

## User decision

2026-12-11: closed as not a defect. No theme colour change is wanted.

## In scope

Superseded: closed as not a defect, see *Outcome*. Only the first bullet
was done; the list below is the original plan, kept for the history.

- Find where the colour is lost: syntect's scopes for these keywords in
  the bundled Rust syntax, the theme's matching rules,
  `services/syntax/style_map.rs` (the style table and its limits), or the
  chunked highlighter.
- A red test first: highlight a short Rust snippet with Base16 Ocean Dark
  and assert that `use`, `pub`, `struct` and `let` get the theme's keyword
  or storage colour (from the theme, not a hard-coded RGB). It fails today.
- The fix, in the simplest form that removes the cause. If the style table
  drops styles, fix the rule, not one theme.
- Check every built-in theme with the same snippet, and list in the ticket
  which tokens each one colours, before and after.

## Out of scope

- Changing any theme's colours, or adding themes.
- Other languages, unless the same cause shows there. Then list them in
  the ticket; don't fix them here unless the fix is the same line.

## How to test

No code changed, so there is no regression test. The check is the manual
one below; the four probes in *Outcome* are the full evidence.

1. `export XDG_CONFIG_HOME=$(mktemp -d) XDG_DATA_HOME=$(mktemp -d)`, then
   `nix develop -c cargo run -- docs/pr/scenarios/fixtures/editor.rs`.
2. File → Settings: set *Theme* to Dark and *Syntax Theme (Dark)* to
   Base16 Ocean Dark (its default), then Save.
3. Expect `use`, `pub`, `struct`, `impl`, `fn` and `let` in a muted
   lavender (#b48ead), and plain identifiers such as `Editor` in light grey
   (#c0c5ce). The two are close: that closeness is what was reported. A
   screenshot's glyph pixels measure these exact values (probe 3).

## Acceptance criteria

The ticket closed as not a defect (see *Outcome* and *User decision*), so
the original criteria do not apply as written:

- [x] ~~The red test failed before the fix~~: no red test is possible,
      because the colour is not lost. The four probes in *Outcome* show it.
- [x] The Rust keywords are coloured in every Base16 theme, as the theme
      files define. The table in *Outcome* covers every built-in theme.
- [x] `scripts/gates.sh` green (this change touches only this ticket).

## Affected files

- None. No code changed.

## Notes

- Base16 Ocean Dark is the default dark theme (`theme_manager.rs`
  DARK_DEFAULT), so most dark-mode users see these colours.
- Found by ferrispad-e6 while shooting the Store screenshots on 2026-12-11.
  The user asked for this ticket.
