# Older messages: they leave what you read in its place, under a finger too

The Mac's tests have no finger that rests, drags on or flicks. This app opens the factory's
chat of the made-up factory with 600 messages, short or of many heights, each older page after
a moment. It links no phone bridge, reads no keys and connects to nothing.

Older messages wait while a finger drags the chat and while it runs on. A page that comes then
is a failure, printed as `under a finger` or `while it ran on`. They don't wait for a finger
that only rests: SwiftUI doesn't tell of it before it drags, so a page may come just before that.

`Watch` looks at each frame where the messages stand, and `KeptPlace` judges it from the page's
second frame on, the first that's laid out whole. To within a point, what was in view stays
where it stood. If a finger then begins to drag, it's at most one frame behind the finger, and
it ends where the finger left it. After a flick it runs on, and that end isn't checked. Each
page prints a line of `‹read moved>/‹finger>`, in points. `KeptPlaceTests` shows what fails.

Use an existing Simulator. In this folder `xcodegen generate`, then from the repository's root:

```sh
xcodebuild -project apps/ios/Tests/Older234/Older234.xcodeproj \
  -scheme Older234 -destination id=EXISTING-UDID \
  -derivedDataPath apps/ios/build/older234 \
  -parallel-testing-enabled NO test CODE_SIGNING_ALLOWED=NO
```

It takes about six minutes. `bash apps/ios/scripts/test.sh` checks the same on a Mac without a
finger, with more sizes and pages.
