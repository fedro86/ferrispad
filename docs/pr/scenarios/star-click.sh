# Scenario: clicking the star link, then Help → Star FerrisPad on GitHub...
# (T0160).
#
# Each click runs open::that, which reaches shoot.sh's opener shims. So
# this run is expected to FAIL, and its shim log is the evidence: every
# call carries https://github.com/fedro86/ferrispad and nothing else, and
# nothing is logged before the first click (shot before-click). Run it
# with shoot.sh, not compare.sh:
#
#   .claude/skills/new-pr/shoot.sh target/debug/FerrisPad <outdir> \
#       docs/pr/scenarios/star-click.sh
#
# The places are for the default 1100x740 window at text size 16.

SETTINGS_EXTRA=""

scenario() {
  wait_idle
  shot before-click
  echo "--- click on the star link" >> "$log"
  click "${STAR_X:-550}" "${STAR_Y:-592}"; sleep 1; wait_idle
  echo "--- Help → Star FerrisPad on GitHub..." >> "$log"
  menu Help
  click "${STAR_ITEM_X:-300}" "${STAR_ITEM_Y:-88}"; sleep 1; wait_idle
  shot after-clicks
}
