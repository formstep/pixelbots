#!/usr/bin/env bash
# Run the affected checks locally. --plan lists them, --base REF changes the
# comparison point and --full runs the same entire suite as CI.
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

# Compare the entire branch to local main, even in a detached worktree.
# Keep additions, deletions and both sides of renames. A shared or unknown
# input must never silently drop an integration check.
plan=no
base_ref=
scope=""
while [ "$#" -gt 0 ]; do
  case "$1" in
    --full) scope=full ;;
    --plan) plan=yes ;;
    --base)
      shift
      [ -n "$1" ] || { echo "Missing --base revision" >&2; exit 2; }
      base_ref=$1 ;;
    *) echo "Usage: bash scripts/check.sh [--base REF] [--full] [--plan]" >&2; exit 2 ;;
  esac
  shift
done

changes() {
  git diff --no-renames --name-only -z "$base" HEAD -- &&
    git diff --no-renames --name-only -z --cached HEAD -- &&
    git diff --no-renames --name-only -z -- &&
    git ls-files --others --exclude-standard -z
}

select_steps() {
  local path kit=apps/ios/Packages/ForgeKit ui=apps/ios/Packages/ForgeKit/Sources/ForgeUI
  changes > "$made/paths" || { scope=full; return; }
  while IFS= read -r -d '' path; do
    case "$path" in
      # Public entry points also have callers in the app targets outside ForgeKit.
      "$ui"/RootView.swift|"$ui"/Entry/EntryView.swift|"$ui"/Talk/Ears.swift|"$ui"/Desk/DeskAccess.swift|\
      "$ui"/Desk/DeskStart.swift|"$ui"/Desk/DeskView.swift|"$kit"/Sources/ForgeDemo/DemoLink.swift)
        scope+=" kit apps" ;;
      # The Rust wire round-trip test reads these shared fixtures directly.
      "$kit"/Sources/ForgeDemo/Factories/*) scope+=" kit simulator rust" ;;
      "$ui"/*|"$kit"/Sources/ForgeDemo/*|"$kit"/Sources/ForgeText/*)
        scope+=" kit simulator" ;;
      apps/ios/App/Assets.xcassets/LaunchGround.colorset/Contents.json) scope+=" kit" ;;
      "$kit"/Tests/*|apps/ios/DESIGN.md|docs/spec-ios.md|docs/spec-mac.md|docs/design/ios/*|docs/design/simple/*)
        scope+=" kit" ;;
      crates/*/tests/*.rs|docs/spec.md) scope+=" rust" ;;
      crates/forge/extension/*) scope+=" extension rust" ;;
      scripts/try_reader.py) scope+=" extension" ;;
      relay/test/cases.json) scope+=" relay rust" ;;
      relay/test/*) scope+=" relay" ;;
      scripts/skill_sources.py|scripts/test_skill_sources.py) scope+=" skills" ;;
      scripts/forge_storage.py|scripts/test_forge_storage.py) scope+=" storage" ;;
      README.md|CONTRIBUTING.md|docs/HANDOFF.md|docs/PROGRESS.md) scope+=" docs" ;;
      *) scope=full; return ;;
    esac
  done < "$made/paths"
  [ -n "$scope" ] || scope=full
}

if [ -n "$base_ref" ]; then
  ref=$(git rev-parse --verify --end-of-options "$base_ref^{commit}") || exit 2
else
  ref=refs/heads/main
fi
if [ "$scope" = full ] || [ "${CI:-}" = true ]; then
  scope=full
elif base=$(git merge-base --all "$ref" HEAD 2>/dev/null) && [[ "$base" =~ ^[0-9a-f]+$ ]]; then
  select_steps
else
  scope=full
fi

if [ "$scope" = full ]; then
  echo "check.sh: full suite"
else
  echo "check.sh: affected checks since $base (including local edits)"
fi

failed=""

step() {
  local group="$1" name="$2"
  shift 2
  if [ "$scope" != full ] && [ "$group" != always ] && [[ " $scope " != *" $group "* ]]; then
    return 0
  fi
  echo
  echo "==> $name"
  if [ "$plan" = yes ]; then return 0; fi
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
  if [ "$scope" = full ]; then
    bash apps/ios/scripts/build-phone.sh && bash apps/ios/scripts/test.sh phone || return 1
    cargo build --workspace --bins --locked && bash apps/ios/scripts/test.sh live || return 1
  else
    # A fresh checkout or a Mac-only build can lack the simulator slice.
    local package=apps/ios/Packages/ForgePhone
    if [ ! -d "$package/ForgePhoneFFI.xcframework/ios-arm64-simulator" ] ||
       [ ! -d "$package/ForgePhoneFFI.xcframework/macos-arm64" ] ||
       [ ! -f "$package/Sources/ForgePhone/Generated/forge_phone_swift.swift" ]; then
      bash apps/ios/scripts/build-phone.sh || return 1
    fi
  fi
  command -v xcodegen >/dev/null || { echo "xcodegen isn't installed: brew install xcodegen"; return 1; }
  (cd apps/ios && xcodegen generate --quiet &&
    xcodebuild -quiet -project Pixelbots.xcodeproj -scheme Pixelbots -configuration Debug \
      -destination 'generic/platform=iOS Simulator' ARCHS=arm64 -derivedDataPath build/check -jobs 4 build)
}

# The Mac app: what only it asks of forged, against this commit's forged over
# its socket, and that it builds. `ios_app` makes the framework it needs.
mac_app() {
  if [ "$scope" = full ]; then
    cargo build --workspace --bins --locked && bash apps/mac/scripts/live.sh || return 1
  fi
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

# Compile iOS-specific SwiftUI without linking the app's Rust phone framework.
ios_simulator() {
  (cd apps/ios/Packages/ForgeKit &&
    xcodebuild -quiet -scheme ForgeKit -destination 'generic/platform=iOS Simulator' \
      -derivedDataPath "$PWD/../../build/check-kit" -jobs 4 build)
}

if [ "$scope" != full ]; then
  step always "whitespace" git diff --check "$base" --
fi
step rust "format" cargo fmt --all --check
step rust "file size" file_size
step full "check selection" python3 -B scripts/test_check_scope.py
step skills "skill sources" python3 -B scripts/test_skill_sources.py
step storage "dogfood storage" python3 -B scripts/test_forge_storage.py
step rust "clippy" cargo clippy --workspace --all-targets --locked -- -D warnings
step rust "test" cargo test --workspace --locked --no-fail-fast
step relay "relay" relay
step full "phone package" phone_package
step kit "ios package" ios_package
# The full iOS app build already compiles the package for the simulator.
if [ "$scope" != full ] && [[ " $scope " != *" apps "* ]]; then
  step simulator "ios simulator" ios_simulator
fi
step apps "ios app" ios_app
step apps "mac app" mac_app
step extension "Pixelbots extension" extension
step full "oldest Rust" oldest_rust
step full "dependencies (cargo-deny)" dependencies

if [ "$plan" = yes ]; then exit 0; fi

echo
if [ -n "$failed" ]; then
  echo "check.sh: failed steps:$failed"
  exit 1
fi
echo "check.sh: all steps passed (${SECONDS}s)"
