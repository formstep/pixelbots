# Pixelbots · pre-alpha

Pixelbots runs a team of AI bots on your Mac. Ask the lead to compare reports,
check a guide or build a feature. Follow several projects in one chat and
review changes in Git.

[Website](https://pixelbots.dev/) · [User guide](docs/guide/README.md) · [Why Git?](PRODUCT.md#why-git) · [Contributing](CONTRIBUTING.md)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/mac-project-dark.png">
  <img alt="The shop project in Pixelbots on Mac. The sidebar lists bots and projects. The board shows work in progress, finished refunds and gift cards, and what comes next." src="docs/screenshots/mac-project-light.png" width="100%">
</picture>

## Try the demo

You’ll need an Apple silicon Mac running macOS 27 or later, Xcode with the
macOS 27 SDK, [XcodeGen](https://github.com/yonaskolb/XcodeGen) and [Rust](https://rustup.rs).

Run these commands in Terminal.

```sh
git clone https://github.com/formstep/pixelbots.git &&
cd pixelbots &&
bash apps/mac/scripts/build.sh &&
open apps/mac/build/Pixelbots.app
```

When **Pixelbots.app** opens, choose **Just look around** to explore Pixelbots
without signing in.

[Use your own project](docs/guide/installing.md#install) with Claude Code or the Codex CLI.

## On iPhone

[Pair an iPhone](docs/guide/phone.md) to answer questions away from your Mac.
This is optional and requires building the iPhone app and running your own relay.

<p align="center">
  <a href="docs/screenshots/iphone-chat.png"><img src="docs/screenshots/iphone-chat.png" width="32%" alt="The lead proposes a gift card project in chat"></a>
  <a href="docs/screenshots/iphone-approval.png"><img src="docs/screenshots/iphone-approval.png" width="32%" alt="The tester asks to run the workspace tests in the shop folder"></a>
  <a href="docs/screenshots/iphone-bots.png"><img src="docs/screenshots/iphone-bots.png" width="32%" alt="The Bots tab shows current work and items that need an answer"></a>
</p>

## License

Unless otherwise noted, Pixelbots source code is subject to the terms of the
[Mozilla Public License 2.0](LICENSE) (MPL-2.0). Bundled fonts, icons and skills
retain their own licenses.
