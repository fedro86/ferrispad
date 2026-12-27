# Shared steps of the session-part-*.sh scenarios (T0216), not a scenario:
# notes.log, and the session entries of the whole file and of its tail.

session_dir=$XDG_DATA_HOME/ferrispad/session/default
notes=$work/files/notes.log
printf '%s\n' 'first line' 'second line' 'third line' 'last line' > "$notes"

whole_entry="{\"file_path\": \"$notes\", \"display_name\": \"notes.log\",
   \"cursor_position\": 0, \"temp_file\": null, \"was_dirty\": false, \"group_index\": null}"

# tail_entry [TEMP]: the last two lines of notes.log, as FerrisPad records
# a tail; its unsaved edits, if any, are in the temp file TEMP.
tail_entry() {
  local hex sha="" i size start
  size=$(stat -c %s "$notes")
  start=$((size - $(tail -n 2 "$notes" | wc -c)))
  hex=$(tail -n 2 "$notes" | sha256sum | cut -d' ' -f1)
  for ((i = 0; i < 64; i += 2)); do sha+="${sha:+,}$((16#${hex:i:2}))"; done
  echo "{\"file_path\": \"$notes\", \"display_name\": \"notes.log (tail)\",
   \"cursor_position\": 0, \"temp_file\": ${1:+\"}${1:-null}${1:+\"},
   \"was_dirty\": $([ -n "${1:-}" ] && echo true || echo false), \"group_index\": null,
   \"part\": {\"start\": $start, \"end\": $size, \"sha256\": [$sha],
            \"kind\": {\"Tail\": {\"lines\": 2}}}}"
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
