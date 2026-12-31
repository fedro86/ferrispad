# Steps of the save-as-replace*.sh scenarios (T0251), not a scenario.
#
# A new document with a line of text; Untitled.txt, the name Save As
# suggests, is already in the start folder. save_as_kept_name opens Save As
# and accepts the name. Before T0251 the file is replaced at once; after,
# "Confirm Save As" asks. The file after each step is in the log.

SETTINGS_EXTRA='"session_restore": "Off"'
OPEN_FILES=(notes.txt)

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=/dev/null
source "$scenario_dir/_dialog-helpers.sh"

asks() {
  xdotool search --all --onlyvisible --pid "$pid" --name '^Confirm Save As$' >/dev/null
}

note() { echo "$1: asks $(asks && echo yes || echo no), the file: $(tr '\n' '|' < "$file")" >> "$log"; }

# Accept the suggested name; wait until the chooser closes or asks (zenity 4
# asks by itself, inside its own process, and stays open).
save_as_kept_name() {
  local w p
  save_as
  read -r w p < <(save_as_windows "$pid" | tail -1)
  xdotool windowfocus --sync "$w"; sleep 0.5
  xdotool key Return
  for _ in $(seq 1 20); do
    [ -n "$(save_as_windows "$pid")" ] || break
    sleep 0.25
  done
  wait_idle
}

scenario() {
  file=$work/files/Untitled.txt
  echo 'text that was there' > "$file"
  key ctrl+t
  type 'my new text'
  save_as_kept_name
  note 'after Save As'
  shot_screen replace
  if [ -n "$(save_as_windows "$pid")" ]; then
    # Its question is at the top left of the screen: Replace is its right
    # button.
    echo "the chooser is still open: it asks by itself" >> "$log"
    xdotool mousemove 442 103; sleep 0.3; xdotool click 1
    for _ in $(seq 1 20); do
      [ -n "$(save_as_windows "$pid")" ] || break
      sleep 0.25
    done
    wait_idle
    note 'the chooser, Replace'
    shot_screen replaced
  elif asks; then
    shot question '^Confirm Save As$'
    focus '^Confirm Save As$'; key Return
    note 'Enter'
    editor
    save_as_kept_name
    note 'Save As again'
    # Replace is the rightmost button, 30 px from the bottom.
    local WIDTH HEIGHT
    eval "$(xdotool getwindowgeometry --shell "$(window_of '^Confirm Save As$')" | grep -E '^(WIDTH|HEIGHT)=')"
    click_in '^Confirm Save As$' $((WIDTH - 57)) $((HEIGHT - 30))
    note 'Replace'
  fi
}
