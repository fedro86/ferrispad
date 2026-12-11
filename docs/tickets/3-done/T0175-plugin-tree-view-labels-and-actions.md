---
id: T0175
title: A plugin's tree view shows each node as written, and its actions act on that node
status: done            # todo | review | done
created: 2026-12-10
severity: moderate
area: security
release: 0.9.11
depends-on: [T0174]
issue: 349
---

## Goal

A plugin's tree view (the file explorer and any plugin tree) added node
labels with FLTK's path parsing active: `Fl_Tree::add` splits on `/` and
drops `\`. A node's label could be read as a path, and the tree's
callbacks parsed the drawn labels back into a path, so a click, a
context-menu action or a drag could act on a different item than the one
shown. The context menu's labels had the same problem: `/`, `&` and a
leading `_` were read as menu syntax.

Now each node and each context-menu entry stands only for itself.

## In scope

- **Nodes are inserted, not parsed** (`ui/tree_panel.rs`):
  - `insert_node` puts each node under its parent item with
    `Tree::insert(parent, label, pos)`; the label is the icon prefix plus
    the plugin's label, as written. `Tree::add(path)` is no longer used
    for nodes;
  - `reset_tree` empties the tree with `clear_children(root)` and keeps
    FLTK's hidden root.
- **Each item maps to its node.** `node_refs` stores, by item, the node's
  path below the project root, its name, and whether it is a folder.
  Click, Enter, the drag source and drop target, the context menu's
  target, and the lazy-expand placeholder check all read it, instead of
  parsing the drawn labels back. `strip_icon`, `is_folder_item` and their
  test are gone. A drop on a lazy placeholder moves nothing.
- **Context menu.** `menu::add_literal_items(menu, labels)` adds each label
  escaped (`escape_menu_item`) and keeps a definition only when the menu
  really grew, so it follows FLTK's merge rule for labels it cannot tell
  apart instead of predicting it. `fill_context_menu` uses it, and the
  chosen item is matched by position (`menu.value()`), not by label.

## Out of scope

- Theme names and file names (user-controlled).
- Plugin text in other dialogs and panels (T0176).

## How to test

### Regression tests

FLTK checks that run on the main thread (`tests/fltk_main_thread.rs`,
T0089), on the gates' private display:

```bash
scripts/gates.sh            # fmt, clippy -D warnings, cargo test on a private Xvfb
```

- `tree_panel::main_thread_checks::tree_node_labels_are_literal`: failed
  before the fix (labels with `/` or `\` became extra levels or lost
  characters, and a child's path no longer matched the node shown);
  passes now.
- `tree_panel::main_thread_checks::tree_context_menu_items_are_literal`:
  failed before the fix, and again in review with labels FLTK merges into
  one item (definitions ran ahead of items); passes now.

### Manual check (isolated, through the new-pr skill's compare.sh)

- `docs/pr/scenarios/file-tree.sh` (an ordinary tree, unselected and
  selected, light and dark): identical before and after (AE 0 on all 4
  pairs).
- A plugin tree whose node labels contain `/` and `\`: each label is one
  row, shown as written.

## Acceptance criteria

- [x] A plugin's tree-view action always targets the node the user picked.
- [x] The tree's node labels and context-menu entries are drawn literally.
- [x] Each regression test failed before its fix.
- [x] `scripts/gates.sh` is green.

## Affected files

- `src/ui/tree_panel.rs`: `reset_tree`, `insert_node`, `node_refs`,
  `fill_context_menu`, the callbacks, two main-thread checks.
- `src/ui/menu.rs`: `add_literal_items`.
- `tests/fltk_main_thread.rs`: the two checks registered.

## Behaviour changes

- A tree node whose label contains `/` or `\` is one node, shown as
  written.
- Of two context-menu entries that FerrisPad cannot tell apart, only the
  first is shown.

## Review

Reviewed privately before disclosure by the project's reviewer session;
the integration with the other fixes was reviewed and gated as one branch.
Round 1 found that the context menu's de-duplication compared raw labels
while FLTK merges some labels that differ, so later entries could run the
wrong definition; fixed with `add_literal_items`, red first. Round 2
approved, with `add_literal_items` checked against FLTK's merge rule.

## User verification

2026-12-11: verified by the user privately on the build with all twelve 0.9.11 security fixes applied together:
tree labels with `/`, `\` and `..` show as written; clicks, the four flat
context-menu entries and a drag each act on the node shown.

## Notes

- Fixed privately and disclosed with 0.9.11.
- Affects 0.9.10 and earlier.
- Seen while shooting, not this ticket's and the same before and after: in
  the dark theme the tree's open/close icons draw as plain squares with no
  +/- glyph.
