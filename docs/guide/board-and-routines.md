# The board and routines

## Cards

Each project has a board of cards in five columns: Backlog, Ready, In progress, Review, Done, or
in [columns of its own](#columns-of-your-own).
In the TUI a project opens on them, and `⏎` goes into them: the arrows move from card to card, and `⏎`
opens one. To add, move, assign or edit a card, ask a bot: press `tab` under the columns and write what
you want done with the card you're on. Or from a shell:

```sh
forge card create Export orders as CSV --description "GET /orders.csv with a header row" --assignee backend-developer --priority high
forge card move 41 ready
forge card list
forge card show 41
```

**A card in Ready starts its bot.** When a card assigned to a bot comes into Ready and every
card it waits for (`--blocked-by 39,40`) is done, Forge starts that bot on it once and moves it
to In progress. Its run is told the card's title and description, and what was said on the card.
It talks on the card: what it says and asks you is there, not in a chat. When the run
ends, the card stays in In progress and shows how the run ended; moving it on is yours, or a
bot's you ask.

**Then Forge asks you whether it's done.** Once the run has ended by itself and nobody works on the
card any more, `Is it done?` is on the card and in Waiting, with what your yes would do, and under that
what helps you decide. It's about all that was done on the card since your last no. In Waiting that's how
the last message of the newest run that completed begins, with the name of the bot if it's another than the
card's own, and how many files changed; `⏎` opens the card, which has the
message whole and names the first five files. `forge approval show` names them all. `y` [brings the work into your branch](#your-yes-brings-the-work-in) and puts the card in Done,
and the cards that waited for it start. `n` puts you in the
prompt under it: write what's missing, and its bot works on. Or from a shell, where 31 is the ask's number:

```sh
forge approval show 31
forge approval resolve 31 once
forge card not-done 41 "the header row is missing"
```

If the run asks another bot for a review as it ends, Forge asks you about that first, and whether the
card is done after the review, or once you've refused it. If you ask a bot something on a card that
asks you, the question goes and comes back with the answer.

If the card's own runs since your last no were all stopped or failed, Forge doesn't ask. If the card, or
what your yes would start, changes before you answer, nothing happens and Forge asks again with what is
true now, or once nobody works on the card.

If you move a card to Done yourself, nothing is merged. Move it to Ready again later, and the next
question is also about the work that's still on its branch, because your yes brings that in too.

Writing `#41` in a message gives each bot you ask that card to read. If you name one card and
its own bot alone, as in `@backend-developer start #41`, your message goes to the card and the bot works
on it there.

**You can write on a card.** In the TUI, open it and press `tab`: the prompt says whether
your message starts somebody before you send it. Or from a shell:

```sh
forge say --card 41 "@tester does the export cope with an empty order?"
```

tester reads the card and what was said on it, and answers there. If you name nobody, the card's bot
answers while the card is in progress or in review (lead, if it has none); on any other card your
words are a note and start nobody. `@all` asks nobody on a card, and `stop` ends the work on it.
`forge card show 41` prints it all.

Write to the card's bot while it works, and your message waits: when the run ends by itself, one
more run starts and reads all you wrote. After a stop or a failure none starts until you ask.

### Where a card's work is

A card's bot works in a copy of your repository, on the branch `forge/card-41`, so your files stay as
you left them and two cards don't get in each other's way. Forge makes the copy when the card's work
begins, from the newest commit of the branch you're on. What you haven't committed isn't in it, and
neither is what Git ignores, unless you [have it brought along](connections.md#folders). When a run
ends, Forge commits what it left on the card's branch.

```sh
forge card show 41
forge card folder 41
```

`show` says which branch the work is on, how much it changed and which of your files the copy lacks;
`folder` prints where the copy is, so you can run what was built. A copy that nothing ran in for 7 days
goes, and is made again when work goes on.

Forge can't make a copy if the folder isn't the top of a Git repository, or if the repository
has no commit yet or uses Git LFS, submodules or another filter. You can also
[switch copies off](connections.md#folders).

Without copies, automatic backlog picks skip the folder. Cards you start manually work in
your checkout and each says why. Start one at a time to keep their changes apart.

If a card needs a copy and your checkout is on no branch, it stays in Ready until you're on one.

### Your yes brings the work in

When you answer `y`, Forge merges the card's branch with the one you were on when its work began, runs
the [checks you named](connections.md#folders) on the result, and only then moves your branch to it. If
you're on that branch, your files change with it; on another they stay. Then the card is in Done, and
its copy and its branch go. Forge pushes nothing.

Cards of one folder come in one after another. Until one is in, you can take your yes back with `^c`
on the card, or:

```sh
forge card take-back 41
```

If it doesn't come in, nothing of yours has changed, and the card says why:

- **It conflicts with your branch, or a check fails:** the card's bot works on it, and Forge asks you
  again. The second time in a row it asks you first. If the card says that nobody has decided what becomes
  of a file, tell its bot what you want. To keep the file as it is yourself, run `git add <file>` in the
  card's folder (`cd "$(forge card folder 41)"`) and write to the bot to go on.
- **A file you changed is in the way:** commit or stash it, and say yes again.

A card you move to Done yourself is only moved: nothing is merged, and its branch stays. If its work was
about to come in and then doesn't, you get a notification, and the card says why. To bring it in after
all, move the card to Ready: its bot goes on, and you're asked again. If the card has no bot, give it one
first.

### Ask a bot to change a card

Tell a bot what should happen, naming the card:

> @lead move #41 to review, and give #43 to tester with high priority

It can make cards in Backlog, write on a card (`comment`), move cards, and change a card's title, description,
labels, priority and assignee, on the board of the project it works on. For what you ask in the
factory's chat that's the main project. Each is a rule of its
own in the bot's `bot.toml`, and asks you where the rule is left out:

```toml
# bots/lead/bot.toml
[bot]
id = "lead"
name = "Lead"
description = "Turns requests into specs and cards"

[permissions]
files = { read = "always", write = "ask", delete = "never" }
git = { read = "always", write = "never", push = "never" }
board = { create_card = "always", comment = "always", move_card = "always", edit_card = "always", ready_card = "ask" }
projects = "ask"
bots = "ask"
```

**With `projects = "ask"` it reaches every project's board** when a message you typed started its run.
Tell the lead in the factory's chat that the CSV needs semicolons, and it writes that on the card it's
about and says which. It can also make a card in another project, in Backlog or, by its `ready_card`
rule, in Ready, and take a card to another project. A card in Ready stays, and so does one with work
going on or one that waits for another. What it writes on a card in such a run starts nobody.
To add the rule in a factory you already have, see below.

The card's activity says who changed what: `forge card show 41`, or open the card in the TUI and
press `v`. When a bot replaces a title or a description, the old text is kept there, without any
secrets it held.

**Starting work and saying that a card is done are a rule of their own, `ready_card`.** It covers
making a card in Ready, moving one there, and moving a card to Done, which starts the cards in
Ready that waited for it. A bot does any of these only if all of this is so:

- Its own `ready_card` rule is `ask` or `always`. Without one it's refused; Forge doesn't ask.
- You started its run with a message you typed. A run that a routine, a workflow, another
  bot or a card started is refused.
- Nothing it starts has changed since you were asked.

A run that has read something from outside may do one of the three: move a card into Ready. Forge
then asks you each time, even with `always`, and your answer isn't kept. That includes a run that
only reads a card made from outside content, such as one a bot found on a website.

With `ask`, you see the whole card and every bot it starts before you say yes. If you keep your
answer, it covers every card that bot starts or puts in Done later on a message of yours, not
only this one.
Bots never change the title, description or assignee of a card that's in Ready.

The lead bot Forge suggests for a new factory has the rules above. **In a factory you already
have, lead has only the rules its `bot.toml` says.** For it to start cards you ask it to start,
put `ready_card = "ask"` in the `board` line under `[permissions]` of `bots/lead/bot.toml`,
commit it, and run `forge factory reload`; or save the file and say yes to it in Waiting. For it to
propose projects and reach every board, add the line `projects = "ask"` there in the same way,
and `bots = "ask"` for it to [propose bots](bots.md#let-the-lead-add-one).
Without that line Forge never asks you about a start, so there's no answer to keep that would
add it. A policy doesn't add it either: a policy's `ask` only turns an `always` into an ask.
Other moves, and edits, work without a line of their own: Forge asks you each time,
and `move_card = "always"` and `edit_card = "always"` let lead make them at once.

### Columns of your own

Where the five don't fit a project's work, say its board's columns on one line, left to right:

```sh
forge project change prospects --columns 'Found=backlog,Draft it=ready,To send=in_progress,Customer=done,Declined=done:closed'
```

After each name comes which of the five the column acts as, and that's all Forge's rules go by: a
card in Draft it starts its bot as one in Ready does, and a card in Declined is as done as one in
Customer. A board needs a column as `backlog`, `ready`, `in_progress` and `done`, and has room for
one more: as `review`, or a second of another kind but `ready`. Five is the most, so they all fit
beside each other. `forge project change --help` shows the line that brings the five back.

A column's id is its name in small letters with dashes, `draft-it`, unless you give one, as
`closed` is here. It's what the shell, bots and routines name it by: `forge card move 41
draft-it`; `forge card list`
shows them. To rename a column, give it the id it had, and its cards stay in it. Take a column
away, and its cards show in the first one that acts the same; put it back, and so are they.

A factory from before had its columns in a file, `boards.toml`. Forge refuses a factory that still
has one, and says which commands give each board its columns again before you delete the file.

## Routines

A routine starts a bot, or a workflow, when something happens. It's a file in
`routines/`, named after the file:

```toml
# routines/review.toml
[routine]
name = "review"

[trigger]
on = "commit"
branches = ["main", "release/*"]

[action]
bot = "code-reviewer"
instruction = "Review the newest commit. Say what must change, file by file."

[guards]
once_per = "commit"
daily_tokens = 200000
skip_if_author = ["docs-writer"]
```

The bot answers on the card it was started for, else in the chat of its project, else in the main project's:
here in the project whose folder has the commit. A commit by the routine's own bot, or by
a bot in `skip_if_author`, starts nothing. `daily_tokens` caps what its runs spend in a day.

Each trigger and what it takes besides `on`:

| `on =` | Starts when | Keys |
|---|---|---|
| `"commit"` | a branch in a project's folder has a new commit | `branches` (`*` for any text), `project` |
| `"schedule"` | the time comes, on this Mac's clock | `cron` (five fields) or `at` (`2026-12-24T09:00`) |
| `"card"` | a card is created, moved or assigned | `events`, `column`, `project` |
| `"run_finished"` | a run ends | `bot`, `status` (`completed` if left out) |
| `"pull_request"` | a pull request on GitHub is opened, updated, reviewed, merged or closed | `events` |
| `"error_source"` | nothing yet: no error source reports to Forge | `levels` |

Where projects share a folder, a commit or a pull request there starts a routine once: in its
`project`, or without one in the oldest project of that folder.

A pull request trigger needs the folder connected to GitHub (see
[connections.md](connections.md)). A card that comes into Done, looked back on once, on the card:

```toml
# routines/retro.toml
[routine]
name = "retro"

[trigger]
on = "card"
column = "done"

[action]
bot = "process-coach"
instruction = "Look back at this card's runs. Propose one change that would have saved time."

[guards]
once_per = "card"
```

`column` takes one of the five, or the id of [a board's own](#columns-of-your-own) together with
its `project`. One of the five means every column that acts as it, and a card moved from one of
those to another starts nothing again.

Routines run on one Mac, the host, so your teammates' Macs don't start the same ones. Until
`forge.toml` names it, none starts; `forge routine list` then says this Mac's name:

```toml
# forge.toml
[factory]
id = "acme"
name = "ACME"
schema_version = 3

[routines]
host = "my-mac"
```

What's there when Forge first looks, up to 5 seconds later, starts nothing: a commit trigger
goes by the commits after that. A routine starts once for each event; a schedule missed while your Mac slept runs once
when it wakes. Its runs' commands run in the macOS sandbox, and their asks come as
notifications. macOS shows one for a few seconds and then keeps it in Notification Center; what
waits is in `forge approval list` too. After 5 failures in a row a routine switches itself off.
Switching is per Mac:

```sh
forge routine list
forge routine show review
forge routine off review
forge routine on review
forge routine run retro
forge routine pause-all
forge routine resume-all
```

`run` starts it now. `resume-all` doesn't start what was missed while paused. A template's
routines come switched off.

## Workflows

A workflow takes a card, a commit or nothing through steps, on a branch of its own:

```toml
# workflows/feature.toml
[workflow]
id = "feature"
version = 1
input = "card"
workspace = "branch"
attempts = 2

[[step]]
key = "build"
kind = "bot"
bot = "backend-developer"
instruction = "Build what the card asks, with a test that shows it works."

[[step]]
key = "test"
kind = "check"
run = "tests"
commands = ["cargo test --locked"]
on_fail = "retry:build"

[[step]]
key = "ok"
kind = "system"
action = "approve"
```

With `workspace = "branch"`, a run on a card works in the card's copy, and any other on the branch
`forge/feature-1` in a worktree of its own, never in your checkout. Forge commits each bot step's
work there. A `bot` step is a run
of that bot. A `check` step is run by Forge itself: `tests` runs its commands in the sandbox,
`regression_proof` checks that the new test fails without the change, and `glossary_lint`
checks the branch's new lines against the glossary's words to avoid. `on_fail = "retry:build"`
sends a failure back to that step; with no attempts left, the run pauses and asks you. An
`approve` step (a gate) waits in Waiting for your yes.

The other system steps (`open_pr`, `wait_checks`, `merge` and the like) load but aren't built:
a run pauses there. When a run is done, merge its branch yourself.

A card in Ready that has a bot starts the workflow named on it (`forge card edit 41 --workflow
feature`), else the factory's one workflow with `input = "card"`, else one run of its bot. Or
start one yourself; it works on the project whose board the card is on:

```sh
forge workflow start feature --card 41
forge workflow show 1
forge workflow resume 1
```

`forge workflow runs` lists them; `pause` and `cancel` take a run's number too. `resume` gives
every step its attempts again. A stopped forged goes on at the same step.
