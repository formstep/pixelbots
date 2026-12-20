#!/bin/sh
# Screenshots of the TUI, to put beside the design canvas (docs/design/*.html).
#
# Starts a throwaway daemon with the fake `claude` and a scripted model
# (scripts/tui_shots/model.py): the developer fixes a failing test in a small
# cargo project, asking before each new thing it does. Drives the TUI through
# it in a pseudo-terminal and writes each screen as HTML, and as PNG when
# Google Chrome is installed: the command palette, the confirm, the ask card,
# the finished chat, a bot's chat, the files, the runs, the log and the settings. Then a
# few cards go on the board, one of them moved to Ready, which starts the
# developer on it: the board, a card open with its comments and activity, and
# the prompts; last, a channel made with /new-channel. The chat, the runs, the
# board and the card are shot with their details folded and shown (`v`). The
# TUI keeps that switch for its next start, so each pass puts it back.
#
# The canvas mockups are 1280x800 at 13px on 20px lines, which is 164x40
# cells; a second pass at 90x26 shows the small layout. Needs pyte (`pip
# install pyte`); set PYTHON to an interpreter that has it.
#
#   cargo build --bins && scripts/tui_shots.sh <folder for the shots>
#
# The binaries are taken from CARGO_TARGET_DIR when it's set.
set -eu

out=${1:?usage: scripts/tui_shots.sh <folder for the shots>}
mkdir -p "$out"
out=$(cd "$out" && pwd)
root=$(cd "$(dirname "$0")/.." && pwd)
# FORGE_SHOTS_TMP names the folder the throwaway daemon's home is made in
# (the system's temporary folder unless set); keep it short, a socket's path
# has a limit.
work=$(mktemp -d "${FORGE_SHOTS_TMP:-${TMPDIR:-/tmp}}/shots.XXXXXX")
export FORGE_HOME="$work/h" FORGE_NO_LAUNCHD=1
bin=${CARGO_TARGET_DIR:-$root/target}/debug
export FORGE_CLAUDE="$bin/forge-fake-claude" FORGE_FAKE_MODEL="$work/m.sock"
# No screenshot ever shows a line of your shell's history: `!` completes
# from this file instead of yours.
printf ': 1700000000:0;git status\n: 1700000001:0;cargo test --workspace\n' >"$work/history"
export FORGE_SHELL_HISTORY="$work/history"
forge="$bin/forge"
python=${PYTHON:-python3}
chrome=${CHROME:-/Applications/Google Chrome.app/Contents/MacOS/Google Chrome}
model=
stop() {
  "$forge" daemon stop >/dev/null 2>&1 || true
  if [ -n "$model" ]; then
    kill "$model" 2>/dev/null || true
    wait "$model" 2>/dev/null || true
  fi
  rm -rf "$work"
}
trap stop EXIT

# The project the developer works on: one function with a bug, one test.
mkdir -p "$work/demo/src"
cat >"$work/demo/Cargo.toml" <<'TOML'
[package]
name = "demo"
version = "0.1.0"
edition = "2021"
TOML
cat >"$work/demo/src/lib.rs" <<'RUST'
pub fn add(a: i32, b: i32) -> i32 {
    a + b + 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_two() {
        assert_eq!(add(2, 2), 4);
    }
}
RUST
git -C "$work/demo" init -q
git -C "$work/demo" add .
git -C "$work/demo" -c user.name=shots -c user.email=shots@example.invalid commit -qm "a failing test"

"$forge" factory init "$work/acme" --bots product-owner,domain-expert,developer,reviewer >/dev/null
# The story's developer asks before it reads or writes a file, which the
# starter's doesn't: narrow it, and commit the factory so forged trusts it.
perl -pi -e 's/^files = .*/files = { read = "ask", write = "ask", delete = "ask" }/' \
  "$work/acme/bots/developer/bot.toml"
git -C "$work/acme" init -q
git -C "$work/acme" add .
git -C "$work/acme" -c user.name=shots -c user.email=shots@example.invalid commit -qm "the factory"
"$forge" factory reload >/dev/null
# Something to read on the Files screen besides the starter glossary.
mkdir -p "$work/acme/knowledge/adr"
cat >"$work/acme/knowledge/adr/0001-one-writer.md" <<'MD'
# One writer per factory

Forge keeps a factory's state in one SQLite database, written by one thread.
Every change goes through it, so two runs never write over each other.
MD
"$forge" project link demo "$work/demo" >/dev/null
"$python" "$root/scripts/tui_shots/model.py" "$FORGE_FAKE_MODEL" &
model=$!

# One pass through the story at a size; the second pass only looks.
esc='\x1b'
left='\x1b[D' right='\x1b[C' down='\x1b[B'
FORGE_TUI_SIZE=164x40 FORGE_TUI_SHOTS="$out" "$python" "$root/scripts/drive_tui.py" "$forge" \
  "show:1-start" "/" "wait:1" "show:0-palette" "$esc" \
  "@developer the add test fails, please fix it" "\r" "wait:1" "show:2-confirm" \
  "\r" "until:wants to run" "wait:1" "show:3-ask" \
  "2" "until:wants to read" "wait:1" "show:4-ask-file" \
  "2" "until:wants to write" "wait:1" "2" \
  "until:Fixed:" "wait:2" "show:5-done" \
  "/details" "\r" "wait:1" "show:5-done-details" "/details" "\r" "wait:1" \
  "$esc" "wait:1" "show:16-navigating" "$down" "\r" "wait:1" "show:6-bot-chat" \
  "$esc" "$right" "$right" "$down" "wait:1" "show:17-files" \
  "$esc" "$right" "$right" "$down" "wait:1" "show:7-runs" \
  "v" "wait:1" "show:7-runs-details" "\t" "\t" "wait:1" "show:8-log" "v" \
  "$esc" "$right" "$down" "wait:1" "show:19-settings" >"$out/screens.txt"
FORGE_TUI_SIZE=90x26 FORGE_TUI_SHOTS="$out" "$python" "$root/scripts/drive_tui.py" "$forge" \
  "wait:1" "show:5-done-90x26" \
  "$esc" "wait:1" "show:16-navigating-90x26" \
  "$right" "$right" "$down" "wait:1" "show:17-files-90x26" \
  "$esc" "$right" "$right" "$down" "wait:1" "show:7-runs-90x26" \
  "v" "\t" "\t" "wait:1" "show:8-log-90x26" "v" \
  "$esc" "$right" "$down" "wait:1" "show:19-settings-90x26" >>"$out/screens.txt"

# The board: five cards; moving the export card to Ready starts the developer,
# whose run waits for your OK to read the code.
"$forge" card create Paginate GET /orders --column done --assignee developer >/dev/null
"$forge" card create Rotate JWT signing keys --assignee you --priority high >/dev/null
"$forge" card create Audit session cookies >/dev/null
"$forge" card create Export endpoint GET /orders.csv --assignee developer --labels export,api \
  --description "CSV export for orders, one row per order, with a header row." >/dev/null
"$forge" card create Document the CSV columns --column ready --assignee developer --blocked-by 4 >/dev/null
"$forge" card move 4 ready >/dev/null
"$forge" card comment 4 "Use the same columns as the orders table." >/dev/null
FORGE_TUI_SIZE=164x40 FORGE_TUI_SHOTS="$out" "$python" "$root/scripts/drive_tui.py" "$forge" \
  "$esc" "$right" "$down" "until:asks you" "$right" "$right" "wait:1" "show:9-board" \
  "\r" "wait:1" "show:10-card" "v" "wait:1" "show:10-card-details" "$esc" \
  "wait:1" "show:9-board-details" "v" \
  "$left" "$left" "a" "Export button on the orders page" "show:11-new-card" "$esc" \
  "@" "show:12-assign" "$esc" "e" "show:13-edit" >>"$out/screens.txt"
FORGE_TUI_SIZE=90x26 FORGE_TUI_SHOTS="$out" "$python" "$root/scripts/drive_tui.py" "$forge" \
  "$esc" "$right" "$down" "until:asks you" "$right" "$right" "wait:1" "show:9-board-90x26" \
  "\r" "wait:1" "show:10-card-90x26" >>"$out/screens.txt"

# The palette narrowed as you type, and a channel made with /new-channel.
FORGE_TUI_SIZE=164x40 FORGE_TUI_SHOTS="$out" "$python" "$root/scripts/drive_tui.py" "$forge" \
  "/new" "wait:1" "show:14-palette-narrowed" \
  "-channel launch developer product-owner : Launch week only: what ships, what blocks it." "\r" \
  "until:you made #launch" "wait:1" "show:15-new-channel" \
  "/remove-bot product-owner" "\r" "until:left #launch" "wait:1" "show:18-channel-bots" \
  >>"$out/screens.txt"
FORGE_TUI_SIZE=90x26 FORGE_TUI_SHOTS="$out" "$python" "$root/scripts/drive_tui.py" "$forge" \
  "/" "wait:1" "show:0-palette-90x26" >>"$out/screens.txt"

if [ -x "$chrome" ]; then
  for page in "$out"/*.html; do
    case $page in
      *-90x26.html) size=702,520 ;;
      *) size=1279,800 ;;
    esac
    "$chrome" --headless=new --disable-gpu --hide-scrollbars --user-data-dir="$work/chrome" \
      --force-device-scale-factor=2 --window-size="$size" \
      --screenshot="${page%.html}.png" "file://$page" >/dev/null 2>&1
  done
fi
echo "screens are in $out"
