#!/usr/bin/env bash
# Make the MSIX package's logos (T0159) from the app icon,
# icons/hicolor/512x512/apps/ferrispad.png. The PNGs are committed under
# packaging/msix/Assets/; run this again only when the icon changes:
#
#   nix shell nixpkgs#imagemagick --command packaging/msix/make-logos.sh
#
# The sizes are the ones the Store and the Windows shell ask for, at scale
# 100 and 200, plus the taskbar and Explorer sizes (targetsize-N, unplated).
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
src="$here/../../icons/hicolor/512x512/apps/ferrispad.png"
out="$here/Assets"
mkdir -p "$out"

square() { # <size> <name>
  magick "$src" -filter Lanczos -resize "$1x$1" -strip "PNG32:$out/$2"
}
wide() { # <w> <h> <name>: the icon centered, at the height's size, transparent sides
  magick "$src" -filter Lanczos -resize "$2x$2" -background none -gravity center \
    -extent "$1x$2" -strip "PNG32:$out/$3"
}

square 44  Square44x44Logo.scale-100.png
square 88  Square44x44Logo.scale-200.png
for n in 16 24 32 48 256; do
  square "$n" "Square44x44Logo.targetsize-${n}.png"
  square "$n" "Square44x44Logo.targetsize-${n}_altform-unplated.png"
done
square 150 Square150x150Logo.scale-100.png
square 300 Square150x150Logo.scale-200.png
square 50  StoreLogo.scale-100.png
square 100 StoreLogo.scale-200.png
wide 310 150 Wide310x150Logo.scale-100.png
wide 620 300 Wide310x150Logo.scale-200.png
