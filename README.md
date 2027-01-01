# Pixelbots

A team of AI bots for your code, in a Mac app.

## Getting started

You need a Mac, [Rust](https://rustup.rs), Apple's command line tools (`xcode-select --install`),
and a signed-in CLI. Pixelbots defaults to [Claude Code](https://code.claude.com).
For Codex, put `codex` on your login PATH and sign in with ChatGPT using `codex login`.
The dogfood build uses isolated dynamic tools in Codex CLI 0.180.0.

### 1. Install

From a checkout of this repository:

```sh
scripts/install.sh
export PATH="$HOME/.local/bin:$PATH"      # put this line in your ~/.zprofile too
forge doctor
```

The first build takes a few minutes. `forge doctor` checks your setup and tells you what to fix.
Pixelbots' background service then starts when you log in.

Build the Mac app (macOS 27, Xcode and `xcodegen` are needed):

```sh
bash apps/mac/scripts/build.sh
open apps/mac/build/Forge.app
```

### 2. Make your factory

On the first page, choose the code the bots work on and the folder for the factory's definitions.
Then make the factory.

The `forge` command remains available in Terminal. Without a command it explains how to open the
Mac app and lists the commands; `forge --help` has their options. CLI output honors `NO_COLOR`.

### 3. Say what you want

Your factory starts with one bot, `lead`, which plans the work. Pixelbots asks if it may read your
code. Read the questions above Chat's prompt. The lead then asks what you want help with and
proposes the first bots. Nothing is made until you say yes.

### 4. Ask for something

Just write, and `lead` answers. Or name the bot you want; the line over the prompt says whom your
message starts:

```text
@backend-developer how do I run the tests here? Run them and tell me what fails.
```

When a bot wants to do something you haven't allowed, it waits. Read its question above Chat's
prompt and allow it once, choose another scope from its menu, or refuse it.

Write `stop` to end every run in the chat you're in, or `@backend-developer stop` to end only
backend-developer's. `/` lists the app's commands. Closing the window doesn't stop the bots.

## Choosing a model

Send these in the Mac or iPhone app's chat, or use `forge say ':model'` from the command line.
Quote the other messages the same way.

| Chat message | Effect |
| --- | --- |
| `:model` | Show the factory's selection on this Mac. |
| `:model codex gpt-6.1-sol` | Use GPT-6.1 Sol through Codex. |
| `:model claude sonnet` | Use Sonnet through Claude Code. |
| `:model default` | Restore the factory and bot settings for Claude Code. |

The selection persists across restarts and applies to every bot on its next run or resume.
Running sessions keep their model. Switching starts no bot. After switching to Codex,
use `forge run resume NUMBER` for each run paused at Claude's usage limit.
The Claude usage meter still reports Claude's limits.

## Next steps

- [User guide](docs/guide/README.md) covers bots, asks, the board, routines and connections.
- [Upgrading, going back and removing Pixelbots](docs/guide/installing.md) covers installation changes.
- [When something goes wrong](docs/guide/trouble.md) explains recovery.
- [Where it stands](docs/guide/README.md#where-it-stands) describes 0.x and what's missing.
- [Working on Pixelbots](AGENTS.md) is for contributors.
