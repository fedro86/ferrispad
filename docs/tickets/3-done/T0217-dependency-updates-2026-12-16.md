---
id: T0217
title: Land Dependabot's thiserror, serde_json, sha2 and getrandom updates of 2026-12-16 as one reviewed change
status: done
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
| #434 | `getrandom` | 0.2.16 → 0.4.1 (`Cargo.toml` too); lands at 0.4.4, see *What was done* | does not build |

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
- `scripts/notices/no-license-file.txt`: `r-efi` 7.2.0 (after the move to
  `getrandom` 0.4.4).
- `src/app/mcp/mod.rs`: `new_token()`.

## What was done

Branch `ticket/T0217`, from `master` 19a07f5. Issue #442.

- `Cargo.toml`: `getrandom = "0.4"`. Its comment now says why 0.4:
  `tempfile` (a dev-dependency) already locks it, and `ring` (rustls)
  still brings 0.2.
- `Cargo.lock`:
  - `cargo update -p thiserror@2.0.18 --precise 2.0.21`, then the same
    for `serde_json` 1.0.157 and `sha2@0.11.1` 0.11.3;
  - `getrandom` first resolved to 0.4.1, the version #434 proposed and
    the one `tempfile` already locked (b9363eb);
  - after review, `cargo update -p getrandom@0.4.1 --precise 0.4.4`.
    `tempfile` shares the 0.4.4 copy, so the lock still has one 0.4.
- **Why 0.4.4, not 0.4.1** (reviewer ferrispad-a0). On Windows, 0.4.1
  ignores the value `ProcessPrng` returns: only a `debug_assert!`, then
  `Ok(())`. A failing call in a release build would leave the buffer
  unfilled, and `new_token()` would still return a token. The upstream
  changelog for 0.4.2 says: "Check the return value of `ProcessPrng` on
  Windows [#811]". `master`'s 0.2.16 is not affected.
- `src/app/mcp/mod.rs`, `new_token()`: `getrandom::getrandom` becomes
  `getrandom::fill`. The rest of the function is unchanged. An error is
  still `None`, and then `start_tcp_server` does not start: no token, no
  server.
- `THIRD-PARTY-NOTICES.md`: regenerated with `scripts/gen-notices.sh`
  (221 components). The changes:
  - the four new versions, plus `r-efi` 7.2.0;
  - the entries for `wasip2`, `wasip3` and `wit-bindgen` are gone with
    their crates.
- `scripts/notices/no-license-file.txt`: `r-efi` 5.3.0 becomes 7.2.0,
  and `wasip2` and `wasip3` leave with their crates. `r-efi` 7.2.0 still
  ships no license file (checked in its crates.io source), so its entry
  keeps the note. Without this, `notices_quote_the_crates_own_license_files`
  fails, naming the three stale lines
  (`T0217.saved/gates-0.4.4.txt`).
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

- **Sources.** All 213 `[[package]]` entries with a `source` are
  `registry+https://github.com/rust-lang/crates.io-index`. There is no
  git, path or other registry source.
- **Versions moved.** The direct dependencies are in bold.

  | Crate | From → to | Pulled by |
  |---|---|---|
  | **`thiserror`** | 2.0.18 → 2.0.21 | FerrisPad and others; 1.0.69 stays for other crates |
  | `thiserror-impl` | 2.0.18 → 2.0.21 | thiserror |
  | **`serde_json`** | 1.0.154 → 1.0.157 | FerrisPad |
  | **`sha2`** | 0.11.1 → 0.11.3 | FerrisPad; 0.10.9 stays for other crates |
  | **`getrandom`** | 0.2.16 → 0.4.4 (FerrisPad's own); tempfile's 0.4.1 → 0.4.4 | FerrisPad, tempfile (dev); 0.2.16 stays for `ring` |
  | `r-efi` | 5.3.0 → 7.2.0 | getrandom, UEFI targets only |

- **Added: none.** **Removed: 18**, so the lock goes from 232 to 214
  packages. The removed crates were `getrandom` 0.4.1's WASI dependencies
  (0.4.3 replaced them with its own bindings), and theirs:
  - `wasip2` 1.0.2, `wasip3` 0.4.0;
  - `wit-bindgen` 0.51.0, `wit-bindgen-core`, `wit-bindgen-rust`,
    `wit-bindgen-rust-macro`, `wit-component`, `wit-parser`;
  - `wasm-encoder`, `wasm-metadata`, `wasmparser` 0.244.0;
  - `id-arena`, `leb128fmt`, `heck` 0.5.0, `prettyplease` 0.2.37,
    `unicode-xid` 0.2.6, `foldhash` 0.1.5, `hashbrown` 0.15.5.

  None of them was built for FerrisPad's targets. Two edges move:
  - FerrisPad now uses `getrandom` 0.4, which until now only the
    dev-dependency `tempfile` used. So 0.4.4 is built into the binary.
  - `thiserror-impl` 2.0.21 moves from `syn` 2 to `syn` 3.0.10, which
    `serde_derive` already used.

  The lock change matches a0's independent dry run
  (`review-T0217.saved/lock-0.4.4.diff`) line for line.
- **Checksums.** Each one was compared with its `https://index.crates.io`
  entry. All match, and none is yanked:
  - `thiserror 2.0.21` `09e52cb8…`
  - `thiserror-impl 2.0.21` `fe519792…`
  - `serde_json 1.0.157` `debc07d7…`
  - `sha2 0.11.3` `820083d4…`
  - `getrandom 0.4.4` `5f75376cdd048a779756122d303fbc591883b726d51683b0d6f681990d188f3f`
  - `r-efi 7.2.0` `985ede7b27e96936c369ba18787c9178af0ef38d130792fc88e936242a7071c4`

  These are the newest non-yanked versions of the four crates.
- **Build scripts.** I read the old and new versions of each one.
  - `thiserror`: one line changes, `map_or(false, …)` becomes
    `is_some_and(…)`. It still only probes the rustc version.
  - `serde_json` 1.0.157: new code writes two small files into
    `OUT_DIR`. They hold a `__private<patch>` module, a re-export of
    `crate::private` named after the patch version. It does nothing else:
    no network, no file outside `OUT_DIR`, no process.
  - `getrandom` 0.4.4: unchanged from 0.4.1. It only checks whether the
    memory sanitizer is on, and sets a cfg if so.
  - `thiserror-impl`, `sha2` and `r-efi`: no build script.
- **`getrandom` 0.4.4's OS source**, read in its `src/backends.rs` and
  `src/backends/`, for FerrisPad's targets:

  | Platform | 0.2.16 (before) | 0.4.4 (now) |
  |---|---|---|
  | Linux (gnu, x86_64 and aarch64) | `getrandom(2)`; `/dev/urandom` after polling `/dev/random` if the call is missing | the same: `getrandom` from libc via `dlsym`; on `ENOSYS` or `EPERM` (seccomp), `/dev/urandom` after polling `/dev/random` (`linux_android_with_fallback.rs`, `use_file.rs`) |
  | macOS | `getentropy(2)` | `CCRandomGenerateBytes` from CommonCrypto (`apple.rs`, since 0.4.4, #879). Any status other than `kCCSuccess` is an `Err` |
  | Windows | `BCryptGenRandom`, falling back to `RtlGenRandom` | `ProcessPrng` from `bcryptprimitives.dll`, linked with `raw-dylib` (`windows.rs`; since 0.3.0). The return value is checked since 0.4.2: anything but `TRUE` is an `Err` |

  - On Windows, `ProcessPrng` is the per-processor kernel RNG that
    `BCryptGenRandom` and `RtlGenRandom` themselves use. It needs
    Windows 10 or later, which Rust's `*-windows-msvc` targets already
    require. The `windows-targets` dependency is gone (0.3.2).
  - On Linux, 0.4.4 changes only the code shape: a `LazyPtr` caches the
    `dlsym` lookup in place of the inline atomic, and `c_int::MAX`
    replaces `INT_MAX`. The sources and the fallback are the same.
  - **There is no fallback to an RNG that is not the OS's.** `rdrand`,
    `rndr`, `custom`, `extern_impl`, `linux_raw` and `unsupported` are
    used only when the final build passes `--cfg getrandom_backend=…` in
    `RUSTFLAGS`. A dependency cannot set that. The 0.3.0 changelog
    removed the `rdrand` and `custom` crate features, so no crate in the
    tree can turn them on.
  - No `getrandom_backend` is set in `.cargo/`, `.github/`, `scripts/`,
    `flake.nix` or `~/.cargo/config.toml`. Had one been set to
    `unsupported`, `fill` would fail, and the MCP server would stay off.
  - Changelog from 0.3.0 to 0.4.4, for these platforms:
    - 0.3.0 renamed `getrandom` to `fill`, and moved Windows to
      `ProcessPrng`;
    - 0.3.2 stopped using `dlsym` on musl, which FerrisPad does not build
      for;
    - 0.4.0 moved to edition 2024 with MSRV 1.85, which FerrisPad's
      edition 2024 already requires;
    - 0.4.2 checks `ProcessPrng`'s return value (#811). It also reads
      `errno` only when it is set (#810): `getentropy` reads `errno` only
      on `-1`, and any other non-zero result is `Error::UNEXPECTED`;
    - 0.4.3 dropped the `wasip2` and `wasip3` dependencies;
    - 0.4.4 moved macOS to `CCRandomGenerateBytes` (#879), and `r-efi`
      to v7;
    - nothing else concerns Linux, macOS or Windows.

## User verification

- 2026-12-18: ferrispad-a0 approved PR #444 at head ddb96b6; the user verified it and approved it ("ok 444"). The ticket moves to `3-done/`.

## Notes

- Precedents: T0076 and T0190.
