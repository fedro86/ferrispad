# Scenario: a PowerShell script in the editor (T0132).
#
# sample.ps1 has a comment block, a param block, variables, cmdlets, both
# string kinds and a here-string.

SETTINGS_EXTRA=""
OPEN_FILES=(sample.ps1)

scenario() {
  shot editor
}
