# Scenario: a settings.json with one byte that is not UTF-8 (T0144).
#
# The run's own settings (theme, font size, window) go into settings.json
# as usual, plus a string holding the byte 0xFF. Before T0144 the load
# failed, FerrisPad started with the defaults and wrote them over the
# file. After it, the settings are read with that byte replaced, and the
# file is left as it is. The log says whether the byte is still there.

SETTINGS_EXTRA=$'"run_all_checks_shortcut": "Ctrl+Shift+L\xff"'
OPEN_FILES=(hello.rs)

scenario() {
  local f=$XDG_CONFIG_HOME/ferrispad/settings.json
  if LC_ALL=C grep -q $'\xff' "$f"; then
    echo "settings.json: the 0xFF byte is still there (file left as it is)" >>"$log"
  else
    echo "settings.json: rewritten (the 0xFF byte is gone)" >>"$log"
  fi
  shot editor
}
