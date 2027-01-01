#!/usr/bin/env bash
# `test.sh hand` runs it beside live.mjs's throwaway Mac: each line you type
# is a `forge` command there, so that the app in the Simulator can be paired
# with it. Nothing of it reaches your own Forge.

set -euo pipefail

: "${FORGE_LIVE_HOME:?it runs beside live.mjs only: test.sh hand}"
: "${FORGE_LIVE_BIN:?}" "${FORGE_LIVE_RELAY:?}" "${FORGE_LIVE_PASS:?}"

# Kept as forged keeps it, so that nobody has to type it.
umask 077
mkdir -p "$FORGE_LIVE_HOME/secrets/phone"
printf '%s' "$FORGE_LIVE_RELAY $FORGE_LIVE_PASS" >"$FORGE_LIVE_HOME/secrets/phone/relay-pass"

there() {
  env -i PATH="$PATH" TERM="${TERM:-dumb}" LANG=en_US.UTF-8 \
    HOME="$FORGE_LIVE_HOME" FORGE_HOME="$FORGE_LIVE_HOME" FORGE_NO_LAUNCHD=1 \
    "$FORGE_LIVE_BIN/forge" "$@"
}

echo "A throwaway Mac is up. Each line is a forge command there; an empty one ends it."
echo
echo "  phone pair --relay $FORGE_LIVE_RELAY"
echo "  phone list"
echo "  phone remove 1"
echo "  say \"@backend-developer hi\""
echo "  say \"@backend-developer run \`touch x\`\"     (an ask to answer)"
echo "  say \"@backend-developer ask me\"            (a question)"
echo
while read -r -p "forge " line && [ -n "$line" ]; do
  # Quotes hold words together, and nothing else is read into the line.
  words=()
  while IFS= read -r word; do words+=("$word"); done < <(xargs -n 1 printf '%s\n' <<<"$line")
  there "${words[@]}" || true
done
