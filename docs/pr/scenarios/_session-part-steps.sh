# Shared steps of the session-part-*.sh scenarios (T0216), not a scenario.

session_dir=$XDG_DATA_HOME/ferrispad/session/default

# write_part_session ACTIVE [BYTES]: a session left by an instance that is
# gone, with notes.log whole and its last two lines with unsaved edits
# ("edited " typed at their start, then BYTES in printf's notation). The
# tab at index ACTIVE is active.
write_part_session() {
  local file=$work/files/notes.log tail=$work/tail.txt hex sha="" i size start
  printf '%s\n' 'first line' 'second line' 'third line' 'last line' > "$file"
  tail -n 2 "$file" > "$tail"
  size=$(stat -c %s "$file")
  start=$((size - $(stat -c %s "$tail")))
  hex=$(sha256sum "$tail" | cut -d' ' -f1)
  for ((i = 0; i < 64; i += 2)); do sha+="${sha:+,}$((16#${hex:i:2}))"; done
  mkdir -p "$session_dir"
  # shellcheck disable=SC2059 # BYTES is a printf format on purpose
  { printf 'edited '; printf "${2:-}"; cat "$tail"; } > "$session_dir/00000000000f0216.tmp"
  cat > "$session_dir/session.json" <<JSON
{"version": 1, "active_index": $1, "documents": [
  {"file_path": "$file", "display_name": "notes.log", "cursor_position": 0,
   "temp_file": null, "was_dirty": false, "group_index": null},
  {"file_path": "$file", "display_name": "notes.log (tail)", "cursor_position": 0,
   "temp_file": "00000000000f0216.tmp", "was_dirty": true, "group_index": null,
   "part": {"start": $start, "end": $size, "sha256": [$sha], "kind": {"Tail": {"lines": 2}}}}
 ], "last_open_directory": null, "groups": [], "instance_id": "999999999-1"}
JSON
}

# Quit the app (Ctrl+Q), log the tabs the session holds, and start it again
# as shoot.sh does; from here on it is the run's app ($pid, $wid).
restart() {
  local i
  xdotool key ctrl+q
  for i in $(seq 1 50); do
    kill -0 "$pid" 2>/dev/null || break
    sleep 0.2
  done
  kill -0 "$pid" 2>/dev/null && die "the app did not quit"
  wait "$pid" 2>/dev/null || true
  echo "session after the quit:" >> "$log"
  grep -E 'display_name|temp_file' "$session_dir/session.json" >> "$log"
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
