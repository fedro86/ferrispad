# The steps of rtl-layout.sh, on Linux and on Windows (T0232): sourced, with
# the caller's key, shot, times, line, ctrl_rshift and ctrl_lshift.
rtl_layout_steps() {
  shot mixed
  line 2; times 3 Left
  shot mixed-cursor
  line 3; times 8 shift+Left
  shot mixed-select-ar
  line 5; times 8 shift+Left
  shot mixed-select-he
  line 8; times 9 Right
  shot mixed-latin-cursor
  key ctrl+Home
  ctrl_rshift
  shot rtl-mixed
  line 3; times 8 shift+Left
  shot rtl-mixed-select-ar
  key ctrl+Home
  ctrl_lshift
  shot mixed-again
  key ctrl+Tab
  line 1
  shot signs
  line 1; key shift+End
  shot signs-select
  key ctrl+Home
  ctrl_rshift
  shot rtl-signs
  key ctrl+Tab
  line 1
  shot override
  line 1; times 6 Right; times 2 shift+Right
  shot override-select
  line 3; times 6 Left; times 2 shift+Left
  shot override-select-he
}
