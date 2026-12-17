# Scenario: the tail of a large log opened, then another program appends
# one 2 MB line, and the window gets the focus again (T0211). The tab has
# no edits, so it reloads without asking, but its last 10,000 lines are
# now more than the 1 MB FerrisPad edits at once. Before: they were read
# and shown. After: "The last 10000 lines of 'generated-app-log.txt' now
# hold more than the 1.0 MB FerrisPad edits at once, so they were not
# reloaded: the tab keeps the lines it had." The focus goes to the Find
# dialog and back, as in partial-save-reload.sh. Fixture:
# _partial-save-steps.sh.

# shellcheck source=/dev/null
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/_partial-save-steps.sh"

scenario() {
  # The File Too Large dialog (450x298): "Open Tail" at y 169-199.
  click_in '^File Too Large$' 225 184
  wait_idle
  { yes 'w' | head -n 2097152 | tr -d '\n' || true; echo; } >> "$work/files/generated-app-log.txt"
  key ctrl+f
  wait_idle
  close '^Find'
  editor
  wait_idle
  if xdotool search --all --onlyvisible --pid "$pid" --name '^Error$' >/dev/null 2>&1; then
    shot refused '^Error$'
    close '^Error$'
  fi
  click 120 111; key ctrl+End
  shot reloaded
}
