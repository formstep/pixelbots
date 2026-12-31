#!/bin/bash
# build.sh: the Mac app with its Forge inside, in apps/mac/build/Forge.app.
# Signed for this Mac alone; an app for others needs a team's certificate.
set -euo pipefail
cd "$(dirname "$0")/.."
top=$(cd ../.. && pwd)
jobs=${JOBS:-6}

(cd "$top" && cargo build --release --locked -j "$jobs" --bin forge --bin forged)
[ -d "$top/apps/ios/Packages/ForgePhone/ForgePhoneFFI.xcframework" ] \
    || bash "$top/apps/ios/scripts/build-phone.sh" mac
xcodegen generate --quiet
xcodebuild -quiet -project ForgeMac.xcodeproj -scheme ForgeMac -configuration Release \
    -derivedDataPath build -jobs "$jobs" build

rm -rf build/Forge.app
cp -R build/Build/Products/Release/Forge.app build/Forge.app
helpers=build/Forge.app/Contents/Helpers
mkdir -p "$helpers"
target=${CARGO_TARGET_DIR:-$top/target}
for program in forge forged; do
    cp "$target/release/$program" "$helpers/"
    codesign --force --sign - "$helpers/$program"
done
codesign --force --sign - build/Forge.app
codesign --verify --strict build/Forge.app
echo "$PWD/build/Forge.app"
