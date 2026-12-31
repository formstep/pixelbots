# Using Forge

This guide is for you once you've followed the [README](../../README.md)'s "Getting started": you
have a factory, its main project with your code, and `forge` open. Read the pages in this order:

1. [Bots](bots.md): what your factory's folder holds, how to write a bot, how to ask it for
   work, and what a run may spend.
2. [Asks](asks.md): what a bot may do without you, how to answer when it asks, and how to undo
   a bot's git command.
3. [The board and routines](board-and-routines.md): cards that start bots, routines
   that start them without you typing, and workflows that take a card through steps.
4. [Connections](connections.md): projects, their folders, GitHub, MCP servers, secrets and the
   browser.
5. [Your iPhone, and a Forge on another Mac](phone.md): the relay, the app, pairing, and what may be
   done from there.
6. [Installing, upgrading and going back](installing.md): where Forge's programs live, what an
   upgrade does to your data, and how to undo one.
7. [When something goes wrong](trouble.md): `forge doctor`, the daemon, runs that wait, fail
   or were cut off, and where Forge keeps its data and logs.

Each page shows whole files and whole commands. Every `toml` example loads as the file its first
line names, and every `forge` command parses, or Forge's tests fail
(`crates/forge-core/tests/guide.rs`, `crates/forge/src/main.rs`).

## Where it stands

Forge is version 0.x: good for daily use by one person on their own Mac, and not finished. What the
bots read goes to Anthropic, the same as when you use Claude Code yourself.

Automated tests can't reach the real Keychain, or Forge coming back by itself after a crash, so
those were tried by hand on one Mac, as was starting when you log in. Some details may still change
before 1.0; [PROGRESS.md](../PROGRESS.md) says which.

Don't use it yet to run bots for other people, to install templates from people you don't know, or
to leave bots alone with something that matters. It stops while your Mac sleeps and catches up when
it wakes.

Still missing:

- **Opening and merging pull requests.** Forge follows yours and their checks. A workflow stops
  just before opening one.
- **Fixing production errors by itself**: noticing one, repairing it and watching the fix after it's
  deployed. That's where Forge is headed.
- **A signed app to download** that upgrades itself.
- **Removing a project or a factory** once you've added it.
- **Anything other than macOS.**

## Words used here

- **factory**: a Git folder with your bots, their skills and rules, routines and workflows.
  One Forge serves several.
- **project**: something your bots work on, with a chat and a board of its own and mostly a folder
  with code.
- **forged**: Forge's background service. `forge` (the TUI and the commands) talks to it.
- **run**: one bot doing one piece of work, from your message, a card or a routine.
- **ask**: a run waiting for your answer before it does something its rules don't allow.
- **Waiting**: the TUI's list of everything that waits on you, counted at the left or, in a narrow terminal, at the top
  (`forge approval list` shows its asks and interrupted runs).

The full spec is [docs/spec.md](../spec.md); it also describes what isn't built yet.
