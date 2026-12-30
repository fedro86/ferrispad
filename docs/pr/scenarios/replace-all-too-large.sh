# Scenario: a Replace All whose text FLTK cannot hold (T0249).
#
# A 20 MB file, and a regular expression that puts the whole text in the
# place of itself 100 times: 2 GB. FerrisPad stops while it makes the text, so
# the run needs about 2 GB of memory for a moment. Before T0249 it crashes: use
# shoot.sh on the branch's build, not compare.sh.
#
# Shots:
#   refused    the message;
#   editor     the file as it was, not modified.

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$scenario_dir/_dialog-helpers.sh"
gen_fixture generated-20m.log 20000000

OPEN_FILES=(generated-20m.log)

scenario() {
  key ctrl+h
  focus 'Find & Replace'
  click_in 'Find & Replace' 120 137
  click_in 'Find & Replace' 200 35
  type "(?s).*"
  click_in 'Find & Replace' 200 75
  type "$(printf '$0%.0s' {1..100})"
  click_in 'Find & Replace' 70 220
  shot refused 'Text too large'
  close 'Text too large'
  close 'Find & Replace'
  editor
  shot editor
}
