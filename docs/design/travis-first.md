# Travis first: a simpler Pixelbots

Travis's own tab, and what waits at the end of his chat, are replaced by
[sidebar-screens.md](sidebar-screens.md) (ADR 58, built with card #196).

Status: accepted (Onur, 2026-12-25). Built so far: his chat in the place of `#all` (card #127),
findings that go through him (step 5d, card #135), and bots he proposes (step 5b, card #131).
[ADR 50](../../forge/knowledge/adr/0050-travis-chat-takes-the-place-of-all.md) and
[ADR 51](../../forge/knowledge/adr/0051-travis-proposes-bots-and-chats-with-single-bots-go.md) say it in
short. It builds on [projects.md](projects.md), which stands where this says nothing else.

Onur, 2026-12-25: "Try to see if we can simplify stuff. And I am leaning towards using the project concept
from Claude. […] But I want the bots or team of bots to work inside a project and let the Travis be like
my main person that I will talk with to set up projects and bots."

## What Claude's projects are

Read on 2026-12-25 in Anthropic's help pages and Cowork's documentation. The beta's own page didn't open,
so what's said of the beta comes from two help articles.

| | Classic | Cowork | The new version (beta) |
|---|---|---|---|
| It holds | Instructions, files, a memory, many chats | Instructions, folders, links, a memory | Instructions, files, a memory, scheduled tasks |
| Conversations | Many. They share nothing but files, instructions and memory | Many sessions | **One.** Claude starts a thread for each piece of work |
| You hear | Each chat's answer | Each session's answer | What's done and what waits on you |
| Several agents | Not mentioned | Not mentioned | Not mentioned |

The beta is close to what we already accepted: one conversation for each project, the work in threads of
its own, and only "done" and "needs you" coming back. Its threads are our cards. What Pixelbots adds is the
team (bots with a job and permissions of their own), the board, and one person over all projects: Travis.

## What to take from Claude

1. **Instructions.** "What it's about" becomes what every bot in the project follows, not only a
   description. "Semicolons, not commas" goes there when it holds for the whole project. Travis keeps it
   up to date when you tell him to.
2. **Nothing else for now.** A project's files are its folder. A memory for each project would be a
   second place for the same thing: what the project must remember stands in its instructions, and what a
   bot learned about its job is in the bot's memory, as now.

## How it would be

```text
   ◆ waiting              │   ▌ you 14:02
   ✹ Travis               │   ▌ Customers should be able to export their orders.
                          │
   projects               │   ✹ Travis 14:03
   shop           8 left  │   │ I'd make a project of it, and we have nobody who
   csv-export     2 left  │   │ writes documentation. Is the file for Excel?
   ios-pairing  asks you  │
```

**Three places to write instead of four:** Travis, a project, a card. A bot's page shows the bot, and
a message under it goes to Travis with the bot attached: "qa should always test with an empty file". To
speak to qa itself, write `@qa` to Travis or in a project. In the dogfood you wrote 17 messages in bots'
chats against 1,909 from bots and Pixelbots.

**Travis sets up the work.** He asks what he needs to know, then proposes one plan: the project, its
instructions, its bots, its first cards. One ask, one yes.

**Travis sets up bots.** When a job has nobody, the plan has a new bot in it: its name, its job, its
instructions, and what it may do.

- A new bot may do what one of the bots Pixelbots ships may do (reviewer reads only, developer changes code
  and runs tests, and so on). The ask says it in plain words. For more than that you change the bot's
  permissions yourself.
- The separate setup interview of each bot goes. Travis asks those questions before he proposes it.
- He changes a bot's instructions the same way: he proposes, you see the difference and say yes.

**A new factory starts with Travis and nobody else.** He reads your code, if you let him, asks what you
want help with, and proposes the first bots. The form with bots to tick goes.

## What waits for you

What waits stands at the end of Travis's chat
([ADR 53](../../forge/knowledge/adr/0053-what-waits-stands-in-the-leads-chat.md)): the first item open, the
rest one line each, gone once answered. The Waiting screen and its row go. `◆ 3 waiting` in the header opens
Travis. Each item is written by Pixelbots, names the bot that asks and shows exactly what it asks for. Travis
answers questions about it, and never retells it.

## What bots share between projects

Onur, 2026-12-25: "I want the projects to be like for each feature in that repo. […] when I start a new
project, I want the bots to have fresh context, but they can still have the memory and other stuff from
the other bots in the different projects. […] Travis should be like the one that is orchestrating if one of
the bots finds a nice thing."

A factory is for one product, and its projects are that product's features. Another product has a factory
of its own.

| | |
|---|---|
| **Fresh in each project** | The session, the chat, the cards. Each run starts a new session already (built), and a bot is given only its own project's chat. An `@all` there tells it only of its own work in that project (built) |
| **Shared by all projects** | The bots and what each remembers, the glossary, the decisions (ADRs), skills (built) |
| **New: a memory says where it's from** | "from csv-export", so that a choice made for one feature isn't taken for a rule in another |
| **New: findings go through Travis** | Below |

**A finding.** A bot that learns something others should know leaves it for Travis, as a note. When its
card's run has ended, Travis reads the notes in one short run and does one of three things:

- passes it on, as a note, to the bots it concerns, who read it when they next start;
- proposes a decision (ADR) or a term, if it should hold for everyone, and you say yes;
- leaves it.

He says so in the project's chat only if you should know. Passing on starts no bot and changes no rule. A
finding from a run that read something from outside keeps its mark on every note that carries it, and
can't become a decision without that being said in the ask.

## What goes

| Today | After |
|---|---|
| `#all`, and the lead's own chat | Travis |
| The Waiting screen, and its row in the sidebar | The end of Travis's chat |
| A chat with each bot | A page that shows the bot |
| Each bot's setup interview, `/setup`, and the state it keeps | Travis asks |
| First launch's own interview and form | Travis's first conversation |
| `/new-bot`, `/edit-bot` and their forms | You ask Travis |
| "What it's about", beside instructions a channel used to have | Instructions |

`forge` in a shell still does all of it.

## What bots may not do

A bot that proposes bots is code that limits bots. Each refusal gets a test, and Onur reviews it.

| Part | Refused |
|---|---|
| **A new bot, or new instructions for one** (a new kind of ask, behind a rule in `bot.toml` that only the lead has) | From any run but one your own typed message started. From a run that read something from outside. An answer that's kept: you say yes each time |
| **What it may do** | Anything but what a bot that Pixelbots ships may do. What the shipped lead may do, as that includes proposing bots. Any change to an existing bot's permissions, the lead's included |
| **Its files** | The bot never writes them. Pixelbots does, after your yes, from exactly the text you were shown. If the files changed meanwhile, you're asked again |
| **Its name** | One that's taken, by a bot, a project or `all`. One this Mac still keeps rules for, from an earlier bot |
| **From the iPhone** | "Answer this on the Mac" |

## Decided here, not asked

- **One team.** See [What bots share](#what-bots-share-between-projects).
- **The main project stays.** It's an ordinary project, named after your code, where small things go.

## What Onur decided

On 2026-12-25: Travis's chat takes the place of `#all`; Travis may propose new bots, each with Onur's yes;
and chats with single bots go, so that Travis, projects and cards are the only places to write.

## Order of work

After step 3c is in, each on its own card:

| | |
|---|---|
| 3c+ | Travis's chat takes the place of `#all` (card #127) |
| 5 | Travis proposes projects, as planned, with instructions |
| 5b | Travis proposes bots. Setup interviews and the bots' forms go |
| 5c | Chats with single bots go |
| 3c++ | What waits stands in Travis's chat, and the Waiting screen goes |
| 5d | Findings go through Travis, and a memory says which project it's from |
| 8 | First launch is Travis's first conversation |
