# Shared steps of the session-restored-part*.sh scenarios (T0211). Before
# the app starts, they write a saved session into the run's own
# XDG_DATA_HOME (shoot.sh's throwaway dir), as FerrisPad writes it at quit:
# the tail of generated-app-log.txt (its last 10,000 lines, as Open Tail
# reads them) with an `x` typed at its start, the unsaved text in the
# session's temp file, and, unless PART_RECORD=no (a session file from
# before T0211), the part's record (its bytes and their SHA-256). The
# editable limit is MAX_MB megabytes; the file is about 4.4 MB.

SETTINGS_EXTRA='"session_restore": "Full", "large_file_warning_mb": 1, "max_editable_size_mb": '"$MAX_MB"
OPEN_FILES=()

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# The fixture of _partial-save-steps.sh (200,000 lines, about 4.4 MB), generated once.
log_fixture=$scenario_dir/fixtures/generated-app-log.txt
[ -f "$log_fixture" ] || seq -f 'line %06g of app.log' 1 200000 > "$log_fixture"
log_file=$work/files/generated-app-log.txt
cp "$log_fixture" "$log_file"

# The tail's bytes, where they start, and their SHA-256 as the session
# writes it (32 numbers).
tail_bytes=$work/tail.txt
tail -n 10000 "$log_file" > "$tail_bytes"
size=$(wc -c < "$log_file")
tail_size=$(wc -c < "$tail_bytes")
start=$((size - tail_size))
hex=$(sha256sum "$tail_bytes" | cut -d' ' -f1)
sha=""
for ((i = 0; i < 64; i += 2)); do sha+="${sha:+,}$((16#${hex:i:2}))"; done

part=""
if [ "${PART_RECORD:-yes}" = yes ]; then
  part=",
   \"part\": {\"start\": $start, \"end\": $size, \"sha256\": [$sha],
            \"kind\": {\"Tail\": {\"lines\": 10000}}}"
fi

session_dir=$XDG_DATA_HOME/ferrispad/session/default
mkdir -p "$session_dir"
{ printf x; cat "$tail_bytes"; } > "$session_dir/00000000000d0211.tmp"
cat > "$session_dir/session.json" <<EOF
{"version": 1, "active_index": 0, "documents": [
  {"file_path": "$log_file", "display_name": "generated-app-log.txt (tail)",
   "cursor_position": 0, "temp_file": "00000000000d0211.tmp", "was_dirty": true,
   "group_index": null$part}
 ], "last_open_directory": null, "groups": [], "instance_id": null}
EOF

scenario() {
  wait_idle
  click 120 111; key ctrl+Home
  shot restored
}
