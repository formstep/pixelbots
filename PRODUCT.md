# Product

This file explains Pixelbots for whoever designs its screens. It follows the spec
([docs/spec.md](docs/spec.md) §1, §2 and §17),
[ADR 63](forge/knowledge/adr/0063-only-a-runs-steps-fold.md) and
[ADR 38](forge/knowledge/adr/0038-bots-make-the-changes-and-you-ask-see-answer-and-stop.md); where
they differ, the spec decides. How it looks is in [DESIGN.md](DESIGN.md).

## Positioning

**Pixelbots is a Mac app where a team of AI bots builds, tests, reviews and repairs your software.**
An iPhone app goes with it; `forge` keeps the command-line tools
([ADR 69](forge/knowledge/adr/0069-the-mac-app-takes-the-terminal-screens-place.md)). You talk to the team in a chat. The bots have the tools a team has: a board, files, routines and
projects they work on together. You follow what happens and step in where they need your yes.

## Where it's going

**Pixelbots is meant to run on its own: less input from people, more work by bots.** Every change to
the product is judged by that. A person asks, sees how it's going, answers when a bot needs their
yes, and stops what should stop. Everything else is a bot's job, and a change to the factory or
the work normally goes through chat (ADR 38). Talk controls return to Chat with the relevant
words begun and send nothing.

The spec names the controls reserved to the person: messages and comments, answers, stops,
routine switches, pause and resume, secret values, display settings, and confirmed project or
bot deletion. A bot cannot perform those deletions.

This is a direction, not a claim that all authority is built or active. ADR 72 remains inactive
until separately authorized. The board has no controls to move, add, edit or assign cards;
ask a bot in Chat. A project is made or changed through supported commands or an accepted bot
proposal. Other commands and forms remain until asking a bot does the same.

## Users

One person on one Mac, who owns what the bots work on. They may never have opened a terminal or read
code, so a word on a screen is one they'd use themselves. They have other work: they look in on Pixelbots
rather than sit in it. They come to it for one of four things:

- **To ask for something**, in a sentence, from any screen, and get on with their day.
- **To see how it's going:** who works on what, what's done, what failed.
- **To answer.** A bot wants to run a command, start work or change a shared file, and waits for
  them.
- **To look at what came of it:** how it was, how it is now, and what the bot tried.

Job to be done: "Let the bots do the work, show me how it's going at a glance, and ask me when it
matters, with all I need to decide."

## What each screen is for

The chosen layout is [the simpler apps](docs/design/simple/README.md).

- **The sidebar** has the lead, bots and projects. The lead's count says what needs you.
- **Chat** is where you ask and answer: questions stand above the lead's prompt.
- **A project** shows Now, Done, Next and Files, with its bots and what it's about.
- **A bot** shows Now and its timeline across projects.
- **Settings** holds knowledge, services, permissions, memory, routines and usage; the factory's menu opens it.

## Personality

Calm, plain, exact. Pixelbots reads like a colleague who says what happened in one sentence and has the
details ready when asked. It never cheers, never alarms without a reason, and never makes the
person read machinery to find the work.

## Anti-references

- **A log viewer.** Tool calls, ids, event types and token counts down the page. A run's
  steps are there when asked for, and folded otherwise.
- **A control room.** Panels on every side, meters, borders around everything, color for its own
  sake.
- **A chatbot in a terminal.** Raw `**bold**` and code fences, a wall of text, no difference between
  what a bot says, what it did and what Pixelbots says.
- **A prompt you learn to wave through.** An approval that looks the same whatever it asks, or that
  hides a part of it.

## Design principles

1. **A bot's job before a person's key.** Before a screen gets a key, a form or a command that
   changes something, ask whether a bot can make that change when asked. It nearly always can, and
   then the screen needs only to show the result. What a person must do themselves is on the short
   list above.
2. **The work first, and no machinery beside it.** A screen says in words who is doing what, always,
   and leaves the rest out. Only the steps of a run fold, in a chat and on a card, and with them
   a card's history. What went wrong never does.
3. **An approval is the most careful thing on screen.** The exact command, where it runs and what
   each answer keeps, whole. What a bot says never passes for what Pixelbots says or what you said, with
   color or without.
4. **One glance, one answer.** The eye lands first on what needs the person. The next action is
   clear where it is needed.
5. **Same thing, same look.** A status, a bot, a card number and a command look alike on every
   screen, with the same space around them.
6. **Nothing is lost without a word.** What doesn't fit says so and has a clear way to reach it.

## Accessibility

Every status has a glyph and a word, never color alone. The Mac app supports keyboard and
pointer controls without changing what an answer authorizes. Only what is moving is animated.
