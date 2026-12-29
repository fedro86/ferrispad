# Windows scenario: a click between two letters, an "x" typed there, and the
# saved file's bytes (T0232). The places are the 1280x800 guest's, for the
# default font (Courier New) at 18: a letter is 11 pixels wide.
#
#   W=.agents/skills/winvm/winvm.sh
#   $W scenario docs/pr/scenarios/windows/rtl-click.sh <outdir> --app <FerrisPad.exe>
#
# Shots: clicked. The log ends with the saved lines, as bytes (UTF-8, hex):
#   line 2 (Arabic, "مرحبا بالعالم"), a click after its 3rd letter from the
#          right: x after 6 bytes;
#   line 5 (Hebrew, "גרסה 1.0 של FerrisPad"), a click between the F and the
#          first e of FerrisPad: "Fxerris".

# shellcheck source=/dev/null
source "$(dirname "${BASH_SOURCE[0]}")/_rtl-helpers.sh"

scenario() {
  start_app rtl-mixed.txt
  click 197 141
  type_text x
  click 229 201
  type_text x
  shot clicked
  key ctrl+s
  sleep 2
  get 'C:\t\rtl-mixed.txt' /tmp/rtl-click.txt
  sed -n '2p;5p' /tmp/rtl-click.txt | while IFS= read -r l; do printf '%s' "$l" | xxd -p -c 80; done
  rm /tmp/rtl-click.txt
}
