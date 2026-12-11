---
id: T0169
title: The community install review checks the plugin's code, and the install writes exactly the files that were reviewed
status: done            # todo | review | done
created: 2026-12-10
severity: moderate
area: security
release: 0.9.11
depends-on: [T0168]
issue: 343
---

## Goal

Before installing a community plugin, or one from a GitHub link, FerrisPad
shows a review (`ui/dialogs/community_install.rs`). Two of its notices are
about the plugin's code: "⚠ This plugin monitors every keystroke
(on_text_changed) …", and the advisory "Scan warnings:" from
`scan_lua_source`. Both review paths computed them from `plugin.toml`, not
from `init.lua`. The manifest holds no code, so these notices never
appeared, and a plugin that reads every keystroke was installed after a
review that said nothing about it. A comment in `install_community_plugin`
described a check that did not happen.

Now the review fetches and checks the plugin's code, and the install writes
exactly the files that were reviewed, with no second download.

## In scope

- `plugin_registry::fetch_community_init_lua(repo, ref)`: the same size cap
  as the install.
- Both review paths (a GitHub URL and a community list entry) fetch
  `plugin.toml` **and** `init.lua` before the review.
  `plugin_manager::review_code_findings(plugin_toml, init_lua)` takes the
  keystroke hook and the scan from the code.
- `install_community_plugin(…, plugin_toml, init_lua, …)` no longer
  downloads `init.lua`. `write_plugin_files` verifies the checksums, then
  writes the given bytes, and writes nothing when a checksum fails. So the
  code cannot change between the review and the install.
- A failed `init.lua` fetch is handled the same in both paths: one error,
  before any scan, review or write.
- The comment in `install_community_plugin` is now true.

## Out of scope

- Making the scan a gate. It stays advisory, as `scan_lua_source`
  documents.
- How the review draws its fields (T0170).
- The README stays a separate, advisory fetch (data, never run).

## How to test

### Regression tests

```bash
scripts/gates.sh            # fmt, clippy -D warnings, cargo test on a private Xvfb
```

- `plugin_manager::tests::review_findings_come_from_the_code`: a clean
  `plugin.toml` and an `init.lua` that defines `on_text_changed` and calls
  `loadstring`. Before the fix it failed: the keystroke-hook warning was
  not shown for `init.lua`'s `on_text_changed`. Now both notices are
  reported.
- `plugin_registry::tests::install_writes_the_reviewed_files`: a guard. It
  could not be red on the old code without the network, because the old
  install downloaded `init.lua` itself; the property follows from the new
  signature. With the checksum check disabled, it fails.

### Manual check (needs the network)

In a throwaway config (`XDG_CONFIG_HOME` in a fresh temp folder), open
Plugin Manager and install from the GitHub URL of a plugin whose
`init.lua` defines `on_text_changed`. Expect the review to show the
keystroke notice, and the scan warnings if the code has any.

## Acceptance criteria

- [x] Both review paths report the keystroke hook and the scan from
      `init.lua`.
- [x] The installed `init.lua` is byte-identical to the one the review
      scanned.
- [x] Each regression test failed before its fix (the install guard by
      mutation, as above).
- [x] `scripts/gates.sh` is green.

## Affected files

- `src/ui/dialogs/plugin_manager.rs`: both review paths,
  `review_code_findings`, the test.
- `src/app/services/plugin_registry.rs`: `fetch_community_init_lua`; the
  install writes the fetched content.

## Behaviour changes

- The review downloads the plugin's code before it opens, so a failed
  download stops before the review.

## Review

Reviewed privately before disclosure by the project's reviewer session;
the integration with the other fixes was reviewed and gated as one branch.
Approved in one round. Mutation probe: with the checksum check disabled,
`install_writes_the_reviewed_files` fails, so the guard holds.

## User verification

Not verified by the user in the app: the install review only opens after
downloading a plugin from a public GitHub repository, and the user chose on
2026-12-11 not to set one up before release. This ticket rests on the
review, on the regression tests listed above, and on the user's
verification of the neighbouring install-review fix (T0170) offline.

## Notes

- Fixed privately and disclosed with 0.9.11.
- A partial write can leave a half-installed folder; that is older than
  this ticket and unchanged here.
