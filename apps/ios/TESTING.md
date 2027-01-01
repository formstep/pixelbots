# Prompt layout tests

ForgeKit's normal Mac suite is `bash apps/ios/scripts/test.sh` (spec-ios §12.1).
For a focused fresh process, after building the tests:

```sh
swift test --package-path apps/ios/Packages/ForgeKit --skip-build --no-parallel \
  --filter 'aDraftAtRestLeavesTheListInReach|aFullPromptLeavesTheLineItsRoom|theMacStandInKeepsEditingAcrossTextSizes'
```

Both Projects and Waiting run with short, two-line and long drafts, with mixed
text sizes. The original picture, second-line, VoiceOver and native-height
assertions remain strict. `MacDraftTests` also types and inserts a newline,
changes a live field's text size in both directions, checks its editor,
selection, first responder, dock FocusState and draft, and restores a draft
through the binding. `Stage.settle()` still requires five identical frames and
correct native field heights; its criteria and wait limit have not changed.

## What the Mac does not cover

The app ships on iPhone only. With Onur's approval for card #216, Mac picture
tests use `MacDraft`, a macOS-only AppKit adapter with an explicit
`NSViewRepresentable.sizeThatFits`. It measures the current native text, width,
font and line cap. SwiftUI's `.focused` owns focus requests; the adapter reports
native entry after the editor is installed, rather than setting first responder
from `updateNSView`. Unchanged text is not reassigned, so relayout preserves the
cursor and selection.

This does **not** test SwiftUI's native TextField adapter on macOS. That adapter
could keep an old height even when its font, native sizeThatFits and enclosing
SwiftUI frame were all correct. Mac pictures remain approximate, as spec-ios
§12.1 says. There is no UUID, field recreation or relaxed height tolerance.

## The actual iPhone field

All iPhone behavior remains SwiftUI: `DraftField` uses hidden Body text to
measure the viewport of the same `TextField(axis: .vertical)`. The native field
is not capped by font-natural lines, which can be shorter than Body's exact
leading. The viewport keeps the existing two-line AX resting preview and
six-line editing limit, or fewer lines when space is short.

`ForgeLayoutTests/PromptTests` runs the real screens on the made-up factory:
Projects and Waiting, one/two/many lines, dark and light, Large → AX3 → AX5 →
Large and back, without replacing the field. Editing checks preserve first
responder, selection, identity and the whole draft. Five consecutive samples
must match the actual field height, current font and expected focus. Available
room comes from `keyboardLayoutGuide`, whether a software or hardware keyboard
is used. Figtree's expected point size comes from `UIFontMetrics` scaling its
Large size, not `UIFont.preferredFont` (AX3/AX5 are 37/48, not 40/53 points).
Failures report each criterion, the viewport, room and line cap.

Generate the project with `xcodegen generate` in `apps/ios`, then run separately
from the Mac suite:

```sh
xcodebuild test -project apps/ios/Pixelbots.xcodeproj -scheme Pixelbots \
  -destination id=0AA96E43-40CC-4A44-9A84-A041F9FE4853 \
  -parallel-testing-enabled NO -derivedDataPath apps/ios/build/xcode \
  -resultBundlePath apps/ios/build/prompt-final.xcresult \
  CODE_SIGNING_ALLOWED=NO -only-testing:ForgeLayoutTests/PromptTests
```

This is the one existing iOS 27.3 iPhone 18 Pro. Check that it is free first.
Do not create, clone, erase or delete a Simulator, or change its settings. The
test overrides traits on its own host only and restores the previous key
window. Shut the Simulator down afterwards if it was found shut down.
Screenshots of the native test window are retained as XCTest attachments,
including dark/light and AX sizes; ImageRenderer cannot capture its native text
view. These are component/layout captures, not a tour of every app screen.

## Card #216 evidence

- With the original prompt field restored, both native tests failed: 80 strict
  height failures, including 62 points where 22 were needed. Font and focus
  were already right (`build/prompt-original.log` and `.xcresult`).
- The SwiftUI viewport fix passed both corrected native tests
  (`build/prompt-fixed.log` and `.xcresult`).
- The final Mac adapter and unchanged strict checks passed in 20 fresh,
  sequential processes, exercising both tabs and editing
  (`build/adapter-final-000.log` through `019.log`). An earlier 60-second
  timeout during unrelated heavy Rust test load was inconclusive, not a pass
  or a height regression. Subsequent batches allowed 180 seconds per process
  and stopped on any failure; none timed out.
- The full final Mac suite passed: 314 tests, including the strict native-height
  and token checks (`build/prompt-mac-verified.log`).
- Both final native iPhone regressions passed in 42.4 seconds
  (`build/prompt-final.log` and `.xcresult`), and the unsigned Simulator app
  build passed (`build/prompt-app-build.log`). The existing Simulator was
  confirmed shut down afterwards; no settings were changed.
- The 42 native window captures are exported to `build/prompt-shots/`, whose
  `manifest.json` maps each PNG to its test and dark/light/text-size name.

`build/` is ignored; keep these artifacts with the review handoff, not in git.
