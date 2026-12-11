---
id: T0174
title: An official plugin shows as Verified only while its files still match the signed release
status: done            # todo | review | done
created: 2026-12-10
severity: minor
area: security
release: 0.9.11
depends-on: [T0173]
issue: 348
---

## Goal

The Plugin Manager's Installed tab showed "✓ Verified" for a plugin whose
`.source` file said `tier = "official"`. `.source` is a plain file in the
plugin's own folder (`plugin_registry::determine_plugin_tier`), and nothing
checked it. The official install writes it after verifying the signature,
but no check ran again, at load or when the tab was shown. So a plugin
folder copied by hand could show "✓ Verified", and an official plugin
whose files were later changed kept it.

The tier grants nothing else: the badge, and which registry the update
check asks. On its own this was a trust-display problem; with plugin
writes reaching the home folder (T0168) it was more serious.

Now a plugin shows as Verified only while its files still match the signed
official release. Official plugins installed by earlier versions are
checked once against the signed registry when the Plugin Manager opens.

## In scope

- **The proof, stored at install.** `PluginSource.proof:
  Option<OfficialProof>` (registry path, the checksums of `init.lua` and
  `plugin.toml`, the signature), with `serde(default)` so old `.source`
  files still parse. A verified official install (`install_plugin`, status
  `Verified`) records it; an unsigned official install records none.
- **Checked on display.** `tier_of_plugin_dir` shows Official only when
  the proof verifies again (`verify_plugin` with the built-in key) against
  `init.lua` and `plugin.toml` on disk. Anything else is Manual ("⚠
  Unverified"): fail closed. `tier_with_proof` takes the check as a
  parameter, because the tests have no signing key.
- **Migration for earlier installs.**
  `plugin_registry::migrate_official_proofs(registry)` and
  `migrate_proof_with(dir, entry, verified)`: only an Official `.source`
  with no proof and the registry entry's version is touched. The files on
  disk must verify against the entry's checksums and signature
  (`verify_plugin`, built-in key); then the proof is written. Otherwise the
  plugin stays Manual.
- `show_plugin_manager_dialog` fetches the cached signed registry once,
  runs the migration, then reads the tiers. The Official tab uses the same
  fetch, so there is no extra network.
- The tier keeps being looked up by the plugin's folder (T0171).

## Out of scope

- Signing community plugins.

## How to test

### Regression tests

```bash
scripts/gates.sh            # fmt, clippy -D warnings, cargo test on a private Xvfb
```

- `plugin_registry::tests::a_hand_written_source_file_is_not_official`:
  failed before the fix (a hand-written `.source` made the plugin
  Official); passes now.
- `plugin_registry::tests::migration_proves_genuine_old_official_installs`:
  failed before the migration existed; now a genuine old install becomes
  Official, and a changed file or another version stays Manual.
- `plugin_registry::tests::official_needs_a_proof_that_still_matches`: with
  a fake checksum verifier, the right files pass and a changed `init.lua`
  fails.

## Acceptance criteria

- [x] "✓ Verified" needs a stored proof that still verifies against the
      files on disk.
- [x] Genuine official installs from earlier versions keep "✓ Verified"
      after the Plugin Manager opens with the registry reachable or cached.
- [x] Each regression test failed before its fix.
- [x] `scripts/gates.sh` is green.

## Affected files

- `src/app/services/plugin_registry.rs`: `OfficialProof`,
  `tier_of_plugin_dir`, `tier_with_proof`, `migrate_official_proofs`,
  `migrate_proof_with`, the install, tests.
- `src/ui/dialogs/plugin_manager.rs`: one registry fetch, the migration
  before the tiers are read.

## Behaviour changes

- Official plugins are re-verified against the signed registry when the
  Plugin Manager opens. An official plugin whose files were changed, or
  one installed without a signature, shows "⚠ Unverified".
- Offline, with no cached registry, official plugins installed before
  0.9.11 show "⚠ Unverified" until the registry can be reached.

## Review

Reviewed privately before disclosure by the project's reviewer session;
the integration with the other fixes was reviewed and gated as one branch.
Round 1 approved the check and raised the release impact on earlier
installs; the user chose the automatic migration. Round 2 approved it: the
proof the migration writes is exactly what `tier_of_plugin_dir` verifies
later. The production check with the real key is not unit-tested, because
the tests have no signing key. An unreadable `.source` fails closed to
Manual.

## User verification

2026-12-11: verified by the user privately on the build with all twelve 0.9.11 security fixes applied together:
an "official" source file written by hand, and one whose proof has a wrong
signature, both show "⚠ Unverified", and opening the Plugin Manager adds
no proof to them.

## Notes

- Fixed privately and disclosed with 0.9.11.
