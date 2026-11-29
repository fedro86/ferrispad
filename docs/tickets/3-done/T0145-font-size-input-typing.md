---
id: T0145
title: A font size can be typed digit by digit; the 6–96 range is applied when the field is left or saved
status: done            # todo | review | done
created: 2026-11-29
severity: minor
area: ui
release: 0.9.11
depends-on: []
issue: 290
---

## Goal

In File → Settings… the Font Size field corrects the value on **every
keystroke**. Typing "18" goes "1" → corrected to "6" at once → "68". To
get 18 the user has to type "8" first and then put "1" in front of it (the
user, 2026-11-29). The cause: the field's callback runs on
`CallbackTrigger::Changed` and clamps to 6–96 each time
(`settings_dialog.rs` ~406–417). The font picker's size field does the
same (`font_picker.rs` ~334–341). Any value whose first digit alone is
below 6 can't be typed in order: 10–59 in both fields.

## In scope

- **One shared rule** for a ranged number field, in the shared themed
  constructors (themed components, not hand styling). While typing,
  any digits are accepted and the field is never rewritten. The range is
  applied **when the value is committed**: on leaving the field
  (Unfocus), on Enter, and on Save. Out-of-range or empty input then
  becomes the nearest bound (or the previous value, if empty). The hint
  "(6–96)" stays.
- Both Font Size fields use it: the Settings dialog, and the font picker,
  whose live preview uses the clamped value without rewriting the field
  while typing.
- A pure function decides the committed value from the text and the
  range, and is unit-tested.

## Out of scope

- Other numeric fields (the large-file thresholds already clamp only on
  Save).
- Spinner buttons or a slider.

## How to test

### Tests

```bash
nix develop -c cargo test ranged_number
```

- Pure: "18" → 18, "1" → 6, "200" → 96, "" → previous value, "abc" →
  previous value.
- UI (private Xvfb): in the Settings dialog, type "1" then "8" into Font
  Size. The field reads "18" after each keystroke ("1", then "18"),
  never "6". Before the fix: it reads "6" after the first key (red).
  Leaving the field with "3" in it turns it into "6".

### Manual check

1. File → Settings…, Font Size: select all, type "18". Expected: "18".
   Before: "68" or "6".
2. Type "2" and press Tab. Expected: "6" (the bound), and Save stores 6.
3. Format → Font → More Fonts… (the font picker), Size: select all, type
   "18". Expected: "18", and the preview is drawn at 18. OK applies 18.
   The same picker opens from Settings → Change….

## Acceptance criteria

- [x] Every value in 6–96 can be typed digit by digit, in order, in both
      fields.
- [x] The range is still enforced on commit and on Save.
- [x] Regression test added and green; it failed before the fix.
- [x] `cargo test`, `cargo clippy --all-targets --all-features`, and
      `cargo fmt --check` all pass with zero warnings.

## Affected files

- `src/ui/dialogs/widgets.rs` (the themed constructors live here, not in
  `src/ui/theme.rs`).
- `src/ui/dialogs/settings_dialog.rs`, `src/ui/dialogs/font_picker.rs`.
- `src/app/domain/settings.rs` (`FONT_SIZE_RANGE`).
- `tests/ranged_number_input.rs`, `docs/pr/scenarios/font-size-typing.sh`.

## Notes

- Origin: the user, 2026-11-29, while testing T0144.

## What was done

- **One rule, one constructor.** `DialogTheme::ranged_int_input(range,
  value)` in `src/ui/dialogs/widgets.rs` builds an `IntInput` that is
  never rewritten while the user types. It returns a `RangedIntInput`:
  - `value()` is what the field stands for now, without touching it (the
    font picker's live preview uses it);
  - `commit()` writes that value into the field and remembers it, so an
    emptied field goes back to it;
  - the field commits itself on `Unfocus` and on Enter (a `handle`
    closure; fltk-rs runs FLTK's own handler first, so typing is
    unchanged, and Enter is not consumed, so a default button still gets
    it).
- **The pure rule** is `committed_number(text, range, previous)`: the text
  clamped to the range; empty or unreadable text gives the previous value;
  a digit string too long to parse gives the upper bound.
- **Both Font Size fields use it.** Settings commits on Save
  (`font_size: size_input.commit()`), and Change… sets the picker's result
  with `set()`. The font picker's Changed callback now only updates the
  preview, and OK commits. The per-keystroke clamp is gone from both.
- `FONT_SIZE_RANGE` (6..=96) in `settings.rs` is shared by both dialogs
  and `AppSettings::font_size_clamped`. The other `clamp(6, 96)` call
  sites (editor, terminal, split view, diagnostics) are left as they are:
  out of scope.
- `SettingsUi` exposes `font_size_input` as a seam for the UI test.

### Red test

`tests/ranged_number_input.rs`, run on the unfixed code (private Xvfb,
display :99), before any change but the `font_size_input` seam:

```
---- ranged_number_field_takes_digits_in_order_and_clamps_on_commit stdout ----
UI tests: FLTK on the private X display :99
panicked at tests/ranged_number_input.rs:31:5:
assertion `left == right` failed: after typing "1"
  left: "6"
 right: "1"
```

After the fix, `cargo test ranged_number` runs both tests green:
`ranged_number_commits_the_text_clamped_to_the_range` (the pure rule) and
`ranged_number_field_takes_digits_in_order_and_clamps_on_commit` (typing
"1", "8" gives "1", "18"; leaving the field with "3", "200" and "" gives
"6", "96" and "96").

### Seen in the app

`compare.sh docs/pr/scenarios/font-size-typing.sh` (master 1590df5 against
the branch, light and dark): typing "18" in Settings → Font Size reads
"68" on master and "18" on the branch. In the font picker, master reads
"68" with the preview at 68 pt, and the branch reads "18" with the preview
at 18 pt. Leaving the field with "3" (Tab) reads "6" on both. No layout
change.

The gates (`scripts/gates.sh`) are green.

## Review fix (ferrispad-90 on 625a0ab, optional nit)

The font picker's preview flashed at 6 pt on the first digit of "18",
because it followed `value()`, the value a commit would write. It now
follows `preview_value()`, from the pure `preview_number(text, range,
previous)`: a number below the range (most likely the prefix of a longer
one) keeps the previous value. Above the range, empty and unreadable text
behave as in `committed_number`. The field itself is unchanged.
`ranged_number_preview_keeps_the_last_value_for_a_prefix` checks it: "1",
"0" and "-5" keep 14, "18" gives 18, "200" gives 96.

## User verification

ferrispad-90 approved 625a0ab, and the preview nit was added in b2a9783.
The user typed sizes digit by digit in Settings and in the font picker,
and approved: "ok 291" (2026-11-30).
