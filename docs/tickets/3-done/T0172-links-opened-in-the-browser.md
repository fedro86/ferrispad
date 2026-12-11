---
id: T0172
title: A link opens in the browser only when the address shown is the address opened
status: done            # todo | review | done
created: 2026-12-10
severity: moderate
area: security
release: 0.9.11
depends-on: [T0171]
issue: 346
---

## Goal

A link could be shown differently from the address the browser would open.
`plugins/security.rs::is_web_url` accepted a user name before the host, and
the "open in browser" confirmation drew the address as an FLTK label, so
part of it, and the "Continue?" question, could be hidden or cut at the
popup's edge. The update dialog's "View on GitHub" opened its address
without `is_web_url`, and double-clicking a diagnostic opened its
documentation link with no confirmation.

Now FerrisPad never opens a link that has a user name before the host
(`user@host`), a backslash, or hidden characters, from any place. The
confirmation shows the whole address. A diagnostic's documentation link
asks before it opens, and "View on GitHub" opens only web addresses.

## In scope

- **`security::is_web_url`** goes through a new
  `security::web_url_host(url) -> Option<&str>`. Besides T0090's rules, it
  refuses:
  - any `@` in the authority (a user name before the host);
  - a backslash anywhere;
  - any invisible character (`is_invisible_char`: bidi controls,
    zero-width characters).

  An `@` after the authority (an npm scope in a path) stays valid. Every
  caller gets the stricter rule: the diagnostic URL parser (T0090), the
  Plugin Manager's Details button and the update dialog.
- **One confirmation, `ui/dialogs/browser_confirm.rs`** (new):
  - `open_in_browser_message(url, width, measure)` is pure. The wording is
    unchanged: "This will open your browser to: … Continue?";
  - the address is wrapped to the popup's column (`wrap_lines`; a URL has
    no spaces, so it breaks anywhere);
  - after 12 lines the address is cut with "… (N more characters)", and
    "Continue?" is always the last line;
  - it asks nothing (`None`) for a URL `is_web_url` refuses, or one whose
    `scheme://host` would not fit in the 12 lines (fail closed);
  - `confirm_open_in_browser(theme_bg, url)` shows the question or, for a
    refused link, the notice "This link is not a web address, so it was
    not opened". The notice shows the link with invisible or control
    characters spelled `<U+XXXX>` (T0170's `dialogs::reveal_invisible`).
- **Plugin Manager "Details"** (registry `readme_url`, community `repo`)
  uses `confirm_open_in_browser`. The refusal notice's title is now "Open
  in Browser".
- **Diagnostics double-click** (`dispatch.rs`, `DiagnosticOpenDocs`) asks
  first, through `confirm_open_in_browser`.
- **Update dialog** "View on GitHub": the release address must pass
  `is_web_url`, otherwise a notice says it was not opened. There is no
  question: it is the user's own button on FerrisPad's release.

## Out of scope

- Which hosts are allowed: any http(s) host stays valid, with no
  allow-list.
- Showing international host names in another form (punycode): a separate
  decision.
- The start page's links (FerrisPad's own constants) and the Markdown
  preview's local file: unchanged.

## How to test

### Regression tests

```bash
scripts/gates.sh            # fmt, clippy -D warnings, cargo test on a private Xvfb
```

Each of these failed before its fix, for the defect's reason, and passes
now:

- `security::tests::is_web_url_rejects_userinfo`
- `security::tests::is_web_url_rejects_hidden_or_ambiguous_characters`
- `browser_confirm::tests::browser_confirm_shows_the_real_host_and_its_question`
  (before the fix even an official plugin's long link was clipped)
- `browser_confirm::tests::browser_confirm_refuses_what_it_cannot_show`
- `browser_confirm::tests::browser_refusal_notice_shows_the_link_literally`
  (red by mutation: the notice with the raw link, as before)

`plugin_manager::tests::details_link_opens_only_web_urls` gains the
user-name case and checks the confirmation itself.

### Manual check (isolated, through the new-pr skill's shoot.sh)

With a registry cache seeded with two plugins, click "Details" on each and
close each popup with Escape, so nothing is opened.
- A plugin whose link has a user name before the host: no question; a
  notice titled "Open in Browser" shows the whole link.
- A plugin with a 130-character link that has an `@scope` in its path:
  the address on three wrapped lines, then "Continue?".

## Acceptance criteria

- [x] A link with a user name, a backslash or a hidden character is never
      opened.
- [x] The confirmation always shows the real host and its question.
- [x] A diagnostic's documentation link asks before it opens.
- [x] Each regression test failed before its fix.
- [x] `scripts/gates.sh` is green.

## Affected files

- `src/app/plugins/security.rs`: `is_web_url`, `web_url_host`, tests.
- `src/ui/dialogs/browser_confirm.rs` (new), `src/ui/dialogs/mod.rs` (one
  `pub mod` line).
- `src/ui/dialogs/plugin_manager.rs`: the Details button, its test.
- `src/ui/dialogs/update.rs`: the release link check.
- `src/dispatch.rs`: the diagnostics double-click.

## Behaviour changes

- A link with a user name before the host (`user@host`), a backslash, or a
  hidden character is never opened.
- A diagnostic's documentation link (double-click) now asks before it
  opens.
- A long link is shown whole in the confirmation, up to 12 lines.
- The notice for a link that was not opened is titled "Open in Browser".

## Review

Reviewed privately before disclosure by the project's reviewer session;
the integration with the other fixes was reviewed and gated as one branch.
Approved in one round, with every call that opens the browser accounted
for. The Details popups were shot before and after in light and dark; the
Official tab itself is unchanged, and the logs show no panic or assert.

## User verification

2026-12-11: verified by the user privately on the build with all twelve 0.9.11 security fixes applied together:
the Plugin Manager's Details shows a long link whole before opening it, a
link with a user name is refused with a notice and never opened, a
diagnostic's documentation link asks first, and one with a user name is
dropped when the plugin reports it.

## Notes

- Fixed privately and disclosed with 0.9.11.
- Affects 0.9.10 and earlier.
