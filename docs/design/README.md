# TUI design mockups

Static HTML mockups of the Forge TUI, one file per screen (open in a browser; 1280×800). They
come from the design canvas made with Onur on claude.ai and show the intended look: one
monospace size, two weights, one accent (`#D9A55B`), green and coral for status only.
The spec (§17) decides behavior where a mockup differs; screens arrive with their milestones.
What they call an automation is a routine now
([ADR 40](../../forge/knowledge/adr/0040-automations-are-called-routines.md)).

[QaChat.html](QaChat.html) and [Setup.html](Setup.html) are records: chats with single bots and
setup interviews are over
([ADR 51](../../forge/knowledge/adr/0051-travis-proposes-bots-and-chats-with-single-bots-go.md)).

| Group | Screen | File |
|---|---|---|
| Core screens | Board | [Board.html](Board.html) |
| Core screens | Files › glossary | [Files.html](Files.html) |
| Core screens | Git | [Git.html](Git.html) |
| Core screens | Chat: #all | [Main.html](Main.html) |
| Core screens | Runs, a page `factory` opens | [Runs.html](Runs.html) |
| Core screens | Waiting for you | [Waiting.html](Waiting.html) |
| Bots and tools | Mail, with shell | [Mail.html](Mail.html) |
| Bots and tools | Command palette | [Palette.html](Palette.html) |
| Bots and tools | Bot chat: qa | [QaChat.html](QaChat.html) |
| Bots and tools | Bot config: qa | [QaConfig.html](QaConfig.html) |
| Automation and self-healing | Automations | [Automations.html](Automations.html) |
| Automation and self-healing | #incidents: heal-incident | [Incidents.html](Incidents.html) |
| Automation and self-healing | #retro: bots improve | [Retro.html](Retro.html) |
| First launch | First launch: suggested team | [Launch.html](Launch.html) |
| First launch | Setup: one question at a time | [Setup.html](Setup.html) |

## Proposed: read-only Forge

What Onur decided on 2026-12-23
([ADR 38](../../forge/knowledge/adr/0038-bots-make-the-changes-and-you-ask-see-answer-and-stop.md)),
drawn before the spec says it: Forge's screens show, and bots change things when asked. He keeps
the stops (an automation's on/off, pause all, cancel), a comment on a card, secrets and his
answers. `factory` takes the place of `runs`, and a prompt stands under every page. These
are drawn on the TUI's own grid of cells by [read-only/draw.py](read-only/draw.py)
(`python3 docs/design/read-only/draw.py docs/design/read-only`), so nothing in them is anything a
terminal can't show. The screens above still show what's built, but for Runs, whose place the
factory page has taken: its list of runs and its log are pages that one opens. Where the page
differs from its drawing: the list names each bot and automation in full, the runs and the log are
lines of it, and the line a message carries is `from factory` with no name, as the names there are
somebody else's words (spec §17.3).

Factory.html and FactorySmall.html are the page as it was laid out anew on 2026-12-24
([ADR 41](../../forge/knowledge/adr/0041-the-factory-page-says-what-goes-on.md)): what goes on, not
what there is. The other three drawings of `factory` still have the list from before beside what
they're about.

| Screen | File |
|---|---|
| Factory: what needs a look, what goes on, what's next and what got done | [Factory.html](read-only/Factory.html) |
| Factory › usage, before its tables by bot, by what started it and by card went ([The usage page](terminal-after-review-screens.md#the-usage-page) is how it looks now) | [FactoryUsage.html](read-only/FactoryUsage.html) |
| The prompt under a page, while you write to a bot | [FactoryPrompt.html](read-only/FactoryPrompt.html) |
| The page after you asked: one line, and the bot is working | [FactorySent.html](read-only/FactorySent.html) |
| Factory at 80×24 | [FactorySmall.html](read-only/FactorySmall.html) |
| Git: your changes, bots' work in their worktrees, pull requests, branches, and the diff of what's picked | [Git.html](read-only/Git.html) |
| Ask: a bot proposes an automation, with its file | [Proposal.html](read-only/Proposal.html) |
| Ask: a bot proposes a connection, as a change to a file | [AskConnect.html](read-only/AskConnect.html) |
| Ask: a bot wants to run a command | [AskCommand.html](read-only/AskCommand.html) |
| Ask: a bot asks a question | [AskQuestion.html](read-only/AskQuestion.html) |
| Board, with nothing to edit | [Board.html](read-only/Board.html) |
| Settings, before its lists of projects, routines and files went (spec §17.2 says what it has now) | [Settings.html](read-only/Settings.html) |

Every ask is one card, built the same way, with one blank row between its parts and inside the
panel's and the box's top and bottom:

- **The head:** `◆` and one bold sentence, who wants what.
- **The box:** what isn't Forge's, plain and whole. A new file is its lines, with no numbers and no
  `+`; a changed file is a diff. A command stands alone, then `in` and `why` in a column.
- **The facts:** what Forge says of it, a muted name in a column of 9 cells and its words beside it.
  A warning comes last, after `!`.
- **The answers:** each by its key. Only what's recommended is in the accent.

A card taller than the page leaves Waiting's list one row, the one picked, and `3 more`.

The Git screen has no commit history and no key that changes anything: bots commit, push and open
pull requests. It shows once Git is built, as before.

What the drawings decide beyond his answers, each open to a no. What they say of `v` and of one
`details` switch for every screen, [ADR 63](../../forge/knowledge/adr/0063-only-a-runs-steps-fold.md)
changed on 2026-12-30: only a run's steps fold, in a chat and on an open card.

- A message written under a page with no `@` goes to lead.
- What's picked on the page rides along as one muted line, `from factory · review-on-commit`.
- The board has no key that changes a card: no add, move, edit or assign. `c` still comments
  (Onur, 2026-12-23: "Comment is good").
- A firing that failed or read outside content says so on its line; nothing else of a run shows
  until `v`.
- Connections (MCP servers) are a part of `factory`; Settings keeps only the secrets they need.
- `on = "mail"` in the proposal isn't a trigger the spec has yet (§9.1).
- On a page a letter is a key, so `tab` hands the keys to the prompt (`@`, `/` and `!` start one
  too), and pause all is `p`.
- What's picked rides along even when the message is about something else, as in
  FactoryPrompt.html: the bot is told where you were, not what you meant.
- Waiting has no prompt of its own: an ask has the keys there.
- One `details` switch for every screen, where ADR 27 keeps one per screen.
- Tokens show without `v` on the board's strip and on an automation, where ADR 27 folds them:
  cost leads now.

Not drawn, and still open:

- Where a bot's instructions, permissions, skills and memory are read, now that its page has
  nothing to edit.

## A board's own columns

Each project's board names its columns, and each says which of the five it acts as
([ADR 39](../../forge/knowledge/adr/0039-each-board-names-its-own-columns.md)). Drawn with the parts
above by [board-columns/draw.py](board-columns/draw.py)
(`python3 docs/design/board-columns/draw.py docs/design/board-columns`); the cards are made up.

| Screen | File |
|---|---|
| Board with five columns of its own | [Board.html](board-columns/Board.html) |
| The same at 80×24 | [BoardSmall.html](board-columns/BoardSmall.html) |
| Ask: a bot proposes other columns, as a change to `boards.toml` | [AskColumns.html](board-columns/AskColumns.html) |

## Proposed: bots' memory

[memory.md](memory.md) has a bot's `memory` page with nothing to edit, the new text for the spec and
the order of building ([ADR 67](../../forge/knowledge/adr/0067-a-memory-belongs-to-its-project-and-bots-keep-it-up.md)).

## iOS

The mockups of Forge for iPhone are in [ios/](ios/README.md): one HTML page for each screen and
state over one stylesheet, drawn by `ios/render.sh` at an iPhone's size. They're `ios-designer`'s.
How the app looks is in [apps/ios/DESIGN.md](../../apps/ios/DESIGN.md); what it does, in
[docs/spec-ios.md](../spec-ios.md).

[channels.md](channels.md) proposed what channels should become, before they became projects
([projects.md](projects.md)); it's a record, not a mockup.
