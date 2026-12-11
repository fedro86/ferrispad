---
id: T0189
title: Tell security reporters how to reach us privately in SECURITY.md
status: done
created: 2026-12-11
severity: ~
area: process
release: 0.9.12
depends-on: []
issue: 386
---

## Goal

`SECURITY.md` → "Reporting Vulnerabilities" says "**Do NOT open a public
issue**", then gives "Email: [security contact to be added]". A reporter
is told not to use the public channel and is given no private one. GitHub's
private vulnerability reporting is already on for the repository
(`gh api repos/fedro86/ferrispad/private-vulnerability-reporting` →
`{"enabled":true}`), so the section only has to point to it.

## In scope

- Replace the placeholder line with GitHub's private reporting: the
  repository's **Security** tab → **Report a vulnerability**, with the
  direct link `https://github.com/fedro86/ferrispad/security/advisories/new`.
  The report stays private between the reporter and the maintainer until
  the advisory is published.
- Keep "Include: description, reproduction steps, potential impact", and
  say what happens next in words the project can keep: the fix is made in
  private and disclosed with the release that ships it, in the release
  notes' Security section and in this file's Changelog table, crediting
  the reporter if they want.
- The user's decisions (2026-12-11): drop "We aim to respond within 48
  hours" and say instead that we do our best to answer quickly; GitHub's
  private reporting is the only channel, with no email.

## Out of scope

- The rest of `SECURITY.md` (the plugin roadmap, the guidelines): a
  review of it is another ticket.
- Publishing GitHub Security Advisories for 0.9.11's fixes: the user
  decided "not for now".
- Turning private reporting on or off: it is already on.

## How to test

No code change. The checks:

```bash
grep -n "to be added" SECURITY.md          # expect: no output
grep -n "security/advisories/new" SECURITY.md   # expect: the new link
```

Then open `https://github.com/fedro86/ferrispad/security/advisories/new`
while logged in as a different account (or in a private window, which
asks you to log in): the "Report a vulnerability" form opens. On the
branch's rendered `SECURITY.md` on GitHub, the link works and the
section reads correctly.

## What was done

- `SECURITY.md` → "Reporting Vulnerabilities" now says: do not open a
  public issue, report privately through GitHub (the **Security** tab →
  **Report a vulnerability**, or the direct link
  `https://github.com/fedro86/ferrispad/security/advisories/new`), and
  include a description, reproduction steps and the potential impact.
- It then says what happens next, and only what the project does: only
  the reporter and the maintainer see the report; we do our best to answer
  quickly; the fix is made in private and disclosed with the release that
  ships it, in the release notes' Security section and in the Changelog
  table (linked as `#changelog`); credit on request.
- The email placeholder and the 48-hour promise are gone, as the user
  decided. The rest of the file is unchanged.

### Verification

- `grep -n "to be added" SECURITY.md`: no output.
- `grep -n "security/advisories/new" SECURITY.md`: line 103, the new link.
- `gh api repos/fedro86/ferrispad/private-vulnerability-reporting`:
  `{"enabled":true}`.
- `curl` on the link, logged out: `302` to GitHub's login page, with
  `return_to` the advisory form, as expected for a form that needs an
  account.
- The form itself, opened by an account other than the maintainer, and the
  rendered file on GitHub are for the user to check (see *How to test*).

## Acceptance criteria

- [x] "Reporting Vulnerabilities" names a private channel that works today,
      with its link; no placeholder is left.
- [x] The text promises only what the project does (private fix, disclosure
      with the release, credit on request, a best-effort reply), with no
      48-hour promise and no email.
- [x] The gates pass (pre-commit hook).

## Affected files

- `SECURITY.md`: the "Reporting Vulnerabilities" section.

## User verification

2026-12-11: the user approved PR #387 at `e2e10e9` ("ok 387"). The
reviewer (f5) approved the same head with no nits; CI 4/4.

## Notes

- Found on 2026-12-11 while writing the 0.9.11 blog post: the post could
  not point security reporters anywhere.
- How private findings are handled inside the project:
  `.claude/rules/security-fixes.md`.
