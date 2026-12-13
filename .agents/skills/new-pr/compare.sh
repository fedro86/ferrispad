#!/usr/bin/env bash
# Before / after screenshots of a scenario, master vs this branch (new-pr §2).
#
#   .claude/skills/new-pr/compare.sh <scenario.sh> <outdir>
#       [--before <ref>] [--font N] [--size WxH] [--keep]
#
# Run it from the ticket's worktree. It
#   1. builds the "before" binary in a throwaway worktree of <ref>
#      (default origin/master; e.g. a release tag such as 0.9.10-rc.2),
#   2. builds the "after" binary from this worktree (uncommitted changes
#      included),
#   3. runs the same scenario on both with shoot.sh, light and dark, under
#      shoot.sh's isolation barriers,
#   4. writes one labelled side-by-side montage per shot and theme,
#      <outdir>/<shot>-<theme>-compare.png ("before | after", at most
#      1600 px wide), ready to inline in the PR page.
# The single shots stay in <outdir>/before/ and <outdir>/after/, with the
# logs. <outdir> must be visible to the host (e.g. under
# ~/Code/personal/ferrispad-wt/), not the sandbox's /tmp.
#
# Concurrent runs are safe (T0120). Each run builds "before" in a worktree of
# its own, ferrispad-wt/compare-<sha>.XXXXXX, and removes only that one at
# the end (unless --keep). The cargo target directory, ferrispad-wt/
# compare-target/, is shared so a run does not rebuild every dependency: a
# run holds compare-target.lock while it builds, copies the binary into its
# own worktree and cleans the FerrisPad crate, so it never runs a binary that
# another run is relinking.
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
usage() { echo "usage: compare.sh <scenario.sh> <outdir> [--before <ref>] [--font N] [--size WxH] [--keep]" >&2; exit 2; }
[ $# -ge 2 ] || usage
scen=$(realpath "$1"); out=$2; shift 2
before_ref=origin/master; font=16; size=1100x740; keep=""
while [ $# -gt 0 ]; do
  case "$1" in
    --before) before_ref=$2; shift 2 ;;
    --font) font=$2; shift 2 ;;
    --size) size=$2; shift 2 ;;
    --keep) keep=1; shift ;;
    *) usage ;;
  esac
done
[ -f "$scen" ] || { echo "no scenario: $scen" >&2; exit 2; }

# On a macOS host (T0196) the whole comparison runs in the arm64 Linux
# container of scripts/linux-container.sh (T0194): the builds, shoot.sh's
# Xvfb and the montages. The "after" build is the checkout's own target
# volume (the gates' one). The "before" worktree and the shared target live
# in the volume ferrispad-gates-compare, at /ferrispad-compare, not next to
# the checkout; the shared .git is mounted read-write, since `git worktree
# add` registers it there. The scenario's folder and <outdir> are mounted
# at their own paths. (A run killed midway leaves a worktree entry whose
# folder is gone from the host's view: `git worktree prune` drops it.)
#
# macOS has no `realpath -m`: physical() resolves the part of a path that
# exists (links included) and appends the rest, refusing a `..` (which
# could leave the folder it names) and a link among the parts still to be
# created. So $HOME/../x and $HOME/<link to elsewhere>/x are refused before
# anything is created or mounted.
physical() { # physical PATH — the physical form of PATH, or fail
  local p=$1 rest=""
  case "/$p/" in */../*) return 1 ;; esac
  while [ "$p" != / ] && [ "${p%/}" != "$p" ]; do p=${p%/}; done
  while [ ! -d "$p" ]; do
    { [ -e "$p" ] || [ -L "$p" ]; } && return 1
    rest=/${p##*/}$rest
    p=${p%/*}
    [ -n "$p" ] || p=/
  done
  p=$(cd "$p" && pwd -P) || return 1
  printf '%s%s\n' "${p%/}" "$rest"
}
# FERRISPAD_GATES_OS replaces `uname -s` (test-darwin-container.sh).
if [ -z "${FERRISPAD_CONTAINER:-}" ] && [ "${FERRISPAD_GATES_OS:-$(uname -s)}" = Darwin ]; then
  case "$out" in /*) ;; *) out=$PWD/$out ;; esac
  home=$(cd "$HOME" && pwd -P)
  phys=$(physical "$out") || phys=""
  case "$phys" in "$home"/*) ;; *) echo "outdir must be under \$HOME, with no '..': $out" >&2; exit 2 ;; esac
  mkdir -p "$phys"; out=$(cd "$phys" && pwd -P)
  sdir=$(cd "$(dirname "$scen")" && pwd -P)
  top=$(git rev-parse --show-toplevel)
  opts=(--before "$before_ref" --font "$font" --size "$size")
  [ -z "$keep" ] || opts+=(--keep)
  cd "$top"
  exec bash "$top/scripts/linux-container.sh" --name compare --git-rw -v "$out:$out" -v "$sdir:$sdir:ro" \
    -v ferrispad-gates-compare:/ferrispad-compare -e COMPARE_WT_ROOT=/ferrispad-compare \
    --with util-linux --with procps --with gawk --with gnused --with fontconfig \
    -- bash "$top/.claude/skills/new-pr/compare.sh" "$sdir/$(basename "$scen")" "$out" "${opts[@]}"
fi
# The container has no $HOME of the user's; the caller checked it there.
if [ -z "${FERRISPAD_CONTAINER:-}" ]; then
  case "$(realpath -m "$out")" in
    "$HOME"/*) ;;
    *) echo "outdir must be under \$HOME (host-visible): $out" >&2; exit 2 ;;
  esac
fi
mkdir -p "$out"; out=$(realpath "$out")

top=$(git rev-parse --show-toplevel)
before_sha=$(git rev-parse --short=7 "$before_ref^{commit}")
after_sha=$(git rev-parse --short=7 HEAD)
[ -z "$(git status --porcelain --untracked-files=no)" ] || after_sha="$after_sha+changes"
wt_root=${COMPARE_WT_ROOT:-$(dirname "$top")}
shared_target=$wt_root/compare-target

host() {
  if [ -e /.flatpak-info ]; then flatpak-spawn --host bash -lc "$1"; else bash -lc "$1"; fi
}

# Build a worktree's debug binary into <bin>. A failed build fails the
# comparison (the pipe keeps cargo's status), and a binary older than any
# source file of its worktree is refused: a montage must never label a stale
# build. (cargo does not relink when nothing changed, so "newer than the
# sources" is the test, not "newer than the build start".) With a shared
# target, the build, the copy (cp -p keeps the link time) and the clean of
# the FerrisPad crate happen under one lock.
build() {
  local wt=$1 bin=$2 target=${3:-} newest
  if [ -n "$target" ]; then
    host "mkdir -p $(printf %q "$target") && cd $(printf %q "$wt") && \
      CARGO_TARGET_DIR=$(printf %q "$target") COMPARE_BIN=$(printf %q "$bin") \
      flock $(printf %q "$target.lock") nix develop -c bash -c \
      'set -o pipefail; cargo build 2>&1 | tail -3 && cp -p \"\$CARGO_TARGET_DIR/debug/FerrisPad\" \"\$COMPARE_BIN\" && cargo clean -q -p FerrisPad'" \
      || { echo "compare.sh: the build failed in $wt" >&2; exit 1; }
  else
    host "set -o pipefail; cd $(printf %q "$wt") && nix develop -c cargo build 2>&1 | tail -3" \
      || { echo "compare.sh: the build failed in $wt" >&2; exit 1; }
  fi
  [ -x "$bin" ] || { echo "compare.sh: no binary after the build: $bin" >&2; exit 1; }
  newest=$(cd "$wt" && find src Cargo.toml Cargo.lock $( [ -e build.rs ] && echo build.rs ) -type f -printf '%T@\n' | sort -n | tail -1)
  if [ "$(stat -c %Y "$bin")" -lt "${newest%.*}" ]; then
    echo "compare.sh: $bin is older than its sources: refusing to label a stale build" >&2
    exit 1
  fi
}

# A worktree of this run's own: never an existing directory (T0120).
before_wt=$(mktemp -d "$wt_root/compare-$before_sha.XXXXXX")
before_bin=$before_wt/FerrisPad-before
echo "before: $before_ref ($before_sha) in $before_wt"
# Remove this run's worktree on every exit, a failed build included.
remove_before_wt() {
  git -C "$top" worktree remove --force "$before_wt" 2>/dev/null || true
  [ -n "$before_wt" ] && rm -rf -- "$before_wt"
}
[ -n "$keep" ] || trap remove_before_wt EXIT
git worktree add --detach "$before_wt" "$before_sha" >/dev/null \
  || { echo "compare.sh: could not create the before worktree at $before_wt" >&2; exit 1; }
build "$before_wt" "$before_bin" "$shared_target"
echo "after: $after_sha in $top"
after_bin=${CARGO_TARGET_DIR:-$top/target}/debug/FerrisPad
build "$top" "$after_bin"

status=0
for theme in light dark; do
  "$here/shoot.sh" "$before_bin" "$out/before" "$scen" --theme "$theme" --font "$font" --size "$size" || status=1
  "$here/shoot.sh" "$after_bin" "$out/after" "$scen" --theme "$theme" --font "$font" --size "$size" || status=1
done

# Side-by-side montages, labelled with the refs, in Noto Sans.
host "set -e
noto=\$(nix build --no-link --print-out-paths nixpkgs#noto-fonts)/share/fonts/noto
font=\$noto/NotoSans.ttf
cd $(printf %q "$out")
for b in before/*.png; do
  n=\$(basename \"\$b\" .png); a=after/\$n.png
  [ -f \"\$a\" ] || { echo \"no after shot for \$n\"; continue; }
  nix shell nixpkgs#imagemagick -c montage -font \"\$font\" -pointsize 22 -background '#d8dde3' \\
    -label $(printf %q "before · $before_ref ($before_sha)") \"\$b\" \\
    -label $(printf %q "after · $after_sha") \"\$a\" \\
    -tile 2x1 -geometry +12+12 \"\$n-compare.png\"
  nix shell nixpkgs#imagemagick -c magick \"\$n-compare.png\" -resize '1600x>' -strip \"\$n-compare.png\"
  # Montages are for reading, so a palette is fine; single shots stay lossless.
  nix shell nixpkgs#pngquant -c pngquant --quality 80-95 --strip --force --output \"\$n-compare.png\" \"\$n-compare.png\" || true
  echo \"montage: $(printf %q "$out")/\$n-compare.png\"
done"

exit "$status"
