#!/bin/bash
# Draws mockups of this folder as PNGs, with the Chrome on this Mac, headless, at 2x.
#
#   render.sh <out-dir> <width> <theme> <size> <page>...
#   render.sh /tmp/shots 402 dark large bots chat        # two pages
#   render.sh /tmp/shots 375 light ax3 all               # every page
#
# width: 440, 402, 393 or 375. theme: dark or light. size: large, xxxl, ax3 or ax5.
# A picture is named <page>.png. Chrome's window is never narrower than 500 points, so the
# picture is taken wider and cut to the phone. Chrome gets a profile of its own in the out-dir's
# .chrome, which you may delete; nothing else is written outside <out-dir>.
set -eu
OUT=$1; W=$2; THEME=$3; SIZE=$4; shift 4
HERE=$(cd "$(dirname "$0")" && pwd)
CHROME="/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
case $W in 440) H=956 ;; 402) H=874 ;; 393) H=852 ;; 375) H=667 ;; *) echo "width is 440, 402, 393 or 375" >&2; exit 2 ;; esac
[ "$1" = all ] && set -- $(cd "$HERE" && ls *.html | sed 's/\.html$//')
mkdir -p "$OUT"
for page in "$@"; do
  [ -f "$HERE/$page.html" ] || { echo "no page $page.html" >&2; exit 2; }
  "$CHROME" --headless=new --disable-gpu --hide-scrollbars --no-first-run --no-default-browser-check \
    --allow-file-access-from-files --user-data-dir="$OUT/.chrome" --force-device-scale-factor=2 \
    --window-size=600,$H --virtual-time-budget=1500 --screenshot="$OUT/$page.png" \
    "file://$HERE/$page.html?w=$W&theme=$THEME&size=$SIZE" >/dev/null 2>&1
  # An offset of 0 makes sips cut from the middle, so it is a little more than 0.
  sips --cropOffset 0.001 0.001 -c $((H * 2)) $((W * 2)) "$OUT/$page.png" >/dev/null
done
echo "$# pictures in $OUT, each $((W * 2)) x $((H * 2)) pixels"
