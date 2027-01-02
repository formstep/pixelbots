#!/usr/bin/env bash
# Every check Forge has, in one place (.github/workflows/ci.yml calls this
# script), so what goes into `main` is checked the same way here and there.
#
# Run it from a clean checkout of the commit, not the shared working tree:
#   git worktree add --detach <dir> <sha> && bash <dir>/scripts/check.sh
# In the shared tree it would also check other sessions' uncommitted work.
# Not in a temporary folder: it says why and stops there.
# Leave the worktree its own target/: in a shared one, what's built remembers
# the folder of a worktree that's gone.
#
# Every step runs even after one fails, and the tests run with
# --no-fail-fast, so one failure doesn't hide the next. The script ends with
# the list of failed steps and exits 1 if there is any.

cd "$(dirname "$0")/.." || exit 1

# Forge starts no program from a temporary folder, where a sandboxed bot may
# have put it. Tests that keep a stand-in `git` under target/ would then run
# the real one, which goes to the network.
temp="$(cd "${TMPDIR:-/tmp}" && pwd -P)"
case "$(pwd -P)/" in
  "$temp"/* | /tmp/* | /var/tmp/* | /private/tmp/* | /private/var/tmp/*)
    echo "check.sh: $(pwd -P) is in a temporary folder, where some tests can't pass."
    echo "Make the worktree somewhere else."
    exit 1
    ;;
esac

# Homebrew keeps rustup off the PATH, and `cargo +<version>` needs it.
command -v rustup >/dev/null || PATH="/opt/homebrew/opt/rustup/bin:$PATH"
export PATH="$PATH:$HOME/.cargo/bin"

# Never the Forge you use every day, nor its login item, nor the real Claude Code.
unset FORGE_CLAUDE FORGE_FACTORY FORGE_LIVE_CLAUDE
FORGE_HOME="$(mktemp -d)" || exit 1
export FORGE_HOME FORGE_NO_LAUNCHD=1
# The folder is this run's own: it goes with it, however the run ends.
made="$FORGE_HOME"
trap 'rm -rf "$made"' EXIT

failed=""

step() {
  local name="$1"
  shift
  echo
  echo "==> $name"
  local start=$SECONDS
  if "$@"; then
    echo "<== $name passed ($((SECONDS - start))s)"
  else
    echo "<== $name FAILED ($((SECONDS - start))s)"
    failed="$failed
  - $name"
  fi
}

# forge-rust-style: a file past 1000 lines is split first.
file_size() {
  local big
  big="$(find crates apps/ios/phone -name target -prune -o -name '*.rs' -exec wc -l {} + |
    awk '$2 != "total" && $1 > 1000')"
  [ -z "$big" ] && return 0
  echo "Rust files over 1000 lines:"
  echo "$big"
  return 1
}

oldest_rust() {
  local version ok=0
  version="$(sed -n 's/^rust-version = "\(.*\)"$/\1/p' Cargo.toml)"
  [ -n "$version" ] || { echo "Cargo.toml names no rust-version"; return 1; }
  rustup toolchain install "$version" --profile minimal || return 1
  RUSTFLAGS="-D warnings" cargo "+$version" check --workspace --locked || ok=1
  RUSTFLAGS="-D warnings" cargo "+$version" check \
    --manifest-path apps/ios/phone/Cargo.toml --all-features --locked || ok=1
  return "$ok"
}

dependencies() {
  local ok=0
  if ! command -v cargo-deny >/dev/null; then
    echo "cargo-deny isn't installed: cargo install --locked cargo-deny"
    return 1
  fi
  cargo deny check || ok=1
  # With a list of its own, for UniFFI's license.
  cargo deny --manifest-path apps/ios/phone/Cargo.toml check || ok=1
  return "$ok"
}

# The extension, in a Chrome of its own: no test of Rust runs its code. Its
# two parts mostly wait, each in a Forge and a Chrome of its own, so they do it
# at the same time.
extension() {
  cargo build --workspace --bins --locked || return 1
  local steers="$made/steers.log" pid ok=0
  python3 scripts/try_reader.py --steer >"$steers" 2>&1 &
  pid=$!
  python3 scripts/try_reader.py || ok=1
  wait "$pid" || ok=1
  cat "$steers"
  return "$ok"
}

# Forge Relay, inside workerd on this machine. The first install needs the network.
relay() {
  command -v pnpm >/dev/null || { echo "pnpm isn't installed"; return 1; }
  (cd relay && pnpm install --frozen-lockfile && pnpm run check && pnpm test)
}

# What of the iPhone app needs no iPhone: ForgeKit, on this Mac.
ios_package() {
  bash apps/ios/scripts/test.sh
}

# The app's way to the Mac: the Rust in it, built for an iPhone, the simulator
# and this Mac, and the Swift around it. Then the app itself, for no simulator in
# particular: ForgeKit's tests run on this Mac, where what an iPhone lacks builds.
# `live` is the whole way: a phone, this commit's relay and this commit's forged,
# all on this machine. `relay` installed the packages it needs.
ios_app() {
  bash apps/ios/scripts/build-phone.sh && bash apps/ios/scripts/test.sh phone || return 1
  cargo build --workspace --bins --locked && bash apps/ios/scripts/test.sh live || return 1
  command -v xcodegen >/dev/null || { echo "xcodegen isn't installed: brew install xcodegen"; return 1; }
  (cd apps/ios && xcodegen generate --quiet &&
    xcodebuild -quiet -project Pixelbots.xcodeproj -scheme Pixelbots -configuration Debug \
      -destination 'generic/platform=iOS Simulator' ARCHS=arm64 -derivedDataPath build/check -jobs 4 build)
}

# The Mac app: what only it asks of forged, against this commit's forged over
# its socket, and that it builds. `ios_app` makes the framework it needs.
mac_app() {
  cargo build --workspace --bins --locked && bash apps/mac/scripts/live.sh || return 1
  command -v xcodegen >/dev/null || { echo "xcodegen isn't installed: brew install xcodegen"; return 1; }
  (cd apps/mac && xcodegen generate --quiet &&
    xcodebuild -quiet -project ForgeMac.xcodeproj -scheme ForgeMac -configuration Debug \
      -derivedDataPath build -jobs 4 build)
}

# forge-phone for the app: a workspace of its own, which `--workspace`
# doesn't see. Building it for an iPhone is `ios_app`'s.
phone_package() {
  local at=(--manifest-path apps/ios/phone/Cargo.toml)
  cargo fmt "${at[@]}" --check &&
    cargo clippy "${at[@]}" --all-targets --all-features --locked -- -D warnings &&
    cargo test "${at[@]}" --locked --no-fail-fast
}

step "format" cargo fmt --all --check
step "file size" file_size
step "skill sources" python3 -B scripts/test_skill_sources.py
step "dogfood storage" python3 -B scripts/test_forge_storage.py
step "clippy" cargo clippy --workspace --all-targets --locked -- -D warnings
step "test" cargo test --workspace --locked --no-fail-fast
step "relay" relay
step "phone package" phone_package
step "ios package" ios_package
step "ios app" ios_app
step "mac app" mac_app
step "Pixelbots extension" extension
step "oldest Rust" oldest_rust
step "dependencies (cargo-deny)" dependencies

echo
if [ -n "$failed" ]; then
  echo "check.sh: failed steps:$failed"
  exit 1
fi
echo "check.sh: all steps passed (${SECONDS}s)"
