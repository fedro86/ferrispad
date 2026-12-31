# Scenario: a file renamed in a plugin's tree while its tab is open (T0258).
#
# The tree and its Rename are plugin-rename-taken.sh's. A letter is typed in
# notes.txt, the file is renamed to plan.txt, then File > Save: before T0258
# the tab keeps the old name and the Save writes notes.txt again; after it
# there is one file, plan.txt, with the letter. Then hello.rs becomes
# hello.py: the tab's colours follow. The log lists the files and their
# first lines.

. "$(dirname "${BASH_SOURCE[0]}")/plugin-rename-taken.sh"

OPEN_FILES=(hello.rs notes.txt)

# rename_row Y NAME: Rename... on the tree's row at height Y.
rename_row() {
  point 80 "$1"
  xdotool click 3; wait_idle
  key Down; key Return; wait_idle
  focus 'Rename'
  key ctrl+a
  type "$2"
  key Return
  wait_idle 3
}

scenario() {
  wait_idle 20
  click 700 400; key ctrl+Home; type x
  shot typed
  rename_row 140 plan.txt
  shot renamed
  echo "--- after the rename"; list_files
  # The third item (16 px font): shoot.sh refuses ctrl+s.
  menu File
  click 21 112; wait_idle
  shot saved
  echo "--- after the save"; list_files
  rename_row 119 hello.py
  key ctrl+Tab; wait_idle
  shot language
  echo "--- at the end"; list_files
}
