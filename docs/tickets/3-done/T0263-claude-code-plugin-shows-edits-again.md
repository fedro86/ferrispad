---
id: T0263
title: The Claude Code plugin shows edits again
status: done
created: 2026-12-30
severity: moderate
area: plugins
release: 1.0.0
depends-on: [T0261]
issue: 547
---

## Goal

Since FerrisPad 0.9.11 (T0178) the first line on the MCP connection has to be the token.
The hooks that the Claude Code plugin 0.4.0 writes do not send it, and read the file
`mcp-port` as if it held only the port. So the preview of an edit and the reload after it
do nothing, and nobody is told.

## In scope

- The hooks the plugin writes reach FerrisPad again, for the preview and for the reload.
  Look first at going through `FerrisPad --mcp-server`, which knows the port and the token
  by itself.
- Hooks written by an older version of the plugin are replaced when the plugin's setup
  runs again, and the user's other hooks stay as they are.
- When FerrisPad is not running, the hook ends at once and does not disturb Claude Code.
- `FerrisPad --mcp-server` ends when its client closes its stdin (added in review).
- The preview of an edit with `replace_all` shows every replacement (added in review).
- The plugin writes only in projects where Claude Code is used, and git ignores what it
  writes (added in review).
- A project's `.gitignore` that is not UTF-8 stays as it is (a defect found in review).
- The plugin says which version of FerrisPad it needs.

## Out of scope

- New functions of the plugin.
- A change of the token or of the `mcp-port` file.

## How to test

### Regression test (red first)

The hook's command, as the plugin writes it, run against a FerrisPad on the private
display.

- Before: FerrisPad closes the connection and shows nothing. After: the preview is shown,
  and after the edit the tab has the new text.

### By hand

1. Install the new version, run the plugin's setup in a project, and start Claude Code
   there with FerrisPad open.
2. Let it change a file. Expect the preview, then the new text in the tab.

## Acceptance criteria

- [ ] Preview and reload work with the FerrisPad of this release, on Linux and macOS.
      (Linux: checked. macOS: only the tests that CI runs there.)
- [x] A second setup leaves one hook of each kind.
- [x] The regression test failed before the fix, for the bug's reason.
- [x] `scripts/gates.sh` green, zero warnings; CI green on every platform.

## Affected files

- `init.lua` and `plugin.toml` in `fedro86/ferrispad-claude-code-plugin`
- `src/app/mcp/` only if the bridge lacks something

## Notes

- Found by reading the plugin and the server's code; to be confirmed by the red test first.
- The change is a pull request in the plugin's own repository, and is released with a new
  signature. (Seen while working: the plugin is in no registry of FerrisPad, so it has no
  signature; it is installed by hand or from its address.)
- In 1.0.0 by the user's decision of 2026-12-30.
- Version 0.4.0 of the plugin says 0.5.0 in `init.lua` and 0.4.0 in `plugin.toml`: the new version
  has one number in both.

## What was done

### The cause

The ticket had it from reading; the red test corrected it. The hooks of 0.4.0 failed for
four reasons, each enough alone:

1. They read the whole of `mcp-port` as the port. It has two lines since T0178, so `nc`
   gets a port that is not a number and never connects. FerrisPad closes nothing: nobody
   calls.
2. They do not send the token.
3. **FerrisPad served one connection at a time.** Claude Code keeps the plugin's own MCP
   server (`FerrisPad --mcp-server`) connected for the whole session, so a hook waited for
   an answer until the session ended. This is as old as the MCP server.
4. They changed the texts: a line end was added to the old and to the new text, so the
   preview of an edit inside a line found nothing, and a path with a quote was not JSON.

On macOS they also looked in `~/.config`, and FerrisPad's folder there is
`~/Library/Application Support`. They needed `jq` and `nc`.

### FerrisPad

- **`FerrisPad --mcp-hook`** (`run_hook` in `src/app/mcp/mod.rs`): reads one event of
  Claude Code's hooks on stdin and sends the request for it, `preview_edit` before an
  `Edit`, `reload_file` after an `Edit` or a `Write`. It waits for the answer, because the
  preview reads the file and must do so before the edit; at most 2 s to connect and 2 s
  for the answer, as a FerrisPad with a dialog open does not answer. It never prints, and
  always exits with 0. `--mcp-server` alone was not enough: it passes on MCP requests, and
  to make one from the event the hook needed `jq` or the like.
- **Each connection has a thread of its own** (`accept_clients`), at most 16; one more is
  closed at once. The token is asked of each, as before. The threads wait in a read: no
  work when idle.
- **`--mcp-server` ends with its stdin.** It passes the end on to FerrisPad, writes the last
  answer, and exits.
- **`preview_edit` takes `replace_all`**, and then shows every replacement. The hook passes it.
- **`setup_mcp_config` also returns the path of this FerrisPad**, for the plugin's hooks, also
  when a file could not be written: then with the reason, for the log. An `.mcp.json` that a
  FerrisPad with the same file name wrote from another path, left by a crash or an update,
  is written again with the present path; any other existing file stays as it is.
- **It lists `.claude/settings.local.json` in `.gitignore`** as it lists `.mcp.json`, also
  where the user has an `.mcp.json`, which is then not listed, and when FerrisPad's MCP
  server did not start: the plugin writes its settings in that case too.
- **A `.gitignore` that cannot be read, or is not UTF-8, stays as it is.** It was replaced by the
  one line `.mcp.json`: a defect of its own, as old as `setup_mcp_config`.
- **`remove_mcp_config`** (new, for plugins) removes a project's `.mcp.json` only when it is
  exactly what this FerrisPad writes. It works in every project set up since the start.
- The Windows job of CI also runs the `mcp_hook` tests.

### The plugin, version 0.6.0

Pull request https://github.com/fedro86/ferrispad-claude-code-plugin/pull/1 (a draft).
Both files say 0.6.0: `init.lua` already said 0.5.0.

- **The hook** is `'<FerrisPad>' '--mcp-hook' 2>/dev/null || true`, with a timeout of 10 s. It
  always runs the FerrisPad that wrote it, by its full path. The event goes from stdin to
  FerrisPad: the shell never sees a path or a text of it. On Windows the program is started
  without a shell (`command` and `args`), as the shell there is Git Bash or PowerShell.
- **The settings file** is read as strict JSON, and the permission and the hooks go in with one
  write. Only hooks exactly as a version of the plugin wrote them are replaced; every other
  hook and setting stays, text for text. A second setup writes nothing. A file that is not
  JSON, or has the same key twice, is left alone, and the log says so.
- **Which projects.** A project is set up when FerrisPad starts in it or opens a file of it, if
  it has a `.claude` folder or a `CLAUDE.md`; and when the user chooses Plugins > Claude Code
  in it, before the terminal opens. In any other project nothing is written: no settings, no
  `.mcp.json`, no `.gitignore`. Version 0.4.0 wrote the settings file in the projects it
  opened, so those count as projects that use Claude Code. For a `claude` started outside FerrisPad in a new project, the
  menu is chosen there once.
- **The permission** is added only when `auto_approve_mcp` is on. It is off until the plugin's
  settings are saved once, whatever `plugin.toml` says; the README says so.
- **At the end** `.mcp.json` is removed from every project set up in that run, only when it is
  FerrisPad's own. After a crash it stays, and the next start in that project puts it right,
  if FerrisPad has the same file name.
- **The version it needs** is in the description, which the permission question and the
  Plugin Manager show, and in the README. FerrisPad does not enforce it: with an older one
  the plugin writes no hooks for edits, and says so in the log.

### How the hook finds FerrisPad

| Installed as | |
|---|---|
| `.deb`, raw binary, Nix, not in PATH | works: the full path is written |
| moved, updated to another path, removed | does nothing; right again after the next start in that project |
| macOS app | by design the same; started from the disk image, until that is ejected |
| Flatpak | the path is the one inside the sandbox: works for a Claude Code that runs there too, as the one in FerrisPad's terminal. For a Claude Code outside, the hook does nothing |
| Windows | written for it, not run there |

FerrisPad ships no AppImage.

## Checks

The test `plugin_hooks_show_an_edit_and_load_it` with the hooks of 0.4.0, on master:

```
assertion `left == right` failed: "plain.txt": previews shown before the edit
  left: 0
 right: 1
```

With the new hooks and `--mcp-hook`, but one connection at a time: the same failure, after
2.09 s, and `mcp_second_client_is_served_while_the_first_stays_connected` fails with `left: ""`,
`right: "{\"ok\":true}\n"`. With both changes, green.

The tests added in review, before their changes:

```
bridge_ends_with_its_stdin_after_the_answer: the bridge still runs 5 s after its stdin closed
```

and `plugin_hooks_show_an_edit_and_load_it` failed on the sixth file: the proposed text had
the first replacement only.

Three more, for the project's files:

```
plugin_mcp_setup_leaves_a_gitignore_it_cannot_read: assertion `left == right` failed
  left: [46, 109, 99, 112, 46, 106, 115, 111, 110, 10]
 right: [116, 97, 114, 103, 101, 116, 10, 99, 97, 102, 102, 232, 47, 10]
plugin_mcp_setup_keeps_its_files_out_of_git: assertion `left == right` failed: None
  left: ".mcp.json\n"
 right: ".mcp.json\n.claude/settings.local.json\n"
plugin_mcp_config_is_removed_from_every_project_set_up:
  assertion failed: remove(api_with_root(&root), &other)
```

And one for a FerrisPad whose MCP server did not start:

```
plugin_mcp_setup_without_a_server_still_ignores_the_settings: assertion `left == right` failed
  left: ""
 right: ".claude/settings.local.json\n"
```

`mcp_clients_past_the_limit_are_closed` fails without the limit, and
`mcp_hook_does_not_wait_for_a_silent_ferrispad` without the time limit of the answer.

- The UI test runs the commands from a copy of the settings file the plugin writes
  (`tests/fixtures/claude_code_plugin/settings.local.json`, made by its `init.lua`;
  `settings-0.4.0.json` is the published version's), in `sh`, next to a connected bridge.
  Six files: an edit of whole lines, one inside a line and one with
  `replace_all`; names and texts with spaces, quotes, `$(touch ran)`, backquotes, backslashes, a line end, accents, Arabic, an emoji.
  Nothing of it is run.
- **The event** is the one of Claude Code's documentation, read on 2026-12-31
  (code.claude.com/docs/en/hooks). No real Claude Code session was started.
- **The plugin itself**, in FerrisPad on the private display, in a project with the
  settings of 0.4.0 and hooks of a user: its hooks replaced, the others kept, then the
  preview and the new text by the hooks it wrote. Its `tests/setup_test.lua` passes.
- **Two projects in one run**, the plugin in FerrisPad on the private display, with a stand-in
  for `claude`. The one without Claude Code had no new file when it was opened. The menu set
  it up, and the stand-in found the hooks when it started. The one with a `.claude` folder and
  a Latin-1 `.gitignore` got the hooks, and its `.gitignore` stayed as it was. At exit both
  `.mcp.json` were gone.
- **With T0261** (PR #542), which is on `master` and merged here: all the tests, those of the
  hooks and of T0261 among them, and the plugin in FerrisPad with a stand-in for `claude`:
  the preview, then the new text in the tab.
- **Without FerrisPad** (debug build, 20 runs each: fastest, middle, slowest), exit 0 and no
  output every time:

| | ms |
|---|---|
| no `mcp-port` file | 18, 23, 27 |
| a file left by a crash | 19, 23, 27 |
| FerrisPad removed | 7, 8, 10 |

- With FerrisPad running, a hook took 22 to 97 ms in the test.
- `scripts/gates.sh`: 1641 tests passed, 0 failed, 12 ignored, zero warnings.

**Not checked:** a real Claude Code session, macOS and Windows by hand, a Flatpak.

## Known limits

- An edit of a notebook (`NotebookEdit`) has no preview, and an open notebook is not loaded
  again after it.
- A `Write` has no preview; the file is loaded again after it.
- An `.mcp.json` left by a crash stays until FerrisPad opens that project again, and then is
  put right only by a FerrisPad with the same file name.

## Approved (2027-01-01)

The user approved the PR and its merge. The check by hand with a real Claude
Code session was not reported, so the first criterion stays open: it is to be
done before the release.
