#!/bin/bash
# build.sh: the Mac app with its command-line tools inside, in apps/mac/build/Pixelbots.app.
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

rm -rf build/Pixelbots.app
cp -R build/Build/Products/Release/Pixelbots.app build/Pixelbots.app
helpers=build/Pixelbots.app/Contents/Helpers
mkdir -p "$helpers"
target=${CARGO_TARGET_DIR:-$top/target}
for program in forge forged; do
    cp "$target/release/$program" "$helpers/"
    codesign --force --sign - "$helpers/$program"
done
ln -s forge "$helpers/pixelbots"
codesign --force --sign - build/Pixelbots.app
codesign --verify --strict build/Pixelbots.app
echo "$PWD/build/Pixelbots.app"
