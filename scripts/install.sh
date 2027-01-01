#!/usr/bin/env bash
# Install Pixelbots on this Mac from this checkout, or upgrade it: build it, put
# `forge` and `forged` in a folder of their own, and restart forged on the
# new build. Not from target/: `cargo clean` or a build under way there would
# take the login item's program from under it.
#
#   scripts/install.sh          install this checkout's build, or upgrade to it
#   scripts/install.sh --files  list the command, service and backup paths
#   scripts/install.sh --back   go back to the build before it (again: forward)
#
#   FORGE_BIN       the folder they go in (default ~/.local/bin)
#   FORGE_SIGN_AS   sign them as this code signing identity (`security
#                   find-identity -v -p codesigning` lists yours), so macOS
#                   knows a new build for the same program and doesn't ask
#                   again whether forged may read its Keychain entries
#
# docs/guide/installing.md says what an upgrade does to your data and how to
# go back. forged runs with FORGE_HOME and without launchd if they're set, as
# everywhere, which is how to try this apart from the Pixelbots installation you use.
set -euo pipefail

bin="${FORGE_BIN:-$HOME/.local/bin}"
[[ "$bin" == /* ]] || bin="$PWD/$bin"
programs=(forge forged)

say() { echo "install.sh: $*"; }
die() {
  say "$*" >&2
  exit 1
}

files() {
  printf '%s\n' "$bin/pixelbots" "$bin/forge" "$bin/forged" "$bin/forge.previous" "$bin/forged.previous"
}

# Check for collisions without executing a program we don't recognize.
# These strings are in both tools, including builds before the public rename.
preflight() {
  local p suffix path
  if [[ -L "$bin/pixelbots" ]]; then
    [[ "$(readlink "$bin/pixelbots")" == forge ]] || die "$bin/pixelbots points elsewhere"
  elif [[ -e "$bin/pixelbots" ]]; then
    die "$bin/pixelbots already exists"
  fi
  for suffix in "" .previous; do
    for p in "${programs[@]}"; do
      path="$bin/$p$suffix"
      if [[ -e "$path" || -L "$path" ]]; then
        [[ ! -L "$path" && -f "$path" && -x "$path" ]] &&
          LC_ALL=C grep -aFq FORGE_NO_LAUNCHD "$path" &&
          LC_ALL=C grep -aFq forged.sock "$path" || die "unrecognized file at $path"
      fi
    done
    if [[ -e "$bin/forge$suffix" || -e "$bin/forged$suffix" ]]; then
      have "$suffix" || die "incomplete installation in $bin"
    fi
  done
  for p in "${programs[@]}"; do
    for suffix in .built .previous.new .undone .undone.new; do
      path="$bin/$p$suffix"
      [[ ! -e "$path" && ! -L "$path" ]] || die "$path already exists"
    done
  done
}

# Old services don't recognize the public command in bot permission checks.
# Withdraw the link before switching builds, even if startup then fails.
withdraw() {
  if [[ -L "$bin/pixelbots" ]]; then
    [[ "$(readlink "$bin/pixelbots")" == forge ]] || die "$bin/pixelbots points elsewhere"
    unlink "$bin/pixelbots"
  fi
}

# Put file $1 at $2 in one step: a copy onto a program that runs would have
# macOS kill it, and the next one started from it.
place() {
  cp -p "$1" "$2.new"
  mv -f "$2.new" "$2"
}

# Files $1 and $2 are one build. Signed twice they differ in the signature's
# time, and what the signature is over tells.
same() {
  cmp -s "$1" "$2" && return 0
  local a b
  a="$(signed_over "$1")"
  b="$(signed_over "$2")"
  [ -n "$a" ] && [ "$a" = "$b" ]
}

signed_over() { codesign -dvvv "$1" 2>&1 | sed -n 's/^CDHash=//p'; }

# Both programs of the pair ending in $1 are there.
have() {
  local p
  for p in "${programs[@]}"; do
    [ -x "$bin/$p$1" ] || return 1
  done
}

# Start forged from the pair that's in place, and say what runs.
start() {
  "$bin/forge" daemon start && "$bin/forge" status || return 1
  local version
  version="$("$bin/forge" --version)" || return 1
  if [[ "$version" == "pixelbots "* ]]; then
    ln -s forge "$bin/pixelbots"
  fi
}

back() {
  have "" && have .previous || die "there's no build to go back to in $bin"
  withdraw
  # By the forge that's there: an older one may not wait until it has ended.
  "$bin/forge" daemon stop
  local p
  for p in "${programs[@]}"; do
    place "$bin/$p" "$bin/$p.undone"
    mv -f "$bin/$p.previous" "$bin/$p"
    mv -f "$bin/$p.undone" "$bin/$p.previous"
  done
  say "went back; scripts/install.sh --back again undoes that"
  start || die "if a database is newer than this build, docs/guide/installing.md says how to go on"
}

install() {
  cd "$(dirname "$0")/.."
  # Homebrew keeps rustup off the PATH.
  command -v cargo >/dev/null || PATH="/opt/homebrew/opt/rustup/bin:$HOME/.cargo/bin:$PATH"
  command -v cargo >/dev/null || die "Rust isn't installed: https://rustup.rs"
  cargo build --release --locked --bin forge --bin forged
  local built p
  built="$(cargo metadata --format-version 1 --no-deps --locked |
    sed -E 's/.*"target_directory":"([^"]*)".*/\1/')/release"
  mkdir -p "$bin"
  for p in "${programs[@]}"; do
    cp -p "$built/$p" "$bin/$p.built"
    if [ -n "${FORGE_SIGN_AS:-}" ]; then
      codesign --force --sign "$FORGE_SIGN_AS" --identifier "local.forge.$p" "$bin/$p.built"
    fi
  done
  withdraw
  if have "" && same "$bin/forge" "$bin/forge.built" && same "$bin/forged" "$bin/forged.built"; then
    rm -f "$bin/forge.built" "$bin/forged.built"
    say "this build is installed already"
  else
    for p in "${programs[@]}"; do
      if [ -e "$bin/$p" ]; then place "$bin/$p" "$bin/$p.previous"; fi
    done
    for p in "${programs[@]}"; do
      mv -f "$bin/$p.built" "$bin/$p"
    done
    say "installed in $bin"
  fi
  # The login item may name another forged, such as one in target/.
  if [ "$(uname)" = Darwin ] && [ -z "${FORGE_NO_LAUNCHD+set}" ]; then
    "$bin/forge" daemon install
  else
    "$bin/forge" daemon stop
  fi
  start
  case ":$PATH:" in
    *":$bin:"*) ;;
    *) say "add it to your PATH: export PATH=\"$bin:\$PATH\"" ;;
  esac
}

case "${1:-}" in
  "") preflight; install ;;
  --files) files ;;
  --back) preflight; back ;;
  *) die "usage: scripts/install.sh [--files|--back]" ;;
esac
