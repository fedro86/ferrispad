# Scenario: how FerrisPad draws right-to-left text today (T0222, a study).
#
# The fixture rtl-mixed.txt holds Arabic, Hebrew and Persian lines, mixed
# with Latin words and Western and Persian digits, and one Latin line with
# an Arabic word in it. The keys move the cursor in logical (buffer) order;
# the shots show where FLTK's Fl_Text_Display puts it and how a selection,
# a style run of its own, splits the line into separately shaped pieces.
#
#   .agents/skills/new-pr/shoot.sh /ferrispad-target/debug/FerrisPad <outdir> \
#       docs/pr/scenarios/rtl-today.sh --theme light --font 18
#
# Shots:
#   rtl-plain          the file as opened (cursor at the start of the file);
#   cursor-ar-3        line 2 (Arabic), cursor after its 3rd character;
#   cursor-ar-end      line 2, cursor at the line's logical end;
#   select-ar-word     line 2, the first Arabic word selected (shift+Right x5);
#   select-ar-mixed    line 3, from its 5th character over "FerrisPad" and on;
#   select-he-mixed    line 5 (Hebrew), the first 8 characters selected;
#   select-fa-digits   line 6 (Persian), the Persian digits selected;
#   cursor-latin-mixed line 8 (Latin first), cursor inside the Arabic word.

SETTINGS_EXTRA=""
OPEN_FILES=(rtl-mixed.txt)

right() { local i; for ((i = 0; i < $1; i++)); do key Right; done; }
sright() { local i; for ((i = 0; i < $1; i++)); do key shift+Right; done; }
line() { key ctrl+Home; local i; for ((i = 1; i < $1; i++)); do key Down; done; key Home; }

scenario() {
  shot rtl-plain
  line 2; right 3
  shot cursor-ar-3
  key End
  shot cursor-ar-end
  line 2; sright 5
  shot select-ar-word
  line 3; right 4; sright 16
  shot select-ar-mixed
  line 5; sright 8
  shot select-he-mixed
  line 6; key End; key shift+Left shift+Left shift+Left shift+Left
  shot select-fa-digits
  line 8; right 8
  shot cursor-latin-mixed
}
