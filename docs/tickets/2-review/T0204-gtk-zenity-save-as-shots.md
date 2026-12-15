---
id: T0204
title: Shoot the real GTK and zenity Save As dialogs in the Linux container
status: review
created: 2026-12-15
severity: ~
area: process
release: 1.0.0
depends-on: [T0202]
issue: 417
---

## Goal

On Linux, FerrisPad's file dialogs try GTK first, then zenity, then FLTK's
themed chooser (`pick_backend` in `src/ui/file_dialogs.rs`). Most users on
GNOME therefore see the GTK dialog. The new-pr skill's `shoot.sh` can only
shoot the themed chooser: the Linux container has no GTK, and the
`SAVE_AS_DIALOG=themed` opt-in (T0202) refuses any other backend. So a Linux
PR page about a file dialog shows a dialog most users never see (PR #415's
Linux shots). This ticket lets a scenario shoot the GTK dialog and the
zenity dialog too, still only on the container's private Xvfb.

## In scope

- Give the shoot container GTK 3 (and zenity) when the opt-in asks for it,
  e.g. a `--with` package set in `scripts/linux-container.sh` or the
  `nix develop` shell, so FerrisPad's `gtk_loadable()` finds libgtk and the
  zenity backend can run. Nothing changes for the gates or other shots.
- Extend the opt-in: `SAVE_AS_DIALOG=gtk|zenity|themed`, container only
  (`FERRISPAD_CONTAINER=1`), each one checked at the end: `gtk` must have
  mapped libgtk; `zenity` must have run the real zenity (not the shim) with
  `--file-selection --save`; `themed` keeps today's checks (no libgtk, only
  the zenity probe tolerated).
- For `zenity`, the shim directory stays first in PATH for every other tool
  (xdg-open, kdialog, gio…); only zenity is let through, only with the opt-in.
- The dialog windows open on the container's Xvfb only: the run fails if
  `DISPLAY` is not the private one, as today. GTK gets a private D-Bus
  session (`dbus-run-session` or none) and no portal
  (`GTK_USE_PORTAL=0`), so nothing reaches outside the container. On a
  Linux host with a real desktop the gtk and zenity values are refused.
- Selftest cases for each new branch of the opt-in, and the README / SKILL
  rows that describe it.

## Out of scope

- Any change to FerrisPad's own dialog code or backend order.
- A GTK theme matching a specific distribution: GTK's default (Adwaita)
  is enough. A portal (xdg-desktop-portal) dialog.
- KDE / kdialog dialogs.
- Re-shooting #415's page: once merged, a later PR uses it.

## How to test

1. `.agents/skills/new-pr/shoot.sh --selftest` (or the script's selftest
   entry): every case `ok`, including the new ones (gtk and zenity refused
   outside the container, refused without the opt-in, other values refused).
2. A scenario that opens Save As on a new document (Ctrl+Shift+S) with
   `SAVE_AS_DIALOG=gtk`, run through `shoot.sh` on the Mac: the shot shows
   the GTK file chooser with `Untitled.txt` in the name field; the run
   reports libgtk mapped.
3. The same with `SAVE_AS_DIALOG=zenity`: the shot shows zenity's dialog
   with `Untitled.txt`; the shim log has no call but the tolerated ones.
4. The same with `SAVE_AS_DIALOG=themed`: unchanged from T0202 (FLTK's
   chooser, no libgtk).
5. Nothing opened on the Mac's screen during 2-4 (no window, no Dock icon).
6. `scripts/gates.sh` green.

## Acceptance criteria

- [x] GTK and zenity Save As dialogs can be shot in the container, light
      and dark where GTK follows the theme (record what it does).
- [x] Without the opt-in, or outside the container, every dialog is still
      refused, as before.
- [x] Selftest and gates green.

## Affected files

- `.agents/skills/new-pr/shoot.sh`, its README / SKILL.md.
- Possibly `scripts/linux-container.sh` or `flake.nix` (the shoot's
  package set).

## Notes

- The user asked for it after noticing PR #415's Linux shots did not show
  the GNOME dialog (2026-12-14).
- Why the 2026-11-27 rule exists: a scenario spawned zenity on the user's
  real desktop. Keep every check that prevents that.

## What was done

- `.agents/skills/new-pr/shoot.sh`: `SAVE_AS_DIALOG` takes `themed`, `gtk`
  or `zenity`, still only with `FERRISPAD_CONTAINER=1`; any other value, or
  any value outside the container, is refused before the app starts.
  - `gtk`: the inner half fetches `gtk3.out`, `gsettings-desktop-schemas`,
    `adwaita-icon-theme`, `hicolor-icon-theme` and `librsvg` from the
    flake.lock's nixpkgs (`nix build --no-link`, binary cache, no build),
    and adds to the app's allowlisted environment only:
    `LD_LIBRARY_PATH=<gtk3>/lib` (so FerrisPad's `dlopen("libgtk-3.so.0")`
    succeeds), `XDG_DATA_DIRS` (schemas, icons), `GDK_PIXBUF_MODULE_FILE`,
    `GTK_USE_PORTAL=0`, `GDK_DEBUG=no-portals`, `NO_AT_BRIDGE=1`,
    `GSETTINGS_BACKEND=memory`. The run's private bus, Xvfb, `env -i`
    allowlist and process-group/marker sweeps are unchanged.
  - `zenity`: the shim directory stays first in `PATH`; its `zenity` is
    rewritten as a gate (`write_zenity_gate`) that `exec`s the real zenity
    (nixpkgs `zenity` 4.2.2, an absolute store path) only for
    `--version` and a call with both `--file-selection` and `--save`,
    logging them as `zenity(real) …`; any other zenity call is logged and
    exits 1, as the shim did. kdialog, xdg-open, gio, … stay failing shims.
  - `save_as` waits up to 30 s for a window titled "Save As" whose
    `_NET_WM_PID` is the app or a process with the run's marker
    (`save_as_windows`): the app for themed/gtk, zenity's own process for
    zenity. It checks libgtk mapped (gtk) or not (themed, zenity), logs the
    backend, the mapped libgtk or the gate's calls, parks the pointer in
    the screen's corner (a tooltip showed otherwise), and waits for the
    dialog's process to go idle. `shot NAME 'Save As'` finds zenity's window.
  - `backend_at_end` replaces `gtk_at_end`: themed: no libgtk; gtk: libgtk
    mapped; zenity: no libgtk in the app and the real zenity ran
    `--file-selection --save`. `untolerated_shim_calls`: themed tolerates
    the shim's `zenity --version`; gtk tolerates nothing; zenity tolerates
    the gate's `--version` and Save As lines only — all only after `save_as`.
  - Selftest cases for the new branches (52 in all after the review fixes).
- `test-shoot-errors.sh`: an end-to-end case, `SAVE_AS_DIALOG=kdialog` refused.
- New scenarios `docs/pr/scenarios/save-as-name-gtk.sh` and
  `save-as-name-zenity.sh`; rows in `docs/pr/scenarios/README.md` and
  `.agents/skills/new-pr/SKILL.md`.
- No change to FerrisPad's code, `flake.nix`, `scripts/linux-container.sh`,
  the image or the gates.

What GTK does with the theme: GTK and zenity follow the desktop's settings
(XSettings, the settings portal), not FerrisPad's `theme_mode`. The
container has neither, so both draw Adwaita light under `--theme dark` too
(shots recorded on the PR page). zenity's sidebar shows a placeholder icon
for the "files" bookmark in the container.

Cost (measured on the Mac, 2026-12-15): no image change, no build. Closure
sizes (`nix path-info -Sh`): gtk3 324.8 MiB, zenity 1.0 GiB (GTK 4,
libadwaita, mesa; partly shared), adwaita-icon-theme 13 MiB, into the shared
`ferrispad-gates-nix-2.36.0` volume, fetched once from the binary cache in
about 15 s. A warm run: gtk ≈ 15 s, zenity ≈ 13 s.

## Working recipe (macOS host, Docker Desktop running)

```bash
.agents/skills/new-pr/shoot.sh --selftest ~/.cache/t0204/selftest     # 52 x ok
.agents/skills/new-pr/test-shoot-errors.sh                             # all ok
scripts/linux-container.sh -- nix develop -c cargo build              # Linux debug build
for s in save-as-name-gtk save-as-name-zenity save-as-name; do for t in light dark; do
  .agents/skills/new-pr/shoot.sh /ferrispad-target/debug/FerrisPad ~/.cache/t0204/shots \
    docs/pr/scenarios/$s.sh --theme $t
done; done
grep -h 'save_as:' ~/.cache/t0204/shots/*.log   # gtk: libgtk mapped; zenity: gate lines
docker ps --filter name=ferrispad-gates- --format '{{.Names}}' | grep T0204 || echo clean
```

## Review fixes (reviewer on 3115a61, 2026-12-15)

1. **zenity gate read the flattened `$*`** (blocking): a value holding
   ` --file-selection --save ` (`--info --text='x --file-selection --save y'`)
   or mixed flags (`--save --multiple`, `--directory`, `--display=:0`)
   reached the real zenity and was tolerated. The gate now reads `"$@"`
   one argument at a time and lets through exactly `--version` (one
   argument) or FLTK's own Save As list, in the order
   `Fl_Native_File_Chooser_Zenity.cxx` (`build_command`, fltk-sys 1.5.24)
   builds it: `[--title TITLE] --file-selection --save
   [--confirm-overwrite] [--filename=PATH] [--file-filter=F]...`. Anything
   else, `--display` included, is logged and fails. The log lines for the
   passed calls are fixed strings (`zenity(real) --version`,
   `zenity(real) --file-selection --save`), plus a one-line
   `zenity(args) …` record; every shim and the gate flatten newlines, so
   an argument cannot forge a log line. `untolerated_shim_calls` and the
   end check match those fixed lines exactly.
2. **`FERRISPAD_CONTAINER=1` alone opened gtk/zenity** (blocking): an
   exported variable on a Linux desktop host would have enabled them.
   `in_container` now also needs Docker's `/.dockerenv` and an empty
   `SHOOT_OUTER_DISPLAY` (no user display behind the outer half). The
   marker path is a shell variable the script sets, never read from the
   environment; the selftest sets it in subshells only, so it passes on a
   Linux host too. The refusal message no longer names the variable.
3. `SAVE_AS_DIALOG=""` is reset before the scenario is sourced, like
   `SETTINGS_EXTRA` and `OPEN_FILES`.
4. `shot NAME REGEX` takes zenity's window only when REGEX matches
   "Save As" (`shot_falls_back_to_save_as`); else it fails as before.
5. Acceptance boxes ticked; the page's footer and commit table updated.

New selftest cases (12): the container proof (variable alone, no marker,
a user display), the marker is the script's own, the reset before
sourcing, the shot fallback, and the gate: the probe, FLTK's Save As
lists (with title, confirm, filename, filters), a mode inside a value,
other modes and extra flags, `--display` anywhere, a newline forging no
log line, the exact tolerated lines and near-misses. The six shots were
re-run after the fixes: all `ok`, the same images (only the random run
folder name in the path bar differs).
