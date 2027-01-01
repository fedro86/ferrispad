---
id: T0269
title: After a review closes, its file's tab is drawn as the active one
status: done
created: 2026-12-31
severity: minor
area: ui
release: 1.0.0
depends-on: [T0263]
issue: 551
---

## Goal

When a diff opened by an agent closes, the file's tab is in front again, but the tab bar
draws it as one that is not active. With the Claude Code plugin this is seen after every
edit.

## In scope

- When the split or diff tab closes, by whatever way, the tab in front is drawn as active.
- The simplest rule, one place that says which tab is active, is better than one more call
  at each way of closing.

## Out of scope

- A new look for the tabs.

## How to test

### Regression test (red first)

A document, a diff tab over it, the diff closed by a reload, by its close button, by
Accept and by Reject.

- Before: no tab of the bar is the active one after the reload. After: the document's tab
  is, each time.

### By hand

1. With a file open, let an agent propose an edit with the `preview_edit` tool, then call
   `reload_file`.
2. Expect the file's tab drawn as the active one.

## Acceptance criteria

- [x] Whenever no split or diff tab is in front, exactly one tab is drawn as active.
- [x] The regression test failed before the fix, for the bug's reason.
- [x] `scripts/gates.sh` green, zero warnings; CI green on every platform.

## Affected files

- `src/ui/tab_bar.rs` (`TabBarState::is_active`), `src/dispatch.rs` (`SplitViewShow`)
- `tests/active_tab_ui.rs`
- `docs/pr/scenarios/active-tab-after-review.sh` and its line in the README

## Notes

- Seen in the pictures of PR #548 (T0263).
- In 1.0.0 by the user's decision of 2026-12-31.

## What was done

**The cause.** Each tab of the bar kept its own active mark. A split tab that came in
front took the mark from every document's tab, and nothing gave it back when the split
tab closed. It came back only when the tab bar was built again for another reason.

**The fix.** The marks are gone. The bar keeps which document is in front, and one rule,
`TabBarState::is_active`, says at every drawing whether a tab is the active one: it is
the tab of that document, unless the split tab is the active one. So no way of closing a
split tab has anything to give back.

**A second case, found by the test.** A plugin's docked view that opened while a split
tab was in front took its place, but the split tab stayed in the bar, drawn as active,
and a click on the tab itself did nothing, but its × still closed the review and
disturbed the docked view. Now it goes, as it does with the Panel Mode button.

### The regression test

`the_document_in_front_has_the_active_tab`, in `tests/active_tab_ui.rs`: the real main
window, the real MCP tools `preview_edit` and `reload_file`, and the messages of the
buttons, handled by the main loop's own code. It reads the pixels of the tab bar. A
review and a plugin's tab are closed by a reload, by Reject (the message of the tab's
close button too) and by Accept; also Panel Mode and back, a docked view in the tab's
place, a review closed behind another document, and a document opened, or closed, while
the review covers it.

Before the fix 10 of its 18 checks failed (`-` is a tab that is not active; the split
tab, when there is one, is the last):

```
a review, reload_file: the tabs are [- -], not [- active]
a review, its close button or Reject: the tabs are [- -], not [- active]
a review, Accept: the tabs are [- -], not [- active]
a plugin's tab, Reject: the tabs are [- -], not [- active]
a plugin's tab, Accept: the tabs are [- -], not [- active]
a plugin's tab, Panel Mode: the tabs are [- -], not [- active]
a docked view in the tab's place: the tabs are [- - -], not [- active]
a docked view, closed: the tabs are [- -], not [- active]
a document opened behind a review, closed: the tabs are [- - -], not [- - active]
its document closed, then the review: the tabs are [- -], not [- active]
```

After it all 18 pass.

## Approved (2027-01-01)

The user approved the PR and its merge.
