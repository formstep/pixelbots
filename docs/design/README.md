# App drawings and design records

Pixelbots’ window is the Mac app. Its behavior is in [spec-mac.md](../spec-mac.md); the apps'
shared design system is [apps/ios/DESIGN.md](../../apps/ios/DESIGN.md).

## App drawings

The iPhone mockups are in [ios/](ios/README.md): one HTML page for each screen and state over
one stylesheet, drawn by `ios/render.sh`. They're ios-designer's.

Earlier iPhone studies remain in [project-page/ios/](project-page/ios/) and
[sidebar/](sidebar/). The Mac viewer and Finder studies remain in [files-165/](files-165/).
The app specs decide where an earlier drawing differs.

## Decision records

These stay unchanged as records, not current screen instructions:

- [concept.md](concept.md)
- [channels.md](channels.md)
- [projects.md](projects.md)
- [project-page.md](project-page.md)
- [travis-first.md](travis-first.md)
- [card-copies.md](card-copies.md)
- [memory.md](memory.md)
- [roll-call.md](roll-call.md)

Accepted ADRs and the spec decide behavior. The terminal HTML pages, `*-screens.md` sketches,
terminal pictures and their generators were removed by card #255. Where a record names one,
read it at commit `5316268a`, for example:

```sh
git show 5316268a:docs/design/terminal-after-review-screens.md
```

The inventory and Onur's answer for the removal are in [tui-to-mac.md](../tui-to-mac.md).
