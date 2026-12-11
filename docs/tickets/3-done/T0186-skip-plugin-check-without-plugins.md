---
id: T0186
title: The startup plugin update check is skipped when no plugin is installed
status: done            # todo | review | done
created: 2026-12-11
severity: minor
area: robustness
release: 0.9.12
depends-on: [T0183]
issue: 378
---

## Goal

With plugins enabled (the default), FerrisPad downloads `plugins.json` and
`community-plugins.json` from raw.githubusercontent.com at startup, at most
once a day. It does so even when no plugin is installed, so the check can
never find an update: the request is useless. It happens in every package,
the Microsoft Store and the Flatpak included. PHILOSOPHY.md allows a check
at startup, but a request with nothing to check goes against its "no
anonymous pings" spirit. The T0183 network inventory found this.

## In scope

- At startup (`src/main.rs`, the "Background plugin update check" block),
  send `Message::CheckPluginUpdates` only when at least one plugin is
  installed, on top of today's conditions (plugins enabled, the setting
  on, 24 h passed).
- Put the decision in a pure function, so a unit test can call it: for
  example `should_check_plugin_updates` with the installed-plugin count, or
  a new helper. The count must come from what the loader already found,
  without a second scan of the plugin folder.
- Keep `last_plugin_update_check` as it is when the check is skipped, so the
  first plugin installed is checked at the next start.
- `PRIVACY.md` and `docs/guides/RELEASE_PROCESS.md` §8: say that the daily
  check runs only when at least one plugin is installed.
- A CHANGELOG line under the next release's Changed section.

## Out of scope

- The Plugin Manager's own registry fetches when the user opens it. They
  stay as they are.
- The app update check (T0158 already gates it per package).
- Any setting change or new UI.

## How to test

### Regression test

```bash
nix develop -c cargo test plugin_update_check_needs_an_installed_plugin
```

- Before: a test of the decision with 0 installed plugins, plugins enabled,
  the setting on and 24 h passed expects "no check". It fails, because
  today the check runs.
- After: it passes. With 1 plugin installed, the check still runs. The full
  suite stays green.

### Manual check

The check logs one line on stderr when it ends:
`[plugin-update-checker] All plugins are up to date` (or `… Error: …`
offline). Plugins and "Auto-check plugin updates" are on by default.

1. `export XDG_CONFIG_HOME=$(mktemp -d) XDG_DATA_HOME=$(mktemp -d)`, then
   `nix develop -c cargo run 2>&1 | grep --line-buffered plugin-update-checker`.
   Wait ten seconds, then close FerrisPad.
   - On the branch: no line. No plugin is installed, so no request.
   - On `master`: one line, because the check ran.
2. Install one plugin by copying a fixture:
   `mkdir -p $XDG_CONFIG_HOME/ferrispad/plugins && cp -r docs/pr/scenarios/plugins/tree-demo $XDG_CONFIG_HOME/ferrispad/plugins/`.
   Run the command from step 1 again.
   - On the branch: one line. The check runs with a plugin installed, even
     if the plugin is refused or awaits approval. Step 1 left the
     timestamp alone, so the 24 h limit does not hold it back.

## What was done

- `startup_plugin_check_due(plugins_enabled, auto_check,
  installed_plugins, last_check)` in `plugin_update_checker.rs`: the whole
  startup decision as a pure function. It is today's three conditions plus
  `installed_plugins > 0`.
- `PluginManager::installed_count()`: the plugin folders the startup load
  found, loaded (enabled or disabled) plus refused. It comes from the load
  that already ran, with no second scan. A refused plugin counts, because
  an update may be what fixes it. If the Lua runtime failed to start,
  nothing loads and the count is 0: no check, the same as no plugins.
- `src/main.rs` sends `CheckPluginUpdates` only when
  `startup_plugin_check_due` says so. A skipped check never reaches
  `handle_updates_checked`, so `last_plugin_update_check` stays as it was.
- `PRIVACY.md` (the plugin update check), `RELEASE_PROCESS.md` §8 (what a
  Store install connects to) and a `CHANGELOG.md` `[Unreleased]` →
  Changed line say the check runs only with a plugin installed.

### Verification

- Red first. With the condition not yet added (the `installed_plugins`
  parameter unused), `plugin_update_check_needs_an_installed_plugin`
  failed with `no plugin installed: no registry request`. Log:
  `~/Code/personal/ferrispad-wt/T0186.saved/red-test.log`.
- Green: that test, `installed_count_counts_loaded_disabled_and_refused_plugins`
  and the three existing `should_check_plugin_updates` tests pass
  (`green-test.log`, same folder).
- The manual check above makes a real request to GitHub on `master`, so
  it was not run through `shoot.sh`, whose runs make no network requests.
  It is for the user.

## Acceptance criteria

- [x] The red test failed before the change and passes after.
- [x] With no plugin installed, no plugin registry request happens at
      startup. With one installed, the daily check runs as before. This
      is checked by the unit tests; the manual check is for the user.
- [x] PRIVACY.md, RELEASE_PROCESS.md and the CHANGELOG say so.
- [x] `scripts/gates.sh` green.

## Affected files

- `src/main.rs` (the startup block)
- `src/app/services/plugin_update_checker.rs`
- `src/app/plugins/mod.rs` (`installed_count`)
- `PRIVACY.md`, `docs/guides/RELEASE_PROCESS.md`, `CHANGELOG.md`

## User verification

2026-12-11: the user verified PR #379 at `6b83006` ("ok 379"). The
reviewer (f5) approved the same head: gates 1080 passed, three mutants
killed, CI 4/4.

## Notes

- The user asked for this ticket on 2026-12-11, after the T0183 inventory
  (#375).
- It depends on T0183 because it edits PRIVACY.md, which T0183 adds.
