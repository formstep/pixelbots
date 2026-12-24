# 15. A bot's card starts in Ready only from your own request, by its own rule

Date: 2026-12-19 · Status: accepted for 0.x, may change (Onur, 2026-12-22, with `candidate/0.1`)

## Context

Spec §9.3 step 1: lead interviews you, writes the spec and "creates the cards
directly in **Ready**. The workflows inherit the authorization of your request … Apart from
lead's cards from your own request, only you can move a card to Ready, so bots
can't start workflows for each other." Until M5, no bot's card lands in Ready (§10.1), and a
bot's `create_card` makes a card in Backlog with nobody assigned.

A card in Ready starts work: its workflow, or a run of its bot (§10.1). So the spec's
exception lets one bot start work, and only on your behalf. It names no rule for it: a bot's
board actions are `create_card` and `comment` (§8.1, §4.2), and nothing says how forged knows
a bot is lead, or what "from your own request" is.

Three ways to know a bot may do it:

- **By its id**, `lead`. A factory's bots are yours, but an id is a name, not a
  permission: renaming a bot, or a team that calls its intake bot `pm`, would change what it
  may do without a rule saying so.
- **By a rule of its own** in `[permissions.board]`, as `create_card` and `comment` are, so
  it's written down, shown, asked about and ruled like every other action (§8.1).
- **Always ask**, with no rule.

## Decision

A rule of its own, and forged's own checks that no rule can loosen.

- A third board action, `ready_card`: `board = { create_card = "ask", ready_card = "ask" }`,
  in `[permissions.board]`, policies and grants like the other two. With no rule it's
  `never`, so a bot without one isn't offered the tool. Once this is accepted, the default
  team's lead gets `ready_card = "ask"`; until then no bot has it.
- Its own tool, `create_ready_card` (the card's fields and `assignee`, a bot of the factory),
  not a flag on `create_card`: a tool is offered by one action's rule, and `create_card` keeps
  refusing a column. Its ask says it starts work: the column, the assignee, and what it would
  start (the workflow for cards, or a run of its bot). An OK that keeps a rule keeps
  `ready_card`, never `create_card`.
- forged refuses it, whatever the rule, unless the run is your own request: a message you
  typed in chat started it (not shell output, not a bot's), its authorization is
  `you_confirmed`, it's interactive, and nothing came between, no automation, workflow run,
  other run or card. It also refuses it if the run is tainted (it read untrusted content):
  what it read could be what asks for the work. These are read from the stored run when it's
  decided and again in the transaction that writes it, so a run tainted while its ask waits
  makes nothing. Each refusal is told to the bot, says why, and has a test.
- A card that can't start (its bot isn't in the factory, its project isn't linked here, two
  workflows for cards) is refused before any ask. What it starts is worked out once
  (`board::Starter::starts`) for the ask and again as it's written; if that changed while the
  ask waited, nothing is written. The card and its start are one savepoint in the run's
  transaction: a start refused after the card is made takes the card back too.
- The card starts as one you moved into Ready does (`board::Starter`, in the same
  transaction). Its bot's run, or its workflow run, is in the asking run's chain: its root,
  one deeper, with your request's `you_confirmed`; so that run can't make a card in Ready in
  turn.
- Only you move a card into Ready or change what a card there is about; a bot's card that
  starts in Ready is the one exception, and only at its making.

## Consequences

- lead's intake can end in cards that start work, as §9.3 says, and only from a
  conversation you had with it; a bot another bot asked, an automation's run, a workflow's
  step, a run working on a card, a run your shell output started, or a run that read anything
  untrusted (a web page, shared output, a tainted bot's words) can't, but for the change of
  2026-12-24 below.
- A run that read an untainted bot's words (another bot's message in the channel, a note, a
  card a clean run wrote) isn't tainted, so those words could steer it into a card in Ready.
  With `ready_card = "ask"` you see every such card before it's made; with `always`, or an OK
  kept for the run or the Mac, you don't. One way to close it: `ready_card` always asks and
  an OK is never kept, as for a tainted run's widening (Onur's to say).
- A factory policy only caps `ready_card`: its `ask` alone opens nothing.
- `[permissions.board]` grows a key; an older Forge reading a bot.toml with `ready_card`
  refuses it (unknown keys are errors). The spec's §4.2 example and §8.1 table would name it.
- A bot can't name the workflow its card starts: with two workflows for cards, its card is
  refused, and you name one on a card yourself.
- What a card in Ready starts is decided once (`board::Starter`), for your moves and this.

## Changed on 2026-12-24: a card from outside goes into Ready by your yes

A factory may live off outside content. Birddog's bots find threads and pages, and each find is a
card a tainted run wrote. A run that reads such a card is tainted, and your message that names
one, as the prompt under the board does with the card you picked, has its run read it. So no bot
could move a find into Ready, whatever its rules, and since ADR 38 no key does. Asking for the
draft of a find took a terminal.

Onur, asked whether "a bot may put a find in Draft it when you ask, with your yes each time":
"Allow it".

- A run that would be your own request but for being tainted may move a card that's there into
  Ready if you say yes to that move. It asks whatever the rule allows, `always` and OKs you kept
  included, and the OK keeps nothing, as every tainted run's (spec §16.1). A push from a tainted
  run asks the same way.
- forged reads both as it writes: that the run is tainted, and that you said yes to this very move,
  from the ask as it's stored. A yes to another move, or another run's, is none.
- What was read still can't start work by itself. It could have the bot name another card than you
  meant; the ask shows the card whole and what it starts, and marks a card from outside. What
  starts is tainted by the card, with the limits that brings.
- What it starts is also each automation the move sets off, and each that Forge's own move of the
  started card to In progress does. An automation's run reads the card's comments too, so one
  written from outside content marks the ask as such a card does.
- Unchanged: automations of yours start on whatever else a tainted run does to a card (it makes one,
  assigns one, moves one into a column that isn't Ready), without an ask where a rule allows it. You
  wrote them, and their runs are tainted if the card is, or a comment on it. Whether that should
  ask too is Onur's to say.
- Refused as before in a tainted run: making a card in Ready, whose words the run itself would
  write, and moving one to Done that lets another card start.
- Refused as before whatever you'd say: a bot with no `ready_card` rule or a `never`, and a run
  that an automation, a workflow, a card or another run led to. You aren't asked.
- A yes to a move into Ready holds if its run is tainted while it waits: what it read came after it
  asked. One to a move to Done that lets another card start doesn't.
