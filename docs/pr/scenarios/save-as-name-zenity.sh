# Scenario: File > Save As on a new document, in the zenity backend (T0204).
#
# save-as-name.sh with SAVE_AS_DIALOG=zenity: File > Save As (by the menu) opens
# zenity's file chooser, what FerrisPad shows where GTK
# cannot load and zenity is installed. The real zenity runs behind
# shoot.sh's gate: only its version probe and the Save As go through.
# The name field reads "Untitled.txt" (T0202). The dialog is shot, then
# cancelled: nothing is saved. Needs shoot.sh's SAVE_AS_DIALOG opt-in,
# container only (the Mac's Linux container, its private Xvfb).

SETTINGS_EXTRA=""
OPEN_FILES=()
SAVE_AS_DIALOG=zenity

scenario() {
  key ctrl+t
  type "Notes for later."
  save_as
  shot save-as-zenity 'Save As'
  key Escape
}
