# Forge: specification v2.0

**Status:** implementation baseline, final
**Replaces:** *Initial spec* (v1.0) and *Spec decisions* (rules 1–59). Where this document and those disagree, this document wins.
**Product:** Forge, a self-healing AI software factory you run from the terminal
**Language:** Rust · **Platform for v1:** macOS · **Models for v1:** Claude, through Claude Code on your own subscription (ADR 6)

---

## 1. Goal

Forge runs a team of AI bots that build, test, review, document and repair your software, and that get better at it over time. You talk to the team in a chat. You ask for a feature and a bot interviews you, writes a spec and cards, and the right bots do the work. A production error is noticed, fixed, tested, reviewed and merged by the bots, and the fix is watched after deploy. You step in when a bot asks you something, when a check fails three times, or when you want to.

### 1.1 Principles

1. **Chat is the control center.** Everything can be done from the factory's chat with a slash command or a plain sentence. The other screens are views over the same state.
2. **Bots are identities, not prompts.** Each bot has a stable ID, an avatar made from it, instructions, skills, knowledge, memory and its own permissions.
3. **Permissions are enforced by Forge, never by the model.** A skill or an instruction can describe a tool but cannot grant it.
4. **Everything a bot does is recorded.** Every step of every run is saved before the next one starts, so runs survive restarts and can be audited.
5. **Definitions live in Git, activity lives in the database.** Bots, skills, routines, workflows and templates are files in the factory repo, shared with the team through Git. Chats, runs, memories and the board stay local.
6. **Autonomy is explicit.** Bots act on their own only inside workflows and routines that are written down in the factory repo, with limits.
7. **Start small.** v1 is one person on one Mac. Every design choice keeps the path to a shared, always-on daemon open.

---

## 2. Scope of v1

**In v1.0:** one user per daemon on macOS (teammates share the factory repo and run their own daemons); `forged` under launchd with TUI and CLI clients; any number of factories; bots with permissions, memory and skills; projects with a chat and a board; slash commands and `!` shell; native Kanban board; Files, Git, Runs and Waiting screens; MCP (local stdio and remote with OAuth), each server set up once and shared by the bots allowed to use it; a browser for bots (`forge browser`); GitHub and Sentry as built-in integrations; routines and workflows including self-healing; templates; first-launch onboarding; models through Claude Code on your Claude subscription.

**v1.1:** mail (inbox over MCP), Datadog, argument-level MCP rules.

**v2:** a shared always-on daemon for a team (shared board, chats and cross-person approvals); Linux; a template registry.

**Known limit of v1:** the daemon runs on your Mac, so nothing is detected or healed while the Mac sleeps. Events that happened meanwhile are picked up on wake.

---

## 3. Concepts

| Term | Meaning |
|---|---|
| **Factory** | A Git repo with bot definitions, skills, knowledge, routines, workflows and templates. One daemon can serve many factories. |
| **Project** | One thing the factory works on, with its own chat and board: a name, what it's about, its bots, the folder they work in and its board's columns (§4.4). Kept in Forge's database. Every card is in one. |
| **Main project** | The project made with the factory, for what needs none of its own: work asked for in the factory's chat or on a bot's page is for it, and what a routine, a workflow or Forge writes about no card and no project goes to its chat. There's always exactly one. |
| **Folder** | Where code is on your Mac, under a name (`shop`), with its GitHub repository. Projects name one, and several may name the same. Paths differ per person, so they're not in Git. |
| **Bot** | A configured AI worker: ID, name, model, instructions, skills, knowledge, permissions, memory. |
| **Lead's chat** | The factory's one chat outside its projects, shown as the factory's chat (§6.1). What names no bot there is the lead's to answer. Every bot is in it, and it needs no file. |
| **A project's chat** | Where a project is talked about, under its name (`#shop`). Its bots and the lead are in it. |
| **Being in a chat** | Reading it. In either, the bots you @mention answer, the factory's lead answers what names no bot, and `@all` calls the roll: each bot that's in reads the message, and answers only if it has something worth saying (§6.2). |
| **Bot chat** | A one-to-one conversation with a bot other than the lead, from before §6.1's three places. Old ones are kept in the database under `@qa`; nothing new is written in one, and no page shows them. |
| **Place** | Where something is written, one of three: the factory's chat (kept as `all`), a project's chat (`shop`) or a card (`#80`). An answer comes where the question was asked. |
| **Note (on a card)** | Your message on a card in Backlog, Ready or Done that names no bot. It starts nobody (§6.2). |
| **Run** | One execution of one bot: the model/tool loop for a single request. Called *invocation* in the v1.0 spec. |
| **Step** | One saved unit inside a run: a model reply, a tool call or a question. |
| **Workflow** | A written sequence of steps across bots (e.g. `heal-incident`). Steps start each other. |
| **Routine** | A trigger that starts a run or workflow without you typing: a commit, a PR, a schedule, a log pattern or a board event. |
| **Permission rule** | What a bot may do: run a command, use an MCP tool, change files, use git. Each rule is *always*, *ask each time* or *never*. |
| **Grant** | Your answer to a permission ask: once, for this run, always for this bot on this Mac, or always and shared with the team. |
| **Waiting item** | Something that needs you (an *approval*): a run start you must confirm, a permission ask, a workflow gate, a question, a proposal, an interrupted run, a bot that mentioned you, a finished card. Listed under **◆ waiting**. |
| **Finished (card)** | Its run ended by itself, or its workflow has gone through. Forge knows that, and not whether the work is good, so it asks you (§10.1). |
| **Done (card)** | You said the card's work is good. Only then do the cards that wait for it start. |
| **Authorization** | The one recorded reason a run was allowed to start (§7.5). Every run has exactly one. |
| **Routine host** | The one Mac whose daemon runs a factory's routines and workflows, so teammates' daemons don't all fire. |
| **Worktree** | A separate checkout on its own branch where automated work happens, so your checkout is never touched. |
| **Card's copy** | The worktree all work on one card happens in, on the card's branch (§7.1). |
| **Proposal** | A change a bot suggests to a shared file (skill, glossary term, ADR, permission, routine), shown as a diff and applied only when you accept it. |
| **Question** | A bot asking another bot something. Starts an answer-only run; needs no approval. |
| **Note** | A message from one bot to another bot's next run. Never starts a run by itself. |
| **Skill** | A reusable instruction package in the Agent Skills format: `SKILL.md` with `name` and `description` front matter, plus optional `references/` and `scripts/`. Shared through Git, and readable by other coding agents too. |
| **Knowledge** | What all projects share, all of it in Git: the glossary, the decisions, the specs, and the product and design documents (§10.2). Every run can look up the first three, and is told what of them fits its request if its bot's config lists them (§5.2). |
| **Project file** | A text a project's bots write and read without asking, such as `websites.md` (§10.2). It belongs to that project alone and is kept in Forge's database, with its older versions. Not a file in the project's folder, which is code. |
| **Memory** | A bot's private notes, saved, replaced and dropped by the bot during runs, each for one project or for every project. You see them all and change none by hand. Local only. |
| **Template** | A Git folder that bundles bots, skills, routines and MCP needs, installed with `/install`. |

---

## 4. The factory repository

```text
my-factory/
├── forge.toml                  factory settings and defaults
├── bots/<id>/bot.toml          one folder per bot
├── bots/<id>/system.md         its instructions
├── skills/<id>/SKILL.md        Agent Skills format, + references/, scripts/
├── routines/<name>.toml        triggers
├── workflows/<name>.toml       multi-bot pipelines
├── knowledge/GLOSSARY.md       shared glossary (maintained by domain-expert)
├── knowledge/adr/NNNN-*.md     decisions
├── knowledge/briefs/           specs proposed by lead
├── templates/<name>/           installed templates (same layout, namespaced)
├── policies/                   factory-wide rules (deny lists, ceilings)
├── mcp/servers.toml            MCP servers, without secrets
├── forge.lock                  installed templates pinned to commits
└── schemas/                    JSON Schemas for every file above
```

No secrets, no chats, no memories, no run history ever go into this repo. Paths in any file must resolve inside the factory root; anything else is rejected at load time. Bots never write to the factory checkout directly (§8.6): every change to it is a proposal you accept, or a form you fill in.

Machine-specific settings live outside Git, in the daemon's `local.toml`: your folders, each a name with its path and its GitHub repository, personal grants, which routines you switched off locally, how many bots work at once here if you've set it (§14.1), and the trust records for factory files (§8.6).

### 4.1 `forge.toml`

```toml
[factory]
id = "acme-software"
name = "ACME Software Factory"
schema_version = 3
minimum_forge_version = "0.1.0"

[defaults]
model = "sonnet"                    # optional: Claude Code's default if left out
effort = "medium"                   # optional, the same: low | medium | high | xhigh | max

[chat]
default_bot = "po"                  # the factory's lead (§6.1); left out: the bot `lead`
reports = true                     # optional unasked reports (§6.1); false consumes them silently
reports_per_day = 8                 # first starts per factory per UTC day; zero permits none

[budgets]
max_concurrent_runs = 4             # on a Mac where you haven't set `bots at once` (§14.1)
run_tokens = 400_000                # per run
run_tool_calls = 150
run_wall_time = "45m"
daily_tokens = 3_000_000            # whole factory; automated runs stop when reached

[routines]
host = "erik-mbp"                   # the one daemon that runs routines (§9.1)

[auto_merge]                        # §9.5
enabled = true
after_human_merges = 3              # earned: first N workflow PRs need you
max_files = 5
max_lines = 200
max_per_day = 1
never_paths = ["bots/**", "policies/**", "routines/**", "workflows/**", "mcp/**",
               ".github/**", "**/migrations/**", "Cargo.lock", "package-lock.json"]
```

### 4.2 `bot.toml`

```toml
[bot]
id = "qa"
name = "QA"
description = "Tests the app and guards against regressions"

[model]                              # optional, falls back to forge.toml
model = "opus"

[context]
system_prompt = "system.md"
skills = ["test-design", "playwright"]
knowledge = []                       # opt-in: e.g. ["glossary", "adr"]

[permissions]                        # team rules; personal grants live on your Mac (§8.5)
env = ["PATH", "HOME", "CARGO_HOME", "NODE_OPTIONS"]   # variables passed to commands
sandbox = "automated"                # automated | always | never (§8.6)
commands = [
  { rule = "cargo test",             mode = "always" },
  { rule = "npm test",               mode = "always" },
  { rule = "npx playwright test …",  mode = "ask" },
  { rule = "forge browser goto …",   mode = "always" },   # the bot's browser (§11)
  { rule = "forge browser snapshot", mode = "always" },
  { rule = "forge browser click …",  mode = "always" },
  { rule = "forge browser screenshot …", mode = "always" },
  { rule = "forge browser eval …",   mode = "ask" },
]
mcp = [
  { server = "github", tools = ["get_pull_request", "list_issues"], mode = "always" },
]
secrets = [                          # given to these commands only, never to the bot (§16.2)
  { name = "STRIPE_TEST_KEY", commands = ["npm test", "npx playwright test …"] },
]
files = { read = "always", write = "always", delete = "ask" }
git   = { read = "always", write = "always", push = "always", hooks = "never" }
board = { create_card = "ask", comment = "always" }   # also move_card, edit_card, ready_card (§8.1)
projects = "ask"                     # may propose projects, each for your yes (§10.1); there's no "always"
bots = "ask"                         # may propose bots and new instructions for them, each for your yes (§10.1); no "always" either
```

The bot ID identifies its history and private data. Change it only with `forge bot rename` (§5.7), which carries those along; editing `id` or moving its folder by hand does not rename its identity. Unknown keys are an error, not a warning.

### 4.3 A factory from before projects

Two files that a factory had are gone, and one that's still there keeps the factory from loading, whatever you trust: Forge names the commands that make what it said, and says to delete it.

- **`channels.toml`** listed channels: a name, its bots, its `instructions` and a `default_bot`. Forge names a `forge project new …` for each but `all`, which is the factory's chat now, or a `forge project change …` where a project has that name: with its bots (every bot, if it listed none), its instructions as what the project is about, and the main project's folder. One that has a bot's name gets `-chat` after it. A file that lists only `all` is left alone. A channel's messages stay under its name, so the project made under it has them; without one they can be read, and nobody writes there. A template that brings the file can't be installed.
- **`boards.toml`** held the boards' columns. Forge names the `forge project change … --columns …` that gives each board its columns again.

The rest is brought along: each name that a card or a run had is a project, the default one is the main one and has the cards that had none, and the paths in `local.toml` are folders.

### 4.4 Projects

A project isn't a file: it's in Forge's database, with its chat and its cards (§15). You make and change one from the shell, or say yes to one a bot proposes (§10.1); no bot makes or changes one itself, and only you delete one (below). So nothing in the factory's repository, pulled or not, puts a bot in a project or changes what one is about.

```sh
forge folder link shop ~/git/shop
forge project new csv-export --about "Orders as a CSV file" --bots developer,qa --folder shop
forge project change csv-export --columns 'Found=backlog,Draft it=ready,To send=in_progress,Customer=done,Declined=done:closed'
```

- **Its name** is a slug, for as long as it's there. It can't be `all`, a bot's id, or another project's name; a card's place (`#80`) is no slug.
- **What it's about** is text in your words, drawn as Markdown, a sentence or a few, 2,000 characters at most. Every run in the project is told it, a card's and that of a bot that isn't in it too, fenced and named as what the project is about. It changes none of a bot's rules or permissions, and schedules nothing (a weekly report is a routine, §9.1).
- **Its bots** are any of the factory's, or none; the lead is in every project (§6.1).
- **One is the main project,** always the same one. It's made with the factory, by `forge factory init` or at first launch, and named after the folder with your code, or after the factory if there's none or a bot has that name.
- **Its folder** is a name that `local.toml` gives a path on each Mac, or none yet: then its bots work without files. Where a project's folder isn't linked on this Mac, its work doesn't start there, and Forge says why. Its folder changes only while none of its runs or workflow runs is open.
- **What hangs on a folder is once for the folder,** however many projects name it: its GitHub connection, its watched branches and pull requests with their events, and trust in and redaction of what's in it. forged watches the folders that a project names. When a folder gets its first project, what's there already starts nothing. A folder that a project names can't be unlinked.
- **Which project a run is for** follows from its place: a card's from its card; a project's chat that project; the factory's chat and a bot's page the main one. It works in that project's folder and writes on that project's board, and on no other but to carry your words (§10.1).

**Deleting one** (ADR 71) is yours alone, on the Mac that has the factory: in the Mac app ([docs/spec-mac.md](spec-mac.md) §7) or with `forge project delete <name>`. No bot has a tool for it, the lead can't propose it, and forged refuses it from a bot's session, a paired phone and a paired Mac. It can't be undone, and nothing is kept.
- **It asks first,** and says how many cards go, how many of them are open, and how many files. Only a yes deletes; in a script, `--yes` is that yes.
- **What goes:** its board and cards, its chat and what was said on its cards, its files (§10.2), its memories with those that went lately (§5.3), its asks and results, what its runs said and did, and its cards' copies of the folder (§7.1). What isn't committed in a copy is committed on its card's branch first.
- **What stays:** your folder with its branches and commits, the factory's bots, other projects and general memories. What was written about it elsewhere, as in the factory's chat, stays as it was written.
- **When it's refused:** for the main project, and while one of its runs or workflow runs isn't over, a card's work is coming in, a card has work that Git can't commit, or an ask is open (also one that would move a card into it). The refusal names it and says what to do. A delete stops nothing.
- **It's really erased:** all of it in one transaction, then from the database's free pages and its log, and the folders from the disk. A forged that stops in between goes on with it when it starts, and tries each hour what couldn't be done. Forge's older copies of the database go too, daily ones and those from before an upgrade, once there's a new one without the project (§15.1). That's done once for each delete: an older copy or a folder that can't be removed is tried again alone, and costs no copy made since.
- **What still names it** says so without its words: the event `project.deleted` has its name alone. A run keeps its number, bot, times and tokens, as the use of a day is counted from them, and a memory its number.
- **A card on another board that waited for one of its cards** waits for it no more, and goes back to Backlog if it was in Ready, so a delete starts nothing. A routine that names the project starts nothing and says why.

**A board's columns** are the five of §10.1, or the project's own: one line, left to right, each `Name=acts-as` or `Name=acts-as:id`, with `\` before a `,`, `=`, `:` or `\` in a name. What a column acts as is one of the five words (`backlog`, `ready`, `in_progress`, `review`, `done`) and is all that any rule reads: who may put a card there, what starts, what is released and which permission a bot's move needs. A board has one or more columns as `backlog`, `in_progress` and `done`, exactly one as `ready` and at most one as `review`, at most 5 in all, so all of them show side by side from 120 cells (§17.2). A name is one line of at most 16 characters, once on its board.

A column's `id` is its name in lowercase with `-` between words, unless given; it's what a card, `move_card` and a routine name. Keep the `id` when you rename a column, and its cards stay in it. An `id` that is one of the five words must act as that word. A card whose column is gone shows in the first column that acts the same (for `review` with none left, the first `in_progress` one); it isn't rewritten, so it's back when the column is. A column that acts as another word now counts as gone, so changing the columns never puts a card in Ready, starts one or releases one. Columns that a routine waits in can't be taken away.

---

## 5. Bots

### 5.1 Default team

A new factory has the lead and no other bot (§13.1). The others are what a bot it proposes may be like (§10.1), and `forge factory init --bots` makes them at once, for scripts. None are hard-coded: each is an ordinary bot defined by files, shipped as the built-in `starter` template.

| Bot | Job | Default permissions |
|---|---|---|
| **lead** | Is in every project, and answers there what names no bot (§6.1). Knows how the whole factory is (§6.1). Interviews you about requests (grill-me), writes a spec and creates cards in Ready, which start the work. Proposes projects and carries what you tell it to the cards it concerns, in any project (§10.1). Proposes bots, and new instructions for them. | ask before reading files and Git's history, propose specs, board, propose projects and bots |
| **glossary-keeper** | Keeps words and decisions clear, so everyone means the same thing. | read everything, propose to `knowledge/` |
| **backend-developer** | Builds what runs behind the apps: the factory itself, the shell commands and the relay. | files, git, project build/test commands |
| **tester** | Tries out finished work and adds tests so that it keeps working. | files, git, test commands, `forge browser` |
| **code-reviewer** | Reads finished changes and says what must be fixed before they're used. | read files, read git, comment |
| **ops** | Watches production, writes structured incident records, verifies fixes after deploy. Reports only: merging and reverting are done by forged (§9.4). | Sentry (read), board, comment |
| **designer** | Makes HTML mocks (kept as files of the project, §10.2), checks them in a browser, reviews UI changes. | create designs, `forge browser` |
| **process-coach** | Looks back at finished work and suggests how to work better next time. Never acts. | read everything, comment |

Optional: **architect** for design reviews and a weekly architecture check. Existing factories keep their ids until you rename them; old examples below may therefore still say `developer`, `qa`, `reviewer`, `domain-expert` or `retro-bot`. The lead talks with you, plans the work and hands it to the other bots. A factory that builds the Mac and iPhone apps calls those roles **app-developer** and **app-designer**; `designer`, where present, keeps its id.

Besides these permissions, every bot reads its project's files and writes them in its work (§10.2), without a rule: what designer mocks or what a bot found out for one project can be kept there.

### 5.2 Instructions, skills and knowledge

A run's context is built in this order, each part only if the bot's config lists it: system instructions → skills (loaded when relevant) → the names of the knowledge that fits (below) → the bot's memories, of the run's project and for every project (§5.3) → the request and its context references. The lead's runs are told how the factory is as well (§6.1). Every run but a roll call's, which has it with the rest of its bot's work (§6.2), is told its bot's other runs, so that a bot can say what it's working on: those in the same project that are queued, at work, wait or were cut off and can be resumed, as things stood when this run started, each with its card or the chat it's in and since when. It's five at most, newest first, with a count of the rest, and nothing if there are none. Runs that only answer aren't among them. The cards' titles are fenced as untrusted (§16.1), and one written after reading outside content is left out. A run in another project is left out, since chats and cards stay in their project (ADR 52). Context references point at content (a card, a file, a diff); Forge fetches them through the same permission checks as tools. Whole conversations and whole folders are never pasted in.

**Knowledge** (ADR 67). `knowledge` in a bot's config lists kinds: `glossary`, `adr` (the decisions) and `briefs` (the specs). A run is told the names of up to 5 terms and documents of those kinds whose name or title shares words with its request, and none of their text. A word that fewer names have counts for more, and numbers don't count. They're fenced as data. If none fits, nothing is said.

**Looking it up.** With `read_knowledge` every run, a roll call and an answer to another bot too, lists and reads the glossary (whole, or one term), the decisions, the specs, all of the factory's skills with the files in their folders, those of installed templates among them, and what each bot is told, whatever its own bot's config lists. It needs no permission, changes nothing and doesn't mark the run. A long text is read 32 KB at a time. Documents and skills are read as they are in the factory's folder now, each a plain file inside it: a link, a file in a linked folder (even one that leads to another folder of the factory), a path that leads out, or a hidden file in a skill's folder (`.env`) is refused. `read_skill` refuses the same of a bot's own skills. So what they say may not be committed yet, and reading it doesn't mark the run, whoever wrote it. A bot's instructions are read as Forge loaded them, so a bot you haven't trusted yet isn't there. No other file of the factory is read so, and no bot's memories. A `bot.toml` isn't either, even where a bot's config names it as its instructions; instructions that were loaded through a link aren't there either. Secrets are removed before a title or a description is cut, so no part of one is left.

### 5.3 Memory

A bot saves short notes for its later runs with `save_memory`, freely, and keeps them up itself. You see all of them on the bot's page, in `memory`, and change none by hand: tell the bot in the factory's chat, and it replaces or drops the memory in that run. Each memory records the run that wrote it and whether that run had read untrusted text: then it's marked `!`. Memories are local to your Mac and private to the bot, and never hold a secret.

**Whose it is** (ADR 67). A memory is of the project its run was in, and no run in another project is given it. A general one is for every project. A bot saves a general one (`every_project`) only in a run that your own typed message started and that has read nothing from outside. In any other run, such as a card's or a routine's, that's refused, and the bot is told to save it for the project. Otherwise one becomes general by itself: when the bot has said that two memories, each from another project, say the same, neither is marked, and their scores average 0.8 or more. The one with the higher score stays, with that average, and the other goes as replaced by it. One you wrote, when you still could, is general. One a bot saved before Forge kept the project says `project not known`, until it holds in a run, which makes it that project's: Forge doesn't guess.

**What a run is given:** up to 8 of its project, then up to 4 others, at most 6,000 characters, of which 1,500 are kept for the others. The others are the general ones and those whose project isn't known. In each group, those that share words with the request come first (SQLite full-text search), the highest score first, then the best match, then the newest; after them the highest scores of the rest while there's room. One whose project isn't known is given only if it shares words with the request. Each is fenced as data, with its number and whose it is (`from csv-export`, `for every project`, `project not known`). A marked one is told by its number alone, never its words: up to 4 that share words with the request, which doesn't mark the run. Only those that share words with the request count as used.

**Looking them up.** With `find_memories` a bot looks up its own, in every project: by words, the 10 that match best, or one whole by its number, with why it was saved. Found by words, a marked one is only named. Read by its number, it marks the run (§16.1).

**Why.** Each memory has a line from the bot on what it was learned from. Forge adds the run and its card.

**The score** goes from 0.3 to 0.9, and says how much a memory is worth to its bot.

| What happens | Score |
|---|---|
| Saved | 0.5; 0.7 in a run that may save a general one; 0.4 if it's marked |
| Its bot says that it held, or saves one that says the same | + 0.1, once for each card, and once for a run without one |
| Its bot says that it was wrong | - 0.2, once for each run; a general one stops at 0.3 |
| A week in which its bot worked in its project, in a run that isn't marked, and it neither fitted a request nor held | - 0.02 |
| Under 0.3 | it's dropped |

- A run that's given memories is told to say which held and which were wrong before its last message, with `judge_memories`. There's no run and no model call for it. A run that's marked as it starts isn't told so, as it can't judge them. The card a memory was learned on isn't one it held on.
- A run judges those of its own project, the general ones and those whose project isn't known. A marked run judges only marked ones.
- A bot's "wrong" alone never drops a general memory, in a run you told either: it stops at 0.3. From there the score takes it only by the weekly loss. To have it gone at once, tell the bot, and it uses `drop_memory`.
- forged's hourly upkeep takes off what the weeks cost, counted from when each memory was saved. A run that only answers (a roll call, another bot's question) is no work, so a project that rests loses nothing. A marked run's work doesn't count either: it can't say that an unmarked memory held. So where every run is marked, no memory loses by the week. For a general one, work in any project counts.
- `forge memory list` says the score, and no page does.

**How they change.**
- **What's alike is pointed out.** When a bot saves one that shares at least half its words with others of its own, of any project, nothing is saved yet. It's shown up to 3 of them, a marked one by its number, and says what the new one is: `replaces` one of them, `same_as` one, or `new`. No model compares them.
- **One that replaces another is a new memory** with a link to the old, for the same project. A project's memory never replaces a general one: both stand. One of another project is replaced only in a run that may save a general one.
- **One that says the same** as a memory the run's project has already, or as a general one, isn't saved: the other held, unless the run is marked and it isn't. The same goes for one whose project isn't known, if both or neither are marked, and it becomes this project's. It's saved with a link, and both stand, if the other is of another project, if the new one is general and the other isn't, if the other is marked and the run has read nothing from outside, or if the other's project isn't known and only the run is marked. Two of two projects both held then, if both or neither are marked.
- **`drop_memory` drops one,** with why. An unmarked one that's general or of another project is dropped only in a run that may save a general one. In any other, such as a card's, that's refused: the bot is told to say in its reply which one is wrong, so that you can tell it to forget it, and to save what holds in this project beside it. A run drops the unmarked ones of its own project, and those whose project isn't known, without your word, unless it has read something from outside. Tell the bot in the factory's chat, such as `@developer forget that the tests need Postgres`, and it does it in that run.
- **What's gone** (replaced, dropped, let go to make room, or not needed for a while) is given to no run. Its bot can read it by its number for 30 days, with what became of it, and you see it under `gone lately`. Then its text is deleted for good.
- **A new bot starts with none.** Memories are kept by a bot's id. When you make a factory, install a template, or say yes to a bot a bot proposes (by itself or in a plan), and an earlier bot had a new one's id, what that one kept goes: for a new factory's bots or a template's before the new one's files are written, for a proposed one in the write that makes it yours. A bot that's new in a template's update is such a new one too. The preview, of a template or an update, says how many go. You see them under `gone lately` as `an earlier bot's`. A bot whose folder goes and comes back by itself, as in a checkout of another branch, keeps its own: while it waits for your trust, no other of its id is added, installed or brought by an update.
- **A bot keeps at most 500.** The one with the lowest score makes room for a new one, and of those with the same the least used.
- **A mark stays through every change.** One that replaces a marked one is marked, whichever run saves it. A marked one never becomes general. A marked run replaces, drops and judges no unmarked memory: it saves its own beside it. A marked one never pushes out an unmarked one: with no marked one to go, it's refused. A run that has read nothing from outside may drop a marked one of any project by its number, and what you tell the bot in such a run is saved unmarked, as a new memory.

A roll call and an answer to another bot can look memories up and change none.

**Deleting a bot** (§5.6) erases all its memories at once, including those already let go and those for every project. None are kept under `gone lately`, and a new bot with its id gets none of them.

### 5.4 Getting better over time

- **Memories:** each bot keeps its own up, without asking you (§5.3): what you corrected, what a review found, what failed and why. It's told to keep what will help in later work and no record of a run, which on a card its reply already tells, and to prefer a test, a lint or a script where one would catch it, or a change to a skill of its own.
- **Knowledge stands above them.** It's the rules and facts for every bot, in Git, and a bot only proposes a change to it. A memory is something to weigh and never a rule. With `read_knowledge` every run looks up the glossary, the decisions, the specs, the factory's skills and any bot's instructions (§5.2). Another bot's memories it can't read.
- **Skills:** a bot may propose a change to a skill it uses. The change is shown as a diff in chat and waits for your OK, because skills are shared with the team through Git.
- **Retros:** retro-bot writes on a card after it reaches Done or its workflow finishes: what went well, what slowed things down, numbered proposals (new skill, permission, prompt change). With your OK it invites the bots concerned to discuss. Accepting a proposal opens the matching form (`/new-skill`, `/edit-bot`); nothing changes until you confirm.

### 5.5 Bots talking to each other

- **Question:** a bot may ask another bot a question during a run (`bot.ask`). The asked bot gets an answer-only run (it can read, it cannot change anything or start work), no approval needed. The exchange is shown as a thread inside the asker's message. Questions can nest at most 3 deep and count against both bots' budgets. Typical use: any bot asking domain-expert what a term means.
- **Note:** a bot may leave a note for another bot (`bot.note`), e.g. domain-expert telling qa that test names use an outdated term. The note is delivered into that bot's next run. The trail shows *sent → delivered to run N → applied*.
- **What others should know goes to the lead** (ADR 52), as a note with `leave_note`: every bot but the lead is told so by Forge, in one sentence. Its chat stays in its project, and it needs no other way to reach the other bots. A note that a card's run leaves the lead is a **finding**, a workflow step's on a card included. It waits for that run to end, however it ends, and is then given to one short run of the lead's (§6.1), with all others of the same run. A note left in any other run is an ordinary one, and so is the lead's to another bot; nobody can leave one for itself.
  - **What it passes on says whose finding it is** and from which project (`from csv-export, passing on what developer found out there`). Forge says so from what it keeps, not from the lead's words. A finding from a run that read something from outside marks the lead's run, and so every note and proposal it makes.
  - **How many wait.** At most 20 notes wait for one bot's next run. Findings aren't among them, however long their run goes on: one run may leave the lead at most 20 findings, whatever other runs left. Beyond either, `leave_note` is refused to the bot that calls it, with the reason, so no note is dropped unsaid. Findings that become ordinary notes are kept even beyond the 20, and then count.
  - **It's tried once.** If the lead's run fails or is stopped, if the day's tokens are used up, or if another bot leads by then, the finding is an ordinary note again: the bot it was left for gets it in its next run. Nothing is said of it and nothing waits for you. What that later run passes on says which run and project of the lead's it's from, not who found it.
- **Asking you:** a bot may ask you a question during a run (`ask_you`): what it's about, the question, up to four choices. It goes to Waiting and the run waits until you answer, with a choice or in your own words, on the Mac or on a paired phone (`docs/spec-relay.md` §7.3). At most 10 in a run, one at a time. A roll call and an answer to another bot ask you nothing. A question is no permission: `y` and `n` do nothing on it, only you answer it and only once, and your answer allows nothing. It holds no secret and neither does your answer, which is cleared of them first. A question from a run that read content from outside may be asked too, and says so where you answer.
- **Requests for work** from one bot to another (an @mention written by a bot) go to Waiting, unless they are steps of a workflow. A bot is told its teammates by name, without the `@`, and that writing `@name` asks for that bot's work and puts a request in front of you, so a plain name is how it only talks about one. Written on a card, the request is asked there and, once you approve it, answered there; it never makes the run the card's own. In a roll call (§6.2) a mention is text and asks for nothing.

### 5.6 Deleting a bot

Only you delete a bot, on the Mac that has the factory: in the Mac app ([docs/spec-mac.md](spec-mac.md) §7) or with `forge bot delete <id>`. No bot has a tool for it, the lead can't propose it, and forged refuses both `bot.deletion` and `bot.delete` from a bot's session or a paired phone or Mac (ADR 71).

- **It asks first:** "This can't be undone." The question names its folder in the factory's repository, how many memories go, how many open cards become unassigned, and the projects that go on without it. It says that committed files remain in Git's history, and warns if changes in them aren't committed. Only a yes deletes; in a script, `--yes` is that yes.
- **What goes:** its folder, its memories in every project and for every project (those already let go too), its name in the projects' lists of bots, and what you always allowed it on this Mac. Notes waiting for it expire. The folder's removal is a change in your checkout: Forge neither commits nor pushes it.
- **What stays:** its messages, runs, cards and commits, under its name and face. Its open cards become unassigned and start nobody; finished cards keep their assignee. A new bot with its id has none of its memories or its "always" answers.
- **Refused, with why and what to do:** the bot that leads until another does; one named by a routine, workflow or policy until that's changed; one with a run or workflow run that isn't over, or an open ask of it or about it. A delete stops nothing. forged reads the factory's files again before deleting, checks their trust, and checks work and asks again in the transaction that deletes.
- **Really erased:** its memories go in that transaction, then from the database's free pages and log and Forge's older backups, as for a project (§4.4). A new backup is made without them. The transaction also records the folder and local grants still to remove. A forged killed in between finishes that on opening the factory, before loading its files. Removing them is tried once; if something stays, Forge says what and why, and doesn't later remove files you may have made there yourself.
- **A folder deleted by hand, or by a teammate's commit,** works as before: only the bot goes from the loaded team. This Mac's memories, grants and card assignments stay, and the bot gets them back if its folder returns. A delete through Forge on one Mac doesn't erase another Mac's local data.

---

### 5.7 Renaming a bot

Only you rename one, on the Mac with the factory: `forge bot rename <id> <new-id>`. `bot.rename` is refused from a bot's session or a paired phone or Mac. There is no bot tool and no proposal for it.

- The new id must be a valid, unused bot id, not `you` or `all`. An existing bot, its earlier history or personal grants, a reserved old id, or an existing destination folder makes the name taken. Finish its queued, working or waiting runs, workflow runs and open asks first; a rename stops nothing.
- Its memories and their scores, face, cards (open and finished), projects, notes, personal grants and individual model pin move with it. Its earlier messages and runs show the new id. Their words and Git commits are not rewritten.
- Its folder moves, and bot references in trusted settings, policies, routines and workflows change with it, including the lead setting. In prose, only explicit `@id` mentions and backticked ids move; bare words, front matter, URLs and code blocks never do. Files with ambiguous references left are listed for the operator. Command expressions, permission rules and other namespaces such as skill ids stay unchanged. No permission is widened or lost. Linked files and files outside the factory folder, including project `AGENTS.md` files, are left alone and listed for the operator to check.
- A new message or preview that @mentions an old id is refused with the current one; it never silently forwards work. Old ids stay reserved through later renames.
- The resulting factory is loaded from the planned texts before any identity changes; if it would not load, the rename refuses with its reason and changes nothing. Trust checks use the captured original bytes, never a second read. The exact file work, original personal grant entry and original pin bytes (including absence) are journaled before it begins. Both ids are barred transactionally from run or workflow admission, new-bot creation, proposals and asks until it finishes. A forged killed in between completes the same plan before loading the factory. Recovery accepts only the exact original or already-moved files, grants and pin; any divergence stops it. Folder and pin moves never replace an intervening destination. The file changes are yours to inspect and commit; Pixelbots never commits or pushes them.

## 6. Chat

### 6.1 The factory's chat, projects and bots

There are three places to write in: the factory's chat, a project's chat and a card (§3). The factory's chat, which is the lead's, is a view of the factory in the TUI, and a project's chat a view of the project (§17.2). What you write on a bot's page goes to the factory's chat with that bot addressed, and is answered there (ADR 58). In the factory's chat is every bot; in a project's chat are the project's bots and the lead. A bot that's in a chat reads what's written there, and the bots you @mention answer; `@all` asks every bot that's in, and only those with something to say write (a roll call, §6.2). While it goes on, the chat shows one line that counts the bots that haven't finished and names none. What names no bot, the factory's lead answers (§6.2). What a project is about stands in its view `about` (§4.4). A project's chat goes with the project when you delete it, and so does what was said on its cards. A message that's only a stop ends the runs going on there (§6.2). A bot's work on a card is said on the card (§10.1).

**Chats with single bots are over** (ADR 51, 58). Nothing new is written in one, by you, a bot or Forge. A message, a stop or a `!` line for `@qa`'s chat is refused, and the refusal says where to write instead. A bot you ask without a card or a project answers in the factory's chat, and asks you there too. Old ones are kept in the database, and no page shows them. What still waited in one as Forge was updated (an ask, a run that isn't over, a workflow run) has moved to the factory's chat with what its run had said, and is answered there.

**A chat has one name in Forge's words:** `shop's chat`, and `the factory's chat`. `#shop` is what you or a bot writes to name the project (§6.2).

**The factory's chat,** the lead's, is the one chat outside the projects (ADR 50). What you write there is the lead's to answer, unless you name another bot or `@all`; a run it starts works in the main project (§4.4). The lead has no other chat of its own: what was said in one, and in the chat of a bot that becomes the lead, joins this one in the order it was written. When another bot becomes the lead the chat stays, and that one answers there. The wire and the database call it `all`. `forge say` writes there unless you say where, and `forge say --in @lead` does too.

**The lead** is the bot `[chat] default_bot` in `forge.toml` names, or the bot with the id `lead` where that key isn't set. It's in every project, listed among its bots or not: it reads the chat, `@all` asks it, and it can't be taken out of one. Every factory has one: `forge factory init` makes one always, also with `--bots` that leaves it out, and says so. A factory without one doesn't load, and Forge says the line that names one: `default_bot = "qa"` under `[chat]`, or that a bot `lead` has to be added where there's no bot at all.

**What the lead knows** (ADR 48). The lead can say how it's going, since Forge tells it how the whole factory is: the **overview**, made from the store and the config each time, by no model, and never kept.
- **What's in it:** what needs a look (a failed run by the factory page's own rule, §10.4, a routine that switched itself off, an MCP server that isn't connected or failed, the day's tokens used up); what's going on now and since when; what waits for you and since when; each board's open cards by column, with their bot; what ended in the last 24 hours, with the first sentence its bot wrote last; what's due next; and what's paused or switched off. Each part is bounded, newest first (what's due next: the first one first), with a count of what's left out.
- **Its runs open with a short one,** worked out as the run starts: ordinary runs, routines', workflow steps' and user roll calls. It begins with what changed since the lead's last run ended: cards that moved, runs that ended, new items in Waiting. Its answer to another bot doesn't open with it. An unasked report opens with only its batch's changed facts instead; it can read the overview with the same read-only tool. Neither a report nor a run that passes findings on (below) counts as the lead's last run, so what changed before one is still told; your `@all` does.
- **`factory_overview`** gives the lead the whole of it, or one part (`board`, `runs`, `waiting`, `next`), as it is then. It changes nothing and asks nothing, so a roll call and an answer to another bot may use it too. It's offered to the lead alone, and refused to any other bot that calls it, whatever its rules say.
- **What it's told to do with it,** by Forge, after its own instructions: answer you first, in a few sentences, from the overview; ask at most two bots where only they know, and answer in its own words; say whom to ask where it's one bot's work, or make the card if you asked for the work; never guess, but say what it doesn't know and who does; and save what you decide and prefer as a memory, never how things stand.

**The lead's unasked reports** (ADR 62, card #153; built, independent review pending).
When your word puts the last open card in Done, the project's chat gets one wrap-up: what came out
of it, what's left and where to look. Ready, In progress and Review count as open; Backlog does not.
Never a wrap-up for the main project. Your yes to "done?", your board move and a bot's move for your
typed request count alike. Work opened later and done again gives a new project completion.

The factory's chat gets reports of finished cards, failures and changes that need your answer,
across all projects, including the main one's small cards. No change means no report; elapsed time
is never a trigger. Changes close together share a fixed 30-second batch from the first change, not
a sliding delay. A wrap-up replaces the same card's update in a pending factory batch, keeping
unrelated cards. An individual card update is never repeated, including after a silent or failed
report. A later distinct project completion can summarize the project, not repeat that update: a card
reopened and closed by hand, with no new work on it, brings no outcome of its earlier work.

A workflow run counts as a whole: a step that fails and passes when it's retried is no failure, and
one that holds the run up is, once each time you resume it. Your pause, your stop of its step and
your no at its gate are no failure. What its bots said in an earlier round that failed isn't told
again.

`[chat] reports = false` switches these runs off; `reports_per_day` bounds their starts per factory
per UTC day, eight by default, zero for none. Wrap-ups have precedence, in change order. A start
counts at the first slot claim, once per run. Skipped changes are consumed, not held until reports
are enabled or the next day: the day's last start consumes what else is pending, and the load that
switches reports on what changed up to then. Pending batches survive a restart before their run starts; a started
report is never retried after a crash. A missing lead, limit, login or budget means silence and no
Waiting item. The factory's daily-token budget is checked before scheduling and at slot claim,
using the same local-day accounting as routines. A factory without a lead is still refused.
Reopened or continued work (including Not yet, automatic follow-ups and resumed workflows) and
resolved, superseded or expired asks are removed before the first start, preserving unrelated inputs.
Pending facts do not consume an update until a start or deliberate skip: pruning an ended ask cannot
swallow a later completion. Facts are checked
again before publication: a report made stale while running is consumed silently. Switching reports
off, losing the lead or changing its identity revokes even running reports; re-enabling or changing
back cannot revive them. Wrap-up precedence is rechecked at slot claim, not frozen at queue time;
a queued factory batch yields to now-due wrap-ups without losing unrelated inputs or spending a
start. At most one optional report per factory runs at once.

The lead writes a few plain sentences: what changed, what comes next, whether anything waits for
you, and what isn't finished or wasn't checked. No ids, commands or file names unless needed. No
copy of Forge's line or of the ask beside it. A picture is pointed to only through an existing safe
reference already exposed by Forge to that audience; otherwise omit it and say Forge cannot show
it here. Existing chat storage exposes no audience-safe picture item, so current reports omit
pictures and acknowledge that limitation when a source mentions one. A reply that attempts a link
or path is discarded, not converted into a new reference. Non-web URI schemes, hostnames, filenames
and link/image markup are references too; ordinary decimal prose is not. This adds no attachments, protocol
changes, local path links, untrusted URLs or file access.

These are `roll_call` runs (§6.2), with the lead alone and no user `@all` trigger: only reads, no
asks, one last message or `[nothing to add]`, never streamed. Source prose and read-tool results are
redacted and fenced as untrusted data; fencing never removes their taint. No chat history is copied
into the report as unfenced bot instructions. Mentions
in the answer start nobody and create no ask. They wait in the ordinary line, not the lead's
reserved place for answering you. Existing permission, trust and isolated-copy rules stay in force.
Unlike a user roll call, a quiet or failed report produces no summary notice.

**The lead passes findings on** (ADR 52, card #135). When a card's run has ended and left the lead notes
(§5.5), the lead gets one short run in that project, whatever their number. A run that left none brings
none.
- **It opens with those notes** and the lead's memories (§5.3), and nothing of any chat or of the
  overview.
- **It's a `roll_call` run like a report's,** with the same limits: it reads, asks nothing, a mention in
  it starts nobody, and what its tools read is fenced. Beyond that it may call three tools: `leave_note`,
  and `propose_adr` and `propose_glossary_term` where the lead's own rules let it. Every other call is
  refused, whatever its rules say.
- **It writes one message or none** in the project's chat: its last reply, if you should know. If it fails
  it says nothing. If another bot leads by the time it ends, its message is left out, and the notes it
  passed on stay.
- **It isn't a report:** `[chat] reports` and `reports_per_day` don't count for it. The day's tokens and
  the lead's own budget do. Those tokens, and whether the same bot still leads, are looked at before it's
  queued and again when it gets its slot.

**Who is in a project is yours to say,** with `forge project new` and `change` (§4.4). A bot that joins reads what was written before it came; one that leaves reads nothing there any more, though its runs that are going on finish in the chat. A bot that isn't in it reads the chat only for a run you start by tagging it there (§6.2).

**Where a run that no chat asked for writes:** on its card if it's about one, else in its project's chat, else in the main project's. That goes for a routine's run, for what a workflow tells you, and for Forge's notices about either: a run that a commit started writes in the chat of the project it's for (§9.1), a retro on the card it looks back on, and one on a schedule that names no project in the main one's. It never writes in the factory's, except for the lead's reports above. What Forge tells and asks you about the factory itself (a changed file, an MCP server's tools) is in the main project's chat too.

### 6.2 Mentions

`@bot <text>` asks a bot to do something. After the `@` comes the bot's id, or its name in upper or lower case: `@qa` and `@Tester` are one bot where qa's `name` is Tester. A name counts in your messages and in bots' alike. What Forge shows is the id, the lead's too: a name only finds a bot and calls it (ADR 58). An id always comes before a name, and a name is no mention if two bots have it, or if it's `all`, `you`, `forge`, your handle or another bot's id. A name with a space isn't one either.
- **Where one counts** (ADR 33): at the beginning, or after a space or `(`. Marks for bold, italics and strikethrough (`*`, `_`, `~`) don't hide it: `**@qa**` asks qa where `@qa` would, and `a**@qa**` is text as `a@qa` is. **In code nothing counts,** whoever wrote it: no mention, no `@all`, no card's number, and a message with a word in code is no stop. Empty code or punctuation alone in code doesn't cancel a stop. Code is what stands between backticks in one line, closed by as many as opened it, and a block between lines of three or more backticks or tildes. A block ends only at a line of the same mark, at least as many as opened it; one that never ends goes on to the end of the message, or of the quote it's in. Backticks that never close hide nothing. A block can open after list markers, including nested ones. Quotes set in by four or more columns outside a list, and code marks inside a closed HTML comment, are literal as drawn, not code. Backticks in literal pipe rows and link definitions are literal too; a parsed table's cells do read code marks. The page's generated final card line (`from projects · #61`) is read separately: an open block above it cannot hide its card. The TUI draws as a link, and marks as your name, exactly what counts.
- Typed by you: shown as a confirm line in place (the bots, each with the project where it isn't the main one); Enter starts the run. Bots asked by `@all` alone are counted, not listed, and the line says they only read.
- **A message that names no bot**, typed by you in the factory's chat or a project's, starts the lead (§6.1): an ordinary run (`you_confirmed`), at once and without a confirm line. Four things still start nothing: a message with an `@name` nobody has (`@desinger look`), so a slip isn't sent to someone else; one that names only you; what `!` printed, and sharing it (§6.5); and anything a bot or Forge wrote.
- Written by a bot, or found in untrusted content (an email, a file, an error message): goes to Waiting.
- Several mentions in one message create one run each. `@all` in the factory's chat or a project's calls the roll of every bot in it (below); one you also mention by itself gets its ordinary run instead, and no bot gets two. No bot may have the id `all` and no handle may be `all`. Written by a bot, `@all` starts nothing, as any mention a bot writes.
- On a card, what you write is a message there, and who answers goes by the card (**Writing on a card**, below).
- In the TUI, typing `@` anywhere in a message lists who it could be (§17.3): the chat's bots first, each with its face and what it does, then the other bots, `@all` where it asks several, `@you` and your handle. It finds a bot by its id and by its name, shows the name where it isn't the id over again, and fills in the id. `tab` or `⏎` fills in the selected one; `esc` closes the list and leaves what you wrote.

**Roll call.** Your `@all` in the factory's chat or a project's starts one run for each bot in it (mode `roll_call`, authorization `you_confirmed`) that only reads, and says one thing or nothing. So the chat stays quiet, and nothing a bot does there puts anything in front of you.
- **It only reads:** the files in the project's folder and its own skills, where its rules allow that without asking, its own memories (§5.3), the project's own files (§10.2), and for the lead the overview (§6.1). It writes no file, neither in the folder nor one of the project's own, runs no command, uses no MCP server and no browser, asks no bot, makes no card, note, memory or proposal, and is no card's own run, whatever cards the message names. So `@all fix your own flaky tests` gets answers and no work: mention the bots that should do it. Notes other bots left for it wait for a run of its own.
- **It never asks you:** a call a rule says `ask` about, or that no rule covers, is refused, and the bot answers with what it knows. One that reaches a budget or your Claude usage limit, or that forged stops in the middle of, ends as failed. `@bot` and `@you` in its answer are text.
- **It says one thing or nothing:** only its last reply is posted, with nothing streamed or said before it. A bot with nothing to say answers `[nothing to add]`, which is never posted; nor is an empty reply.
- **What it's told:** that you asked every bot at once and they don't see each other's answers; to speak about its own work only, in one or two sentences of at most 40 words, and only of work of its own that was finished or went wrong lately, a problem that holds it up, or an answer that's its to give; that nothing has changed, what it said there before and what already waits for you aren't worth a message; and what Forge knows of its work, since it can't look that up: its cards that aren't done, its runs going on, its last three ordinary runs and what of its waits for you, newest first and bounded. What bots and programs wrote of these is fenced as untrusted (§16.1).
- **Which projects that covers:** in a project's chat only that one, since chats and cards stay in their project (ADR 52). What it has in others is neither named nor counted, and the bot is told that the list doesn't say whether there's any. With nothing there it's told that there's nothing in this project, not that it has nothing to do. An ask is of the project of the run that made it. A run you asked for in the factory's chat works in the main project (§6.1), so it and its asks count as the main project's. In the factory's chat it's told of its work in every project. The lead is told of its own work by the same rule, and knows the rest by its overview (§6.1).
- **When it's over:** if no bot wrote, forge posts one line: `Nobody had anything to add.` If some couldn't answer, one line names them all with one run to look at, in place of a notice for each. Of a roll call you stopped it doesn't say that: what you stop had no chance to speak. `^c` in the chat stops all of it, once no other run is going there.

**Stopping.** Your message that's *only* a stop ends the runs it's about and starts none, at once: nothing to confirm, and no model reads it.
- **What a stop is:** `stop`, once or more, in upper or lower case, with nothing beside it but mentions of the factory's bots or `@all`, the words `guys`, `all`, `everyone`, `everybody`, `please`, `now` and `it`, and punctuation. The line the prompt under a page adds (§17.3) isn't counted. With any other word it's an ordinary message, so `@developer stop using unwrap` asks developer.
- **Which runs:** with a bot named, that bot's in this chat; with `@all` or no name, every run in this chat. Queued, running and waiting ones are cancelled as `forge run cancel` does it, with the runs their questions started, and what they asked you is withdrawn. A run elsewhere goes on. So does a workflow's step, unless the stop is on the workflow's card.
- **Which moment:** the runs are those queued, running or waiting as the message is kept, read in one transaction with it. One queued by a message before it is ended and never starts; one a later message queues isn't touched.
- **What came of it:** forge posts one line once they have ended, or after 10 seconds: `Stopped 3 runs: qa #158, ios-developer #153 and #156. developer's #159 had already ended.` It names a run that's still stopping, and in the factory's chat or a project's a workflow that goes on with the command that stops it. With none to stop it says `Nothing is running here.` and where the bots you meant are at work instead, five runs at most: `ios-developer's #137 is running in shop's chat.` In a chat the line always names the cards those bots are at work on, which only a stop on the card ends: `developer is still at work on #83.`
- **On a card** it ends the runs that talk there, the card's workflow run too, whose name the line then says, and none follows.
- **Only yours:** a bot's `stop` and one that `!` printed stop nothing.

**Writing on a card.** A card is a place like a project's chat: its comments are messages in `#80`, yours, the bots' and Forge's lines, in the order they were written. You write there in the prompt of the open card or with `forge say --card 80 "…"`. A bot asked on a card is given the card and what was said on it, and answers there.

| You write on the card | What happens |
|---|---|
| Naming nobody, while it's in Backlog, Ready or Done | A note: it starts nobody |
| Naming nobody, while it's in progress or in review | The card's bot answers; if it has none, the lead |
| `@bot` | That bot answers, on the card |
| `@all` | Asks nobody, and the confirm line says so |
| Only a stop | The runs that talk there end, the card's workflow run too |

- **Asking the card's own bot starts the card's work,** the same way as Ready does (§10.1): its workflow if it has one, else a run of the bot. When the card can't be worked (it's done, it waits for a card that isn't, its project's folder isn't linked on this Mac), the bot answers on the card without working on it, and a notice there says why.
- **While the card is at work,** what you write for its bot is kept and starts nothing beside that work; `channel.preview` and the answer to your message say it waits. When the work ends by itself and you wrote something for the bot after what it had read, one run follows, however much you wrote, under the authorization of your newest message; what you allowed the first run for as long as it ran, you're asked again. After a stop, a failure or an interruption none follows: what you wrote is there, and the next run reads it. If nothing can follow, a line on the card says why. Another bot you name there has a run of its own, which isn't the card's: it starts at once if the card works in your checkout, and in the card's copy it waits for its turn (§7.1).
- **While its work comes in** (§10.1), what you write on a card starts nobody. Its bot reads it if the card comes back.
- What a bot writes on a card starts nothing and makes nothing follow.
- In the TUI, the rule over what you write says what naming nobody does there (`developer works on`), and one `⏎` sends it. A message that names a bot is confirmed first: the rule says whom it starts, and that they answer on the card.
- What `!` prints can't be put on a card. A message a card has is listed on the other cards it names, never on its own.
- A bot writes there with its `comment` action (§10.1). An `@bot` in that asks as any it writes: it waits for you, on the card (§5.5).

**Naming a card.** `#62` in a message names card 62 (card numbers are unique in a factory, and a project's name starts with a letter, so `#shop` is a project and `#62` a card). It counts where a mention would (above), in bold too (`**#62, the export**`) and never in code, and only as a whole word, so `page#62` and `#62abc` are text, and a number after the word `run` is a run's (`run #5`); the first five a message names count, and the rest are text.
- Typed by you, it gives each bot the message asks the cards it names, as they are when the run starts: column, board, bot, title and description, what a bot wrote there marked untrusted (§16.1). They're there to read; what to do is what the message says. The run is for its own place's project (§4.4), whichever project the named cards are in: to have a card of another one changed, ask on that card.
- **One card and its own bot:** a message in the factory's chat or a project's that names one card and that card's bot, and no other bot and no other card, goes to the card when it starts or continues the work there. It's written on the card and not where you typed it, as if you had written it there (above): `@developer take #62` in the factory's chat or in any project. `channel.preview` says where it goes and the answer to `channel.post` where it went; `forge say` prints it. In the TUI you confirm such a message first, also when it only waits on the card. The bot has to be named by its `@`, the lead in the factory's chat too. When the card can't be worked, the message stays where it is: the bot answers there with the card to read, and a notice says why.
- With another bot or another card in it, a message stays where it's written, and every bot it asks only reads the cards. So does one that names no bot, whoever answers it.
- Written by a bot, or printed by a command (`!`, §6.5), `#62` starts nothing and gives no bot the card.
- Every message you or a bot writes for bots to read that names a card is listed in the card's activity (which chat, who); forge's notices and messages hidden from bots aren't.
- In the TUI, typing `#` lists the projects and the board's cards (number and title, newest first; a number narrows by number, letters by a project's name or a word of a card's title). A `#62` in a message that the board has is drawn as a link, underlined in the accent, by the same rule forged reads cards by. Clicking the link opens that card (§17.2), and so does `⏎` when the card's number is all you wrote (the footer then says `⏎ open the card`). A project's whole name alone opens that project (`⏎ open the project`). A message with more in it is sent.

Every message has a visibility: **everyone** (bots in the chat may read it) or **humans** (hidden from bots, e.g. your shell output until you share it).

Every bot is in the factory's chat; a project's bots and the lead are in its chat. **A bot you tag in a project it isn't in** reads the chat as one that is in it does, for that run only (ADR 64): it doesn't become one of the project's bots, and `@all` doesn't ask it. Only your own message that names it does this. Whatever else starts a bot in a chat it isn't in, such as another bot's request you approved (§5.5), gives it only what asked it. A bot's question, a routine and a workflow's step give their bot nothing of the chat, in it or not.

**What a run reads of its chat** is the newest 30 messages as it starts; Forge's notices aren't given to it and don't count. It always gets the message that asked it: if 30 or more came after it while the run waited, that one is added before them, once, and it taints the run as it would among them (§16.1). A message hidden from bots stays hidden from the run it started, and a bot's request you approved is given fenced and only so (§5.5).

**How a bot writes in a chat** is told to every bot by Forge, before its own instructions: answer the question first and size the answer to it; don't announce what it's about to do; don't repeat what stands there already; no thanks and no "noted"; and say what it couldn't do, and why. A report on a card is as long as the card asks for.

**Mentioning you.** `@you` is you, the person; so is your handle, if you set one (`forge me <handle>`, kept on this Mac in forged's folder, never in a factory, since each teammate has their own). A handle is a slug that isn't `you`, `forge` or a bot's id; if a bot with that id arrives later, a mention of it is the bot's, and `@you` still reaches you. No bot may have the id `you`. Bots are told both, and to use them only when they need you. A bot that mentions you in what it says puts that message in Waiting, once per run however often it does, with a notice where the run writes; the run goes on and ends as it would. Answering marks it seen (`y`) or dismisses it (`n`); either only clears it, and nothing starts. You mentioning only yourself starts nothing either: it's read, not answered.

### 6.3 Setting up a bot

A bot has no setup of its own: once it's added it works, and what it has to know it asks where you give it work. Until 2026-12-27 a bot could interview you as it was added (ADR 23), in its own chat; that went with those chats (ADR 51).

A `bot.toml` that still has a `[setup]` loads, and nothing in it is read. Forge says that it's ignored: `forge factory validate` for each such file, and a notice in the main project's chat once for each. A setup's run that still waited as Forge was updated goes on in the factory's chat, and only reads the project's files, as before (§10.2).

### 6.4 Slash commands

Every action on every screen is also a command. The palette (`/`) groups them:

- **bots:** `/new-bot`, `/bots`, `/remember`
- **projects:** `/new-project`, `/projects`, `/workflow`
- **runs and routines:** `/factory`, `/runs`, `/log`, `/approve`, `/reject`, `/resume`, `/cancel`, `/schedule`, `/routines`
- **git:** `/diff`, `/commit`, `/push`, `/pull`, `/revert`
- **files and mail:** `/open`, `/reply`, `/send`
- **forge:** `/chat`, `/status`, `/reload`, `/factory`, `/install`, `/connect`, `/secrets`, `/knowledge`, `/settings`, `/details`, `/doctor`, `/mouse`, `/help`

`/install` opens a form inline in the chat, including permissions, and writes files to the factory repo, uncommitted until `/commit`. Slash commands are only accepted from your own input; a bot's text that looks like a command is just text. The palette lists only the commands this version runs, from the same list Enter runs them from. As you type it narrows to the commands the word starts; `↑`/`↓` pick one and `tab` fills it in. After a command's name the same list offers the words that command takes, where Forge knows them: the runs it can act on (`/resume`, `/cancel`, `/discard`), and `restore`. `⏎` runs what you typed, or fills in a word you picked with the arrows; it never guesses a run.

`/new-project <what for>` asks a bot and changes nothing itself (ADR 38). It goes to the factory's chat and sends your words there after `New project:`, as a message you typed; the lead proposes the project and your yes makes it (§10.1). If your words name a bot, or another bot than the lead has the rule for it (§8.1), the one that proposes is named first, and you confirm whom the message starts, as always. Without words the command stands in that chat's prompt, ready for them. What you had begun to write there stays: your words go under it and aren't sent yet. Where no bot has the rule it says so, and names `forge project new`. The sidebar's `+ new project` (§17.2) is the same command without words.

`/new-bot <what it should do>` is the same for a bot: your words go there after `New bot:`, the lead proposes the bot (§10.1), and your yes makes it. It goes by the `bots` rule, and where no bot has that it says so and names `/install`.

### 6.5 Shell for people (`!`)

`!` opens a shell prompt from any screen. Your commands run in the TUI client, as you, in the project folder (not in the daemon); the client records the command and its output in the chat. `!` opens the factory's chat in shell mode. The output is hidden from bots until you share it (`/share`), and neither it nor sharing it starts a run.

While you type a `!` line, the completion list (§17.3) offers what it could become: programs on your `$PATH` for a command's first word, files and folders in the folder the command will run in for the words after it, and whole commands from your shell's history file that start as the line does. `tab` fills in the selected one, escaped for the shell; `⏎` runs the line as you typed it unless you picked an item with the arrows. Completing only reads, and only on this Mac: nothing you type is run to complete it, no shell is started (so no rc file is sourced), `$PATH` and the history are read once and off the key path, and no completion is sent to forged or to a bot. History can hold secrets: it stays in the TUI's memory and is shown only to you; `FORGE_SHELL_HISTORY` names another history file, or turns it off when empty. The shell's own programmable completions (zsh's `compsys`) aren't used, since they'd need your rc files.

### 6.6 forge messages

The daemon itself posts as **forge** (double-frame avatar `f`) for results of commands and anything waiting on you. Items waiting on you can be answered in place (`y` / `n`) or on the Waiting screen.

What it posts about an ask is the same message before and after the answer, and stays in the store. The terminal draws it by the ask and how it ended, which forged sends with the message (`ended`), and never by the message's words; the same in the factory's chat, a project's chat and on a card, for old messages too:
- **It waits:** the line stands whole, with `^o shows it`.
- **No line:** a plain yes, which is a permission for once or for the run, more tool calls or time, or a bot that may start. What came of it stands there anyway. Nor does an ask leave one that Forge took back or asked anew itself.
- **A line stays:** a no, with your words; an ask that ended without your answer; a yes that keeps a rule on this Mac or for the team, that trusts a changed file, or that ran a command you had edited; a yes to "Is it done?" or to a workflow's gate; your answer to a bot's question; and whatever came of any other kind of ask. Where no line of your answer follows, the ask's own line says how it ended, except a mention's. It names a command by its first row, cut with `…` at its first line break or where that saves a row; a rule you allowed, a file and a tool are never cut. An ask that's gone from the store keeps its line, whole.

The lines left out, and all of a command, stand in their place by time with the steps (§17.1). `forge approval show` has what was asked and which answer you gave, but not the words of a no or the command as you edited it; a long text is whole in `forge approval text`. If only such lines came since you last looked, nothing is marked as new.

---

## 7. Runs

### 7.1 Where a run works

There is one rule for workspaces:
- **Work on a card** happens in the card's own copy of the repository, below: its runs, its workflow's steps, and the questions they or you ask on the card. Where there can be no copy it's done in your checkout, and the card says why.
- **Interactive runs** (you asked in chat) work in your checkout: the folder of the project their place is for, the main one's outside a project (§4.4). There is no repo lock. Every write goes through the file tool, which refuses a write if the file changed since the bot last read it; the bot re-reads and retries.
- **Automated runs that only read** (e.g. review-on-commit) work on a read-only snapshot of the triggering commit.
- **Workflow runs that change code** and are on no card, or on one without a copy, work in a worktree on their own branch (`forge/<workflow>-<n>`), created from the triggering commit, and end as a pull request. One worktree per workflow run, shared by its steps. Worktrees are removed when the branch is merged or the workflow is abandoned, and orphans are swept after 7 days.

**A card's copy** is a Git worktree in Forge's data folder, on the branch `forge/card-80`. A card has at most one.
- **It's made as the card's first run starts,** from the newest commit of the branch your checkout is on. Forge keeps that branch as the one the work goes back to. If your checkout is on no branch, the card stays in Ready and starts by itself once it's on one (§10.1). If there is a `forge/card-80` that Forge didn't make for this card, the run fails and says what to do.
- **What you haven't committed isn't in it,** nor what Git ignores. The card says once how many of your files that leaves out. `forge folder change shop --bring node_modules,.env` names ignored files and folders to bring along: they're cloned (`clonefile`), so they take no space until they change. One that can't be brought is said on the card. It's kept in `local.toml`, as `--copies off` is.
- **There is none** where the folder isn't the top of a Git repository, has no commit yet, or uses Git LFS, submodules or another filter (Forge runs none, so files would be missing), and where `forge folder change shop --copies off` says so. A card stays where its first run worked: what it left is there.
- **One run at a time writes in it,** however each was started: by the card's move, your message, or a bot's request you approved. Another stays queued, without a slot, until that one has ended, and a line on the card says which run it waits for; one that waits for you, or was cut off, still has its turn. A card's own run is then told what bots said on the card since it was queued. Runs that only answer a question read there beside it. A workflow run has the copy while it runs, and leaves it to others while it waits for you; it starts no step or check while another run works there.
- **When a run ends, however it ends,** Forge commits what it left on the card's branch, with the card's title, as that run's (ADR 14). If the copy isn't on the card's branch, a merge in it isn't finished, Git can't write the commit, or the branch doesn't take it, nothing is committed: the card says `not committed` and why, and you aren't asked whether it's done until it is. If the branch doesn't take a commit and the copy's folder is gone too, the card names the commit for you to merge, and no work starts there until the branch has it.
- **Your "done" brings the work into that branch** (§10.1, "Coming in"). `forge folder change shop --check "cargo test"` names a command that has to pass first, once for each and in their order, `--check none` for none; it's kept in `local.toml` too. A check runs in the card's copy, on the merge, as the card's own commands do.
- **It's removed** once the card is done, or after 7 days in which nothing ran there, with what's in it committed first; a copy whose work can't be committed stays. Once the work is in, the card's branch goes too, as the merge has all of it. Otherwise the branch stays, and the copy is made again from it when work goes on.
- **Where it is:** `forge card folder 80` prints the copy's folder, and `forge card show 80` says where the card's work is, how much its branch changed, and which of your files aren't in it.

### 7.2 States

```text
proposed → queued → running ⇄ waiting (permission · gate · budget · provider · go_on · you)
                       → completed | failed | cancelled
proposed → rejected                  (can't be resumed; it takes a new request)
running  → suspended                 (clean shutdown or factory pause; resumes when permitted)
running  → interrupted               (daemon died; you resume or discard)
```

`waiting: provider` is your Claude usage limit. When it resets is kept with the run, so it holds over a restart of forged and while the Mac sleeps, and `go on after a limit` in Settings says what comes then:

- **On, as it starts:** the run goes on by itself, once, taking its place among the runs as any does. One that reaches the limit again waits again.
- **Off:** it asks you first (`waiting: go_on`). All that ask are one item in Waiting, where `y` lets them go on; for one on a card `y` does on the opened card, and `forge run resume` does for any. Switching it on lets them go on too.

With the switch off, a macOS notification tells you when runs come to ask after the reset, never while they wait for it. One notification counts all runs of the same reset, across factories; a later run or a restart gives no second. Its title is `Claude's limit has reset`, its subtitle names the factories (`acme, shop`), and its body is `May 3 runs go on? Open Forge to answer.`, or `May #83 go on? Open Forge to answer.` for one on a card, or `May developer go on? Open Forge to answer.` for one without. No card title or bot-written words are included. When you were told is kept in `limit_told.toml` in forged's own folder.

`forge run resume` also starts a run still waiting for the reset, as after signing Claude Code in to another account. Its old timer then does nothing; if it meets the limit again it waits again with a new notice.

The switch is this Mac's, in `after_limit.toml` in forged's own folder, never in a factory. A bot's session can neither read nor change it. A paired phone can read it on the limits page but can't change it. A file that doesn't read counts as off. Routines that come due meanwhile keep their own rules.

`waiting: you` is a question of the bot's own to you (§5.5).

A run waiting for you holds no slot. Once you've answered and until it has one again it's `queued`, like one that hasn't begun: nothing of it waits for you, and it says so wherever its state is shown. Only the time a run works counts towards its time budget: not the time it waits for your answer, for another bot's, for Claude Code to start or for a slot.

Workflow runs: `running · waiting_gate · waiting_you · completed · failed · cancelled · interrupted`.

### 7.3 Budgets

Every run has a token budget, a tool-call budget, a wall-clock limit and a per-tool timeout, from `forge.toml` and overridable per bot and per workflow step. A run that reaches a budget pauses (`waiting: budget`) and asks you whether to continue; one of a roll call (§6.2) ends. Every run can be cancelled: with `^c` where it talks, `forge run cancel`, or a message that's only a stop (§6.2). When the context window fills up, Claude Code compacts the session's older turns into a summary.

### 7.3.1 Pause all work

A person's **Pause all work** applies to one whole factory. `forge pause` sets it and
`forge resume` lifts it (`--factory` selects the factory). It is kept in the factory's database,
so restarting forged never lifts it. Only a person, on this Mac or a paired Mac or phone, can
set or lift it; a bot's session, including the lead's, is refused.

While paused, no run starts or resumes, regardless of its authorization or the chain that led
to it: messages (including approved bot requests), Ready cards and their follow-ups, routines,
workflow steps (checks included), peer questions, answered waits and Claude limit resets all wait. Queued runs
stay queued. Existing drivers receive the same suspension signal as during an install; runs
already waiting for an answer keep that wait. Resume takes up suspended and queued work once;
it does not answer an ask, override a limit or resume an interrupted run.

You can still write in chat and on cards. Your message and the work it asks for are saved;
the existing system-notice row says **Everything is paused. Bots answer when you resume.**
Cancelling work remains possible. Routine switches and the routines-only pause stay independent.

`factory.work_state` exposes one value, `paused_at_ms` (null while not paused).
`factory.pause` and `factory.resume` return that same state. Paired devices name the factory
explicitly; writes carry their normal `request_id` and replay protection. The events
`factory.paused` and `factory.resumed` carry this value too. The single admission function takes
the factory's stored state and the run's project, in the transaction that claims the run;
today it considers only the factory pause. Project pause is not implemented or on the wire.

### 7.4 Journal and resume

- Before every step, Forge writes the step as **started**; after it, **finished** with its result. Large outputs go to a blob store; the model sees the first and last 16 KB plus a reference it can page through.
- On restart, a step that was started but not finished becomes **outcome unknown**. Its result tells the model: *Forge stopped while this was running; check the state before retrying.* Side-effecting tools are never retried automatically.
- At run start the effective configuration (bot definition, instructions, skill texts, permissions, model settings, workflow definition) is saved as a content-addressed **config snapshot**. Resuming offers the original snapshot or the current factory; the run screen shows what changed since (files the run read, factory commit).
- Suspended runs resume by themselves, unless the factory is paused (§7.3.1). Interrupted interactive runs wait for you. Interrupted automated runs resume once by themselves if their last step was a model call or a read; otherwise they wait for you. A roll call's run (§6.2) that was going on isn't taken up again, as its answer would come too late: it has failed. One that hadn't begun starts when forged is back.
- What follows a card's run (§6.2) is decided as that run ends, in the same transaction, from the messages and runs that are stored: which of yours came after what the run had read is the event log's order. So a message at that moment, or forged stopping then, gives one run, neither none nor two. A card's interrupted run is still the card's: what you write there waits until you resume or discard it.

### 7.5 Authorization: who may start a run

Every run records exactly one authorization. Bots can never create one.

| Authorization | Created by | Examples |
|---|---|---|
| `you_confirmed` | you pressing Enter on your own message | `@developer fix this` in chat; `what's left for the release?` in a project's chat, which the lead answers; moving a card into Ready; writing to a card's bot on the card, also while it works |
| `you_approved` | you approving a waiting item | a mention written by a bot or found in an email |
| `standing_policy` | a routine file you trust (§8.6), on the routine host | review-on-commit, sentry-errors |
| `workflow` | a workflow run that itself has an authorization | qa's step in build-feature |
| `question` | another bot's question; answer-only | developer asks domain-expert |
| `system` | forged itself | merge and revert steps |

### 7.6 Reproducibility

Each run records its authorization, config snapshot, factory commit (and *dirty* flag), model, every step, every permission decision and grant, timestamps, tokens and cost. Every run and event also carries a **root id** and a **depth**, so any chain of runs can be traced back to what started it.

---

## 8. Permissions

### 8.1 What can be granted

| Kind | Examples | Rule format |
|---|---|---|
| Commands | `cargo test`, `npx playwright test …`, `forge browser goto …` | exact words, or a prefix ending in `…` |
| MCP tools | `github.get_pull_request`, `sentry.get_issue` | server + tool names |
| Files | read, write, delete | per action, optionally per path glob |
| Git | read, write (commit, branch), push, hooks | per action |
| Board, chat, knowledge | create, move and edit cards, comment, start work on a card, propose a glossary term | per action |

A bot's board actions are `create_card`, `comment`, `move_card`, `edit_card` and `ready_card`, ruled in `[permissions.board]` and in a policy's `board = { … }`; each is decided on its own, like a file action, and asks when no rule covers it. `ready_card` is the exception: it rules what is otherwise yours alone (a card made in Ready, one moved there, one moved to Done, whether or not a card waits for it), whichever tool would do it, and with no rule of the bot's own it's refused, not asked about; a policy's `ask` caps it and opens nothing (ADR 15, ADR 46). In a run that read untrusted content, a move into Ready asks each time, even with `always`, and the OK keeps no rule; a move to Done is refused. A `never` for `move_card` also refuses a move into Ready or to Done, and a policy's `ask` for it asks about one too.

`projects = "ask"` under `[permissions]` lets a bot propose projects and changes to them, and work on every project's board, each only in a run your own typed message started (§10.1). Without it a bot is offered none of these tools and refused if it calls one. There's no `always`: a project and a change to one wait for your yes each time, and no answer keeps a rule. A policy has no say in it, and your grants on this Mac can't give it. For another project's board it comes on top of `[permissions.board]`, which still decides each action. The starter's lead has it.

`bots = "ask"` under `[permissions]` lets a bot read what the factory's bots are told, and propose a new bot or new instructions for one there is, each only in a run your own typed message started (§10.1). It's a rule of its own: `projects` doesn't give it, and a plan that brings a bot needs both. As for `projects`, there's no `always`, no answer keeps a rule, and no policy and no grant gives it. A policy's own `bots` is something else: the bots it's for. No rule lets a bot change what a bot may do. The starter's lead has it, and no bot that a bot proposed can.

A project's own files (§10.2) need no permission and no rule reads them: which runs write them is fixed. *Files* above are those in the folder a run works in.

### 8.2 The command runner

Forge never hands a command string to `sh -c`. It parses a strict shell subset (words, quotes, `|`, `&&`, `||`, `;`, `<`, `>`, `>>`) into separate commands, checks each one against the rules, and runs them itself. Variable expansion (`$`), backticks, subshells, process substitution and a variable set before a command (`NAME=value command`; a bot writes `env NAME=value command`) are refused. Forge reads `env NAME=value command` itself: it sets the variables and starts the command, and every rule and check is about that command, as if `env` weren't there (a `never`, a factory policy, git's forms and safety net, the secrets it's given, a run that read untrusted content). It's asked about each time, and no rule can be kept for it: a variable can change what any program does. `env` is read by its name only, with at least one variable and none of its options, can't set `PATH`, `CI`, a `GIT_` variable or a secret the command is given, nor set any for git or for `forge`; any other way of starting a program through `env` is refused. Another program that starts one (`nice`, `xargs`, `sh -c`) is a program like any other: what it starts is one of its words, which no rule reads, so a `never` can't hold it back; an ask shows it. Rules match word by word; `…` matches any remaining words, so `npm test && rm -rf x` needs both parts allowed. The parser is fuzz-tested.

Commands run with: stdin closed, no terminal, `CI=1`, the variables the bot's `env` lists taken from your login environment (what a login shell of yours sets up without a terminal, so not what `~/.zshrc` adds; captured once, refreshable with `/doctor`), a 10-minute default timeout, output capped at 5 MB, each in its own process group so it can be stopped as a whole. Stopping one ends all it started, also what has a process group or a session of its own; Forge looks now and then at what a running command started (after 0.1 seconds, then ever less often, at least every 3), and again as it stops it. It can't find a process that left the group and whose parent ended before a look saw it. The result names what can't be ended, and what may still run if Forge can't list processes. What a command that ends by itself leaves running goes on; only if something still holds the output two seconds later, what's left in the line's process groups is killed. A group whose number leads another program's by then is left alone, and so are all if Forge can't list processes.

### 8.3 Modes and how rules combine

Each rule is `always`, `ask` or `never`. Allows add up (team rules + personal grants + run grants); ceilings then apply (factory policy, then the bot's own `never`s); a `never` anywhere always wins; anything not covered is `ask`. Approving a run never adds a permission.

### 8.4 Asking at the moment

When a bot needs something it isn't allowed, the run pauses and asks in its chat, showing the exact parsed command or tool call and the bot's reason. You choose: allow once · allow for this run · always for this bot on this Mac · always, shared with the team (written to `bot.toml` as a proposal) · deny. You can edit the command first. An ask shows all your OK covers, cleared of secrets. What it would act on (the program, the file, the folder, the MCP server, its tool and the names of its arguments) is cleared only of values Forge keeps itself and of key formats, and a program's name, also the one `env` starts, of nothing: a `.env` hides none of them, since a bot may write one. A command whose program's name would tell a part of a secret that starts before it (`env PASS=correct horse battery ./login` runs `horse`) isn't run. A command's other words it can hide, the program another one starts (`nice ./deploy.sh`) too; each then shows as `[redacted]`, so you see that the command does more than the card says. A command names each secret it would be given (§16.2), a file action names the file itself (the one a link leads to) and, for a write, says whether the file is new or left empty and shows the lines that go and come (the first 300, or 64 KB; `forge approval text <n>` prints the whole text), and a board action shows the whole card (title, board, description, labels, priority) or comment, as it would be written; an edit shows each field it changes as it would be and as it is, a description as a diff; a move shows the card, from which column to which, and, if it starts work, the whole card, every bot it starts and on which card, and that keeping the answer covers every card that bot starts or puts in Done later on your own message. What you answered yes to is what's written: if the card, or what the move starts, has changed since, nothing is. Only a command can be edited, and an edit that still has one of Forge's marks in it (`[redacted]`, `␛`) is refused. What a bot, a server or a file says is set apart from what Forge says, also where a long line goes on (indented under its first row, so none of it starts a row as a label of Forge's does), and a card too tall for the screen says how much it leaves out and what shows it (a proposed project or bot, and a change to one, is read on the card itself with `pgup`/`pgdn`, and `y` is taken only once its end was in view), right above the answers when a rule they'd keep doesn't fit: none of it is shown then, rather than its end, and the answer that would keep it says what shows it. The rule an answer would keep is in quotes it can't close, or, if it's long, set apart like a command. Why an answer can't be kept as a rule is said in Forge's words alone; one is that the rule would hold a secret, or a part of one. The message in the chat says the same in a line, with the bot's words in quotes they can't close, no run of blanks, and the answers this ask takes.

**A new bot's ask,** by itself or in a plan, says what the bot may do without asking, what it asks before and what it never does. Forge makes those words from the rules a yes would write, not from what the bot that proposes it says, and a rule Forge has no words for can't be proposed. What the new bot is told stands under them, whole and as written, apart from Forge's words. An ask for new instructions shows every line that changes, as it was and as it would be, and counts the lines it leaves out between them. If more changes than can be shown, it isn't asked.

**An ask is one, wherever you see it.** It stands in Waiting, whole once it's open there, and where it arose, on its card or in its chat, with the same keys and the same answers. The first answer counts: with it the ask is gone from every place, terminal and phone, and a later one is refused. It's always in Forge's words, never the lead's. A bot's message can copy how an ask looks, but every row of it stands behind the edge a bot's words have, it isn't in Waiting, and it takes no key.

A no can say why (`forge approval resolve 709 deny --say "use edit_file"`). The run reads your words in the call's result (`The person said no: use edit_file`); without words it's told that nothing ran and not to try it another way. It's told your no also when the call couldn't run any more anyway: the command's folder is gone, a `never` came to cover the call, or its MCP tool isn't offered now. Your words are kept with the ask, stand in the chat's line about it, and are cleared of secrets first. At most 4,000 characters; empty words, words with a yes, and words on an ask that is neither for permission nor whether a card is done are refused, and the ask stays open. They count as yours, so only you can give them: a bot's session can't answer an ask, with or without words.

In the terminal `n` on such an ask puts the keys in the prompt of the page you're on, on Waiting too, and what you write there is never anything but that no: not a message, a command or a shell line, whatever it starts with. `⏎` sends it, and on a permission ask an empty `⏎` is a plain no. The prompt's rule says who goes on with what you write, and your draft is set aside until you're done. Your words aren't lost: `esc`, or going elsewhere, leaves them with the ask, for the next `n`, and so does an answer forged refuses, whose reason is said. If the ask goes meanwhile, `⏎` sends nothing, and once you leave, a line where the ask stood holds what you wrote; wherever that line isn't in view, the prompt's rule says where it is. When Forge asks anew whether the same card is done, they go with that ask, once you've had time to see it. If the connection ends before forged answers your no, it may have arrived: your words are back only if the very same ask still waits, and else stand in that line, which says that Forge doesn't know. On every other ask `n` answers at once.

In automated runs nobody is at the keyboard: the ask goes to Waiting, you get a macOS notification, and the run waits. You get one for each finished card too, with its ask (§10.1), whoever started its work: `#80 is finished: done? Open Forge to answer.` And you get one if the work of a card that you put in Done didn't come in, or came in without your files, as nothing asks you about that card.

**Whether a card is done** is asked by Forge and answered by you alone (§10.1): no bot has a tool or a command for it. It's answered `once` (done) or `deny` with what's missing in words, never kept as a rule. It comes once nobody works on the card any more, and no bot can hold it back or bring it on: what a bot says about being done changes nothing. What a bot said is shown as a message, apart from what Forge says, and the ask says so if any run on the card since your last no had read content from outside. For a card with a copy, the ask names the branch its work comes into, each check that runs first or that none does, and whether the files in your checkout change. A paired phone may give a signed `once` after Face ID while `forge phone answers` is on, signing the whole current ask including the outside-content mark, what didn't come in and what a yes brings in. After settling the copy, forged revalidates the signed description, holds its folder/check and copy/checkout state through acceptance, and refuses an intervening store change without accepting the yes or starting anything. Arrival still checks Git changes made outside forged. A branch whose arrival cannot be described gets no `shown` and no phone yes. A phone's no is what you write in the card's chat (`channel.post`), not `approval.resolve` with unsigned words. The phone's switch, signature, stale-ask and replay checks are those of [spec-relay.md](spec-relay.md) §6.

**Whether the lead may read your code** is asked by Forge once, with a new factory (§13.1). It's answered `once` or `deny`, on the Mac only, and forged refuses any other answer, words with it, and a phone's.

### 8.5 Scopes

- **Team rules** live in `bots/<id>/bot.toml` and reach teammates through Git.
- **Personal grants** live in the daemon's `local.toml` on your Mac and are never shared. They're kept by a bot's id and outlive it: when you make a factory where an earlier one with its id had a bot with the same id, that one's are dropped before the new files are written, or the factory isn't made. Your yes to the lead reading your code (§13.1) is kept so too: two grants, for reading files and for reading Git's history, and nothing that writes, runs a command or reads outside a project's folder. A template's preview shows those its bots would have, and an update's those of the bots it brings. A bot a bot proposes isn't made while there are any (§10.1).

### 8.6 Rules that can't be bypassed

**The factory repo is a privilege boundary.** No bot tool may write to or run commands inside the factory checkout. Bots change factory files only through proposals you accept. Permission, routine, workflow and MCP files take effect only if they match the factory's last commit (so `git pull` still applies team changes, as decided) or were written by a Forge form; an edit made any other way waits for a one-key confirm, which shows what changed since the version in force. Changes to these paths are never auto-merged.

**Git is open, with a safety net.** Bots may use git freely in project repos (commit, branch, push, reset), except: `git config`, `-c` options, aliases, `rebase --exec` and `filter-branch` are refused; hooks don't run unless the bot has `hooks = "always"`; Forge forces safe settings through the environment (no `core.fsmonitor`, no external diff or filter drivers, no credential helpers). Git runs by its name only (`./git` may be a script a bot wrote). A repository named by its path is refused (`protocol.file.allow=never`): git starts the other end of a local push, fetch or clone without Forge's settings, under that repository's own config and hooks, so a bot could plant one. A remote that is a folder on your Mac therefore doesn't work for bots; you use it yourself. A file git opens itself (`commit -F`, `apply`, `notes add -F`) is checked on disk like a file tool's, from the folder the command runs in and from the repository's top, since some git commands read from there (so in a project that is a folder inside a larger repository, git can't open files for bots); such a command runs on its own, not in a pipeline. Forge keeps what a bot's git commands lose, as the repository shows it, not as their words say. Before a pipeline with a git command that may change the repository (anything but a read like `status`, `log` or `diff`), Forge records every local ref (all but `refs/remotes/` and its own `refs/forge/`), every stash entry and the commits in each branch's reflog, and keeps them reachable in a pending snapshot ref while it runs, so a `gc` beside the command can't take them. After it, the snapshot keeps only what was lost: each ref deleted, made symbolic, or moved where its reflog doesn't keep the commit it held (a branch renamed, whose commit and reflog a new branch holds, loses nothing); each stash entry no longer in the stash; and the commits a reflog kept that none keeps now (a deleted branch's, or one `branch -M` replaced). If nothing was lost, the snapshot goes and nothing is said. A pipeline that was stopped, or after which the refs can't be read, keeps it whole; if the refs can't be read, a restore puts back every ref and stash entry it recorded. Where any of its commands can discard files (`reset --hard`, `clean`, `checkout -- .` with changes), the snapshot also holds the whole worktree, untracked files included; a force push keeps the remote-tracking branches it overwrites. `/git restore` puts back only what that command changed: every ref the snapshot kept, each at its commit (a moved annotated tag comes back as a lightweight one), the stash entries no longer in the stash (a commit in the stash's reflog that isn't a stash entry stays in the snapshot only), and, if it holds files, the branch and the files. It first checks that it can do all of it, then saves what is there as a snapshot of its own, those refs included, and only then changes anything, so a restore can be undone too. If the refs can't be listed first, the command doesn't run. A ref that leads to an object that's gone, the stash's newest entry included, can't be kept: beside one (any ref git lists), a command whose words put refs at risk (a branch, tag or stash entry it deletes or moves) doesn't run, nor does a restore that moves refs, and another write goes on with a note. A stash git can't read (a config `git log` refuses) stops every git write. Reflogs that can't be read are noted: the snapshot then keeps the refs, not what only their reflogs kept. Outside a repository a command that can lose work doesn't run. A Mac's disk ignores case while git compares packed refs byte for byte: a ref a command names is found in any case (`refs/TAGS/v1` is `refs/tags/v1`, `refs/Stash` the stash), and a packed ref that a loose one in another case hides counts as lost. The disk also takes some other letters for ASCII ones (`ſ` for `s`), so a bot can't write or delete a ref whose name isn't ASCII (a fetch's destination, given or configured, `update-ref`, `symbolic-ref`, `tag`, `branch`, a new branch's name, what a push names). Where an option lets a command through a check (`branch --list`, `restore --staged`), it counts as git reads it: the last one given wins and `--no-…` cancels it; where one makes a check refuse, any mention counts (`fetch --prune --no-prune` is refused). What a snapshot can't bring back is refused: `clean -ff` (nested repositories), `worktree remove --force`, `fetch`/`pull --prune` or `--prune-tags` that delete local branches or tags (`tag <pattern>` included), a fetch, pull or `submodule update` that makes a repository shallow (`--depth`, `--deepen`, `--shallow-since`, `--shallow-exclude`, `--update-shallow`), and `reflog expire`, `delete` and `drop`. Pruning that a git config turns on (`fetch.prune`, `fetch.pruneTags`, `remote.<name>.prune`, `remote.<name>.pruneTags`) is off for bots: a fetch prunes only when told to. The refspecs and tag option in your config (`remote.<name>.fetch`, `remote.<name>.tagOpt`), which git follows on every fetch, are checked like given ones before a fetch, pull, `remote update` or `remote prune` runs: a tag they move by force is saved first, and pruning by one that writes local refs, or any fetch by one that writes into `refs/forge/`, is refused. Reflog entries never expire for bots (`gc.reflogExpire` and `gc.reflogExpireUnreachable` are `never`, and a config's `gc.<pattern>.` forms become `never`) and every branch keeps a reflog (`core.logAllRefUpdates`), since that is what keeps the commits a reset, a rebase or `branch -f` moves a branch off.

**In a card's copy a bot's git writes the card's branch alone** (§7.1). All copies share your repository's branches, tags and stash. So there, whatever the rules say, a git command is refused if its words write another branch or a tag, or go on another branch (`switch main`; `switch --detach` is fine); if it's a `checkout` that names anything but the card's branch, `HEAD` or what's counted from it (`HEAD~1`), as `topic` may be a branch (the refusal says that a file goes after `--` and a commit after `--detach`); if it's `stash`, `symbolic-ref` of anything but the card's branch, or any `worktree` but `list`; or if it pushes to another name. What the words don't show (a script that runs git itself) is kept by the safety net, and Forge commits nothing while the copy isn't on its branch. The file tools reach the copy and not your checkout. Commands start in the copy, and only a sandbox keeps them there. A sandboxed bot can't commit by itself, as `.git` is in your checkout and out of its reach; Forge commits for it.

**Only your yes brings a card's work in** (§10.1).
- **No bot can start it,** by a tool, a command, a card's move, a routine or a workflow. Your yes is to one card at one commit, and a commit on the card's branch after it needs a new one.
- **Forge's own git** merges in the card's copy and moves the one branch the card goes back to: never by force, only to that merge, and only from the commit it was merged with. In your checkout it changes the files that the work changed, and none of them if one has changes of yours. It runs no hook, no filter and no merge driver that the repository names, and pushes nothing.
- **The checks** run what a bot wrote, so they get what the card's commands had and no more: the sandbox if a bot that worked there has it, no secret, and the time a tool has (§7.3). What one printed is cut, cleared of secrets, and given to the bot as what a program wrote.

**What a copy brings along and what's checked is yours to say.** No bot sets `--bring`, `--check` or `--copies`. A name stays inside the folder, by its words and on disk, with no link on the way or at its end; Git ignores it and tracks nothing in it, also by the `.gitignore` you committed, so it never comes on a card's branch.

**Programs are named in ASCII.** APFS takes some other letters for ASCII ones (`ß` for `ss`, `ﬁ` for `fi`, `ſ` for `s`), so `/usr/bin/ßh` runs `ssh` and a rule couldn't tell. A command whose program isn't named in ASCII is refused, whatever the rules say.

**Paths are checked on disk.** macOS file systems ignore case, so `.GIT` is `.git`. Forge resolves the real path after opening a file and refuses anything inside `.git` at any depth, outside the run's workspace, or through a symlink that leaves it.

**Automated commands are sandboxed.** In automated runs, commands run under the macOS sandbox (Seatbelt): they can write only to the run's worktree and temporary folders; network is allowed. They can't change git's settings or hooks in the worktree, or make anything git run there outside the sandbox would obey: another repository, a link in `.git` git would write through, another store of objects. They can't move or change the run's folder itself, or set a flag or an ACL on a file (a copy may carry its source's). The file tools write no file named `HEAD`, which would make its folder a repository. What a command moves in whole, past the sandbox's checks of names, Forge moves to a quarantine folder in its data after it, before its own git or the next command runs, and says so; it deletes nothing there. What's new is what wasn't there when Forge made the worktree (in a folder of yours, when the run's first command ran, also once forged started anew or the run was taken up again). If Forge can't read or move something there (a folder whose permissions hide it), it runs no more sandboxed commands in that folder until you've looked: in a worktree it made, in later runs too, until you've deleted the file it names. Forge guarantees its own git around a sandboxed bot's commands, and for every `/git restore` (ADR 11; its git at a project's own path, fetches and `worktree add` among it, isn't walled yet): it runs walled, in a sandbox of its own that keeps the sandbox's rules on git, lets it write only the run's folder and what git writes as it works in its repository, start only git and reach no network; it runs at the run's root, never in the folder the bot chose, and never runs a hook; a sandboxed bot runs git only in the run's own repository, not in a folder inside it that holds a `.git` or a `HEAD` file. For git you run yourself in a run's folder the check is best-effort: a process a command left running can plant while it reads, or after the run's last command, and a folder that already holds a `HEAD` (a test's bare repository) can be written around, so your git there may still obey a plant. Interactive runs are not sandboxed. Per bot: `sandbox = "automated" | "always" | "never"`.

**Credentials stay with Forge** (§16.2).

---

## 9. Routines and workflows

### 9.1 Routines

A routine is a file in `routines/` that starts a bot or a workflow on a trigger:

```toml
[routine]
name = "review-on-commit"

[trigger]
on = "commit"                   # commit | pull_request | schedule | error_source | card | run_finished
branches = ["*"]

[action]
bot = "reviewer"                # or: workflow = "heal-incident"
instruction = "Review the diff against the coding standards and the card's spec."

[guards]
once_per = "commit"             # the event key; repeated events with the same key are ignored
daily_tokens = 200_000
skip_if_author = ["reviewer"]
```

**Where they run.** Only the **routine host** named in `forge.toml` runs routines and workflows; other teammates' daemons show them but don't fire them. Event keys are deterministic (commit SHA, PR number and head, Sentry issue ID), and branch names derive from them, so a duplicate can be detected on GitHub too.

**Where one writes** isn't in its file: on the card it's about, else in its project's chat, else in the main project's (§6.1). Its project is the one its trigger names, else that of the card, or of the folder with the commit or the pull request; a run it starts for another run's end is about that run's card. A file from before that names a `channel` is refused, with what to put in its place.

**Trust.** Routine files follow the factory-file rule (§8.6): a file that matches the factory's last commit applies, including after a `git pull`; a file changed any other way waits for a one-key confirm. You can switch any routine off on your Mac (`space`).

**Triggers in v1:** commit (forged watches the refs of each project's folder), pull request and review events (GitHub), schedule (cron or one-off, stored as wall-clock times so a sleeping Mac doesn't drift), error source (Sentry issues matching a rule), board events (card moved, created, assigned), run or workflow finished. A commit or a pull request in a folder that projects share starts a routine once: in the `project` it names, else in the oldest project of that folder. A card trigger's `column` is one of the five words, for every column that acts as it (§4.4), or the `id` of one column of the board of the `project` it then has to name. With one of the five words, a move starts it only when the card comes from a column that acts as another: from Customer to Declined isn't reaching Done again.

**Proposed backlog trigger ([ADR 61](../forge/knowledge/adr/0061-backlog-picks.md)).** A trusted routine with `on = "backlog"`, a project, a label and a bot can claim a matching card when that bot is free. It uses `standing_policy` (§7.5). The routine host checks the current queue on each pass, including after a restart or resume. The routine's switch, failure breaker and budgets still apply. No model call is needed to choose work.

**Guards:** one run per event key; daily token budget; skip events caused by its own bot; every run started from a routine carries a root id and depth, and the total depth is capped at 3 outside workflows; after the Mac wakes, one catch-up run for the newest missed event; **circuit breaker:** after 5 failures in a row the routine switches itself off and says so where it writes; **kill switch:** `/routines pause-all`.

Automated runs start with read and comment permissions only; anything more must be in the bot's `always` rules.

### 9.2 Workflows

A workflow is a file in `workflows/` with typed steps (example in Appendix B). A step is a **bot step** (bot, instruction, inputs from earlier steps, attempts, default 3), a **check step** run by forged (`tests`, `regression_proof`, `glossary_lint`), or a **system step** done by forged itself (`open_pr`, `wait_checks`, `merge`, `wait_deploy`, `watch`, `revert`). Steps pass artifacts and structured outputs, never whole conversations. Pass conditions are checked by forged (§16.3), not taken from a bot's word. A step that fails its attempts pauses the workflow and asks you. What a workflow tells and asks you stands on its card, else in its project's chat, else in the main project's (§6.1). Steps run in order in v1; parallel steps come later. Explicit workflow steps are not subject to the depth cap; each workflow run has its own budget.

### 9.3 `build-feature`

1. lead interviews you, writes the spec to `knowledge/briefs/` and creates the cards directly in **Ready**. The workflows inherit the authorization of your request; you can pause any card with `space`. Apart from cards lead makes in Ready or moves there for your own request, only you can put a card in Ready, or move one to Done that a card in Ready waits for, so bots can't start workflows for each other.
2. A card in Ready starts the workflow for its assigned bot, in a worktree.
3. (if the card needs design) designer makes an HTML mock; you or reviewer approve it (gate).
4. developer implements it.
5. qa runs the tests and adds tests for the new behaviour.
6. reviewer checks readability, standards, spec match and docs, from a fresh context.
7. Wording check: forged checks the diff against the glossary's avoid list (deterministic, can block); domain-expert reviews wording on the PR (advisory; a new term becomes a question to you and never blocks).
8. `open_pr` → `wait_checks` → `merge` under the auto-merge rules (§9.5), otherwise waits for you.

### 9.4 `heal-incident`

1. The `sentry-errors` routine (a deterministic error-source rule, not a bot) opens incident INC-n and starts the workflow.
2. ops writes a **structured incident record**: error type, location, counts, first-seen time, release, a redacted sample. Raw log text never reaches developer.
3. developer finds the cause without changing anything; if it is a code problem, fixes it in the worktree.
4. qa adds a regression test. forged proves it: the test fails on the commit before the fix and passes after; the full suite passes.
5. reviewer checks the fix and docs; wording check as in §9.3.
6. `open_pr` → `wait_checks` → `merge` (forged, under §9.5) → `wait_deploy` (CI).
7. `watch`: forged watches the Sentry issue for 30 minutes; ops writes the verdict. If the error rate rises, forged reverts the merge (once per incident, as a PR merged under the same rules) and tells you.
8. When the incident closes, retro-bot runs a retro.

### 9.5 Auto-merge

A workflow's pull request merges without you only when **all** of these hold, checked by forged:
- auto-merge is enabled and **earned**: at least `after_human_merges` (default 3) earlier workflow PRs were merged by you;
- tests, the regression proof (heal-incident), reviewer, the wording check and GitHub's required checks all passed;
- the PR is within `max_files` (5) and `max_lines` (200) and touches nothing in `never_paths` (factory files, CI, migrations, lock files);
- fewer than `max_per_day` (1) auto-merges today;
- branch protection on GitHub is verified, and the merge is pinned to the exact commit that was reviewed.

Otherwise the PR waits for you with one-key merge. After an auto-merge Forge tells you where the workflow does (§9.2), with keys to revert and to see the diff.

---

## 10. Workspace

### 10.1 Board

Native Kanban: each project has one board (§4.4) with columns and cards, and every card is in a project. A card has a title, description, priority, labels, assignee, due date, what it's blocked by, a version, what's written on it (its comments, which are messages, §6.2) and its activity. Columns: backlog · ready · in progress · review · done, unless the project has columns of its own (§4.4). Ready, Done and the others below mean every column that acts as that. A card's assignee is its responsible bot. A card in Ready starts its workflow; cards get there by you, or by lead for your own request (§9.3). Every change is an event. In v1 the board lives on your daemon only. Search (`card.search`) finds the newest 50 cards on every board, or on one project's, whose title, description, a label or a message you or a bot wrote on it contains the text, ignoring case and with no wildcards (a search is at most 200 characters); `board.list` lists every project's board, the main one's first, with how many cards each has per column.

**Automatic picks (§9.1, ADR 61).** Only explicitly offered, user-authored Backlog work is eligible. Forge respects assignees and every `blocked_by` dependency, checks declared work areas and allocates idle bots in priority and board order. It records assignment, the move to In progress and an automated run together. The worker receives the result of that check and the numbers of any completed blockers. It asks peers about specific overlaps it finds in the work. Project files require a separate card copy. Cards with workflows keep their normal start path. A reference such as `#41` helps the bot coordinate with its owner. Only an explicit blocker requires #41 to reach Done first.

A card starts when a change brings it into Ready (it's made there, moved there, or its assignee or blocked-by changes while it's there) or when the last card it's blocked by reaches Done, and only if its assignee is a bot, every card it's blocked by is done, and no run it started is still going; so moving it out and back while its run goes starts nothing, and a card left in Ready after its run ended stays put until you move it again. A card that can't start says why (`waits for #61`, `assign a bot to start it`). One whose copy can't be made as your checkout is on no branch says that (`~/git/shop is on no branch`), and starts by itself once a branch is checked out. A card whose project's folder isn't linked on this Mac, or whose bot left the factory, doesn't start: a change of yours that would start it is refused with the reason, and one released by the card it waited for stays in Ready while its project's chat is told why. Starting is decided in the same transaction as the change, so two racing changes start it once; a change names the card's version and a stale one is refused. Starting is the card's workflow (§9.3) or, if it has none, one run of the assignee in the card's copy of its project's folder (§7.1), under your confirmation (moving the card is it). Forge then moves the card to In progress (the board's first column as `in_progress`), and says on the card what works on it. When the run ends, the card stays where it is and shows how the run ended; moving it on is yours, and Forge asks you whether it's done.

**A finished card asks you "done?"** (ADR 46, 65). Once its run has ended by itself, or its workflow has gone through, and the card is quiet, one item is in Waiting and on the card: `#80 is finished: done?`, or `Is it done?` where the card is named above it. Under the question stands what to know before you answer: that a bot on it had read content from outside, that its work didn't come in, a file of yours that's in the way, or that the card or what it starts has changed since you were asked. Then come the answers, a yes with all it does: the branch the work is merged into, what's checked first, whether your files change, and what it starts. What helps you decide comes last: in Waiting the first paragraph of the last message of the newest run there that completed (if none did, of one that didn't), under its bot's name if it isn't the card's own, how many files its branch changed and how many of those the branch it goes back to changed too, and that it isn't tested, if so. The card's page, where the message stands already, names the first five files with their lines in and out; `forge approval show` names them all. When its work didn't come in twice in a row the question is `Try again?`. Of a card that worked in your checkout only the files changed with Forge's edit tools are known (a command may have changed more). Nothing is asked while the card's work isn't committed on its branch, for a card in Done, or of a card whose own work has only been stopped, failed or been interrupted since your last no. After that no it's also asked once any other run on the card has ended by itself, as the lead's on a card without a bot, or another bot's: that's what came of your no. Such a run asks nothing before your first answer, after a yes, or while the card is in Backlog. A card has one such ask at most, about all that was done on it since your last no: also after a yes that came to nothing.

**A card is quiet** when no run about it goes on, waits, is queued or was interrupted, whichever bot's it is, and no request for work on it waits for your answer. So a run that ends by asking another bot for a review asks you for that alone, and "done?" comes when the last of it is over: the other run ended, however it ended, or you refused the request, or it lapsed. If work starts on the card again the ask goes, and comes back once the card is quiet; what you began to write for a no goes with it (§8.4). That a card is to be asked about is kept in the database with the end of its work, so a forged that stops in between asks when it's back. Your answer ends it, and so does your own move of a card that asks you; a bot's move doesn't, except to Done. A move to Done, whoever's, answers for what was done only if the card's branch has nothing that Forge hasn't brought in. Otherwise the runs before it still count: if the card leaves Done and is asked about again, the ask is about them too, as your yes merges their work. A yes to a card whose workflow ends as a pull request answers for all that was done, as Forge merges none of it. If the review was interrupted, that run is in Waiting: resume it or cancel it.
- **Yes** puts the card in Done and starts what waited for it, in the transaction that answers; the work of a card with a copy comes into its branch first, and the card is in Done once it's in. The ask names every bot and card it starts, and each routine the move sets off. A card it frees that can't start is named with why.
- **Not yet** takes your words: they're on the card as your message, and its bot works on, whoever else they name. Without words it isn't taken. Your message on a finished card that names nobody does the same and answers the ask.
- **What you're asked about is fixed:** the card's version, the commit its branch is at, and what a move to Done would start. If either has changed when you answer, nothing happens and you're asked anew with what is true now, and told what has changed; if the card isn't quiet by then, once it is. An answer to an ask that has gone meanwhile is refused, and asks nothing anew. The ask goes when the card moves or is worked on again.
- **From a shell:** `forge approval resolve 31 once`, or `forge card not-done 80 "the header is missing"`.

**Coming in.** A folder's cards come in one at a time, in the order of your yeses. Until a card is in it stays in its column, and your branch and your files are as they were. `^c` on the card, or `forge card take-back 80`, takes your yes back until then, and it asks you again, without why it didn't come in an earlier time unless that was twice in a row.
1. **Merge.** In the card's copy Forge merges the card's branch into the newest commit of the branch it goes back to, as one merge commit named after the card.
2. **Test.** The folder's checks run on that merge (§7.1). Without any, Forge says `not tested`.
3. **Bring it in.** The branch moves to the merge if it's still where it was in step 1; else it begins again there. If your checkout is on that branch its files move along, and if it's on another or on none they stay. If Git can't change them and can't move the branch back either, Forge looks at the branch again. If it has the merge, the work is in: the card says that your files don't have it yet, with what Git said, and you get a notification (§8.4). If you moved the branch elsewhere in that moment, it begins again there, and if you deleted it, the work didn't come in.

Then the card is in Done, what waited for it starts, and its copy goes. Forge pushes nothing. If a bot you asked is at work in the copy, it waits for that. A forged that stopped in between begins again at step 1. A card that changed nothing, or worked in your checkout, is in Done with your yes. One whose workflow ends as a pull request brings nothing in here: that's done when it's merged.

**If it doesn't come in,** nothing of yours has changed, and the card says why. After a conflict or a failed check its bot works on and you're asked again: on a conflict with your branch merged into the card's and both sides marked in the files, on a check with the end of what it printed. A solved conflict is committed only once Forge has looked through its files: one that still has both sides marked, can't be read or is longer than 16 MiB counts as not solved, and the card says which file and why. Marks are looked for at the length the repository sets for the file (`conflict-marker-size`), and those that name this merge at any length; a file whose setting isn't a number counts as not solved too. Where Git marks nothing (a binary file or a link both sides changed, a file one side deleted, one they moved to different places) a file counts as solved only once somebody decided it: it's no longer as the merge left it, or it was added to the index. Its bot is told of each what the two sides did, and that `git add -- <file>` keeps it as it is; a sandboxed bot can't write the index, so there you run it in the card's folder. The same twice in a row starts nobody: you're asked whether to try again, or say what to do. A file you changed that's in the way is named before you answer. If the branch is gone or the folder isn't linked, there's no yes until it's back.

A card you move to Done yourself, or that a bot moves there for you (§8.1), is only moved: nothing is merged, and its branch stays. A yes that hasn't come in yet ends with that, unless your branch is about to move already. If it then doesn't come in, the card stays in Done: no bot works on and nothing asks you, but the card says why and how to bring it in after all, and you get a notification (§8.4). That's by moving it to Ready: its bot goes on, and you're asked again. A card without a bot is given one first. A move to Done while its work was coming in answers for what was done only once that's in, so if it isn't, that ask is about the runs before the move too, with their files and their warning.

**Work on a card starts one way and talks on the card**, whether the card came into Ready, you wrote to its bot there, a message of yours in a chat went to the card, or a run follows another (§6.2). Its run's replies and asks, the runs its questions start and Forge's notices about it are in `#62`; so are a workflow run's lines and its steps, and none of it is in the factory's chat. Whatever starts it, the run is told the same: the card's title and description as they are then; then what was said on the card, oldest first: all that you wrote, what bots commented, and of each earlier run its last reply and how it ended, not its steps. What a bot wrote is marked untrusted (§16.1), and what was written after reading untrusted content taints the run. A bot's words are given up to 10,000 characters each. The latest visible message or last reply by the bot now working on the card is reserved separately, up to 100,000 characters, even when newer comments displace older history. The rest is at most 100,000 characters as the run reads it: the heading, who wrote each, the notices and the blank lines between them count too. Beyond that the oldest are left out, and the run is told how many. The title, the description and the message that started it never are; that message is only cut where it would go over the bound by itself, which hiding secrets in it can make it do. Counts are Unicode scalar values, after full secret redaction, never bytes. Only what was said is redacted, never the label or the fence Forge puts around it. The secrets hidden include those in the `.env` files of every worktree Forge made and still has, a card's copy and a workflow run's own alike, before the run is placed in one. Every shortened or omitted passage names `read_card_comments({"card":62,"part":1})` to read the full visible conversation. A workflow's step is given the same with its instruction, but for what its own workflow run said. The same bounds and recovery hints apply to comments given when a queued run gets its turn in the card's copy; one that was asked on the card and isn't the card's own run can't use the reader, so it's told what is missing without that hint.

**Reading the rest of the working card.** `read_card_comments(card, part)` changes nothing and asks nothing. Its authorization comes only from Forge's stored working-card identity for this run: neither its arguments, the channel, a reference nor other user or bot text grants access. Runs working on a card (interactive, automated or workflow steps) may read only that card, in their project; runs with no working card, answer-only runs, roll calls (including report-only runs), setup and onboarding runs cannot use it. Another card, a missing card, an empty or invisible part, zero and out-of-range parts are refused without disclosing other cards or hidden messages. The reader and opening share one visibility and last-reply selector: no hidden messages, intermediate replies, tool steps or Forge notices. A workflow step cannot recover replies from its own workflow through this reader; those replies contribute neither text, page counts, continuation hints nor taint. The workflow's selected context remains the only way its steps receive them. It pages the conversation oldest first, 32,000 redacted Unicode scalar values at a time, with attribution included. What was said in each entry is redacted whole before pagination, and never the line that says who wrote it. The reader and queued catch-up use at least the opening's factory-wide secret scope, including values from other linked folders, and retain the current workspace's own values too. A long single message spans pages; an exact boundary adds no empty page. Each page is independently fenced as untrusted data, with taint and provenance from the messages it includes; a nonfinal page names the exact next call. Pages describe the conversation as it stands when read; newly appended comments follow the existing ones, while edits or visibility changes can change page boundaries.

| Tool | Access | Effect |
|---|---|---|
| `read_card_comments` | `CurrentCard` (trusted working card only; no permission ask) | `Reads` |
| `show_result` (§10.5) | `CurrentCard` | `Changes` |

A bot writes on the board as itself, only on the board of its run's project (§4.4), also when that project has no folder; one that carries your words writes on every board (below). `create_card` makes a card from a title, description, labels and priority only: the card lands in Backlog (the board's first column as `backlog`) with no assignee, due date or blockers. `move_card` moves a card to another column, named by its `id` on the run's board (another is refused before anything is asked, with the board's columns named), and `edit_card` changes the title, description, labels, priority or assignee (a bot of the factory, you or nobody) it's given; not what a card waits for, its workflow or its due date. In Ready, a card's title, description and assignee are yours alone to change, so what starts there is what you put there. A move into Ready, which starts work, or to Done, which says that the card is done and starts what waited for it, is `ready_card`'s (§8.1): only in a run you started with your own message, that no routine, workflow, card or other run led to, checked before you're asked and again as it's written. If that run has read something untrusted, as one that reads a card written from outside content has, it makes no card in Ready and puts none in Done, and moves a card into Ready only by your yes to that very move, whatever its rule. The ask names what starts: the card's bot or workflow, and each routine that's on and that the move sets off, or that Forge's own move of a started card to In progress does, with what it starts. It marks a card written from outside content, and one with a message on it written from such content when the card's own work or a routine starts, since that run reads what's said on the card. An ask to move a card into any other column names the routines too; with a rule that allows the move, there's no ask, and they start. One that's switched on or off while you're asked makes it another move, which isn't made. What it starts is in that run's chain (§9.1). A bot is told the reason for each refusal, and what it can do instead. A move or an edit that changes nothing writes nothing.

Each change a bot makes names its run, so a routine it starts leads on from that run (§9.1). A title or description it replaces is kept in the card's activity, cleared of secrets; what it wrote is a bot's words from then on, for every bot that reads the card and on your screen, and if its run had read untrusted content, a run that reads the card is marked so too (§16.1). Its comments are messages on the card, trusted as a bot's and marked if its run had read untrusted content; only you write what is trusted as yours. What it writes is cleared of secrets and must fit the limits yours does, and what can't be written (an unknown card, another board's card, an assignee that isn't a bot of the factory, a title or comment too long) is refused before anything is asked.

**A bot proposes a project** (ADR 50) with `propose_project`, if its `projects` rule lets it (§8.1) and your own typed message started its run: not a routine, a workflow, a card, a roll call, another bot's question or a run that followed another. A plan has a name, its instructions, its bots, a folder linked on this Mac or none, and up to 20 cards, each with a title, a text, a bot of the project and the cards it comes after. The tool writes nothing. It makes one ask that shows all of the plan.
- **What a yes starts is worked out by Forge,** from the cards, and stands on each in Forge's words, apart from the bot's: it starts at once, it waits for others, or it's in Backlog. Cards that don't depend on each other run side by side, each in its copy (§7.1). Where the folder has no copies they come one after another, in the plan's order. The bot is told which holds.
- **Your routines start on a plan's cards** as on any (§9.1): on one that's made, and on one Forge moves to In progress as it starts. The ask names each routine a yes sets off, what it starts and on which cards. A card that waits can set off a routine later, when Forge starts it; the ask doesn't name that one, as an ask to move a card doesn't.
- **What can't be made isn't asked about.** The bot is told why: the name is taken, is `all` or is in a plan that waits; a bot or a folder isn't there; a card is for a bot that isn't in the plan; there are more than 20 cards; cards wait for each other in a circle; the instructions or a title is empty; a text is too long, or holds a secret or a hidden character.
- **Your yes makes all of it or nothing,** in one transaction: the project, its cards and what starts. If a name, a bot, the folder, where that is on this Mac, or what would start has changed since, nothing is made. The ask then says why, and takes only a no. A second yes makes nothing more, and a forged killed after the yes has made all of it or none. The ask goes on showing the folder's path as it was when the plan was made.
- **Whose words they are:** the instructions are yours with your yes, as you read them. The cards stay the bot's, marked as any card it writes.
- **After reading something from outside** a bot can still propose, but the plan starts none of its cards' bots: all of them go to Backlog, marked, and the ask says so at its top. A routine of yours may still start on one; its run then counts as having read it too, and the ask says that as well.

**It proposes a change** to a project with `change_project`, by the same rule and in the same runs: only its bots and its instructions. The ask shows them as they were and as they'd be. If they have changed since, nothing does. It can't rename or archive a project, nor change its folder or columns.

**A bot proposes a bot** (ADR 51), if its `bots` rule lets it (§8.1) and your own typed message started its run: with `propose_bot` by itself, or as `new_bots` in a plan, up to 5. It gives the bot's id, name, job and instructions, and names one of the bots Forge ships, which the new one may do as much as.
- **What it may do** is that shipped bot's `[permissions]`, as this Forge ships them. The shipped lead can't be named, nor a bot of the factory. A call that has a field for a permission, a model or a skill is refused whole, and rules written into the job or the instructions are only words.
- **What can't be made isn't asked about,** and the bot is told why: its id or name, in upper or lower case, is a bot's, a project's, `all`, yours or Forge's, or is in an ask that waits; the id is no slug, so also if it has a path in it; `bots/<id>` is there already; this Mac still keeps rules for an earlier bot of that id (§8.5), which the new one would get and its ask wouldn't show; a word is empty, too long, or holds a secret or a hidden character.
- **After reading something from outside** a run proposes no bot, no plan that brings one and no new instructions: what it read would speak through that bot from then on.
- **Your yes writes the files,** `bot.toml` and `system.md`, from exactly the text you were shown. They're trusted with it and in force at once. In a plan the bots, the project and its cards come together or not at all. If its name is taken, its folder is there or this Mac keeps rules for its id since, or this Forge would make other files of its words, nothing is made and the ask says why. A forged killed between the files and the database takes them away as it starts, and you're still asked; a folder that holds anything else is yours, and stays.
- **It isn't your team's** until you commit it: a notice says so.

**It proposes new instructions** for a bot there is with `change_bot`, the lead included, by the same rule and in the same runs, after `read_bot` gave it the ones there are. Only the bot's own file with its instructions changes, never one that holds settings, nor a template's. If that file has changed since you were asked, your yes writes nothing: that ask is closed, and you're asked anew with what it holds now.

**It carries your words** to the cards they concern, by the same rule and in the same runs.
- **`comment_on_card`** reaches any card of any project. What it writes so starts nobody and asks for nobody's work, also when it names a bot.
- **`create_card_in_project`** makes a card in any project: in Backlog for nobody, or with an `assignee` in Ready, which starts it. That's `ready_card`'s to decide, as on its own board, and its ask names the project. After reading something from outside a run makes none in Ready.
- **`move_card_to_project`** takes a card to another project, into the first column that acts as the one it's in, so it starts nothing. A card stays if it's in Ready, waits for another card or is waited for, is being worked on, or has work on a branch while the other project works in another folder.
- **`move_card` and `edit_card`** stay on the run's own board.

### 10.2 Knowledge and files

**Knowledge** (ADR 55) is what all projects share: the glossary, decisions and specs without a project. On the Mac, a project's documents are instead among its Files (the simpler design's Projects, point 5); each document stands in one place only. `PRODUCT.md` and `DESIGN.md` at the top of the main project's folder belong to that project: they're the only two of its folder's files listed, by exactly these names and never through a link, and they change with a card's work. Newly accepted brief proposals retain the proposing run's card/chat project, recorded when proposed; older specs and proposals have no recorded project and stay in Knowledge. Deleting a project clears that association: its disk documents stay on disk and return to Knowledge. No document moves on disk. `artifact.list` includes optional `project` metadata; it is organization only, not a permission. Knowledge groups its documents by pinned, documents, decisions and specs. The glossary, decisions and specs remain in the factory repo, and a bot changes them only by a proposal you accept. Each disk document shows who last committed it, in which run, and when. The CLI and terminal keep their existing readers; the terminal's `⏎` opens the document itself, at the path shown, or a copy if it isn't plain Markdown (below).

**A project's kept files** (ADR 55) are texts its bots keep for that project alone, such as an overview of websites, a plan or what was found. On the Mac, Files lists these together with its disk documents above; disk documents still use `artifact.get` by id, not `file.get`, and have neither kept-file versions nor an attachment for the prompt. Grouping them changes no bot or phone read/write permissions; a paired phone still cannot call `artifact.*` or `file.*`. The kept texts aren't in Knowledge, which is what all projects share, and aren't in the project's folder: a command can't read them. You read them on the project's page (§17.2), always the newest version, and with `forge file list <project>` (`--removed` for those removed) and `forge file show <project> <name> [--version n]`, which also says which bot wrote that version, in which run and on which card, and whether the run had read untrusted content.
- **Opening one:** a file has no path, so none is shown, and `⏎` on the project's page opens a copy in the Mac's text editor: the text the page shows, cleared of secrets. A change to it goes nowhere: a bot changes the file.
- **Which document opens itself:** only one whose name ends in `.md` and that is plain text throughout: all of it is UTF-8, it has no control character but tab, line feed and carriage return, and after blanks and a byte order mark it begins with neither `<` nor `{`. One over 4 MB isn't looked through and doesn't open itself. The Mac's own editor draws a web page, a web archive or an RTF document, and may load the pictures it names, by its ending or, for `.md`, by what's in it; a bot may have written it. Of every other document a copy opens, with the text the page shows; while the page has none, nothing opens.
- **A copy** is read-only and its name ends in `.txt` (`page.html.txt`, `list.csv.txt`), as only that is always read as plain text. It's in a new folder in `opened/` in Forge's data folder (§14.4), which only you can read and which a sandboxed command can neither read nor write (§8.6). A link in place of either folder isn't followed. When the terminal starts it removes the copies older than a day, and nothing else.
- **How anything is opened:** as text whatever its ending (`open -t`), without a shell and by its whole path, so no name a bot chose can stand where an option could. `open` gets `HOME`, `USER`, `LOGNAME`, `PATH`, `LANG` and `TMPDIR` of Forge's environment and nothing else, as the editor inherits it, and it's ended if it takes longer than 30 seconds. A Knowledge document opens only if it's a plain file in its folder: never a link, nor through a folder that is one, nor by a path that leads out.
- **Which runs:** a run in a chat, on a card or of a routine and a workflow's bot step read and write them without asking. A roll call, an answer to another bot and the onboarding only read, and so does a setup's run from before setups went (§6.3). A run's files are its own project's: no tool takes a project, and another project's file is refused in the words for one that isn't there. A run in the factory's chat is the main project's.
- **Tools:** `list_kept_files`, `read_kept_file` (a long text 32 KB at a time), `write_kept_file` (the whole text, a passage and what replaces it, or an older version to put back) and `remove_kept_file`.
- **Names:** `a-z`, `0-9` and single `-`, at most 40 characters with the ending, which is `.md`, `.txt`, `.csv`, `.json` or `.html`. Never a path.
- **Limits:** 256 KB a file, 200 files, 20 MB a project with all versions. When the 20 MB are full, the oldest versions go first; each file keeps its newest 5, and a write that still doesn't fit is refused. A removed file counts for the 30 days its versions stay, so removing one makes no room at once.
- **Versions:** the newest 20 of each file. A write names the version its run read, checked as it's written: if another was written since, nothing is, and the bot reads again. A run that writes a file again replaces its own newest version, under a new number. Putting an older one back makes a new one. A removed file's versions stay for 30 days, and writing its name again goes on from them.
- **Secrets:** a secret or a hidden character in a name or a text refuses the write, and what's read is cleared of secrets again.
- **What a run is told:** the names of its project's files as it starts, fenced, and none of their text. What's marked as written from outside content is told by its number, bot and card (§16.1).
- **How long:** as long as the project. When you delete it (§4.4), its files go at once with all their versions, those removed too.

### 10.3 Git

A lazygit-style screen for the current project: branches and worktrees (with their workflow run), pull requests with their checks and merge mode, commits with author (bot commits carry `Forge-Run` and `Forge-Bot` trailers) and the run that made them, diffs, and snapshot refs you can restore.

### 10.4 The factory's activity, and Waiting

- **`activity`,** a view of the factory's page (§17.2), says what goes on in the factory (ADR 41), in groups that show only while there's something in them, with what's picked in full beside the list:
  - **needs a look:** what went wrong and isn't put right: a run that failed, with why, until its bot takes up the same work again (its card, its routine, or anything in the same chat), for three days at most and the newest eight (the lead's runs that nobody asked for, §6.1, are no such try, and one that fails isn't listed here); a routine that switched itself off, which stands for the runs that made it; a connection bots can't use from this Mac or that failed last; the day's budget, once it's used.
  - **now:** the runs that haven't ended, each by its bot: what it's for (its card, the routine that started it, or what it was asked), and how long ago that was asked, or what holds it up; twelve at most, those at work first. An ask itself is in Waiting.
  - **next:** the routines a schedule starts next and whom each starts, five at most: none while they're paused, off or another Mac's, nor today once the factory's budget is used. A routine's own budget, or a project whose folder isn't linked, holds it back when it's due.
  - **done lately:** the runs that ended in the last 24 hours, eight at most, each with the first sentence of the last thing its bot wrote (one of a single word, as "Yes.", with the one after it), and its number where two would read the same.
  - **factory:** the way to all there is, each on a page of its own: the **routines** (what starts each, on/off on this Mac, when it's due, breaker state, what last happened to it), the **connections** (each MCP server: whether bots can use it from this Mac or it waits for your OK, its tools), the **runs** and the **log**. What a bot does stands on its own page (§17.2).

  A picked run says what it was asked (how that begins, if it's long), why it failed or what its bot wrote last, and its newest steps until it's done. A run has one time wherever it's listed: when it ended, or when it was asked for until then. The page changes nothing: what's yours by key there are stopping a run, a routine's switch, starting one now, and pausing them all.
- **`used`,** another view, is what the work used each day this week against the daily budget (with how many asks waited for you today and how long, and what failed), under how much of your subscription's limits is used (§12). A budget that's used up has a line under *needs a look* that opens it.
- **Runs** and **log** are pages it opens: today's runs, a run's steps, what changed since an interruption, resume or discard; and one searchable timeline of every event (runs, tool calls, permission decisions, grants, memory saves, config reloads, restarts). On Runs, `r go on now` starts a run still waiting for Claude's limit to reset; after the reset, `r go on` lets one that asks go on. Both stand before `^c stop`; interrupted runs keep `r resume` and `d discard`. Opened cards keep `y` after the reset and gain no key before it.
- **Waiting** has everything that needs you, oldest first: one ask open, whole with its source, context and exactly what would be allowed, and a row for each of the others that says who, on which card and what it asks.

### 10.5 Results

**What a card's work came to** (ADR 70), for somebody who doesn't read code: one sentence on what's different now, a picture of it, one of how it was before, and what the bot tried in the product, each with whether it worked. The Mac app has them on a page of their own, the last first.
- **The bot shows it** with `show_result`, which a run on a card has and no other: not one in a chat, a roll call, an answer to another bot or a setup. It asks for no permission. Only a bot whose rules let it read files without asking can give pictures; another's call is refused before a file is opened.
- **A picture** is a PNG or a JPEG by its first bytes, at most 2 MB, in the folder the run works in, read as `read_file` reads: never through a link that leads out, from `.git`, or from where the factory keeps its secrets. Forge keeps a copy, so it stays as it was when the bot's copy of the folder goes. A picture of before needs one of after.
- **Words** are one line of at most 200 characters, and there are at most eight things it tried. A secret or a hidden character in one refuses the call; what's shown is cleared of the secrets known then.
- **What it says is the bot's word.** Forge doesn't look at whether a picture shows what the words say. If the run had read untrusted content, the result is marked.
- **One a card:** shown again, the new one takes its place. When all pictures of a factory pass 40 MB the oldest results go, never the one just shown.
- **`result.list` and `result.picture`** are yours, never a bot's session's. A paired phone may read them for an explicitly named factory: its list includes only completed runs' results on cards already in Done, not work still waiting for a yes. A picture is available for such a card or as a preview for its current pending Done ask, and only from a completed run's stored result. It is addressed by card and before/after, never by a file path or an attachment id. The phone receives bounded pieces (192 KiB of bytes per reply, 2 MiB in all) with a content hash that keeps successive pieces together; the Mac's socket keeps its existing whole-image reply ([spec-relay.md](spec-relay.md) §5.4). Result events still do not reach a phone.

---

## 11. Integrations

**MCP** (in v1): Forge is an MCP client for local (stdio) and remote (Streamable HTTP, with OAuth) servers, using the official Rust SDK behind Forge's own types. A server is set up once for the factory: listed in `mcp/servers.toml` without secrets, with its credentials in the macOS Keychain (`/connect <server>` signs in or stores its token). Bots reach MCP tools only through Forge's own MCP server, which offers each run the tools its bot's rules don't forbid, so a server works for every bot allowed to use it, whatever runs the bot (§12). A new server, or a tool whose schema changed, needs your OK before use. If the tools of a server you OK'd can't be listed, Forge says so in the main project's chat, and `forge mcp test` says why; a run whose bot may use a server and is offered none of its tools is told so, in Forge's words and never the server's. A local server's program named without a folder is looked up on your login `PATH`, and one that isn't on it is said to be that, with the folders and what to do. Forge lists a server's tools before each call, however long the server says a list lasts, and calls only the version you OK'd. Every MCP tool is a permission (§8). Tool results are untrusted input. Stateful servers get one instance per run.

**The browser** (in v1): bots browse with `forge browser`, a command the runner runs inside forged itself (§8.2), never looked up on `PATH` and never part of a pipeline or redirect, so it is ruled, asked about, journaled and redacted like any command. A run's first `forge browser` command starts a headless Chrome of the run's own, with a throwaway profile in the run's folder: never your Chrome profile, cookies or sign-ins. It stays up between commands, so the element refs a snapshot gives (`@e1`) still mean the same elements, and stops when the run ends. Its commands are `goto <url>`, `snapshot` (the page's text, with its elements as refs), `click @e3`, `fill @e1 <text>`, `press <key>`, `viewport <width>x<height>`, `screenshot <path>` (a PNG in the workspace, which the bot sees by reading the file), `console` and `eval <javascript>`. A page from anywhere but `localhost` is external content (§16.1): reading it taints the run, and a tainted run asks before it opens one. Bots learn the commands from the built-in `browser` skill. `/doctor` says which Chrome it uses.

**GitHub and Sentry** (built in): anything that gates a merge or starts a workflow uses their APIs directly from forged, not through a bot or the model: PR creation, required checks, merge with a pinned SHA, Sentry issue polling and release health. Bots may still use the GitHub and Sentry MCP servers for reading. You connect a folder to its repository with `forge github connect [owner/name] --folder shop` (by default the main project's folder, and the repository its `origin` names) and a token, which forged checks against the repository, then keeps on this Mac under the factory's name (§16.2), bound to GitHub's address: it goes to no other, nor through a redirect elsewhere. forged looks at a connected repository's pull requests about once a minute, by what changed since its last look (GitHub's "nothing changed" doesn't count against its limits); its first look only writes down what is (a pull request opened before it was there all along: when it's first seen, only its merge or close is told, if that came after the first look), and it fetches a pull request's commits from `origin` for the run it starts. A pull request's title and who opened it are untrusted input.

---

## 12. Models: Claude Code

Bots run in **Claude Code**, Anthropic's official CLI, on your own Claude subscription (ADR 6). Forge has no agent loop of its own and calls no model API.

- **A run's session** is `claude -p` with stream-json in and out, Claude Code's own tools off, Forge's tools as its only MCP server, none of your settings, hooks, plugins or `CLAUDE.md`, nothing that could prompt, and Forge's system prompt. It runs in an empty folder of the run's own, with your login environment minus `ANTHROPIC_*` and `CLAUDE*` variables. Its first event is checked: a tool or MCP server that isn't Forge's, a plugin that isn't built into Claude Code, or an API key in place of your subscription, stops the run.
- **Tool calls** reach forged through `forged mcp`, which Claude Code starts, and a token made for that session alone, kept in a config file only you can read and never on a command line. A connection with a token may call that session's tools and nothing else; a wrong or finished session's token is refused. Every call takes the path of §8: decided, journaled, asked about, run, redacted.
- **Asks and budgets** hold the call open: the run gives its slot back until you answer, and the model gets the call's result. If the session ends first, your answer resumes it (`claude --resume`) with a note saying what became of the call. A call cut off by a crash is reported as outcome unknown and never run again.
- **Your usage limit** makes the run wait (`waiting: provider`, §7.2).
- **How much of your limits is used** the factory's `used` says (ADR 56): your subscription's, which all your use counts against, also outside Forge. forged reads it from Claude Code's own `/usage`, which its model isn't asked for, only while the page is open and at most every 5 minutes. That session has less than a run's: no tools, no MCP server, no settings, hooks, plugins or project, no bot's words, always the same one prompt, an empty folder of its own, and 30 seconds. Its first event is checked before its answer is read, and its process group ends with it. The answer is input from outside: one that's missing, changed, too long or odd "can't be read". forged keeps each limit's name, percent and reset time, in memory only, and never keeps, logs or sends your account, a cost or extra credits. If Codex is on your login `PATH` and signed in with ChatGPT, its limits stand beside Claude's, read as often and in the same time from its own `codex app-server`, which is asked for just that: no thread is started, so there's no model, no tool and no MCP server. A Codex that isn't there, or is signed in with an API key, has no part.
- **Models:** the factory or a bot may name one (`sonnet`, `opus`, a full model id); otherwise Claude Code's default. Forge never picks a model.
- **Login stays with Claude Code.** Forge never reads its credentials; `/doctor` runs `claude auth status` and shows how you're logged in, never your account. Which `claude` runs comes from your login `PATH`.
- **For tests**, a fake `claude` speaks the same protocol, refuses to start without the flags that keep a session to Forge's tools, and gets its model's turns from the test (scripted text, tool calls and errors) or plays back a recorded run. It answers `/usage` too: with made-up numbers, or late, wrongly or not at all as a test says.

---

## 13. First launch and templates

### 13.1 First launch

The first launch is a conversation with the lead. Forge asks for the folder with your code, if there is one, and for the factory's, makes the factory with the lead alone and opens the factory's chat. `forge factory init` makes the same, and `--bots` adds more of the bots Forge ships, for scripts.

1. **Forge asks whether the lead may read your code,** and in which folder. The ask is Forge's, stands in the chat and in Waiting, and is made once, in the write that makes the factory's first project. It says that the lead changes nothing by reading, and that what it reads goes to Claude, as what any bot reads does. Until you answer, no run starts and no file of yours is opened: Forge looks only at the names at the top of the folder, to see whether anything is in it.
2. **Either answer starts the lead.** A yes is kept as yours on this Mac (§8.5): the lead reads files and Git's history without asking, in this project and in later ones. `never` still wins. After a no it reads nothing in its first run, and asks later when it needs to.
3. **The lead says what it found** and asks what you want help with. No message of yours started this run, so it can't propose a project or a bot (§10.1): forged refuses both.
4. **Your reply starts the run that can.** The lead proposes the first bots, only those with work to do, and the first project if the work takes several cards. You say yes to each proposal.

If you gave no folder, or nothing but hidden files is in it, there's no ask. The empty chat says what to do, and your first message starts the lead. If you write to the lead before you answer the ask, your message starts it, and your answer then starts nothing.

If forged stops between your answer and the first run, both are there when it starts again: the answer, Forge's line about it and the run are one write, and a yes that isn't in `local.toml` yet is written there before the run goes on.

**When the lead can't start,** the chat says why and what to do, and your next message tries again:

- Claude Code isn't installed: install it, and run `claude` once in a terminal to log in. Forge looks for it again with your next message.
- It isn't logged in: run `claude` in a terminal and log in.
- You're at your plan's limit: when it's over, and that the run goes on by itself then (§7.3).

### 13.2 Templates

A template is a folder in any Git repo:

```text
retro/
├── template.toml          name, author, version, description, requires
├── bots/retro-bot/        bot.toml + system.md
├── skills/retro/
└── routines/              optional
```

`template.toml` lists `requires.mcp` (connections the template needs) and `requires.forge` (minimum version). Templates never contain secrets.

`/install <git url>`:
1. Fetches the template **pinned to a commit**.
2. Shows exactly what will be added: bots with their permissions, skills, routines, MCP needs. The full text of every file is one key away (`v`).
3. Lets you adjust permissions (`p`) before installing.
4. Copies it to `templates/<name>/` in the factory repo, uncommitted until `/commit`. Its **routines are installed switched off**; you switch them on yourself.

A bot's name that clashes with an existing one is refused with a suggestion to rename. A template brings no project and puts its bots in none: they're in the factory's chat, and you add them where you want them. Updating a template means installing a newer commit; Forge shows the diff first. Templates and their skills are treated as untrusted code: they can't grant anything beyond what you approve at install.

---

## 14. Architecture

### 14.1 Processes

```text
 forge (TUI / CLI)  ──JSON-RPC over a Unix socket──▶  forged (daemon, under launchd)
   ratatui, clap,                                       one FactoryHost per factory:
   your `!` shell (PTY)                                   store actor · config manager
                                                          run supervisor + Claude Code sessions
                                                          routine engine · workflow engine
                                                          MCP manager · worktree manager
                                                          GitHub · Sentry · scheduler
```

- **forged** is one process on a multi-threaded tokio runtime, installed as a **launchd LaunchAgent** (`KeepAlive`, starts at login) on first use of `forge`. It serves any number of factories; each has its own host whose subsystems are supervised tasks that restart with backoff. A failing factory is marked *degraded* without affecting the others.
- **Runs** are tokio tasks with a cancel token, an inbox and a status channel. Panics are caught at the task boundary and fail the run. Limits: 6 runs at once in total and `max_concurrent_runs` per factory; a run waiting for you holds no slot, and one waiting for one of the two doesn't hold the other, so a factory whose runs wait never keeps another's from starting. All runs wait in one line for these, but for the lead's answers to you: they have one slot of their own in each factory, outside both limits, so other bots' runs never keep the lead waiting. It's for a run of the lead that a message you typed started, in its chat, a project's or on a card, and for the runs that answer that run's questions (§5.5), however deep. Several such messages wait there for each other, also while other slots are free. A card's run of the lead, its part in an `@all`, a routine's or a workflow's run and one you approved for a bot wait in line.
- **How many bots work at once** is yours to set for each Mac: `bots at once` in Settings (§17.2), 1 to 6, kept as `bots_at_once` in `local.toml`. Until you set it, `max_concurrent_runs` holds, as 6 if it's more. It holds as soon as it's kept, with no reload: a higher number starts what waits, a lower one stops nobody, and the next run starts once fewer than that are at work. The routine that picks work from the backlog (§9.1) goes by the same number. forged refuses any other number, and refuses to read or set it for a bot's session or a paired phone. A `bots_at_once` in the file that can't be is left there and `max_concurrent_runs` holds: the factory loads, and forged's log and Settings say what's wrong.
- **Child processes** (commands, MCP servers) each get their own process group, recorded with pid and start time. Stop is SIGTERM to the group, then SIGKILL after 5 s, also to what it started outside its group (§8.2). A Claude Code session is held and killed at once, with all it started. Neither it nor an MCP server is looked at while it runs, as a command is: of one that ended by itself, or whose start was given up, and when forged itself ends, only the group is killed. On startup, stale groups are reaped (matching pid *and* start time).
- **Power:** while a run or a post-deploy watch is active, forged holds `caffeinate -i` so the Mac doesn't idle-sleep; it is released when idle.
- **Shutdown:** on SIGTERM, forged stops admitting runs, lets running ones stop at their next step boundary (at most 20 s) as *suspended*, then exits.
- **Clients** (`forge`) depend only on the protocol crate. Several clients can attach at once and see the same streams.

### 14.2 Protocol

`bot.deletion` and `bot.delete`, like the two project-delete calls, are local `DeskMethod`s, never a phone's `Method`. The event `bot.deleted` has only its id. `factory.list` includes deleted bots' ids and faces so historical work keeps its author when clients reconnect.

JSON-RPC 2.0, newline-delimited, over a Unix socket at `~/Library/Application Support/forge/forged.sock` (mode `0600`, peer UID checked). `session.hello` exchanges protocol versions; a client that's too old or too new is told to upgrade, and `daemon.restart { drain }` lets an upgraded binary take over. Clients subscribe with `session.subscribe { topics, since_seq }`: the daemon replays from its event log and then streams live, so reconnects never lose events. Model output streams as ephemeral `run.delta` notifications. Each piece carries the number of the reply it belongs to (a run's first reply is 0, each next one more), and the reply's stored message carries the same number: a client ends a reply's stream when its message arrives, drops pieces that come after it, and never matches replies by their text. A run driven again numbers on from its last stored reply, so a stored reply's number is never given again; one that wasn't stored (cut off, or only whitespace) may be, so a client forgets a run's streams when the run stops running, and ignores its pieces until it runs again (a piece may arrive after the event that stopped its run; forged writes that a run runs again before it streams).

Method groups (`group.verb`, paginated lists):

| Group | Methods |
|---|---|
| session | hello, subscribe, ping |
| daemon | status, restart, doctor |
| factory | list, register, init, validate, reload, status, commit, pull, migrate, trust.list, trust.accept; work_state, pause, resume (human-only, including paired devices, §7.3.1) |
| project | list (each with what it's about, its bots, who answers there, how many cards are open (in Ready or later and not Done), whether something waits there, and when it was last written in or had a card come into Ready), new, change, deletion (what a delete would take, in numbers, or why it's refused), delete, env.refresh. The two for deleting are yours, on the Mac's socket only: no bot's session and no phone (§4.4) |
| folder | list, link, unlink (this Mac's folders) |
| channel | history, preview (what a post would start), post, share. The name is from before projects: each takes any place (§3), in a field `channel`: `all`, `shop`, `#80`. `history` still reads an old chat with a bot (`@qa`); nothing is posted to one |
| shell | record (your `!` command and output, run by the client) |
| run | propose, start, list, get, steps, cancel, resume, discard |
| approval | list, get, resolve (with scope and an edited command, or words with a no) |
| question | answer (a bot's question to you, with one of its choices or your words, §5.5) |
| bot | list, get, create, update, permissions.get, permissions.set, deletion (what goes and what stays without it, or why it's refused), delete. The two for deleting are yours, on the Mac's socket only: no bot's session and no paired phone or Mac (§5.6) |
| memory | list (with those that went in the last 30 days), search |
| card | create, update, move, show (without what's written on it: `channel.history`), assign, search (and board.list) |
| artifact | list, get, pin (the documents of Knowledge, §10.2, each asked for by its id) |
| file | list (a project's files, or those removed), get (one with its text, the newest version or an older one). Not for a paired phone yet. The event `file.changed` has the project, the file's number, its version and the run, never its name or text |
| proposal | list, get, accept, reject, edit |
| routine | list, get, create, update, enable, disable, run_now, history, pause_all |
| workflow | list, runs, get_run, start, pause, resume, cancel |
| mcp | servers, connect, disconnect, tools, test |
| git | status, log, diff, show, snapshots, restore_snapshot, commit, push |
| template | preview, install, update, list |
| secret | set, list (names, where each is used, whether it's set on this Mac, last used; never values), delete |
| usage | summary (the factory's, or one project's), limits (how much of your subscriptions' limits is used, a list of providers, for the whole Mac and not one factory), budgets.get, budgets.set |
| settings | get, set (whether work goes on after your Claude limit, §7.2), bots_at_once.get, bots_at_once.set (one factory's on this Mac, §14.1: no bot's session and no phone) |
| event | query (the log) |
| phone | pair.start, pair.wait, pair.confirm, pair.cancel, status, remove, set (yours, on the Mac's socket only: no bot's session and no phone, [docs/spec-relay.md](spec-relay.md) §5.9) |

### 14.3 Crates

Ten crates, not sixteen:

| Crate | Contents | Depends on |
|---|---|---|
| `forge-proto` | protocol types, method and notification enums, version, NDJSON codec | serde only |
| `forge-text` | reading names, card numbers and code in messages (ADR 60), their Markdown and first sentence; recipient resolution, colors and layout stay with its callers | no dependencies or I/O |
| `forge-core` | domain types and ids, state machines, factory config schema and validation, permission engine and command parser, causality rules, a run's conversation (messages, tools and calls), `Clock` and `IdGen` traits | text only in Forge; no tokio, SQL or network |
| `forge-store` | rusqlite store actor, migrations, repositories, event log, consumer offsets, blob store, full-text search | core |
| `forge-llm` | the fake model (scripted turns, served to the fake `claude` over a socket) and replay | core |
| `forge-mcp` | wrapper over the official Rust MCP SDK: stdio and HTTP clients, OAuth, supervisor, schema hashing | core |
| `forged` | daemon: RPC server, factory hosts, run supervisor and Claude Code sessions (`forged mcp` bridges a session to its tools), native tools (files, command runner, browser, git, board, memory, notes, questions to bots and to you (`ask_you`), proposals), routines and scheduler, workflows, worktrees, GitHub and Sentry, macOS platform layer (Keychain, launchd, notifications, Seatbelt, caffeinate) | all of the above |
| `forge` | client binary: CLI, TUI, RPC client, your `!` shell | proto and text only |
| `forge-phone` | the connection between a phone and a Mac: TLS 1.3 with both keys pinned, the pairing code, the relay's frames, the bytes an answer signs; the same code in the app | rustls; nothing in Forge |
| `forge-testkit` | fake model scripts, fake MCP server, git fixtures, daemon harness, GitHub and Sentry fakes | dev only |

Main dependencies: tokio, serde, toml_edit (keeps formatting when Forge edits `bot.toml`), rusqlite (bundled, with FTS5) and rusqlite_migration, reqwest with rustls, rmcp, ratatui, crossterm, clap, portable-pty, tracing, thiserror, uuid (v7), jiff (ADR 3; it also parses schedules, in place of chrono and croner), notify, security-framework, nix, globset, sha2, schemars, insta, proptest, wiremock. Git is driven through the `git` command, not a library.

### 14.4 Files on your Mac

```text
~/Library/Application Support/forge/
├── forged.sock           socket (0600)
├── daemon.toml           registered factories, global limits
├── after_limit.toml      whether work goes on by itself after your Claude limit (§7.2)
├── phone.toml            the relay, the paired phones and their public keys (0600)
├── opened/               copies you opened in your text editor (0700), for a day (§10.2)
└── factories/<id>/
    ├── local.toml        your folders (a path, a GitHub repository, and what cards' copies bring), personal grants, local routine switches, how many bots work at once (§14.1), trust hashes
    ├── forge.db          SQLite (WAL)
    ├── blobs/            content-addressed outputs, diffs, attachments
    ├── worktrees/        cards' copies (card-80), workflow worktrees
    └── backups/          daily database copies (7 kept)
~/Library/Logs/forge/     daemon logs (rotated)
```

---

## 15. Persistence

### 15.1 Rules

- One SQLite database per factory, opened only by forged (exclusive lock). WAL mode, foreign keys on, `busy_timeout` 5 s.
- **One writer:** each database has a single write connection owned by a store actor on its own thread; every change is a transaction (`BEGIN IMMEDIATE`). Reads use a small pool of read-only connections.
- **Events are the outbox and the audit log.** Every state change appends to `events` in the same transaction. Consumers (dispatcher, routine matcher, workflow engine, notifier, retro detector) keep their own offset and advance it in the same transaction as their own changes, so internal effects happen exactly once. External effects use idempotency keys (§16.4).
- Large content goes to the blob store, never into SQLite. Unreferenced blobs are swept weekly. A project's files are the exception (§10.2, ADR 55): their texts are rows, so a write is saved in one transaction with the call's result and the daily backup has them. That's at most 20 MB a project, in the database and in each of its daily copies. So are the pictures of results (§10.5, ADR 70): at most 40 MB a factory, the oldest go first.
- Migrations run with a backup first (`VACUUM INTO`); a daily backup is kept for 7 days. After a project is deleted (§4.4) forged rewrites the database (`VACUUM`), empties its write-ahead log, makes a new daily backup and then removes the older ones and those of before migrations. A copy with a name of your own stays. Events are kept 180 days.
- Timestamps are UTC milliseconds; ids are UUIDv7; human-readable numbers (run #152, card #61, INC-7, PR numbers come from GitHub) come from counters.

### 15.2 Tables

| Area | Tables |
|---|---|
| Identity and config | `actors`, `config_snapshots`, `counters` |
| Conversation | `channels`, `messages` (with visibility and trust) |
| Runs | `runs` (authorization, workspace, root id, depth, tainted, budgets, usage), `run_messages`, `run_steps` (started/finished/unknown), `file_changes`, `permission_decisions`, `run_grants` |
| Things waiting on you | `approvals`, `proposals` |
| Bots together | `bot_faces`, `notes`, `memories` (+ full-text index), `memory_judged` |
| Workspace | `projects` (each with its board's columns), `deletes_unfinished`, `cards`, `card_copies`, `card_checkouts`, `card_arrivals`, `cards_held`, `artifacts`, `project_files`, `project_file_versions`, `results`, `result_pictures` |
| Routines and workflows | `routine_state`, `routine_fires` (unique per routine and event key), `workflow_runs`, `workflow_steps`, `worktrees`, `pull_requests`, `incidents` |
| Integrations and infrastructure | `mcp_servers`, `mcp_tools`, `processes`, `events`, `consumer_offsets`, `usage_daily` |

Columns are listed in Appendix A. Each bot keeps at most 500 memories, and the one with the lowest score makes room for a new one. One that's replaced, dropped, deleted or let go keeps its row, so that no number is used twice; 30 days later forged's hourly upkeep deletes its text, tags and reasons (§5.3).

---

## 16. Security

Forge assumes that anything a bot reads can contain instructions written to steer it: user messages from customers, emails, what's written on a card, files, web pages, tool results, error messages and logs. Prompt injection is treated as a boundary problem, not a prompt-writing problem.

### 16.1 Untrusted input

- Every piece of content carries a trust label: **you** (typed by you), **factory** (committed definitions), **bot** (written by a bot), **external** (email, web, MCP results, logs, production errors, installed templates before you approve them).
- A run that has read external content is marked **tainted**. Its memories carry the `!` mark, its proposals are marked as tainted, it can't widen any permission, it can't send anything outside (email, comments on other repos) without asking, and it can't start other bots itself except as a workflow step, or by your yes to moving a card into Ready (§10.1). A routine of yours still starts on what such a run does to a card, as on any change (§9.1), and its run is tainted if the card is, or a message on it that it's given. A run asked on a card is tainted the same way by what it reads there, whoever asked.
- A project that a tainted run proposes starts none of its cards' bots: the cards go to Backlog, marked, and the ask says so first. If a routine of yours starts on them, the ask names it (§10.1).
- A tainted run proposes no bot and no new instructions for one, by your yes either: it's refused, and told that you can ask for it in a new message (§10.1).
- A version of a project's file (§10.2) is marked if its run was tainted as it was written, or if it replaces or puts back a marked one. Reading a marked version taints the run, and so does listing the names of marked files, since a name may be somebody else's words. So a run is told of one by its number, its bot and its card, and the event about it has no name.
- A run is told of a marked memory by its number, who saved it, in which run, and its project, never by a word of its text, tags or reason, so that doesn't taint it. Reading one by its number does. A tainted run replaces, drops and judges no unmarked memory, what replaces a marked one is marked, and a marked one never becomes one for every project (§5.3).
- What the lead is told of the factory (§6.1) never taints it, or one bad card would keep it from asking other bots. Words from a card, run, message or ask that's marked tainted are left out: its number, kind and state stand there, with `its words are left out: it read outside content`. The name of a factory file you're asked to trust (§8.6) is told only if a version of it was trusted before; of a new one it's told that its name is left out, as Forge doesn't know who chose it. Every other word a bot or a program wrote is fenced as untrusted, and secrets are taken out as everywhere (§16.2).
- ops passes developer a **structured incident record** (error type, location, counts, first-seen time, a redacted sample), never raw log text.
- Mentions found in external content go to Waiting; they never start runs directly.

### 16.2 Credentials

- Secrets live in the macOS Keychain, managed by forged, under the factory's name (`acme/STRIPE_TEST_KEY`), so one factory can't use another's. They never enter model context, chat, memory, logs or the factory repo. Factory files name secrets; each person sets the values on their own Mac.
- Bot commands run with a reduced environment: only variables listed in the bot's config; tokens are never inherited from your shell.
- **A bot never sees a secret's value**, only its name. A secret reaches a command only if the bot's `secrets` list grants it to that command's rule (§4.2): forged puts the value in that command's environment, under the secret's name, when it runs it, after the command's own permission check. A run that has read external content asks you before a command of its gets one. An ask names the secrets each command of the line would get, and your answer gives each only those: a line with a command that would get another isn't run, and is asked about again. An answer that keeps a rule isn't offered, nor a rule proposed for the team written, if the rule covers a command that would get a secret the ask didn't name for the command the rule is kept for. A grant you take back is gone from every run at once, those under way included, except for a command line that has already started; one you add reaches runs that start after it, or go on after it once forged restarted. Once a rule lets a command run without asking, a secret you grant that command later is given without asking too: your grant is the decision. A command whose secret isn't set on this Mac isn't run, and the bot is told which name is missing. The journal records which secret names each command was given. A bot can't ask for a secret: only you grant one, in `bot.toml` or on the Secrets page.
- **Settings lists the secrets** (`/secrets` opens it there), every one by name: whether it's set on this Mac, which bots it's for and when it was last given to a command. The lit one names every command that gets it. You set, replace or delete values there; they're never shown. While you type one, it's said where values are kept and who gets this one.
- Pushes, pull requests and merges are performed by forged itself with its own credentials, on the bot's behalf, after the permission check. Bots never hold the GitHub token.
- Command output and tool results pass through a redaction filter (known key formats, Keychain values, `.env` values) before they reach the model, the chat or the log. Where Forge puts a label or a fence of its own around what a tool read (§16.1), that is filtered first and Forge's words aren't: a bot can write a `.env` file, and no value in it may take them away. In an ask, `.env` values hide no name of what's acted on (§8.4).

### 16.3 Checks that Forge runs, not the bots

A workflow step's pass condition is checked by forged, not taken from the bot's word:
- **Tests:** forged runs the configured test commands itself and reads the exit code.
- **Regression test** (heal-incident): the new test must fail on the commit before the fix and pass after it.
- **Review:** reviewer starts with a fresh context (the diff, the card, the spec), not the developer's conversation.
- **CI:** the PR's required checks must be green on GitHub.

### 16.4 Doing things exactly once

Every side effect (commit, push, PR, merge, revert, email, MCP call that changes something) is written to the log as *intended* before it runs and *done* after. If the daemon stops in between, the step is marked **outcome unknown** on restart and forged checks the real state (does the commit, PR or merge exist?) before doing anything again. Idempotency keys prevent duplicate side effects.

### 16.5 Circuit breakers

- A routine that fails 5 times in a row switches itself off and says so where it writes (§9.1).
- A factory-wide daily budget (tokens, and optionally a cost limit) stops new automated runs when reached; interactive runs ask first.
- Repeated identical failures in a workflow step stop the workflow after its attempts.

### 16.6 Templates and skills from others

Installed templates and skills are untrusted code: pinned to a commit, shown in full before install, routines installed switched off, permissions exactly as you approved them at install.

### 16.7 The local socket

forged listens only on a Unix socket in your user's Application Support folder, permissions `0600`. Each client connection is checked against your user ID. No TCP listener in v1.

### 16.8 Terminal safety

Text from outside (tool output, emails, model replies) is stripped of ANSI and OSC escape sequences before the TUI draws it, so it can't rewrite the screen, set the window title or create hidden links.

What you're asked to OK is shown more strictly, since your answer covers all of it: a mark stands where something would be hidden (`␛` for an escape sequence, `⟨U+202E⟩` for a character that turns text around, `␊` for a line break in a command), and an ask with more to say than the screen holds says how many lines it leaves out and that `forge approval show` prints them. A terminal too short for that takes no answer.

### 16.9 Accepted risks in v1

- **Interactive commands run as you, without a sandbox.** Allowing `cargo test` effectively lets that bot run any code it just wrote.
- **A secret given to a command reaches any code that command runs**, including code the bot just wrote, and the sandbox doesn't cut the network (§8.6). Redaction keeps the value out of what the bot reads, not out of what that code sends. Grant bots only test or staging keys you can revoke, never production ones.
- **Auto-merge without a human** once earned and within limits (§9.5). The guards are forged-run checks, never-auto-merged paths, size and daily limits, the 30-minute watch with automatic revert, and the retro.
- **Command output you share with bots is sent to Anthropic** through Claude Code, after redaction.
- **Team permission rules arrive through `git pull`** and apply once committed.
- **Nothing is watched while the Mac sleeps.**

---

## 17. The TUI

Deleting a bot has no terminal-screen key or form: use the Mac app or `forge bot delete <id>` (§5.6). The Mac app takes these screens' place (ADR 69); its deletion shortcut and confirmation are in [docs/spec-mac.md](spec-mac.md) §7.

### 17.1 Layout

Every screen: the sidebar with the places at the left, from 110 columns; the page of the place that's lit, with a header line that names its views (§17.2); and a one-line footer under both, with the keys that do something to what's selected right now and, in plain words, how Forge's background service is doing. Under 110 columns the sidebar is hidden, and `esc` opens it over the whole screen. The header then names the place too, and at its right **◆ N waiting** with the key `^o` that opens what waits, while something does. Where that doesn't all fit one of the four columns between the names goes first, then `^o`, then the word `waiting`, then the name, which the page's first line says instead; `◆ 3` always shows. A screen says a thing once: no line sums up the list under it, a list's name has no count of its lines (a board's column has one: its cards scroll), and what's picked shows only what its own line leaves out or cuts off. Lines out of view are counted under those in it, except in the runs and the log, which only go back in time; how many there may be of what has a limit isn't said (`forge memory list` says it of memories, and `--gone` lists those that went in the last 30 days). The footer repeats nothing the page says either: what waits on you is counted once, in the sidebar or the header, and a key the page names itself (`@`, `/` and `!` in an empty composer) isn't named again under it. One text size, two weights, one accent color, green and coral for status and diffs only. Every status uses a glyph and a word, never color alone; `NO_COLOR` is honored. One row of the screen is lit, the one the keys are on, with a `›` in the accent; without color it's reversed. What a list is on without the keys, and the place and the view you're in, have a muted `›` and aren't lit; while you write, nothing is.

The layout follows the terminal's size, from 60×20 up. Text shares one left edge in each pane, with marks (`#`, `›`) hanging in the two columns before it, and a line of a message is at most 100 columns however wide the terminal. The page has all of the width beside the sidebar, never less than 80 columns there; a chat and a card have the whole page. Where a list has its text beside it depends on the page's width, 110 columns, so on a terminal of 140 with the sidebar. A chat shorter than its page ends at the prompt; a card's page starts at the top. Blank lines around a screen's parts appear from 30 lines up, one over the header and the sidebar among them. The footer's state shortens before its keys do: said in full, `● Forge is on`, while the keys said nowhere else fit beside it, and as `● on` before how to send and how to move would go. How many bots are working it doesn't say. While a run waits for your Claude limit to reset (§7.2) it says `! at Claude's limit until 14:05` instead, with the latest reset still ahead if Claude Code gave one, and shorter down to `! at a limit` before a key goes; not where the view `used` has the row that says that the limit is reached.

**Overview first** (ADR 27, ADR 63). Every screen shows the work in words: who is working on what, what's done, what failed, what waits on you. A page shows what's useful, always, and leaves the rest out: `forge file show`, `forge memory list` and `forge run show` have it. Only what a run did step by step folds, in a chat and on an open card: the details are each tool call, the time and the run's number over each message, the card's history (§17.2), Forge's lines about a plain yes of yours (§6.6), and all of what a command or a check printed. `v` shows or hides them on an open card, and `/details` anywhere. One switch, kept on this Mac, holds for every chat and every card. What you're asked to approve never folds (the command, its folder, the secrets it's given, `as you`, a read-outside-content warning, the diff of a file that controls bots), nor do the marks that something went wrong (`failed`, `outcome unknown`, `tainted`, `interrupted`): a fold leaves one line that names them. In the chat, a run's messages in a row share one such line under the last of them (`· 2 edits · 3 commands · 1 failed`), and a run that has ended stands as its last message, whose line counts the others too (`· 6 earlier messages · 4 edits`); a click on it shows that run whole, with its steps, and a second click folds it again, kept nowhere, while `/details` shows every run's. The line names a project's file the run wrote (`· wrote websites.md · 12 reads`), with `!` before one marked as in §17.2, or says how many (`wrote 2 files`), and a click on that opens it. A run that ends while you look at it stays whole until you leave.

### 17.2 Navigation

The places stand at the left, in this order: `◆ waiting` and how many, with `factory` right under it; the projects; the bots (ADR 58, ADR 68). `git` joins them once Git is built. The lit place's page shows at once, and over it the header names its views, with a `›` before the one you're on: a project's `board · chat · files · about`, a bot's `work · instructions · permissions · skills · memory`, the factory's `chat · activity · used · knowledge · settings`. Waiting has none. A view that isn't built isn't named, so a bot has `work · memory` for now, and `files` is there once the project has some. Projects stand the main one first, then the newest, and the quiet ones last; one says `asks you` if something there does, and nothing else. A project is quiet with no card open, nothing that waits for you and nothing written there for three days; the main one never is, and a message or a card in Ready brings it back. The bots are the whole team, the lead first, each by its id and without a state. Under the projects, also when there's none yet, a last row says `+ new project` where a bot has the rule for it (§8.1): `⏎` or a click on it is `/new-project` without words (§6.4). It's no place, so passing it opens nothing and the page you see stays. Projects and bots scroll as one list under `waiting` and `factory`, which stay, and a last row counts those out of view. If the lit place goes, the next is lit and the prompt's rule says which went.

While you go through the places, each page shows what's loaded already, and the rest is loaded once you rest on it for a quarter of a second. Passing a place opens nothing, drops no draft and counts nothing as read. The factory opens on its chat the first time, then on the view you left it on. Without a factory only `factory` is there, with the views `new`, the form that makes one and where Forge starts, and `settings`.

- **waiting:** everything waiting on you, oldest first, whatever its kind (done, permission, run start, gate, question, proposal, interrupted run); each item is also posted where it arose. One is open, the lit one, and `↑`/`↓` light another. Every other is one row, also where it would fit whole: who, on which card, and at its right what it asks in a word or two (`done?`, `run a command?`), after a `!` if its run had read content from outside and a `×` if its work didn't come in before. The card's title gives way first, and never its number or what's asked. Those without room for their row are counted. Only the open one takes keys, only while the keys are in the page, and only while its answers are in view: one taller than the page is read on with `pgup`/`pgdn` and the wheel, and a key pressed past its answers only brings them back. An ask is answered with its card's keys, an interrupted run resumed (`r`) or discarded (`d`), and `⏎` opens the card or the chat it arose in, and answers nothing. What's lit is held by item from the start, so an item that's answered elsewhere or comes in front never moves a key onto another. Every item, an interrupted run too, settles before it takes a key: once it's lit and its page is on screen, which it isn't while the places cover it (§17.3).
- **a project** opens on its board the first time, then on the view you left it on.
  **Its board** has its cards in columns: backlog · ready (starts the assigned bot) · in progress · review · done, or the project's own (§4.4). A column without cards isn't shown, and with no card at all the prompt says `Write to shop for a first card`. Two columns show on a page of 60 cells, three at 80 and all five from 120, none wider than 40; those out of view are named with their counts in a row over the others, on the side where they are, and it says `asks you` if one of their cards does. A card is its number and title, on up to two lines where the column has room, and under them its bot's face and its run's status or why it hasn't started. One whose run ended by itself says `◆ finished`, and in Done nothing of its run. One whose run stopped at your Claude limit (§7.2) says `waits for Claude`, without a mark, as it asks you nothing. Done has the newest first. What's lit is held by the card and not by its place: a card that moves to another column stays lit. If the card you have open leaves the project, you're back on the board, which takes no key until you've stopped typing for a moment, and the prompt's rule says so (`#83 is no longer in shop`).
  **Its chat** is §6.1's. Scrolling up to the oldest loaded message loads the ones before it, up to the chat's first; where those loaded don't fill the page, older ones load by themselves, on a card too. What you're reading stays where it is when messages arrive above or below it.
  **What it's about** is its folder on this Mac, or that it isn't linked here and the `forge folder link` that links it; whether it's the main one, where work goes that names no project; its bots, its routines (when each is next or what starts it, and what it starts, or that it's off; where none starts, why, and what to do about it), the tokens its runs used today and this week, and then the text. No key here deletes a project: the Mac app does, and `forge project delete` (§4.4). One that's deleted while you look at it goes from the places like any other that goes.
  **A project's files** are a list, the last written first, with the text of the one that's lit beside it where the page has 110 columns, else under it. A line has the file's name, who wrote it and when; over the text stands the card it was written for, which a click opens, if there's one, and what the line had to leave out. `!` before a name says that the file was written after its run read untrusted content (§16.1), and the text says so too. `↑`/`↓` light another file and `pgup`/`pgdn` read on. `⏎` opens a copy of the lit one in the Mac's text editor (§10.2), once its text is there; the prompt's rule says that it's a copy and that a bot changes the file, or in one line why it didn't open. A new version takes the old one's place as you read. Older versions aren't shown. When the lit file is removed the next one is lit, or you're back on the board if it was the last, and the prompt's rule says so.
  **A card** has its title and one line of facts on top. It stands under its project's views, with `board` as the one you're on, wherever you opened it from. Only its labels are cut, where the facts would take more than three rows. A line under them says where its work is, follows the work, and says why if that's your checkout (§7.1); its copy's folder `forge card show` names. Then comes what the card asks for, as the card's own text and not as a comment: at the title's left edge, without a name, a time or a bar. When a bot wrote it, one muted line over it says so (`written by lead`), with `! tainted` if a run that had read untrusted content wrote its title or its text (§16.1), and the text has the edge down its side that a bot's words have, so it never looks like yours. Over a text of yours, or without a text, the mark stands first among the facts instead (`! tainted title`, `! tainted`). While it isn't known who wrote the title of a card without a text, the facts say `title by someone`. `forge card show` names who wrote a text that isn't yours, and says after `trust:` that such a run wrote the title or the text. While it isn't known who wrote a text, it's drawn as a bot's, `written by someone`. A muted rule parts it from what was said on the card, once something was; a card without a text has neither. The card's history is no comment either, so it's hidden: who made, moved, mentioned and changed it, what started on it, and its copy made and removed. `v` shows it with the steps of its runs (§17.1), each in its place by time, and under a change what a bot wrote over. A plain yes you gave leaves no line on it either, and `v` shows those too (§6.6). What's neither always shows: Forge's other messages on the card, a run that failed or was stopped, work that didn't come in, and in the facts why it can't start. Its prompt writes on the card, and says before you send whether it starts somebody. An ask on it has the keys as it opens, with no answer picked, so another `⏎` does nothing; `esc` goes back to the board and the ask stays open. No key moves, adds, edits or assigns a card, and the one command that changes one is `/workflow`, which names the workflow it starts in ready: for the rest you ask a bot, in the prompt under the board (§17.3). What stays yours by key are the stops on an open card: `^c` for its run, or for your yes while its work comes in, and `space` for its workflow run.
- **a bot** opens on `work`: its cards in every project, and the card its run is on, or answers on when you ask it in a comment, if that's somebody else's; projects with work under way first, and in each what's at work, what failed, asks you or is finished, ready, backlog, then the three done last with a row that opens the rest. Work without a card has a row of its own. Under a card at work stand its bot's last message, what the run did and its newest command; under a failed one the message and what it did. `memory` has the bot's memories (§5.3) in groups, the newest first in each: `every project`; the projects, as in the sidebar; `project not known`; and `gone lately`, muted, with how each went in the last 30 days and when. Only groups that hold something are there. `!` before one says that it's marked, and `yours` at its right that you once wrote or edited it. Under the list stand the lit one's text where its row cut it, what `!` means, why the bot believes it, after where it was learned (`learned on #84`, or `learned in shop's chat`), its tags and when it was last used; under one that went also what stands in its place now, why it went and whose it was. `⏎` or a click on a card's number opens that card. No key changes a memory. What you write there goes to the factory's chat, to that bot (§17.3).
  **How a bot stands** is said here and on the cards, by each thing it works on, and never beside its name in the sidebar: `● working`, also while its run waits for another bot's answer; `◆ asks you`; `waits for Claude`, muted and without a mark, as it asks you nothing, and `◆ can go on` once the limit has reset and it needs your yes (§7.2); `queued`; `× failed`; `interrupted`; `■ paused`, for a run that was suspended and for a workflow run that you paused; `◆ finished`, until you say whether it's done; and before it starts, what the card waits for (`waits for #83`). A card whose work didn't come in twice says `◆ didn't come in` before anything else, until you've said what now. forged works out which of these it is, in one place, and sends the one word with each run, bot and card (`standing`): the terminal, the CLI and the phone choose only its mark, its color and what they call it. A bot without a run that goes is idle, which nothing says. Its face looks left and right while it works or its page loads, and is still otherwise. A roll call (§6.2) gives a bot no status and no row: its other work stands there, or nothing.
- **knowledge,** a view of the factory: the documents all projects share (§10.2), in the groups `Pinned`, `Documents`, `Decisions` and `Specs`, of which only those that hold something are named. A document's line says who last committed it and when, or `not committed`, and leaves out whole facts where they don't fit. Its text stands beside the list where the page has 110 columns, else under it. Over the text stand its title, what it is while it's pinned, what its line had to leave out, and its path. `⏎` opens the document itself in the Mac's text editor, or a copy if it isn't plain Markdown (§10.2). The prompt's rule says that it's a copy, or in one line why nothing opened (`× not opened: it isn't there any more`). `space` pins it, `pgup`/`pgdn` read on by what shows, and `t` lists the documents by folder.
- **git:** branches and worktrees, pull requests with their checks, commits with authors and runs, diffs.
- **factory:** `chat` is where the lead answers what belongs to no project (§6.1). `activity` is what goes on, in one list (§10.4). Where the page has 110 columns what's picked stands in full beside the list; in a narrower one the list has the page, `⏎` shows what's picked in its place and `esc` brings the list back. What's picked is read to its end with `pgup`/`pgdn` or the wheel, from its top once you've picked another line. `⏎` on a run shown in full goes to all its steps, on a routine to its newest run. On `routines`, `connections`, `runs` or `log` it opens that page, which says where it is (`activity · runs`), and `esc` or a click on `activity` goes back to the same line; `esc` from a run goes back to the list it was opened from. What's picked stays picked, and listed, whatever changes around it: a run once it has ended, so `^c` stops no other, and a routine once `space` switched it, so the next `space` is for the same one. A click on a card's number opens the card. What stands above the list and above the routines' and doesn't scroll with it is what's about every routine: why none starts, what came of pausing them; while they're paused, one that's on says `paused`. `used` is what the work used each day this week, under how much of your limits is used (§12).
- **settings,** the factory's last view: only what you set there, in this order: this Mac's display (colors, the mouse, whether the prompt shows), kept by the TUI in a file of its own, with `NO_COLOR` still winning, which the page says, `go on after a limit` (§7.2), and `bots at once` (§14.1), which isn't there without a factory; the factory's provider and default model; the secrets (§16.2); and the MCP servers that need connecting on this Mac. A part with nothing in it isn't there, nor is its heading. `⏎` changes the lit line and the footer says how. On `bots at once` it puts the keys on the number: a digit replaces it, `↑/↓` go one up or down, the next `⏎` keeps it and `esc` leaves it as it was; so do a click, leaving the page and losing the connection. One sentence stands under the lit line: what the setting does, which commands get a secret, or a server's address whole and why it last failed. Why something can't be read or kept stands on its line. For the secrets and servers it stands over them, and what was read before stays. When a secret isn't kept or deleted, `bots at once` isn't kept, or a server isn't connected, its line says why until the next `⏎` on it or until settings opens again; if you've left settings by then, or that line isn't whole in view, the chat says it instead. `/connect` connects a server only while the keys are in settings' list: if they're elsewhere once the servers are listed, it ends. A value you're typing is dropped when you leave the page, when the connection to forged is lost and when its line goes from the list. In the last two cases what you go on typing does nothing until `⏎` or `esc`, as it may be the rest of the secret. The last line says that everything else is in the factory's files and that a bot changes it; `/help` says which file holds what, and how a project is made and changed. Projects aren't listed there, as the places list them and `about` says their folders, nor routines, which `activity` switches. `/secrets` opens it on the first secret, and the prompt's rule says so if no bot is granted one.

### 17.3 Focus and keys

The keys are on one of three steps, or in the prompt: **the places**, **the page** (its cards, its list, its text), and **what you opened in it**. `⏎` goes a step in and `esc` a step out. An ask, a form or a warning that has the keys keeps them until it's answered or dismissed; `/` passes an ask by, since it doesn't answer.

- **In the places** `↑`/`↓` light another one, `←`/`→` change its view, `⏎` goes into the page, unless that has loaded with nothing in it to do, and `tab` to its prompt. A letter does nothing there, nor does a digit: an ask answers only once you're in Waiting's page. `⏎` on a chat puts the keys in its prompt.
- **Under 110 columns** the places have the screen to themselves, and between them and the page is a step of its own: the page's views, which `←`/`→` change. Only Waiting has no views, so there `⏎` goes from the places straight into the page. If the terminal gets wider or narrower the keys stay on their step. What the places cover takes no key: no ask or form in the page is answered and `^c` stops none of its runs.
- **In the page** `↑`/`↓` move and letters act on what's lit. `←`/`→` change the column on a board; else they do nothing. `home` and `end` go to the first and the last. A letter that's no key there does nothing. `⏎` on a project's file or a Knowledge document opens it in the Mac's text editor (§10.2), and the page waits for nothing meanwhile. What the prompt's rule says came of it stays until the next key, whichever that is, or until another row is lit; if you've left the row before a failure comes, the chat says it, with the file's name. `esc` from a card goes to its project's board, wherever you opened it from.
- **`^o`** opens what waits, from anywhere, while something does.

Arrows alone move everywhere; `hjkl` work in lists as unlisted aliases. The footer always shows the keys for the current focus, how to move first, and says what `⏎` goes into (`⏎ cards`, `⏎ answer`). What a key on a card came to stands on the prompt's rule until the next key.

**The prompt.** One composer stands at the foot of every page, as wide as the page, between a rule of its own and the footer's. It has no background, and in a terminal of 38 lines or more a blank line over your text and one under it. On a project's pages it writes to the project's chat, and on an open card there. Each project, each card, each bot's page, each ask and the factory's chat keeps a draft of its own, and the other pages that write to the factory's chat share that one's, so nothing you began for one place is ever in the prompt of another. When an ask goes, what you began to write about it is kept where the ask stood, with the bot named, and the prompt's rule says so. When a project or a bot goes, what you began to write there, on its cards too, is kept in the factory's chat, and the rule says so.

**Hiding it.** `⇧tab` hides the prompt under every page, and shows it again. So does its line in Settings, and it's kept with this Mac's display (§17.2). A screen has the prompt's lines while it's hidden. It's there again while you write: after `tab` on a page, and after any letter or `⏎` in the chat. It's there too while it says what came of a message you sent. `esc` puts it away and keeps your draft. `⇧tab` while you confirm a message starts nothing and keeps it as a draft. An ask's card and a form that have the keys use `⇧tab` themselves, and while you edit an ask's command or the completion list is open it does nothing.

**The prompt under a page.** Under every page you can ask a bot from there. Under an open card you write on the card instead (§6.2): the keys are the same there, and what follows isn't about it. `tab` hands the prompt the keys, as a click on it does; `esc` gives them back to the list.
- **Where it goes:** from a project's pages to its chat; from a bot's page, Knowledge, the factory's pages and settings to the factory's chat; from Waiting to where the lit ask stands. On a bot's page and about an ask Forge puts that bot's `@` before your words, unless your words name someone outside code. It keeps the name on its own line before a leading Markdown block whose interpretation the prefix would change, so the draft's other recipients and card references stay the same; ordinary prose and email keep a same-line prefix. Restoring an ask's draft to its chat follows the same rule. The empty prompt says where you'd write (`Write to shop about #64`, `Write to developer in the factory's chat`). The bots it names with `@` answer there, and the lead (§6.1) if it names none. A message whose only name is nobody's isn't sent: the page says why and the text stays.
- **What's attached:** its last line says where it's from, with the number of what's picked: `from projects · #61`, `from projects · file 7`, `from factory · run #152`, and else the page alone (`from knowledge`, `from factory`, `from factory · runs`, `from factory · log`, `from settings`). A message from a bot's page or about an ask has no such line: it names the bot. forged leaves that line out when it asks whether a message is only a stop (§6.2). It holds no title, name or path, since those are somebody else's words and yours would vouch for them. While you write, the prompt's rule shows the number at its right end (`#61`, `run #152`), however narrow the terminal, but none for a file, whose row keeps its `›`; it doesn't name the place, which the sidebar or the header does.
- **What it starts:** what the same message would start written in that chat (§6.2), its last line included, and you confirm it the same way: the prompt's rule names the bots, and first the card, where the message goes to that card (§6.2). Its work moves the card to In progress, and the page, not you, wrote its number: so it's confirmed even in a message that names no bot, and when it only waits there.
- **After it:** the rule says who is on it and where the answer comes (`lead is on it · its answer is in shop's chat`; after an `@all`, `asked all 13 · any answers are in the factory's chat`) until you write again or leave the page. Where that doesn't fit, whole facts go and never half of one: first where the answers come, then the bots' names, which are counted (`2 bots are on it`), then the rest. The names nobody has stay to the last (`no bot called @ghost`), since nothing else says them. After a message that went to a card, in the chat too, it names the card (`lead is on it · its answer is on #61`), and a click on the number opens it; a message that wasn't posted says why there, and its text comes back.

A `/` command written there opens the chat where what comes of it is said: the project's from its board or from a card of its own, else the factory's. A `!` line opens the factory's (§6.5).

**The completion list.** While what you type in the composer can be completed, one list shows above it: commands after `/` and then a command's arguments (§6.4), bots and people after `@` and projects and cards after `#` (§6.2), and what a `!` line could become (§6.5). `↑`/`↓` pick an item, `tab` fills it in, `esc` closes it (a `/` command you started is dropped; a message or a `!` line stays, and the list is closed until you type). `⏎` runs a command, opens the project whose whole name is all you wrote, fills in a mention or a card unless it is already written out, and runs a `!` line as typed unless you picked an item.

**The mouse.** It goes to things and scrolls, and changes nothing else. A click goes where a key goes: a place in the sidebar, or its `+ new project`, which puts the command in an empty prompt and sends nothing; a view in the header and **◆ N waiting**; a card on a board or a bot's page, which it lights, and opens once it's lit; a row of a list (a file, a run, a setting, an item in Waiting), which it picks; a command in the completion list, which it picks and doesn't run; `activity` over its runs or its log; a card's number wherever it's underlined (in a message, in a file, on a card), which opens that card (§6.2); a run's line of steps in the chat, or the project's file it names (§17.1); and a row that counts what's out of view (`↓ 8 more`), which brings it in; `↓ newer messages pgdn` on the prompt's rule, which is there while a chat has more below, always in the same words, and goes to its newest message. The wheel scrolls what's under it: the chat, a list, a project's column, the text of a file or a card, what's picked in `activity`, the sidebar's projects and bots. An ask stays where it is under the wheel: in the chat the messages behind it scroll, and in Waiting it opens no other ask, and reads on in the open one where that's taller than the page. Over a proposed project it reads the plan, in the chat too. No click answers an ask, runs a command, switches a setting or starts a bot. Taking the mouse stops a plain drag from selecting text in most terminals; hold `option` (iTerm2, Terminal.app) or `shift` (most others) to select as before, or `/mouse` gives the mouse back to the terminal until you run it again. The TUI gives the mouse back around a `!` command, when it quits and if it crashes.

| Action | Key | Action | Key |
|---|---|---|---|
| another place / another view | `↑` / `↓`, and `←` / `→`, in the places | open / confirm | `⏎` |
| into the page / out to the places | `⏎` / `esc` | open linked run or file | `o` |
| commands | `/` | show / fold the steps on an open card (§17.1) | `v` |
| find | `f` | add | `a` |
| shell | `!` | edit | `e` |
| ask a bot | `@` | delete (confirms) | `d` |
| stop a run | `^c` | toggle, pin, pause | `space` |
| back, cancel, later | `esc` | a card's text / a chat's newest message, while the prompt is empty | `home` / `end` |
| scroll a page's text | `pgup` / `pgdn` | | |
| help / quit | `/help` / `^q` | approve, allow, accept | `y` |
| complete | `tab` (`↑` / `↓` choose) | | |
| ask a bot from a page | `tab` | pause every routine (`/routines resume-all` ends it) | `p` in the factory's `activity` |
| hide / show the prompt | `⇧tab` | reject, deny | `n` |
| pick an option | `1`–`9` | bot permissions | `p` |
| run, resume | `r` | send | `s` |
| commit / push / revert | `C` / `P` / `R` (confirm) | | |
| your previous / next message in a chat | `^p` / `^n` | | |

### 17.4 States every screen needs

Empty (with the one action that fills it), loading, daemon not running (with how to start it), connection missing (with `/connect`), error (what failed, where to look). Long output is folded, and `v` on a card or `/details` shows it whole (§17.1). A bot's avatar is a face: 6×3 pixels in three cells on one row, or in six cells on two rows on a bot's `work` page from 80 columns. forged picks it from the bot's id when it first sees the bot: an outline and a hue no other bot of the team has while there are twelve or fewer; `bot.toml` doesn't set it (an `avatar` key from before is read and ignored). A bot keeps its face when others join or leave. Where the terminal can't draw it, a simpler face of the same width stands there. It stands left of the bot's name, over a message too, and on a card in a column. A face is always in its hue. A working bot's looks left and right (the TUI redraws for it only while something moves), and so does a bot's while its own page or, for the lead, the factory's chat loads, beside the word `loading…`; any other is still. The outline never says a state: where one is shown, a word beside the face says it, so a still frame without color does too. The sidebar and lists of names show none. A card on the board shows its bot's state only while the bot works on that card's run; otherwise the face is still. Idle has no word of its own. In the chat, your messages are headed "you" in the accent and nothing beside them; each bot's have its face and its name in its hue; the face over a reply being written looks left and right, as does the one beside the name of a bot that works and has written nothing yet, which says `● working` (one that reads for your `@all` is only counted, §6.1); and no bot's hue is near the accent; forge's notices are muted.

---

## 18. Testing

- **Determinism:** clock, id generation and randomness are injected; core code never reads the system clock.
- **Fake model** with scripted turns (text, tool calls, errors, chunk boundaries), driving a **fake `claude`** that speaks Claude Code's headless protocol and calls Forge's tools through `forged mcp`, so every scenario takes the path real bots take; a **replay** feeds a stored run back exactly; `forge run replay <run>` exposes it for debugging.
- **Claude Code:** tests with the real CLI are opt-in (`FORGE_LIVE_CLAUDE=1`), because they spend your subscription.
- **Fakes:** an MCP server (stdio and HTTP, crashes, slow calls, OAuth), temporary git repos, GitHub and Sentry over a mock HTTP server. Browser tests drive a headless Chrome against pages the test serves on `localhost`.
- **Scenario tests:** an in-process daemon on a temporary socket, driven through the real client, with snapshots of the event log.
- **Chaos tests:** kill the daemon at random step boundaries; assert no side effect happens twice and every unknown outcome is shown.
- **Permission engine:** table tests from TOML fixtures; property tests and fuzzing for the command parser.
- **Migrations:** database and factory-schema fixtures from every released version are upgraded in CI.
- **TUI:** snapshot tests of key screens, including escape-sequence stripping.
- **Bot quality:** evals with the real Claude Code run nightly and never block CI. Past incidents become replay tests for heal-incident.

---

## 19. Release plan

Each milestone ends with a test of what "usable" means. Sizes assume 2–3 engineers; only M3 and M4 can overlap. About 35 weeks to 1.0. From M1 the team builds Forge with Forge (§22).

| # | Milestone | Usable when |
|---|---|---|
| **M0** | Daemon and chat (3 wk): forged under launchd, socket and versioning, factory register and validate, bots from Git, streaming OpenAI-compatible adapter with a Keychain key, the factory's chat and bot chats, run journal, suspend, interrupt and resume, config snapshots, event log and subscriptions, `/doctor`, fake provider | You `kill -9` the daemon mid-reply; it restarts, the run shows interrupted, and `r` resumes it. Two TUI windows stream the same reply. |
| **M1** | Bots that change code safely (5 wk): file tools with the stale-write check, command parser and runner, environment capture, permission engine with all ask scopes and personal and team rules, git safety net and snapshot refs, your `!` shell, the log tab, run budgets, factory-file trust | developer fixes a failing test in your checkout after one ask for `cargo test`. `cargo test && rm -rf x` is refused. A `bot.toml` edited by a command isn't applied until you confirm. A bot's `reset --hard` can be restored. |
| **M2** | Workspace (4 wk): board, mentions, Waiting, memory with taint, notes, questions, custom channels, Files, proposals | You @qa from a card comment and press Enter. developer's @qa lands in Waiting. qa's skill change shows as a diff and applies only when you accept it. |
| **M3** | MCP, the browser and secrets (4 wk): stdio and HTTP, OAuth with Keychain, trust for new servers and changed tools, permission mapping, per-run instances; `forge browser` with a headless Chrome per run; secrets for bots' commands and the Secrets page | qa screenshots a page at two widths with `forge browser` and reads them, with `forge browser eval` asking. A remote OAuth server survives a daemon restart. qa's `npm test` gets a test key that the run's model, chat and journal know only by name. |
| **M4** | Routines and worktrees (5 wk): routine files and all triggers, guards and breaker, routine host, local trust, worktree manager, Seatbelt for automated commands, waiting asks with notifications, native GitHub | review-on-commit posts once per commit, even after a restart. Closing the lid across a scheduled time gives exactly one catch-up run. A teammate's daemon that isn't the host doesn't fire. |
| **M5** | Workflows and build-feature (4 wk): workflow engine (bot, check and system steps, attempts, gates), plan → Ready → workflow, lead intake, designer gate, PRs from worktrees with your merge | "Customers want CSV export" becomes a spec and 3 cards; Ready produces a PR with tests while your checkout stays untouched. Killing the daemon in step 3 resumes at step 3. |
| **M6** | First launch, setup, templates, retro (3 wk) | On a fresh repo, a new user goes from `forge` to a working team with a glossary in under 20 minutes. `/install <url>` previews everything and lands uncommitted, routines off. A retro proposal opens the right form. |
| **M7** | heal-incident with your merge (3 wk): Sentry error source, incidents, structured records, regression proof, PR with a human merge, wait for deploy, watch, revert as a proposal | In a staging drill, a seeded error produces INC-n and a PR whose new test fails on the base and passes on the head. After you merge, an injected error spike produces a revert proposal within 5 minutes. |
| **M8** | Earned autonomy (2 wk): auto-merge with every §9.5 rule, auto-revert once per incident, power assertion during watch, caps and kill switch | The drill auto-merges a qualifying fix, sends a fix that touches a migration to you, and auto-reverts a bad deploy exactly once, fully audited. |
| **GA** | Hardening (3 wk): migration and chaos tests, signed and notarized release (unsigned builds trigger Keychain prompts that block a background daemon), docs | All acceptance criteria pass; every M-build database upgrades cleanly. |

---

## 20. Acceptance criteria for 1.0

1. A user installs Forge, runs `forge`, and forged starts under launchd and survives a reboot.
2. After the first launch the lead reads the repo with your consent and proposes bots, and those you say yes to can work at once.
3. Bot definitions load from the factory repo and are validated; invalid files are reported, not half-applied.
4. A message that names no bot is answered by the lead; `@bot` typed by you starts a run after Enter.
5. Every run records exactly one authorization (§7.5). No run starts from bot-written or external text without your approval, except as a workflow step or an answer-only question.
6. Permission asks appear at the moment of need with all five answers; personal and team grants behave as specified; `never` always wins.
7. The command runner refuses unparsable or unpermitted parts of chained commands.
8. No bot can change the factory repo except through a proposal you accept.
9. A daemon crash mid-run never repeats a side effect; unknown outcomes are shown.
10. Memories, notes, questions and skill proposals work as specified, with taint marks.
11. MCP servers connect (stdio and OAuth), set up once and shared by the bots allowed to use them, and their tools are gated by permissions. Bots browse with `forge browser`, each run in a browser of its own.
12. Routines fire once per event on the routine host only, catch up once after sleep, and trip their breaker after 5 failures.
13. build-feature turns a request into a spec, cards and a reviewed PR in a worktree.
14. heal-incident turns a Sentry issue into a PR with a proven regression test; auto-merge happens only under every §9.5 rule; a regression after deploy is reverted once.
15. retro-bot posts a retro after Done or a finished workflow; accepting a proposal opens the matching form.
16. Runtime data never lands in the factory repo; a second person can clone the factory and run the same bots. A secret's value never reaches a bot's model context, chat, memory or log; only the commands granted it get it.
17. Every screen works at 80×24, honors `NO_COLOR`, and shows the keys valid for its focus.
18. The Forge repo is a project of the `forge-dev` factory; at least one Forge feature has shipped through build-feature, and no change to the protected paths (§22.2) was ever auto-merged.

---

## 21. Open decisions and later work

**Confirmed:** forged runs under launchd and starts at login, so schedules and self-healing work after a reboot.

**Kept as you decided:** routine files apply on `git pull` like other team changes; lead's cards start as soon as it creates them.

**Waiting for your decision** (the spec uses these defaults until you choose; each came from the architecture and research reviews):
1. **Auto-merge is earned and limited** (§9.5): first 3 workflow PRs merged by you, at most 5 files and 200 lines, no factory files, CI, migrations or lock files, one per day. The alternative is your original decision: merge whenever all checks pass.
2. **Automated commands run in the macOS sandbox** (writes only to the worktree; network allowed). Interactive runs are not sandboxed. The alternative: no sandbox anywhere.
3. **ops only reports.** Merges and reverts are forged's system steps, checked by forged. The alternative: the ops bot merges and reverts.

**Later:** mail and Datadog (1.1); argument-level MCP rules (1.1); the shared always-on daemon, cross-person approvals and a shared board (2.0); Linux; parallel workflow steps; a template registry; vector search for memory.

---

## 22. Building Forge with Forge

Forge is developed with Forge as soon as it can carry the work. Using it on itself every day is the main test of the product.

### 22.1 Two Forges

- **The Forge you run is always an installed, signed release.** Bots never work on the binary or configuration that runs them. They work on the Forge source repo like any other project, in worktrees.
- **Both in one repository.** `forge dogfood`, from any folder of your clone, opens the Forge that develops Forge. It's all in `.dogfood/` at the top of the clone, which Git ignores: `forge/`, a worktree on the branch `dogfood-run` where its bots' finished cards come in; `home/`, its data; `bin/`, the build that runs; `target/`, what was compiled for it. The first time, it makes them. It never reads or changes your own Forge, its data or its login item, and your checkout and its branch stay as you left them. `forge dogfood install` builds what came in (`--back` returns to the build before), and opening it asks whether to, when there's something new. Any other command is run in that Forge: `forge dogfood approval list`.
- **Upgrades are yours.** A merge produces a build; you decide when to switch to it (`forge upgrade`). The previous release stays installed (`forge rollback`), so a broken build never leaves you without the tool you'd use to fix it. The daemon never upgrades itself from its own merges.
- **A factory of its own.** The Forge source repo is the project of a separate factory, `forge-dev`, whose bots, skills and routines are kept apart from the built-in `starter` template that ships to users. It lives in the repo's `forge/` folder; its skills are also linked from `.claude/skills`, so people using other coding agents follow the same rules as the bots.
- **The rules it works by.** `forge-rust-style` (house rules), Microsoft's Pragmatic Rust Guidelines and Apollo's Rust best practices for writing code; the thermo-nuclear code quality review for every change before merge. reviewer runs the review; retro-bot proposes changes to the skills.

### 22.2 Protecting the code that controls bots

The permission engine, command runner and git safety net, sandbox, credential handling, factory trust, how bots' Claude Code sessions are launched and what their tokens reach, and the protocol decide what bots can do. Changes to them always need your review and are never auto-merged:

```toml
# forge/forge.toml
[auto_merge]
never_paths = [
  # …the defaults from §4.1, plus:
  "crates/forge-core/src/permissions.rs", "crates/forge-core/src/permissions/**",
  "crates/forge-core/src/command.rs", "crates/forge-core/src/command/**",
  "crates/forged/src/platform.rs", "crates/forged/src/platform/**",  # lock, Keychain, Seatbelt
  "crates/forged/src/trust.rs", "crates/forged/src/trust/**",
  "crates/forge-core/src/git.rs", "crates/forge-core/src/git/**",   # the git safety net
  "crates/forged/src/git.rs", "crates/forged/src/runner.rs",        # and the command runner
  "crates/forged/src/server.rs", "crates/forged/src/sessions.rs",   # what a session's token reaches
  "crates/forged/src/bridge.rs", "crates/forged/src/runs/claude.rs",  # how Claude Code is launched
  "crates/forge-proto/**",
  "relay/**",                             # who may pass bytes to a Mac
  "crates/forge-phone/**", "apps/ios/phone/**",  # the keys, the TLS, the pairing code
  "apps/ios/Packages/ForgePhone/**",      # the iPhone app's end of it
  "apps/ios/Packages/ForgeKit/Sources/ForgeStore/Entry.swift",  # when it pairs and forgets a Mac
  "apps/ios/Packages/ForgeKit/Sources/ForgeUI/Entry/**",        # and what it shows as it does
  "crates/forged/src/phone.rs", "crates/forged/src/phone/**", "crates/forged/src/rpc/phone.rs",
  "forge/skills/**",                      # the rules bots are written and reviewed against
]
```

The `forge-dev` workflows add one deterministic check step, `permission_fixtures`: a change may add permission test cases but never remove or weaken a deny case. A bot loosening its own limits, even by accident in a refactor, is the failure this section exists to prevent.

### 22.3 When each part starts

- **From M1:** bots make small fixes and add tests in your checkout of the Forge repo.
- **From M5:** build-feature takes Forge cards end to end. From here, Forge builds Forge.
- **From M7:** ops watches Forge's own crash reports and daemon logs, and heal-incident runs on Forge with your merge.
- Every run Forge does on itself can be saved as a replay test (§18), and retro-bot's proposals feed the Rust skills.

### 22.4 Cost

Rust builds are slow. qa uses incremental builds per worktree with a shared compiler cache and runs the full suite only before a merge. Model spend on Forge itself is budgeted like any factory (`daily_tokens`).

---

## Appendix A. Data model

Timestamps are UTC milliseconds. Ids are UUIDv7. Large content is a `blob_ref`.

- `actors(id, kind human|bot|system|external, ref_id, display_name)`
- `config_snapshots(hash PK, factory_sha, dirty, schema_version, body_json, created_at)`
- `counters(name PK, value)`
- `channels(name PK, source factory|bot|card|project|custom, created_at)`: the places that messages are kept under (`all`, `#80`, `shop`), a card's and a project's made with it, and old chats with a bot (`@qa`). `custom` is a channel from before projects.
- `messages(id, channel_id, thread_root_id, author_actor_id, kind text|shell|system|run_card|approval|note|question, body|blob_ref, visibility everyone|humans, trust, run_id, reply, created_at)`
- `runs(id, number, bot_id, user_actor_id, mode interactive|automated|workflow_step|question|setup|onboarding|roll_call, status, authorization_kind, authorization_ref, source_type, source_id, instruction, project, workspace_kind checkout|snapshot|branch|none, worktree_id, config_hash, parent_run_id, root_id, depth, workflow_run_id, step_key, attempt, tainted, taint_sources_json, limits_json, tokens_in, tokens_cached, tokens_out, cost_micros, created_at, started_at, ended_at, error)`
- `run_messages(run_id, seq, role, content|blob_ref, tool_call_id, created_at)`
- `run_steps(run_id, seq, kind model_call|tool_call|compaction|note_delivered|system, status started|finished|unknown|failed, tool, args_json, output, result, decision_id, usage_json, started_at, finished_at)` (`result` is the `seq` of the run's message with a tool call's result, which is stored only there; `output` is what else there is to say of a step, such as why it failed)
- `file_changes(id, run_id, project, path, op, before_hash, after_hash, at)`
- `permission_decisions(id, run_id, step_seq, capability, target, outcome allow|deny|ask|pause, matched_rule, scope, decided_by, at)`
- `run_grants(run_id, rule_json)`
- `approvals(id, kind run_start|permission|gate|interrupted|proposal|skill_change|trust|reconnect|escalation|budget|mention|done|question, status pending|approved|rejected|expired|superseded, run_id, workflow_run_id, requested_by, payload_json, resolution_json, resolved_by, resolved_at, via, via_shown, via_signature, created_at)` (`via` is the number of the phone it was answered on; the two after it are what a phone signed its answer with, `docs/spec-relay.md` §6.2)
- `phone_requests(phone, request_id, digest, result_json, created_at, PK(phone, request_id))`: what paired phones wrote, for 7 days, so that nothing is done twice (`result_json` is empty until it's done)
- `proposals(id, kind skill|glossary_term|adr|routine|permission|bot|retro, target_path, diff_ref, origin_run_id, tainted, status, approval_id)`
- `bot_faces(bot PK, shape, hue)`: which of the twelve shapes and the twelve hues each bot has, by number, from when forged first saw it until it's removed (§17.4)
- `notes(id, from_bot, to_bot, body, origin_run_id, status sent|delivered|applied|expired, finding, delivered_run_id, created_at, applied_at)` (`finding` is 1 for what a card's run left the lead to pass on, and 0 again once it's an ordinary note)
- `memories(id, bot_id, user_actor_id, body, tags, source_run_id, project, general, tainted, created_by, created_at, updated_at, last_used_at, use_count, why, replaces, same_as, score, weighed_at, merged_into, deleted_at, gone replaced|dropped|made_room|deleted|earlier_bot|faded, gone_run_id, gone_why)` + `memories_fts` (`score` is in hundredths; `weighed_at` is when the memory's current week began; `merged_into` is the one it became one with, for every project; `general` is 1 for one that's for every project, which names none; 0 without a project is one whose project isn't known; `replaces` and `same_as` are numbers of other memories; 30 days after `deleted_at` the body, tags and reasons are empty)
- `memory_judged(memory, run_id, held, card, at, PK(memory, run_id, held))`: what each run said of a memory, `held` 0 for one that was wrong, so that a card counts once; the run that saved it counts as one that said it held
- `projects(name PK, about, folder, columns_json, bots_json, main, created_at)` (at most one has `main`; `folder` is a name in `local.toml`; `columns_json` is empty for the five)
- `deletes_unfinished(id PK, erased, copies, folders)`: a deleted project of which something may still be on disk, without its name; `erased` once the database is rewritten; `copies` are the names of the older copies that are still to go, known from then on; `folders` are its runs' and cards' folders in Forge's own (§4.4)
- `watched_refs(folder, ref, sha)`: what forged saw last of each folder's branches
- `cards(number, project, column_key, column_id, title, description, priority, labels_json, assignee_actor_id, workflow_id, blocked_by_json, incident_id, version, created_by, created_at, updated_at)`
- `card_copies(card PK, repository, path UNIQUE, branch, base_sha, onto, there, tip, unlanded_json, changed_json, left_out_json, problem, used_at)` (`onto` is the branch the work goes back to; `there` is 0 before the copy is made and once it's removed; `unlanded_json` is a commit that's written and that the branch is still to take)
- `card_checkouts(card PK, why)`: a card that works in your checkout, and why it has no copy
- `card_arrivals(card PK, repository, tip, agreed_at, approval, turn, step, missed, unclean)`: your yes to a card's work (`tip` is the commit it's to; `turn` is its place in the folder's line, none once that's over; `step` is how far it is; `missed` is the last time it didn't come in; `unclean` says its copy has a merge's files)
- `cards_held(card PK)`: a card in Ready that starts once your checkout is on a branch
- `artifacts(id, kind glossary|decision|brief|product|design, title, repo_path, origin_type factory|project, pinned, created_at)`: Knowledge (§10.2), a row for each document so that it can be asked for by id and pinned (`blob_ref` and `origin_id` are there and unused)
- `project_files(number PK, project, name, yours, removed_at, UNIQUE(project, name))` (`number` is never given again; `yours` is one you sent)
- `project_file_versions(file, version, run_id, tainted, bytes, created_at, text, PK(file, version))`
- `routine_state(routine_id PK, local_enabled, trusted_hash, next_fire_at, last_fired_at, last_success_at, consecutive_failures, tokens_today, day)`
- `routine_fires(id, routine_id, event_key, status, run_id, workflow_run_id, fired_at, UNIQUE(routine_id, event_key))`
- `workflow_runs(id, number, workflow_id, version, config_hash, inputs_json, status, card_id, incident_id, worktree_id, authorization_kind, authorization_ref, root_id, depth, budget_json, started_at, ended_at)`
- `workflow_steps(workflow_run_id, step_key, attempt, status, run_id, outputs_json, started_at, ended_at)`
- `worktrees(id, project_id, path, branch, base_sha, head_sha, owner_kind, owner_id, state active|done|failed|orphaned|removed, created_at, remove_after)`
- `pull_requests(id, project_id, number, branch, head_sha, state, checks_json, merged_sha, merge_mode human|auto, workflow_run_id)`
- `incidents(id, number, project_id, source, external_id, fingerprint, status, opened_at, closed_at, card_id, workflow_run_id, merged_pr_id, revert_pr_id, reverted)`
- `mcp_servers(server_id PK, trusted_hash, status, last_error, oauth_secret_ref, updated_at)`
- `mcp_tools(server_id, tool_name, schema_hash, schema_json, annotations_json, first_seen, changed_at)`
- `processes(pid, pgid, start_time, owner_kind, owner_id, started_at)`
- `events(seq PK, ts, type, v, actor_id, subject_type, subject_id, run_id, root_id, depth, payload_json)`
- `consumer_offsets(consumer PK, last_seq)`
- `usage_daily(day, scope_kind, scope_id, tokens_in, tokens_cached, tokens_out, cost_micros)`

## Appendix B. Workflow file

```toml
[workflow]
id = "heal-incident"
version = 1
input = "incident"
workspace = "branch"
budget_tokens = 2_000_000
attempts = 3

[[step]]
key = "investigate"
kind = "bot"
bot = "ops"

[[step]]
key = "fix"
kind = "bot"
bot = "developer"
needs = ["investigate"]

[[step]]
key = "regression"
kind = "bot"
bot = "qa"
needs = ["fix"]

[[step]]
key = "prove"
kind = "check"
run = "regression_proof"          # forged runs the new test on the base and on the fix
needs = ["regression"]
on_fail = "retry:fix"

[[step]]
key = "review"
kind = "bot"
bot = "reviewer"
needs = ["prove"]

[[step]]
key = "wording"
kind = "check"
run = "glossary_lint"
needs = ["review"]

[[step]]
key = "pr"
kind = "system"
action = "open_pr"
needs = ["wording"]

[[step]]
key = "merge"
kind = "system"
action = "merge"
policy = "auto_merge"             # falls back to waiting for you
needs = ["pr"]

[[step]]
key = "deploy"
kind = "system"
action = "wait_deploy"
needs = ["merge"]

[[step]]
key = "watch"
kind = "system"
action = "watch"
minutes = 30
on_regression = "revert"
needs = ["deploy"]
```

The factory's `forge.lock` records each installed template's source URL, commit and file hashes. Updating shows a three-way diff (locked base, your copy, upstream) as a proposal. Ids are namespaced internally (`<template>/<bot>`) and shown by their short name when unique.
