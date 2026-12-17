---
id: T0217
title: Land Dependabot's thiserror, serde_json, sha2 and getrandom updates of 2026-12-16 as one reviewed change
status: review
created: 2026-12-17
severity: ~
area: process
release: 1.0.0
depends-on: []
issue: 442
---

## Goal

Dependabot opened five PRs on 2026-12-16. This ticket lands four of
them. The fifth, `mlua` (#435), changes the plugin runtime, so it is
T0218.

| PR | Crate | From → to | CI today |
|---|---|---|---|
| #432 | `thiserror` | 2.0.18 → 2.0.21 | notices test only |
| #433 | `serde_json` | 1.0.154 → 1.0.157 | notices test only |
| #436 | `sha2` | 0.11.1 → 0.11.3 | notices test only |
| #434 | `getrandom` | 0.2.16 → 0.4.1 (`Cargo.toml` too) | does not build |

- **#432, #433, #436** fail for one reason only:
  `tests/third_party_notices.rs` (`notices_cover_every_crate_in_cargo_lock`)
  finds versions that `THIRD-PARTY-NOTICES.md` does not list, and
  Dependabot cannot run `scripts/gen-notices.sh`. T0190 had the same
  situation.
- **#434 does not build.** `getrandom` 0.3 renamed `getrandom::getrandom`
  to `getrandom::fill`. FerrisPad calls it once:
  `src/app/mcp/mod.rs:100`, `new_token()`, which makes the MCP server's
  launch token (32 random bytes from the OS).

## In scope

- Apply the four updates on one branch, as one commit:
  - `cargo update -p thiserror -p serde_json -p sha2` at the versions
    above;
  - `getrandom = "0.4"` in `Cargo.toml`.
- **`new_token()`** calls `getrandom::fill`. It keeps failing closed: no
  token means no server, as today.
- **Check what else uses `getrandom`.** It may still be in the lock at
  0.2 or 0.3 through other crates (`rand`, `tempfile`, `ring`…). List
  the versions after the change, and do not force them.
- **Regenerate `THIRD-PARTY-NOTICES.md`** with `scripts/gen-notices.sh`.
  `getrandom` 0.4's license and its new dependencies must be listed.
- **Supply-chain review**, written in the ticket as T0076 and T0190 did:
  - every `[[package]]` source is crates.io;
  - the checksums match `index.crates.io`, and none is yanked;
  - list the transitive crates added or removed;
  - read any new or changed `build.rs`;
  - read `getrandom` 0.4's changelog for the OS sources it uses on
    Linux, macOS and Windows, and for any change of fallback (an RNG
    that is not the OS's would be a security regression for the
    token).
- After the merge, close #432, #433, #434 and #436 with a comment that
  points to this ticket's PR.

## Out of scope

- `mlua` (#435): T0218.
- Dependabot's configuration (grouping): a separate ticket if wanted.
- A release.

## How to test

```bash
scripts/gates.sh            # fmt, clippy -D warnings, all tests on a private Xvfb
```

- Before (on #432, #433 or #436): `notices_cover_every_crate_in_cargo_lock`
  fails, naming the bumped crates. On #434 the build fails with E0425 at
  `src/app/mcp/mod.rs:100`.
- After: the gates are green, and so is CI on all platforms (Linux x64
  and arm64, macOS, Windows): `getrandom` is OS code.
- The MCP token tests stay green: `cargo test --lib mcp`. If none checks
  that two tokens differ and are 64 hex digits, add one.

```bash
grep -E '^name = "(thiserror|serde_json|sha2|getrandom)"' -A1 Cargo.lock
```

## Acceptance criteria

- [x] The four crates are at the versions in the Goal table, and
      `new_token()` uses `getrandom::fill`.
- [x] `THIRD-PARTY-NOTICES.md` is regenerated, and the notices tests are
      green.
- [x] The supply-chain review is written here, including the OS source
      of `getrandom` 0.4 on each platform.
- [ ] CI is green on all platforms; the four Dependabot PRs are closed
      with a pointer.

## Affected files

- `Cargo.toml`, `Cargo.lock`, `THIRD-PARTY-NOTICES.md`.
- `src/app/mcp/mod.rs`: `new_token()`.

## What was done

Branch `ticket/T0217`, from `master` 19a07f5. Issue #442.

- `Cargo.toml`: `getrandom = "0.4"`. Its comment now says why 0.4:
  `tempfile` (a dev-dependency) already locks it, and `ring` (rustls)
  still brings 0.2.
- `Cargo.lock`: `cargo update -p thiserror@2.0.18 --precise 2.0.21`, then
  the same for `serde_json` 1.0.157 and `sha2@0.11.1` 0.11.3. `getrandom`
  resolves to 0.4.1, the version #434 proposed. That is also the copy
  `tempfile` already had, so the lock still has one 0.4 copy.
- `src/app/mcp/mod.rs`, `new_token()`: `getrandom::getrandom` becomes
  `getrandom::fill`. The rest of the function is unchanged. An error is
  still `None`, and then `start_tcp_server` does not start: no token, no
  server.
- `THIRD-PARTY-NOTICES.md`: regenerated with `scripts/gen-notices.sh`
  (224 components). Only versions change. `getrandom` 0.4.1 was already
  listed, with the license `MIT OR Apache-2.0`, because the lock already
  had it.
- The token test already existed: `mcp_tokens_are_random_and_long` checks
  64 hex digits and two different tokens. No test was added.

### Before the change

The outputs are saved in `~/Code/personal/ferrispad-wt/T0217.saved/`.

- `red-build.txt`: `Cargo.toml` and `Cargo.lock` updated, `new_token()`
  not yet changed. This is #434's state:
  ```
  error[E0425]: cannot find function `getrandom` in crate `getrandom`
     --> src/app/mcp/mod.rs:100:16
  ```
- `red-notices.txt`: the code fixed, the notices not regenerated. This is
  #432, #433 and #436's state:
  ```
  test notices_cover_every_crate_in_cargo_lock ... FAILED
  crates in Cargo.lock with no entry in THIRD-PARTY-NOTICES.md (run scripts/gen-notices.sh):
  ["serde_json 1.0.157", "sha2 0.11.3", "thiserror 2.0.21", "thiserror-impl 2.0.21"]
  ```

### Supply-chain review

- **Sources.** All 231 `[[package]]` entries with a `source` are
  `registry+https://github.com/rust-lang/crates.io-index`. There is no
  git, path or other registry source.
- **Versions moved.** The direct dependencies are in bold.

  | Crate | From → to | Pulled by |
  |---|---|---|
  | **`thiserror`** | 2.0.18 → 2.0.21 | FerrisPad and others; 1.0.69 stays for other crates |
  | `thiserror-impl` | 2.0.18 → 2.0.21 | thiserror |
  | **`serde_json`** | 1.0.154 → 1.0.157 | FerrisPad |
  | **`sha2`** | 0.11.1 → 0.11.3 | FerrisPad; 0.10.9 stays for other crates |
  | **`getrandom`** | 0.2.16 → 0.4.1 (FerrisPad's own) | FerrisPad, tempfile (dev); 0.2.16 stays for `ring` |

- **Added or removed crates: none.** The lock has the same 232 packages.
  Only two edges move:
  - FerrisPad now uses `getrandom` 0.4.1, which until now only the
    dev-dependency `tempfile` used. So 0.4.1 is now built into the
    binary.
  - `thiserror-impl` 2.0.21 moves from `syn` 2 to `syn` 3.0.10.
    `serde_derive` already used `syn` 3.0.10.
- **Checksums.** Each one was compared with its `https://index.crates.io`
  entry. All match, and none is yanked:
  - `thiserror 2.0.21` `09e52cb8…`
  - `thiserror-impl 2.0.21` `fe519792…`
  - `serde_json 1.0.157` `debc07d7…`
  - `sha2 0.11.3` `820083d4…`
  - `getrandom 0.4.1` `139ef398…`

  The newest non-yanked versions are thiserror 2.0.21, serde_json
  1.0.157, sha2 0.11.3 and getrandom 0.4.4. `getrandom` stays at 0.4.1,
  the version #434 proposed and the one `tempfile` locks. This was the
  implementer's decision, and the reviewer may overturn it: moving to
  0.4.4 would be one more `cargo update`.
- **Build scripts.** I read the old and new versions of each one.
  - `thiserror`: one line changes, `map_or(false, …)` becomes
    `is_some_and(…)`. It still only probes the rustc version.
  - `serde_json` 1.0.157: new code writes two small files into
    `OUT_DIR`. They hold a `__private<patch>` module, a re-export of
    `crate::private` named after the patch version. It does nothing else:
    no network, no file outside `OUT_DIR`, no process.
  - `thiserror-impl` and `sha2`: no build script.
  - `getrandom` 0.4.1: its build script only checks whether the memory
    sanitizer is on, and sets a cfg if so.
- **`getrandom` 0.4's OS source**, read in its `src/backends.rs`, for
  FerrisPad's targets:

  | Platform | 0.2.16 (before) | 0.4.1 (now) |
  |---|---|---|
  | Linux (gnu, x86_64 and aarch64) | `getrandom(2)`; `/dev/urandom` after polling `/dev/random` if the call is missing | the same: `getrandom` from libc via `dlsym`; on `ENOSYS` or `EPERM` (seccomp), `/dev/urandom` after polling `/dev/random` (`linux_android_with_fallback.rs`, `use_file.rs`) |
  | macOS | `getentropy(2)` | the same: `getentropy(2)` in chunks of 256 bytes (`getentropy.rs`) |
  | Windows | `BCryptGenRandom`, falling back to `RtlGenRandom` | `ProcessPrng` from `bcryptprimitives.dll`, linked with `raw-dylib` (`windows.rs`; since 0.3.0) |

  - On Windows, `ProcessPrng` is the per-processor kernel RNG that
    `BCryptGenRandom` and `RtlGenRandom` themselves use. It needs
    Windows 10 or later, which Rust's `*-windows-msvc` targets already
    require. The `windows-targets` dependency is gone (0.3.2).
  - **There is no fallback to an RNG that is not the OS's.** `rdrand`,
    `rndr`, `custom`, `extern_impl`, `linux_raw` and `unsupported` are
    used only when the final build passes `--cfg getrandom_backend=…` in
    `RUSTFLAGS`. A dependency cannot set that. The 0.3.0 changelog
    removed the `rdrand` and `custom` crate features, so no crate in the
    tree can turn them on.
  - No `getrandom_backend` is set in `.cargo/`, `.github/`, `scripts/`,
    `flake.nix` or `~/.cargo/config.toml`. Had one been set to
    `unsupported`, `fill` would fail, and the MCP server would stay off.
  - Changelog from 0.3.0 to 0.4.1, for these platforms:
    - 0.3.0 renamed `getrandom` to `fill`, and moved Windows to
      `ProcessPrng`;
    - 0.3.2 stopped using `dlsym` on musl, which FerrisPad does not build
      for;
    - 0.4.0 moved to edition 2024 with MSRV 1.85, which FerrisPad's
      edition 2024 already requires;
    - nothing else concerns Linux, macOS or Windows.

## Notes

- Precedents: T0076 and T0190.
