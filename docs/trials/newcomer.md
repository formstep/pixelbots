# Newcomer trial

Does Pixelbots work for someone who has never heard of a software factory? An agent plays that
person on a release build and writes down every moment of confusion. It runs at the end of
each milestone, as part of the observer pass ([observer.md](observer.md)), with the same person
and protocol each time, so runs can be compared.

## The person

- Knows how to code a little and has used ChatGPT or Claude in a browser.
- Has never used Claude Code, bots, a Kanban board for AI, or the word "factory" this way.
- Wants one thing done: "a small website for my bakery with the menu and opening hours".
- Reads only what Pixelbots shows: the Mac app, `--help`, error messages. Not docs/spec.md, not the
  code. If they would give up, that's a finding; the operator then reads the docs to get unstuck
  and notes which page it took.

## The setup

- A new numbered folder for each run, `.dogfood/newcomer<N>/`, holding a
  release build of the milestone in `bin/` (`cargo build --release --bins`, copied there), an
  empty `bakery/` (`git init` only) and its own `FORGE_HOME` (`home/`). Not
  `.dogfood/bin/`: that's the build the dogfood factory runs, upgraded only by hand. Never
  Onur's installed Pixelbots.
- Real Claude Code (approved 2026-12-15), within the dogfood factory's shared cap of 3M tokens a
  day.
- Start from nothing: the Mac app on that separate `FORGE_HOME`, with no factory registered.

## What to write down (in `newcomer<N>/LOG.md`, one line each, with the time)

- **Stuck:** the person didn't know what to do next. What did the screen say?
- **Word:** a word they wouldn't know (factory, run, ask, card, worktree, snapshot…).
- **Surprise:** Pixelbots did something they didn't expect, or nothing when they expected something.
- **Wait:** how long until something visibly useful happened.
- **Win:** the moment it clicked.
- **Rescue:** the operator had to step outside the person to get them unstuck, and how.

The log starts with the milestone, the commit the build was made from, and the time; it ends
with the time to a working site and the number of rescues, to compare with earlier runs.

## Done when

- The bakery site exists and the person could have got there alone, or
- the log names the first place they couldn't, and that place is a card on forge-dev's board.

Every Stuck, Surprise and Rescue becomes a line in [PROGRESS.md](../PROGRESS.md)'s
"Follow-ups found along the way" (as "From the newcomer trial (M<n>)"), or a card on
forge-dev's board when a bot can take it.

## Runs so far

- `newcomer/` (2026-12-15): the baseline; three rescues. Its findings were fixed or are in
  PROGRESS.md.
- `newcomer2/` (2026-12-15, main 5d37617, after trial 1's fixes): first launch to a reviewed
  working site with no rescues.

M6's bar is "a new user goes from `forge` to a working team with a glossary in under 20
minutes" (spec §19): from M6 on, the trial checks it.
