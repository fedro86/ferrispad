---
id: T0190
title: Land the five Dependabot updates of 2026-12-03 as one reviewed change
status: done
created: 2026-12-11
severity: ~
area: process
release: 0.9.12
depends-on: []
issue: 388
---

## Goal

Five Dependabot PRs opened on 2026-12-03 are waiting:

| PR | Crate | From → to |
|---|---|---|
| #320 | `flate2` | 1.1.9 → 1.1.11 |
| #321 | `ureq` | 3.4.2 → 3.5.2 |
| #322 | `libc` | 0.2.182 → 0.2.191 |
| #323 | `plist` | 1.8.0 → 1.10.0 |
| #324 | `base64` | 0.22.1 → 0.23.1 (`Cargo.toml` too) |

#320–#323 fail CI for one reason only. `tests/third_party_notices.rs`
(`notices_cover_every_crate_in_cargo_lock`) finds crate versions in
`Cargo.lock` that `THIRD-PARTY-NOTICES.md` does not list, and Dependabot
cannot run `scripts/gen-notices.sh`. The other 884 tests pass. #324 is
green: `base64 0.23.1` was already in the lock through another crate.
Merged one by one, each PR would need its own notices regeneration, and
each would conflict with the next. This ticket lands them as one reviewed
change, as T0076 did for #144–#148.

## In scope

- Apply the five changes on one branch, as one commit: `git cherry-pick -n`
  of each Dependabot commit, or `cargo update -p <crate> --precise <ver>`
  plus `base64 = "0.23"` in `Cargo.toml`.
- Adapt the code if `base64 0.23` or `ureq 3.5` changed an API that
  FerrisPad uses. #324 is green, so `base64` probably needs nothing.
  `ureq` carries the update checks and plugin downloads, so read its
  changelog for TLS, redirect or timeout changes.
- Regenerate `THIRD-PARTY-NOTICES.md` with `scripts/gen-notices.sh`, on
  the host or via `flatpak-spawn --host`.
- Supply-chain review, written in the ticket as in T0076:
  - every `[[package]]` source is crates.io;
  - the new checksums match `index.crates.io`, and none is yanked;
  - list the transitive crates added or removed;
  - read any new or changed `build.rs`.
- After the merge, close #320–#324 with a comment that points to this
  ticket's PR.

## Out of scope

- Other dependency updates not proposed by those five PRs.
- Changing Dependabot's configuration, for example grouping its PRs:
  possible as a later ticket.
- A release.

## How to test

```bash
scripts/gates.sh            # fmt, clippy -D warnings, all tests on a private Xvfb
```

- Before the change (on any of #320–#323): `notices_cover_every_crate_in_cargo_lock`
  fails, naming the bumped crates.
- After: it passes, and so does everything else.

```bash
grep -E '^name = "(flate2|ureq|libc|plist|base64)"' -A1 Cargo.lock
```

- Expect the versions in the Goal table. `base64` may still list 0.22.1
  as well, if another crate needs it.

The CI must be green on all four platforms (Linux x64 and arm64, macOS,
Windows): `libc` and `plist` (macOS) are platform code.

## Acceptance criteria

- [x] `Cargo.lock` resolves the five versions of the Goal table.
- [x] `THIRD-PARTY-NOTICES.md` regenerated; the notices test passes.
- [x] Supply-chain review recorded in the ticket: sources, checksums, new
      transitive crates, build scripts.
- [ ] The gates and CI are green on every platform.
- [ ] #320–#324 are closed with a pointer to this ticket's PR, after the merge.

## Affected files

- `Cargo.toml`: `base64 = "0.23"`, without the `simd-unsafe` default
  feature (see *What was done*).
- `Cargo.lock`: the resolved versions.
- `THIRD-PARTY-NOTICES.md`: regenerated.
- Source files only if an API changed (probably none).

## User verification

- 2026-12-11: the user read the PR #389 page and approved it
  ("ok 389"). The ticket moves to `3-done/`.

## Notes

- Origin: Dependabot PRs #320–#324, 2026-12-03. Found by the user on
  2026-12-11.
- Precedent: T0076 (#144–#148).

## What was done (2026-12-11)

### The change

- Branch `ticket/T0190` from `master` 09796df. The five Dependabot
  commits were applied with `git cherry-pick -n`, in PR order (#320
  `b377037`, #321 `17e72b9`, #322 `919e2e2`, #323 `bedca46`, #324
  `6664e22`). `Cargo.lock` merged without a conflict.
- `Cargo.toml`: `base64 = { version = "0.23", default-features = false,
  features = ["std"] }`, one step beyond #324's `base64 = "0.23"`.
  `base64 0.23.0` added SIMD engines behind a new default feature,
  `simd-unsafe`. FerrisPad decodes the update and plugin signatures with
  the scalar `general_purpose::STANDARD` engine only, and `ureq` and
  `ureq-proto` already take `base64 0.23.1` with
  `default-features = false, features = ["std"]`. With #324's plain
  `"0.23"`, feature unification would have compiled that unsafe SIMD code
  into the whole tree for nothing. `Cargo.lock` is the same either way.
  This is the implementer's call; the reviewer or the user may drop it and
  keep #324's line as it was.
- `THIRD-PARTY-NOTICES.md` regenerated with `scripts/gen-notices.sh`
  (224 components). The diff is only the version bumps listed below, plus
  `zlib-rs 0.6.9` under the crates that `Cargo.lock` lists but no target
  compiles.
- No source change. The two `base64` call sites
  (`services/updater.rs`, `services/plugin_verify.rs`) use
  `Engine::decode` with `general_purpose::STANDARD`, unchanged in 0.23
  (0.23 changes only the text of `DecodeError::InvalidLastSymbol`).
  `ureq`: FerrisPad uses `ureq::get`, `.config()` (`https_only`,
  `http_status_as_error`, `timeout_global`, `max_response_header_size`),
  `body_mut().with_config().limit(..).read_to_vec()` and
  `into_body().into_reader()`, all unchanged. The changelog entries from
  3.4.3 to 3.5.2 that touch this path: TLS dependencies updated for
  security fixes (3.4.3); the TLS handshake bounded by the connect/global
  timeout (3.5.0); body limits applied after decoding, and a body of
  exactly the limit accepted (3.5.2). FerrisPad enables no decoding
  feature (`features = ["rustls"]` only), so the limits mean what they
  meant.

### The red run (before)

Dependabot's #320 on CI (run 48762312988, job `fmt + clippy + test`):
everything passes but one test.

```
thread 'notices_cover_every_crate_in_cargo_lock' panicked at tests/third_party_notices.rs:70:5:
crates in Cargo.lock with no entry in THIRD-PARTY-NOTICES.md (run scripts/gen-notices.sh): ["flate2 1.1.11", "miniz_oxide 0.9.1", "zlib-rs 0.6.9"]
test result: FAILED. 4 passed; 1 failed
```

### Supply-chain review

- **Sources.** All 231 `[[package]]` entries with a `source` in the
  resulting `Cargo.lock` are `registry+https://github.com/rust-lang/crates.io-index`.
  No git, path or other registry.
- **Versions moved** (direct ones in bold):

  | Crate | From → to | Pulled by |
  |---|---|---|
  | **`flate2`** | 1.1.9 → 1.1.11 | FerrisPad, syntect |
  | `miniz_oxide` | 0.8.9 → 0.9.1 | flate2 |
  | **`ureq`** | 3.4.2 → 3.5.2 | FerrisPad |
  | `ureq-proto` | 0.6.5 → 0.7.1 | ureq |
  | `webpki-roots` | 1.0.9 → 1.0.12 | ureq (the bundled root certificates) |
  | **`libc`** | 0.2.182 → 0.2.191 | FerrisPad and about 20 crates |
  | **`plist`** | 1.8.0 → 1.10.0 | FerrisPad, syntect |
  | `quick-xml` | 0.38.4 → 0.41.0 | plist |
  | **`base64`** | 0.22.1 → 0.23.1 (FerrisPad's own) | FerrisPad; 0.22.1 stays for plist |

- **Checksums**, each compared with its `https://index.crates.io` entry: all
  match, none yanked. `flate2 1.1.11` `626d4928…`, `miniz_oxide 0.9.1`
  `b63fbc4a…`, `ureq 3.5.2` `3ac5cecf…`, `ureq-proto 0.7.1` `622dce33…`,
  `webpki-roots 1.0.12` `7265c930…`, `libc 0.2.191` `65cd87c9…`,
  `plist 1.10.0` `7da1d65d…`, `quick-xml 0.41.0` `e660451e…`,
  `base64 0.23.1` `ac07cdec…`, `zlib-rs 0.6.9` `aa769189…`.
  `cargo fetch --locked` downloaded and verified the new crates.
- **Transitive crates added:** `zlib-rs 0.6.9` (trifectatechfoundation),
  in `Cargo.lock` only. `flate2 1.1.11`'s default feature
  `runtime_detection` names it as a weak dependency (`"zlib-rs?/std"`), so
  Cargo records it, but nothing enables `dep:zlib-rs`:
  `cargo tree --locked --target all -i zlib-rs` prints nothing, and it is
  never compiled. **Removed:** none.
- **Build scripts.** Of the ten crates above only `libc` has one. Its
  `build.rs` changed between 0.2.182 and 0.2.191: the cfg list became an
  enum with documented entries (musl, glibc time bits, emscripten,
  esp-idf). It still reads only `CARGO_CFG_*`/`RUST_LIBC_*` environment
  variables and runs `rustc --version`, as before (`emcc -dumpversion`
  only for an emscripten target, `freebsd-version` only on libc's own CI). No network,
  no file written. All the others declare `build = false`.
- **Security fixes carried:** `plist 1.10.0` updates `quick-xml` to 0.41.0
  "to fix RUSTSEC-2026-0194" (plist's changelog). `ureq 3.4.3` updates its
  TLS dependencies for security fixes (ureq's changelog).
- **MSRV:** the highest `rust-version` among the moved crates is
  `plist 1.10.0`'s 1.88, the floor the tree already had (T0076's note:
  `time 0.3.47`, `sha2 0.11.1`). Nothing new.
