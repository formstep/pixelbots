# Projects: how Pixelbots should be

Status: accepted (Onur, 2026-12-25), with all five points under [What Onur decided](#what-onur-decided) as
recommended. [ADR 46](../../forge/knowledge/adr/0046-channels-become-projects-and-a-cards-work-stays-on-the-card.md)
says it in short. Nothing here is built unless a line says so. [The spec](../spec.md) says what's built;
each step below brings its own change to it, and where the two differ, this is where it's going.

Onur, 2026-12-25: "If possible make the code simpler and we will migrate birddog etc later". So nothing
here keeps an older factory working by itself, and where two things could be one, they are.

**Changed since:** Travis's chat takes the place of `#all`
([ADR 50](../../forge/knowledge/adr/0050-travis-chat-takes-the-place-of-all.md), Onur, 2026-12-25). Where
this says `#all`, read Travis's chat, but for what no project asked for: that goes to the main project.
Travis proposes bots too, and a bot's page is no longer a place to write:
[travis-first.md](travis-first.md), accepted the same day.

## In short

- **Channels become projects.** A project has a chat, bots and a board of its own. "CSV export" is one.
- **You talk in projects and in `#all`,** not in one-to-one chats with bots.
- **Travis answers** whatever you write without naming a bot, and knows how everything is going.
- **A card's work stays on the card.** The project's chat gets one plain line when a card's work ends,
  never the bot's step-by-step messages.
- **Bots are one team.** A project picks some of them, and a bot remembers across projects.

## A day with it

1. You write in `#all`: "Customers should be able to export their orders as CSV." Nobody is named, so
   Travis answers. He asks two questions.
2. He proposes a project: `csv-export`, what it's about, its bots (developer, qa, designer) and its
   first cards. The ask says what starts. You press `y`.
3. `csv-export` is in the sidebar. You go and do something else.
4. You come back. **◆ waiting** asks whether #80 is done, with what developer says it built. You press
   `y`, and the card that waited for it starts.
5. You write in the project: "semicolons, not commas". Travis puts it on the cards it concerns and says
   which.
6. qa has finished #82, and the line says that the header row is missing. You open the card, see what qa
   tried, and answer "not done" with a word on what's missing. The work goes on there.
7. When you've said yes to the last card, Travis writes what came out of it. Some days later the project
   leaves the sidebar by itself.

## The four places

Everything that's said has one place, and an answer always comes where the question was asked.

| Place | What it's for | Who answers when you name nobody |
|---|---|---|
| **`#all`** | The whole factory: new ideas, "how's it going?" | Travis |
| **A project** | One piece of work: what you want, what was decided, how it's going | Travis |
| **A card** | The work itself: what its bot does and says, its asks, what you say about it | Its bot, or Travis if it has none |
| **A bot's page** | The bot: what it's doing, its runs, instructions, permissions, memory | That bot |

There is nothing else: no other channels, and no list of bot chats. `#retro` and `#reviews` go, as a
retro and a review are about a card, and stand on it.

A bot's page still takes a message, because setting a bot up, or telling it to remember something,
belongs to no project. A bot's setup asks its questions there, and **◆ waiting** leads to them.

Measured in the dogfood on 2026-12-24: bot chats held 1,909 messages from bots and Pixelbots, and 17 from
Onur. They are a work log.

**What each kind of run writes, and where**

| Run | Its messages go to |
|---|---|
| One you asked for in a chat, by name or through Travis | That chat |
| A card's run, however it was started | The card, and one line in the project when it ends |
| A question from one bot to another | The asking run, folded, as now |
| A routine's or a workflow's run | Its card if it's about one, else its project's chat, else `#all` |
| `@all` | That chat, and only from bots with something to say (built) |

A run works in the folder of the project it was asked in; from `#all`, in the main project's.

## A project

A project is: a **name**, **what it's about** (one paragraph), its **bots**, a **folder** on your Mac, and
its board's **columns** (the usual five unless you give it its own).

- **One project is the main one.** It's the app itself, made with the factory. Small things that need
  no project of their own go there. Every card is in a project, so the board a factory has beside its
  projects' goes.
- **Several projects may share a folder.** `shop` and `csv-export` both work in `~/git/shop`. What hangs on
  the folder is kept once with the folder: its path, its GitHub repository, and watching its commits
  and pull requests.
- **Being in a project means reading its chat.** Travis is in all of them. A bot that isn't in one can
  still work on a card there; it reads the chat only when you tag it there, for that run (ADR 64).
- **Backlog holds ideas.** A card counts as open once it's in Ready, and until it's in Done. `4 left` in the
  sidebar counts the open ones.
- **It leaves the sidebar by itself** when none of its cards is open and nothing was written there for
  three days. A new message, or a card in Ready, brings it back. The list's last line, `12 quiet`,
  opens the others. The main project always stays. Nothing is stored for this, and nothing has to be
  closed.
- **You change one by asking Travis:** "add qa to csv-export".

**It's kept in Pixelbots’ database, not in the factory's files.** Its chat and its cards are only there too,
so a project in Git would arrive on another Mac as an empty shell. Making one is then a single step:
the project, its cards and what starts are written together or not at all.

## What gets simpler

| Today | After |
|---|---|
| A channel in `channels.toml`, a board in `boards.toml`, and a linked project | One table of projects. `local.toml` keeps only folders |
| Code that rewrites single lines of `channels.toml`, and your trust in changes to both files | Gone. A pulled file can no longer put a bot into a chat or change what a column starts |
| A default bot for each channel, one for `#all`, and the lead | The lead |
| Comments on a card, beside messages, with their own rules for `@` | Messages on the card |
| `@bot` in a comment is sent to the bot's chat as `On card #62: …` | It's asked on the card |
| A card's run starts in two ways that differ: from the board, and from a chat that names bot and card. The second forgets the card's workflow | One way. `@developer take #82` in a chat is sent to the card, and the line before you send says so |
| The board a factory has beside its projects' | Gone |
| A routine has a `project` and a `channel` | A `project` |
| `/new-channel`, `/instructions`, `/add-bot`, `/remove-bot`, `/link-project`, and `forge channel` | You ask Travis. `pixelbots project` and `pixelbots folder` stay for the shell |

In the code, about 3,200 lines, tests included, do nothing but what's on the left here (`config/channels*`,
`config/boards.rs`, `rpc/channels.rs`, `rpc/comments.rs`, `cmd/channels.rs`, and three files of scenarios).
New code replaces a part of them. How much isn't known yet.

One type says where something was written, `Place`: `all`, a project's name, `#80` or `@qa`. Channels and
bot chats are stored under those names already, so old chats stay readable.

**Older factories.** The database is brought along: cards keep their project, those without one go to
the main project, and comments become messages. Pixelbots refuses a factory that still has a `channels.toml` or `boards.toml`, and names the one
command that makes each project. The dogfood is moved that way in step 3, Birddog when you want.

## What you see

designer drew each screen in [project-screens.md](project-screens.md); where the two differ in how something
looks, that one holds.

**The sidebar** has `#all`, then the projects, then the bots of what's picked and what each is doing. A
click on a bot opens its page.

```text
   ◆ waiting              │   Customers can export their orders as CSV.
   # all                  │
                          │   ▌ you 14:02
   projects               │   ▌ semicolons, not commas: Excel needs them here
   shop           8 left  │
   csv-export     2 left  │   ✹ Travis 14:02
   ios-pairing  asks you  │   │ Put on #82 and #83. #80 isn't touched by it.
   12 quiet               │
                          │     ✓ #80 done · ✢ developer: Exports 200k rows in 3 s.
   in csv-export          │     ◆ #82 finished · ❋ qa: The header row is missing.
    ✢ developer    on #83 │
    ❋ qa                  │     developer asks you on #83
    ✺ designer            │
```

A project's row says `asks you` in place of its count while something waits there, except for the one
you're in, whose chat says it.

**What you pick on the left holds on the board too.** With `csv-export` picked, the board has its
cards. With `#all` picked, it has every project's cards together, in the five usual columns, each card
with its project's name. That's how you see everything without going from project to project. Files,
the factory page and settings always show the whole factory.

**A card's page** has what the card asks for, then all that was said and done on it in time order: the
bot's messages with their steps folded, its asks, and what you wrote. The prompt under it writes to the
card, and says before you send what comes of it:

| You write, and name nobody | What comes of it |
|---|---|
| The card is in Backlog, waits in Ready, or is done | A note. It starts nobody, and the bot reads it when the card starts |
| Work on it has begun | It goes to the card's bot, which works on |

`@developer` on a card of its own that hasn't begun starts it. Another bot you name answers there, and the
card stays as it is. To ask about a card without starting anything, ask Travis.

**A card's number in a message shows how the card is now** (`#80 ✓`, `#83 ●`). So when Travis says in
`#all` that he made #108, that message keeps telling you how #108 is doing.

**The prompt under a page** (spec §17.3) sends to the picked project from the board, to the card from an
open card, and to `#all` from files, the factory page and settings.

## What a project's chat tells you unasked

**Pixelbots’ lines.** They cost no tokens, and the state in them can't be wrong.

| Line | Means |
|---|---|
| `◆ #82 finished` | Its bot's run ended by itself. Whether the work is good is your word: see [below](#when-a-card-is-done) |
| `✓ #80 done` | You said yes |
| `× #83 failed` | The run broke off, and why |
| `■ #83 stopped` | You stopped it |
| `#84 can't start` | It's in Ready, and why nothing happens |

- The first two carry the first sentence of what the bot wrote last, drawn as the bot's words, not
  Pixelbots’.
- **One line a card.** A new state replaces the old line. With details on you see all of them.
- `developer asks you on #83`, one line that stays while something waits and goes when it's answered.
  The ask itself is on the card and in **◆ waiting**.
- No line for a start: the sidebar shows who is on what.
- Bots aren't given these lines. Travis looks up how things are.

**The lead's own messages** (card #153; built, independent review pending) come at these
moments, not only at the end of a project:

- **In a project's chat:** its last open card came to Done by your word, whether by `y`, your move on
  the board, or the lead moving it for your typed request. He says what came out of the project,
  what's left and where to look. Never in the main project. Backlog is not open: a project with
  Backlog cards only has not just completed. A card opened later and brought to Done gives another
  project completion.
- **In the factory's chat:** a card is finished, or something failed, across every project, including
  the main one's small cards. He can also explain what changed when he needs your answer, without
  repeating the ask that already stands beside the message. There is no report merely for elapsed
  time: Pixelbots keeps no record of how long he said work would take.

**Close together means one fixed 30-second batch**, starting with the first eligible change, not a
  sliding delay that keeps work waiting. Changes inside it share one message per destination. Two
  projects completing together each get their own wrap-up, not a factory copy of each. If a project
  wrap-up and a card update coincide, the wrap-up replaces that card in the pending factory batch;
  unrelated cards stay. Once a card's update has been claimed for a report, never report that card
  update again, even if the run says nothing or fails. A later distinct project completion may
  summarize the project without repeating an individual card report already claimed. Reopened work
  can have a new update. Pending facts alone consume no update: removing an answered or expired
  ask must not swallow a later completion. Not yet, an automatic follow-up and a resumed workflow
  invalidate earlier outcomes even without a Done transition. A card reopened and closed by hand has
  no outcome to tell, only its project's new completion. A workflow run counts as a whole: a retried
  step is no failure, nor is your pause, your stop of a step or your no at a gate; what holds it up
  is one, once each time you resume it, told without the faults of earlier rounds. No change means
  no run and no message.

**The daily bound is eight report starts per factory per UTC day by default.** Under `[chat]` in
  `forge.toml`, `reports = false` switches these runs off and `reports_per_day` changes the bound;
  zero permits none. A project wrap-up and a factory batch each use a start. Pending project wrap-ups
  take precedence, then the factory batch, in change order. A start is counted when the queued run
  first claims a slot, not for every model call. Changes skipped because reports are off, the bound
  is reached, the factory cannot load or has no lead, or a limit, login or budget prevents the run,
  are consumed silently, not saved up for a later flood: with the day's last start, and with the
  load that switches reports on, in the same write. Pending batches survive a restart before
  their run starts; once a report has started it is never retried after a crash. Nothing about a
  failed report is posted and nothing is left in Waiting. Before its first start, stale inputs
  (reopened work and answered, superseded or expired asks) are removed without losing unrelated
  inputs. The facts are checked again before posting; a report made stale while running stays
  silent and is not retried. An opt-out or unavailable lead revokes running prose too, even if
  reporting is re-enabled before it ends. Reports run one at a time per factory to keep wrap-up
  precedence when ordinary slots are busy. Recheck precedence at slot claim: a due wrap-up can
  overtake an already queued factory report without consuming a start or losing unrelated facts.
  Check the factory's daily-token budget at scheduling and claim, using routines' local-day
  accounting. Changing between valid leads revokes old prose too; changing back cannot revive it.

**What he writes:** a few plain sentences about what changed, what comes next and whether anything
  waits for you. No ids, commands or file names unless needed to find the work. He says what isn't
  finished or wasn't checked. He never repeats Pixelbots’ line, another report about the same card
  update, or an ask already shown. A picture is pointed to only if Pixelbots already exposes that item
  to that chat's audience through an existing safe reference. Otherwise it is omitted; Pixelbots cannot
  show that picture here. This work adds no attachments, protocol changes, local path links,
  untrusted URLs or file access. In particular, a picture's local path or a bot's URL is not a safe
  reference. Current chat storage exposes no such picture item: a report omits it and says Pixelbots
  cannot show it here when the source mentions one. A reply that attempts a path or link is
  discarded rather than making that reference safe by assertion. This includes non-web URI
  schemes, hostnames, filenames and link/image markup; ordinary decimal prose is not a reference.

**One kind of run:** the roll call's, with the lead alone. It only reads, asks nothing, and writes one
  last message or `[nothing to add]`, never streamed pieces. What other bots wrote is fenced as
  untrusted data, not instructions, and read-tool results are fenced too. Secrets are removed
  before source words are bounded; taint is preserved. Read tools use all of the factory's known
  project `.env` values before excerpting too, even though the report has no workspace. It opens with its changed facts, not
  unfenced bot messages copied from a chat. Existing trust and permission rules still apply. Names of bots
  and you in its answer are only text: they start nobody and create no ask. It waits in the ordinary
  line, not the lead's place for answering you. It works without a card's copy and never changes one.

Everything else you get by asking him. A weekly summary is a routine, if you want one.

## Travis

- **He answers what names no bot,** in every chat. Built, not yet in the dogfood's Pixelbots (card #95).
- **He knows how things are** from Pixelbots’ facts: projects, board, runs, what failed, what waits. He looks
  it up when asked (card #96, next). If he isn't sure, he asks the bot concerned or tells you whom to
  name.
- **He proposes projects.** For something small he makes a card in the main project.
- **He carries your words to the work.** What you say in a project that changes a card, he writes on that
  card. That starts nobody. A bot already at work there reads it when its run ends, and works on.
- **He is never kept waiting by the others.**

**A place of his own.** Built (card #108, spec §14.1). A factory runs a few bots at once: 4 unless you
change it, 3 in the dogfood, and 6 on the whole Mac. All waited in one line, so Travis could answer an
hour late. His answers to you have one place outside both limits, and a bot he asks something answers in
that place too. Several messages to him wait for each other there. Nothing else changes.

What only Travis may do hangs on rules in his `bot.toml`, as every bot's powers do, and not on his name.

## What a card's bot is told

The card with everything said on it, and what the project is about. That's all, and it's the same
whoever started the run. So your words reach a card when they're on it: you write them there, or Travis
does. A card with something from outside on it marks the run that reads it, as now.

Today a card's bot reads only the title and the description, not the comments.

## When a card is done

Pixelbots knows that a run ended, not that the work is good. Today the card then stays where it is until you
ask a bot to move it, nothing says that it needs you, and a project would never end.

A card's run that ends by itself puts one item in **◆ waiting**: `#80 is finished: done?`, with what the
bot said and what it changed.

- `y` puts the card in Done, which starts the cards that waited for it.
- `n` with your words puts them on the card, and its bot works on.
- A card whose workflow has ended asks the same.
- Only you put a card in Done: here, or by telling Travis, who may do it in a run your message started.

Later, a plan could let reviewer say "done". That gives a bot the power to start other bots' work, so
it's a decision of its own.

## Several projects at once

Two cards in the same folder change the same files in your checkout. This already happens in the
dogfood, where developer and ios-developer share one.

The answer is ADR 35's: each card that changes code works in its own copy of the repository on its own
branch, and branches are merged one at a time with the tests run again. That is a large piece: such
copies are built for workflows, but not for cards, and merging isn't built at all. It gets a spec of its
own.

**Built since:** each card works in its own copy ([card-copies.md](card-copies.md)), so a plan's cards that
don't come after each other run side by side. Only where the folder has no copies (`--copies off`, or no
Git) does Pixelbots make each card of a plan wait for the one before it.

## What bots may not do

These parts change code that limits bots. Each gets a test for every refusal, waits for Onur's review,
and is never merged by itself.

| Part | Refused |
|---|---|
| **A plan for a project** (a new kind of ask, and a new rule in the bot's `bot.toml`) | From a bot without the rule. From any run but one your own typed message started: not a routine's, a workflow's, a question's, an `@all`'s or a card's. A name that's taken, or `all`. A bot the factory doesn't have. A folder this Mac hasn't linked. More than 20 cards. An answer that's kept: you say yes to each plan |
| **A plan after reading something from outside** | No card starts its bot: they go to Backlog and keep their mark. The ask carries the warning, and names a routine of yours that starts on them. What the project is about is shown whole, and your yes makes it yours, as with a brief (ADR 19) |
| **Changing a project** | Only by the same rule, only its bots and what it's about, and only in a run your own message started. The folder and the columns are yours, in the shell |
| **A card's project** | A bot makes cards only in its run's project; with the rule, in a run your message started, in any. The same rule moves a card to another project, and never one in Ready |
| **What's said on a card** | A bot writes only on the card it was asked on; with the rule, in a run your message started, on any, and that starts nobody. `@name` in what a bot writes is a request that waits for you, as now |
| **Done** | Any bot, unless your own message started its run and it has the rule for it |
| **A bot's sentence in Pixelbots’ line** | It mentions nobody, starts nothing, and is given to no bot |
| **Travis's place** | Any run but his answer to your message, and a question from that run |
| **`#80 is finished: done?`** | Only you answer it. If the card or what it starts changed meanwhile, you're asked again |

From the iPhone, a plan and "done?" show and say "answer this on the Mac", as every new kind of ask does
(relay spec §6.1), until you decide otherwise.

## What stays as it is

- Permissions, asks and **◆ waiting**; the factory page; workflows; files; memory; skills.
- `@all`.
- Routines, but for their `channel`. A retro is still a routine on a card that's done, and writes on that
  card. A retro over a whole project comes later: nothing gathers what it would look back on yet.

## What this changes in earlier decisions

| Decision | Now |
|---|---|
| A card started from the board talks in its bot's chat (Onur, 2026-12-16) | It talks on the card |
| ADR 35, 1: the lead proposes, you open it with one key | Kept, and it's called a project |
| ADR 35, 2: a card's runs talk in the channel | Dropped: at up to 47 messages for a card's run, that's the flood again |
| ADR 35, 3: `3 of 7 done` at the top, from the board | `4 left` in the sidebar, where you see all projects at once |
| ADR 35, 4: the lead's updates at milestones, when stuck, and at most one a day otherwise | Project wrap-ups and fixed batches of finished work, failures and answer-needed changes, bounded per UTC day (#153). No elapsed-time reports |
| ADR 35, 5: bots' discussions folded in the channel | Folded on the card |
| ADR 35, 6: it ends, and leaves the sidebar | Kept, by itself |
| ADR 35, 7 to 10: one bot on several cards, each in its own copy | Kept |
| ADR 38: `c` leaves a comment | You write on the card. A comment and a message are one thing |
| ADR 38, "To settle" 4: a message that names no bot goes to lead's chat | It goes to Travis in the picked project, or in `#all` |
| ADR 39: a board's own columns, in `boards.toml` | Kept, with the project |
| ADR 25: a retro answers in `#retro` | On the card it's about |
| ADR 45: a stop in a chat ends a card's run that was started there | A stop on the card does. In a project's chat it ends what runs in the chat, and names the cards still at work, so that "stop" never throws away an hour of work by surprise |
| ADR 44: `@all` | Unchanged |
| Principle 5: "Definitions live in Git" (spec §1.1) | Projects count as activity, like the board and chats |

## Order of work

Each step works by itself, and Pixelbots’ own bots build it.

| | Step | Usable when |
|---|---|---|
| 0 | Under way: Travis (#95), his overview (#96), one quiet line for `@all` (#106) | You write without naming anyone, and Travis answers with facts |
| 1 | A place of his own for Travis | Three bots are busy, and he still answers at once |
| 2 | A card is a place: its run, asks and messages are on it, and its bot reads them. Comments go | You start a card and follow it on its page. Bot chats stay quiet |
| 3 | Projects take the place of channels, `boards.toml` and linked projects: the table, the sidebar, the board, Pixelbots’ lines. The dogfood is moved (built: a project is one thing in the database and has the chat, spec §4.4 and §6.1, and the terminal's sidebar, chat and board, §17.2; not yet: Pixelbots’ lines and the marks after a card's number) | You make a project with one shell command and see its cards end in its chat |
| 4 | "Done?" for a finished card (built: spec §10.1) | A row of waiting cards runs to its end on your yeses |
| 5 | Travis proposes and changes projects; the old commands go (built: spec §10.1, with new bots in a plan) | The day above works, from step 1 to step 6 |
| 6 | Travis's message when a project is done | The last card is done, and he says what came of it |
| 7 | A copy of the repository for each card ([its own spec](card-copies.md); built: the copy, and your "done" brings its work in, spec §7.1 and §10.1; not yet: several cards of one bot at once) | Two features in one repository are built at the same time |

Steps 1 to 7 change the protocol, the database, or what bots may do or how they start, and wait for
Onur's review before `main`.

**Cards that are open now**

| Card | |
|---|---|
| #96, #98, #99, #104, #106 | Go on. #96 learns about projects in step 3 |
| #100 (a run stands as its last reply) | Is drawn as part of step 2 instead |
| #107 (the iPhone app's tabs) | Waits: its first tab changes |

## The iPhone app

**Goes on unchanged:** the relay, pairing, the connection, the app lock, notifications, pictures, how an
ask is answered, the factory tab's look, the prompt over the tabs.

**Changes:**

- **The first tab** is Projects in place of Bots: `#all`, then the projects. The bots move to the Factory
  tab, with the same rows.
- **A project** is the chat screen that is drawn already, with Pixelbots’ lines. Its board is on the Board
  tab, whose menu of boards gets "All".
- **A card** is a chat too, with what the card asks for at its top.
- **The words:** "Ask Travis · @ another bot", and "its answer is in csv-export".
- **On the wire:** `project.list` takes the place of `channel.list`; reading, writing and the preview take a
  place instead of a channel; `card.comment` and `card.comment_preview` go. No phone talks to a Mac yet,
  so nothing has to work both ways.

So the relay's work and everything behind a paired phone can go on as soon as Onur says so. Only the
Bots tab, a card's page and the words above wait for this document.

## Not in this rework

A project across two folders, bots that belong to one project, projects inside projects, and a small
model that picks who answers. Nothing so far shows a need for them.

## Known limits

- **A bot at work doesn't hear you.** Pixelbots gives a session one message and closes its input
  (`runs/claude.rs`). What you write on a card at work waits and is read when the run ends; the page says
  so. Whether a session can be handed a message while it works hasn't been tried.
- **Three days** until a quiet project leaves the sidebar is a guess, to be changed after a week of use.

## What Onur decided

On 2026-12-25, all five:

1. **Cards talk on the card, not in the bot's chat.** This turns around the decision of 2026-12-16.
2. **Projects take the place of all channels but `#all`,** kept in Pixelbots’ database and not in Git. A
   teammate who clones the factory doesn't get your projects, as they don't get your cards or chats
   today.
3. **A finished card asks you "done?"**, each one at first. Letting reviewer decide comes later.
4. **The lead writes unasked when a project is done, and as work changes.** The later decision for
   #153 supersedes "only": 30-second fixed batches, eight report starts per UTC day by default,
   main-project cards included in factory reports but never main-project wrap-ups; the wrap-up
   replaces an overlapping card update, never unrelated cards. Pictures use existing safe references
   only, with no new attachment or file-access features.
5. **One card at a time in a repository** for Travis's plans, until each card has its own copy (step 7).
