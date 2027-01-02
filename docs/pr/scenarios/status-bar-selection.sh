# Scenario: the status bar says how many characters are selected (T0277).
#
# Shots:
#   one-letter   crlf-notes.rs, the first letter of line 3: 1 char;
#   one-word     line 1, several characters;
#   lines        lines 3 to 5 from their start to their end: characters and
#                lines, each CRLF counted as 2 characters;
#   lines-700, lines-500   the same in a narrower window: the last segments
#                (encoding, then line ending) are left out first;
#   all          a file of 20,000 lines and 1.2 million characters, all
#                selected: over the maximum, 999999+;
#   all-smallest the same in the smallest window, 364 x 271.

SETTINGS_EXTRA='"session_restore": "Off"'
OPEN_FILES=(generated-many-lines.txt crlf-notes.rs)

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
python3 -I -c '
import sys
with open(sys.argv[1], "w") as f:
    for n in range(1, 20001):
        f.write(f"line {n:05}: some words, the same ones on every line of it\n")
' "$scenario_dir/fixtures/generated-many-lines.txt"

scenario() {
  key ctrl+Home Down Down shift+Right
  shot one-letter
  key ctrl+Home ctrl+Right ctrl+shift+Right
  shot one-word
  key ctrl+Home Down Down shift+Down shift+Down shift+End
  shot lines
  xdotool windowsize "$wid" 700 400; wait_idle
  shot lines-700
  xdotool windowsize "$wid" 500 400; wait_idle
  shot lines-500
  xdotool windowsize "$wid" 1100 740; wait_idle
  key ctrl+w ctrl+a
  shot all
  xdotool windowsize "$wid" 364 271; wait_idle
  shot all-smallest
}
