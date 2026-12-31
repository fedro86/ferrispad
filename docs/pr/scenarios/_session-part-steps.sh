# Shared steps of the session-part-*.sh scenarios (T0216), not a scenario:
# notes.log, and the session entries of the whole file and of its tail.

session_dir=$XDG_DATA_HOME/ferrispad/session/default
notes=$work/files/notes.log
printf '%s\n' 'first line' 'second line' 'third line' 'last line' > "$notes"

whole_entry="{\"file_path\": \"$notes\", \"display_name\": \"notes.log\",
   \"cursor_position\": 0, \"temp_file\": null, \"was_dirty\": false, \"group_index\": null}"

# tail_entry [TEMP]: the last two lines of notes.log (or $tail_lines of
# them), as FerrisPad records a tail; its unsaved edits, if any, are in the
# temp file TEMP.
tail_entry() {
  local hex sha="" i size start n=${tail_lines:-2}
  size=$(stat -c %s "$notes")
  start=$((size - $(tail -n "$n" "$notes" | wc -c)))
  hex=$(tail -n "$n" "$notes" | sha256sum | cut -d' ' -f1)
  for ((i = 0; i < 64; i += 2)); do sha+="${sha:+,}$((16#${hex:i:2}))"; done
  echo "{\"file_path\": \"$notes\", \"display_name\": \"notes.log (tail)\",
   \"cursor_position\": 0, \"temp_file\": ${1:+\"}${1:-null}${1:+\"},
   \"was_dirty\": $([ -n "${1:-}" ] && echo true || echo false), \"group_index\": null,
   \"part\": {\"start\": $start, \"end\": $size, \"sha256\": [$sha],
            \"kind\": {\"Tail\": {\"lines\": $n}}}}"
}

# write_session ENTRY...: a session left by an instance that is gone.
write_session() {
  local IFS=,
  mkdir -p "$session_dir"
  cat > "$session_dir/session.json" <<JSON
{"version": 1, "active_index": 0, "documents": [$*],
 "last_open_directory": null, "groups": [], "instance_id": "999999999-1"}
JSON
}

# restart_app: quit FerrisPad (Ctrl+Q, and Return for Quit Without Saving
# when it asks), list the session's tabs in the log, and start it again.
restart_app() {
  local i question
  xdotool key ctrl+q
  sleep 1
  question=$(xdotool search --all --onlyvisible --pid "$pid" --name '^Unsaved Changes|^Quit' 2>/dev/null | tail -1 || true)
  if [ -n "$question" ]; then
    xdotool windowfocus --sync "$question"
    xdotool key Return
  fi
  for i in $(seq 1 50); do
    kill -0 "$pid" 2>/dev/null || break
    sleep 0.2
  done
  kill -0 "$pid" 2>/dev/null && die "the app did not quit"
  wait "$pid" 2>/dev/null || true
  echo "session after the quit:" >> "$log"
  grep display_name "$session_dir/session.json" >> "$log"
  start_app
}

# start_app: start FerrisPad again, once the last one is gone, as shoot.sh
# does: the new one is then the run's app.
# shellcheck disable=SC2154  # shoot.sh sets app_env, bin and log
start_app() {
  local i
  (cd "$work/files" && exec env -i "${app_env[@]}" setsid "$bin") >>"$log" 2>&1 &
  pid=$!
  wid=""
  for i in $(seq 1 60); do
    wid=$(xdotool search --all --onlyvisible --pid "$pid" --name 'FerrisPad' 2>/dev/null | head -1 || true)
    [ -n "$wid" ] && break
    sleep 0.5
  done
  [ -n "$wid" ] || die "no FerrisPad window after the restart"
  wait_idle
  focus_main
}
