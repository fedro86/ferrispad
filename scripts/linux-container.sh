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
#   - named volumes for the Nix store (ferrispad-gates-nix-<nix version>)
#     and its fetcher cache (ferrispad-gates-nix-<nix version>-cache),
#     cargo's registry (ferrispad-gates-cargo) and, one per checkout, the
#     target dir (ferrispad-gates-target-<checkout name>-<cksum of its
#     path>, CARGO_TARGET_DIR=/ferrispad-target), so builds are incremental
#     and the Linux build never mixes with the host's target/;
#   - -v SPEC: more docker mounts (host:container[:ro]), for example an
#     output folder at its own path. A container path mounted already (the
#     checkout, or an earlier -v) is mounted once, read-write if any of its
#     specs is: docker refuses a duplicate mount point;
#   - only the environment given with -e, plus FERRISPAD_CONTAINER=1 and
#     what nix and git need; the working directory is the caller's;
#   - --with PKG: COMMAND runs in `nix shell nixpkgs#PKG...` (util-linux for
#     flock and setsid, procps for ps and pgrep, ...);
#   - `nixpkgs` (for --with and for any nixpkgs# the command uses) is the
#     revision in the checkout's flake.lock, and the global flake registry
#     is off: no floating nixpkgs, no download on every run.
# The container is named ferrispad-gates-<checkout name>-<cksum>: one per
# checkout at a time. A leftover one (a SIGKILL) is removed before a run,
# and INT, TERM or HUP remove the running one, so a hook stopped at its
# timeout leaves no container holding nix's and cargo's locks. Each other
# tool passes --name NAME (compare, shoot, visual-check), for a container
# ferrispad-gates-<checkout name>-<cksum>-NAME of its own: else a commit's
# gates run would remove, and so kill, a compare.sh running in the same
# checkout. Two runs of one tool in one checkout still replace each other.
# It has no display but the Xvfb a command starts in it, so nothing reaches
# the Mac's screen. To start over: docker volume ls | grep ferrispad-gates,
# then docker volume rm them.
#
# Written for bash 3.2 (macOS's /bin/bash) as well as bash 5.
# Test seam (.claude/hooks/test-pre-commit-gates.sh), never set it by hand:
#   FERRISPAD_GATES_DOCKER  replaces `docker`.
set -euo pipefail

usage() {
  echo "usage: linux-container.sh [-v SPEC]... [-e NAME[=VALUE]]... [--git-rw] [--with PKG]... -- COMMAND [ARG]..." >&2
  exit 2
}
extra=() vols=() with=() git_mode=ro suffix=""
while [[ $# -gt 0 ]]; do
  case "$1" in
    -v) [[ $# -ge 2 ]] || usage; vols+=("$2"); shift 2 ;;
    -e) [[ $# -ge 2 ]] || usage; extra+=("$1" "$2"); shift 2 ;;
    --git-rw) git_mode=rw; shift ;;
    --with) [[ $# -ge 2 ]] || usage; with+=("nixpkgs#$2"); shift 2 ;;
    --name) [[ $# -ge 2 ]] || usage; suffix="-$2"; shift 2 ;;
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
# The checkout's name goes into the names too, so the volume of a deleted
# worktree can be found (docker volume ls); docker allows [A-Za-z0-9_.-].
base="$(printf %s "${checkout##*/}" | LC_ALL=C tr -c 'A-Za-z0-9_.-' '_')"
# One volume per image version: a later image must not mount an old /nix
# under its own rootfs links. The tag says the version, the digest pins it.
nix_version=2.36.0
image="nixos/nix:$nix_version@sha256:746280551ddc1c72177d1a597c05eacac86dfaa18d5d649bf86411278bcd5470"
name="ferrispad-gates-$base-$key$suffix"
# specs[i] is the mount of container path ctrs[i]: one per path.
specs=() ctrs=()
add_mount() { # add_mount HOST:CONTAINER[:ro]
  local spec=$1 rest ctr i
  rest=${spec#*:}
  ctr=${rest%%:*}
  for ((i = 0; i < ${#ctrs[@]}; i++)); do
    if [[ ${ctrs[i]} == "$ctr" ]]; then
      [[ $spec == *:ro ]] || specs[i]=${spec%:rw}
      return
    fi
  done
  ctrs+=("$ctr") specs+=("$spec")
}
add_mount "$checkout:$checkout"
# A main checkout's .git is inside it, already mounted (read-write, as on
# Linux); a worktree's lives in the main checkout's .git.
case "$git_common/" in
  "$checkout"/*) ;;
  *) if [[ $git_mode == ro ]]; then add_mount "$git_common:$git_common:ro"; else add_mount "$git_common:$git_common"; fi ;;
esac
for v in ${vols[@]+"${vols[@]}"}; do add_mount "$v"; done
mounts=()
for v in "${specs[@]}"; do mounts+=(-v "$v"); done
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
  ln -s /usr/bin/true /bin/true
  # nixpkgs# means the flake.lock revision, with its narHash, so the store
  # copy that nix develop already holds is used: no download of the global
  # registry or of a floating nixpkgs on every run, and it works offline.
  lock=$FERRISPAD_CHECKOUT/flake.lock
  ref=$(nix eval --raw --impure --expr "let l = (builtins.fromJSON (builtins.readFile \"$lock\")).nodes.nixpkgs.locked;
    in \"github:\${l.owner}/\${l.repo}/\${l.rev}?narHash=\${l.narHash}\"")
  nix registry add nixpkgs "$ref"'
"$docker" rm -f "$name" >/dev/null 2>&1 || true
trap '"$docker" rm -f "$name" >/dev/null 2>&1 || true; exit 130' INT
trap '"$docker" rm -f "$name" >/dev/null 2>&1 || true; exit 143' TERM
trap '"$docker" rm -f "$name" >/dev/null 2>&1 || true; exit 129' HUP
"$docker" run --rm --init --platform linux/arm64 --name "$name" \
  "${mounts[@]}" \
  -v "ferrispad-gates-nix-$nix_version:/nix" \
  -v "ferrispad-gates-nix-$nix_version-cache:/root/.cache/nix" \
  -v ferrispad-gates-cargo:/root/.cargo \
  -v "ferrispad-gates-target-$base-$key:/ferrispad-target" \
  -e CARGO_TARGET_DIR=/ferrispad-target \
  -e "NIX_CONFIG=experimental-features = nix-command flakes
flake-registry = " \
  -e "FERRISPAD_CHECKOUT=$checkout" \
  -e GIT_CONFIG_COUNT=1 -e GIT_CONFIG_KEY_0=safe.directory -e GIT_CONFIG_VALUE_0='*' \
  -e FERRISPAD_CONTAINER=1 \
  ${extra[@]+"${extra[@]}"} \
  -w "$here" \
  "$image" \
  bash -c "set -e; $fhs"'
    exec "$@"' _ ${shell[@]+"${shell[@]}"} "$@" &
# The client is not exec'd, so a signal can remove the container: wait
# returns early on a trapped signal, else it gives the container's status.
wait $!
