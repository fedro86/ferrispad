#!/usr/bin/env bash
# Fill packaging/macos/Info.plist.in into an app bundle's Info.plist (T0139).
# The one way both release.yml and scripts/build-releases.sh make it:
#
#   packaging/macos/render-info-plist.sh <executable> <version> <out>
#
# tests/info_plist.rs runs this script too, then reads the result back.
set -euo pipefail

if [[ $# -ne 3 ]]; then
  echo "usage: $0 <executable> <version> <out>" >&2
  exit 2
fi
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
executable=$1 version=$2 out=$3

# Plain values only: they land inside XML and inside a sed expression.
if [[ ! $executable =~ ^[A-Za-z0-9._-]+$ ]]; then
  echo "$0: invalid executable name: $executable" >&2
  exit 1
fi
if [[ ! $version =~ ^[A-Za-z0-9.+-]+$ ]]; then
  echo "$0: invalid version: $version" >&2
  exit 1
fi

# CFBundleVersion takes up to three dot-separated integers: the version
# without its pre-release or build suffix (0.9.11-rc.1 -> 0.9.11). The full
# version stays in CFBundleShortVersionString.
bundle_version=${version%%[-+]*}
if [[ ! $bundle_version =~ ^[0-9]+(\.[0-9]+){0,2}$ ]]; then
  echo "$0: no CFBundleVersion (up to three integers) in version: $version" >&2
  exit 1
fi

sed -e "s/@EXECUTABLE@/$executable/g" -e "s/@BUNDLE_VERSION@/$bundle_version/g" \
  -e "s/@VERSION@/$version/g" "$here/Info.plist.in" > "$out"

if grep -q '@[A-Z_]*@' "$out"; then
  echo "$0: a placeholder is left in $out" >&2
  exit 1
fi
