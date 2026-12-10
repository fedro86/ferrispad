# Scenario: the start page's star link and its Help entry (T0160).
#
# Shots only, no click on the link: an opener call would reach shoot.sh's
# shims and fail the run (star-click.sh does the clicks). Shots:
#   start-page   the link centred below the cards;
#   star-hover   the pointer on the link, which turns bold;
#   help-menu    Help open, "Star FerrisPad on GitHub..." last.
# The link's place is for the default 1100x740 window at text size 16.

SETTINGS_EXTRA=""

scenario() {
  wait_idle
  shot start-page
  point "${STAR_X:-550}" "${STAR_Y:-592}"; wait_idle
  shot star-hover
  point 550 300; wait_idle
  menu Help
  shot_screen help-menu
  xdotool key Escape; wait_idle
}
