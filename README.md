# Forge

A team of AI bots for your code, in your terminal.

## Getting started

You need a Mac, [Rust](https://rustup.rs), Apple's command line tools (`xcode-select --install`),
and [Claude Code](https://code.claude.com) signed in: run `claude` once if you haven't. The bots run
on your Claude subscription.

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

### 3. Pick your bots

Forge asks if it may look at your project and what you'd like help with, then suggests bots that
fit. `space` ticks one, `p` shows what it may do, and `⏎` adds the ones you ticked.

### 4. Ask for something

Just write, and the lead answers: the bot that plans the work, called Travis. Or name the bot you
want, and press `⏎` again when Forge asks if it should start:

```text
@developer how do I run the tests here? Run them and tell me what fails.
```

When a bot wants to do something you haven't allowed, it waits, and the top of the screen says
`◆ 1 waiting`. Press `1` to allow it once, `2` to allow it for this run, or `n` to refuse.

Write `stop` to end every run in the channel you're in, or `@developer stop` to end only
developer's.

`/` lists every command, and `/help` explains the keys. You can close the window at any time: the
bots keep working.

## Next steps

- [User guide](docs/guide/README.md): bots, asks, the board, routines and connections.
- [Upgrading, going back and removing Forge](docs/guide/installing.md)
- [When something goes wrong](docs/guide/trouble.md)
- [Where it stands](docs/guide/README.md#where-it-stands): what 0.x is for, and what's missing.
- [Working on Forge](AGENTS.md)
