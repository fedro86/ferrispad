# Scenario: right-to-left paragraphs in the patched FLTK text display
# (T0224, a spike of option C for #446).
#
# The fixture of rtl-today.sh (T0222). Ctrl + Right Shift lays the
# document out right to left: lines are right-aligned and read in visual
# order, with the bidi levels from Rust (unicode-bidi). In a right-to-left
# paragraph Left moves on in reading order and Right moves back, so the
# steps below press Left where rtl-today.sh presses Right: the shots of the
# same name show the same logical positions and selections.
#
#   .agents/skills/new-pr/shoot.sh target/debug/FerrisPad <outdir> \
#       docs/pr/scenarios/rtl-option-c.sh --theme light --font 18
#
# Shots (the first eight as in rtl-today.sh, right to left):
#   rtl-plain          after Ctrl + Right Shift, cursor at the file's start;
#   cursor-ar-3        line 2 (Arabic), cursor after its 3rd character;
#   cursor-ar-end      line 2, cursor at the line's logical end;
#   select-ar-word     line 2, the first Arabic word selected;
#   select-ar-mixed    line 3, from its 5th character over "FerrisPad" and on;
#   select-he-mixed    line 5 (Hebrew), the first 8 characters selected;
#   select-fa-digits   line 6 (Persian), the Persian digits selected;
#   cursor-latin-mixed line 8 (Latin first), cursor inside the Arabic word;
#   cursor-down        line 2 after its 3rd character, then Down: line 3
#                      at the same x;
#   click-ar           a click on line 2, near the 4th letter from the right;
#   ltr-back           after Ctrl + Left Shift: left to right again.

SETTINGS_EXTRA=""
OPEN_FILES=(rtl-mixed.txt)
# shellcheck source=/dev/null
source "$(dirname "${BASH_SOURCE[0]}")/_rtl-arabic-font.sh"

fwd() { local i; for ((i = 0; i < $1; i++)); do key Left; done; }
sfwd() { local i; for ((i = 0; i < $1; i++)); do key shift+Left; done; }
line() { key ctrl+Home; local i; for ((i = 1; i < $1; i++)); do key Down; done; key Home; }

scenario() {
  key ctrl+Shift_R
  shot rtl-plain
  line 2; fwd 3
  shot cursor-ar-3
  key End
  shot cursor-ar-end
  line 2; sfwd 5
  shot select-ar-word
  line 3; fwd 4; sfwd 16
  shot select-ar-mixed
  line 5; sfwd 8
  shot select-he-mixed
  line 6; key End; key shift+Right shift+Right shift+Right shift+Right
  shot select-fa-digits
  line 8; fwd 8
  shot cursor-latin-mixed
  line 2; fwd 3; key Down
  shot cursor-down
  click "${CLICK_AR_X:-1068}" "${CLICK_AR_Y:-118}"
  shot click-ar
  key ctrl+Shift_L
  shot ltr-back
}
