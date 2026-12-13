#!/usr/bin/env bash
# Technical visual check of a PR page (new-pr skill, §7 condition 1).
#
#   .claude/skills/new-pr/visual_check.sh docs/pr/<release>/PR-<n>-<slug>.html <out-dir>
#
# Renders the page in headless Chromium four times (1280 and 390 px wide,
# prefers-color-scheme light and dark). For each render it prints
# scrollWidth/innerWidth and any chip longer than 40 characters, and saves a
# full-page screenshot to <out-dir>. Look at the four PNGs yourself: the
# script cannot see a box whose content runs outside it.
#
# It runs inside the VSCode Flatpak sandbox, with the Playwright
# chrome-headless-shell in ~/.cache/ms-playwright/ (CHROME overrides it).
# The page itself is never modified: the measuring script goes into a copy
# in <out-dir>. Exit status 1 if any render overflows or has a long chip.
set -euo pipefail

page=${1:?usage: visual_check.sh <page.html> <out-dir>}
out=${2:?usage: visual_check.sh <page.html> <out-dir>}

# On a macOS host (T0196) the renders run in the arm64 Linux container of
# scripts/linux-container.sh (T0194), where Chromium comes from nixpkgs. It
# has no chrome-headless-shell, and a full Chromium will not make a window
# narrower than 500 px, headless or not (nor will the Mac's own Chrome).
# So there CHROME is chrome_shim.py: Playwright, which sets the viewport
# itself, behind the few Chrome flags this script uses. The page's folder
# and <out-dir> are mounted at their own paths.
# FERRISPAD_GATES_OS replaces `uname -s` (test-darwin-container.sh).
if [ -z "${FERRISPAD_CONTAINER:-}" ] && [ "${FERRISPAD_GATES_OS:-$(uname -s)}" = Darwin ]; then
  self=$(cd "$(dirname "$0")" && pwd -P)/$(basename "$0")
  repo=$(cd "$(dirname "$self")" && git rev-parse --show-toplevel)
  [ -f "$page" ] || { echo "visual_check.sh: no such page: $page" >&2; exit 2; }
  pdir=$(cd "$(dirname "$page")" && pwd -P)
  mkdir -p "$out"; out=$(cd "$out" && pwd -P)
  cd "$repo"
  exec bash "$repo/scripts/linux-container.sh" --name visual-check -v "$out:$out" -v "$pdir:$pdir:ro" \
    --with python3 --with gnused -- bash "$self" "$pdir/$(basename "$page")" "$out"
fi
if [ -n "${FERRISPAD_CONTAINER:-}" ] && [ -z "${CHROME:-}" ]; then
  # Playwright and its browsers from nixpkgs, and the page's own fonts
  # (Open Sans, JetBrains Mono) with Noto for the rest: the container has
  # no fonts of its own.
  py=$(nix build --no-link --print-out-paths --impure --expr \
    'let pkgs = (builtins.getFlake "nixpkgs").legacyPackages.${builtins.currentSystem};
     in pkgs.python3.withPackages (p: [ p.playwright ])')/bin/python3
  PLAYWRIGHT_BROWSERS_PATH=$(nix build --no-link --print-out-paths nixpkgs#playwright-driver.browsers)
  export PLAYWRIGHT_BROWSERS_PATH
  mkdir -p "$out"
  # Both paths single-quoted for sh (a ' inside one becomes '\'').
  sq() { printf "'%s'" "$(printf %s "$1" | sed "s/'/'\\\\''/g")"; }
  printf '#!/bin/sh\nexec %s %s "$@"\n' "$(sq "$py")" "$(sq "$(cd "$(dirname "$0")" && pwd -P)/chrome_shim.py")" > "$out/chrome-shim"
  chmod +x "$out/chrome-shim"
  CHROME=$out/chrome-shim
  fontdirs=$(nix build --no-link --print-out-paths nixpkgs#open-sans nixpkgs#jetbrains-mono nixpkgs#noto-fonts |
    sed 's|.*|  <dir>&/share/fonts</dir>|')
  printf '<?xml version="1.0"?>\n<fontconfig>\n%s\n  <cachedir>%s</cachedir>\n</fontconfig>\n' \
    "$fontdirs" "$out/fc-cache" > "$out/fonts.conf"
  export FONTCONFIG_FILE=$out/fonts.conf
fi
chrome=${CHROME:-$(command ls -d "$HOME"/.cache/ms-playwright/chromium_headless_shell-*/chrome-headless-shell-linux64/chrome-headless-shell 2>/dev/null | sort -V | tail -1)}
[ -x "$chrome" ] || { echo "no chrome-headless-shell found; set CHROME" >&2; exit 2; }

mkdir -p "$out"
probe="$out/probe.html"
# The probe writes its measurements into <title>, which --dump-dom prints.
measure='<script>
var long=[].slice.call(document.querySelectorAll(".chip")).map(function(c){return c.textContent.trim()}).filter(function(t){return t.length>40});
document.title=JSON.stringify({sw:document.documentElement.scrollWidth,iw:window.innerWidth,sh:document.documentElement.scrollHeight,dark:matchMedia("(prefers-color-scheme: dark)").matches,long:long});
</script>'
python3 -I -c 'import sys
src = open(sys.argv[1], encoding="utf-8").read()
i = src.rfind("</body>")
assert i >= 0, "no </body>"
open(sys.argv[2], "w", encoding="utf-8").write(src[:i] + sys.argv[3] + src[i:])' "$page" "$probe" "$measure"

run() { timeout 60 "$chrome" --no-sandbox --disable-gpu --hide-scrollbars "$@" 2>/dev/null; }
fail=0
for width in 1280 390; do
  for scheme in light dark; do
    # preferredColorScheme: 0 = dark, 1 = light (--force-dark-mode does not
    # change prefers-color-scheme in the headless shell).
    pcs=$([ "$scheme" = dark ] && echo 0 || echo 1)
    flags=(--window-size="$width,900" --blink-settings=preferredColorScheme=$pcs)
    json=$(run "${flags[@]}" --dump-dom "file://$(realpath "$probe")" | sed -n 's:.*<title>\(.*\)</title>.*:\1:p' | sed 's/&quot;/"/g') || true
    if [ -z "$json" ]; then
      echo "$width px $scheme: chrome produced no measurement -> FAIL" >&2; fail=1; continue
    fi
    read -r sw iw sh dark long < <(python3 -I -c 'import json,sys
d = json.loads(sys.argv[1])
print(d["sw"], d["iw"], d["sh"], d["dark"], json.dumps(d["long"]))' "$json")
    shot="$out/check-$width-$scheme.png"
    : > "$shot"   # an old PNG from an earlier run must not pass the check
    height=$(( sh > 16000 ? 16000 : sh ))
    run --window-size="$width,$height" --blink-settings=preferredColorScheme=$pcs \
      --screenshot="$shot" "file://$(realpath "$page")" >/dev/null || true
    status=ok
    if [ "$sw" -gt "$iw" ] || [ "$long" != "[]" ]; then status=FAIL; fail=1; fi
    # Fail closed if the color scheme was not applied: four light renders
    # would otherwise all pass.
    want=$([ "$scheme" = dark ] && echo True || echo False)
    if [ "$dark" != "$want" ]; then status="FAIL (dark=$dark, wanted $want)"; fail=1; fi
    if [ ! -s "$shot" ]; then status="FAIL (no screenshot)"; fail=1; fi
    if [ "$sh" -gt 16000 ]; then
      echo "WARNING: $width px $scheme: the page is $sh px tall; the screenshot stops at 16000 px, so check the rest by hand" >&2
    fi
    echo "$width px $scheme: scrollWidth=$sw innerWidth=$iw dark=$dark long_chips=$long -> $status ($shot)"
  done
done
exit $fail
