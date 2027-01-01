# Forge

A team of AI bots for your code, in a Mac app.

## Getting started

You need a Mac, [Rust](https://rustup.rs), Apple's command line tools (`xcode-select --install`),
and a signed-in CLI. Forge defaults to [Claude Code](https://code.claude.com).
For Codex, put `codex` on your login PATH and sign in with ChatGPT using `codex login`.
The dogfood build uses isolated dynamic tools in Codex CLI 0.180.0.

After setting up a factory, send one of these messages in the Mac or iPhone app's chat.
From the command line use `forge say ':model'` or quote any command below the same way.

| Chat message | Effect |
| --- | --- |
| `:model` | Show the factory's selection on this Mac |
| `:model codex gpt-6.1-sol` | Use GPT-6.1 Sol through Codex |
| `:model claude sonnet` | Use Sonnet through Claude Code |
| `:model default` | Restore the factory and bot settings for Claude Code |

The selection persists across restarts and applies to every bot on its next run or resume.
Running sessions keep their model. Switching starts no bot. After switching to Codex,
use `forge run resume NUMBER` for each run paused at Claude's usage limit.
The Claude usage meter still reports Claude's limits.

### 1. Install

From a checkout of this repository:

```sh
scripts/install.sh
export PATH="$HOME/.local/bin:$PATH"      # put this line in your ~/.zprofile too
forge doctor
```

The first build takes a few minutes. `forge doctor` checks your setup and tells you what to fix.
From now on, Forge's background service starts when you log in.

Build the Mac app (macOS 27, Xcode and `xcodegen` are needed):

```sh
bash apps/mac/scripts/build.sh
open apps/mac/build/Forge.app
```

### 2. Make your factory

In the app's first page, choose the code the bots work on and where your *factory* goes: the folder
that says who your bots are and what they may do. Then make it.

The `forge` command remains available in Terminal. Without a command it explains how to open the
Mac app and lists the commands; `forge --help` has their options.

### 3. Say what you want

Your factory starts with one bot, `lead`, which plans the work. Forge asks if `lead` may read your code;
it's under `waiting`. Then `lead` asks what you want help with and proposes the first bots. Nothing is made
until you say yes.

### 4. Ask for something

Just write, and `lead` answers. Or name the bot you want; the line over the prompt says whom your message starts:

```text
@backend-developer how do I run the tests here? Run them and tell me what fails.
```

When a bot wants to do something you haven't allowed, it waits. Open Waiting in the sidebar to
read what it asks and allow it once, choose another scope from its menu, or refuse it.

Write `stop` to end every run in the chat you're in, or `@backend-developer stop` to end only
backend-developer's.

`/` lists the app's commands, with a sentence for each. You can close the window at any time: the
bots keep working.

## Next steps

- [User guide](docs/guide/README.md): bots, asks, the board, routines and connections.
- [Upgrading, going back and removing Forge](docs/guide/installing.md)
- [When something goes wrong](docs/guide/trouble.md)
- [Where it stands](docs/guide/README.md#where-it-stands): what 0.x is for, and what's missing.
- [Working on Forge](AGENTS.md)
