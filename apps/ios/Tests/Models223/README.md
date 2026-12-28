# Models: native UI regression fixture

This app uses `DemoLink` and local replies only. It does not link the phone bridge,
read keys, connect to the relay or daemon, or persist settings. Its tests cover:

- Real Settings → Models → Back and Save, comparing the restored Settings sheet
  position at normal and AX5 sizes.
- The existing project About sheet, including scrolling and dismissal at both sizes.
- Normal, failed-write, uncertain/unsupported-confirmation and degraded-factory
  states in dark, light, AX3 and AX5. Choices and Save are driven through native menus.

Use only an existing Simulator approved for the run. Do not create, clone, reset
or change global preferences. From this directory, generate with `xcodegen generate`,
then from the repository root run (replace `EXISTING-UDID`):

```sh
xcodebuild -project apps/ios/Tests/Models223/Models223.xcodeproj \
  -scheme Models223 -destination id=EXISTING-UDID \
  -derivedDataPath apps/ios/build/models223/dd \
  -parallel-testing-enabled NO test CODE_SIGNING_ALLOWED=NO
```

Named screenshots are kept as test-result attachments. This fixture does not
replace the Mac Swift tests (`bash apps/ios/scripts/test.sh`). Narrow phone layouts
are covered by those Mac renders; a 402-point Simulator does not prove 375-point
native navigation or menus.
