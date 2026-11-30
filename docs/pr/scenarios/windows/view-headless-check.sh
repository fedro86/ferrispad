#!/usr/bin/env bash
# view-headless-check.sh OUTDIR: checks `winvm.sh up --view` with no
# window anywhere (T0152). It boots a run with the VNC socket and checks:
# the socket's mode, QMP's query-vnc, that QEMU listens on no TCP port
# but the SSH forward, and that `view` refuses with no TTY. Then a
# GUI-less RFB client (rfb-check.py) types into Notepad through the VNC
# server and reads the frame back; it is compared with QMP's screendump.
# Ends with down. No viewer is ever started.
#
# Run on the host, from the repo root, with the tools on PATH:
#   env -u DISPLAY -u WAYLAND_DISPLAY -u WAYLAND_SOCKET -u DBUS_SESSION_BUS_ADDRESS \
#     nix shell nixpkgs#python3 nixpkgs#socat nixpkgs#qemu_kvm nixpkgs#swtpm nixpkgs#xorriso \
#     nixpkgs#jq nixpkgs#openssh nixpkgs#curl nixpkgs#util-linux \
#     --command bash docs/pr/scenarios/windows/view-headless-check.sh <outdir>
set -u
[[ $# -eq 1 ]] || { echo "usage: $0 OUTDIR" >&2; exit 2; }
HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
W=$HERE/../../../../.claude/skills/winvm/winvm.sh
O=$1; mkdir -p "$O"
RUN=${WINVM_HOME:-$HOME/.local/share/winvm}/run
step() { echo; echo "== $*"; }
step "up --view"; "$W" up --view || exit 1
step "the socket"; stat -c '%A %U %n' "$RUN" "$RUN/vnc.sock"
step "QMP query-vnc"
printf '%s\n%s\n' '{"execute":"qmp_capabilities"}' '{"execute":"query-vnc"}' | socat -t 2 - "UNIX-CONNECT:$RUN/qmp.sock" | tail -1
step "the run's QEMU listeners"
qpid=$(cat "$RUN/qemu.pid")
echo "TCP:"; ss -ltnp 2>/dev/null | grep -E "pid=${qpid}[,)]" || echo "  none"
echo "unix:"; ss -lxp 2>/dev/null | grep -E "pid=${qpid}[,)]" || echo "  none"
step "view with no TTY (must refuse; nothing opens)"
"$W" view < /dev/null; echo "view exit: $?"
step "Notepad, focused"
"$W" launch 'C:\Windows\System32\notepad.exe'
"$W" wait-window 'Notepad' 60 && "$W" focus 'Notepad' 20
step "RFB: handshake, keys, frame"
python3 -I "$HERE/rfb-check.py" "$RUN/vnc.sock" "$O/vnc-frame.ppm" "vnc ok 123"
step "QMP screendump of the same screen"
printf '%s\n%s\n' '{"execute":"qmp_capabilities"}' "{\"execute\":\"screendump\",\"arguments\":{\"filename\":\"$O/qmp-frame.ppm\"}}" | socat -t 3 - "UNIX-CONNECT:$RUN/qmp.sock" | tail -1
sleep 1
python3 -I "$HERE/ppm-tools.py" diff "$O/vnc-frame.ppm" "$O/qmp-frame.ppm"
python3 -I "$HERE/ppm-tools.py" png "$O/vnc-frame.ppm" "$O/vnc-frame.png"
step "down"; "$W" down
step "leftovers"; pgrep -a -x '.qemu-system-x8|qemu-system-x86|swtpm|vncviewer' || echo none-left
