---
id: T0183
title: FerrisPad has a privacy policy for the app, with a stable URL for the Microsoft Store
status: done          # todo | review | done
created: 2026-12-11
severity: ~
area: process
release: 0.9.12
depends-on: []
issue: 374
---

## Goal

The Microsoft Store listing (T0159) asks for a privacy policy URL, because
FerrisPad connects to the internet. ferrispad.com's privacy page covers the
website only: its contact form, server logs and cookies. Nothing says what
the app itself sends and receives. Write a short privacy policy for the
app, true to the code, at a URL that stays stable across releases.

## In scope

- An inventory of every network connection the app can make, taken from the
  code, not from memory. Write each one in the ticket with the code
  location. Known starting points:
  - the update check (`services/updater.rs`): once at startup, GitHub's
    API, off in a Store or Flatpak install (T0158);
  - the plugin registry and plugin installs (`services/plugin_registry.rs`):
    GitHub and `raw.githubusercontent.com`, only when the user opens the
    Plugin Manager or installs;
  - links the user opens in the browser;
  - the MCP server, which listens on loopback only.
- `PRIVACY.md` at the repository root, in plain English, written for users.
  It covers:
  - no telemetry, no analytics, no account;
  - what each connection sends: the request itself, so the remote host
    sees the IP address and a User-Agent; say which User-Agent the code
    sets;
  - where the user's data stays: settings, sessions and recent files on
    the computer, with the paths per platform, including the Store
    package's redirected folder from RELEASE_PROCESS.md §8;
  - plugins: a plugin runs sandboxed, and the user approves the commands
    it can run;
  - a contact for privacy questions: ask the user which address to use,
    never guess one;
  - the date.
- The Store URL: `https://github.com/fedro86/ferrispad/blob/master/PRIVACY.md`.
  Add it to `docs/guides/RELEASE_PROCESS.md` §8 step 2.
- `README.md`: one line that links PRIVACY.md.

## Out of scope

- Changing ferrispad.com, which lives in another repository. A link from the
  site's Privacy page to PRIVACY.md can follow there, as the user decides.
- Any change to what the app sends. If the inventory finds a connection
  that contradicts PHILOSOPHY.md, stop and report it in the ticket; don't
  fix it here.

## How to test

1. Every connection named in PRIVACY.md matches a code location listed in
   the ticket. Every network call in the code is covered: check with
   `rg -n 'ureq|reqwest|TcpStream|http://|https://' src`.
2. Every claim in PRIVACY.md can be checked against the code or a ticket.
3. `scripts/gates.sh` is green. The change is docs only.
4. The rendered PRIVACY.md on GitHub (the branch's blob URL) reads well.

## Acceptance criteria

- [x] The ticket has the network inventory, with code locations.
- [x] PRIVACY.md exists, matches the inventory, and names the contact the
      user chose.
- [x] RELEASE_PROCESS.md §8 and README link it.

## Network inventory (2026-12-11, at master 5eb0252)

Search: `rg -n 'ureq|reqwest|TcpStream|TcpListener|UdpSocket|http://|https://' src`,
plus `UnixListener`, `UnixStream`, the Windows pipe, and every caller of
`services/http.rs`. Test code is left out.

**The one HTTP client.** `src/app/services/http.rs`: `ureq` with rustls,
blocking, GET only. `https_only(true)` refuses `http://` and redirects to
it. The User-Agent is the constant `USER_AGENT = "FerrisPad"`, with no
version. There is no POST or upload anywhere in `src`. Every outgoing
request goes through `http::get`:

| # | What | Host | When | Code |
|---|------|------|------|------|
| 1 | App update check: latest release (or the release list on the pre-release channel) | `api.github.com` | At startup, at most every 24 h (`should_check_now`), when "Auto-check for updates" is on (default on) **and** the update source is the built-in one: never in the Flatpak or the Store (T0158). Also Help → Check for Updates, which in the Flatpak and the Store only shows a notice. | `src/main.rs:681-702`, `services/updater.rs:200-218`, `ui/dialogs/update.rs:30-40` |
| 2 | The update's binary and `.sig` | `github.com` release assets | Only after the user accepts an update | `services/updater.rs:368`, `:433` |
| 3 | Plugin update check: `plugins.json` and `community-plugins.json` | `raw.githubusercontent.com` | At startup, at most every 24 h (`should_check_plugin_updates`), when plugins are enabled and "Auto-check plugin updates" is on (both default on). **In every package, the Store and the Flatpak included, and also with no plugin installed.** The comparison with the installed plugins is local; nothing about them is sent. | `src/main.rs:668-678`, `services/plugin_update_checker.rs:54-98`, `controllers/plugin.rs:463` |
| 4 | Plugin Manager: the same two lists (cache 1 h, `CACHE_MAX_AGE_SECS`), also for the Verified check (T0174) | `raw.githubusercontent.com` | When the Plugin Manager opens, and on its Community tab | `ui/dialogs/plugin_manager.rs:646`, `:777`; `services/plugin_registry.rs:387`, `:395`, `:450` |
| 5 | Plugin install: `plugin.toml`, `init.lua`, `README.md` | `raw.githubusercontent.com` (the official repository, or the community plugin's GitHub repository) | When the user installs a plugin, or one from a GitHub link | `services/plugin_registry.rs:570`, `:677`, `:689`, `:771-778`, `:895`; `ui/dialogs/plugin_manager.rs:877`, `:1810` |
| 6 | A repository's default branch | `api.github.com` | `fetch_default_branch`, which nothing outside `plugin_registry.rs` calls today | `services/plugin_registry.rs:643-648` |

**Handed to the system browser** (`open::that`; FerrisPad makes no
request itself):
- links: the start page's Wiki, Changelog and Star buttons
  (`ui/start_page.rs:540-619`), Help → Star FerrisPad on GitHub
  (`dispatch.rs:400`), the update dialog's "View on GitHub"
  (`ui/dialogs/update.rs:363`), and, after a confirmation, a plugin
  diagnostic's documentation link (`dispatch.rs:645`) and the Plugin
  Manager's "Details" (`ui/dialogs/plugin_manager.rs:1662`), both T0172.
  The third-party notices address (`services/notices.rs:17`) is only
  printed as text, never opened;
- View → Preview in Browser: a local HTML file (`controllers/preview.rs:255`).
  It keeps `https`/`http` image addresses from the document
  (`ALLOWED_SCHEMES`, `:330`), so the browser may load them. FerrisPad adds
  no remote asset of its own (no CDN, script or stylesheet URL in `src`).

**Local only:**
- MCP: `TcpListener::bind("127.0.0.1:0")` and the bridge's
  `TcpStream::connect("127.0.0.1:<port>")`, with the owner-only secret of
  T0178 (`app/mcp/mod.rs:60`, `:339`). What a connected agent can do
  (`app/mcp/tools.rs:22-172`): list and read the open documents and the
  selection, propose edits (`show_diff`, `preview_edit`), and `open_file`
  any existing path, which it can then read (`tools.rs:250-275` checks only
  that the path exists).
- Single instance: a Unix socket in the runtime directory, checked by peer
  UID (`services/single_instance.rs:263-441`), or on Windows a named pipe
  whose DACL grants only the current user, with remote clients refused
  (`services/single_instance/windows_pipe.rs`, T0136).
- `editor-context.txt` in the config folder: the current path and
  selection, written owner-only (0600) and deleted at exit
  (`services/editor_context.rs`, `src/main.rs:709`, `:976`, `:993`).

**Plugins:** no network API. The Lua sandbox removes `os`, `io`,
`require` and the others (`plugins/api/mod.rs:141-146`). File reads and
writes go through `validate_path` against the project root
(`plugins/api/filesystem.rs`). For a file with no project marker the root
is the file's own folder, which can be the home folder
(`plugins/security.rs:392-395`): reads are allowed there, and T0168 blocks
writes.

**The preview's files:** a page per preview in the temp folder (in the
Flatpak, the app's cache folder), deleted at exit (`PreviewController::cleanup`,
`controllers/preview.rs:306`), and leftovers of a crashed run swept later
(`sweep_stale_previews`, `:63`). A command the user approves runs as a
normal program and may use the network itself.

**PHILOSOPHY.md:** nothing contradicts it. Both startup checks are the
"Startup Lifecycle Events" of §6: once at launch, on a thread, then done.
One point was reported to the orchestrator on 2026-12-11. Check 3 runs in a
Store install with no plugin installed, so with default settings such an
install fetches two files from GitHub once a day, and they cannot show an
update. The orchestrator is proposing a follow-up ticket to the user (skip
the check when no plugin is installed). Until then PRIVACY.md describes it
as it is, with the setting that turns it off.

## What was done (2026-12-11)

- `PRIVACY.md` at the root, written for users:
  - no account, telemetry, analytics or ads;
  - the three kinds of connection (1+2, 3, 4+5 above), with the host,
    when they run, the settings that turn them off, and the User-Agent
    `FerrisPad`;
  - links and the Markdown preview go to the browser;
  - the plugin sandbox and approved commands;
  - the local connections;
  - the data folders per package, the Store's redirected folder included
    (`RELEASE_PROCESS.md` §8), and the Flatpak's `~/.var/app/...`;
  - the contact, privacy@federicoconticello.com, which is the website's
    privacy address. The user chose "the same as the website", relayed by
    the orchestrator;
  - the date.
- The paths come from the `dirs` crate calls in the code: config
  `ferrispad/` (`settings.json`, `plugins/`, `themes/`, `cache/`,
  `mcp-port`, `editor-context.txt`) and data `ferrispad/` (`session/`,
  `recent_files.json`). On macOS and Windows both are the same folder.
- `docs/guides/RELEASE_PROCESS.md` §8 step 2: the Store URL, and the reason
  the Store asks for one, corrected. A Store install does connect at
  startup (check 3), not only when the Plugin Manager opens.
- `README.md`: one sentence in the Overview links PRIVACY.md.
- No code changes.
- **Review fixes** (ferrispad-f5, 2026-12-11), each one a claim that said
  less than the code does:
  - Help → Check for Updates asks `api.github.com` when clicked, outside
    the Store and Flatpak (`dispatch.rs:394`, `ui/dialogs/update.rs:19-40`).
    PRIVACY.md now names it.
  - MCP: an agent can open any file the user can read, not only the open
    documents. PRIVACY.md says so.
  - Plugins: the project folder of a file outside any project is its own
    folder, possibly the home folder, where plugins can read but not write.
    PRIVACY.md spells it out.
  - Nit: the preview pages' temp folder and their deletion are named, so
    "delete the folders above" is complete.
  - The review also said a GitHub-link install calls
    `api.github.com/repos/…`. It doesn't today: `fetch_default_branch` is
    the only code that would, and nothing calls it (row 6).

## Affected files

- `PRIVACY.md` (new)
- `README.md`
- `docs/guides/RELEASE_PROCESS.md`

## User verification

2026-12-11: the user read PRIVACY.md as rendered on the branch and verified PR #375 ("ok 375"). The contact is the website's privacy address, as the user chose. The user also asked for the follow-up that skips the daily plugin update check when no plugin is installed.

## Notes

- The user asked for it on 2026-12-11 for the first Store submission. The
  Store's PFN, `FedericoConticello.FerrisPad_wbmbt0catp90t`, is already
  checked against Partner Center.
- Plain voice, no marketing taglines.
