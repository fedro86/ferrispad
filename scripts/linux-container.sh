#!/usr/bin/env bash
# Run a command in the arm64 Linux container that stands in for a Linux host
# on macOS (T0194, T0196): scripts/gates.sh and the new-pr skill's shoot.sh,
# compare.sh and visual_check.sh re-run themselves through it on Darwin.
#
#   scripts/linux-container.sh [-v SPEC]... [-e NAME[=VALUE]]... [--git-rw]
#       [--with PKG]... -- COMMAND [ARG]...
#
# Run it from inside a git checkout. The container (Docker Desktop, image
# nixos/nix, `docker run --rm --init --platform linux/arm64`) gets:
#   - the checkout, bind-mounted at its own host path, and the repository's
#     shared .git dir at its own (read-only unless --git-rw), so a worktree's
#     .git pointer resolves and the flake sees the tracked files;
#   - named volumes for the Nix store (ferrispad-gates-nix), cargo's
#     registry (ferrispad-gates-cargo) and, one per checkout, the target dir
#     (ferrispad-gates-target-<cksum of the path>, CARGO_TARGET_DIR=
#     /ferrispad-target), so builds are incremental and the Linux build
#     never mixes with the host's target/;
#   - -v SPEC: more docker mounts (host:container[:ro]), for example an
#     output folder at its own path;
#   - only the environment given with -e, plus FERRISPAD_CONTAINER=1 and
#     what nix and git need; the working directory is the caller's;
#   - --with PKG: COMMAND runs in `nix shell nixpkgs#PKG...` (util-linux for
#     flock and setsid, procps for ps and pgrep, ...).
# It has no display but the Xvfb a command starts in it, so nothing reaches
# the Mac's screen. To start over:
#   docker volume rm ferrispad-gates-nix ferrispad-gates-cargo ferrispad-gates-target-<n>
#
# Written for bash 3.2 (macOS's /bin/bash) as well as bash 5.
# Test seam (.claude/hooks/test-pre-commit-gates.sh), never set it by hand:
#   FERRISPAD_GATES_DOCKER  replaces `docker`.
set -euo pipefail

usage() {
  echo "usage: linux-container.sh [-v SPEC]... [-e NAME[=VALUE]]... [--git-rw] [--with PKG]... -- COMMAND [ARG]..." >&2
  exit 2
}
extra=() with=() git_mode=ro
while [[ $# -gt 0 ]]; do
  case "$1" in
    -v | -e) [[ $# -ge 2 ]] || usage; extra+=("$1" "$2"); shift 2 ;;
    --git-rw) git_mode=rw; shift ;;
    --with) [[ $# -ge 2 ]] || usage; with+=("nixpkgs#$2"); shift 2 ;;
    --) shift; break ;;
    *) usage ;;
  esac
done
[[ $# -ge 1 ]] || usage

docker="${FERRISPAD_GATES_DOCKER:-docker}"
here="$(pwd -P)"
checkout="$(git rev-parse --show-toplevel 2>/dev/null)" &&
  git_common="$(git rev-parse --path-format=absolute --git-common-dir 2>/dev/null)" || {
  echo "linux-container.sh: $here is not inside a git checkout" >&2
  exit 1
}
checkout="$(cd -- "$checkout" && pwd -P)"
git_common="$(cd -- "$git_common" && pwd -P)"
if ! "$docker" info >/dev/null 2>&1; then
  echo "linux-container.sh: Docker is not running: start Docker Desktop, then run this again" >&2
  exit 1
fi
key="$(printf '%s' "$checkout" | cksum | cut -d' ' -f1)"
mounts=(-v "$checkout:$checkout")
# A main checkout's .git is inside it, already mounted (read-write, as on
# Linux); a worktree's lives in the main checkout's .git.
case "$git_common/" in
  "$checkout"/*) ;;
  *) if [[ $git_mode == ro ]]; then mounts+=(-v "$git_common:$git_common:ro"); else mounts+=(-v "$git_common:$git_common"); fi ;;
esac
shell=()
if [[ ${#with[@]} -gt 0 ]]; then shell=(nix shell "${with[@]}" --command); fi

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
exec "$docker" run --rm --init --platform linux/arm64 \
  "${mounts[@]}" \
  -v ferrispad-gates-nix:/nix \
  -v ferrispad-gates-cargo:/root/.cargo \
  -v "ferrispad-gates-target-$key:/ferrispad-target" \
  -e CARGO_TARGET_DIR=/ferrispad-target \
  -e "NIX_CONFIG=experimental-features = nix-command flakes" \
  -e GIT_CONFIG_COUNT=1 -e GIT_CONFIG_KEY_0=safe.directory -e GIT_CONFIG_VALUE_0='*' \
  -e FERRISPAD_CONTAINER=1 \
  ${extra[@]+"${extra[@]}"} \
  -w "$here" \
  nixos/nix:2.36.0 \
  bash -c "set -e; $fhs"'
    exec "$@"' _ ${shell[@]+"${shell[@]}"} "$@"
