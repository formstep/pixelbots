# Older messages: they leave what you read in its place, under a finger too

The Mac's tests have no finger that rests, drags on or flicks. This app opens the factory's
chat of the made-up factory with 600 messages, short or of many heights, each older page after
a moment. It links no phone bridge, reads no keys and connects to nothing.

`Watch` looks at each frame where the messages stand and tells the tests how many pages came
and how far what was in view moved: a point at most, and nothing of it gone. A page that comes
while a finger drags is a failure of its own. `Trace` prints for each page when the chat's
phases, the page, the messages' change and the finger came, in milliseconds from the frame in
which `Watch` saw it.

Use an existing Simulator. In this folder `xcodegen generate`, then from the repository's root:

```sh
xcodebuild -project apps/ios/Tests/Older234/Older234.xcodeproj \
  -scheme Older234 -destination id=EXISTING-UDID \
  -derivedDataPath apps/ios/build/older234 \
  -parallel-testing-enabled NO test CODE_SIGNING_ALLOWED=NO
```

It takes about six minutes. `bash apps/ios/scripts/test.sh` checks the same on a Mac without a
finger, with more sizes and pages.
