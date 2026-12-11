# FerrisPad privacy policy

*Last updated: 2026-12-11. This policy covers the FerrisPad app on every
platform and in every package: the GitHub downloads, the Microsoft Store,
the Flatpak and the macOS app. The website, ferrispad.com, has its own
privacy page.*

FerrisPad is a text editor that runs on your computer. It has no account, no
telemetry, no analytics and no advertising. It does not collect, store or
send your files, your text, or information about how you use it. The
project does not run any server that the app talks to.

## When FerrisPad connects to the internet

FerrisPad only downloads. It never uploads anything, and every connection
uses HTTPS. Each request is an ordinary web request: the server that answers
it sees your IP address and the User-Agent `FerrisPad`, with no version
number. Those servers are GitHub's, under
[GitHub's privacy statement](https://docs.github.com/site-policy/privacy-policies/github-general-privacy-statement).

1. **The app's update check.** At most once a day, when FerrisPad starts, it
   asks GitHub's API (`api.github.com`) for the latest release. It downloads
   the new version only if you accept the update. Turn the check off in
   File → Settings → "Auto-check for updates". The Microsoft Store and
   Flatpak versions never run this check: their updates come from the Store
   or from Flatpak.
2. **The plugin update check.** At most once a day, when FerrisPad starts, it
   downloads the two public plugin lists (`plugins.json` and
   `community-plugins.json`) from `raw.githubusercontent.com` and compares
   them with your installed plugins on your computer. It does not send the
   names of your plugins. It runs in every package while plugins are
   enabled. Turn it off in File → Settings → "Auto-check plugin updates",
   or turn plugins off in Plugins → General → Enable Plugins.
3. **The Plugin Manager.** When you open Plugins → Plugin Manager, it
   downloads the same plugin lists, at most once an hour. When you install
   a plugin, FerrisPad downloads its files from GitHub: from the official
   plugin repository, or from the GitHub repository of a community plugin
   you choose.

## Links and the Markdown preview

When you click a link in FerrisPad (the Wiki buttons, the changelog, "Star
FerrisPad on GitHub", a plugin's documentation link), FerrisPad hands the
address to your web browser, and the browser opens it. A plugin's
documentation link opens only after you confirm it.

View → Preview in Browser writes the Markdown document as a page on your
computer and opens it in your browser. If the document contains images from
the web, your browser loads them, as it would for any page.

## Plugins

A plugin runs in a sandbox. It cannot reach the network by itself, and it
can read and write files only inside the project it works on. A plugin can
run a program, such as `git` or a linter, only after you approve that exact
command. A program you approve runs like any program you start yourself,
and it can use the network if it is made to.

## Local connections

These stay on your computer and never reach the internet:

- **Files opened in the running window:** a second launch hands its files
  to the FerrisPad that is already open, through a local socket (a named
  pipe on Windows) that only your user can use.
- **AI agents (MCP):** FerrisPad's connection for AI agents listens on
  `127.0.0.1` only. Only FerrisPad's own `--mcp-server` bridge can use it,
  with a secret that only your user can read. An agent you connect this way
  can read the open documents and propose edits. What the agent does with
  them is up to the agent and its provider.
- **The editor context file:** FerrisPad keeps the current file's path and
  selection in `editor-context.txt`, in its settings folder, so that AI
  tools you set up can read them. Only your user can read the file, and
  FerrisPad deletes it when it closes.

## Where your data stays

Your settings, sessions, recent files, plugins and themes stay on your
computer, in these folders:

| Package | Settings, plugins, themes | Sessions and recent files |
|---------|---------------------------|---------------------------|
| Linux | `~/.config/ferrispad/` | `~/.local/share/ferrispad/` |
| Linux, Flatpak | `~/.var/app/com.ferrispad.FerrisPad/config/ferrispad/` | `~/.var/app/com.ferrispad.FerrisPad/data/ferrispad/` |
| macOS | `~/Library/Application Support/ferrispad/` | the same folder |
| Windows, `.exe` or `.zip` | `%APPDATA%\ferrispad\` | the same folder |
| Windows, Microsoft Store | `%LOCALAPPDATA%\Packages\FedericoConticello.FerrisPad_wbmbt0catp90t\LocalCache\Roaming\ferrispad\` | the same folder |

Uninstalling the Microsoft Store package removes its folder. For the other
packages, delete the folders above to remove everything FerrisPad kept.

## Changes and contact

If what the app sends changes, this file changes with it, in the same
release. Its history is public in the
[repository](https://github.com/fedro86/ferrispad/commits/master/PRIVACY.md).

Questions about privacy: privacy@federicoconticello.com.
