# Windows scenario: lines with right-to-left text as the editor lays them
# out, in the default reading order and in "Right to Left" (T0232). The same
# steps on Linux: ../rtl-layout.sh.
#
#   W=.agents/skills/winvm/winvm.sh
#   THEME=dark $W scenario docs/pr/scenarios/windows/rtl-layout.sh <outdir> --app <FerrisPad.exe>
#
# FONT='Segoe UI' (or another font of the guest) instead of the default one.
#
# Shots: see ../rtl-layout.sh.

# shellcheck source=/dev/null
source "$(dirname "${BASH_SOURCE[0]}")/_rtl-helpers.sh"

scenario() {
  start_app rtl-signs.txt rtl-override.txt rtl-mixed.txt
  key ctrl+Home
  rtl_layout_steps
}

# shellcheck source=/dev/null
source "$(dirname "${BASH_SOURCE[0]}")/../_rtl-layout-steps.sh"
