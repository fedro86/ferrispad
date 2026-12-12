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
# inside an arm64 Linux container (Docker Desktop, image nixos/nix), where
# the Linux path below runs unchanged: the same nix develop, the same
# xvfb-run -a, the same private environment. The container sees:
#   - the checkout, bind-mounted at its own host path, and the repository's
#     shared .git dir (read-only) at its own, so a worktree's .git pointer
#     resolves and the flake sees the tracked files;
#   - named volumes for the Nix store (ferrispad-gates-nix-<nix version>),
#     cargo's registry (ferrispad-gates-cargo) and, one per checkout, the
#     target dir (ferrispad-gates-target-<checkout name>-<cksum of its
#     path>), so a second run is incremental and the Linux build never
#     mixes with the host's target/.
# The container is named ferrispad-gates-<checkout name>-<cksum>, one per
# checkout. Nothing in it reaches the Mac's display: it has none. To start
# over: docker volume ls | grep ferrispad-gates, then docker volume rm them.
#
# Written for bash 3.2 (macOS's /bin/bash) as well as bash 5.
#
# Test seams (.claude/hooks/test-pre-commit-gates.sh), never set them by hand:
#   FERRISPAD_GATES_CMD     replaces the cargo gates; it runs as the test step,
#                           in the private-display environment, outside nix.
#   FERRISPAD_GATES_XVFB    replaces `xvfb-run -a` (from nixpkgs).
#   FERRISPAD_GATES_OS      replaces `uname -s` (Darwin takes the container).
#   FERRISPAD_GATES_DOCKER  replaces `docker`.
set -euo pipefail

cd "${1:-.}"

if [[ "${FERRISPAD_GATES_OS:-$(uname -s)}" == Darwin ]]; then
  checkout="$(pwd -P)"
  self="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)/$(basename -- "${BASH_SOURCE[0]}")"
  docker="${FERRISPAD_GATES_DOCKER:-docker}"
  git_common="$(git rev-parse --path-format=absolute --git-common-dir 2>/dev/null)" || {
    echo "gates.sh: $checkout is not a git checkout" >&2
    exit 1
  }
  git_common="$(cd -- "$git_common" && pwd -P)"
  if ! "$docker" info >/dev/null 2>&1; then
    echo "gates.sh: Docker is not running: start Docker Desktop, then run the gates again" >&2
    exit 1
  fi
  key="$(printf '%s' "$checkout" | cksum | cut -d' ' -f1)"
  # The checkout's name goes into the names too, so the volume of a deleted
  # worktree can be found (docker volume ls); docker allows [A-Za-z0-9_.-].
  base="$(printf %s "${checkout##*/}" | LC_ALL=C tr -c 'A-Za-z0-9_.-' '_')"
  # One volume per image version: a later image must not mount an old /nix
  # under its own rootfs links. The tag says the version, the digest pins it.
  nix_version=2.36.0
  image="nixos/nix:$nix_version@sha256:746280551ddc1c72177d1a597c05eacac86dfaa18d5d649bf86411278bcd5470"
  # One container per checkout, by name: a hook killed at its timeout, or
  # a Ctrl-C, leaves no container holding nix's and cargo's locks. The
  # client is not exec'd, so a signal removes the container; a leftover
  # one (SIGKILL) is removed before the next run.
  name="ferrispad-gates-$base-$key"
  mounts=(-v "$checkout:$checkout")
  # A main checkout's .git is inside it, already mounted (read-write, as on
  # Linux); a worktree's lives in the main checkout's .git.
  case "$git_common/" in
    "$checkout"/*) ;;
    *) mounts+=(-v "$git_common:$git_common:ro") ;;
  esac
  pass=()
  for var in FERRISPAD_GATES_CMD FERRISPAD_GATES_XVFB; do
    if [[ -n "${!var:-}" ]]; then pass+=(-e "$var"); fi
  done
  "$docker" rm -f "$name" >/dev/null 2>&1 || true
  trap '"$docker" rm -f "$name" >/dev/null 2>&1 || true; exit 130' INT
  trap '"$docker" rm -f "$name" >/dev/null 2>&1 || true; exit 143' TERM
  trap '"$docker" rm -f "$name" >/dev/null 2>&1 || true; exit 129' HUP
  # The image's own /nix seeds the empty volume the first time; nix runs
  # single-user, as root, so the store stays the container's.
  #
  # The image has an almost empty /bin and /usr/bin, where a Linux host (and
  # CI) has its tools, and tests run some by those paths (/bin/cat in the
  # terminal panel's, /usr/bin/true in plugin_run_accepts_venv_symlink_to_
  # system_binary). So the container first links the image's tools there,
  # as a distribution has them. `true` is a script of its own: the image's
  # coreutils is one multi-call binary, which reads its name from argv[0],
  # and that test runs it through a link with another name.
  fhs='for f in /root/.nix-profile/bin/*; do
      for d in /bin /usr/bin; do [ -e "$d/${f##*/}" ] || ln -s "$f" "$d/"; done
    done
    rm -f /bin/true /usr/bin/true
    printf "#!/bin/sh\nexit 0\n" >/usr/bin/true && chmod 755 /usr/bin/true
    ln -s /usr/bin/true /bin/true'
  "$docker" run --rm --init --platform linux/arm64 --name "$name" \
    "${mounts[@]}" \
    -v "$self:/ferrispad-gates.sh:ro" \
    -v "ferrispad-gates-nix-$nix_version:/nix" \
    -v ferrispad-gates-cargo:/root/.cargo \
    -v "ferrispad-gates-target-$base-$key:/ferrispad-target" \
    -e CARGO_TARGET_DIR=/ferrispad-target \
    -e "NIX_CONFIG=experimental-features = nix-command flakes" \
    -e GIT_CONFIG_COUNT=1 -e GIT_CONFIG_KEY_0=safe.directory -e GIT_CONFIG_VALUE_0='*' \
    ${pass[@]+"${pass[@]}"} \
    -w "$checkout" \
    "$image" \
    bash -c "set -e; $fhs"'
      exec bash /ferrispad-gates.sh "$1"' _ "$checkout" &
  # wait returns early on a trapped signal; the trap then removes the
  # container. Otherwise it gives the container's exit status.
  wait $!
  exit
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
