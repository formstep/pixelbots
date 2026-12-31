# Product

What Pixelbots is and who it's for, for whoever designs its screens. Until 2026-12-31 it was called
Forge, and its commands, code and files still are until card #300 renames them; what people read
says Pixelbots, and where its bots work is a factory. A draft from the spec
([docs/spec.md](docs/spec.md) §1, §2 and §17),
[ADR 27](forge/knowledge/adr/0027-every-page-shows-the-work-and-folds-the-machinery.md) and
[ADR 38](forge/knowledge/adr/0038-bots-make-the-changes-and-you-ask-see-answer-and-stop.md); where
they differ, the spec decides. How it looks is in [DESIGN.md](DESIGN.md).

## Positioning

**Pixelbots is a Mac app where a team of AI bots builds, tests, reviews and repairs your software.**
An iPhone app goes with it, and the terminal's screens go once the Mac app does all they do
([ADR 69](forge/knowledge/adr/0069-the-mac-app-takes-the-terminal-screens-place.md)). You talk to the team in a chat. The bots have the tools a team has: a board, files, routines and
projects they work on together. You follow what happens and step in where they need your yes.

## Where it's going

**Pixelbots is meant to run on its own: less input from people, more work by bots.** Every change to
the product is judged by that. A person asks, sees how it's going, answers when a bot needs their
yes, and stops what should stop. Everything else is a bot's job, and a change to the factory or
the work is made by a bot that was asked in chat, from whatever screen the person is on (ADR 38).

So a screen shows; it doesn't edit. What stays a person's own key is short: writing to a bot,
answering an ask, the stops (a routine's on/off, pause all, cancel a run), a comment on a
card, a secret's value, and this Mac's display.

This is where Pixelbots is going, not all of what's built. The board is there: no key moves, adds,
edits or assigns a card, and you ask a bot for it in the prompt at the foot of the screen. A
project is still made and changed in the shell, and bots, their instructions and permissions still
have their commands and forms; each stays until asking a bot does the same.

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

Every screen is in impeccable's **Operate** mode: the person completes a task.

- **The sidebar** has every place: what waits, the factory, the projects, the bots. It says which project asks you.
  In a narrow terminal it's hidden until you ask for it.
- **Waiting** has everything that waits on you: one ask open and whole, and a row for each of the others. You
  answer there.
- **A project** has its cards in columns, its chat, its files and what it's about.
- **A bot** shows what it works on in every project, and how it's set up.
- **The factory** has a chat, where the lead answers what belongs to no project; its activity; what was used; the
  knowledge all projects share; and the settings.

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
4. **One glance, one answer.** The eye lands first on what needs the person, and the next key is
   in the footer.
5. **Same thing, same look.** A status, a bot, a card number and a command look alike on every
   screen, with the same space around them.
6. **Nothing is lost without a word.** What doesn't fit says so, or a key the footer shows
   reaches it.

## Accessibility

Every status has a glyph and a word, never color alone, and `NO_COLOR` is honored. The keyboard
does everything; the mouse does the harmless part of it: it goes to things, scrolls and
copies, and answers or starts nothing. Every screen works at 80×24, and
the layout holds from 60×20 up. Only what is moving is animated.
