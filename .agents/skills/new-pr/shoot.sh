#!/usr/bin/env bash
# Launch, drive and screenshot FerrisPad in a virtual X display (new-pr §2).
#
#   .claude/skills/new-pr/shoot.sh <binary> <outdir> <scenario.sh>
#       [--theme light|dark] [--font N] [--size WxH]
#   .claude/skills/new-pr/shoot.sh --selftest <outdir>
#
# - <binary>    a FerrisPad build, e.g. target/debug/FerrisPad (use debug:
#               fltk-rs debug asserts fire only there).
# - <outdir>    where the PNGs and the log go. It must be visible to the
#               host, e.g. under ~/Code/personal/ferrispad-wt/: the Flatpak
#               sandbox's /tmp is not the host's.
# - <scenario>  a bash file (see docs/pr/scenarios/README.md). It may set
#               SETTINGS_EXTRA (extra settings.json members) and OPEN_FILES
#               (fixture names opened on the command line), and must define
#               a function `scenario` that drives the app with the helpers
#               below.
# - --selftest  checks the isolation barriers below without starting
#               FerrisPad, and exits 0 only if they all hold.
#
# ISOLATION. The app must never reach the user's real desktop. On
# 2026-11-27 a scenario pressed Ctrl+O, FerrisPad spawned zenity, and zenity
# opened "Open Files" dialogs on the user's GNOME session instead of in Xvfb.
# Every run therefore has these barriers, and refuses to start without them:
#   1. a private D-Bus session bus (dbus-run-session): no portal, no
#      desktop services of the user's session;
#   2. a private, empty XDG_RUNTIME_DIR, no WAYLAND_DISPLAY/WAYLAND_SOCKET,
#      GDK_BACKEND=x11 and QT_QPA_PLATFORM=xcb: nothing it spawns can find
#      the real compositor's socket;
#   3. a shim directory first in PATH: zenity, kdialog, xdg-open, gio,
#      gnome-open, kde-open(5), wslview, x-www-browser, sensible-browser and
#      notify-send are stubs that log the call and exit 1, so no external
#      dialog, browser or opener starts;
#   4. no file dialogs in scenarios: fixtures open on the command line
#      (OPEN_FILES), and `key` refuses ctrl+o, ctrl+s and ctrl+shift+s.
#      The one exception is the opt-in SAVE_AS_DIALOG (T0202, T0204, below);
#   5. the display is the Xvfb this run started (:90 and up), never :0/:1 or
#      the user's DISPLAY; update and plugin-update checks are off, so a
#      run makes no network requests;
#   6. the app runs in its own process group; the whole group is killed at
#      the end, and any process left over fails the run;
#   7. the app's environment is an allowlist (env -i) with its own HOME,
#      cwd, TMPDIR and SHELL=/bin/sh, and a per-run SHOOT_RUN_ID marker: a
#      process carrying it after the run (even one that left the group with
#      setsid) is killed and fails the run.
# Concurrent runs never share a display (T0120). A run reserves :N with
# flock on /tmp/ferrispad-shoot-display-N.lock, which xvfb-run and Xvfb keep
# open, so the kernel releases it when the run ends, even on kill -9. Only
# then does it check that :N is free and start Xvfb on it. The inner half
# also refuses a display whose X server is not the Xvfb its own xvfb-run
# started: if that Xvfb failed to start, xvfb-run would run the scenario on
# whatever server holds :N, as happened on 2026-11-27 when two runs shared
# :91 and typed into each other's app.
# It also never reads or writes the user's settings, sessions, recent
# files or documents: fresh XDG_CONFIG_HOME, XDG_DATA_HOME, XDG_CACHE_HOME,
# HOME=<run>/home, the app started in <run>/files (its cwd and MCP project
# root), and only fixture files copied into that folder.
#
# Helpers for the scenario (coordinates are relative to the main window):
#   click X Y          left click
#   dclick X Y         double click
#   key KEYS...        xdotool key names: ctrl+t, Escape, Return, Down
#   type "text"        type text into the focused widget
#   menu NAME          open a menu of the menu bar (File, Edit, View,
#                      Format, Plugins, Help); there is no window manager,
#                      so Alt shortcuts do not open menus
#   wait_idle [S]      wait until the app uses no CPU (at most S s, default 15)
#   focus_main         give the main window the keyboard again (after a
#                      dialog), without a click
#   shot NAME [REGEX]  PNG of the main window, or of the window whose title
#                      matches REGEX (a dialog); at most 1600 px wide
#   shot_screen NAME   PNG of the whole virtual screen
#   save_as            File → Save As… by the menu, only with the opt-in
#                      below; fails the run unless the window that opens is
#                      the "Save As" dialog of the backend the opt-in names
# Do not click items that open a file dialog or a browser (File → Open…,
# Save As…, the start page's Open File and Wiki buttons, Details links): the
# shims make them fail, but the shot is then of nothing useful.
#
# SAVE_AS DIALOG OPT-IN (T0202, T0204). A scenario that sets
# SAVE_AS_DIALOG=themed, gtk or zenity may call `save_as`, which opens File →
# Save As… with that backend of FerrisPad's (GTK, else zenity, else FLTK's
# themed chooser). `key` still refuses ctrl+o, ctrl+s and ctrl+shift+s, and
# every other tool (kdialog, xdg-open, gio, …) stays a failing shim. In all
# three:
#   - the opt-in is honoured only inside the Linux container, whose only
#     display is this run's Xvfb: FERRISPAD_CONTAINER=1, which is only a
#     variable, and also Docker's /.dockerenv and no user display behind
#     the outer half (in_container). On a Linux host, where a dialog could
#     reach the user's desktop, the run is refused before the app starts.
#     Only the scenario sets SAVE_AS_DIALOG: it is reset before the
#     scenario is sourced. Barriers 1, 2, 5, 6 and 7 hold unchanged:
#     private bus, display and environment;
#   - the dialog's window must be titled "Save As" and belong to the app or
#     to a process carrying this run's marker; else the run fails;
#   - the check at the end of the run, whatever the scenario did, is the
#     backend's own (below), and only the calls named there are tolerated,
#     and only once `save_as` ran.
# themed: the container has no GTK, and FerrisPad's zenity probe
#   (`zenity --version`) hits the failing shim, so it picks the themed
#   chooser. That probe is the only tolerated shim call; the app must never
#   map libgtk.
# gtk (T0204): GTK 3 from the flake.lock's nixpkgs (gtk3, its schemas, the
#   Adwaita icons) is fetched into the container's store, and only the
#   app's LD_LIBRARY_PATH points at it, so FerrisPad's dlopen of
#   libgtk-3.so.0 succeeds. GTK_USE_PORTAL=0 and the portal-less private bus
#   keep the dialog in-process. The app must have mapped libgtk at the end;
#   no shim call is tolerated (zenity is not probed when GTK loads).
# zenity (T0204): the shim directory stays first in PATH, and its zenity
#   becomes a logging gate in front of the real zenity (nixpkgs, absolute
#   path). It reads the arguments one at a time and lets through exactly
#   `--version`, or FLTK's Save As list in FLTK's order: [--title TITLE]
#   --file-selection --save [--confirm-overwrite] [--filename=PATH]
#   [--file-filter=F]... Any other zenity call (another mode, an extra
#   flag, --display) is logged and fails, as before. The app gets no GTK,
#   so it picks zenity. The real zenity must have run the Save As, and the
#   app must not have mapped libgtk. `shot NAME REGEX` takes zenity's
#   window only when REGEX matches "Save As".
# GTK follows the desktop's settings (XSettings, a portal), not FerrisPad's
# theme: with none in the container, GTK and zenity draw Adwaita's light
# theme in --theme dark too.
#
# Exit status: 0 on success; 1 if a barrier is missing, the window never
# appears, the app exits or crashes during the scenario, the log shows a
# panic or an assert, a shim was called, or a process outlives the app.
set -euo pipefail

self=$(realpath "$0")

# On a macOS host (T0196), the whole run goes into the arm64 Linux container
# of scripts/linux-container.sh (T0194), where this file takes its Linux
# path below, Xvfb and all: nothing reaches the Mac's screen. The outdir
# and the scenario's folder are mounted at their own paths. <binary> is a
# path in the container: a Linux build, e.g. /ferrispad-target/debug/
# FerrisPad (the checkout's target volume, built with
# `scripts/linux-container.sh -- nix develop -c cargo build`), or a file
# under the checkout or the outdir.
# FERRISPAD_GATES_OS replaces `uname -s` (test-darwin-container.sh).
if [ -z "${SHOOT_INNER:-}" ] && [ -z "${FERRISPAD_CONTAINER:-}" ] && [ "${FERRISPAD_GATES_OS:-$(uname -s)}" = Darwin ]; then
  repo=$(cd "$(dirname "$self")" && git rev-parse --show-toplevel) ||
    { echo "shoot.sh: $self is not in a git checkout" >&2; exit 2; }
  mounts=() args=("$@")
  # The outdir (argument 2) and the scenario (argument 3), as physical
  # paths: /var and /tmp are links on macOS, which the container lacks.
  if [ $# -ge 2 ]; then
    mkdir -p "$2" && args[1]=$(cd "$2" && pwd -P) && mounts+=(-v "${args[1]}:${args[1]}")
  fi
  if [ "${1:-}" != --selftest ] && [ $# -ge 3 ] && [ -f "$3" ]; then
    d=$(cd "$(dirname "$3")" && pwd -P)
    args[2]=$d/$(basename "$3")
    mounts+=(-v "$d:$d:ro")
  fi
  if [ "${1:-}" != --selftest ] && [ $# -ge 1 ] && [ -e "$1" ] && [ "${1#/}" = "$1" ]; then
    args[0]=$(cd "$(dirname "$1")" && pwd -P)/$(basename "$1")
  fi
  cd "$repo"
  # With no argument, args is empty: bash 3.2 calls "${args[@]}" unbound.
  exec bash "$repo/scripts/linux-container.sh" --name shoot ${mounts[@]+"${mounts[@]}"} \
    --with util-linux --with procps --with gawk --with gnused --with fontconfig \
    -- bash "$self" ${args[@]+"${args[@]}"}
fi

if [ -z "${SHOOT_INNER:-}" ]; then
  # Outer half: on the host, start a virtual X display and a private D-Bus
  # session with the tools and the Noto fonts, then run this script again
  # inside them. SHOOT_OUTER_BUS records the user's bus so the inner half
  # can prove it is not on it.
  args=$(printf ' %q' "$@")
  # The bus config has no <servicedir>: nothing (no portal) can be
  # auto-started on the private bus.
  host_cmd="set -e
export SHOOT_INNER=1 SHOOT_OUTER_BUS=\"\${DBUS_SESSION_BUS_ADDRESS:-unix:path=/run/user/\$(id -u)/bus}\"
export SHOOT_OUTER_DISPLAY=\"\${DISPLAY:-}\" SHOOT_OUTER_PID=\$\$
n=90
# Without flock every display looks taken, and the loop below never ends.
command -v flock >/dev/null || { echo 'shoot.sh: flock not found (util-linux)' >&2; exit 1; }
while :; do
  exec 9>>/tmp/ferrispad-shoot-display-\$n.lock
  if flock -n 9 && [ ! -e /tmp/.X\$n-lock ] && [ ! -e /tmp/.X11-unix/X\$n ]; then break; fi
  exec 9>&-
  n=\$((n + 1))
done
export SHOOT_DISPLAY=:\$n
export NOTO_FONTS=\$(nix build --no-link --print-out-paths nixpkgs#noto-fonts)
bus_conf=\$(mktemp \"\${TMPDIR:-/tmp}/ferrispad-shoot-bus.XXXXXX\")
trap 'rm -f -- \"\$bus_conf\"' EXIT
printf '%s\\n' '<busconfig><type>session</type><listen>unix:tmpdir=/tmp</listen><auth>EXTERNAL</auth>' \\
  '<policy context=\"default\"><allow send_destination=\"*\" eavesdrop=\"true\"/><allow eavesdrop=\"true\"/><allow own=\"*\"/></policy></busconfig>' > \"\$bus_conf\"
nix shell nixpkgs#xvfb-run nixpkgs#xdotool nixpkgs#imagemagick nixpkgs#dbus -c \\
  xvfb-run -n \$n -s '-screen 0 1920x1200x24' \\
  dbus-run-session --config-file=\"\$bus_conf\" -- bash $(printf %q "$self")$args"
  if [ -e /.flatpak-info ]; then
    exec flatpak-spawn --host bash -lc "$host_cmd"
  else
    exec bash -lc "$host_cmd"
  fi
fi

# ---- Inner half: on the host, inside Xvfb and a private D-Bus session. ------
# The display reservation stays with xvfb-run and Xvfb; the app needs none.
# A bare `exec 9>&-`: exec with a `2>/dev/null` would keep that redirection
# for the rest of the run and hide every message below (T0163). Closing an
# fd that is already closed is no error.
exec 9>&-
usage() {
  echo "usage: shoot.sh <binary> <outdir> <scenario.sh> [--theme light|dark] [--font N] [--size WxH]" >&2
  echo "       shoot.sh --selftest <outdir>" >&2
  exit 2
}
selftest=""
if [ "${1:-}" = --selftest ]; then
  [ $# -eq 2 ] || usage
  selftest=1; out=$2; bin=""; scen=""
  theme=light; font=16; size=1100x740
else
  [ $# -ge 3 ] || usage
  bin=$(realpath "$1"); out=$2; scen=$(realpath "$3"); shift 3
  theme=light; font=16; size=1100x740
  while [ $# -gt 0 ]; do
    case "$1" in
      --theme) theme=$2; shift 2 ;;
      --font) font=$2; shift 2 ;;
      --size) size=$2; shift 2 ;;
      *) usage ;;
    esac
  done
  [ -x "$bin" ] || { echo "not an executable: $bin" >&2; exit 2; }
  [ -f "$scen" ] || { echo "no scenario: $scen" >&2; exit 2; }
fi
case "$theme" in light) mode=Light ;; dark) mode=Dark ;; *) usage ;; esac
win_w=${size%x*}; win_h=${size#*x}
mkdir -p "$out"; out=$(realpath "$out")

work=$(mktemp -d "${TMPDIR:-/tmp}/ferrispad-shoot.XXXXXX")
trap 'rm -rf -- "$work"' EXIT

# ---- barriers ------------------------------------------------------------------
refuse() { echo "shoot.sh: refusing to run: $*" >&2; exit 1; }

# 1. Private D-Bus session: dbus-run-session set a new address.
case "${DBUS_SESSION_BUS_ADDRESS:-}" in
  "") refuse "no private D-Bus session (DBUS_SESSION_BUS_ADDRESS is empty)" ;;
  "$SHOOT_OUTER_BUS") refuse "DBUS_SESSION_BUS_ADDRESS is the user's session bus" ;;
  *"/run/user/"*) refuse "DBUS_SESSION_BUS_ADDRESS points into /run/user: $DBUS_SESSION_BUS_ADDRESS" ;;
esac

# 2. No compositor: private, empty runtime dir; X11 only.
export XDG_RUNTIME_DIR=$work/runtime
mkdir -m 700 "$XDG_RUNTIME_DIR"
unset WAYLAND_DISPLAY WAYLAND_SOCKET
export GDK_BACKEND=x11 QT_QPA_PLATFORM=xcb FLTK_BACKEND=x11
# The display must be the Xvfb the outer half started (:90 and up), never
# the user's own X or XWayland display, which flatpak-spawn passes on.
display_ok() {
  case "${DISPLAY:-}" in :0|:0.*|:1|:1.*|"") return 1 ;; esac
  [ "${DISPLAY}" = "${SHOOT_DISPLAY:-}" ] && [ "${DISPLAY}" != "${SHOOT_OUTER_DISPLAY:-}" ]
}
display_ok || refuse "DISPLAY '${DISPLAY:-}' is not this run's Xvfb ('${SHOOT_DISPLAY:-}'); user display '${SHOOT_OUTER_DISPLAY:-}'"
# The X server on DISPLAY must be the Xvfb this run's xvfb-run started: the
# pid in /tmp/.X<n>-lock has as its parent one of this shell's ancestors
# below the outer half's shell (SHOOT_OUTER_PID). Higher ancestors, such as
# systemd --user, are shared with every other process of the session.
server_is_ours() {
  local n=${DISPLAY#:} spid sparent p
  n=${n%%.*}
  spid=$(tr -d ' \n' < "/tmp/.X$n-lock" 2>/dev/null) || return 1
  [ -n "$spid" ] || return 1
  sparent=$(ps -o ppid= -p "$spid" 2>/dev/null | tr -d ' ') || return 1
  [ -n "$sparent" ] || return 1
  [ -n "${SHOOT_OUTER_PID:-}" ] || return 1
  p=$$
  while [ -n "$p" ] && [ "$p" -gt 1 ] && [ "$p" != "$SHOOT_OUTER_PID" ]; do
    [ "$p" = "$sparent" ] && return 0
    p=$(ps -o ppid= -p "$p" 2>/dev/null | tr -d ' ')
  done
  return 1
}
server_is_ours || refuse "the X server on $DISPLAY is not the Xvfb this run started (another run's, or a foreign one)"

# 3. Shims for everything that opens a dialog, a browser or a notification.
shims=$work/shims; shim_log=$work/shim.log
mkdir -p "$shims"; : > "$shim_log"
for tool in zenity kdialog xdg-open gio gnome-open kde-open kde-open5 wslview \
            x-www-browser sensible-browser notify-send; do
  # One line per call: a newline in an argument cannot forge a log line.
  printf '#!/bin/sh\nprintf "%%s %%s\\n" %s "$(printf "%%s" "$*" | tr "\\n\\r" "  ")" >> %q\nexit 1\n' "$tool" "$shim_log" > "$shims/$tool"
  chmod +x "$shims/$tool"
done
export PATH=$shims:$PATH

# Fresh config, data and cache; fixtures only. nix keeps the caller's (its
# registry pins nixpkgs to the flake.lock, its cache is a volume).
nix_xdg=(env)
for v in XDG_CONFIG_HOME XDG_CACHE_HOME XDG_DATA_HOME; do
  if [ -n "${!v+x}" ]; then nix_xdg+=("$v=${!v}"); else nix_xdg+=(-u "$v"); fi
done
export XDG_CONFIG_HOME=$work/config XDG_DATA_HOME=$work/data XDG_CACHE_HOME=$work/cache
mkdir -p "$XDG_CONFIG_HOME/ferrispad" "$XDG_DATA_HOME" "$XDG_CACHE_HOME" "$work/files" \
  "$work/home" "$work/tmp"

# 7. The app's whole environment is an allowlist (env -i): nothing of the
# user's session (AT_SPI_BUS_ADDRESS, SESSION_MANAGER, BROWSER, …) leaks in.
# HOME, cwd and TMPDIR are the run's own: the terminal panel would source the
# real ~/.bashrc, Markdown preview writes into $TMPDIR, and the MCP project
# root is the cwd. SHOOT_RUN_ID marks every process the run starts, also a
# child that leaves the process group with setsid.
run_id=shoot-$(basename "$work")
app_env=(
  "PATH=$shims:$PATH" "HOME=$work/home" "SHELL=/bin/sh" "TMPDIR=$work/tmp"
  "DISPLAY=$DISPLAY" "XAUTHORITY=${XAUTHORITY:-}"
  "DBUS_SESSION_BUS_ADDRESS=$DBUS_SESSION_BUS_ADDRESS" "XDG_RUNTIME_DIR=$XDG_RUNTIME_DIR"
  "XDG_CONFIG_HOME=$XDG_CONFIG_HOME" "XDG_DATA_HOME=$XDG_DATA_HOME" "XDG_CACHE_HOME=$XDG_CACHE_HOME"
  "FONTCONFIG_FILE=$work/fonts.conf" "GDK_BACKEND=x11" "QT_QPA_PLATFORM=xcb" "FLTK_BACKEND=x11"
  "LANG=C.UTF-8" "SHOOT_RUN_ID=$run_id"
)
# Processes that carry this run's marker (kill and report them).
marked() {
  local f p
  for f in /proc/[0-9]*/environ; do
    p=${f#/proc/}; p=${p%/environ}
    [ "$p" = "$$" ] && continue
    grep -qa "SHOOT_RUN_ID=$run_id" "$f" 2>/dev/null && echo "$p"
  done
  return 0
}

# A real font: Noto Sans / Noto Sans Mono from nixpkgs, preferred over
# whatever the host has, so shots are comparable between machines.
cat > "$work/fonts.conf" <<EOF
<?xml version="1.0"?>
<!DOCTYPE fontconfig SYSTEM "fonts.dtd">
<fontconfig>
  <include ignore_missing="yes">/etc/fonts/fonts.conf</include>
  <dir>${NOTO_FONTS:-/nonexistent}/share/fonts</dir>
  <cachedir>$work/fc-cache</cachedir>
  <alias binding="strong"><family>sans-serif</family><prefer><family>Noto Sans</family></prefer></alias>
  <alias binding="strong"><family>Helvetica</family><prefer><family>Noto Sans</family></prefer></alias>
  <alias binding="strong"><family>monospace</family><prefer><family>Noto Sans Mono</family></prefer></alias>
  <alias binding="strong"><family>Courier</family><prefer><family>Noto Sans Mono</family></prefer></alias>
</fontconfig>
EOF
export FONTCONFIG_FILE=$work/fonts.conf

# The SAVE_AS_DIALOG opt-in (see the header): themed, gtk or zenity, only
# in the container.
# FERRISPAD_CONTAINER=1 is only a variable: a container is also proven by
# Docker's /.dockerenv and by no user display behind the outer half. The
# marker path is a plain shell variable, set here, never read from the
# environment; --selftest changes it in a subshell only.
container_marker=/.dockerenv
in_container() {
  [ "${FERRISPAD_CONTAINER:-}" = 1 ] && [ -e "$container_marker" ] && [ -z "${SHOOT_OUTER_DISPLAY:-}" ]
}
save_as_allowed() {
  case "${SAVE_AS_DIALOG:-}" in themed|gtk|zenity) ;; *) return 1 ;; esac
  in_container
}
# A process whose memory maps hold GTK (the maps file is an argument for
# --selftest).
gtk_mapped() { grep -q 'libgtk' "$1" 2>/dev/null; }
# The gate's log lines for the calls it let through (write_zenity_gate):
# fixed strings, with no argument of the call in them, plus one
# "zenity(args) …" line per Save As with its arguments on one line.
zenity_real_version='zenity(real) --version'
zenity_real_save='zenity(real) --file-selection --save'
zenity_save_call() { # zenity_save_call LOG — print the gate's Save As lines
  grep -xF "$zenity_real_save" "$1" 2>/dev/null
}
# At the end of an opt-in run, whatever the scenario did: the backend's own
# check (the maps file and the shim log are arguments for --selftest).
backend_at_end() {
  save_as_allowed || return 0
  case "$SAVE_AS_DIALOG" in
    themed)
      if gtk_mapped "$1"; then
        echo "shoot.sh: the app loaded GTK during a SAVE_AS_DIALOG=themed run" >&2; return 1
      fi ;;
    gtk)
      if ! gtk_mapped "$1"; then
        echo "shoot.sh: SAVE_AS_DIALOG=gtk, but the app never mapped libgtk" >&2; return 1
      fi ;;
    zenity)
      if gtk_mapped "$1"; then
        echo "shoot.sh: the app loaded GTK during a SAVE_AS_DIALOG=zenity run" >&2; return 1
      fi
      if [ -z "$(zenity_save_call "$2")" ]; then
        echo "shoot.sh: SAVE_AS_DIALOG=zenity, but the real zenity never ran --file-selection --save" >&2; return 1
      fi ;;
  esac
  return 0
}
# The shim calls the opt-in tolerates, only once `save_as` has opened the
# dialog (save_as_ran): a call from any other dialog (File > Open) still
# fails the run. themed: the zenity probe that hit the shim. gtk: none.
# zenity: the probe and the Save As call, both through the gate.
save_as_ran=""
untolerated_shim_calls() {
  if save_as_allowed && [ -n "$save_as_ran" ]; then
    case "$SAVE_AS_DIALOG" in
      themed) grep -vx 'zenity --version' "$1" || true ;;
      zenity) grep -vxF -e "$zenity_real_version" -e "$zenity_real_save" "$1" | grep -v '^zenity(args) ' || true ;;
      *) cat "$1" ;;
    esac
  else
    cat "$1"
  fi
}
# The zenity gate (SAVE_AS_DIALOG=zenity): writes the shim directory's
# zenity, which runs the real one ($1, an absolute path) for two argument
# lists only, read one argument at a time:
#   - exactly `--version` (FerrisPad's probe and FLTK's);
#   - FLTK's Save As (Fl_Native_File_Chooser_Zenity.cxx, build_command), in
#     its order: [--title TITLE] --file-selection --save
#     [--confirm-overwrite] [--filename=PATH] [--file-filter=F]...
# Anything else (another mode, --multiple, --directory, --display, a flag
# hidden in a value, an extra argument) is logged and fails, as the shim
# did. The log lines carry no argument text except the one-line
# "zenity(args)" record, newlines flattened, so no value can forge a line.
write_zenity_gate() { # write_zenity_gate REAL-ZENITY SHIM-DIR LOG
  cat > "$2/zenity" <<EOF
#!/bin/sh
log=$(printf %q "$3")
real=$(printf %q "$1")
flat() { printf '%s' "\$*" | tr '\n\r' '  '; }
# FLTK's Save As argument list, one argument at a time (its own "\$@").
fltk_save_as() {
  if [ "\${1:-}" = --title ]; then
    [ \$# -ge 2 ] || return 1
    shift 2
  fi
  [ "\${1:-}" = --file-selection ] && [ "\${2:-}" = --save ] || return 1
  shift 2
  if [ "\${1:-}" = --confirm-overwrite ]; then shift; fi
  case "\${1:-}" in --filename=*) shift ;; esac
  while [ \$# -gt 0 ]; do
    case "\$1" in --file-filter=*) shift ;; *) return 1 ;; esac
  done
  return 0
}
if [ \$# -eq 1 ] && [ "\$1" = --version ]; then
  echo 'zenity(real) --version' >> "\$log"
  exec "\$real" --version
fi
if fltk_save_as "\$@"; then
  echo 'zenity(real) --file-selection --save' >> "\$log"
  printf 'zenity(args) %s\n' "\$(flat "\$@")" >> "\$log"
  exec "\$real" "\$@"
fi
printf 'zenity %s\n' "\$(flat "\$@")" >> "\$log"
exit 1
EOF
  chmod +x "$2/zenity"
}
# Whether `shot NAME REGEX` may take zenity's "Save As" window: only when
# REGEX matches that title.
shot_falls_back_to_save_as() { [[ "Save As" =~ $1 ]]; }
# The windows titled "Save As" of the app (pid $1) or of a process with
# this run's marker: the dialog's process is the app (themed, gtk) or the
# zenity it started.
save_as_windows() {
  local w wp ok_pids
  ok_pids=" $1 $(marked | tr '\n' ' ') "
  for w in $(xdotool search --all --onlyvisible --name '^Save As$' 2>/dev/null); do
    wp=$(xdotool getwindowpid "$w" 2>/dev/null) || continue
    case "$ok_pids" in *" $wp "*) echo "$w $wp" ;; esac
  done
}

# 4. Keys that open a file dialog are refused (also used by --selftest).
forbidden_key() {
  local k
  for k in "$@"; do
    case "${k,,}" in
      ctrl+o|ctrl+s|ctrl+shift+s|shift+ctrl+s) return 0 ;;
    esac
  done
  return 1
}

if [ -n "$selftest" ]; then
  log=$out/selftest.log
  fail=0
  check() { if eval "$2"; then echo "ok   $1"; else echo "FAIL $1"; fail=1; fi; }
  {
    echo "DBUS_SESSION_BUS_ADDRESS=$DBUS_SESSION_BUS_ADDRESS"
    echo "user bus=$SHOOT_OUTER_BUS"
    echo "XDG_RUNTIME_DIR=$XDG_RUNTIME_DIR DISPLAY=$DISPLAY (user: ${SHOOT_OUTER_DISPLAY:-none}) GDK_BACKEND=$GDK_BACKEND"
    check "private bus differs from the user's" '[ "$DBUS_SESSION_BUS_ADDRESS" != "$SHOOT_OUTER_BUS" ]'
    check "no portal on the private bus" '! dbus-send --session --print-reply --dest=org.freedesktop.portal.Desktop /org/freedesktop/portal/desktop org.freedesktop.DBus.Peer.Ping >/dev/null 2>&1'
    check "runtime dir is empty and private" '[ -z "$(ls -A "$XDG_RUNTIME_DIR")" ] && [ "$(stat -c %a "$XDG_RUNTIME_DIR")" = 700 ]'
    check "no WAYLAND_DISPLAY" '[ -z "${WAYLAND_DISPLAY:-}" ]'
    check "DISPLAY is this run's Xvfb, not the user's" 'display_ok && [ "$DISPLAY" != "${SHOOT_OUTER_DISPLAY:-}" ]'
    check "the X server on DISPLAY is this run's own Xvfb" 'server_is_ours'
    check "the server check refuses another server" '! (DISPLAY=:98; server_is_ours) && ! (DISPLAY=:0; server_is_ours)'
    check "this run holds its display reservation" '! flock -n "/tmp/ferrispad-shoot-display-${DISPLAY#:}.lock" true'
    check "the display guard refuses :0 and :1" '! (DISPLAY=:0; display_ok) && ! (DISPLAY=:1; display_ok) && ! (SHOOT_DISPLAY=:0 DISPLAY=:0; display_ok)'
    check "zenity is the shim and fails" '[ "$(command -v zenity)" = "$shims/zenity" ] && ! zenity --info --text=selftest'
    check "xdg-open is the shim and fails" '[ "$(command -v xdg-open)" = "$shims/xdg-open" ] && ! xdg-open https://example.invalid'
    check "the shim logged both calls" 'grep -q "^zenity --info" "$shim_log" && grep -q "^xdg-open https" "$shim_log"'
    check "key refuses ctrl+o" 'forbidden_key ctrl+o'
    check "key refuses ctrl+shift+s" 'forbidden_key ctrl+shift+s'
    check "key allows ctrl+t" '! forbidden_key ctrl+t'
    # The SAVE_AS_DIALOG opt-in (T0202, T0204): themed, gtk, zenity; container only.
    # The checks stand in a container with a marker of their own, so they
    # pass on a Linux host too; the real marker is checked below.
    : > "$work/dockerenv"
    check "a container is FERRISPAD_CONTAINER=1, its marker and no user display" '(FERRISPAD_CONTAINER=1 container_marker=$work/dockerenv SHOOT_OUTER_DISPLAY=; in_container)'
    check "FERRISPAD_CONTAINER=1 alone is no container" '! (FERRISPAD_CONTAINER=1 container_marker=$work/no-such-marker SHOOT_OUTER_DISPLAY=; in_container) && ! (FERRISPAD_CONTAINER=1 container_marker=$work/dockerenv SHOOT_OUTER_DISPLAY=:0; in_container) && ! (FERRISPAD_CONTAINER=0 container_marker=$work/dockerenv SHOOT_OUTER_DISPLAY=; in_container)'
    check "gtk and zenity are refused with the variable but no container marker" '! (SAVE_AS_DIALOG=gtk FERRISPAD_CONTAINER=1 container_marker=$work/no-such-marker SHOOT_OUTER_DISPLAY=; save_as_allowed) && ! (SAVE_AS_DIALOG=zenity FERRISPAD_CONTAINER=1 container_marker=$work/no-such-marker SHOOT_OUTER_DISPLAY=; save_as_allowed)'
    check "gtk and zenity are refused with a user display behind the run" '! (SAVE_AS_DIALOG=gtk FERRISPAD_CONTAINER=1 container_marker=$work/dockerenv SHOOT_OUTER_DISPLAY=:0; save_as_allowed) && ! (SAVE_AS_DIALOG=zenity FERRISPAD_CONTAINER=1 container_marker=$work/dockerenv SHOOT_OUTER_DISPLAY=:1; save_as_allowed)'
    check "the container marker is the script's own, not the environment's" '[ "$(grep -c "^container_marker=" "$self")" = 1 ] && grep -qx "container_marker=/.dockerenv" "$self"'
    check "the opt-in comes from the scenario: SAVE_AS_DIALOG is reset before it is sourced" '[ "$(awk "/^SAVE_AS_DIALOG=\"\"\$/ { r = NR } /^source \"\\\$scen\"\$/ { s = NR } END { print (r && s && r < s) }" "$self")" = 1 ]'
    check "shot falls back to zenity's window only for a Save As regex" 'shot_falls_back_to_save_as "Save As" && shot_falls_back_to_save_as "^Save As$" && shot_falls_back_to_save_as "Save" && ! shot_falls_back_to_save_as "Open" && ! shot_falls_back_to_save_as "^Find$"'
    check "save_as is refused without the opt-in" '! (unset SAVE_AS_DIALOG; FERRISPAD_CONTAINER=1 container_marker=$work/dockerenv SHOOT_OUTER_DISPLAY=; save_as_allowed)'
    check "the opt-in is refused outside the container" '! (SAVE_AS_DIALOG=themed; unset FERRISPAD_CONTAINER; save_as_allowed)'
    check "gtk and zenity are refused outside the container" '! (SAVE_AS_DIALOG=gtk; unset FERRISPAD_CONTAINER; save_as_allowed) && ! (SAVE_AS_DIALOG=zenity; FERRISPAD_CONTAINER=0; save_as_allowed)'
    check "the opt-in takes no other backend" '! (SAVE_AS_DIALOG=kdialog; FERRISPAD_CONTAINER=1 container_marker=$work/dockerenv SHOOT_OUTER_DISPLAY=; save_as_allowed) && ! (SAVE_AS_DIALOG=portal; FERRISPAD_CONTAINER=1 container_marker=$work/dockerenv SHOOT_OUTER_DISPLAY=; save_as_allowed) && ! (SAVE_AS_DIALOG="gtk zenity"; FERRISPAD_CONTAINER=1 container_marker=$work/dockerenv SHOOT_OUTER_DISPLAY=; save_as_allowed) && ! (SAVE_AS_DIALOG=GTK; FERRISPAD_CONTAINER=1 container_marker=$work/dockerenv SHOOT_OUTER_DISPLAY=; save_as_allowed)'
    check "the opt-in is honoured in the container" '(SAVE_AS_DIALOG=themed; FERRISPAD_CONTAINER=1 container_marker=$work/dockerenv SHOOT_OUTER_DISPLAY=; save_as_allowed) && (SAVE_AS_DIALOG=gtk; FERRISPAD_CONTAINER=1 container_marker=$work/dockerenv SHOOT_OUTER_DISPLAY=; save_as_allowed) && (SAVE_AS_DIALOG=zenity; FERRISPAD_CONTAINER=1 container_marker=$work/dockerenv SHOOT_OUTER_DISPLAY=; save_as_allowed)'
    check "key still refuses ctrl+shift+s with the opt-in" '(SAVE_AS_DIALOG=themed; FERRISPAD_CONTAINER=1 container_marker=$work/dockerenv SHOOT_OUTER_DISPLAY=; forbidden_key ctrl+shift+s) && (SAVE_AS_DIALOG=gtk; FERRISPAD_CONTAINER=1 container_marker=$work/dockerenv SHOOT_OUTER_DISPLAY=; forbidden_key ctrl+shift+s) && (SAVE_AS_DIALOG=zenity; FERRISPAD_CONTAINER=1 container_marker=$work/dockerenv SHOOT_OUTER_DISPLAY=; forbidden_key ctrl+o)'
    printf '%s\n' "7f00-7f01 r-xp 0 00:00 0 /nix/store/x-gtk+3/lib/libgtk-3.so.0" > "$work/maps-gtk"
    printf '%s\n' "7f00-7f01 r-xp 0 00:00 0 /nix/store/x-fltk/lib/libfltk.so" > "$work/maps-none"
    check "the GTK check finds a mapped libgtk" 'gtk_mapped "$work/maps-gtk" && ! gtk_mapped "$work/maps-none"'
    printf '%s\n' "zenity --version" "zenity --file-selection --save" > "$work/shim-calls"
    check "the opt-in tolerates only the zenity probe" '[ "$(SAVE_AS_DIALOG=themed FERRISPAD_CONTAINER=1 container_marker=$work/dockerenv SHOOT_OUTER_DISPLAY= save_as_ran=1 untolerated_shim_calls "$work/shim-calls")" = "zenity --file-selection --save" ]'
    check "the probe is not tolerated before save_as ran" '[ "$(SAVE_AS_DIALOG=themed FERRISPAD_CONTAINER=1 container_marker=$work/dockerenv SHOOT_OUTER_DISPLAY= save_as_ran= untolerated_shim_calls "$work/shim-calls" | wc -l)" = 2 ]'
    : > "$work/empty-log"
    check "themed: the end-of-run check fails a run that mapped libgtk" '! (SAVE_AS_DIALOG=themed FERRISPAD_CONTAINER=1 container_marker=$work/dockerenv SHOOT_OUTER_DISPLAY=; backend_at_end "$work/maps-gtk" "$work/empty-log" >/dev/null 2>&1) && (SAVE_AS_DIALOG=themed FERRISPAD_CONTAINER=1 container_marker=$work/dockerenv SHOOT_OUTER_DISPLAY=; backend_at_end "$work/maps-none" "$work/empty-log")'
    check "without the opt-in every shim call counts" '[ "$(unset SAVE_AS_DIALOG; untolerated_shim_calls "$work/shim-calls" | wc -l)" = 2 ]'
    # gtk (T0204): libgtk must be mapped at the end; no shim call tolerated.
    check "gtk: the end-of-run check needs a mapped libgtk" '(SAVE_AS_DIALOG=gtk FERRISPAD_CONTAINER=1 container_marker=$work/dockerenv SHOOT_OUTER_DISPLAY=; backend_at_end "$work/maps-gtk" "$work/empty-log") && ! (SAVE_AS_DIALOG=gtk FERRISPAD_CONTAINER=1 container_marker=$work/dockerenv SHOOT_OUTER_DISPLAY=; backend_at_end "$work/maps-none" "$work/empty-log" >/dev/null 2>&1)'
    check "gtk: no shim call is tolerated, not even the probe" '[ "$(SAVE_AS_DIALOG=gtk FERRISPAD_CONTAINER=1 container_marker=$work/dockerenv SHOOT_OUTER_DISPLAY= save_as_ran=1 untolerated_shim_calls "$work/shim-calls" | wc -l)" = 2 ]'
    # zenity (T0204): the gate lets the real zenity run for the probe and a
    # Save As only; the run needs that Save As, and no libgtk in the app.
    mkdir -p "$work/zgate"
    printf '#!/bin/sh\necho "real $*" >> %q\n' "$work/zgate/real.log" > "$work/zgate/real-zenity"
    chmod +x "$work/zgate/real-zenity"
    : > "$work/zgate/gate.log"
    write_zenity_gate "$work/zgate/real-zenity" "$work/zgate" "$work/zgate/gate.log"
    "$work/zgate/zenity" --version
    "$work/zgate/zenity" --title "Save As" --file-selection --save --filename=/x/Untitled.txt
    : > "$work/zgate/real.log"; : > "$work/zgate/gate.log"
    # gate_passes ARGS... — the gate ran the real zenity with exactly ARGS.
    gate_passes() {
      : > "$work/zgate/real.log"
      "$work/zgate/zenity" "$@" && [ "$(cat "$work/zgate/real.log")" = "real $*" ]
    }
    # gate_refuses ARGS... — the gate failed, the real zenity never ran, and
    # the log got one line, starting "zenity " (a failing shim call).
    gate_refuses() {
      local before
      : > "$work/zgate/real.log"
      before=$(wc -l < "$work/zgate/gate.log")
      ! "$work/zgate/zenity" "$@" && [ ! -s "$work/zgate/real.log" ] &&
        [ "$(wc -l < "$work/zgate/gate.log")" = $((before + 1)) ] &&
        tail -1 "$work/zgate/gate.log" | grep -q '^zenity '
    }
    check "zenity gate: the probe reaches the real zenity" 'gate_passes --version'
    check "zenity gate: FLTK's Save As reaches the real zenity" 'gate_passes --title "Save As" --file-selection --save --filename=/x/Untitled.txt && gate_passes --file-selection --save && gate_passes --title T --file-selection --save --confirm-overwrite --filename=/x/a.txt "--file-filter=Text|*.txt" "--file-filter=All|*"'
    check "zenity gate: a mode in a value is not a mode" 'gate_refuses --info "--text=x --file-selection --save y" && gate_refuses --title "--file-selection --save" --info && gate_refuses "--file-selection --save"'
    check "zenity gate: other modes and Save As with extra flags are refused" 'gate_refuses --info --text=x && gate_refuses --file-selection && gate_refuses --file-selection --directory && gate_refuses --file-selection --save --multiple && gate_refuses --file-selection --multiple --save && gate_refuses --save --file-selection && gate_refuses --version --info && gate_refuses --title'
    check "zenity gate: --display is refused anywhere" 'gate_refuses --display=:0 --file-selection --save && gate_refuses --file-selection --save --display=:0 && gate_refuses --title T --display :0 --file-selection --save && gate_refuses --file-selection --save --filename=/x --display=:0'
    gate_refuses --info "--text=$(printf 'a\nzenity(real) --file-selection --save\nzenity(real) --version')" || true
    check "zenity gate: a newline in an argument forges no log line" '[ "$(grep -cxF "zenity(real) --version" "$work/zgate/gate.log")" = 1 ] && [ "$(grep -cxF "zenity(real) --file-selection --save" "$work/zgate/gate.log")" = 3 ] && [ "$(grep -c "^zenity(args) " "$work/zgate/gate.log")" = 3 ] && [ "$(grep -vcE "^zenity(\(real\)|\(args\))? " "$work/zgate/gate.log")" = 0 ] && tail -1 "$work/zgate/gate.log" | grep -q "^zenity --info --text=a zenity(real)"'
    check "zenity: only the gate's fixed lines are tolerated" '[ "$(SAVE_AS_DIALOG=zenity FERRISPAD_CONTAINER=1 container_marker=$work/dockerenv SHOOT_OUTER_DISPLAY= save_as_ran=1 untolerated_shim_calls "$work/zgate/gate.log" | grep -vc "^zenity --")" = 0 ] && [ "$(SAVE_AS_DIALOG=zenity FERRISPAD_CONTAINER=1 container_marker=$work/dockerenv SHOOT_OUTER_DISPLAY= save_as_ran=1 untolerated_shim_calls "$work/zgate/gate.log" | wc -l)" = "$(grep -c "^zenity --" "$work/zgate/gate.log")" ]'
    printf '%s\n' "zenity(real) --file-selection --save --multiple" "zenity(real) --version --info" "zenity --info" > "$work/zgate/near"
    check "zenity: a near-miss of a fixed line is not tolerated" '[ "$(SAVE_AS_DIALOG=zenity FERRISPAD_CONTAINER=1 container_marker=$work/dockerenv SHOOT_OUTER_DISPLAY= save_as_ran=1 untolerated_shim_calls "$work/zgate/near" | wc -l)" = 3 ] && ! (SAVE_AS_DIALOG=zenity FERRISPAD_CONTAINER=1 container_marker=$work/dockerenv SHOOT_OUTER_DISPLAY=; backend_at_end "$work/maps-none" "$work/zgate/near" >/dev/null 2>&1)'
    check "zenity: a call that hit the shim is not tolerated" '[ -n "$(SAVE_AS_DIALOG=zenity FERRISPAD_CONTAINER=1 container_marker=$work/dockerenv SHOOT_OUTER_DISPLAY= save_as_ran=1 untolerated_shim_calls "$work/shim-calls")" ]'
    check "zenity: the end-of-run check needs the real Save As and no libgtk" '(SAVE_AS_DIALOG=zenity FERRISPAD_CONTAINER=1 container_marker=$work/dockerenv SHOOT_OUTER_DISPLAY=; backend_at_end "$work/maps-none" "$work/zgate/gate.log") && ! (SAVE_AS_DIALOG=zenity FERRISPAD_CONTAINER=1 container_marker=$work/dockerenv SHOOT_OUTER_DISPLAY=; backend_at_end "$work/maps-none" "$work/shim-calls" >/dev/null 2>&1) && ! (SAVE_AS_DIALOG=zenity FERRISPAD_CONTAINER=1 container_marker=$work/dockerenv SHOOT_OUTER_DISPLAY=; backend_at_end "$work/maps-gtk" "$work/zgate/gate.log" >/dev/null 2>&1)'
    check "the selftest's zenity is still the failing shim" '[ "$(command -v zenity)" = "$shims/zenity" ] && ! grep -q "zenity(real)" "$shims/zenity"'
    # The app's environment: only the allowlist, with private HOME and TMPDIR.
    appenv=$(env -i "${app_env[@]}" /usr/bin/env)
    check "app env drops the session's variables" '! grep -qE "^(WAYLAND_DISPLAY|AT_SPI_BUS_ADDRESS|SESSION_MANAGER|BROWSER|XDG_SESSION|GNOME_|SSH_AUTH_SOCK)" <<<"$appenv"'
    check "app env has a private HOME, TMPDIR and SHELL=/bin/sh" 'grep -qx "HOME=$work/home" <<<"$appenv" && grep -qx "TMPDIR=$work/tmp" <<<"$appenv" && grep -qx "SHELL=/bin/sh" <<<"$appenv"'
    check "app env puts the shims first in PATH" 'grep -q "^PATH=$shims:" <<<"$appenv"'
    check "the real font still resolves with the private HOME" '[ "$(env -i "${app_env[@]}" fc-match -f "%{family[0]}" sans)" = "Noto Sans" ]'
    # A child that leaves the process group is still found by its marker.
    env -i "${app_env[@]}" setsid sleep 60 &
    disown
    sleep 0.5
    stray=$(marked)
    check "the marker sweep finds a setsid child" '[ -n "$stray" ]'
    kill -9 $stray 2>/dev/null || true; sleep 0.3
    check "the marker sweep is clean after the kill" '[ -z "$(marked)" ]'
  } 2>&1 | tee "$log"
  grep -q '^FAIL' "$log" && exit 1
  exit 0
fi

# ---- the run -------------------------------------------------------------------
SETTINGS_EXTRA=""
OPEN_FILES=()
# Only the scenario opts in: never the caller's environment (T0204 review).
SAVE_AS_DIALOG=""
# shellcheck source=/dev/null
source "$scen"
declare -F scenario >/dev/null || { echo "$scen defines no scenario function" >&2; exit 2; }
if [ -n "${SAVE_AS_DIALOG:-}" ] && ! save_as_allowed; then
  refuse "SAVE_AS_DIALOG=$SAVE_AS_DIALOG: only 'themed', 'gtk' or 'zenity', and only inside the Linux container of scripts/linux-container.sh, whose only display is this run's Xvfb"
fi
# The backend's packages, from the flake.lock's nixpkgs (T0204), for the app
# only: the shell running this script gets none of them.
store_path() { "${nix_xdg[@]}" nix build --no-link --print-out-paths "nixpkgs#$1" | head -1; }
case "${SAVE_AS_DIALOG:-}" in
  gtk)
    gtk3=$(store_path gtk3.out) && schemas=$(store_path gsettings-desktop-schemas) &&
      adwaita=$(store_path adwaita-icon-theme) && hicolor=$(store_path hicolor-icon-theme) &&
      rsvg=$(store_path librsvg) || refuse "SAVE_AS_DIALOG=gtk: could not fetch GTK 3 from nixpkgs"
    [ -e "$gtk3/lib/libgtk-3.so.0" ] || refuse "SAVE_AS_DIALOG=gtk: no libgtk-3.so.0 in $gtk3"
    data_dirs=$(printf '%s:' "$gtk3"/share/gsettings-schemas/* "$schemas"/share/gsettings-schemas/*)
    app_env+=(
      "LD_LIBRARY_PATH=$gtk3/lib" "XDG_DATA_DIRS=$data_dirs$adwaita/share:$hicolor/share"
      "GTK_USE_PORTAL=0" "GDK_DEBUG=no-portals" "NO_AT_BRIDGE=1" "GSETTINGS_BACKEND=memory"
    )
    loaders=$(echo "$rsvg"/lib/gdk-pixbuf-2.0/*/loaders.cache)
    [ -f "$loaders" ] && app_env+=("GDK_PIXBUF_MODULE_FILE=$loaders")
    ;;
  zenity)
    real_zenity=$(store_path zenity)/bin/zenity
    [ -x "$real_zenity" ] || refuse "SAVE_AS_DIALOG=zenity: no zenity from nixpkgs"
    write_zenity_gate "$real_zenity" "$shims" "$shim_log"
    app_env+=("GTK_USE_PORTAL=0" "GDK_DEBUG=no-portals" "NO_AT_BRIDGE=1" "GSETTINGS_BACKEND=memory")
    ;;
esac
fixtures=$(dirname "$scen")/fixtures
args=()
for f in "${OPEN_FILES[@]}"; do
  [ -f "$fixtures/$f" ] || { echo "no fixture: $fixtures/$f" >&2; exit 2; }
  cp "$fixtures/$f" "$work/files/"
  args+=("$work/files/$f")
done
extra=${SETTINGS_EXTRA:+, $SETTINGS_EXTRA}
cat > "$XDG_CONFIG_HOME/ferrispad/settings.json" <<EOF
{"theme_mode": "$mode", "font_size": $font, "tabs_enabled": true,
 "auto_check_updates": false, "auto_check_plugin_updates": false,
 "window": {"x": 0, "y": 0, "width": $win_w, "height": $win_h, "maximized": false}$extra}
EOF

name=$(basename "$scen" .sh)
log=$out/$name-$theme.log
{
  echo "binary: $bin"
  echo "scenario: $scen  theme: $theme  font: $font  size: $size"
  echo "open: ${OPEN_FILES[*]:-(none)}"
  echo "sans: $(fc-match sans)  mono: $(fc-match monospace)"
  echo "bus: $DBUS_SESSION_BUS_ADDRESS  runtime: $XDG_RUNTIME_DIR  display: $DISPLAY"
  echo "settings: $(tr -d '\n' < "$XDG_CONFIG_HOME/ferrispad/settings.json")"
  echo "---- app stdout/stderr ----"
} > "$log"

# 6. Own process group, so the end of the run can kill everything it spawned;
# the SHOOT_RUN_ID sweep below catches what leaves the group.
(cd "$work/files" && exec env -i "${app_env[@]}" setsid "$bin" "${args[@]}") >>"$log" 2>&1 &
pid=$!

stop_group() {
  kill -- -"$pid" 2>/dev/null || kill "$pid" 2>/dev/null || true
  sleep 0.5
  kill -9 -- -"$pid" 2>/dev/null || true
}
die() {
  echo "shoot.sh: $*" | tee -a "$log" >&2
  stop_group
  exit 1
}

# Wait for the main window. xdotool ORs its criteria unless --all is given.
wid=""
for _ in $(seq 1 60); do
  kill -0 "$pid" 2>/dev/null || die "the app exited before its window appeared (see $log)"
  wid=$(xdotool search --all --onlyvisible --pid "$pid" --name 'FerrisPad' 2>/dev/null | head -1 || true)
  [ -n "$wid" ] && break
  sleep 0.5
done
[ -n "$wid" ] || die "no FerrisPad window after 30 s (see $log)"

# ---- helpers ----------------------------------------------------------------
cpu_ticks() { awk '{print $14 + $15}' "/proc/${1:-$pid}/stat" 2>/dev/null || echo gone; }
# Wait until another process of the run (a dialog's) uses no CPU, at most S s.
wait_idle_pid() {
  local p=$1 limit=${2:-15} last now i
  last=$(cpu_ticks "$p")
  for i in $(seq 1 $((limit * 4))); do
    sleep 0.25
    now=$(cpu_ticks "$p")
    [ "$now" = gone ] && return 0
    if [ "$now" = "$last" ]; then sleep 0.25; return 0; fi
    last=$now
  done
}
wait_idle() {
  local limit=${1:-15} last now i
  last=$(cpu_ticks)
  for i in $(seq 1 $((limit * 4))); do
    sleep 0.25
    now=$(cpu_ticks)
    [ "$now" = gone ] && die "the app exited during the scenario (see $log)"
    if [ "$now" = "$last" ]; then sleep 0.25; return 0; fi
    last=$now
  done
  echo "shoot.sh: still busy after ${limit}s" >> "$log"
}
# FLTK must see the pointer arrive before the button: a click chained to the
# move in one xdotool call is lost. Hence the separate calls and the pause.
point() { xdotool mousemove --window "$wid" "$1" "$2"; sleep 0.2; }
click() { point "$1" "$2"; xdotool click 1; wait_idle; }
dclick() { point "$1" "$2"; xdotool click --repeat 2 --delay 80 1; wait_idle; }
key() {
  forbidden_key "$@" && die "key $* would open a file dialog: open fixtures with OPEN_FILES instead"
  xdotool key --clearmodifiers "$@"; wait_idle
}
type() { xdotool type --delay 25 -- "$1"; wait_idle; }
# File → Save As… by the menu, with the SAVE_AS_DIALOG opt-in only. The
# keyboard walks the File menu (New, Open…, Open Recent, Save, Save As…);
# the checks below fail the run if anything else opened. GTK and zenity
# take longer to start than the themed chooser: up to 30 s.
save_as() {
  save_as_allowed || die "save_as needs SAVE_AS_DIALOG=themed, gtk or zenity, in the Linux container"
  local dlg="" dpid="" i
  save_as_ran=1
  menu File
  for i in 1 2 3 4 5; do xdotool key Down; sleep 0.1; done
  xdotool key Return
  for i in $(seq 1 120); do
    read -r dlg dpid < <(save_as_windows "$pid" | tail -1) || true
    [ -n "$dlg" ] && break
    kill -0 "$pid" 2>/dev/null || die "the app exited during save_as (see $log)"
    sleep 0.25
  done
  [ -n "$dlg" ] || die "save_as: no 'Save As' window of the app or of this run's processes opened"
  case "$SAVE_AS_DIALOG" in
    themed|zenity)
      gtk_mapped "/proc/$pid/maps" && die "save_as: the app loaded GTK; SAVE_AS_DIALOG=$SAVE_AS_DIALOG must not" ;;
    gtk)
      gtk_mapped "/proc/$pid/maps" || die "save_as: SAVE_AS_DIALOG=gtk, but the app has not mapped libgtk" ;;
  esac
  case "$SAVE_AS_DIALOG" in
    zenity) [ "$dpid" != "$pid" ] || die "save_as: the 'Save As' window is the app's, not zenity's" ;;
    *) [ "$dpid" = "$pid" ] || die "save_as: the 'Save As' window belongs to process $dpid, not the app" ;;
  esac
  [ -z "$(untolerated_shim_calls "$shim_log")" ] || die "save_as: the app called a shimmed tool: $(tr '\n' ';' < "$shim_log")"
  echo "save_as: $SAVE_AS_DIALOG dialog, window $dlg of process $dpid ($(tr '\0' ' ' < "/proc/$dpid/cmdline" 2>/dev/null | cut -c1-120))" >> "$log"
  case "$SAVE_AS_DIALOG" in
    gtk) echo "save_as: libgtk mapped: $(grep -o '/[^ ]*libgtk[^ ]*' "/proc/$pid/maps" | sort -u | tr '\n' ' ')" >> "$log" ;;
    zenity) sed 's/^/save_as: gate: /' "$shim_log" >> "$log" ;;
  esac
  # The pointer, left on the menu bar, would rest on the dialog (at 0,0
  # with no window manager) and show a tooltip: park it in the corner.
  xdotool mousemove 1919 1199
  wait_idle_pid "$dpid"
  wait_idle
}
# The keyboard focus, with no window manager to give it (T0129). X input
# focus on the main window is enough: FLTK sends the keys to its focused
# widget, or to its shortcuts on the start page. It touches no widget,
# where a click (the old way) moved the editor's cursor to the click.
# --sync waits for the focus; the timeout turns a focus that never lands
# into a failed run instead of a hang.
focus_main() {
  timeout 10 xdotool windowfocus --sync "$wid" ||
    die "could not give the main window the keyboard focus"
  wait_idle
}
menu() {
  local order=(File Edit View Format Plugins Help) i n=-1
  for i in "${!order[@]}"; do [ "${order[$i]}" = "$1" ] && n=$i; done
  [ "$n" -ge 0 ] || die "unknown menu: $1"
  point 20 12
  xdotool click 1
  sleep 0.3
  for ((i = 0; i < n; i++)); do xdotool key Right; sleep 0.1; done
  wait_idle
}
save_png() {
  magick "$1" -resize '1600x>' -strip -define png:compression-level=9 "$1"
  echo "shot: $1 ($2)" | tee -a "$log"
}
shot() {
  local file=$out/$1-$theme.png target=$wid geo x y w h
  if [ -n "${2:-}" ]; then
    target=$(xdotool search --all --onlyvisible --pid "$pid" --name "$2" 2>/dev/null | tail -1 || true)
    # A zenity Save As is zenity's window, not the app's (T0204).
    # Only for a REGEX that matches its title; any other one fails as before.
    if [ -z "$target" ] && [ "${SAVE_AS_DIALOG:-}" = zenity ] && [ -n "$save_as_ran" ] &&
       shot_falls_back_to_save_as "$2"; then
      target=$(save_as_windows "$pid" | awk '{ print $1 }' | tail -1)
    fi
    [ -n "$target" ] || die "no window matching '$2' for shot $1"
  fi
  geo=$(xdotool getwindowgeometry --shell "$target")
  x=$(sed -n 's/^X=//p' <<<"$geo"); y=$(sed -n 's/^Y=//p' <<<"$geo")
  w=$(sed -n 's/^WIDTH=//p' <<<"$geo"); h=$(sed -n 's/^HEIGHT=//p' <<<"$geo")
  # Crop the screen, not the window, so open menus and popups over it show.
  import -window root -crop "${w}x${h}+${x}+${y}" +repage "$file"
  save_png "$file" "${w}x${h}"
}
shot_screen() {
  local file=$out/$1-$theme.png
  import -window root "$file"
  save_png "$file" screen
}

# ---- run --------------------------------------------------------------------
wait_idle
focus_main
scenario
kill -0 "$pid" 2>/dev/null || die "the app exited during the scenario (see $log)"
backend_ok=1
backend_at_end "/proc/$pid/maps" "$shim_log" 2>>"$log" || backend_ok=""
stop_group
wait "$pid" 2>/dev/null || true
status=0
if [ -z "$backend_ok" ]; then
  echo "shoot.sh: the SAVE_AS_DIALOG=$SAVE_AS_DIALOG check at the end failed (see $log)" >&2
  status=1
fi
if pgrep -g "$pid" >/dev/null 2>&1; then
  echo "shoot.sh: processes outlived the app: $(pgrep -a -g "$pid" | tr '\n' ';')" | tee -a "$log" >&2
  kill -9 -- -"$pid" 2>/dev/null || true
  status=1
fi
left=$(marked)
if [ -n "$left" ]; then
  echo "shoot.sh: processes with this run's marker outlived it: $(for p in $left; do tr '\0' ' ' < /proc/$p/cmdline 2>/dev/null; echo ';'; done)" | tee -a "$log" >&2
  kill -9 $left 2>/dev/null || true
  status=1
fi
if [ -n "$(untolerated_shim_calls "$shim_log")" ]; then
  { echo "shoot.sh: the app called a shimmed tool:"; cat "$shim_log"; } | tee -a "$log" >&2
  status=1
fi
if grep -n -E "panicked|assertion|Assertion|Segmentation fault|core dumped" "$log" >&2; then
  echo "shoot.sh: the log shows a panic or an assert (see $log)" >&2
  status=1
fi
[ "$status" = 0 ] && echo "ok: $name ($theme) -> $out" | tee -a "$log"
exit "$status"
