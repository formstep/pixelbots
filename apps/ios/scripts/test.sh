#!/usr/bin/env bash
# The iPhone app's tests (docs/spec-ios.md §12.1), on this Mac: no Xcode
# project and no simulator, but for `keys`.
#
#   test.sh          ForgeKit, which needs no Rust
#   test.sh phone    ForgePhone, once build-phone.sh has made its framework
#   test.sh live     ForgePhone pairs with a throwaway forged and reads a
#                    chat, through the relay in workerd (live.mjs)
#   test.sh hand     the same Mac, for you to pair the app in the Simulator
#                    with (by-hand.sh)
#   test.sh keys ID  the phone's keys and its Keychain, in the simulator with
#                    this id, by an app of its own (ForgePhone/Keys); it
#                    needs build-phone.sh for all, not for this Mac alone
#
# `ui` comes with the milestone that brings what it tests.

cd "$(dirname "$0")/.." || exit 1

command -v swift >/dev/null || {
  echo "ios: Swift isn't installed; see docs/ios-setup.md"
  exit 1
}

phone=Packages/ForgePhone
has_framework() {
  [ -d "$phone/ForgePhoneFFI.xcframework" ] && return 0
  echo "ios: ForgePhone has no framework yet: apps/ios/scripts/build-phone.sh"
  return 1
}

case "${1:-}" in
  "") ;;
  phone)
    has_framework || exit 1
    exec swift test --package-path "$phone" -j 3
    ;;
  live)
    has_framework || exit 1
    # Built first, so that the made-up Mac doesn't wait for a compiler.
    swift build --build-tests --package-path "$phone" -j 3 || exit 1
    exec node scripts/live.mjs \
      swift test --package-path "$phone" --skip-build --filter LiveTests
    ;;
  hand) exec node scripts/live.mjs bash scripts/by-hand.sh ;;
  keys)
    has_framework || exit 1
    [ -n "${2:-}" ] || {
      echo "test.sh: keys needs a simulator's id; xcrun simctl list devices has them"
      exit 2
    }
    (cd "$phone/Keys" && xcodegen generate --quiet) || exit 1
    exec xcodebuild test -project "$phone/Keys/Keys.xcodeproj" -scheme Keys \
      -destination "id=$2" -derivedDataPath build/keys \
      -parallel-testing-enabled NO -jobs 3
    ;;
  *)
    echo "test.sh: there's no '$1' yet; without a word it tests ForgeKit"
    exit 2
    ;;
esac

# In a bot's sandboxed run SwiftPM can't start its own sandbox, and may write
# in the workspace only. The package has no other package in it, so its own
# manifest is all that runs without that sandbox.
#
# One test after another: those that draw a screen all need the main thread,
# and side by side they make each other late, now one and now another.
package=Packages/ForgeKit
exec swift test --package-path "$package" --disable-sandbox --no-parallel \
  --cache-path "$package/.build/cache" \
  --config-path "$package/.build/config" \
  --security-path "$package/.build/security"
