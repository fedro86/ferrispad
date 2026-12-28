# Scenario: the end-to-end recipe of T0223's page, on a fresh start: New File
# on the start page, "café", a selection, then "città" replaced by "cities"
# and an undo. The status bar says, in order: Ln 1, Col 5; Ln 1, Col 4 with
# 1 chars selected; Ln 2, Col 6; Ln 2, Col 1 with 5 chars selected; Ln 2,
# Col 7; Ln 2, Col 6. An undo that brings back a text of the same length in
# bytes is what the last step checks.

SETTINGS_EXTRA=""

scenario() {
  wait_idle
  shot 0-start
  click 303 248   # New File
  shot 1-new-file
  type "café"; shot 2-cafe
  key shift+Left; shot 3-selected
  key End; key Return; type "città"; shot 4-citta
  key shift+Home; shot 5-citta-selected
  type "cities"; shot 6-cities
  key ctrl+z; shot 7-undo
}
