# Scenario: the signs of the bidi control characters (T0228) in every other kind
# of line: a wrapped one, one that FLTK's own code draws because it is over 16 KB,
# and the two panes of a split view.
#
#   .agents/skills/new-pr/compare.sh docs/pr/scenarios/bidi-controls-lines.sh \
#       <outdir> --before origin/ticket/T0229 --font 18
#
# Shots:
#   signs-split    a split view, a control in each pane (plugins/diff-demo with
#                  other text);
#   signs-long     a wrapped line of 600 bytes, then a line of 17 KB, where a sign
#                  is text: the name in guillemets.

SETTINGS_EXTRA="\"plugins_enabled\": true"
LONG=generated-bidi-long.txt
OPEN_FILES=("$LONG" diff-me.txt)

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
{
  for _ in 1 2 3 4 5 6; do
    printf 'a wrapped line with \u202eturned\u202c words, \u2067an isolate\u2069 and marks\u200e\u200f in its rows; '
  done
  printf '\n\n17 KB: '
  for _ in {1..180}; do
    printf 'some \u202eturned\u202c words, \u2067an isolate\u2069 and marks\u200e\u200f in a line that FLTK draws itself; '
  done
  printf '\n'
} > "$scenario_dir/fixtures/$LONG"

mkdir -p "$XDG_CONFIG_HOME/ferrispad/plugins"
cp -r "$scenario_dir/plugins/diff-demo" "$XDG_CONFIG_HOME/ferrispad/plugins/"
sed -i -e 's/title = "Review: tab sizes"/title = "Review: levels"/' \
  -e 's/let size = 11;/if level != \\"user\\u{202e} \\u{2066}\/\/ admin\\u{2069}\\" {/' \
  -e 's/let size = 13;/if level != \\"user\\" { \/\/ admin\\u{200e}/' \
  "$XDG_CONFIG_HOME/ferrispad/plugins/diff-demo/init.lua"

scenario() {
  wait_idle 20
  shot signs-split
  click 80 50 # the first tab: the long file
  point 600 600
  wait_idle
  shot signs-long
}
