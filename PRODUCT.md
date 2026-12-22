# Product

What Forge is and who it's for, for whoever designs its screens. A draft from the spec
([docs/spec.md](docs/spec.md) §1, §2 and §17) and
[ADR 27](forge-dev/knowledge/adr/0027-every-page-shows-the-work-and-folds-the-machinery.md); where
they differ, the spec decides. How it looks is in [DESIGN.md](DESIGN.md).

## Positioning

**Forge is a terminal app where a team of AI bots builds, tests, reviews and repairs your software.**
You talk to the team in a chat. The bots have the tools a team has: a board, files, automations and
channels where they work together. You follow what happens and step in where they need your yes.

## Users

One person on one Mac, who owns the software the bots work on. They're at home in a terminal, and
they have other work: they look in on Forge rather than sit in it. They come to it for one of three
things:

- **To ask for something**, in a sentence, and get on with their day.
- **To see how it's going:** who works on what, what's done, what failed.
- **To answer.** A bot wants to run a command, start work or change a shared file, and waits for
  them.

Job to be done: "Let the bots do the work, show me how it's going at a glance, and ask me when it
matters, with all I need to decide."

## What each screen is for

Every screen is in impeccable's **Operate** mode: the person completes a task.

- **Chat** is the control center: what was said, what the bots did, and an ask where it arose.
- **Waiting** is everything that waits on the person, on every screen as **◆ N waiting**.
- **Board, files, runs, settings** are views of the same work.

## Personality

Calm, plain, exact. Forge reads like a colleague who says what happened in one sentence and has the
details ready when asked. It never cheers, never alarms without a reason, and never makes the
person read machinery to find the work.

## Anti-references

- **A log viewer.** Tool calls, ids, event types and token counts down the page. They're there when
  asked for (`v`), and folded otherwise.
- **A control room.** Panels on every side, meters, borders around everything, color for its own
  sake.
- **A chatbot in a terminal.** Raw `**bold**` and code fences, a wall of text, no difference between
  what a bot says, what it did and what Forge says.
- **A prompt you learn to wave through.** An approval that looks the same whatever it asks, or that
  hides a part of it.

## Design principles

1. **The work first, the machinery behind one key.** A screen says in words who is doing what; `v`
   shows the rest. What went wrong never folds away.
2. **An approval is the most careful thing on screen.** The exact command, where it runs and what
   each answer keeps, whole. What a bot says never passes for what Forge says or what you said, with
   color or without.
3. **One glance, one answer.** The eye lands first on what needs the person, and the next key is
   in the footer.
4. **Same thing, same look.** A status, a bot, a card number and a command look alike on every
   screen, with the same space around them.
5. **Nothing is lost without a word.** What doesn't fit says so, or a key the footer shows
   reaches it.

## Accessibility

Every status has a glyph and a word, never color alone, and `NO_COLOR` is honored. The keyboard
does everything; the mouse does the harmless part of it: it goes to things, scrolls, copies and
resizes, and answers or starts nothing. Every screen works at 80×24, and
the layout holds from 60×20 up. Only what is moving is animated.
