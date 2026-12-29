# Scenario: a small file open in a tab with an edit; another program writes
# to it while the window keeps the focus, then File → Save (T0236). Before:
# the save replaced the other program's text without a word. After: it asks
# first ("File Changed on Disk"); Enter is Cancel and leaves the file alone,
# the next Save asks again, and after Save Anyway one more edit and Save ask
# nothing. The file after each step is in the log. The file is the run's own
# copy (shoot.sh).

SETTINGS_EXTRA='"session_restore": "Off"'
OPEN_FILES=(notes.txt)

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=/dev/null
source "$scenario_dir/_dialog-helpers.sh"

# save STEP BUTTON: File → Save (the third item); if it asks, press BUTTON.
save() {
  local asked=no
  menu File; click 21 112
  wait_idle
  if xdotool search --all --onlyvisible --pid "$pid" --name '^File Changed on Disk$' >/dev/null; then
    asked=yes
    if [ "$1" = first ]; then shot save-question '^File Changed on Disk$'; fi
    focus '^File Changed on Disk$'
    if [ "$2" = anyway ]; then
      # Save Anyway is the rightmost button, 30 px from the bottom.
      local WIDTH HEIGHT
      eval "$(xdotool getwindowgeometry --shell "$(window_of '^File Changed on Disk$')" | grep -E '^(WIDTH|HEIGHT)=')"
      click_in '^File Changed on Disk$' $((WIDTH - 57)) $((HEIGHT - 30))
    else
      key Return
    fi
    editor
  fi
  echo "$1 save: asked $asked, the file: $(tr '\n' '|' < "$file")" >> "$log"
}

scenario() {
  file=$work/files/notes.txt
  click 120 111; key ctrl+Home; type 'my edit '
  wait_idle
  echo 'text another program wrote' > "$file"
  save first cancel
  shot after-save
  save second anyway
  type 'more '
  save third cancel
  shot after-third-save
}
