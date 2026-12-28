#!/usr/bin/env bash
# Regenerate THIRD-PARTY-NOTICES.md (T0133). Run it on the host, where nix
# is, after any change to Cargo.lock, scripts/notices/ or assets/syntaxes/:
#
#   scripts/gen-notices.sh [<checkout>]          # default: the current directory
#
# From the VSCode Flatpak sandbox:
#
#   flatpak-spawn --host bash -lc "<checkout>/scripts/gen-notices.sh <checkout>"
#
# The file is assembled from, in order:
#   1. scripts/notices/header.md and FerrisPad's own LICENSE;
#   2. scripts/notices/components.md, the hand-kept entries for what is not a
#      crate of its own (the Rust standard library, FLTK and the libraries it
#      bundles, Lua, Oniguruma, jemalloc, syntect's syntaxes and themes);
#   3. one entry per assets/syntaxes/<Name>.sublime-syntax, quoting its
#      <Name>.LICENSE.txt;
#   4. the Rust crates, from cargo-about (scripts/notices/about.toml and
#      crates.hbs), with their license texts deduplicated, and a note for
#      the crates in scripts/notices/no-license-file.txt;
#   5. the crates that Cargo.lock lists but no target compiles.
#
# cargo-about is a build-time tool only: it comes from the nixpkgs pinned in
# flake.lock and reads Cargo.lock and the crates' own license files, offline.
# tests/third_party_notices.rs fails when Cargo.lock or assets/syntaxes/ and
# this file disagree.
set -euo pipefail

cd "${1:-.}"
root=$PWD
notices=scripts/notices
out=THIRD-PARTY-NOTICES.md
work=target/notices
mkdir -p "$work"

# 4. The crates, in the dev shell (cargo metadata) with the pinned cargo-about.
nix develop "$root" --command \
  nix shell --inputs-from "$root" nixpkgs#cargo-about --command \
  cargo-about generate --locked -c "$notices/about.toml" "$notices/crates.hbs" \
  -o "$work/crates.md"

# Quoted text is indented by four spaces: a Markdown code block that no
# heading inside a license text can break out of, and plain text in the app.
indent() { sed -e 's/\r$//' -e 's/[[:space:]]*$//' -e 's/^/    /' -e 's/^    $//'; }

# Every Cargo.lock package with a source (crates.io, or the fltk-sys fork), as "name version" (the
# root package has none).
lock_packages() {
  awk '/^\[\[package\]\]/ { if (n != "" && s) print n " " v; n = ""; v = ""; s = 0; next }
       /^name = /    { n = $3; gsub(/"/, "", n) }
       /^version = / { v = $3; gsub(/"/, "", v) }
       /^source = /  { s = 1 }
       END           { if (n != "" && s) print n " " v }' Cargo.lock | sort -u
}

# The license texts between cargo-about's markers, quoted, and a note in the
# entry of each crate listed in no-license-file.txt.
awk -v list="$notices/no-license-file.txt" '
     BEGIN { while ((getline line < list) > 0) if (line !~ /^#/ && line != "") bare["## " line] = 1 }
     /^@@TEXT-BEGIN@@$/ { quoting = 1; next }
     /^@@TEXT-END@@$/   { quoting = 0; next }
     quoting            { sub(/\r$/, ""); sub(/[ \t]+$/, ""); print ($0 == "" ? "" : "    " $0); next }
     /^License: / && (heading in bare) {
                          print
                          print ""
                          print "This crate ships no license file of its own: the text quoted for it is"
                          print "the standard text of its license, with that text'"'"'s placeholders."
                          next }
     /^## /             { heading = $0 }
                        { print }' "$work/crates.md" > "$work/crates-quoted.md"

{
  cat "$notices/header.md"
  indent < LICENSE
  echo
  cat "$notices/components.md"
  for syntax in assets/syntaxes/*.sublime-syntax; do
    name=$(basename "$syntax" .sublime-syntax)
    echo
    echo "## $name syntax (assets/syntaxes/$name.sublime-syntax)"
    echo
    echo "The $name syntax definition, compiled in as source. Its provenance and license:"
    echo
    indent < "assets/syntaxes/$name.LICENSE.txt"
  done
  printf '\n# Rust crates\n'
  echo
  echo
  echo "Every crate compiled into FerrisPad for Linux, Windows or macOS, with the"
  echo "license expression it declares. Where a crate offers a choice, the text"
  echo "quoted for it in the next part is the license FerrisPad uses it under."
  cat "$work/crates-quoted.md"
  echo
  echo "# Listed in Cargo.lock, never compiled"
  echo
  echo "Cargo.lock also lists these crates, but no target FerrisPad is built for"
  echo "compiles them with FerrisPad's features, so no part of them is in the program:"
  echo
  grep '^## ' "$work/crates-quoted.md" | sed 's/^## //' | sort -u > "$work/built.txt"
  lock_packages | comm -23 - "$work/built.txt" | sed 's/^/- /'
} > "$out"

echo "$out: $(grep -c '^## ' "$out") components, $(wc -c < "$out") bytes"
