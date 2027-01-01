# 38. Bots make the changes; you ask, see, answer and stop

Archive note (card #255): the terminal drawings named below are preserved at commit `5316268a`.
List them with `git ls-tree 5316268a:docs/design/read-only`. The decision's text is unchanged.

Date: 2026-12-23 · Status: the principle is Onur's, in his words below (2026-12-23); this text of it
waits for his yes. For the board it's built, from `feat/bots-change-you-ask` (in `main` on Onur's
Mac since 2026-12-23, by his yes to merging it): bots' `move_card` and `edit_card`, the prompt at
the foot of every screen, and the board without its changing keys. The rest is still to do, in the order under "Order of work"; the points
under "To settle" are open, and two of them say how the board was built meanwhile.

## Context

Onur, 2026-12-23, first in a round of questions about simplifying Forge and then looking at the
board's footer (`</> move · a add card · e edit · @ assign · c comment`): "There should not be
need for me to edit, move etc. Comment is good. Our goal is to make forge autonomous. […] Less input
from humans, more bots work is what we want to achieve. Any changes should be done through chatting
and we should make it available from any screen, so we can easily ask bots to e.g. move cards and
do changes." He asked for it to be written down "so bots or we don't forget this principle".

Forge today gives a person a key, a form or a slash command for most changes: moving and editing
cards, making bots and channels, installing, connecting, automating. Each one is a thing to learn,
turns a screen from a view into a tool, and is a job a person does that a bot could. ADR 27 put the
machinery behind one key. ADR 29 (proposed) gave bots the board but kept the person's keys behind
`v`. This goes further and says why.

## Decision

**The principle.** Forge is built so that bots do the work, and so that less of it needs a person
as Forge grows. A person asks, sees how it's going, answers when a bot needs their yes, and stops
what should stop. Everything else is a bot's job.

**The rule for whoever builds Forge, person or bot.** When something in the factory or the work
has to change, a bot changes it because it was asked in chat or because its work calls for it. Don't
add a key, a form or a slash command that makes the change. Add the bot's way to do it and a screen
that shows the result. Where a person's hand is really needed, the spec or an ADR says why.

**What stays the person's own, by key:**

- writing to a bot, from any screen;
- answering an ask;
- the stops: an automation's on/off, pause all, cancelling a run;
- a comment on a card;
- typing a secret's value, which no bot may see;
- this Mac's display.

Files stay theirs to edit in their own editor, outside Forge.

**The screens show; they don't change.** No key on the board moves, adds, edits or assigns a card.
The slash commands that configure (`/new-bot`, `/edit-bot`, `/instructions`, `/install`,
`/connect`, `/automate`, `/schedule`, `/workflow`, `/new-channel`, `/add-bot`, `/remove-bot`,
`/link-project`, `/new-card`, `/move`, `/assign`) and their forms go.

**One command is an exception: `/new-project`** (Onur, 2026-12-30: "Command and lead"). It asks a bot
and changes nothing: it sends what you want to the lead in the factory's chat, as a message you typed.
The lead proposes the project, and your yes makes it (ADR 50). It's there so that you find it. That
the lead can propose a project is nowhere to be seen, and the list of commands is where you look for
what Forge can do. The sidebar's `+ new project` (Onur, 2026-12-30) is that command without words: it
puts `/new-project ` in the prompt of the factory's chat, and sends nothing.

**`/new-bot` is the same exception** (Onur, 2026-12-30: "same with + bot"), and for the same reason. It
no longer opens a form: it asks the lead for a bot, and your yes to what the lead proposes makes it
(ADR 51). The terminal's sidebar has no `+ new bot` (Onur, 2026-12-31): the Mac app takes the terminal's
place, and has it.

**Deleting a project is yours by hand** (Onur, 2026-12-30: "it should be like one easy shortcut. And
confirmation"). It's a real exception: the Mac app and `forge project delete` make the change themselves,
and no bot can make or propose it. It's quick, it's rare, and nothing brings the project back, so it isn't
for a bot to do on what it read in your words (ADR 71). **Deleting a bot is the same exception**
(Onur, 2026-12-30, card #267): the Mac app and `forge bot delete` ask you first, then erase its
memories and remove its folder. No bot makes or proposes that deletion either.

**A prompt under every page.** Any screen takes a message. It goes to the bot it names, in that
bot's own chat, with what's picked on the page attached. The page shows one muted line and changes
when the work lands. The mockups are in
[docs/design/read-only](../../../docs/design/read-only/).

**Who changes what.** A bot may change its own area: its instructions, skills and memory. lead does
the rest.

**Asking a bot doesn't widen what bots may do.** This moves who types a change, not who allows it.

- Made at once, with a notice where it happened: channels and their members, cards, memory, a bot's
  own instructions and skills. Not a card's move into Ready or Done, which starts work (the first
  point to settle).
- Waits for the person's yes, with the change shown whole: automations, workflows, permissions, MCP
  servers and other connections. A run that read outside content can't propose any of these.
- What starts a bot, spends, reaches outside this Mac or changes what bots may do needs the
  person's word as it does today: their own message asking for it, or their yes to an ask.

## Consequences

- **Nothing goes before a bot can do it.** A key or command is removed only once asking a bot does
  the same thing from the same screen. The board was first: once a bot could move, assign and edit
  a card (`move_card`, `edit_card`, spec §10.1), its `<`/`>`, `a`, `e` and `@` went, with
  `/new-card`, `/move` and `/assign`. `forge card` in a shell still does all of it.
- Bots have tools to move, assign and edit cards, and still need them to make channels and to
  change members. That is
  code that decides what bots may do: it gets a test for every case it refuses and Onur's review,
  and isn't auto-merged (AGENTS.md).
- ADR 29 is taken further: its keys don't move behind `v`, they go, and so do `/move` and
  `/assign`. Its questions about Ready and Done are still open, below, and so is its archive key.
- Spec §6.4, §7.5, §9.3, §10.1, §17.2 and §17.3 change. `PRODUCT.md` says the principle for whoever
  designs a screen.
- A person who knows Forge's keys loses the quick way to move a card. That's the price, and the
  prompt under the page is what's given for it: one sentence from where they are.

## Order of work

1. Mockups of the read-only screens and the prompt (drawn, [docs/design/read-only](../../../docs/design/read-only/)).
2. The spec, with this ADR.
3. Bots' tools for the changes a person makes by key today (built for cards).
4. The prompt under every page (built: the board, files, runs and settings, and the chat's own is
   the same one).
5. The keys, commands and forms go, each after its bot's way works (gone from the board).

## To settle

1. **Ready and Done.** A card coming into Ready starts a bot, and only the person or lead acting on
   their request may put it there (spec §9.3). A card coming into Done starts the cards that waited
   for it (§10.1). When Onur writes "move #63 to ready" under the board, lead acts on his message,
   which fits that rule. May a bot move a card into either when Onur didn't ask? ADR 29 asked the
   same of Done. *Recommended:* no, a bot's request to start a card waits in **◆ waiting**.
   *Built as:* a bot starts work only in a run Onur's own typed message started, by its
   `ready_card` rule, and the starter's lead asks each time; unasked, the move is refused and the
   bot is told to say so in its reply. Nothing waits in **◆ waiting** for an unasked start yet.
2. Where a bot's instructions, permissions and memory are read, now that no form edits them.
3. The `runs` screen becoming `factory`, and the Git screen, are drawn with the same mockups but
   are their own decisions. *Settled for `factory`:* Onur asked for it in the place of `runs` on
   2026-12-24, and it's built. The Git screen is still open.
4. **Who gets a message that names no bot.** The mockups send it to lead. Onur hasn't said.
   *Built as:* lead, in lead's chat; a factory without a lead refuses it and keeps the text.
5. **Archiving.** ADR 29 records Onur asking for a key that takes a card in Done off the board.
   Does that key stay with the stops and the comment, or is archiving something you ask a bot for?
