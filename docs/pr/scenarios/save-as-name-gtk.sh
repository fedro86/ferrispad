# Scenario: File > Save As on a new document, in the gtk backend (T0204).
#
# save-as-name.sh with SAVE_AS_DIALOG=gtk: File > Save As (by the menu) opens
# the GTK 3 file chooser, what GNOME users see. GTK 3 comes
# from the flake.lock's nixpkgs, for the app only; no portal.
# The name field reads "Untitled.txt" (T0202). The dialog is shot, then
# cancelled: nothing is saved. Needs shoot.sh's SAVE_AS_DIALOG opt-in,
# container only (the Mac's Linux container, its private Xvfb).

SETTINGS_EXTRA=""
OPEN_FILES=()
SAVE_AS_DIALOG=gtk

scenario() {
  key ctrl+t
  type "Notes for later."
  save_as
  shot save-as-gtk 'Save As'
  key Escape
}
