# Microsoft Store screenshots

The screenshots of FerrisPad's Microsoft Store listing (T0184). Each is
the whole Windows 11 screen, 1920×1080, with FerrisPad in the middle of
the light Bloom wallpaper. The Store accepts 1366×768 to 3840×2160.

| File | What it shows |
|---|---|
| `1-welcome.png` | The welcome file in the plain editor, tab bar off. |
| `2-highlighting.png` | Rust code with syntax highlighting, in a tab next to the welcome file. |
| `3-tabs.png` | The tab bar: the groups "core" and "plugins" collapsed, the "ui" group open with three files, and the "+" button. |

## How they are made

They are taken from FerrisPad itself, the release `.exe`, running on real
Windows 11 in the winvm test VM (`.claude/skills/winvm/`). The VM has no
network, and nothing appears on the host's desktop.

```bash
W=.claude/skills/winvm/winvm.sh
gh release download 0.9.11 -p '*windows-x64.exe' -D /tmp/fp
WINVM_SCREEN=1920x1080 $W scenario docs/pr/scenarios/windows/store-screenshots.sh \
    /tmp/store-shots --app /tmp/fp/FerrisPad-v0.9.11-windows-x64.exe
cp /tmp/store-shots/1-welcome-SolarizedDark.png docs/assets/store/1-welcome.png
cp /tmp/store-shots/2-highlighting-SolarizedDark.png docs/assets/store/2-highlighting.png
cp /tmp/store-shots/3-tabs-SolarizedDark.png docs/assets/store/3-tabs.png
```

From the VSCode Flatpak terminal, run the `$W` line on the host:
`flatpak-spawn --host bash -lc '<checkout>/.claude/skills/winvm/winvm.sh …'`.

- **The screen.** `WINVM_SCREEN=1920x1080` boots the VM's display at that
  size. Windows keeps the base image's 1280×800 desktop until
  `store-desktop.ps1` sets 1920×1080 inside the session.
- **The desktop** (`docs/pr/scenarios/windows/store-desktop.ps1`): the
  light Bloom wallpaper (`C:\Windows\Web\Wallpaper\Windows\img0.jpg`),
  Windows in light mode, no desktop icons, and a blank arrow cursor, so
  the pointer is not in the shots.
- **The app** (`docs/pr/scenarios/windows/store-screenshots.sh`): the
  syntax theme Solarized Dark (chosen by the user, 2026-12-11), Consolas
  18, the window 1440×860 in the middle of the work area. Each shot
  writes its own `settings.json` and session, starts FerrisPad, and takes
  the screen.
- **The content** (`docs/pr/scenarios/fixtures/store/`): `welcome.txt`
  (the ASCII-art Ferris and banner, with plain lines about what FerrisPad
  does), `editor.rs`, `tabs.rs` and `theme.rs` (after the editor preview
  on ferrispad.com), and small files for the collapsed groups.

The scenario's header lists the variables that change the theme, the
desktop and the shots (`STORE_THEMES`, `STORE_WALLPAPER`,
`STORE_WINMODE`, `STORE_STAGES`).

## Checking a new set

- `file docs/assets/store/*.png` gives `1920 x 1080` for each.
- Look at each one edge to edge:
  - nothing is clipped;
  - no stray dialog or tooltip is open;
  - the taskbar has no Widgets spinner at its left end (Windows refuses
    the setting that hides that button);
  - nothing from the host shows.
