---
id: T0273
title: The last document closes behind a split or diff tab and the window stays whole
status: done
created: 2027-01-01
severity: moderate
area: ui
release: 1.0.0
depends-on: [T0266, T0270]
issue: 565
---

## Goal

With one document open and a split or diff tab in front of it, a click on the x of the
document's tab closes the document. The tab bar goes, also with the tab of the split view
in it, and a strip of the start page shows between the menu and the split view.

## In scope

- The tab bar stays while a split or diff tab is there, with that tab as the active one.
  Nothing of the start page is seen.
- When the split or diff tab closes then, the start page is shown whole, and the tab bar
  goes.
- New and Open from that state, and a session saved in it, are right.

## Out of scope

- What the commands do with a split or diff tab in front (T0266).

## How to test

### Regression test (red first)

In a UI test: one document, a split view in a tab, `TabClose` of the document. The tab bar
is visible with the split view's tab, and the start page has no height. Before: no tab bar,
and a strip of the start page. Then the split view closes: the start page fills the window.

### By hand

1. Open a file of a git repository, change and save it, open its Git Diff in a tab.
2. Click the x of the file's own tab: expect the diff and its tab, and nothing above them
   but the tab bar and the menu.
3. Close the diff: expect the start page.

## Acceptance criteria

- [x] No part of the start page shows while a split or diff tab is in front.
- [x] The split or diff tab can be closed from the tab bar, and then the start page shows.
- [x] The regression test failed before the fix, for the bug's reason.
- [x] `scripts/gates.sh` green, zero warnings; CI green on every platform.

## Affected files

- `src/dispatch.rs` (`sync_start_page`, `Shown`, `show_chosen_document`,
  `sync_min_window_size`)
- `src/dispatch.rs` (`handle_find`), `src/main.rs`
- `src/ui/tab_bar.rs` (`compute_layout`), `src/ui/main_window.rs` (`editor_slot`)
- `tests/active_tab_ui.rs`, `docs/pr/scenarios/last-document-behind-diff.sh` and its line in
  the README

## Notes

- Found while working on T0266 (PR #558), reproduced in its review on master a9d0d262.

## What was done

**The cause.** `sync_start_page` asked only whether a document is open. With none it hid the
tab bar and showed the start page, in the 38 px that the split tab leaves for the tab bar.
The window grew too, in the screenshots from 740 to 923 px: the start page fits in 740, but the
split view was counted as something around it, and its height was added to the page's minimum.
A second cause was behind it: the tab bar laid out nothing but the + button when it had no
document, so the split tab would not have been drawn in it.

**The fix.** What is shown is one question, and `Shown` answers it: the split tab when it
covers the editor, else the editor when a document is open, else the start page.
`sync_start_page` follows it. The tab bar is there with the first two. The tab bar also lays
out a split tab that is alone, in the place it had beside the documents' tabs.

**A split tab behind the document.** When the last document closes, a split tab that is in
the tab bar but not in front comes to the front, as the next document's tab would. Before,
the start page took the whole window, and nothing led back to the split view.

**The ways the last document can go:**

| Way | What happens now |
|---|---|
| The x of its tab, or a middle click | the split tab stays alone |
| Close Group in the tab's menu | the same |
| File > Close Tab with the split tab in front | closes the split tab (T0266), the document stays |
| File > Close Tab with the split tab behind | closes the document, the split tab comes to the front |
| Another session | never leaves the window without a document: an empty session has an Untitled. Its document comes to the front (T0266) |
| A file deleted or renamed by a plugin, a client or another program | its tab stays open, nothing closes |
| Tabs turned off in the settings | takes effect at the next start, and with tabs off there is always a document |

**With the split tab alone:**

- the title is the program's name, and the status bar has no path, encoding or line ending,
  as with the start page;
- the menus are as with the start page. Close Tab closes the split tab. Find, Replace, Go To
  Line and Line Endings show the notice of T0266, as with a document behind the split tab;
- the smallest window is that of a split tab over a document. The start page sets its own,
  larger one when it comes;
- the keyboard goes to the split view when it was in the document, and stays where it was
  otherwise;
- New, a file and another session come to the front, and the split tab stays in the bar. A
  file that an MCP client opens stays behind it, as before;
- the diagnostics of the closed document go, as on the start page (T0271, merged from master);
- a click on the closed document's tab that was still waiting changes nothing;
- a saved session has no document, as one saved on the start page;
- a review can be answered: the client gets "accept" or "reject", then the start page shows.
  Accept of `show_diff` only closes it, as the file has changed already.

A split view that is asked for on the start page had the same defect, and has the same cure.

**A docked split view** had no such defect, and is as before: the start page is above it, with
its divider, and fills the window when the view closes. Its Tab Mode button gives it a tab
alone in the bar.

### The regression test

`last_document_closes` in `the_document_in_front_has_the_active_tab`
(`tests/active_tab_ui.rs`), with the main loop's own code. On master, 603d533e:

```
a plugin's tab: the start page is shown, 38 px
a plugin's tab: no tab bar
Close Group: the start page is shown, 38 px
Close Group: no tab bar
a plugin's tab behind the document: the start page is shown, 650 px
a plugin's tab behind the document: no tab bar
a plugin's tab from the start page: the start page is shown, 38 px
a plugin's tab from the start page: no tab bar
a review: the start page is shown, 38 px
a review: no tab bar
```

With the fix of `sync_start_page` only, the second cause:

```
a plugin's tab: the tabs are [], the split tab active: true
```

The cases of the diagnostics and of the waiting click were added later: with their two lines
taken out, both fail.

### After the review of #568

- **Find, Replace and Go To Line** say that they are not available with the split tab alone too.
  Before they said nothing: the question whether a document is open was in `src/main.rs`, before
  `handle_find`. It is in `handle_find` now, after the notice. On the start page they still do
  nothing. The test with the question where it was:

  ```
  a split tab alone, Find: the notices are []
  a split tab alone, Replace: the notices are []
  a split tab alone, Go To Line: the notices are []
  ```

- **Two stronger checks of the smallest window:** in a window made larger, and for a view asked
  for from the start page. With the old `editor_slot` the first gives (566, 154), not
  (316, 154). With the old condition in `sync_min_window_size` the second gives none.

The cases of a docked view were green before too. `min_window_tab_bar_shows_a_diff_tab_alone`
(`src/ui/tab_bar.rs`) checks the bar at each width from 0 to 800 px: the split tab and the +
button are where they are beside one document's tab.

To run them: `FERRISPAD_GATES_CMD='nix develop -c cargo test --test active_tab_ui' scripts/gates.sh`

## Not checked

- Windows, macOS and native Wayland by hand.

## Approved (2027-01-01)

The user approved the PR and its merge, with the choices the page marks.
