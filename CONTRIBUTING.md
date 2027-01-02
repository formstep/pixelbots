# Contributing to Pixelbots

To report a bug or suggest a feature, [open an issue](https://github.com/formstep/pixelbots/issues/new/choose).
For a suspected vulnerability, [report it privately](SECURITY.md).

## Your first pull request

1. Fork the repository and create a branch from `main`. For a large change, open an issue first so we can agree on the behavior.
2. Read the [development rules](AGENTS.md). Use an isolated development home and the fake provider. The [Mac demo](README.md#try-the-demo) is a good place to explore the app.
3. Make one focused change. Add a test that shows the behavior and run the relevant checks. Include screenshots from the demo for visible changes.
4. Open a pull request against `main`. Explain the user impact, how you tested it and what you could not verify.

GitHub Actions are off. The maintainer runs `bash scripts/check.sh` locally
on the commit being integrated. Preview the selection with `bash scripts/check.sh --plan`.
It includes branch changes since the common ancestor with local `main`, staged and
unstaged edits, and untracked files. Use `--base REF` to compare against another
branch or commit. SwiftUI-only work in ForgeUI runs ForgeKit tests and compiles
the package for the iOS simulator. Public entry points build both apps, reusing
the phone framework when available. Neither path runs unrelated Rust tests. Shared inputs, unknown
paths and empty comparisons fall back to the full suite. Use `--full` to force it.

Only @formstep can merge into `main`.

Keep personal data, credentials and private project files out of issues,
commits and screenshots. See the [license](LICENSE) before contributing.
