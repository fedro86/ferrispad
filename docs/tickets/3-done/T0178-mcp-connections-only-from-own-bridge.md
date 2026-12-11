---
id: T0178
title: Only FerrisPad's own MCP bridge can use the connection for AI agents
status: done            # todo | review | done
created: 2026-12-10
severity: ~
area: security
release: 0.9.11
depends-on: [T0177]
issue: 352
---

## Goal

FerrisPad's connection for AI agents (MCP, `app::mcp::start_tcp_server`)
listens on a loopback port at every launch and writes the port to
`~/.config/ferrispad/mcp-port`. It accepted requests from any program on
the computer, including other users' programs, without checking who was
asking, and it skipped lines that were not JSON instead of closing the
connection.

Now each launch creates a secret that only your user can read, and only
FerrisPad's own `--mcp-server` bridge, which reads it, can use the
connection. A connection that does not present it within 5 seconds is
closed before any request is run. Agents set up with `FerrisPad
--mcp-server` keep working as before.

## In scope

- **Token.** 32 bytes from `getrandom`, as 64 hex digits, made at each
  launch. If there is no random source, no server starts (fail closed).
  `getrandom` becomes a direct dependency; it was already compiled in
  through ring/rustls, so no crate is added.
- **Port file.** `mcp-port` now holds `<port>\n<token>\n`. Any previous
  file is removed, then the new one is created with `create_new`, so a
  link left at the path is never followed or reused, with mode 0600 on
  Unix; on Windows it inherits `%APPDATA%`'s per-user ACL. If the file
  cannot be written, no server runs.
- **Listener** (`serve_connection`): the first line must be
  `{"auth":"<token>"}`. It must arrive within one 5 s deadline for the
  whole line (`AUTH_TIMEOUT`, `read_auth_line`), within 256 bytes
  (`AUTH_LINE_MAX`), and end in `\n`; it is compared in constant time
  (`constant_time_eq`). An empty token never matches. Otherwise the
  connection is closed and nothing is dispatched. After the token, a line
  that is not JSON closes the connection.
- **Bridge** (`--mcp-server`): reads port and token (`parse_port_file`)
  and sends `auth_line(token)` as its first line. An old one-line port
  file reads as "No port file found. Is FerrisPad running?". The bridge
  and the editor are the same binary, so they always agree.
- **The plugin API's port readers** (`plugins/api/editor.rs`):
  `get_mcp_port` and `setup_mcp_config` go through `mcp::read_port_at`,
  which returns the port only: the token never reaches Lua or `.mcp.json`.
  `setup_mcp_config` wraps `setup_mcp_config_with(this, root, port_file)`,
  which keeps T0168's write policy.
- **Exit clean-up.** `cleanup_port_file` removes the file only while it
  still holds this instance's port and token (`remove_port_file_if_ours`),
  so with two instances, the first to exit no longer removes the other's
  file.
- `handle_tcp_connection` is a thin wrapper around
  `serve_connection(stream, token, responses, dispatch)`, so the tests
  drive a real loopback socket without FLTK. `lock_responses` replaces a
  `.lock().unwrap()` on the response map.

## Out of scope

- Moving MCP onto a per-user endpoint (a Unix socket, a named pipe): it
  would depend on other work and change the bridge protocol on every
  platform.

## How to test

### Regression tests

```bash
scripts/gates.sh            # fmt, clippy -D warnings, cargo test on a private Xvfb
```

In `src/app/mcp/mod.rs`. These two failed before the fix (the request
reached the editor), and pass now:

- `mcp_connection_without_the_token_runs_nothing`
- `mcp_http_framed_request_runs_nothing`

With them: `mcp_connection_with_the_token_runs_requests`,
`mcp_wrong_or_empty_token_runs_nothing`,
`mcp_malformed_line_after_the_token_closes_the_connection`,
`mcp_oversized_or_unterminated_first_line_runs_nothing`,
`mcp_silent_connection_is_dropped`,
`mcp_trickled_first_line_is_dropped_at_the_deadline`,
`mcp_tokens_are_random_and_long`, `mcp_constant_time_eq_is_equality`,
`mcp_port_file_round_trips_and_is_owner_only` (a previous 0644 file comes
back as 0600), `mcp_exit_removes_only_its_own_port_file`,
`mcp_read_port_at_gives_only_the_port`, and in the plugin API
`plugin_mcp_port_reads_the_two_line_port_file` and
`plugin_mcp_setup_config_reads_the_two_line_port_file`.

### Manual check (throwaway config)

1. `export XDG_CONFIG_HOME=$(mktemp -d) XDG_DATA_HOME=$(mktemp -d)`, then
   `nix develop -c cargo run`. FerrisPad opens.
2. In another terminal with the same `XDG_CONFIG_HOME`:
   `ls -l $XDG_CONFIG_HOME/ferrispad/mcp-port`. Expect `-rw-------`, a
   port on line 1 and 64 hex digits on line 2.
3. Send a `tools/list` request through the bridge:
   `printf '%s\n' '{"jsonrpc":"2.0","id":1,"method":"tools/list"}' | ./target/debug/FerrisPad --mcp-server`.
   Expect one JSON-RPC line listing the tools.
4. A client that connects to the port without the secret gets no answer,
   and the connection closes.
5. Close FerrisPad: `mcp-port` is gone.

No visible change, so there are no screenshots.

## Acceptance criteria

- [x] A connection without the launch's secret runs nothing and is closed.
- [x] The port file is readable by the user only, and the token never
      reaches plugins.
- [x] The bridge and MCP agents work as before.
- [x] Each regression test failed before its fix.
- [x] `scripts/gates.sh` is green.

## Affected files

- `src/app/mcp/mod.rs`: the token, the port file, `serve_connection`,
  `read_auth_line`, the bridge, the clean-up, tests.
- `src/app/plugins/api/editor.rs`, `src/app/plugins/api/mod.rs`: the port
  readers, `setup_mcp_config_with`, tests.
- `Cargo.toml`, `Cargo.lock`: `getrandom = "0.2"` as a direct dependency.

## Behaviour changes

- None that users set up: agents configured with `FerrisPad --mcp-server`
  keep working as before. The `mcp-port` file now holds the port and the
  launch's secret.

## Review

Reviewed privately before disclosure by the project's reviewer session.
The review asked for three fixes: the plugin API's port readers, one
deadline per connection instead of one per read, and an exit clean-up
that removes only this instance's file. Each was shown red by mutating
back to the earlier behaviour, then fixed; approved after the fixes, with
gates green (lib 752 passed). A dry merge with the other fixes had no
conflict of its own.

## User verification

2026-11-29: verified by the user privately, before disclosure, with a manual
recipe (agents set up with `FerrisPad --mcp-server` keep working; a client
without the secret gets no answer).

## Notes

- Fixed privately and disclosed with 0.9.11.
