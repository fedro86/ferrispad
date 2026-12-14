# Scenario: File > Save As on a new document (T0202).
#
# A new untitled document gets a line of text, then File > Save As (by the
# menu) opens FLTK's themed chooser, the one the Linux container offers:
# no GTK loads there, and the zenity probe hits the failing shim. Before
# T0202 the Filename field is empty; after, it reads "Untitled.txt",
# in the run's start folder. The dialog is shot, then cancelled: nothing
# is saved. Needs shoot.sh's SAVE_AS_DIALOG opt-in, container only.

SETTINGS_EXTRA=""
OPEN_FILES=()
SAVE_AS_DIALOG=themed

scenario() {
  key ctrl+t
  type "Notes for later."
  save_as
  shot save-as 'Save As'
  key Escape
}
