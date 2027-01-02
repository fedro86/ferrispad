# Scenario: the status bar counts characters, not bytes (T0223), on the
# right-to-left fixture of T0222. Before, "Col" and "N chars selected"
# counted UTF-8 bytes, 2 per Arabic or Hebrew letter.
#
# Shots:
#   arabic-end      line 2, "مرحبا بالعالم" (13 characters), cursor at its end:
#                   Col 14 (before: Col 26);
#   arabic-letter   line 2, its first letter selected: 1 char (before: 2);
#   mixed-selected  line 3, Arabic, Latin and digits, all selected;
#   lines-selected  lines 2 to 4 selected: characters and lines (T0277);
#   latin           line 1, ASCII, cursor at its end: unchanged;
#   undo            line 4 replaced by "città", that by "cities", then Ctrl+Z:
#                   Col 6 (before: Col 7);
#   narrow          a 420 px window, line 3 selected: the segments left out
#                   first are still the last ones.

SETTINGS_EXTRA='"session_restore": "Off"'
OPEN_FILES=(rtl-mixed.txt)

line() { key ctrl+Home; local i; for ((i = 1; i < $1; i++)); do key Down; done; key Home; }

scenario() {
  line 2; key End
  shot arabic-end
  line 2; key shift+Right
  shot arabic-letter
  line 3; key shift+End
  shot mixed-selected
  line 2; key shift+Down shift+Down shift+End
  shot lines-selected
  key ctrl+Home; key End
  shot latin
  line 4; key shift+End; type "città"
  key shift+Home; type "cities"; key ctrl+z
  shot undo
  line 3; key shift+End
  xdotool windowsize "$wid" 420 400
  wait_idle
  shot narrow
}
