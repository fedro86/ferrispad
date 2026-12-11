---
id: T0168
title: Plugin file writes never reach the home folder's hidden files, FerrisPad's own files or the system's startup and program folders
status: done            # todo | review | done
created: 2026-12-10
severity: severe
area: security
release: 0.9.11
depends-on: [T0167]
issue: 342
---

## Goal

A plugin may write files only inside the project root (T0090; T0092 adds
no executables and no `.git`). The project root was too broad in two
common cases. A file opened with no project marker made its own folder the
root, so a file directly in the home folder made the whole home folder the
root. And the Init and Shutdown hooks took FerrisPad's working directory as
the root, which is normally the home folder when FerrisPad is started from
a desktop launcher. In both cases a plugin could write files anywhere in
the home folder, including files that run code outside the sandbox and
FerrisPad's own settings.

Command approvals read from `settings.json` were also applied without
checking them against the plugin's manifest.

Now plugins cannot write when the project folder is the home folder or
contains it. In any project they can never write to hidden files and
folders directly in the home folder, to FerrisPad's own settings and
plugins, or to the folders that hold per-user settings, launchers,
autostart entries and programs. Approvals read from `settings.json` apply
only to commands the manifest asks for.

## In scope

- **One rule at the one chokepoint.** `security::HomeWritePolicy`
  (`from_env`), `physical_path` and `home_write_refusal`, applied in
  `sandbox::resolve_for_write`, which every plugin write goes through
  (write, create, create_dir, rename on both sides, remove, and the files
  `setup_mcp_config` writes). Paths are canonicalized and the rule fails
  closed:
  - no write when the home folder is unknown, or when the root is the home
    folder or contains it;
  - never under FerrisPad's config and data folders, the platform's
    config, data and executable folders (such as `~/.local/bin`,
    `~/.local/share/applications`, and `~/.config/systemd`), Windows
    `AppData` (which holds the Startup folder) or macOS `~/Library`
    (LaunchAgents);
  - never a hidden entry directly in the home folder (`~/.bashrc`,
    `~/.config`, `~/.ssh`, …), whatever the root;
  - when such an entry, or a direct child of a protected folder (and the
    entries of its `autostart` and `systemd/user` folders), is a symbolic
    link, its physical target is protected too, so dotfiles kept in
    another folder and linked into place stay protected;
  - removing or moving a folder that holds a protected folder, or the home
    folder, is refused (`modify_takes_protected`);
  - paths compare by components, without case on Windows and macOS
    (`path_starts_with`).
- The policy is built on an `EditorApi`'s first write and cached, not
  rebuilt for every write. `EditorApi::write_policy` lets tests use a fake
  home.
- **Hook roots.** `hook_project_root(cwd)` and
  `find_marked_project_root(start)`: the Init and Shutdown hooks (startup,
  reload, quit) get a root only from a real project found from the working
  directory, never the bare working directory. The unused
  `mcp::cwd_as_string` is removed.
- **Approvals within the manifest.** `approvals_within_manifest(saved,
  requested)` keeps only the commands the manifest asks for. It is applied
  in `PluginManager::apply_saved_approvals` (keyed by plugin folder, T0167)
  and in `reload_all`, so a reload keeps approvals only for commands the
  manifest still asks for.

## Out of scope

- Reads. Plugins can still read inside the root.
- Writes inside a real project folder: the project stays the plugin's
  workspace, as before (T0090, T0092).

## How to test

### Regression tests

```bash
scripts/gates.sh            # fmt, clippy -D warnings, cargo test on a private Xvfb
```

Each of these failed before its fix, for the defect's reason, and passes
now:

- `plugins::api::tests::a_file_in_home_does_not_open_home_to_plugin_writes`
  (a fake home in a temp folder; the root comes from `find_project_root`
  for a file in it)
- `plugins::tests::saved_approvals_never_exceed_the_manifest`
- `plugins::tests::saved_approvals_by_dir_never_exceed_the_manifest`
- `plugins::tests::reload_keeps_approvals_only_within_the_manifest`
- `plugins::security::tests::hooks_get_a_root_only_from_a_real_project`
- `plugins::security::tests::symlinked_dotfiles_stay_protected`
- `plugins::security::tests::stow_links_inside_config_stay_protected`

`plugins::security::tests::home_write_rule` covers each branch of the pure
rule.

## Acceptance criteria

- [x] No plugin write when the root is the home folder or contains it.
- [x] No plugin write to a hidden entry of the home folder, FerrisPad's own
      files, or the protected per-user folders, in any project.
- [x] The Init and Shutdown hooks get a root only from a real project.
- [x] Approvals from `settings.json` and across a reload never exceed the
      manifest.
- [x] Each regression test failed before its fix.
- [x] `scripts/gates.sh` is green.

## Affected files

- `src/app/plugins/security.rs`: `HomeWritePolicy`, `home_write_refusal`,
  `physical_path`, `path_starts_with`, `hook_project_root`,
  `find_marked_project_root`, tests.
- `src/app/plugins/api/sandbox.rs`: `resolve_for_write` applies the rule.
- `src/app/plugins/api/mod.rs`, `src/app/plugins/api/filesystem.rs`,
  `src/app/plugins/api/editor.rs`: the cached policy, the write paths,
  `setup_mcp_config`'s files.
- `src/app/plugins/mod.rs`: `approvals_within_manifest`,
  `apply_saved_approvals`, `reload_all`, the hook root.
- `src/app/state.rs`: the hook root at startup and quit.
- `src/app/mcp/mod.rs`: `cwd_as_string` removed.

## Behaviour changes

- Plugins cannot write files when the project folder is your home folder,
  for example for a file opened directly in it. A plugin's start-up and
  shutdown code can write only when FerrisPad is started inside a project
  folder (one with `.git`, `Cargo.toml`, `package.json`, `pyproject.toml`,
  `setup.py` or `.ferrispad`).
- When plugins are reloaded, a plugin keeps its approvals only for
  commands its manifest still asks for.

## Review

Reviewed privately before disclosure by the project's reviewer session;
the integration with the other fixes was reviewed and gated as one branch.
Three rounds: round 1 asked that dotfiles linked into the home folder stay
protected, round 2 extended that one level deeper inside the config
folder, round 3 approved. Mutation check: with the rule disabled, the
home-folder test fails again. The integration review also checked that
restoring approvals on reload without the manifest check is caught.

## User verification

2026-12-11: verified by the user privately, before disclosure, on the build with all twelve 0.9.11 security fixes applied together:
with the home folder as the project, every plugin write is refused in the
start-up, open and shutdown hooks; in a project inside the home folder the
plugin writes its own files, while symlinked dotfiles and `../` paths are
refused; an approval in `settings.json` beyond the manifest is not applied.

## Notes

- Fixed privately and disclosed with 0.9.11.
- Affects 0.9.10 and earlier, on every platform.
