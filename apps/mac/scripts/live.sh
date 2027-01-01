#!/usr/bin/env bash
# The Mac app's store against a real forged, over its socket: every method
# only the Mac app calls, with what this repository's forged makes of it.
#
#   live.sh          runs the tests DeskLive in ForgeKit
#   live.sh <cmd …>  runs that beside the same forged instead; it finds the
#                    socket in FORGE_DESK_SOCKET
#
# The forged is a throwaway one: a folder of its own that's its home too, the
# fake `claude` for its bots, no login item. It's stopped and deleted after.
# It needs target/debug (`cargo build --workspace --bins`).

set -euo pipefail
root=$(cd "$(dirname "$0")/../../.." && pwd)
built=$root/target/debug
kit=$root/apps/ios/Packages/ForgeKit
for name in forge forged forge-fake-claude; do
  [ -x "$built/$name" ] || { echo "live.sh: there's no $name: cargo build --workspace --bins"; exit 2; }
done
[ $# -gt 0 ] || nice swift build --build-tests --package-path "$kit" -j 3

# Short, since a socket's path may have 103 bytes.
home=$(mktemp -d /tmp/forge-desk.XXXXXX)
mac() {
  env -i PATH="$PATH" HOME="$home" LANG=en_US.UTF-8 FORGE_HOME="$home/f" FORGE_NO_LAUNCHD=1 \
    FORGE_CLAUDE="$built/forge-fake-claude" FORGE_LOG=warn "$built/forge" "$@"
}
down() {
  # The one that holds this folder's lock, and no other.
  local pid
  pid=$(lsof -t "$home/f/forged.lock" 2>/dev/null | head -1) || true
  [ -z "$pid" ] || kill "$pid"
  rm -rf "$home"
}
trap down EXIT

shop=$home/shop
mkdir -p "$shop" "$home/f"
git init -q -b main "$shop"
git -C "$shop" config user.email made@up.example
git -C "$shop" config user.name "Made Up"
echo "# Shop" >"$shop/README.md"
git -C "$shop" add -A
git -C "$shop" commit -qm "first"

cd "$home"
mac factory init "$home/acme" --bots all >/dev/null
cd "$home/acme"
mkdir -p routines
cat >routines/look.toml <<'T'
[routine]
name = "look"

[trigger]
on = "commit"

[action]
bot = "tester"
instruction = "Look at the shop."
T
mkdir -p workflows
cat >workflows/feature.toml <<'T'
[workflow]
id = "feature"
version = 1
input = "card"
workspace = "branch"

[[step]]
key = "build"
kind = "bot"
bot = "backend-developer"
instruction = "Build what the card asks."
T
# Routines start on the Mac they name, and on no other.
printf '\n[routines]\nhost = "%s"\n' "$(scutil --get LocalHostName)" >>forge.toml
{
  # Committed, the routine needs no yes of yours.
  git init -q -b main .
  git -c user.email=made@up.example -c user.name="Made Up" add -A
  git -c user.email=made@up.example -c user.name="Made Up" commit -qm "factory"
  mac factory reload
  mac folder link shop "$shop"
  mac project new shop --folder shop
  mac card create "Export button" --project shop --assignee backend-developer --description "A button."
  # One to delete.
  mac project new attic --folder shop
  mac card create "Old lamp" --project attic --description "It can go."
} >/dev/null
# Somebody else's bots, to add.
shared=$home/shared/retro
mkdir -p "$shared/bots/recap" "$shared/routines"
printf '[template]\nname = "retro"\nauthor = "Made Up"\nversion = "1.0.0"\ndescription = "Retros."\n' \
  >"$shared/template.toml"
printf '[bot]\nid = "recap"\nname = "Recap"\n\n[permissions]\nfiles = { read = "always", write = "ask" }\n' \
  >"$shared/bots/recap/bot.toml"
echo "Run retros, one a week." >"$shared/bots/recap/system.md"
printf '[routine]\nname = "look-back"\n[trigger]\non = "commit"\n[action]\nbot = "recap"\ninstruction = "Look back."\n' \
  >"$shared/routines/look-back.toml"
git init -q -b main "$home/shared"
git -C "$home/shared" add -A
git -C "$home/shared" -c user.email=made@up.example -c user.name="Made Up" commit -qm "retro"
export FORGE_DESK_SOCKET=$home/f/forged.sock
if [ $# -gt 0 ]; then
  "$@"
else
  swift test --package-path "$kit" --skip-build --filter DeskLive
fi
