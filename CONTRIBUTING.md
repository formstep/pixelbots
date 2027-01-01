# Contributing to Pixelbots

To report a bug or suggest a feature, [open an issue](https://github.com/formstep/pixelbots/issues/new/choose).
For a suspected vulnerability, [report it privately](SECURITY.md).

## Your first pull request

1. Fork the repository and create a branch from `main`. For a large change, open an issue first so we can agree on the behavior.
2. Read the [development rules](AGENTS.md). Use an isolated development home and the fake provider. The [Mac demo](README.md#try-the-demo) is a good place to explore the app.
3. Make one focused change. Add a test that shows the behavior and run the relevant checks. Include screenshots from the demo for visible changes.
4. Open a pull request against `main`. Explain the user impact, how you tested it and what you could not verify.

GitHub Actions are off. The maintainer runs `bash scripts/check.sh` locally
on the commit being integrated. Only @formstep can merge into `main`.

Keep personal data, credentials and private project files out of issues,
commits and screenshots. See the [license](LICENSE) before contributing.
