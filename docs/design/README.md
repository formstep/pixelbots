# TUI design mockups

Static HTML mockups of the Forge TUI, one file per screen (open in a browser; 1280×800). They
come from the design canvas made with Onur on claude.ai and show the intended look: one
monospace size, two weights, one accent (`#D9A55B`), green and coral for status only.
The spec (§17) decides behavior where a mockup differs; screens arrive with their milestones.

| Group | Screen | File |
|---|---|---|
| Core screens | Board | [Board.html](Board.html) |
| Core screens | Files › glossary | [Files.html](Files.html) |
| Core screens | Git | [Git.html](Git.html) |
| Core screens | Chat: #all | [Main.html](Main.html) |
| Core screens | Runs | [Runs.html](Runs.html) |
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

What Onur decided on 2026-12-23, drawn before the spec says it: Forge's screens show, and bots
change things when asked. He keeps the stops (an automation's on/off, pause all, cancel), secrets
and his answers. `factory` takes the place of `runs`, and a prompt stands under every page. These
are drawn on the TUI's own grid of cells by [read-only/draw.py](read-only/draw.py)
(`python3 docs/design/read-only/draw.py docs/design/read-only`), so nothing in them is anything a
terminal can't show. The screens above still show what's built.

| Screen | File |
|---|---|
| Factory: bots, automations with their firings, connections, usage | [Factory.html](read-only/Factory.html) |
| Factory › usage: what it cost, by bot, by what started it, by card | [FactoryUsage.html](read-only/FactoryUsage.html) |
| The prompt under a page, while you write to a bot | [FactoryPrompt.html](read-only/FactoryPrompt.html) |
| The page after you asked: one line, and the bot is working | [FactorySent.html](read-only/FactorySent.html) |
| Factory at 80×24 | [FactorySmall.html](read-only/FactorySmall.html) |
| Waiting: a bot proposes an automation, with its file | [Proposal.html](read-only/Proposal.html) |
| Board, with nothing to edit | [Board.html](read-only/Board.html) |
| Settings: this Mac, the default project, secrets | [Settings.html](read-only/Settings.html) |

What the drawings decide beyond his answers, each open to a no:

- A message written under a page with no `@` goes to lead.
- What's picked on the page rides along as one muted line, `from factory · review-on-commit`.
- The board has no key that changes a card: no add, move, edit, assign or comment.
- A firing that failed or read outside content says so on its line; nothing else of a run shows
  until `v`.
- Connections (MCP servers) are a part of `factory`; Settings keeps only the secrets they need.
- `on = "mail"` in the proposal isn't a trigger the spec has yet (§9.1).
- On a page a letter is a key, so `tab` hands the keys to the prompt (`@`, `/` and `!` start one
  too), and pause all is `^p`, not a bare letter.
- What's picked rides along even when the message is about something else, as in
  FactoryPrompt.html: the bot is told where you were, not what you meant.
- Waiting has no prompt of its own: an ask has the keys there.
- One `details` switch for every screen, where ADR 27 keeps one per screen.
- Tokens show without `v` on the board's strip and on an automation, where ADR 27 folds them:
  cost leads now.
- The default project is still switched by `⏎` in Settings, though it isn't among the keys he
  kept.

Not drawn, and still open:

- Where a bot's instructions, permissions, skills and memory are read, now that its page has
  nothing to edit.
- What gives way at 80×24. FactorySmall.html fits with 6 bots and no blank rows; the starter team
  is 8 (spec §5.1), and `this week`, `v` and `^p` are left out there without a word.

[channels.md](channels.md) proposes what channels should become (purpose, inbox, a tool limit,
rituals); it's a written proposal, not a mockup.
