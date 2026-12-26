# 57. What a second provider must prove before a bot runs in it

Date: 2026-12-26 · Status: proposed (card #177, whose work Onur accepted on 2026-12-25)

The conditions below are read off what Forge holds Claude Code to today, in the code and ADRs 6 and 56. The
end review's `providers.md` has nine of its own, which weren't at hand when this was written: compare the two
before this is accepted.

## Context

Bots run in Claude Code (ADR 6). A second provider, such as Codex, should be possible later without being built
for now. ADR 6 said that a run is driven "through one interface" and doesn't know what runs it. There is no such
interface: the run's driver calls Claude Code's module.

What limits a bot is Forge's tools, and that it has no others. That holds only as far as the program it runs in
can be closed, and can be seen to be.

## Decision

1. **What's special to Claude Code stands in `forged`'s `runs/claude.rs`:** where it is, how its sessions start,
   what one says it has, its names for tools, its config file and its events. What it says of your limits is in
   `limits/`.
2. **There's no trait, setting or column for providers.** With one provider they would be guesses about the
   second. Whoever adds it makes them from two that work.
3. **Before a bot runs in another provider, each of these is shown,** with its real program by hand and with a
   stand-in in the tests, a test for every refusal:
   - **Only Forge's tools.** Its own can all be switched off: commands, files, web, other agents.
   - **Nothing of yours or a project's.** It starts without your settings, hooks, plugins, instruction files and
     MCP servers, also when a bot wrote some in the project.
   - **It says what it has** before its first call, so that Forge can check it. A list that's missing or can't
     be read stops the session.
   - **It asks nobody and allows nothing by itself.** Every call reaches forged through the session's own token,
     which is never on a command line.
   - **Your subscription, by its own login.** Forge never reads its credentials, and can see that no API key is
     used.
   - **A call waits as long as you do.** It has no time limit Forge can't lift, and the model doesn't go on
     without the result.
   - **It ends when Forge says,** with all it started, also when forged is killed.
   - **It goes on after it was cut off,** from the same conversation, and takes no lost result for a good one.
   - **It says what it does as it does it:** its words, its calls and which message made each, the tokens they
     used, and a limit that was reached apart from a failure. Budgets and waiting depend on these.

## Consequences

- One condition that can't be shown is enough: bots don't run in that provider.
- A second provider is a decision of its own, with an ADR that says how each condition was shown and in which
  version. Its launch code is code that limits bots (spec §22.2).
- Words you see, such as "Claude Code can't be started", still name Claude Code where they're said.
