#!/usr/bin/env bash
# Tests that shoot.sh says why it refused a run (T0163). Prints "ok <case>"
# per passing case and exits 0 only if every case passes.
#
# Each case runs shoot.sh the normal way, through its outer half and its
# private Xvfb, and fails before any app starts: no window can open. The
# binary is /usr/bin/true, which these cases never reach.
set -uo pipefail

here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# Under $HOME, not /tmp: from the VSCode Flatpak, shoot.sh's inner half
# runs on the host, which doesn't see the sandbox's /tmp.
mkdir -p "$HOME/.cache"
tmp=$(mktemp -d "$HOME/.cache/ferrispad-test-shoot-errors.XXXXXX")
trap 'rm -rf -- "$tmp"' EXIT
fails=0

expect_refusal() { # expect_refusal CASE MESSAGE-PART SHOOT-ARGS... (exit 2, or WANT_STATUS)
  local name=$1 want=$2 err status
  shift 2
  err=$("$here/shoot.sh" "$@" 2>&1 >/dev/null)
  status=$?
  if [ "$status" -ne "${WANT_STATUS:-2}" ]; then
    echo "FAIL $name: exit $status (want ${WANT_STATUS:-2}); stderr: ${err:-<empty>}"; fails=$((fails + 1))
  elif [[ $err != *"$want"* ]]; then
    echo "FAIL $name: stderr '${err:-<empty>}' lacks '$want'"; fails=$((fails + 1))
  else
    echo "ok $name: $(grep -F -m1 -- "$want" <<<"$err")"
  fi
}

# A scenario naming a fixture that is not in fixtures/ next to it.
mkdir -p "$tmp/scen"
cat > "$tmp/scen/missing-fixture.sh" <<'EOF'
OPEN_FILES=(missing.txt)
scenario() { :; }
EOF
expect_refusal missing-fixture "no fixture: " \
  /usr/bin/true "$tmp/out" "$tmp/scen/missing-fixture.sh"

# An option the inner half doesn't know.
expect_refusal usage "usage: shoot.sh" \
  /usr/bin/true "$tmp/out" "$tmp/scen/missing-fixture.sh" --bogus

# A SAVE_AS_DIALOG backend the opt-in does not know (T0204): refused
# before the app starts, a barrier (exit 1).
cat > "$tmp/scen/other-backend.sh" <<'EOF'
SAVE_AS_DIALOG=kdialog
scenario() { :; }
EOF
WANT_STATUS=1 expect_refusal save-as-other-backend "only 'themed', 'gtk' or 'zenity'" \
  /usr/bin/true "$tmp/out" "$tmp/scen/other-backend.sh"

if [ "$fails" -eq 0 ]; then
  echo "all ok"
else
  echo "$fails failed"
  exit 1
fi
