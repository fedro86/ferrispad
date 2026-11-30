# Scenario: the editor window squeezed to 200 px, then its minimum applied
# again (T0146).
#
# Xvfb has no window manager, so nothing limits `xdotool windowsize`.
# FerrisPad grows a window that is smaller than its minimum when the
# minimum changes: Format → Font Size → 8 (keyboard only, since the menu
# bar may be cut) changes the minimum height, and the window is grown to
# the minimum width. On master that width leaves the menu bar cut after
# View or Format; with the fix every menu up to Help is whole. Then every
# tab is closed (Ctrl+W, the files are unmodified) and the start page
# applies its own minimum.

SETTINGS_EXTRA='"session_restore": "Off"'
OPEN_FILES=(hello.rs notes.txt)

scenario() {
  xdotool windowsize "$wid" 200 300; wait_idle
  menu Format
  key Down; key Down; key Right; key Return; wait_idle
  shot editor-min
  key ctrl+w; wait_idle
  key ctrl+w; wait_idle
  shot start-page-min
}
