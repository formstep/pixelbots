#!/bin/sh
# Two TUI windows on one daemon see the same streamed reply (spec §19, M0).
#
# Starts a throwaway daemon with the fake provider, drives two `forge` TUIs in
# pseudo-terminals at once (window A posts, window B only watches) and prints
# both screens mid-reply and after it. Needs pyte (`pip install pyte`); set
# PYTHON to an interpreter that has it.
#
#   cargo build --bins && scripts/two_windows.sh
set -eu

root=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
export FORGE_HOME="$work/home" FORGE_NO_LAUNCHD=1 FORGE_FAKE_DELAY_MS=150 FORGE_TUI_SIZE=100x26
forge="$root/target/debug/forge"
python=${PYTHON:-python3}

"$forge" factory init "$work/acme" --provider fake >/dev/null
trap '"$forge" daemon stop >/dev/null 2>&1 || true; rm -rf "$work"' EXIT

"$python" "$root/scripts/drive_tui.py" "$forge" "@developer explain the build please" "\r" "\r" \
  "wait:1.6" "show:A mid-reply" "wait:5" "show:A done" >"$work/a.txt" &
"$python" "$root/scripts/drive_tui.py" "$forge" \
  "wait:2.8" "show:B mid-reply" "wait:5" "show:B done" >"$work/b.txt" &
wait
cat "$work/a.txt" "$work/b.txt"
