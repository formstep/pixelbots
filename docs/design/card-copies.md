# A copy of the repository for each card

Status: proposed (operator, 2026-12-25), as step 7 of [projects.md](projects.md), whose five decisions Onur
accepted. It says how points 7 to 10 of
[ADR 35](../../forge/knowledge/adr/0035-a-piece-of-work-gets-a-channel-and-bots-work-on-cards-in-parallel.md)
work. Steps 7a and 7b are built (cards #121 and #124; the spec's §7.1 and §10.1 say what they do), 7c isn't.
[card-copies-screens.md](card-copies-screens.md) draws its screens, and what it
says about them goes before this page: no key opens the changes, and the phrase is `didn't come in`.

## In short

- **A card's work happens in its own copy of the repository,** on its own branch. Your checkout stays as
  you left it.
- **Several cards are built at once,** also by one bot, also in one repository.
- **Your "done" brings the work in.** Pixelbots puts it on your branch, one card at a time, and runs the tests
  on the result first. If that doesn't work out, nothing of yours has changed and the card's bot gets it
  back.
- **Nothing is pushed.** That stays yours.

## What it's like

1. #80 and #82 go to Ready. developer starts on both. You go on editing in `~/git/shop` and see none of it.
2. `#80 is finished: done?` You look at what changed, or run it from its folder, and press `y`.
3. Pixelbots puts #80 on `main` and runs the tests. The line says `✓ #80 done`, and your folder has the work.
4. #82 is finished too, and you say yes. It changed a file that #80 changed as well. The line says
   `#82 doesn't fit with main: conflicts in orders.rs`, and developer works on, in #82's copy.
5. It asks you again, with what's new since your yes.

## Which work gets a copy

| Work | Where |
|---|---|
| A card's own run, and every later run on that card | The card's copy |
| A workflow's run on a card | The card's copy too, in place of one of its own |
| A question from a card's run to another bot | The asking card's copy, to read |
| Something you ask in a chat (`@developer fix the typo`) | Your checkout, as today |
| A routine that only reads | A snapshot of the commit, as today |

**Where there are no copies,** automatic backlog picks skip the folder. Cards started manually
can run at the same time in your checkout, sharing files and staged changes. Each card says
why it has no copy.

- the folder isn't the top of a Git repository, or has no commit yet;
- it uses Git LFS or submodules, as Pixelbots runs no filter a repository names and would leave files out;
- you switched them off: `pixelbots folder change shop --copies off`.

## The copy

- **It's made when the card's first run starts,** as a Git worktree in Pixelbots’ data folder, on the branch
  `forge/card-80`. It starts from the newest commit of the branch your checkout is on, and Pixelbots
  remembers that branch as the one it goes back to. If your checkout is on no branch, the card can't
  start, and says why.
- **What you haven't committed isn't in it.** If there is something, the card says so once: `3 files you
  changed aren't in it`.
- **What Git ignores isn't in it either,** such as `node_modules`, `.env` or `target`. A folder can name
  what to bring: `pixelbots folder change shop --bring node_modules,.env`. macOS clones those files, so they
  cost no space until they change.
- **Whether its commands are sandboxed is the bot's setting,** as today (spec §8.6): `automated`, the usual one,
  sandboxes a workflow's steps on a card and not a card you started; `always` sandboxes both. So a card can
  use Xcode's simulator, Docker or a package manager's cache as it can now.
- **Pixelbots commits what's left** on the card's branch when a run ends, with the card's title and who did it. So
  nothing is lost, and what you're shown is everything there is. A bot that isn't sandboxed may also commit
  by itself as it goes, by its rules. A sandboxed one can't, as the repository's branches are out of its reach
  (ADR 14).
- **It's removed once the card is done and its work is in.** A card that lies still for 7 days loses its
  copy but keeps its branch, and the copy is made again when work goes on.

## What you see

- The sidebar: `✢ developer  on #80, #82`.
- The card's page: its branch, how much changed (`6 files · +120 −14`), and the folder, so you can run what
  was built. A key opens the changes.
- `done?` shows the same, and what's new since your last yes.

designer draws these before they're built.

## Your "done"

Your yes means: this work is good, bring it in. For each folder Pixelbots does this for one card at a time, in
the order of your yeses:

1. **Merge.** In the card's copy, Pixelbots takes the newest commit of the branch the card goes back to and
   merges the card's branch into it, as one merge commit named after the card.
2. **Test.** It runs the folder's checks there (`pixelbots folder change shop --check "cargo test"`), with
   or without a sandbox, as the card's own commands ran. Without checks this is left out, and the line says `not tested`.
3. **Bring it in.** Only if the branch is still where it was in step 1; else it starts again at 1. If your
   checkout is on that branch, its files move along, and Git refuses if a file you changed is in the way.
4. **Then the card is in Done,** the cards that waited for it start, and the copy goes.

| What goes wrong | What comes of it |
|---|---|
| A conflict | Pixelbots merges the other way, your branch into the card's, and leaves both sides marked in the copy's files. The card's bot solves it there, Pixelbots commits it, and you're asked again. A file Git can't mark (a binary one, or one a side deleted) has to be changed, deleted or added to the index first |
| A check that fails | The card's bot works on, with what the check said on the card, and you're asked again |
| The same twice in a row | No third try: the card waits for you |
| A file you changed is in the way | Nothing is changed. The card names the file, and you're asked again when you like |
| forged stops in between | It's stored how far it got. It begins again at 1; step 3 is one change of the branch, there or not |
| The branch is gone | The card says so, and stays where it is |

**A card with nothing changed** in its copy, such as one that asked for a text, goes to Done at once.

**A workflow that ends as a pull request** still does. Its card is done when the pull request is merged,
and Pixelbots merges nothing here.

## Several at once

- `runs_at_once` in `bot.toml` says how many cards a bot works on at a time: 2 unless you change it. The
  limits for the factory and the Mac stay.
- Cards that wait for each other stay in order. A card starts when those before it are *in*, so its copy
  has their work.
- The rule that a plan runs one card at a time in a folder goes. Travis says in a plan which cards wait
  for which, and is told that cards that change the same files should.
- All of a bot's runs share its memory. What one saves reaches the runs that start after it.

## What bots may not do

This changes code that limits bots. Each row gets a test that was seen to fail, and Onur reviews it before
`main`.

| Part | Refused |
|---|---|
| **Your checkout** | The file tools of a card's run reach its copy and nothing else. Its commands start in the copy; only a sandbox keeps them there, as today |
| **Other branches** | A Git command in a copy whose words write a branch or a tag other than the card's, or the stash, which all copies share. What the words don't show is kept by the safety net, as today, and can be restored |
| **Leaving its branch** | If the copy isn't on the card's branch when a run ends, nothing is committed, the card says so, and there's no "done?" until it is |
| **Bringing it in** | No bot has a tool for it. It needs your yes to that card at that commit: a commit after your yes needs a new one |
| **Travis saying "done" for you** | Only with the rule, in a run your own message started, as projects.md has it, and for the commit he was shown |
| **What's brought along and what's checked** | Only you set `--bring`, `--check` and `--copies`. A name to bring stays inside the folder, follows no link out of it, and is something Git ignores |
| **The checks** | They run code a bot wrote, so they get no more than the card's own commands had: its sandbox if it has one, and no secret |
| **Pixelbots’ own Git in your checkout** | It moves that one branch forward and nothing else, never by force, to a commit made in step 1, and runs no hook and no filter |

A card that has read something from outside carries its mark, and `done?` says so before you answer.

## What gets simpler

- One thing makes, finds and removes a copy, for cards and for workflows. A workflow run that belongs to
  no card has a copy of its own, made the same way.
- The rule for plans, "one card at a time in a folder", goes again.
- In the dogfood the second clone (`forge-2`) goes, and a bot's unfinished files no longer lie in
  everyone's way.

## Known limits

- **Building from nothing.** A fresh copy has nothing built. `--bring target` helps a Rust project with
  what it takes from others, not with its own crates.
- **Disk.** Each copy has its own build output, 10 GB and more for Pixelbots. The page says how much it takes.
- **Commands that aren't sandboxed run as you.** A copy keeps cards out of each other's way and out of yours. It
  doesn't stop a command that means to reach your files; `sandbox = "always"` does. It's so today too.
- **Ports and databases.** Two cards that start the same app want the same port. Pixelbots doesn't solve that.
- **More at once** asks you more often and uses up the Claude limit faster.

## Order of work

| | Part | Usable when |
|---|---|---|
| 7a | The copy: made, found, brought along, committed at the run's end, removed. Workflows on a card use it | You start a card and your checkout stays untouched |
| 7b | Your "done" brings it in: merge, checks, conflicts back to the bot | A finished card is on your branch after one key |
| 7c | Several at once: `runs_at_once`, the sidebar, the plan's rule goes. The dogfood gives up its second clone | Two cards of developer are built at the same time and both come in |

## For Onur to confirm

Built as written until Onur says otherwise, and nothing of it goes into `main` before.

1. **Your yes to "done?" also merges** into the branch your checkout was on. The other way: it only marks the
   card, and you merge.
2. **A card you start isn't sandboxed in its copy,** as it isn't today, unless its bot says `always`. The other
   way keeps bots further from your files, and cards that need Xcode, Docker or a cache couldn't use a copy.
3. **Two cards at once for each bot.**
