#!/usr/bin/env bash
# Fill packaging/msix/AppxManifest.xml.in into an MSIX package's
# AppxManifest.xml (T0159). The one way release.yml makes it:
#
#   packaging/msix/render-appx-manifest.sh <version X.Y.Z> <out>
#
# The package version is X.Y.Z.0: the Store requires a revision of 0, so a
# pre-release (0.9.11-rc.2) has no package and is refused here.
# tests/msix_manifest.rs runs this script too, then reads the result back.
set -euo pipefail

if [[ $# -ne 2 ]]; then
  echo "usage: $0 <version X.Y.Z> <out>" >&2
  exit 2
fi
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
version=$1 out=$2

# Three integers without leading zeros, each at most 65535 (an MSIX version
# field is 16 bits). Nothing else lands in the XML or the sed expression.
n='(0|[1-9][0-9]{0,4})'
if [[ ! $version =~ ^$n\.$n\.$n$ ]]; then
  echo "$0: not a stable X.Y.Z version (no package for a pre-release): $version" >&2
  exit 1
fi
for part in ${version//./ }; do
  if ((part > 65535)); then
    echo "$0: version field above 65535: $version" >&2
    exit 1
  fi
done

sed -e "s/@VERSION@/$version.0/g" "$here/AppxManifest.xml.in" > "$out"

if grep -q '@[A-Z_]*@' "$out"; then
  echo "$0: a placeholder is left in $out" >&2
  exit 1
fi
