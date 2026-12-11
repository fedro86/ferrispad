---
id: T0173
title: Confirmations and notices keep FerrisPad's own wording whatever plugin text they show
status: done            # todo | review | done
created: 2026-12-10
severity: moderate
area: security
release: 0.9.11
depends-on: [T0172]
issue: 347
---

## Goal

Some confirmations and notices join plugin text with FerrisPad's fixed
wording in one FLTK label. Plugin text inside them could hide FerrisPad's
own warning, such as "… cannot be undone" in the split view's accept
confirmation, or "This will delete the plugin files." in the uninstall
confirmation. Signature-failure messages could lose their reason the same
way. A plugin's status messages (toasts) also looked like FerrisPad's own.

Now these messages are shown whole, and a plugin's status messages start
with the plugin's name, so they cannot pass for FerrisPad's own.

## In scope

- **One fix for the class, not one per dialog.** Every confirmation and
  notice goes through the themed popup (`dialogs::build_themed_popup`):
  - its message frame shows `popup_message_label(message)`, with FLTK's
    `@` symbol escaped;
  - its buttons show `popup_button_label(label)`, with `&` and `@`
    escaped.

  That covers the split-view accept confirmation, the uninstall
  confirmation, the signature-failure messages, and every error message
  that holds a file name with those characters. No message in the code
  base used FLTK symbols on purpose.
- **Toasts.** `toast::toast_label` makes the text one line (control and
  invisible characters become spaces) and escapes `@`. A plugin's status
  message is prefixed with its name (`plugin_toast_text`: "Git Diff: …").
  For broadcast hooks, which carry no plugin name, `toast_source` falls
  back to the result's `source_plugin`. The blocked-terminal notice can no
  longer be hidden by the plugin's name.
- **The browser confirmation** (T0172) no longer escapes its address
  itself: the popup now escapes every message once, so a link is not drawn
  with a doubled `@`. Its tests check the label the popup draws.

## Out of scope

- Other plugin dialogs and panels (T0176).

## How to test

### Regression tests

```bash
scripts/gates.sh            # fmt, clippy -D warnings, cargo test on a private Xvfb
```

Each of these failed before its fix, for the defect's reason, and passes
now:

- `dialogs::tests::popup_text_is_drawn_whole`
- `split_panel::tests::accept_confirmation_keeps_its_warning` (through the
  real message)
- `toast::tests::toast_text_is_drawn_whole_on_one_line`
- `hook_dispatch::tests::plugin_toast_names_its_plugin`
- `hook_dispatch::tests::toast_names_the_broadcast_source`
- `browser_confirm::tests::browser_refusal_notice_shows_the_link_literally`
  and `browser_confirm_shows_the_real_host_and_its_question`, which failed
  on the doubled `@` before the browser confirmation stopped escaping on
  its own.

## Acceptance criteria

- [x] Every fixed warning is drawn whatever the plugin text.
- [x] A plugin toast always names its plugin.
- [x] A link in the browser confirmation is drawn as written, with no
      doubled `@`.
- [x] Each regression test failed before its fix.
- [x] `scripts/gates.sh` is green.

## Affected files

- `src/ui/dialogs/mod.rs`: `popup_message_label`, `popup_button_label`,
  the themed popup.
- `src/ui/split_panel.rs`: the accept confirmation, its test.
- `src/ui/toast.rs`: `toast_label`.
- `src/app/controllers/hook_dispatch.rs`: `plugin_toast_text`,
  `toast_source`.
- `src/ui/dialogs/browser_confirm.rs`: one escape, in the popup.

## Behaviour changes

- A plugin's status messages (toasts) start with the plugin's name, for
  example "Git Diff: …".

## Review

Reviewed privately before disclosure by the project's reviewer session;
the integration with the other fixes was reviewed and gated as one branch.
Approved with two fixes: broadcast hooks' toasts said "Plugin:" (now they
name the source plugin, red first), and a test's doc comment was put back
on the test. The doubled `@` in the browser confirmation was found where
the two changes meet, and fixed red first.

## User verification

2026-11-28: the user approved the look.
2026-12-11: verified by the user privately on the build with all twelve 0.9.11 security fixes applied together:
the split view's accept confirmation and the uninstall confirmation show
their whole warning, and a plugin's toast starts with its name.

## Notes

- Fixed privately and disclosed with 0.9.11.
- Affects 0.9.10 and earlier.
