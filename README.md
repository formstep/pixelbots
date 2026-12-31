# Forge

A team of AI bots for your code, in your terminal.

## Getting started

You need a Mac, [Rust](https://rustup.rs), Apple's command line tools (`xcode-select --install`),
and a signed-in CLI. Forge defaults to [Claude Code](https://code.claude.com).
For Codex, put `codex` on your login PATH and sign in with ChatGPT using `codex login`.
The dogfood build uses isolated dynamic tools in Codex CLI 0.180.0.

After setting up a factory, send one of these messages in the terminal or iPhone chat.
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

### 2. Open it in your project

```sh
cd ~/code/shop
forge
```

The first time, Forge asks which code the bots work on, and where your *factory* goes: the folder
that says who your bots are and what they may do. Both are filled in already, so press `⏎` twice.

### 3. Say what you want

Your factory starts with one bot, `lead`, which plans the work. Forge asks if `lead` may read your code;
it's under `waiting`. Then `lead` asks what you want help with and proposes the first bots. Nothing is made
until you say yes.

### 4. Ask for something

Just write, and `lead` answers. Or name the bot you want, and press `⏎` again when Forge asks if it should start:

```text
@developer how do I run the tests here? Run them and tell me what fails.
```

When a bot wants to do something you haven't allowed, it waits, and the top of the screen says
`◆ 1 waiting`. Press `1` to allow it once, `2` to allow it for this run, or `n` to refuse.

Write `stop` to end every run in the chat you're in, or `@developer stop` to end only
developer's.

`/` lists every command, and `/help` explains the keys. You can close the window at any time: the
bots keep working.

## Next steps

- [User guide](docs/guide/README.md): bots, asks, the board, routines and connections.
- [Upgrading, going back and removing Forge](docs/guide/installing.md)
- [When something goes wrong](docs/guide/trouble.md)
- [Where it stands](docs/guide/README.md#where-it-stands): what 0.x is for, and what's missing.
- [Working on Forge](AGENTS.md)
