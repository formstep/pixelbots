#!/usr/bin/env bash
# The iPhone app's tests (docs/spec-ios.md §12.1). Without a word: ForgeKit,
# on this Mac, with no Xcode project, simulator or Rust. `live` and `ui` come
# with the milestones that bring what they test.

cd "$(dirname "$0")/.." || exit 1

if [ $# -gt 0 ]; then
  echo "test.sh: there's no '$1' yet; without a word it tests ForgeKit"
  exit 2
fi
command -v swift >/dev/null || {
  echo "ios: Swift isn't installed; see docs/ios-setup.md"
  exit 1
}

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
