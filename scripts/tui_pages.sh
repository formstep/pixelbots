#!/bin/sh
# Every screen of the TUI drawn from the tests' own fixtures, as HTML and, when
# Google Chrome is installed, as PNG: a chat with everything a bot marks up, an
# ask, the board, files, runs, settings and the first launch, each at four
# sizes, in color and with NO_COLOR. It starts no daemon and no bot, so it's
# quick enough to run after each change; scripts/tui_shots.sh drives the real TUI.
#
#   scripts/tui_pages.sh <folder> [pattern of the pictures wanted, e.g. 'chat-164*']
set -eu

out=${1:?usage: scripts/tui_pages.sh <folder> [pattern]}
wanted=${2:-*}
mkdir -p "$out"
out=$(cd "$out" && pwd)
cd "$(dirname "$0")/.."
FORGE_TUI_PAGES="$out" cargo test -q -p forge --locked --bin forge write_every_screen -- --ignored

chrome=${CHROME:-/Applications/Google Chrome.app/Contents/MacOS/Google Chrome}
[ -x "$chrome" ] || exit 0
profile=$(mktemp -d "${TMPDIR:-/tmp}/pages.XXXXXX")
trap 'rm -rf "$profile"' EXIT
for page in "$out"/$wanted.html; do
  size=$(basename "$page" .html | sed -E 's/.*-([0-9]+)x([0-9]+)(-plain)?$/\1 \2/')
  "$chrome" --headless=new --disable-gpu --hide-scrollbars --user-data-dir="$profile" \
    --force-device-scale-factor=1.5 \
    --window-size="$(echo "$size" | awk '{ printf "%d,%d", $1 * 7.8 + 1, $2 * 20 }')" \
    --screenshot="${page%.html}.png" "file://$page" >/dev/null 2>&1
done
echo "the pages are in $out"
