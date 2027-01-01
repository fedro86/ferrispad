# Changelog

All notable changes to FerrisPad will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

FerrisPad 1.0.0 lays out right-to-left text for Arabic, Hebrew and Persian. It also zooms the text with Ctrl and the mouse wheel, shows the line ending and the encoding of a file in the status bar, and changes both. A user who was moving from Windows Notepad asked for these in issue #446. The rest of the release is mostly about keeping your text safe: FerrisPad asks before it writes over another program's change, opens files that it refused or cut short before, saves a part of a large file in its own place, and can undo a whole Replace All. There is also a build for Windows on ARM.

**If you update from 0.9.11 or earlier inside FerrisPad, save your files first.** That version installs the update and restarts without asking about unsaved changes. On Linux the restart opens the old version once more: close it and start FerrisPad again. If it says "Update Failed" instead, it does not restart: download the new version from the [releases page](https://github.com/fedro86/ferrispad/releases).

### Added
- **Right-to-Left Text**: A document in Arabic, Hebrew or Persian can start every line at the right edge, and the cursor follows the letters as you see them. (#446)
  - Press Ctrl + Right Shift for right to left, and Ctrl + Left Shift to go back, as in Windows Notepad. Press Ctrl first; the order changes when you release the keys. Format → Reading Order does the same.
  - Each document has its own order, and the file is not changed. After a restart FerrisPad remembers the order only with Session Restore on, which is off by default. In Left to Right, the default, each line still reads in its own direction.
  - In both orders the cursor, clicks and selections now match the letters on screen. Before, the cursor could stand at the wrong letter, and a selection could show some words twice.
  - The Left and Right keys move the cursor left and right on screen, also through a Latin word in the line. With word wrap off, a long right-to-left line can be scrolled to its end.
  - On Linux, the next line no longer cuts the dots and marks of Arabic and Persian letters. A file with such letters has higher rows.
  - Known limits: in a line of more than 16,384 bytes the cursor and selections can still be wrong inside right-to-left words. On Windows with word wrap off, a line of 43,680 or more Arabic characters shows blank. On Windows, Ctrl + Shift may also switch the keyboard layout, as in Notepad.
- **Signs for Hidden Direction Characters**: Unicode has twelve invisible characters that change the direction of the text around them, such as U+202E. The editor, the split view and the read-only viewer now show each one as a small sign, so you can see why a line reads as it does. The file is not changed.
- **Zoom**: Ctrl and the mouse wheel over the text, Ctrl+=, Ctrl+- and Ctrl+0, or View → Zoom make the text larger or smaller in steps of 10%, from 10% to 500% as far as the font size stays between 6 and 96. On macOS the key is Control, not Command. The split view follows; the menus and the tab bar keep their size. The zoom is not saved: your font size in the settings stays as it is. (#446)
- **Status Bar**: After the line and the column, the status bar now shows the zoom, the line ending, the encoding, and "Right to Left" for a document in that order. In a narrow window the last ones are left out first. The column and the size of a selection now count characters, not bytes: after "café" the cursor is at Col 5. Before, it was at Col 6. (#446)
- **Line Endings**: Format → Line Endings changes a whole document to Windows (CRLF), Unix (LF) or Macintosh (CR), and one Undo takes it back. Enter now types the line ending that the file already has; a new file gets the system's own, CRLF on Windows. Before, Enter always typed LF, which mixed the line endings of a Windows file. Pasted text keeps its own line endings, and the status bar says "Mixed" when a file has more than one kind. (#446)
- **File Encodings**: A UTF-16 file with a byte order mark, and a file that is not UTF-8, now open; before, files of normal size were refused with an error. File → Reopen with Encoding reads the file again in UTF-8, UTF-16 LE or BE, Windows-1252, ISO-8859-1, ISO-8859-15, Windows-1250, Windows-1251, Shift-JIS or GBK, and File → Save with Encoding writes it in one of them, or in UTF-8 with a byte order mark. Save keeps the encoding that the status bar shows. FerrisPad does not guess: a file without a byte order mark opens as UTF-8, the bytes that do not fit show as `�`, and a notice points to Reopen with Encoding. Choose the right encoding before you edit: Save asks before it writes `�` over the bytes it could not read, because they are then lost. When a character cannot be written in the chosen encoding, nothing is saved, and a message names the character and its place. Parts of a large file are read and saved as UTF-8 only. (#446)
- **Windows on ARM**: FerrisPad is built natively for Windows on ARM64 (Snapdragon laptops, Surface Pro on ARM), as `FerrisPad-vX.Y.Z-windows-arm64.zip` and `.exe`. Before, those PCs ran the x64 build under emulation. The built-in updater keeps each build on its own architecture, so an x64 build stays x64 until you download the ARM64 one. The Microsoft Store package now holds both.

### Changed
- **Save Asks Before It Replaces Another Program's Change**: When another program changed a file after you opened or saved it, Save now asks before it writes over that change, also when your unsaved edits come back after a restart. Cancel leaves both the file and your edits as they are. Before, FerrisPad looked for such changes only when its window got the focus. When only the date of the file changed and its content is the same, Save asks nothing, for files up to 4 MiB. Save also refuses a path that is not a regular file; before, it could freeze.
- **Save As**: The dialog now opens with a file name, `Untitled.txt` for a new document and the current name for a saved one, in that file's folder. FerrisPad asks before it replaces a file that already exists; before, the file could be replaced without a question. On Windows the dialog offers Text Documents (`*.txt`), which adds `.txt` to a name without an extension, and All Files (`*.*`), which keeps the name as typed. (#414)
- **Commands With a Split View or Diff in Front**: When a split view or a diff fills its own tab, what you type no longer goes into the document hidden behind it, and the commands below no longer change it. Only Save and Reload still act on that document. The view takes the keyboard when it opens. Close Tab closes the view. New, Open, a recent file and Ctrl+Tab bring their document to the front. Find, Replace, Go To Line and Line Endings say that they are not available there. Undo, Redo, Cut, Copy, Paste and Select All from the Edit menu act on the side of the view that has the keyboard, also when the view is beside the document.
- **Read-Only Viewer**: Page Down at the end of a page goes on to the next page, and Page Up at the start goes back to the one before. Ctrl+Home and Ctrl+End go to the start and the end of the file. Enter in a field does what its button does. Go to Line shows the line you asked for at the top, and Find shows the line of the match, also in files that are not UTF-8; before, both could stop at another line. Pages turn much faster near the end of a file of gigabytes. Open (editable) opens the whole lines that the page shows; before, it could cut the first and the last one. A page that is one very long line is still slow.
- **Plugins**: Plugins run on Lua 5.4.9. Ctrl+=, Ctrl+- and Ctrl+0 are now FerrisPad's own, so a plugin cannot take them. A split view pane that does not set `read_only` is read-only, as documented: a plugin that wants an editable pane sets `read_only = false`. A plugin's `write_file` refuses to replace a file that another program changed after the plugin last saw it, and `rename` returns `false` when the new name is taken; before, it replaced that file. The new `api:part_of(text)` tells a menu action which part of the file is open.
- **Plugin Update Check**: When no plugin is installed, FerrisPad no longer downloads the plugin lists at startup to look for plugin updates. Before, it downloaded them once a day even though there was nothing to update. The daily check runs again as soon as a plugin is installed.
- **Building From Source**: FerrisPad is now built on its own public copy of FLTK's Rust bindings, [fltk-sys-ferrispad](https://github.com/fedro86/fltk-sys-ferrispad), which holds the changes for right-to-left text. The build commands are the same; cargo downloads it.
- **Dependency Updates**: Updated `mlua` (0.12.3), `flate2`, `ureq`, `libc`, `plist`, `base64`, `thiserror`, `serde_json`, `sha2` and `getrandom`.

### Fixed
- **Parts of Large Files**: A file too large to edit whole can be opened in part, with Open Tail, Open Lines, or Open in the read-only viewer.
  - Saving a part now writes only over the lines it was read from, and only while the file still holds them. Lines that another program added at the end, as a logger does, are kept. If the file changed in or before the part, nothing is saved and FerrisPad says why. Before, the save could cut off new lines or write in the wrong place.
  - Save As keeps the part in another file. It suggests a name of its own, such as `app (tail).log`, and refuses to save over the file the part came from.
  - The lines keep their own line endings and the last newline. Before, Windows line endings were lost and the last line was joined to the next one.
  - Open Lines refuses lines that are past the end of the file, and says how many lines it has. Before, it opened an empty tab, and saving that tab erased the file. Line numbers may have commas, as in 10,000.
  - Reload, and the check when the window gets the focus, read the same part again.
  - The whole file can be opened next to one of its parts, when its size allows it. Opening the same part again goes to its tab.
  - Lines that are not UTF-8 are refused, so that a save never changes bytes you did not edit.
- **Session Restore**: A part of a large file comes back as that part. Before, it came back as the whole file holding only those lines, and a save wrote them over the whole file. Unsaved edits whose file was deleted, or is now too large, come back in an Untitled tab, and a notice says so; before, they were lost. Edits that cannot be read back are kept on disk, and a notice says so. After a crash, the tab you were in comes back at the line it had when the session was last saved. Two windows started at the same moment no longer write over each other's unsaved edits.
- **Undo and Redo**: Undo takes back a whole Replace All, and the edits before it can still be undone; before, Replace All emptied the undo list. A change of more than 100 MB cannot be undone, and neither can the edits before it; FerrisPad says so. Undo does not go back over a reload from disk. Redo after an Undo and new typing no longer damages the text, or crashes FerrisPad in a text field such as Find: once you type, there is nothing to redo. Undo and Redo from the Edit menu take the cursor to the change, as the keys do, and no longer leave text selected.
- **Replace All**: A Replace All that would make the text larger than 1.9 GB is refused; before, one over 2 GB crashed FerrisPad. Without Match case, it is much faster in a text with many matches.
- **Restart After an Update**: When you update from 1.0.0, or from one of its release candidates, FerrisPad asks about unsaved changes before it restarts, as it does when you close it. Cancel keeps it open, and the new version runs at the next start. On Linux the restart now starts the new version. A window on a named session comes back on it.
- **Your Place in the Text**: Opening or closing a tab no longer moves the cursor of another one. Changing the word wrap, or saving the Settings, keeps the cursor in view and no longer jumps to another place in a long file. (#494)
- **Files with NUL Bytes**: A text file that contains a NUL byte (0x00) now opens whole, with each NUL shown as `�` (or as `¤` when the file already holds a `�`, and in files over the Large File Warning, 50 MB by default), and it can be edited and saved: Save and Save As write each NUL back where it was. Before, the text stopped at the first NUL with no warning, and saving the file cut everything after it from the disk. A file that holds both `�` and `¤` besides its NUL bytes is not saved, and FerrisPad says why.
- **Large Files with Accented Letters or Emoji**: A file large enough to open after the Large File Warning (over 50 MB by default) now keeps every character as it is. Before, it was read in 1 MiB blocks, and a character of two to four bytes (an accented letter, `€`, an ideogram, an emoji) that fell across the end of a block showed as `�`; saving the file, even without an edit, wrote `�` in its place.
- **Files with Bytes That Cannot Be Read**: When a file, of any size, holds bytes that do not fit its encoding, Save and Save As ask before they write `�` in place of those bytes. Enter answers Cancel. Before, a file over the Large File Warning opened without a word, and any save rewrote every such byte in the whole file; a smaller file did not open.
- **UTF-8 Byte Order Mark**: A UTF-8 file that starts with a byte order mark (the bytes `EF BB BF`, as PowerShell and older Windows tools write it) keeps it at the start of the file through every edit, Save, Save As, session restore and crash recovery. Before, text typed at the very start of the file was saved in front of the mark, which hid the mark from other programs and left an invisible character on the first line.
- **Files That Cannot Be Reloaded**: When a file changed on disk and cannot be read again, the error shows once for each change, and the next Save asks first. Before, it came back every time the window got the focus. A file that grew past the editable size is refused before it is read.
- **Very Long Lines**: With word wrap off, a click far along a very long line, such as minified JSON, no longer freezes the window. Drawing a line of 200 KB or more without word wrap is still slow.
- **Renaming in the File Explorer**: Renaming or moving a file or folder to a name that is taken no longer replaces what is there; a message says that the name exists. A file that is open in a tab and is renamed or moved there, or whose folder is, keeps its tab and its unsaved edits under the new name. Before, the next Save wrote a file with the old name again. A rename made outside FerrisPad is not followed.
- **Split Views and Diffs**: Selected text can be read in every theme. A view that is open when the theme changes takes the new colors. The read-only side can no longer be changed by typing or pasting, and the menu's shortcuts, such as Ctrl+S, work from it. When a view closes, the tab of the file in front is drawn as the active one again. A view keeps its tab when the last document behind it closes. It also stays as it is when an agent's review, whose place it took, ends later.
- **Accept in a Plugin's View**: Accept, such as Revert to HEAD in Git Diff, changes the document that the view is about. Before, it changed the one whose tab you had chosen last. When that document is closed, nothing changes, and a notice says so.
- **Plugins and Parts of Files**: With only a part of a file open, a plugin that gives back the whole text, such as Revert to HEAD in Git Diff, or one that changes the text at a save, no longer writes the whole file in the place of the part. Revert to HEAD changes only the open lines. When FerrisPad cannot tell which lines of the new text belong to the part, nothing changes and a message says so. When you save a part, it is saved as you typed it, without the changes a plugin would make, and a notice says so.
- **Several Plugins at a Save**: When more than one plugin changes the text at a save, the file gets the changes of all of them. Before, only the last one counted. A plugin that fails at a save is now shown with the reason, and the file is still saved.
- **AI Agents (MCP)**: With the Claude Code plugin 0.6.0 or later, FerrisPad shows an edit before it is made and loads the file after it. Before, the plugin often showed nothing, and with 0.9.11 it showed nothing at all. Several agents can be connected at once. The tools `show_diff` and `reload_file` no longer replace a tab that has unsaved edits, and their answers say whether the file was loaded and why not. With a part of a file open, `show_diff` compares that part only.
- **Going to the Last Line**: A click on a diagnostic, a plugin's `goto_line` and the MCP tool `goto_line` reach the last line of a file that has no newline at its end. Before, the cursor went to the line above it. With a part of a file open, the line number counts from the start of the part.
- **Notices**: A notice at the top of the window, and the green "All checks passed" bar, stay for their whole time. Before, the timer of an earlier one could hide them at once. A diagnostic no longer stays on screen over another tab's text.
- **Popups**: A popup no longer cuts a long file name, or any other word wider than itself: the word goes on in the next line. A very long message no longer delays its popup.
- **File Names with "@"**: A file name containing "@" now shows as written in the File Too Large and Loading File dialogs and in the status bar. Before, the "@" was read as a symbol code and everything from it on was hidden: `notes @home.log` showed as `notes`, and the status bar lost its line and column too.

## [0.9.11] - 2026-12-11

FerrisPad 0.9.11 opens files in the window that is already running, adds a recent files list, PowerShell highlighting and a redesigned tab bar with an adjustable text size, and is built as a package for the Microsoft Store. It closes eleven plugin and AI-agent security issues (see Security below) and fixes dialog text that was cut off, text that was hard to read on some panels and themes, unsaved text lost between two windows, and a crash on long file paths with accented characters, along with the other fixes below.

### Security
- **Plugin Command Approval**: The prompt that asks whether a plugin may run programs now shows the plugin's name and every command whole and exactly as written. Before, some characters in a name or command could hide or change part of it, so the prompt could show something other than what was being approved. An approval now belongs to the plugin folder it was given to: another plugin that uses the same name no longer inherits it, and a plugin's approvals are forgotten when it is uninstalled.
- **Plugin File Writes in the Home Folder**: When FerrisPad treated your home folder as the project, for example for a file opened directly in it or for a plugin's start-up code, a plugin could write files anywhere in your home folder. Plugins can no longer write when the project folder is the home folder or contains it. In any project, they can never write to hidden files and folders directly in the home folder (such as `~/.bashrc` or `~/.config`), to FerrisPad's own settings and plugins, or to the folders that hold your per-user settings, launchers, autostart entries and programs. Command approvals read from `settings.json` apply only to commands the plugin's manifest asks for.
- **Community Plugin Review, Code Checks**: The review shown before installing a community plugin, or one from a GitHub link, now checks the plugin's code. Before, it checked only the manifest, so the notice that a plugin reads every keystroke and the code-scan warnings never appeared. The install writes exactly the files that were reviewed, with no second download.
- **Community Plugin Review, Shown in Full**: The review shows the plugin's name, version, author, source and commands whole and exactly as written. Hidden characters are shown as codes such as `<U+202E>`. The source line shows the GitHub repository and ref that will be downloaded. Before, some characters or a long value could hide part of a field. A plugin with an over-long field, more than 8 commands, a source that is not a GitHub repository, or a name FerrisPad would not load is refused before anything is installed.
- **Plugin Names and the Plugins Menu**: A plugin's name or menu items could replace or remove FerrisPad's own entries in the Plugins menu, including Enable Plugins. Names and menu labels are now shown as written and cannot change the menu's structure. In the Plugin Manager, the trust badge comes first on each line so registry text cannot hide it, and an installed plugin's badge is read from its own folder, not looked up by its name.
- **Links Opened in the Browser**: A link could be shown differently from the address the browser would open. FerrisPad no longer opens a link that has a user name before the host (`user@host`), a backslash, or hidden characters, from any place. The confirmation shows the whole address. A diagnostic's documentation link now asks before it opens, and "View on GitHub" in the update dialog opens only web addresses.
- **Confirmations and Notices**: Plugin text inside a confirmation or a notice could hide FerrisPad's own warning, such as "cannot be undone" or "This will delete the plugin files". These messages are now shown whole. A plugin's status messages start with the plugin's name, so they cannot pass for FerrisPad's own.
- **Verified Badge**: The Plugin Manager showed "✓ Verified" based on a file in the plugin's own folder that nothing checked. A plugin now shows as Verified only while its files still match the signed official release. Official plugins installed by earlier versions are checked once against the signed registry when the Plugin Manager opens.
- **Plugin Tree Views**: In a plugin's tree view, such as the file explorer, a node's label could be read as a path, so a click, a context-menu action or a drag could act on a different item than the one shown. Each node and each context-menu entry now stands only for itself.
- **Plugin Text in Dialogs and Panels**: Plugin text in Plugin Settings, Plugin Config, Key Shortcuts, the Plugin Manager, the diagnostics list and panel titles is shown as written, on one line, so it cannot hide words or draw over other rows. A Choice setting saves the option you picked.
- **AI Agent Connections (MCP)**: FerrisPad's connection for AI agents accepted requests from any program on the computer, including other users' programs, without checking who was asking. Each launch now creates a secret that only your user can read, and only FerrisPad's own `--mcp-server` bridge, which reads it, can use the connection. A connection that does not present it within 5 seconds is closed before any request is run. Agents set up with `FerrisPad --mcp-server` keep working as before.

### Added
- **Files Open in the Running Window** (Linux, macOS and Windows): A file opened while FerrisPad is already running, from a file manager or another program, opens as a new tab in the running window, which comes to the front where the desktop allows it (on Wayland it may only be highlighted), instead of in a second FerrisPad. A launch typed in a terminal, or one that a program waits for as its editor (such as `git commit`), still opens its own window. `--new-window` always opens a separate window, `--new` adds an empty tab, and `--line N` jumps to a line. File → Settings → Opening Files → "Open files in the running window" turns it off, at once.
- **Finder on macOS**: Files opened from Finder (a double-click, Open With, a drop on the Dock icon) open in FerrisPad, as tabs in the running window, and FerrisPad is offered in Finder's Open With for text files.
- **Recent Files**: File → Open Recent lists the last 10 files you opened or saved as, most recent first, with Clear Recent at the end. The start page's Recent Files card shows the first four. Picking a file that no longer exists removes it from the list. On the first start after the upgrade, the list begins with the files of your saved sessions.
- **PowerShell Highlighting**: PowerShell scripts (`.ps1`, `.psm1`, `.psd1`) open with syntax highlighting.
- **Microsoft Store Package**: Each stable release is also built as an MSIX package for the Microsoft Store. When FerrisPad runs from the Store's package, it leaves updates to the Store: it does not check GitHub at start-up, and Help → Check for Updates says that updates come from the Microsoft Store. The .zip and the .exe keep the built-in updater.
- **Star on GitHub**: The start page and Help → Star FerrisPad on GitHub... open the project's GitHub page in your browser, where you can star it. FerrisPad opens the page only when you click; it sends nothing on its own.
- **Third-Party Licenses**: Help → About FerrisPad → Third-party licenses shows the licenses of the components FerrisPad is built from, and `FerrisPad --licenses` prints them. The Windows .zip and the macOS app carry them as `THIRD-PARTY-NOTICES.md`, and the .deb package as its copyright file.
- **Plugins That Are Not Loaded**: A plugin that FerrisPad refuses to load is listed in the Plugin Manager's Installed tab as "⚠ Not loaded" with the reason, and can be uninstalled from there. Before, it was only written to the log. Uninstall removes the plugin's own folder.

### Changed
- **Tab Bar**: The tab bar follows the editor preview on ferrispad.com. Tabs are as wide as their name, with a thinner close mark, and tab groups and the new-tab button are more compact. When the tabs don't fit, the longest names are shortened first. The tab, close mark or button under the pointer is now highlighted. Before, the tab bar showed no hover at all.
- **Tab Bar Text Size**: The tab bar's text is larger by default, 13 pt instead of 11, and File → Settings → Tab Bar Text Size sets it from 10 to 20. The tabs, group labels, close marks, the new-tab button and the bar's height all scale with it, and a change applies as soon as you save the settings. To get the previous size back, set it to 11.
- **Unsaved-Changes Dot**: A tab with unsaved changes shows its dot where the close mark (×) is, instead of before its name. With the pointer on the dot, the close mark comes back, and a click closes the tab, asking about the unsaved changes as before. A tab keeps the same width while you edit, so the tabs next to it no longer shift.
- **Start Page**: In a narrow window the start page shows one column, and in a short window it scrolls, instead of cutting off its content. While it is shown, the window can't be made smaller than that one column.
- **File Tree**: The selected row is clearly visible on every theme and keeps its git-status color. The git-status colors (modified, added, conflict, ignored) are readable on every built-in theme. On dark themes, the boxes that open and close folders show their + and −. Before, they were plain white squares.
- **Large Files**: Syntax highlighting repaints only the part of the editor it changed. Typing in an 8 MB one-line file takes about 40% less work per key, and opening an 8 MB file with many lines about 45% less.
- **Update Settings in the Flatpak and the Store**: When Flatpak or the Microsoft Store delivers updates, File → Settings → Updates shows "Auto-check for updates" and "Include pre-releases" greyed and unchecked, with a note saying where updates come from. Before, in the Flatpak, the two boxes could be changed but had no effect. Your saved choices are kept.
- **Command Approvals Asked Again**: After the update, each plugin asks once more for the commands you had approved, because approvals are now stored per plugin folder.
- **Plugins That No Longer Load**: A plugin is not loaded when its name is longer than 64 characters, uses characters other than ASCII letters, digits, spaces, `-`, `_` and `.`, is "General", or is already used by another plugin (the first folder in alphabetical order keeps the name). Such a plugin is listed as "⚠ Not loaded" in the Installed tab, with an Uninstall button.
- **Plugin Commands and Menu Items**: A requested command that contains a space (such as a path with spaces) or a hidden character, or is longer than 96 characters, is dropped, and only the first 8 commands are kept. A plugin menu item whose label contains `/` or `\`, starts with `_`, or holds a hidden character is not added.
- **Approvals After a Reload**: When plugins are reloaded, a plugin keeps its approvals only for commands its manifest still asks for.
- **Permission Prompt Layout**: The prompt grows up to 640 px wide so the name and each command fit on one line, and wraps them if they don't. A long description is cut with "…", and its full text is in the tooltip.
- **Plugin File Writes**: Plugins cannot write files when the project folder is your home folder, for example for a file opened directly in it. A plugin's start-up and shutdown code can write only when FerrisPad is started inside a project folder (one with `.git`, `Cargo.toml`, `package.json`, `pyproject.toml`, `setup.py` or `.ferrispad`).
- **Community Install Review**: The requested commands come first, right under the header, and the dialog grows up to 640 × 640 px to show each field on one line. The review downloads the plugin's code before it opens, so a failed download stops before the review. A plugin with a field over its limit (name 64 characters, version 32, author 64), more than 8 commands, a source other than a GitHub repository, or a name FerrisPad would not load cannot be installed.
- **Links**: A link with a user name before the host (`user@host`), a backslash, or a hidden character is never opened. A diagnostic's documentation link (double-click) now asks before it opens. A long link is shown whole in the confirmation, up to 12 lines. The notice for a link that was not opened is titled "Open in Browser".
- **Plugin Status Messages**: A plugin's status messages (toasts) start with the plugin's name, for example "Git Diff: …".
- **Verified Badge**: Official plugins are re-verified against the signed registry when the Plugin Manager opens. An official plugin whose files were changed, or one installed without a signature, shows "⚠ Unverified". Offline, with no cached registry, official plugins installed before 0.9.11 show "⚠ Unverified" until the registry can be reached.
- **Plugin Manager, Official Tab**: The trust badge comes first on each line ("⚠ Unverified · by … · tags").
- **Plugin Tree Views**: A tree node whose label contains `/` or `\` is one node, shown as written. Of two context-menu entries that FerrisPad cannot tell apart, only the first is shown.
- **Plugin Config Choices**: A Choice option that FerrisPad cannot tell apart from an earlier one (for example "R&D" after "RD") is not shown.
- **Plugin Shortcut IDs**: The shortcut ID of a plugin whose name contains `:` or `%` changes, so a saved shortcut override for such a plugin is not carried over.
- **Diagnostics**: A diagnostic message with line breaks is shown on one row.
- **Readable Text on Every Panel**: The file tree's search box and the diagnostics list follow the theme like the dialogs, so text typed in the search box no longer disappears on light themes. Text on the panels, popups and the start page now reads on every built-in theme: dim text on dark themes is a little lighter, placeholders are readable, and the Warning toast, the update banner and the start page's Wiki buttons keep white text on a slightly deeper color. The diagnostics warning bar keeps its white text on a deeper orange. The terminal's close button follows the theme.
- **Tab Groups Under the Pointer**: A tab group's name and its collapsed chip turn slightly darker under the pointer instead of lighter, so the white text stays readable. The close mark of a tab under the pointer is visible on dark themes.
- **Terminal Colors**: A color that a program asks for in the terminal is adjusted just enough to read on the background, keeping its hue, for example yellow and light green on light themes or dark blue on dark themes. Text with no color set looks as before.

### Fixed
- **Unsaved Text With Two Windows**: With session restore on and two FerrisPad windows on one session, a window's unsaved text is no longer lost when the other window saves the session. This resolves 0.9.10's known issue "Unsaved Text After Closing One of Two Windows".
- **Windows Without the Visual C++ Runtime**: FerrisPad starts on a Windows PC that does not have the Visual C++ runtime installed, such as a fresh Windows 11. Before, it closed at once, or Windows reported that `VCRUNTIME140.dll` was not found. The runtime is now built into `FerrisPad.exe`.
- **Status Bar Crash**: A long file path with accented or other non-ASCII characters (é, ß, 日本) no longer crashes FerrisPad when the status bar shortens it.
- **Dialog Text**: Labels and messages in the dialogs are sized from the actual font, so they are no longer cut off or run into their fields, also with a larger desktop font. This fixes, for example, "Session name:" in New Session, "Skip This Version" in the update dialog, the text of Help → About FerrisPad, the File Too Large message and the warnings in the community plugin install.
- **Long File Names**: The File Too Large and Loading File dialogs shorten a long file name in the middle with "…", keeping its extension, so the name no longer runs out of the window.
- **Window Minimum Size**: The window can no longer be made so small that the tab bar's buttons overlap or the menus are cut off. It stops at the size where the menu bar up to Help, the tab bar, the status bar and a few lines of text fit.
- **Live Resize**: While the window is being resized, the tab bar, the terminal, the split view and the start page follow at once. Before, on macOS, they kept their old place until the mouse was released.
- **Active Tab After Restore**: Restoring a session reopens the tab that was active when FerrisPad was closed. Before, the last tab was always active.
- **Unsaved Text With Tabs Off**: With tabs turned off, File → New and File → Open ask before discarding unsaved changes. Before, the text was replaced without a prompt.
- **Unreadable Settings**: When `settings.json` cannot be read (for example, it is not valid UTF-8, or not readable), FerrisPad no longer replaces it with the defaults. It starts from the defaults, Settings says so, and saving asks before replacing the file.
- **Markdown Preview in Flatpak**: View → Preview in Browser (Ctrl+M) opens the page in your browser in the Flatpak too. Before, nothing happened.
- **Tab Labels**: Two open documents never share a tab label. A file named "Untitled" next to a new untitled document, or a file saved under the name of another open file, shows its folder, as in "Untitled (notes)".
- **Tab Group Names**: A tab group's name shows as typed in the tab's right-click menu, also when it contains `/`, `&` or starts with `_`. Before, a `/` split it into submenus.
- **Tab Bar Corners on Windows**: The tab bar's tabs and group labels have corners as round as on Linux, with no pale dots where they meet the straight edges.
- **Typing a Font Size**: In Settings and in the font picker, a font size can be typed digit by digit: typing 18 gives 18. Before, the first digit was corrected at once, so sizes from 10 to 59 could not be typed in order.
- **Ctrl+Tab While Typing**: Ctrl+Tab and Ctrl+Shift+Tab (File → Next Tab and Previous Tab) switch tabs while the cursor is in the text. Before, they typed a tab character into the document instead.
- **Uninstalling Manually Installed Plugins**: Uninstall now removes a manually installed plugin whose folder name differs from its plugin name. Before, the folder was left in place.

## [0.9.11-rc.2] - 2026-11-30

Release candidate: it is published as a GitHub pre-release only. The website, FlatPark and the in-app updater on the stable channel stay on 0.9.10.

### Added
- **Files Open in the Running Window** (Linux, macOS and Windows): A file opened while FerrisPad is already running, from a file manager or another program, opens as a new tab in the running window, which comes to the front where the desktop allows it (on Wayland it may only be highlighted), instead of in a second FerrisPad. A launch typed in a terminal, or one that a program waits for as its editor (such as `git commit`), still opens its own window. `--new-window` always opens a separate window, `--new` adds an empty tab, and `--line N` jumps to a line. File → Settings → Opening Files → "Open files in the running window" turns it off, at once.
- **Finder on macOS**: Files opened from Finder (a double-click, Open With, a drop on the Dock icon) open in FerrisPad, as tabs in the running window, and FerrisPad is offered in Finder's Open With for text files.
- **PowerShell Highlighting**: PowerShell scripts (`.ps1`, `.psm1`, `.psd1`) open with syntax highlighting.
- **Third-Party Licenses**: Help → About FerrisPad → Third-party licenses shows the licenses of the components FerrisPad is built from, and `FerrisPad --licenses` prints them. The Windows .zip and the macOS app carry them as `THIRD-PARTY-NOTICES.md`, and the .deb package as its copyright file.

### Changed
- **Tab Bar Text Size**: The tab bar's text is larger by default, 13 pt instead of 11, and File → Settings → Tab Bar Text Size sets it from 10 to 20. The tabs, group labels, close marks, the new-tab button and the bar's height all scale with it, and a change applies as soon as you save the settings. To get the previous size back, set it to 11.
- **Unsaved-Changes Dot**: A tab with unsaved changes shows its dot where the close mark (×) is, instead of before its name. With the pointer on the dot, the close mark comes back, and a click closes the tab, asking about the unsaved changes as before. A tab keeps the same width while you edit, so the tabs next to it no longer shift.

### Fixed
- **Windows Without the Visual C++ Runtime**: FerrisPad starts on a Windows PC that does not have the Visual C++ runtime installed, such as a fresh Windows 11. Before, it closed at once, or Windows reported that `VCRUNTIME140.dll` was not found. The runtime is now built into `FerrisPad.exe`.
- **Window Minimum Size**: The window can no longer be made so small that the tab bar's buttons overlap or the menus are cut off. It stops at the size where the menu bar up to Help, the tab bar, the status bar and a few lines of text fit.
- **Live Resize**: While the window is being resized, the tab bar, the terminal, the split view and the start page follow at once. Before, on macOS, they kept their old place until the mouse was released.
- **Unsaved Text With Tabs Off**: With tabs turned off, File → New and File → Open ask before discarding unsaved changes. Before, the text was replaced without a prompt.
- **Unreadable Settings**: When `settings.json` cannot be read (for example, it is not valid UTF-8, or not readable), FerrisPad no longer replaces it with the defaults. It starts from the defaults, Settings says so, and saving asks before replacing the file.
- **Typing a Font Size**: In Settings and in the font picker, a font size can be typed digit by digit: typing 18 gives 18. Before, the first digit was corrected at once, so sizes from 10 to 59 could not be typed in order.
- **Ctrl+Tab While Typing**: Ctrl+Tab and Ctrl+Shift+Tab (File → Next Tab and Previous Tab) switch tabs while the cursor is in the text. Before, they typed a tab character into the document instead.
- **Tab Bar Corners on Windows**: The rounded corners of the tab bar's tabs and group labels no longer show pale dots where they meet the straight edges.

## [0.9.11-rc.1] - 2026-11-29

Release candidate: it is published as a GitHub pre-release only. The website, FlatPark and the in-app updater on the stable channel stay on 0.9.10.

### Added
- **Recent Files**: File → Open Recent lists the last 10 files you opened or saved as, most recent first, with Clear Recent at the end. The start page's Recent Files card shows the first four. Picking a file that no longer exists removes it from the list. On the first start after the upgrade, the list begins with the files of your saved sessions.

### Changed
- **Tab Bar**: The tab bar follows the editor preview on ferrispad.com. Tabs are as wide as their name, with a thinner close mark, and tab groups and the new-tab button are more compact. When the tabs don't fit, the longest names are shortened first. The tab, close mark or button under the pointer is now highlighted. Before, the tab bar showed no hover at all.
- **Start Page**: In a narrow window the start page shows one column, and in a short window it scrolls, instead of cutting off its content. While it is shown, the window can't be made smaller than that one column.
- **File Tree**: The selected row is clearly visible on every theme and keeps its git-status color. The git-status colors (modified, added, conflict, ignored) are readable on every built-in theme. On dark themes, the boxes that open and close folders show their + and −. Before, they were plain white squares.
- **Large Files**: Syntax highlighting repaints only the part of the editor it changed. Typing in an 8 MB one-line file takes about 40% less work per key, and opening an 8 MB file with many lines about 45% less.

### Fixed
- **Unsaved Text With Two Windows**: With session restore on and two FerrisPad windows on one session, a window's unsaved text is no longer lost when the other window saves the session. This resolves 0.9.10's known issue "Unsaved Text After Closing One of Two Windows".
- **Active Tab After Restore**: Restoring a session reopens the tab that was active when FerrisPad was closed. Before, the last tab was always active.
- **Markdown Preview in Flatpak**: View → Preview in Browser (Ctrl+M) opens the page in your browser in the Flatpak too. Before, nothing happened.
- **Status Bar Crash**: A long file path with accented or other non-ASCII characters (é, ß, 日本) no longer crashes FerrisPad when the status bar shortens it.
- **Tab Labels**: Two open documents never share a tab label. A file named "Untitled" next to a new untitled document, or a file saved under the name of another open file, shows its folder, as in "Untitled (notes)".
- **Dialog Labels**: Labels in the dialogs are sized from the actual font, so they are no longer cut off or run into their fields, also with a larger desktop font. This fixes, for example, "Session name:" in New Session and "Skip This Version" in the update dialog.
- **Tab Group Names**: A tab group's name shows as typed in the tab's right-click menu, also when it contains `/`, `&` or starts with `_`. Before, a `/` split it into submenus.

## [0.9.10] - 2026-11-27

FerrisPad 0.9.10 adds custom editor themes, a current-line highlight and a remembered window size. It hardens the plugin sandbox and fixes stalls on files with very long lines, along with the other fixes below.

### Security
- **Plugin File Sandbox**: A plugin can no longer reach files outside the project folder through a symbolic link inside it. Every plugin file operation checks the real location of the path on disk. When a plugin asks FerrisPad to open a file, FerrisPad opens the path it checked.
- **Approved Plugin Commands**: A plugin can no longer change what an approved command runs. Plugins can't write into executable files or into a `.git` folder, and they can't delete or move the project folder or a folder that holds `.git`.
- **Plugin Program Paths**: When an approved command is given as a path, it must be an executable inside the project folder or your home folder. A program with an approved name in any other folder, for example `/tmp`, is refused, and so are ambiguous program paths on Windows.
- **Web-Only Links**: The documentation link of a plugin diagnostic (opened with a double-click) and the "Details" button in the Plugin Manager open only web addresses (`http` and `https`).
- **Dependency Updates**: Updated `serde` (1.0.229), `serde_json` (1.0.154), `similar` (3.2.1), `sha2` (0.11.1) and, on macOS, `objc2` (0.6.5).

### Added
- **Custom Editor Themes**: Settings → Manage themes… opens a theme manager. Duplicate a built-in theme, then change its editor colors (background, text, caret, selection, line numbers and their background, current line) with a live preview; Cancel restores the previous look. Custom themes can be renamed, deleted, or imported from `.tmTheme` files. Built-in themes stay read-only.
- **Current-Line Highlight**: The line with the cursor has a subtle background band, on by default. Turn it off with View → Toggle Current Line Highlight.
- **Window Size Remembered**: FerrisPad reopens with the size, position and maximized state the window had when it was closed. On Wayland the compositor still chooses the position.

### Changed
- **Selection Color**: The editor selection is blue in every built-in syntax theme, light and dark, instead of a faint tint of the background that was hard to see on some themes. Selected text that would be hard to read on the blue is drawn in black or white.
- **FLTK 1.5.24**: The GUI toolkit is updated from fltk-rs 1.5.14 to 1.5.24. It brings FLTK 1.4 maintenance fixes, including safer memory handling of widget callbacks, and drops the unmaintained `ttf-parser` dependency. On X11, text may sit slightly lower (less than a pixel) than in 0.9.9.

### Fixed
- **Long Lines**: Files with very long lines, such as minified JavaScript, no longer stall FerrisPad when they are opened or edited. Lines longer than 16 KB are shown without syntax colors.
- **Unclosed Comments in Large Files**: Typing an unclosed `/*` or quote near the top of a large file no longer freezes the editor on every keystroke. The rest of the file is re-highlighted in steps.
- **Unsaved Changes on Close**: Closing the window with the title-bar ×, Alt+F4 or the taskbar now asks to save unsaved changes, like File → Quit. Before, with session restore off (the default), unsaved changes were lost.
- **Unsaved Text in Two Windows**: With session restore set to Full, two FerrisPad windows on the same session no longer mistake each other's untitled documents for one document because they share a name such as "Untitled". Before, that mix-up dropped one window's unsaved text from the session.
- **Settings File Defaults**: When `settings.json` is missing a setting, that setting gets its default value, and one invalid value no longer resets all settings. This changes one behavior: an old settings file without `"tabs_enabled"` now starts with tabs on, like a fresh install.
- **Markdown Preview After Restore**: Preview in Browser (Ctrl+M) is available right away when a restored `.md` file is the active tab. Before, you had to switch tabs first.
- **Unsaved Marker**: The window title shows "*" and the tab shows its dot as soon as a document changes.
- **Untitled Tab Numbers**: New tabs are numbered from "Untitled", using the lowest free number. Before, the first new tab was "Untitled 2".
- **Line Numbers**: The line-number gutter is wide enough for the largest line number. Before, long files showed cut-off numbers.
- **System Dark Mode on Linux**: The "System default" theme detects GNOME's dark mode through the XDG desktop portal, also inside Flatpak and nix shells.
- **Settings Dialog Layout**: Labels in the Settings dialog no longer get cut off or run into their fields with wider desktop fonts. On small screens the dialog scrolls, and Save and Cancel stay visible.
- **Dialog Lists**: The selected row of dialog lists is clearly visible in light and dark themes.
- **Dialog Inputs**: Every dialog input uses the theme's selection and cursor colors. For example, the Large Files fields in Settings no longer select text in navy blue.

### Note
- **System Appearance Changes**: When you switch your system between light and dark, FerrisPad picks up the change at its next start or when you press Save in Settings. FerrisPad does not watch the system in the background, so it uses no CPU when idle.
- **Known Issue, Unsaved Text After Closing One of Two Windows**: With session restore set to Full, if you close a window that has unsaved text and then keep working in another window on the same session (editing, or opening, saving or closing files), the closed window's unsaved text may not come back at the next start, and its tabs may not reopen. To keep the text, save it to a file before closing that window.

## [0.9.10-rc.3] - 2026-11-27

Third release candidate, published as a GitHub pre-release only. It has everything in [0.9.10-rc.2](https://github.com/fedro86/ferrispad/releases/tag/0.9.10-rc.2) and adds plugin security hardening and the fixes below. The website, FlatPark and the in-app updater on the stable channel stay on 0.9.9.

### Security
- **Plugin File Sandbox**: A plugin can no longer reach files outside the project folder through a symbolic link inside it. Every plugin file operation checks the real location of the path on disk. When a plugin asks FerrisPad to open a file, FerrisPad opens the path it checked.
- **Approved Plugin Commands**: A plugin can no longer change what an approved command runs. Plugins can't write into executable files or into a `.git` folder, and they can't delete or move the project folder or a folder that holds `.git`.
- **Plugin Program Paths**: When an approved command is given as a path, it must be an executable inside the project folder or your home folder. A program with an approved name in any other folder, for example `/tmp`, is refused, and so are ambiguous program paths on Windows.
- **Web-Only Links**: The documentation link of a plugin diagnostic (opened with a double-click) and the "Details" button in the Plugin Manager open only web addresses (`http` and `https`).
- **Dependency Updates**: Updated `serde` (1.0.229), `serde_json` (1.0.154), `similar` (3.2.1), `sha2` (0.11.1) and, on macOS, `objc2` (0.6.5).

### Fixed
- **Long Lines**: Files with very long lines, such as minified JavaScript, no longer stall FerrisPad when they are opened or edited. Lines longer than 16 KB are shown without syntax colors.
- **Unclosed Comments in Large Files**: Typing an unclosed `/*` or quote near the top of a large file no longer freezes the editor on every keystroke. The rest of the file is re-highlighted in steps.
- **Unsaved Text in Two Windows**: With session restore set to Full, when two FerrisPad windows on the same session are closed one after the other, the unsaved untitled text of both comes back at the next start. Before, only the text of the window closed last came back.
- **Markdown Preview After Restore**: Preview in Browser (Ctrl+M) is available right away when a restored `.md` file is the active tab. Before, you had to switch tabs first.
- **Unsaved Marker**: The window title shows "*" and the tab shows its dot as soon as a document changes.
- **Untitled Tab Numbers**: New tabs are numbered from "Untitled", using the lowest free number. Before, the first new tab was "Untitled 2".
- **Line Numbers**: The line-number gutter is wide enough for the largest line number. Before, long files showed cut-off numbers.
- **Black in the Theme Manager**: The color `#000000` is drawn black. Before, it showed light gray in dark mode.
- **Dialog Lists**: The selected row of dialog lists is clearly visible in light and dark themes.
- **Dialog Inputs**: Every dialog input uses the theme's selection and cursor colors. For example, the Large Files fields in Settings no longer select text in navy blue.
- **System Dark Mode on Linux**: The "System default" theme detects GNOME's dark mode through the XDG desktop portal, also inside Flatpak and nix shells.
- **Settings File Defaults**: When `settings.json` is missing a setting, that setting gets its default value, and one invalid value no longer resets all settings. This changes one behavior: an old settings file without `"tabs_enabled"` now starts with tabs on, like a fresh install.

### Note
- **System Appearance Changes**: When you switch your system between light and dark, FerrisPad picks up the change at its next start or when you press Save in Settings. FerrisPad does not watch the system in the background, so it uses no CPU when idle.

## [0.9.10-rc.2] - 2026-11-26

Second release candidate, published as a GitHub pre-release only. It has the same features and fixes as [0.9.10-rc.1](https://github.com/fedro86/ferrispad/releases/tag/0.9.10-rc.1) (custom editor themes, current-line highlight, remembered window size, blue selection, save prompt on title-bar close, Settings layout) and adds the Windows build that rc.1 was missing. The website, FlatPark and the in-app updater on the stable channel stay on 0.9.9.

### Fixed
- **Windows Build**: The Windows binaries are back. GitHub's Windows build machines moved to a newer Microsoft C++ compiler (MSVC 14.52), which could not compile the FLTK version FerrisPad used, so 0.9.10-rc.1 shipped without Windows downloads.

### Changed
- **FLTK 1.5.24**: The GUI toolkit is updated from fltk-rs 1.5.14 to 1.5.24. It brings FLTK 1.4 maintenance fixes, including safer memory handling of widget callbacks, and drops the unmaintained `ttf-parser` dependency. On X11, text may sit slightly lower (less than a pixel) than in rc.1.

## [0.9.10-rc.1] - 2026-11-26

Release candidate: it is published as a GitHub pre-release only. The website, FlatPark and the in-app updater on the stable channel stay on 0.9.9.

### Added
- **Custom Editor Themes**: Settings → Manage themes… opens a theme manager. Duplicate a built-in theme, then change its editor colors (background, text, caret, selection, line numbers and their background, current line) with a live preview; Cancel restores the previous look. Custom themes can be renamed, deleted, or imported from `.tmTheme` files. Built-in themes stay read-only.
- **Current-Line Highlight**: The line with the cursor has a subtle background band, on by default. Turn it off with View → Toggle Current Line Highlight.
- **Window Size Remembered**: FerrisPad reopens with the size, position and maximized state the window had when it was closed. On Wayland the compositor still chooses the position.

### Changed
- **Selection Color**: The editor selection is blue in every syntax theme, light and dark, instead of a faint tint of the background that was hard to see on some themes. Selected text that would be hard to read on the blue is drawn in black or white.

### Fixed
- **Unsaved Changes on Close**: Closing the window with the title-bar ×, Alt+F4 or the taskbar now asks to save unsaved changes, like File → Quit. Before, with session restore off (the default), unsaved changes were lost.
- **Settings Dialog Layout**: Labels in the Settings dialog no longer get cut off or run into their fields with wider desktop fonts. On small screens the dialog scrolls, and Save and Cancel stay visible.

## [0.9.9] - 2026-11-07

### Fixed
- **Preview in Browser on Windows**: Preview in Browser no longer fails on Windows when a folder in the path to the preview file has square brackets in its name.

### Changed
- **Dependency Updates**: Updated `toml` (1.x), `dirs` (7), `open` (5.4), `memmap2` and `pulldown-cmark`. Settings, sessions and installed plugins are read as before, and the Linux binary is about 180 KB smaller.

## [0.9.8] - 2026-10-20

### Added
- **ARM64 Linux Builds**: Releases now include an ARM64 (aarch64) Linux binary and `.deb`, signed like the other builds, and the in-app updater uses them on ARM64 Linux.
- **Flatpak on FlatPark**: FerrisPad is available as a Flatpak from [FlatPark](https://flatpark.org/apps/com.ferrispad.FerrisPad/) for Fedora, Arch, openSUSE and other distributions. It installs the official release binary and updates with `flatpak update`.

### Fixed
- **Updates on Other Architectures**: The in-app updater no longer offers a binary built for a different CPU architecture. Before, FerrisPad built from source on ARM64 Linux was offered the x86_64 binary, which would not start after the update. When no binary is published for your platform, the update dialog links to the release page instead.
- **Update Dialog in Flatpak**: Inside a Flatpak, the update dialog no longer says updates come from Flathub. It points to `flatpak update` or your software store.

### Changed
- **Tagline**: The About dialog, `--help`, the desktop entry and the package description now read "A minimalist text editor written in Rust".

## [0.9.7] - 2026-10-20

### Fixed
- **Escape No Longer Closes the Editor**: Pressing Escape in the editor no longer hides the main window. Before, with unsaved changes FerrisPad kept running with no window left to return to. Escape still closes dialogs such as Find.

## [0.9.6] - 2026-10-19

### Security
- **Plugin Terminal Commands**: A plugin allowed to run one terminal command can no longer run anything else through that command's arguments or working directory.
- **Plugin File Sandbox**: Plugins can no longer create or write files outside their project folder.
- **Plugin Isolation**: Each plugin now runs in its own Lua environment. One plugin can no longer read another plugin's globals or change the `string`, `table` and `math` libraries other plugins use.
- **Plugin Limits**: The plugin instruction and memory limits can no longer be bypassed. Plugin hooks and commands get a time limit, so a stuck plugin can't freeze the editor. Deeply nested plugin data, very large plugin diffs and symlink loops in plugin folder scans are bounded instead of crashing or hanging the editor.
- **Plugin Registry**: Install folder names from the plugin registry are sanitised, so a registry entry can't install files outside the plugins folder. Plugin downloads are size-capped while they stream, on both the official and the community install path.
- **Terminal**: Fixed a memory-safety bug that could crash the editor when input reached the terminal after it was closed. Crafted escape sequences (for example from `cat`-ing a hostile file) can no longer freeze the terminal, and scrollback is now a real ring buffer.
- **TLS Stack Upgrade**: Update checks and plugin downloads now use `rustls` 0.23 with `rustls-webpki` 0.103.15. This clears the open `rustls-webpki` and `rustls` security advisories.
- **Editor Context File**: The file that shares your current selection with MCP agents (`editor-context.txt`) is now readable only by your user, and it is also removed when FerrisPad exits after an internal error.

### Added
- **Cancel Large-File Loading**: The "Loading File" progress dialog has a Cancel button, and it now follows the active theme like every other dialog.
- **Flatpak Packaging**: A Flatpak manifest and AppStream metadata live in `packaging/flatpak/`. Inside a Flatpak the in-app updater is turned off, because updates come from the software store.

### Fixed
- **Shortcuts with Mismatched Keyboard Layouts**: When the physical keyboard and the active layout differ (for example an AZERTY keyboard typing in a US layout), Ctrl+letter shortcuts now run the command for the letter you typed. Before, Ctrl+Z could close the tab (Ctrl+W), Ctrl+A could quit (Ctrl+Q), and Ctrl+M did nothing.
- **Open a Missing File from the Command Line**: `FerrisPad notes.txt` for a file that doesn't exist yet opens an empty tab bound to that path, and the file is created on the first save. Before, it showed an error.
- **Plugin Dialog Hangs**: Closing the main window while Plugin Settings or Plugin Config is open no longer leaves FerrisPad hung.
- **Live Theme Preview**: Changing the theme or dark mode in Settings previews the new colors on the whole window (tab bar, status bar, terminal, split view, tree, diagnostics), and Cancel restores everything. After OK, every open panel is re-themed, and the menu text color follows the same rule at startup and on every theme change.
- **Fallback File Chooser**: When the GTK file dialog isn't available, File → Open/Save uses zenity if it is installed. Otherwise FerrisPad's own fallback chooser now follows the theme, and its selected row is readable.
- **Regex Find**: `^`, `$` and `\b` now match against the whole document instead of treating the cursor as the start or end of the text. Patterns that can match empty text (`^`, `a*`) move forward on Find Next instead of getting stuck.
- **Find Next / Find Previous**: Switching direction moves to the adjacent match on the first press, instead of selecting the current match again.
- **Case-Insensitive Find & Replace**: Matches and replacements land on the right text in documents with characters whose lowercase form has a different length (such as `İ` or `ẞ`). Before, replace could change the wrong text or crash.
- **Large CRLF Files**: Saving an edited tail of a large file with Windows (CRLF) line endings no longer writes at the wrong position and truncates the file.
- **Sessions**: A FerrisPad window with only unsaved untitled tabs no longer wipes the saved session of another FerrisPad window. The session lock now also works on macOS and Windows.
- **Crash Fixes**: No more crashes when a tab closes while you drag tabs, when the terminal divider is dragged while a window closes, or when a long non-ASCII value is shown in the YAML tree view.
- **Split View Height**: Toggling the split view mode keeps the height you dragged.
- **Tab Bar**: The `+` button no longer stays highlighted after it moves away from the pointer.
- **Tree Panel Icons**: A plugin tree item with no icon stays without an icon when you filter the tree.
- **Plugin Manager**: Rows line up the same way in the Installed, Available and Community tabs.
- **Plugin Updates**: Update checks compare full semantic versions, so pre-release plugin versions are ordered correctly.
- **Dialog Buttons**: Cancel/Close buttons in the large-file and read-only viewer dialogs use the same shade as in every other dialog.

### Changed
- **HTTP Client**: Update checks and plugin downloads now use `ureq` 3.4 with `rustls` on the `ring` crypto provider, replacing `minreq`. Only HTTPS is accepted, also on every redirect: a redirect to plain HTTP is refused. At most 10 redirects are followed, and the standard proxy variables (`HTTPS_PROXY`, `ALL_PROXY`, `NO_PROXY`) are honoured. The binary is about 1 MB larger.
- **Regex Case Folding**: With "Match case" off, regex search folds ASCII letters only (`café` does not find `CAFÉ`). The Find and Find & Replace dialogs say so with a "(case folding: ASCII only)" hint. Plain search still folds all letters.
- **Themed Popups Everywhere**: All message, confirmation and input popups (unsaved changes, errors, rename tab group and more) now use the active theme instead of FLTK's grey defaults.
- **Plugin Source Check**: The static scan of plugin source code is now an advisory check. It no longer silently blocks legitimate plugins (for example ones with a variable named `MY_GROUP`), and it warns about more risky patterns. Plugin safety is enforced by the runtime sandbox and signature checks.
- **Building from Source**: The README and build guide list the Wayland development packages needed to build, and a Nix flake provides the full development environment.

## [0.9.5] - 2026-06-05

### Added
- **Font Picker**: New `View > Font > Choose Font…` dialog enumerates installed system fonts via fontconfig, with themed selection colors and full keyboard navigation. Closes #27.
- **Active Font Size Marker**: `View > Font Size` submenu marks the current size with `← current`.
- **Regex Search and Replace**: `Use regex` toggle in Find and Find & Replace dialogs (Rust `regex` syntax). Replacements support capture references (`$1`, `${name}`); invalid patterns surface a themed error inline.
- **Start Page**: New welcome view shown when no tabs are open, with quick actions and an embedded changelog card. Two-column layout, scaled for readability.
- **Named Sessions**: Session Picker dialog (`File > Sessions…`) for managing per-project sessions — switch the current window to a session, open a session in a new window, create or delete sessions. Lock detection prevents opening the same session in two instances.
- **MCP Diff Tools for Claude Code**: New `show_diff`, `preview_edit`, and `reload_file` MCP methods for interactive review of agent-proposed edits. Diff view auto-scrolls to the first changed line and renders colored markers in the scrollbar gutter.
- **Improved Terminal Input**: Better keyboard handling and clipboard paste in the embedded terminal.

### Fixed
- **Update Available Dialog on Wayland**: The "Update Available" dialog opened from the update banner no longer freezes the UI. `make_modal(true)` on a freshly created window left the dialog undecorated and ungrabbed on Wayland/GNOME (and stopped the parent window from receiving input — menu bar, tab bar, and the dialog's own buttons all stopped responding). Now uses the same parent-centering pattern as the session picker and font picker.
- **Font Picker on Wayland**: Full font catalog now appears, the dialog uses the active syntax theme, and keyboard navigation works reliably.
- **Tree Panel Freeze on Windows**: Reduced UI hitch when first opening the file explorer.
- **File Explorer OOM**: Prevent out-of-memory on very large project directories.
- **Session Dialog Centering**: Session-related dialogs now center on the parent window reliably under Wayland.
- **Dialog Backgrounds**: Lightened dialog backgrounds for better contrast in both dark and light themes.
- **Diff Scrollbar Markers**: Markers now drawn via the `content_row` draw callback (correct positions on resize/scroll).
- **PTY Login Shell**: Wrap PTY commands in a login shell so terminal works correctly when launched from the desktop entry.
- **Preview Directory**: Ensure preview output directory exists before writing.

### Changed
- **Theme & Accent System**: Reworked theme colors and accent system, with dark-mode polish across dialogs and panels.
- **README**: Architecture tree, line counts, and feature list refreshed for 0.9.5.
- **Removed CNAME**: Dropped the GitHub Pages CNAME file from the repo.
- **Dependencies**: Bumped `pulldown-cmark` 0.12.2 → 0.13.3, `dirs` 5.0.1 → 6.0.0, `serde_json` 1.0.145 → 1.0.149, `open` 5.3.2 → 5.3.3.

## [0.9.5-rc.2] - 2026-05-11

### Fixed
- **Update Available Dialog on Wayland**: The "Update Available" dialog opened from the update banner no longer freezes the UI. `make_modal(true)` on a freshly created window left the dialog undecorated and ungrabbed on Wayland/GNOME (and stopped the parent window from receiving input — menu bar, tab bar, and the dialog's own buttons all stopped responding). Now uses the same parent-centering pattern as the session picker and font picker.

## [0.9.5-rc.1] - 2026-05-09

### Added
- **Font Picker**: New `View > Font > Choose Font…` dialog enumerates installed system fonts via fontconfig, with themed selection colors and full keyboard navigation. Closes #27.
- **Active Font Size Marker**: `View > Font Size` submenu marks the current size with `← current`.
- **Regex Search and Replace**: `Use regex` toggle in Find and Find & Replace dialogs (Rust `regex` syntax). Replacements support capture references (`$1`, `${name}`); invalid patterns surface a themed error inline.
- **Start Page**: New welcome view shown when no tabs are open, with quick actions and an embedded changelog card. Two-column layout, scaled for readability.
- **Named Sessions**: Session Picker dialog (`File > Sessions…`) for managing per-project sessions — switch the current window to a session, open a session in a new window, create or delete sessions. Lock detection prevents opening the same session in two instances.
- **MCP Diff Tools for Claude Code**: New `show_diff`, `preview_edit`, and `reload_file` MCP methods for interactive review of agent-proposed edits. Diff view auto-scrolls to the first changed line and renders colored markers in the scrollbar gutter.
- **Improved Terminal Input**: Better keyboard handling and clipboard paste in the embedded terminal.

### Fixed
- **Font Picker on Wayland**: Full font catalog now appears, the dialog uses the active syntax theme, and keyboard navigation works reliably.
- **Tree Panel Freeze on Windows**: Reduced UI hitch when first opening the file explorer.
- **File Explorer OOM**: Prevent out-of-memory on very large project directories.
- **Session Dialog Centering**: Session-related dialogs now center on the parent window reliably under Wayland.
- **Dialog Backgrounds**: Lightened dialog backgrounds for better contrast in both dark and light themes.
- **Diff Scrollbar Markers**: Markers now drawn via the `content_row` draw callback (correct positions on resize/scroll).
- **PTY Login Shell**: Wrap PTY commands in a login shell so terminal works correctly when launched from the desktop entry.
- **Preview Directory**: Ensure preview output directory exists before writing.

### Changed
- **Theme & Accent System**: Reworked theme colors and accent system, with dark-mode polish across dialogs and panels.
- **README**: Architecture tree, line counts, and feature list refreshed for 0.9.5.
- **Removed CNAME**: Dropped the GitHub Pages CNAME file from the repo.
- **Dependencies**: Bumped `pulldown-cmark` 0.12.2 → 0.13.3, `dirs` 5.0.1 → 6.0.0, `serde_json` 1.0.145 → 1.0.149, `open` 5.3.2 → 5.3.3.

## [0.9.4] - 2026-04-03

### Added
- **Windows Title Bar Theming**: Title bar color derived from syntax theme via DWMWA_CAPTION_COLOR (Windows 11+).
- **macOS Theme-Aware Title Bar**: Title bar color and custom centered title that follow the active syntax theme.
- **Themed Titlebar, Icon, and Selection Color for All Dialogs**: Consistent icon, titlebar, and selection styling across every dialog.
- **Read-Only Viewer "Open (editable)" Button**: Large-file read-only viewer now offers a button to open the file in the editor.
- **Save Tail/Chunk Edits**: Edits made to a tail or chunk of a large file are saved back to the correct position in the original file.
- **Lazy-Loading Tree View**: On-demand expansion replaces full recursive scan, improving startup for large directories.
- **Relative File Path in Status Bar**: Status bar now shows the file path relative to the workspace root.
- **Structured CLI Argument Parsing**: `--help`, `--version`, `--line`, and multi-file arguments with proper parsing.
- **Disambiguated Tab Names**: Same-named files show parent directory to distinguish them; workspace root detection fixed.
- **File Reload Shortcuts & Focus Detection**: Reload files on focus return and via keyboard shortcuts when external changes are detected.
- **Deleted File Handling**: Gracefully handles deleted files and refreshes tree on focus.
- **Dependabot**: Weekly Cargo dependency updates via GitHub Dependabot.

### Fixed
- **Consistent Dialog Theming**: All dialogs (update, plugin permissions, info/error popups) now use DialogTheme instead of hardcoded or FLTK default colors.
- **Error Color Standardization**: Replaced hardcoded error colors across plugin config, shortcut, and plugin manager dialogs with `DialogTheme::error_color()`.
- **Read-Only Viewer Scrollbar**: Fixed horizontal scrollbar and inconsistent styling in the read-only viewer.
- **Status Bar Clipping**: Fixed Ln/Col text clipped on the right edge of the status bar.
- **Plugin Hook Large Files**: Plugin hooks no longer read the entire file when opening a tail/chunk of large files.
- **False Dirty Flags**: Prevented FLTK modify callback side effects (e.g. `set_tab_distance`) from marking documents as dirty.
- **macOS Title Label**: Custom title label not updating on file open/switch.
- **objc2 Migration**: Migrated from objc 0.2 to objc2 0.5 to eliminate `unexpected_cfgs` warnings.
- **Status Bar Theme Update**: Status bar not updating on theme change via settings dialog.
- **Dialog Theming (rc.1)**: Applied `DialogTheme` to Find, Replace, Go To Line, and shortcut dialogs; theme-aware selection colors for plugin config and settings dialogs.
- **Tab Group Collapse**: Auto-expand collapsed group when switching to a tab inside it; removed 2px gap below collapsed group chip.
- **Plugin Lint Results**: Propagate `had_lint_results` in the selected-plugins code path.
- **`use_spaces` Setting**: Added missing `use_spaces` editor setting.
- **Registry Rate Limits**: Plugin registry now caches responses and handles HTTP 429 gracefully.
- **VTE 0.15 API**: Adapted to vte 0.15 API (`advance` takes `&[u8]` instead of `u8`).

### Changed
- Developer-focused README with updated architecture tree and fixed installation scripts.
- Bumped dependencies: similar 3.0.0, sha2 0.11.0, vte 0.15.0, tempfile 3.27.0, thiserror 2.0.18.

### Security
- **Hardened Plugin Sandbox**: Restricted `terminal_view` and `_G` access in Lua plugins.
- **Preview URL Whitelist**: Added URL scheme whitelist and Content Security Policy to prevent protocol-handler RCE.

## [0.9.4-rc.2] - 2026-04-01

### Added
- **macOS Theme-Aware Title Bar**: Title bar color and custom centered title that follow the active theme.

### Fixed
- **macOS Title Label**: Custom title label not updating on file open/switch.
- **objc2 Migration**: Migrated from objc 0.2 to objc2 0.5 to eliminate `unexpected_cfgs` warnings.
- **Status Bar Theme Update**: Status bar not updating on theme change via settings dialog.

### Changed
- **README**: Developer-focused README with updated architecture tree and fixed installation scripts.

## [0.9.4-rc.1] - 2026-03-28

### Added
- **Lazy-Loading Tree View**: On-demand expansion replaces full recursive scan, improving startup for large directories.
- **Relative File Path in Status Bar**: Status bar now shows the file path relative to the workspace root.
- **Structured CLI Argument Parsing**: `--help`, `--version`, `--line`, and multi-file arguments with proper parsing.
- **Disambiguated Tab Names**: Same-named files show parent directory to distinguish them; workspace root detection fixed.
- **File Reload Shortcuts & Focus Detection**: Reload files on focus return and via keyboard shortcuts when external changes are detected.
- **Deleted File Handling**: Gracefully handles deleted files and refreshes tree on focus.

### Fixed
- **Dialog Theming**: Applied `DialogTheme` to Find, Replace, Go To Line, and shortcut dialogs.
- **Selection Colors**: Plugin config and settings dialogs now use theme-aware selection colors.
- **Tab Group Collapse**: Auto-expand collapsed group when switching to a tab inside it; removed 2px gap below collapsed group chip.
- **Plugin Lint Results**: Propagate `had_lint_results` in the selected-plugins code path.
- **`use_spaces` Setting**: Added missing `use_spaces` editor setting.
- **Registry Rate Limits**: Plugin registry now caches responses and handles HTTP 429 gracefully.

### Security
- **Hardened Plugin Sandbox**: Restricted `terminal_view` and `_G` access in Lua plugins.
- **Preview URL Whitelist**: Added URL scheme whitelist and Content Security Policy to prevent protocol-handler RCE.

## [0.9.3] - 2026-03-23

### Added
- **Embedded Terminal Panel**: PTY-backed terminal with VTE parsing, SGR colors, reverse video support, and automatic window resize when panel opens.
- **MCP Server**: AI tool integration via stdio transport (`--mcp-server` flag) with `refresh_tree` tool for file explorer updates.
- **`setup_mcp_config` Plugin API**: Plugins can write `.mcp.json` project configs; auto-appends to `.gitignore`.
- **Community Plugins**: Three-tier trust model (Official, Community, Manual) with git tag pinning and mandatory SHA-256 checksums.
- **Community Plugin Install Dialog**: Checksum-verified installation flow for community plugins.
- **Plugin Manager Search**: Search bars in all three tabs (Installed, Official, Community).
- **Status Bar**: Displays cursor position and file information.
- **Editor Context Service**: Provides structured editor state for MCP tools and plugins.
- **`git_status` API Enhancement**: Plugin API now includes gitignored files.

### Fixed
- **Plugin Manager**: Install-then-uninstall in same session now works correctly.
- **Plugin Permissions**: Permissions checked immediately after installing from plugin manager.
- **macOS**: Plugin manager tabs no longer show empty.
- **Windows**: Centered plus sign in new tab button; removed black crab emoji from title bar; rounded window icon.
- **Windows Titlebar**: Guard `set_windows_titlebar_theme` against pre-show null handle.
- **Theme-Aware Dropdowns**: Syntax theme dropdowns use theme-aware selection color.
- **Window Icon**: Use pre-rendered 32x32 icon instead of decompressing 1024x1024 source.
- **Search Input Cursor**: Preserve cursor position in search inputs using `super_draw` for placeholder.
- **Terminal Resize**: Terminal panel resizes correctly on window resize.

### Changed
- Centralized divider width and color in `theme.rs`.
- Applied rustfmt formatting across codebase.
- Fixed clippy warnings.

## [0.9.2] - 2026-03-16

### Added
- **OnTextChanged Hook**: New plugin hook with 300ms debounce for reacting to text edits.
- **SplitPane Read-Only Mode**: Split view panels can now be set as read-only.
- **Integration Test Suite**: 8 new integration test suites (diff/highlights, Lua sandbox, plugin loading/security/verify chains, session roundtrip, settings persistence, shortcut registry).
- **Library Crate**: Exposed `ferris_pad` lib crate for integration testing.

### Fixed
- **Plugin Menu Entries on Global Disable**: Menu entries now properly disappear when plugins are globally disabled.
- **Format Menu Visual Update**: Font and size changes from the Format menu now visually update highlighted text immediately.

### Changed
- **Controller Extraction**: Split `AppState` from 2,799 → 1,053 lines (~62% reduction) by extracting FileController, HighlightController, WidgetController, PluginController, SessionController, and ViewController.
- **Dispatch Refactor**: Extracted grouped handler functions from `main.rs` into `dispatch.rs`, eliminating ~1,195 net lines of dead/duplicated code.
- **Lazy Syntect Loading**: Deferred syntax set initialization reduces idle RSS by ~10 MB (39 → 29 MB).
- **Plugin API Modularization**: Split `plugins/api.rs` into sub-modules (commands, editor, filesystem, sandbox).
- **Security Audit**: Audited plugin API against PHILOSOPHY.md and SECURITY.md; added SAFETY comments to all unsafe blocks.
- **Updated SECURITY.md**: Reflects v0.9.2 status — permission system, signed plugin downloads, and plugin manager all marked as done.
- Fixed all clippy warnings across the codebase.

## [0.9.1] - 2026-03-05

### Added
- **Lua Plugin System**: Full Lua 5.4 scripting with statically linked mlua, 8 synchronous hooks (`on_document_open`, `on_document_save`, `on_document_close`, `on_document_lint`, `on_highlight_request`, `on_widget_action`, `init`, `shutdown`).
- **Plugin Security Sandbox**: Path validation against project root, command approval flow, instruction counter limits, Lua garbage collection monitoring, and timeout enforcement.
- **Plugin Signature Verification**: ed25519 cryptographic signing and verification for plugins via `plugin-signer` tool.
- **Plugin Manager Dialog**: Browse, install, enable/disable, and configure plugins with cross-tab sync between Installed and Available tabs.
- **Plugin Configuration System**: Per-plugin settings with `string`, `number`, `boolean`, and `choice` types, validation rules, and live config dialogs.
- **Plugin Permission Approval Dialog**: Users explicitly approve plugin permissions (e.g., `run_command`) before granting access.
- **Plugin Auto-Update Checking**: Background version checks against remote plugin registry.
- **Plugin Menu Items**: Plugins can register menu actions with keyboard shortcuts.
- **Widget API for Plugins**: Split view (diff/suggestions with intraline highlighting) and tree view (file browser, YAML viewer) widgets created from Lua.
- **Plugin-Defined Context Menus**: Plugins can add context menu items to tree panel nodes.
- **Tree Panel**: File explorer with drag-and-drop file moves, search filtering, click-to-line, git status indicators (modified/added/conflict colors), and type indicators for YAML/JSON ({N} and [N] counts).
- **Split Panel**: Two-pane diff view with syntax highlighting, font matching, and resizable divider.
- **Diagnostic Panel**: Hover tooltips with fix suggestions, double-click to open docs URL, toast notifications for diagnostic events.
- **Plugin API**: `run_command`, `open_file`, `goto_line`, clipboard access, venv detection, cross-platform filesystem API, inline highlighting, custom RGB colors, line annotations, and gutter marks.
- **Key Shortcuts Dialog**: Centralized keyboard shortcut viewer replacing per-plugin shortcut fields.
- **Large File Handling**: Size validation to prevent crashes, tail mode for files >1.8GB, read-only viewer, progress dialog for 100MB+ files, memory-optimized loading.
- **Toast Notifications**: Non-blocking notifications for plugin events and diagnostics.
- **TOML Syntax Highlighting**: Added TOML to the supported syntax highlighting languages.
- **Flat Themed Scrollbars**: Applied to main editor and all dialogs.
- **Syntax Highlighting for Split View**: Diffs display with proper syntax coloring and font matching.
- **Independent Syntax Theme Selection**: Choose syntax theme independently with live preview.
- **Configurable Tab Size**: User-configurable tab width setting.
- **External Browser Markdown Preview**: Stable file naming for browser preview.
- **Persistent Tree View Flag**: File explorer stays open across tab switches.
- **Tree View Auto-Reopen**: Tree view reopens on tab switch with caching and deferred hooks.
- **Configurable Large File Thresholds**: Adjust large file size limits in Settings dialog.
- **"All Checks Passed" Feedback**: Manual lint triggers now show success confirmation.

### Fixed
- **Session Merge Resurrects Closed Tabs**: Tagging session.json with process ID prevents closed tabs from reappearing on next launch.
- **Clipboard Copy Path on Wayland**: Fixed Copy Path not working on Wayland sessions.
- **Plugin Shortcuts After Session Restore**: Shortcuts now work correctly after restoring a session.
- **Wayland Popup Menu Positioning**: Fixed RefCell panic in tab bar and proper popup anchoring.
- **Linting Fired for Any File Type**: Now correctly scopes linting to relevant file types.
- **Tab Bar Layout on Tree Panel Toggle**: Recalculates layout when tree panel shows/hides.
- **Tree Panel Themes**: Correct text color, flat selection style, and theme-derived selection color for dark/light modes.
- **Tree Panel Layout**: Fixed gaps, scrollbar style, header height, and nested folder duplication.
- **Tab Drag Between Groups**: Correctly joins target group when dragging tabs.
- **Tab Bar Overflow**: Added scroll arrows for overflow handling.
- **Temp File Duplicate Bug**: Fixed duplicate temp file creation.
- **Dark Mode Text Color**: Improved UI theming consistency.
- **Diagnostic Tooltip Updates**: Tooltip refreshes after clicking diagnostic item.
- **Dirty Flag on Tab Switch**: Fixed incorrect dirty flag state.
- **Plugin Manager Cross-Tab Sync**: Correct registry name format on uninstall, no ghost rows on update.
- **Success Diagnostic Bar Auto-Dismiss**: Diagnostic bar auto-dismisses and coexists with tree view.
- **Themed Scrollbar Corner Square**: Scrollbar corner now uses theme colors instead of FLTK default gray.

### Changed
- **Clean Architecture Reorganization**: Moved `src/app/` into domain/controllers/services/infrastructure/plugins layers.
- **Dialog Redesign**: Theme-derived colors with VSCode-style layout across all dialogs.
- **Flat Menu Bar**: Dynamic syntax theme colors applied to menu bar.
- **Plugin Manager UX**: Flat buttons, toggle switches, details button, per-action shortcuts.
- **Replaced reqwest with minreq**: Lighter HTTP client with rustls (no OpenSSL dependency).
- System font size used instead of hardcoded 14px.
- Disabled dotted visible focus indicator globally.

## [0.9.0] - 2026-02-19

### Added
- **Markdown Preview**: Live side-by-side preview for `.md` files with async image resizing. Toggle via View menu or settings.
- **Tab Groups**: Colored tab groups (Red, Orange, Yellow, Green, Blue, Purple, Grey) with group labels, collapse/expand into compact chips, right-click context menu for group management (create, rename, recolor, ungroup, close).
- **Drag-to-Group**: Drag a tab onto the center of another tab to group them. Drag to the edges to reorder. Visual feedback: 50% blended highlight for grouping, vertical insertion line for reordering.
- **Draggable Collapsed Groups**: Collapsed group chips can be dragged to reorder entire groups. Click-without-drag still toggles expand/collapse.
- **Group Reorder Protection**: Ungrouped tabs cannot be inserted between tabs of the same group; insertion point snaps to group boundary.
- **Crash-Safe Session Auto-Save**: Session auto-saves every 30 seconds so tabs survive task manager kills, crashes, and power loss.
- **"+" New Tab Button**: Quick new tab creation button in the tab bar.
- **Syntax Highlighting**: 50+ languages via syntect with oniguruma regex backend. Chunked non-blocking processing for large files with sparse checkpoints every 128 lines.
- **Tabbed Editing**: Custom-drawn tab bar with rounded top corners, shrink-to-fit sizing, per-tab close buttons, hover highlighting, middle-click close, and dark/light theme support.
- **Session Restore**: Three modes (Off, Saved Files Only, Full including unsaved content) with multi-instance session merging and schema versioning.
- **Select All** (Ctrl+A), **Find Previous** (Ctrl+Shift+G), **Go To Line** (Ctrl+G).
- **Dynamic Line Number Gutter**: Auto-sizes based on document line count.
- **macOS Dark Mode Detection** via `AppleInterfaceStyle` defaults key.
- **Windows Executable Metadata**: Version, description, and copyright via embedded resource manifest.

### Fixed
- **FLTK Widget Lifecycle Leaks**: Fixed modify callback, tile widget, and shared image cache leaks via direct FFI.
- **glibc Memory Not Returned**: Added targeted `malloc_trim(0)` calls after tab close and preview hide.
- **TextBuffer::text() Memory Leak**: Plugged 3.8MB/call leak via `buffer_text_no_leak()` helper.
- **Find No Longer Marks Document as Dirty**: Dirty flag only sets on actual text changes, not selection changes.
- **Memory Leaks in Syntax Highlighting**: Reduced highlighting memory from 290MB to 63MB on large files.
- **Native File Dialogs Restored**: Fixed regression that broke native file chooser on Linux.
- **Allow Closing App While Dialog is Open**: `run_dialog` checks `app::should_program_quit()`.

### Changed
- **Major Architecture Refactoring**: Decomposed monolithic `main.rs` into `src/app/` (business logic) and `src/ui/` (presentation) with message-passing event-driven architecture. ~5,200 lines across 28 files.
- Extracted `HighlightController`, `UpdateController`, `PreviewController`, `EditorContainer`, and `TabManager` from AppState.
- Added `thiserror`-based `AppError` enum for consistent error handling.
- Configured jemalloc dirty/muzzy decay to 0ms at startup for immediate page return.
- Updated README and website to reflect v0.9.0 feature set.

## [0.1.8] - 2026-02-12

### Added
- **Direct In-App Updates**: Download and install updates directly without visiting GitHub, with automatic backup and restart.
- **Edit Menu Enhancements**: Added Undo, Redo, Cut, Copy, and Paste with standard keyboard shortcuts.
- **Pre-release Channel Toggle**: Opt-in to beta/RC updates directly from the Settings dialog.
- **Native Wayland Support**: Enabled FLTK's Wayland backend for correct keyboard layout handling on Linux Wayland sessions.
- **Linux "Open With" Support**: Added `%f` to desktop entry so FerrisPad appears in the file manager's "Open With" dialog.
- **macOS File Association**: Associated FerrisPad with text files (.txt, .md, .rs, etc.) in Finder.
- **Website Enhancements**: "Feeling brave?" button for unstable releases with dual-track versioning.

### Fixed
- **Keyboard Layout on Wayland**: Resolved incorrect shortcut mapping when OS keyboard layout differed from hardware keyboard (e.g. AZERTY hardware with QWERTY configured).
- **Update Download Freeze**: Fixed silent error handling and thread-safety issues that caused the updater to freeze.
- **Update Banner Visibility**: Improved readability of the update notification in Dark Mode.
- **Dual Icon Bug**: Resolved issue where two icons appeared in the title bar on macOS and Windows.
- **Edit Menu Layout**: Removed extra vertical space and cleaned up item alignment.
- **Version Bump Script**: Hardened script to handle stable and unstable tracks independently.

### Technical
- Implemented robust self-replacement update strategy with automatic backup and restart.
- Switched to `app::awake_callback()` for thread-safe FLTK UI updates from background threads.
- Enhanced `Info.plist` generation in the macOS build process for better system integration.
- Improved CLI argument parser to reliably handle "Open With" file paths.

## [0.1.7] - 2026-02-09

### Added
- **Command-Line Argument Support**: Open files directly from the terminal or via OS "Open With"
  - Pass a file path as the first argument to FerrisPad to load it on startup
  - Automatic loading of files when double-clicked in file managers (macOS/Linux/Windows)
- **Robust Path Handling**: Improved safety when handling file paths
  - Safe conversion of non-UTF-8 paths to prevent application panics
  - Uses `to_string_lossy()` for handling paths from various character sets

### Technical
- Refactored file opening logic into a shared `open_file` helper function
- Modularized state management for easier extension of startup parameters

## [0.1.6] - 2025-10-03

### Added
- **Windows Dark Mode Detection**: Automatic system theme detection on Windows
  - Reads Windows Registry `AppsUseLightTheme` value
  - Respects Windows system dark/light mode preference
  - Content (editor, menus) automatically themes on startup
- **Windows Title Bar Theming**: Dark/light title bar support
  - Uses Windows DWM (Desktop Window Manager) API
  - Title bar matches application theme
  - Supports Windows 10 build 1809+ and Windows 11
  - Dual attribute ID support (19 and 20) for cross-version compatibility
  - Updates dynamically when theme changes via menu or settings

### Changed
- **Default Font**: Changed from Screen Bold to Courier for better readability
- Improved bump-version script to handle pre-release versions (e.g., 0.1.5-rc.1)
- Enhanced Windows security documentation with Defender exclusion instructions

### Fixed
- Version bump script now correctly updates download URLs for RC versions
- Windows Registry dark mode detection properly isolated to Windows platform
- Windows Defender quarantine workaround documented in README and website

### Technical
- Added platform-specific Windows dependencies:
  - `winreg` 0.52 (Windows Registry access)
  - `windows` 0.58 with `Win32_Foundation` and `Win32_Graphics_Dwm` features
- Implemented `set_windows_titlebar_theme()` function (Windows only)
  - Called after `window.show()` to ensure valid HWND
  - Uses `DwmSetWindowAttribute()` with both attribute IDs (19 and 20)
  - Graceful degradation on unsupported Windows versions
- Platform-conditional compilation with `#[cfg(target_os = "windows")]`
- Updated `detect_system_dark_mode()` with platform-specific blocks
- Cross-platform verification (builds on Windows and Linux targets)
- Comprehensive debugging documentation (32KB journey document)

### Platform Support
- Windows 11: Full support (dark mode + title bar)
- Windows 10 2004+: Full support (dark mode + title bar)
- Windows 10 1809-1903: Full support (dark mode + title bar via attribute 19)
- Windows 10 <1809: Dark mode detection only (no title bar theming)
- Linux: Unchanged (GNOME/GTK dark mode detection)
- macOS: Unchanged (defaults to light mode, detection planned for future)

## [0.1.5] - 2025-10-02

### Added
- **In-App Update Checker**: Privacy-first update notification system
  - Manual update check via Help → Check for Updates menu
  - Auto-check on startup (once per 24 hours, fully optional)
  - Notification banner when updates are available
  - Settings toggle to enable/disable auto-updates
  - GitHub API integration for release checking
  - Semantic version comparison
  - Background thread for non-blocking checks
  - No telemetry or tracking - only checks GitHub public API
- **About Dialog**: Standard application information
  - Help → About FerrisPad menu item
  - Displays version, copyright, license information
  - Project website and GitHub links
- **Privacy-First Design**: Complete transparency and user control
  - Update checker can be completely disabled
  - No personal data collection
  - No usage tracking or analytics
  - Open source and auditable code

### Changed
- Extended Settings dialog with Updates section
- Enhanced Help menu with About and Check for Updates items
- Updated website with privacy section and new features
- Improved README with privacy commitments and update checker documentation

### Fixed
- Settings dialog close button no longer closes entire application
- Proper event handling for modal dialogs

### Technical
- Added `src/updater.rs` module (267 lines)
  - GitHub API integration
  - Semantic versioning with semver crate
  - Background update checking
  - Thread-safe state management with Arc<Mutex<T>>
  - Comprehensive test coverage (12 unit tests)
- Extended `src/settings.rs` with update preferences
  - auto_check_updates field
  - update_channel (Stable/Beta)
  - last_update_check timestamp
  - skipped_versions list
  - Backward compatibility with old config files
- Enhanced `src/main.rs` (+288 lines)
  - Background update check on startup
  - Update notification banner
  - About dialog implementation
  - Manual check dialog
- Added dependencies:
  - reqwest (with rustls-tls for better portability)
  - semver (for version comparison)
  - open (for opening URLs in browser)
- Total test count: 18 unit tests (all passing)
- Comprehensive documentation (15 files, ~170 KB in docs/temp/0.1.5/)

## [0.1.4] - 2025-10-02

### Added
- **Find & Replace**: Full text search and replace functionality
  - Find dialog (Ctrl+F) with case-sensitive option
  - Find & Replace dialog (Ctrl+H) with Replace and Replace All
  - Automatic text highlighting and scroll to match
  - Wrap-around search when reaching end of document
- **Settings Persistence**: Save user preferences across sessions
  - Settings dialog accessible from File menu
  - Configure theme (Light/Dark/System Default)
  - Choose font (Screen Bold/Courier/Helvetica Mono)
  - Set font size (Small 12/Medium 16/Large 20)
  - Toggle line numbers and word wrap
  - Settings saved to JSON at cross-platform config location
  - Settings sync with View menu checkboxes
- **Multi-Format File Support**: Save files in various formats
  - Support for .txt, .md, .rs, .py, .json, .xml, .yaml, .toml, .ini, .cfg, .log
  - Clean dropdown menu with format categories
  - "All Files" option for any extension
- **Smart Save Functionality**:
  - Quick Save (Ctrl+S) - saves to existing file without dialog
  - Save As (Ctrl+Shift+S) - opens dialog for new name/location
  - Shows confirmation dialog for unsaved changes on quit

### Fixed
- File dialogs now properly display .txt files on all platforms
- File dialog filters use FLTK-compatible format for cross-platform consistency

### Changed
- Improved file dialog UI with multi-line format dropdown
- Refactored save logic to eliminate code duplication
- Enhanced keyboard shortcuts for better workflow

### Technical
- Added `src/settings.rs` module for settings management
- Added serde and serde_json dependencies for JSON serialization
- Added dirs dependency for cross-platform config paths
- Comprehensive test coverage (22 tests)
- All features follow TDD (Test-Driven Development) principles

## [0.1.3] - 2025-10-01

### Added
- Professional icons for all platforms (Windows, macOS, Linux)
- Windows executable with embedded icon
- Desktop integration improvements

### Changed
- Updated to Rust edition 2024
- Improved build and release workflows

### Fixed
- macOS universal binary build
- Download URLs for release artifacts
- GitHub Actions workflow permissions

## [0.1.2] - 2025-10-01

### Fixed
- GitHub Actions workflow to support tags without 'v' prefix

## [0.1.1] - 2025-10-01

### Added
- MIT License
- GitHub Releases integration
- Build guides and documentation

### Fixed
- Binary file distribution issues
- Download links to use GitHub releases

## [0.1.0] - 2025-09-30

### Added
- Initial release
- Basic text editing functionality
- Native file dialogs for Open and Save
- Clean, minimal interface
- Cross-platform support (Linux, macOS, Windows)
- FLTK-based GUI
- Rust implementation for speed and safety

[0.9.2]: https://github.com/fedro86/ferrispad/compare/0.9.1...0.9.2
[0.9.1]: https://github.com/fedro86/ferrispad/compare/0.9.0...0.9.1
[0.9.0]: https://github.com/fedro86/ferrispad/compare/0.1.8...0.9.0
[0.1.8]: https://github.com/fedro86/ferrispad/compare/0.1.7...0.1.8
[0.1.7]: https://github.com/fedro86/ferrispad/compare/0.1.6...0.1.7
[0.1.6]: https://github.com/fedro86/ferrispad/compare/0.1.5...0.1.6
[0.1.5]: https://github.com/fedro86/ferrispad/compare/0.1.4...0.1.5
[0.1.4]: https://github.com/fedro86/ferrispad/compare/0.1.3...0.1.4
[0.1.3]: https://github.com/fedro86/ferrispad/compare/0.1.2...0.1.3
[0.1.2]: https://github.com/fedro86/ferrispad/compare/0.1.1...0.1.2
[0.1.1]: https://github.com/fedro86/ferrispad/compare/0.1.0...0.1.1
[0.1.0]: https://github.com/fedro86/ferrispad/releases/tag/0.1.0
