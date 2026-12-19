#!/bin/sh
# Two TUI windows on one daemon see the same streamed reply (spec §19, M0).
#
# Starts a throwaway daemon with the fake `claude`, drives two `forge` TUIs in
# pseudo-terminals at once (window A posts, window B only watches), prints
# both screens mid-reply and after it, and fails unless both windows showed
# the reply being written and the same finished reply. Needs pyte
# (`pip install pyte`); set PYTHON to an interpreter that has it.
#
#   cargo build --bins && scripts/two_windows.sh
set -eu

root=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
export FORGE_HOME="$work/home" FORGE_NO_LAUNCHD=1 FORGE_FAKE_DELAY_MS=150 FORGE_TUI_SIZE=100x26
export FORGE_CLAUDE="$root/target/debug/forge-fake-claude"
forge="$root/target/debug/forge"
python=${PYTHON:-python3}
trap '"$forge" daemon stop >/dev/null 2>&1 || true; rm -rf "$work"' EXIT

"$forge" factory init "$work/acme" --bots product-owner,domain-expert,developer,reviewer >/dev/null

"$python" "$root/scripts/drive_tui.py" "$forge" "@developer explain the build please" "\r" "\r" \
  "wait:1.6" "show:A mid-reply" "wait:5" "show:A done" >"$work/a.txt" &
a=$!
"$python" "$root/scripts/drive_tui.py" "$forge" \
  "wait:2.8" "show:B mid-reply" "wait:5" "show:B done" >"$work/b.txt" &
b=$!
wait "$a"
wait "$b"
cat "$work/a.txt" "$work/b.txt"

# The screen between a heading and the next one.
section() { awk -v h="===== $2" '$0 == h {on=1; next} /^=====/ {on=0} on' "$1"; }
for w in a b; do
  W=$(echo "$w" | tr ab AB)
  section "$work/$w.txt" "$W mid-reply" | grep -q "● writing · run #1" || { echo "window $W didn't show the reply being written" >&2; exit 1; }
done
# The reply wraps; its lines start at the one that names the fake model.
section "$work/a.txt" "A done" | grep -A3 "fake model" >"$work/a.reply"
section "$work/b.txt" "B done" | grep -A3 "fake model" >"$work/b.reply"
[ -s "$work/a.reply" ] && cmp -s "$work/a.reply" "$work/b.reply" || { echo "the windows show different replies" >&2; exit 1; }
echo "ok: both windows streamed the same reply"
