#!/usr/bin/env bash
# The quality gates (T0122): fmt, clippy with -D warnings, then the full test
# suite, in the project's Nix dev shell. Run it on the host, where nix is:
#
#   scripts/gates.sh [<checkout>]          # default: the current directory
#
# From the VSCode Flatpak sandbox:
#
#   flatpak-spawn --host bash -lc "<checkout>/scripts/gates.sh <checkout>"
#
# The tests build real FLTK windows (tests/ui_dialogs.rs, start_page_layout,
# fltk_main_thread, ...), so they never run on the caller's screen:
#   - DISPLAY, WAYLAND_DISPLAY and WAYLAND_SOCKET are removed, and xvfb-run -a
#     starts a private Xvfb for them, as CI does;
#   - FLTK_BACKEND=x11 and an empty, private XDG_RUNTIME_DIR: fltk is built
#     with use-wayland, and where its Wayland backend is compiled in, it
#     tries wl_display_connect(NULL) first, which falls back to wayland-0 in
#     XDG_RUNTIME_DIR, the user's compositor;
#   - DBUS_SESSION_BUS_ADDRESS is removed, so no test reaches the user's
#     session bus (portals, notifications).
# FERRISPAD_REQUIRE_UI_TESTS=1 makes a missing display a failure instead of
# a skip, and makes the UI tests check that FLTK really opened that private
# X display (tests/support/ui_layout.rs). The pre-commit hook
# (.claude/hooks/pre-commit-gates.sh) runs this script before every commit.
#
# On a macOS host (T0194) there is no Nix and no Xvfb, and the UI tests would
# open their windows on the user's screen. This script then re-runs itself
# inside an arm64 Linux container (scripts/linux-container.sh: Docker
# Desktop, image nixos/nix), where the Linux path below runs unchanged: the
# same nix develop, the same xvfb-run -a, the same private environment. The
# checkout is mounted at its own path; the Nix store, cargo's registry and
# a per-checkout target dir are cached volumes, so a second run is
# incremental and the Linux build never mixes with the host's target/. The
# container is named for the checkout and removed when this run is stopped.
#
# Written for bash 3.2 (macOS's /bin/bash) as well as bash 5.
#
# Test seams (.claude/hooks/test-pre-commit-gates.sh), never set them by hand:
#   FERRISPAD_GATES_LINKS_DONE  set: the harness-link check already ran (on
#                           the macOS host, before the container).
#   FERRISPAD_GATES_CMD     replaces the cargo gates; it runs as the test step,
#                           in the private-display environment, outside nix.
#   FERRISPAD_GATES_XVFB    replaces `xvfb-run -a` (from nixpkgs).
#   FERRISPAD_GATES_OS      replaces `uname -s` (Darwin takes the container).
#   FERRISPAD_GATES_DOCKER  replaces `docker` (in scripts/linux-container.sh).
set -euo pipefail

cd "${1:-.}"

# The harness links first (T0201): every .agents/ skill and rule linked for
# Claude Code and Cursor. Well under a second, so a broken link fails before
# a container or a build starts. The checkout's own copy judges its own
# layout; an older checkout without it has nothing to check. On a macOS host
# it runs here, on the host, and not again in the container.
if [[ -z "${FERRISPAD_GATES_LINKS_DONE:-}" && -f scripts/check-harness-links.sh ]]; then
  "${BASH:-bash}" scripts/check-harness-links.sh "$(pwd -P)"
fi

if [[ "${FERRISPAD_GATES_OS:-$(uname -s)}" == Darwin ]]; then
  # scripts/linux-container.sh (next to this file) holds the container: the
  # mounts, the cache volumes, the Docker check. This file goes in at
  # /ferrispad-gates.sh, since the hook runs the copy that ships with it,
  # which need not be in the checkout.
  self="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)/$(basename -- "${BASH_SOURCE[0]}")"
  pass=(-e FERRISPAD_GATES_LINKS_DONE=1)
  for var in FERRISPAD_GATES_CMD FERRISPAD_GATES_XVFB; do
    if [[ -n "${!var:-}" ]]; then pass+=(-e "$var"); fi
  done
  exec "${BASH:-bash}" "$(dirname -- "$self")/linux-container.sh" -v "$self:/ferrispad-gates.sh:ro" \
    "${pass[@]}" -- bash /ferrispad-gates.sh "$(pwd -P)"
fi

if [[ -n "${FERRISPAD_GATES_CMD:-}" ]]; then
  devshell=()
  lint=true
  tests=$FERRISPAD_GATES_CMD
else
  devshell=(nix develop --command)
  lint='cargo fmt --check && cargo clippy --all-targets --all-features -- -D warnings'
  tests='cargo test'
fi
if [[ -n "${FERRISPAD_GATES_XVFB:-}" ]]; then
  xvfb=("$FERRISPAD_GATES_XVFB")
else
  # xvfb-run from the flake's own locked nixpkgs (flake.lock), not the
  # global registry's floating one: no download on every run, works
  # offline, and pinned (T0194 review).
  xvfb=(nix shell --flake-registry "" --inputs-from . nixpkgs#xvfb-run --command xvfb-run -a)
fi

# ${a[@]+"${a[@]}"}: an empty array is "unbound" under set -u in bash 3.2.
${devshell[@]+"${devshell[@]}"} bash -c "$lint"

runtime=$(mktemp -d "${TMPDIR:-/tmp}/ferrispad-gates-runtime.XXXXXX")
chmod 700 "$runtime"
trap 'rm -rf -- "$runtime"' EXIT
env -u DISPLAY -u WAYLAND_DISPLAY -u WAYLAND_SOCKET -u DBUS_SESSION_BUS_ADDRESS \
  FLTK_BACKEND=x11 XDG_RUNTIME_DIR="$runtime" FERRISPAD_REQUIRE_UI_TESTS=1 \
  "${xvfb[@]}" ${devshell[@]+"${devshell[@]}"} bash -c "$tests"
