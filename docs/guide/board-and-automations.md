# The board and automations

## Cards

Each project has a board of cards in five columns: Backlog, Ready, In progress, Review, Done.
Open it with the Board tab in the TUI (`/board`). To add, move, assign or edit a card, ask a
bot: press `tab` and write under the board what you want done with the card you're on. The Board
tab opens on the default project's board; `p` shows the next project's and `P` the one before.
Or from a shell:

```sh
forge card create Export orders as CSV --description "GET /orders.csv with a header row" --assignee developer --priority high
forge card move 41 ready
forge card list
forge card show 41
```

**A card in Ready starts its bot.** When a card assigned to a bot comes into Ready and every
card it waits for (`--blocked-by 39,40`) is done, Forge starts that bot on it once and moves it
to In progress. Its run is told the card's title and description. When the run ends, the card
stays in In progress and shows how the run ended; moving it on is yours. A bot may make cards in
Backlog and comment on them, if its rules let it. It puts one in Ready, which starts work, only
if its `ready_card` rule says so or you answer its ask.

Writing `#41` in a message gives each bot you ask that card to read. Commenting `@qa` on a card
asks qa in its chat, like a message would.

## Automations

An automation starts a bot, or a workflow, when something happens. It's a file in
`automations/`, named after the file:

```toml
# automations/review.toml
[automation]
name = "review"

[trigger]
on = "commit"
branches = ["main", "release/*"]

[action]
bot = "reviewer"
channel = "docs"
instruction = "Review the newest commit. Say what must change, file by file."

[guards]
once_per = "commit"
daily_tokens = 200000
skip_if_author = ["docs-writer"]
```

Without `channel`, the bot answers in its own chat. A commit by the automation's own bot, or by
a bot in `skip_if_author`, starts nothing. `daily_tokens` caps what its runs spend in a day.

Each trigger and what it takes besides `on`:

| `on =` | Starts when | Keys |
|---|---|---|
| `"commit"` | a branch of a linked project has a new commit | `branches` (`*` for any text), `project` |
| `"schedule"` | the time comes, on this Mac's clock | `cron` (five fields) or `at` (`2026-12-24T09:00`) |
| `"card"` | a card is created, moved or assigned | `events`, `column` |
| `"run_finished"` | a run ends | `bot`, `status` (`completed` if left out) |
| `"pull_request"` | a pull request on GitHub is opened, updated, reviewed, merged or closed | `events` |
| `"error_source"` | nothing yet: no error source reports to Forge | `levels` |

A pull request trigger needs the project connected to GitHub (see
[connections.md](connections.md)). A card that comes into Done, looked back on once:

```toml
# automations/retro.toml
[automation]
name = "retro"

[trigger]
on = "card"
column = "done"

[action]
bot = "retro-bot"
channel = "retro"
instruction = "Look back at this card's runs. Propose one change that would have saved time."

[guards]
once_per = "card"
```

Automations run on one Mac, the host, so your teammates' Macs don't start the same ones. Until
`forge.toml` names it, none starts; `forge automation list` then says this Mac's name:

```toml
# forge.toml
[factory]
id = "acme"
name = "ACME"
schema_version = 2

[automations]
host = "my-mac"
```

What's there when Forge first looks, up to 5 seconds later, starts nothing: a commit trigger
goes by the commits after that. An automation starts once for each event; a schedule missed while your Mac slept runs once
when it wakes. Its runs' commands run in the macOS sandbox, and their asks come as
notifications. macOS shows one for a few seconds and then keeps it in Notification Center; what
waits is in `forge approval list` too. After 5 failures in a row an automation switches itself off.
Switching is per Mac:

```sh
forge automation list
forge automation show review
forge automation off review
forge automation on review
forge automation run retro
forge automation pause-all
forge automation resume-all
```

`run` starts it now. `resume-all` doesn't start what was missed while paused. A template's
automations come switched off.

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
bot = "developer"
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

With `workspace = "branch"`, a run works on the branch `forge/feature-1` in a worktree of its
own, never in your checkout, and Forge commits each bot step's work there. A `bot` step is a run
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
