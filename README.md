# FerrisPad

<div align="center">
  <img src="assets/crab-notepad-emoji-8bit.png" alt="FerrisPad Logo" width="200" style="border-radius: 50%; border: 3px solid #333;"/>
  <p><em>A minimalist text editor written in Rust</em></p>
  <p>
    <a href="https://github.com/fedro86/ferrispad/releases/latest"><img src="https://img.shields.io/github/v/release/fedro86/ferrispad?sort=semver" alt="Latest release"></a>
    <a href="https://github.com/fedro86/ferrispad/actions/workflows/ci.yml"><img src="https://github.com/fedro86/ferrispad/actions/workflows/ci.yml/badge.svg?branch=master" alt="CI status"></a>
    <a href="LICENSE"><img src="https://img.shields.io/github/license/fedro86/ferrispad" alt="License: MIT"></a>
  </p>
</div>

## Overview

FerrisPad is a single-binary text editor with syntax highlighting for 50+ languages, tab groups, named multi-project sessions, a Lua plugin system, a built-in terminal, regex find/replace, right-to-left text, and an arbitrary system-font picker. It follows a strict [philosophy](PHILOSOPHY.md): 0% CPU when idle, no runtime dependencies, no telemetry. The [privacy policy](PRIVACY.md) lists every connection the app makes.

**[Website](https://www.ferrispad.com)** | **[Wiki](https://github.com/fedro86/ferrispad/wiki)** | **[Downloads](https://github.com/fedro86/ferrispad/releases)** | **[Changelog](CHANGELOG.md)**

## Install

Download the latest release from the [releases page](https://github.com/fedro86/ferrispad/releases/latest) or [www.ferrispad.com](https://www.ferrispad.com):

| Platform | Download |
|---|---|
| **Windows** (x86_64) | `FerrisPad-v<version>-windows-x64.zip` (portable) |
| **Windows on ARM** (ARM64), from 1.0.0 | `FerrisPad-v<version>-windows-arm64.zip` (portable) |
| **macOS** (Intel + Apple Silicon) | `FerrisPad-v<version>-macos.dmg` |
| **Debian / Ubuntu** (x86_64, ARM64) | `FerrisPad-v<version>-ubuntu-amd64.deb` or `-ubuntu-arm64.deb` → `sudo apt install ./FerrisPad-v<version>-ubuntu-<arch>.deb` |
| **Other Linux** (Fedora, Arch, openSUSE…; x86_64, ARM64) | Flatpak from [FlatPark](https://flatpark.org/apps/com.ferrispad.FerrisPad/), see below |
| **Any Linux** (x86_64, ARM64) | `FerrisPad-v<version>-linux-amd64` or `-linux-arm64`: a standalone binary, `chmod +x` and run |

The Linux builds need glibc 2.39 or newer (Ubuntu 24.04, Debian 13, Fedora 40 and later). On older systems, [build from source](#build-from-source).

**Flatpak (FlatPark):**

[![Get it on FlatPark](https://flatpark.org/badges/get-it-on-flatpark.svg)](https://flatpark.org/apps/com.ferrispad.FerrisPad/)

```bash
flatpak remote-add --if-not-exists flatpark https://dl.flatpark.org/flatpark.flatpakrepo
flatpak install flatpark com.ferrispad.FerrisPad
```
The Flatpak installs the official release binary and updates with `flatpak update`. Elsewhere, FerrisPad checks GitHub for a new release at startup (at most once a day; it can be turned off in Settings). The portable builds can replace themselves, and only with a binary that carries a valid ed25519 signature (the `.sig` files on each release). A `.deb` install is updated by installing the new `.deb`.

## New in 1.0.0

- **Right-to-left text** for Arabic, Hebrew and Persian, with a reading order for each document ([below](#right-to-left-text)).
- **Zoom** with Ctrl and the mouse wheel, Ctrl+= / Ctrl+- / Ctrl+0, or View → Zoom. The font size in the settings stays as it is.
- **Status bar** with the zoom, the line ending and the encoding of the file.
- **Line endings:** Format → Line Endings changes them, and Enter types the one the file has.
- **Encodings:** File → Reopen with Encoding and File → Save with Encoding, for UTF-8, UTF-16, Windows-1252 and seven more.
- **Safer saves:** FerrisPad asks before it replaces a file that another program changed. A file with NUL bytes or a byte order mark keeps them. Part of a large file is saved only over its own lines.

The [changelog](CHANGELOG.md) has the whole list.

## Right-to-Left Text

For a document in Arabic, Hebrew or Persian, press **Ctrl + Right Shift** to lay out every line from the right edge, and **Ctrl + Left Shift** to go back; Format → Reading Order → **Right to Left** and **Left to Right** do the same. In Left to Right, the default, every line starts at the left edge and still reads in its own direction, so Arabic words are never turned round. The Left and Right keys move the cursor as you see it on screen. Invisible characters that change the direction of text, such as U+202E, show as small signs. Each document has its own choice, and nothing is written in the file. After a restart FerrisPad remembers it only if **Session Restore** is on in Settings; it is off by default.

On Windows, Ctrl + Shift may also switch the keyboard layout, if more than one is installed, as it does in Notepad. Windows' own settings turn that off (*Advanced keyboard settings → Input language hot keys*).

## Build from Source

**Prerequisites:** Rust (latest stable), a C and C++ compiler, CMake and git. Cargo also downloads FerrisPad's [fork of fltk-sys](https://github.com/fedro86/fltk-sys-ferrispad), with no step of your own.

**Linux (Ubuntu/Debian):**
```bash
sudo apt-get install build-essential cmake git \
  libfltk1.3-dev libfontconfig1-dev libxext-dev libxft-dev \
  libxinerama-dev libxcursor-dev libxrender-dev libxfixes-dev libpango1.0-dev \
  libgl1-mesa-dev libglu1-mesa-dev libwayland-dev wayland-protocols \
  libdbus-1-dev libxkbcommon-dev
```

**Linux (Nix):** the repo ships a dev flake with the complete build environment:
```bash
nix develop     # one-off shell
direnv allow    # or once with direnv: auto-loads every time you cd in
```

**macOS:**
```bash
xcode-select --install
brew install cmake
```

**Windows:** Visual Studio Build Tools with the C++ workload, which has CMake.

**Build and run:**
```bash
git clone https://github.com/fedro86/ferrispad
cd ferrispad
cargo build --release
./target/release/FerrisPad
```

**Distribution packages:**
```bash
# Interactive build menu (deb, dmg, zip)
./scripts/build-releases.sh

# Or build .deb directly (Linux)
cargo install cargo-deb
cargo deb
```

**Desktop integration (Linux):**
```bash
./scripts/install-desktop.sh    # Install icons and .desktop entry
./scripts/uninstall-desktop.sh  # Remove
```

See [BUILD_GUIDE.md](docs/guides/BUILD_GUIDE.md) for detailed instructions.

## Running Tests

```bash
cargo test                              # Unit and integration tests
cargo clippy --all-targets --all-features  # Lint (must be warning-free)
cargo fmt --check                       # Format check
```

## Architecture

~92,000 lines across 136 Rust source files, unit tests included. Message-passing event-driven architecture with Clean Architecture layers.

```
src/
  main.rs              # Entry point, FLTK event loop
  dispatch.rs          # Grouped handler functions (file, tab, edit, view, ...)
  lib.rs               # Library crate (ferris_pad)
  app/
    state.rs             # Central coordinator (AppState, mediates controllers)
    domain/              # Core data types (Document, Message enum, AppSettings)
    controllers/         # Orchestration
      file.rs              # File I/O, returns Vec<FileAction>
      highlight.rs         # 3-tier syntax highlighting engine
      tabs.rs              # Tab/group lifecycle (TabManager)
      widget.rs            # Plugin widget lifecycle (tree/split views)
      plugin.rs            # Plugin dialogs, toggle/reload
      session.rs           # Auto-save, restore
      view.rs              # UI toggles (dark mode, line numbers, word wrap)
      preview.rs           # Markdown preview
      update.rs            # Update banner
      theme_manager.rs     # Custom themes
      single_instance.rs   # Files opened in the running window
      hook_dispatch.rs     # Plugin hook dispatch (free functions)
    services/            # Business logic
      syntax/              # Chunked highlighter, sparse checkpoints, style map
      terminal/            # PTY, VTE parser, grid model
      session.rs           # Session persistence
      shortcut_registry.rs # Keyboard shortcut management
      editor_context.rs    # Structured editor state for MCP/plugins
      plugin_registry.rs   # Plugin registry with caching
      plugin_update_checker.rs # Plugin update check scheduling
      plugin_verify.rs     # Signature and checksum verification
      updater.rs           # Update checker (stable/beta channels)
      http.rs              # HTTPS client (ureq + rustls), size-capped downloads
      text_ops.rs          # Text manipulation helpers
      bidi.rs              # Directions of right-to-left text, for FLTK's layout
      encoding.rs          # Text encodings (UTF-8, UTF-16, Windows-1252, ...)
      line_endings.rs      # CRLF, LF and CR: count and convert
      disk_state.rs        # Whether another program changed the file
      viewer_lines.rs      # Line searches of the read-only viewer
      yaml_parser.rs       # YAML/JSON tree parser
      file_size.rs         # Large file thresholds and streaming
      font_catalog.rs      # System font enumeration (font picker)
    plugins/             # Lua plugin system
      api/                 # Plugin API (editor, filesystem, commands, sandbox)
      hooks.rs             # Hook definitions and dispatch
      runtime.rs           # Lua VM lifecycle
      loader.rs            # Plugin discovery and loading
      security.rs          # Static source analysis, sandbox enforcement
      annotations.rs       # Diagnostic annotations (errors, warnings)
      diff.rs              # Git diff computation
      widgets/             # Plugin widget backends (tree, split, terminal)
    mcp/                 # MCP server (JSON-RPC over TCP, stdio bridge)
    infrastructure/      # FFI helpers (buffer leak fix), errors, platform detection
  ui/
    main_window.rs       # Widget layout
    editor_container.rs  # Editor widget wrapper
    tab_bar.rs           # Custom tab bar with drag-and-drop
    terminal_panel.rs    # Embedded terminal widget
    diagnostic_panel.rs  # Lint/diagnostic display panel
    split_panel.rs       # Plugin split view widget
    tree_panel.rs        # Plugin tree view widget
    start_page.rs        # Welcome view shown when no tabs are open
    status_bar.rs        # File path, cursor position, zoom, line ending, encoding
    menu.rs              # Menu bar with shortcut registry
    layout_shortcut.rs   # Ctrl+letter shortcuts across keyboard layouts
    zoom_input.rs        # Ctrl + the mouse wheel, and the zoom keys
    rtl_toggle.rs        # Ctrl + a Shift key: the document's reading order
    file_dialogs.rs      # Native file picker helpers
    theme.rs             # Dark/light themes, platform titlebar
    toast.rs             # Toast notifications
    dialogs/             # Find (regex), Settings, GoTo, About, Update, Plugin Manager,
                         #   Shortcuts, Large File, Read-Only Viewer, Community Install,
                         #   Font Picker, Session Picker
```

All UI interactions flow through a `Message` enum (~120 variants) dispatched in the main event loop. Controllers return action enums (e.g. `Vec<FileAction>`) for cross-cutting effects.

## Technology Stack

- **Language**: Rust (2024 edition)
- **GUI Framework**: FLTK 1.4 via fltk-rs, built on [a fork of fltk-sys](docs/guides/BUILD_GUIDE.md#the-fltk-fork) for right-to-left text
- **Syntax Highlighting**: syntect with oniguruma regex backend
- **Plugin Runtime**: Lua 5.4 via mlua (statically linked)
- **Allocator**: jemalloc (Linux/macOS) for reduced memory fragmentation

## Plugin Development

Plugins are Lua scripts loaded from `~/.config/ferrispad/plugins/` (`~/Library/Application Support/ferrispad/plugins/` on macOS, `%APPDATA%\ferrispad\plugins\` on Windows). The plugin system provides 11 event hooks, a rich editor API, and widget primitives (tree views, split panels, terminal).

- **Official plugins** are maintained in [ferrispad-plugins](https://github.com/fedro86/ferrispad-plugins)
- **Community plugins** are listed in `community-plugins.json` with pinned git tags and SHA-256 checksums
- See the [Plugin Development Guide](https://github.com/fedro86/ferrispad-plugins/blob/master/CONTRIBUTING.md) for the API reference and examples

## Known Limitations

- **Maximum editable file size: ~1.9 GB.** FLTK's `Fl_Text_Buffer` uses 32-bit `int` for buffer positions. Files at or above 2 GiB (2^31 bytes) overflow and crash. FerrisPad enforces a hard cap at 1.9 GiB — larger files can still be viewed read-only (memory-mapped) or opened partially via tail/chunk mode. File → Settings sets a lower limit, 150 MB by default.
- **Parts of a large file are UTF-8 only.** Open Tail and Open Lines refuse lines in another encoding.
- **Very long lines.** With word wrap off, drawing a line of 200 KB or more is slow. In a line of more than 16,384 bytes, the cursor can stand at the wrong place inside right-to-left words.

## Contributing

Contributions are welcome. Fork the repo, make your changes, and submit a pull request.

Before submitting, ensure `cargo test`, `cargo clippy`, and `cargo fmt --check` all pass with zero warnings.

## License

[MIT License](LICENSE)
