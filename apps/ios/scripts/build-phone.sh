#!/usr/bin/env bash
# Makes what the package ForgePhone needs of Rust (docs/spec-ios.md §8.5): the
# framework from apps/ios/phone, and the Swift that calls it. Git has neither.
#
#   build-phone.sh        for an iPhone, the simulator and this Mac
#   build-phone.sh mac    for this Mac alone, which is all `swift test` needs
#
# CARGO_BUILD_JOBS=3 keeps it from taking the whole Mac.

set -euo pipefail
cd "$(dirname "$0")/../phone"

mac=aarch64-apple-darwin
case "${1:-all}" in
  all) targets=(aarch64-apple-ios aarch64-apple-ios-sim "$mac") ;;
  mac) targets=("$mac") ;;
  *)
    echo "build-phone.sh: '$1' is no part of it; leave it out, or say mac"
    exit 2
    ;;
esac
for tool in cargo xcodebuild; do
  command -v "$tool" >/dev/null || {
    echo "ios: $tool isn't installed; see docs/ios-setup.md"
    exit 1
  }
done

# Without them AWS-LC's C files are built for the SDK's own version, and the
# linker warns of each.
export IPHONEOS_DEPLOYMENT_TARGET=27.0 MACOSX_DEPLOYMENT_TARGET=27.0
for target in "${targets[@]}"; do
  cargo build --release --locked --lib --target "$target" || {
    echo "ios: no build for $target; is it there? rustup target add $target"
    exit 1
  }
done

made=../build/phone
package=../Packages/ForgePhone
lib="target/$mac/release/libforge_phone_swift.a"
bindgen() {
  cargo run --quiet --locked --features bindgen --bin uniffi-bindgen-swift -- "$lib" "$@"
}
rm -rf "$made"
bindgen "$made/swift" --swift-sources
# The Swift file imports the module by this name.
bindgen "$made/headers" --headers --modulemap \
  --module-name forge_phone_swiftFFI --modulemap-filename module.modulemap

libraries=()
for target in "${targets[@]}"; do
  libraries+=(-library "target/$target/release/libforge_phone_swift.a" -headers "$made/headers")
done
# It isn't written over.
rm -rf "$package/ForgePhoneFFI.xcframework"
xcodebuild -create-xcframework "${libraries[@]}" -output "$package/ForgePhoneFFI.xcframework"

generated="$package/Sources/ForgePhone/Generated"
rm -rf "$generated"
mkdir -p "$generated"
cp "$made"/swift/*.swift "$generated/"
