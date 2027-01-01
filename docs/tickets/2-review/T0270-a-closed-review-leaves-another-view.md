---
id: T0270
title: A review that ends late leaves the view shown in its place alone
status: review
created: 2027-01-01
severity: moderate
area: ui
release: 1.0.0
depends-on: [T0269]
issue: 559
---

## Goal

An MCP client shows a review of an edit (`preview_edit`). Before the client reloads the
file, another view, for example one of a plugin, takes the review's place. Then the client
calls `reload_file`, which ends the review. The window's layout is changed as if the
review was still shown:

- if the new view is in a tab, its tab goes from the tab bar, but the view stays over the
  whole editor. The editor is not seen and does not take the keyboard; a click on a
  document's tab, New and Open do not bring it back. Only the view's own buttons do;
- if the new view is in the panel, its divider goes and its height changes.

Nothing is lost, but FerrisPad looks stuck.

## In scope

- The end of a review (accepted, rejected or ended by `reload_file`) changes the split
  panel, its divider and its tab only when the panel shows that review.

## Out of scope

- What the commands do with a split or diff tab in front (T0266).

## How to test

### Regression test (red first)

In a UI test: `preview_edit` on a clean, open file; a second split view, once in a tab and
once in the panel; `reload_file` on the file.

- Before: in a tab, the view covers the editor and has no tab, and the editor does not
  take the keyboard after a click on the document's tab. In the panel: no divider, another
  height. After: the second view, its tab and its divider are as they were.

### By hand

With a plugin that shows a split view and a client that calls the two tools; the PR's page
says how. The scenario `docs/pr/scenarios/review-ends-late.sh` does it with two fixture
plugins.

## Acceptance criteria

- [ ] The end of a review that is not shown changes nothing on the screen.
- [ ] The end of the review that is shown is as before.
- [ ] The regression test failed before the fix, for the bug's reason.
- [ ] `scripts/gates.sh` green, zero warnings; CI green on every platform.

## Affected files

- `src/dispatch.rs` (`handle_split_view`: `SplitViewAccept`, `SplitViewReject`)
- `tests/active_tab_ui.rs`
- `docs/pr/scenarios/review-ends-late.sh` and its line in the README

## Notes

- Found in the review of T0269 (PR #556), reproduced on master d864d34b.
- A cure that was tried: after the controller's call, return before the layout code when
  the panel still has a session. To check first: an Accept of a session that the widget
  manager no longer knows returns early and leaves the panel's session set.

## What was done

**The cause.** The panel itself was already closed only when it showed the session that
ends. The layout code after it did not ask: it took the panel's place, its divider and its
tab away at every Accept and every Reject.

**The fix.** Both messages ask once, before the session ends: is it the one the panel
shows? Only then the editor gets the place back, in `close_split_place`, which replaces
the two copies of that code. The cure of the notes, which looks for a session left in the
panel afterwards, was not used: an Accept can leave the panel's session set.

**What else can end a session, or take a view's place.** None of these needed a change:

- a second review that replaces the first: the first is forgotten, and only the message
  that shows the second is sent;
- another view that takes the place of a review or of a plugin's view: the same, it is
  only shown;
- the document is closed: the view stays until it is closed;
- a plugin is turned off, or the plugins are loaded again: no message is sent, its view
  stays until its own buttons close it. A plugin has no call that takes its view back;
- the × of a split tab, a click on the tab, Panel Mode and Tab Mode: they name the session
  shown, and the last three already checked it.

### The regression test

Six new cases in `the_document_in_front_has_the_active_tab` (`tests/active_tab_ui.rs`): a
review of b.txt, a plugin's view in its place, in a tab and in the panel, then the review
ended by `reload_file`, by Reject and by Accept. Each compares the panel's height, the
divider's and the tabs with those before the end, then clicks the document's tab and looks
for the keyboard in the editor, then closes the plugin's view.

Before the fix (`false` is a tab that is not active; the split tab is the last):

```
a review behind a plugin's view (Tab), reload_file: panel, divider and tabs are (612, 0, [false, true]), not (612, 0, [false, false, false])
a review behind a plugin's view (Tab), reload_file: the editor does not take the keyboard after a click on its tab
a review behind a plugin's view (Tab), Reject: panel, divider and tabs are (612, 0, [false, true]), not (612, 0, [false, false, false])
a review behind a plugin's view (Tab), Reject: the editor does not take the keyboard after a click on its tab
a review behind a plugin's view (Tab), Accept: panel, divider and tabs are (612, 0, [false, true]), not (612, 0, [false, false, false])
a review behind a plugin's view (Tab), Accept: the editor does not take the keyboard after a click on its tab
a review behind a plugin's view (Panel), reload_file: panel, divider and tabs are (325, 0, [false, true]), not (328, 2, [false, true])
a review behind a plugin's view (Panel), Reject: panel, divider and tabs are (325, 0, [false, true]), not (328, 2, [false, true])
a review behind a plugin's view (Panel), Accept: panel, divider and tabs are (325, 0, [false, true]), not (328, 2, [false, true])
```

After it all pass, with the cases of T0269 for the end of a view that is shown.
