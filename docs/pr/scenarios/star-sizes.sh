# Scenario: the star link at smaller windows (T0160).
#
# Xvfb has no window manager, so `xdotool windowsize` sets any size.
#   one-column      600x900: the cards in one column, the link below them;
#   one-col-scroll  600x560: the page scrolls, shown after scrolling to
#                   the end, where the link is the last row;
#   two-col-short   1100x520: two columns that don't fit, scrolled to
#                   the end;
#   min             the start page at 300x260, scrolled to the end.

SETTINGS_EXTRA=""

to_end() { point "$1" "$2"; for _ in $(seq 60); do xdotool click 5; done; wait_idle; }

scenario() {
  wait_idle
  xdotool windowsize "$wid" 600 900; wait_idle
  shot one-column
  xdotool windowsize "$wid" 600 560; wait_idle
  to_end 300 300
  shot one-col-scroll
  xdotool windowsize "$wid" 1100 520; wait_idle
  to_end 550 300
  shot two-col-short
  xdotool windowsize "$wid" 300 260; wait_idle
  to_end 150 150
  shot min
}
