# Pixelbots: specification v2.0

**Status:** implementation baseline, final
**Replaces:** *Initial spec* (v1.0) and *Spec decisions* (rules 1–59). Where this document and those disagree, this document wins.
**Product:** Pixelbots, a Mac app for technical people who use Git to manage their work
**Language:** Rust · **Platform for v1:** macOS · **Models for v1:** Claude, through Claude Code on your own subscription (ADR 6)

---

> **Accepted future behavior — ADR 72, not built yet.** Onur accepted card #305 revision 5 on 2026-12-31 at 18:57. The additions marked “not built yet” below describe the factory running under its lead; their card numbers name the implementation owners. Accepting this design turns nothing on. Turning on any of #306 to #326 needs Onur's yes each time. Existing factories start with new authority off. Boundary-changing PRs still need positive/refusal proofs, independent review and Onur's yes before main. No installation, new spending, protected-main approval, live trial, push or publication follows from design acceptance. Screens remain separate design work.

## 1. Goal

[PRODUCT.md](../PRODUCT.md) describes the audience, examples and rationale for Git.
A person describes a goal in chat, follows the work on cards and reviews the results.

For example, a software team can turn a feature request into a spec, implementation,
tests, review and documentation. Detecting a production error, repairing it and monitoring
the deployed fix is a longer-term goal. The person steps in when a bot asks a question,
when a check fails three times or whenever they choose.

### 1.1 Principles

1. **Chat is the control center.** Everything can be done from the factory's chat with a slash command or a plain sentence. The other screens are views over the same state.
2. **Bots are identities, not prompts.** Each bot has a stable ID, an avatar made from it, instructions, skills, knowledge, memory and its own permissions.
3. **Permissions are enforced by Pixelbots, never by the model.** A skill or an instruction can describe a tool but cannot grant it.
4. **Everything a bot does is recorded.** Every step of every run is saved before the next one starts, so runs survive restarts and can be audited.
5. **Definitions live in Git, activity lives in the database.** Bots, skills, routines, workflows and templates are files in the factory repo, shared with the team through Git. Chats, runs, memories and the board stay local.
6. **Autonomy is explicit.** Bots act on their own only inside workflows and routines that are written down in the factory repo, with limits.
7. **Start small.** v1 is one person on one Mac. Every design choice keeps the path to a shared, always-on daemon open.

---

## 2. Scope of v1

**In v1.0:** one user per daemon on macOS (teammates share the factory repo and run their own daemons); `forged` under launchd with Mac app and CLI clients; any number of factories; bots with permissions, memory and skills; projects with a chat and a board; slash commands; native Kanban board; Files, Git, Runs and Waiting screens; MCP (local stdio and remote with OAuth), each server set up once and shared by the bots allowed to use it; a browser for bots (`pixelbots browser`); GitHub and Sentry as built-in integrations; routines and workflows including self-healing; templates; first-launch onboarding; models through Claude Code on your Claude subscription.

**v1.1:** mail (inbox over MCP), Datadog, argument-level MCP rules.

**v2:** a shared always-on daemon for a team (shared board, chats and cross-person approvals); Linux; a template registry.

**Known limit of v1:** the daemon runs on your Mac, so nothing is detected or healed while the Mac sleeps. Events that happened meanwhile are picked up on wake.

---

## 3. Concepts

| Term | Meaning |
|---|---|
| **Factory** | A Git repo with bot definitions, skills, knowledge, routines, workflows and templates. One daemon can serve many factories. |
| **Project** | One thing the factory works on, with its own chat and board: a name, what it's about, its bots, the folder they work in and its board's columns (§4.4). Kept in Pixelbots’ database. Every card is in one. |
| **Main project** | The project made with the factory, for what needs none of its own: work asked for in the factory's chat or on a bot's page is for it, and what a routine, a workflow or Pixelbots writes about no card and no project goes to its chat. There's always exactly one. |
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
| **Finished (card)** | Its run ended by itself, or its workflow has gone through. Pixelbots knows that, and not whether the work is good, so it asks you (§10.1). |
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
| **Project file** | A text a project's bots write and read without asking, such as `websites.md` (§10.2). It belongs to that project alone and is kept in Pixelbots’ database, with its older versions. Not a file in the project's folder, which is code. |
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
  { rule = "pixelbots browser goto …",   mode = "always" },   # the bot's browser (§11)
  { rule = "pixelbots browser snapshot", mode = "always" },
  { rule = "pixelbots browser click …",  mode = "always" },
  { rule = "pixelbots browser screenshot …", mode = "always" },
  { rule = "pixelbots browser eval …",   mode = "ask" },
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

The bot ID identifies its history and private data. Change it only with `pixelbots bot rename` (§5.7), which carries those along; editing `id` or moving its folder by hand does not rename its identity. Unknown keys are an error, not a warning.

### 4.3 A factory from before projects

Two files that a factory had are gone, and one that's still there keeps the factory from loading, whatever you trust: Pixelbots names the commands that make what it said, and says to delete it.

- **`channels.toml`** listed channels: a name, its bots, its `instructions` and a `default_bot`. Pixelbots names a `pixelbots project new …` for each but `all`, which is the factory's chat now, or a `pixelbots project change …` where a project has that name: with its bots (every bot, if it listed none), its instructions as what the project is about, and the main project's folder. One that has a bot's name gets `-chat` after it. A file that lists only `all` is left alone. A channel's messages stay under its name, so the project made under it has them; without one they can be read, and nobody writes there. A template that brings the file can't be installed.
- **`boards.toml`** held the boards' columns. Pixelbots names the `pixelbots project change … --columns …` that gives each board its columns again.

The rest is brought along: each name that a card or a run had is a project, the default one is the main one and has the cards that had none, and the paths in `local.toml` are folders.

### 4.4 Projects

A project isn't a file: it's in Pixelbots’ database, with its chat and its cards (§15). You make and change one from the shell, or say yes to one a bot proposes (§10.1); no bot makes or changes one itself, and only you delete one (below). So nothing in the factory's repository, pulled or not, puts a bot in a project or changes what one is about.

```sh
pixelbots folder link shop ~/git/shop
pixelbots project new csv-export --about "Orders as a CSV file" --bots developer,qa --folder shop
pixelbots project change csv-export --columns 'Found=backlog,Draft it=ready,To send=in_progress,Customer=done,Declined=done:closed'
```

- **Its name** is a slug, for as long as it's there. It can't be `all`, a bot's id, or another project's name; a card's place (`#80`) is no slug.
- **What it's about** is text in your words, drawn as Markdown, a sentence or a few, 2,000 characters at most. Every run in the project is told it, a card's and that of a bot that isn't in it too, fenced and named as what the project is about. It changes none of a bot's rules or permissions, and schedules nothing (a weekly report is a routine, §9.1).
- **Its bots** are any of the factory's, or none; the lead is in every project (§6.1).
- **One is the main project,** always the same one. It's made with the factory, by `pixelbots factory init` or at first launch, and named after the folder with your code, or after the factory if there's none or a bot has that name.
- **Its folder** is a name that `local.toml` gives a path on each Mac, or none yet: then its bots work without files. Where a project's folder isn't linked on this Mac, its work doesn't start there, and Pixelbots says why. Its folder changes only while none of its runs or workflow runs is open.
- **What hangs on a folder is once for the folder,** however many projects name it: its GitHub connection, its watched branches and pull requests with their events, and trust in and redaction of what's in it. forged watches the folders that a project names. When a folder gets its first project, what's there already starts nothing. A folder that a project names can't be unlinked.
- **Which project a run is for** follows from its place: a card's from its card; a project's chat that project; the factory's chat and a bot's page the main one. It works in that project's folder and writes on that project's board, and on no other but to carry your words (§10.1).

**Deleting one** (ADR 71) is yours alone, on the Mac that has the factory: in the Mac app ([docs/spec-mac.md](spec-mac.md) §7) or with `pixelbots project delete <name>`. No bot has a tool for it, the lead can't propose it, and forged refuses it from a bot's session, a paired phone and a paired Mac. It can't be undone, and nothing is kept.
- **It asks first,** and says how many cards go, how many of them are open, and how many files. Only a yes deletes; in a script, `--yes` is that yes.
- **What goes:** its board and cards, its chat and what was said on its cards, its files (§10.2), its memories with those that went lately (§5.3), its asks and results, what its runs said and did, and its cards' copies of the folder (§7.1). What isn't committed in a copy is committed on its card's branch first.
- **What stays:** your folder with its branches and commits, the factory's bots, other projects and general memories. What was written about it elsewhere, as in the factory's chat, stays as it was written.
- **When it's refused:** for the main project, and while one of its runs or workflow runs isn't over, a card's work is coming in, a card has work that Git can't commit, or an ask is open (also one that would move a card into it). The refusal names it and says what to do. A delete stops nothing.
- **It's really erased:** all of it in one transaction, then from the database's free pages and its log, and the folders from the disk. A forged that stops in between goes on with it when it starts, and tries each hour what couldn't be done. Pixelbots’ older copies of the database go too, daily ones and those from before an upgrade, once there's a new one without the project (§15.1). That's done once for each delete: an older copy or a folder that can't be removed is tried again alone, and costs no copy made since.
- **What still names it** says so without its words: the event `project.deleted` has its name alone. A run keeps its number, bot, times and tokens, as the use of a day is counted from them, and a memory its number.
- **A card on another board that waited for one of its cards** waits for it no more, and goes back to Backlog if it was in Ready, so a delete starts nothing. A routine that names the project starts nothing and says why.

**A board's columns** are the five of §10.1, or the project's own: one line, left to right, each `Name=acts-as` or `Name=acts-as:id`, with `\` before a `,`, `=`, `:` or `\` in a name. What a column acts as is one of the five words (`backlog`, `ready`, `in_progress`, `review`, `done`) and is all that any rule reads: who may put a card there, what starts, what is released and which permission a bot's move needs. A board has one or more columns as `backlog`, `in_progress` and `done`, exactly one as `ready` and at most one as `review`, at most 5 in all, so all of them show side by side from 120 cells (§17.2). A name is one line of at most 16 characters, once on its board.

A column's `id` is its name in lowercase with `-` between words, unless given; it's what a card, `move_card` and a routine name. Keep the `id` when you rename a column, and its cards stay in it. An `id` that is one of the five words must act as that word. A card whose column is gone shows in the first column that acts the same (for `review` with none left, the first `in_progress` one); it isn't rewritten, so it's back when the column is. A column that acts as another word now counts as gone, so changing the columns never puts a card in Ready, starts one or releases one. Columns that a routine waits in can't be taken away.

---

## 5. Bots

### 5.1 Default team

A new factory has the lead and no other bot (§13.1). The others are what a bot it proposes may be like (§10.1), and `pixelbots factory init --bots` makes them at once, for scripts. None are hard-coded: each is an ordinary bot defined by files, shipped as the built-in `starter` template.

| Bot | Job | Default permissions |
|---|---|---|
| **lead** | Is in every project, and answers there what names no bot (§6.1). Knows how the whole factory is (§6.1). Interviews you about requests (grill-me), writes a spec and creates cards in Ready, which start the work. Proposes projects and carries what you tell it to the cards it concerns, in any project (§10.1). Proposes bots, and new instructions for them. | ask before reading files and Git's history, propose specs, board, propose projects and bots |
| **glossary-keeper** | Keeps words and decisions clear, so everyone means the same thing. | read everything, propose to `knowledge/` |
| **backend-developer** | Builds what runs behind the apps: the factory itself, the shell commands and the relay. | files, git, project build/test commands |
| **tester** | Tries out finished work and adds tests so that it keeps working. | files, git, test commands, `pixelbots browser` |
| **code-reviewer** | Reads finished changes and says what must be fixed before they're used. | read files, read git, comment |
| **ops** | Watches production, writes structured incident records, verifies fixes after deploy. Reports only: merging and reverting are done by forged (§9.4). | Sentry (read), board, comment |
| **designer** | Makes HTML mocks (kept as files of the project, §10.2), checks them in a browser, reviews UI changes. | create designs, `pixelbots browser` |
| **process-coach** | Looks back at finished work and suggests how to work better next time. Never acts. | read everything, comment |

**Not built yet — #311/#312/#315.** The lead coordinates scoped local work only after the relevant ADR 72 action classes are built and activated (§8.7). This adds no default permission: outside activation the existing user-rooted/proposal rules remain. Fixed-profile team assembly is later #315; the first fake rehearsal may use an explicitly approved starter team.

Optional: **architect** for design reviews and a weekly architecture check. Existing factories keep their ids until you rename them; old examples below may therefore still say `developer`, `qa`, `reviewer`, `domain-expert` or `retro-bot`. The lead talks with you, plans the work and hands it to the other bots. A factory that builds the Mac and iPhone apps calls those roles **app-developer** and **app-designer**; `designer`, where present, keeps its id.

Besides these permissions, every bot reads its project's files and writes them in its work (§10.2), without a rule: what designer mocks or what a bot found out for one project can be kept there.

### 5.2 Instructions, skills and knowledge

A run's context is built in this order, each part only if the bot's config lists it: system instructions → skills (loaded when relevant) → the names of the knowledge that fits (below) → the bot's memories, of the run's project and for every project (§5.3) → the request and its context references. The lead's runs are told how the factory is as well (§6.1). Every run but a roll call's, which has it with the rest of its bot's work (§6.2), is told its bot's other runs, so that a bot can say what it's working on: those in the same project that are queued, at work, wait or were cut off and can be resumed, as things stood when this run started, each with its card or the chat it's in and since when. It's five at most, newest first, with a count of the rest, and nothing if there are none. Runs that only answer aren't among them. The cards' titles are fenced as untrusted (§16.1), and one written after reading outside content is left out. A run in another project is left out, since chats and cards stay in their project (ADR 52). Context references point at content (a card, a file, a diff); Pixelbots fetches them through the same permission checks as tools. Whole conversations and whole folders are never pasted in.

**Knowledge** (ADR 67). `knowledge` in a bot's config lists kinds: `glossary`, `adr` (the decisions) and `briefs` (the specs). A run is told the names of up to 5 terms and documents of those kinds whose name or title shares words with its request, and none of their text. A word that fewer names have counts for more, and numbers don't count. They're fenced as data. If none fits, nothing is said.

**Looking it up.** With `read_knowledge` every run, a roll call and an answer to another bot too, lists and reads the glossary (whole, or one term), the decisions, the specs, all of the factory's skills with the files in their folders, those of installed templates among them, and what each bot is told, whatever its own bot's config lists. It needs no permission, changes nothing and doesn't mark the run. A long text is read 32 KB at a time. Documents and skills are read as they are in the factory's folder now, each a plain file inside it: a link, a file in a linked folder (even one that leads to another folder of the factory), a path that leads out, or a hidden file in a skill's folder (`.env`) is refused. `read_skill` refuses the same of a bot's own skills. So what they say may not be committed yet, and reading it doesn't mark the run, whoever wrote it. A bot's instructions are read as Pixelbots loaded them, so a bot you haven't trusted yet isn't there. No other file of the factory is read so, and no bot's memories. A `bot.toml` isn't either, even where a bot's config names it as its instructions; instructions that were loaded through a link aren't there either. Secrets are removed before a title or a description is cut, so no part of one is left.

### 5.3 Memory

A bot saves short notes for its later runs with `save_memory`, freely, and keeps them up itself. You see all of them on the bot's page, in `memory`, and change none by hand: tell the bot in the factory's chat, and it replaces or drops the memory in that run. Each memory records the run that wrote it and whether that run had read untrusted text: then it's marked `!`. Memories are local to your Mac and private to the bot, and never hold a secret.

**Whose it is** (ADR 67). A memory is of the project its run was in, and no run in another project is given it. A general one is for every project. A bot saves a general one (`every_project`) only in a run that your own typed message started and that has read nothing from outside. In any other run, such as a card's or a routine's, that's refused, and the bot is told to save it for the project. Otherwise one becomes general by itself: when the bot has said that two memories, each from another project, say the same, neither is marked, and their scores average 0.8 or more. The one with the higher score stays, with that average, and the other goes as replaced by it. One you wrote, when you still could, is general. One a bot saved before Pixelbots kept the project says `project not known`, until it holds in a run, which makes it that project's: Pixelbots doesn't guess.

**What a run is given:** up to 8 of its project, then up to 4 others, at most 6,000 characters, of which 1,500 are kept for the others. The others are the general ones and those whose project isn't known. In each group, those that share words with the request come first (SQLite full-text search), the highest score first, then the best match, then the newest; after them the highest scores of the rest while there's room. One whose project isn't known is given only if it shares words with the request. Each is fenced as data, with its number and whose it is (`from csv-export`, `for every project`, `project not known`). A marked one is told by its number alone, never its words: up to 4 that share words with the request, which doesn't mark the run. Only those that share words with the request count as used.

**Looking them up.** With `find_memories` a bot looks up its own, in every project: by words, the 10 that match best, or one whole by its number, with why it was saved. Found by words, a marked one is only named. Read by its number, it marks the run (§16.1).

**Why.** Each memory has a line from the bot on what it was learned from. Pixelbots adds the run and its card.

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
- `pixelbots memory list` says the score, and no page does.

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

**Not built yet — #318, only ADR 67 point 16.** Keep existing project-private memories, general-memory restrictions, scoring, marks, ownership and knowledge lookup. If fewer than half of the eligible runs given memories have judged them after two weeks, prompt once more in that same run before its final message. An explicit empty judgment counts as participation; merely receiving memories does not. Persist the follow-up so restart cannot repeat it. It creates no new run/session/routine/wake, is charged to the current run/card/day, and is skipped when stop, provider, budget or authority prevents it. A marked run cannot judge an unmarked memory; answer-only/read-only modes acquire no writing or judging powers. Do not rebuild memory to add this follow-up.

### 5.4 Getting better over time

- **Memories:** each bot keeps its own up, without asking you (§5.3): what you corrected, what a review found, what failed and why. It's told to keep what will help in later work and no record of a run, which on a card its reply already tells, and to prefer a test, a lint or a script where one would catch it, or a change to a skill of its own.
- **Knowledge stands above them.** It's the rules and facts for every bot, in Git, and a bot only proposes a change to it. A memory is something to weigh and never a rule. With `read_knowledge` every run looks up the glossary, the decisions, the specs, the factory's skills and any bot's instructions (§5.2). Another bot's memories it can't read.
- **Skills:** a bot may propose a change to a skill it uses. The change is shown as a diff in chat and waits for your OK, because skills are shared with the team through Git.
- **Retros:** retro-bot writes on a card after it reaches Done or its workflow finishes: what went well, what slowed things down, numbered proposals (new skill, permission, prompt change). With your OK it invites the bots concerned to discuss. Accepting a proposal opens the matching form (`/new-skill`, `/edit-bot`); nothing changes until you confirm.

### 5.5 Bots talking to each other

- **Question:** a bot may ask another bot a question during a run (`bot.ask`). The asked bot gets an answer-only run (it can read, it cannot change anything or start work), no approval needed. The exchange is shown as a thread inside the asker's message. Questions can nest at most 3 deep and count against both bots' budgets. Typical use: any bot asking domain-expert what a term means.
- **Note:** a bot may leave a note for another bot (`bot.note`), e.g. domain-expert telling qa that test names use an outdated term. The note is delivered into that bot's next run. The trail shows *sent → delivered to run N → applied*.
- **What others should know goes to the lead** (ADR 52), as a note with `leave_note`: every bot but the lead is told so by Pixelbots, in one sentence. Its chat stays in its project, and it needs no other way to reach the other bots. A note that a card's run leaves the lead is a **finding**, a workflow step's on a card included. It waits for that run to end, however it ends, and is then given to one short run of the lead's (§6.1), with all others of the same run. A note left in any other run is an ordinary one, and so is the lead's to another bot; nobody can leave one for itself.
  - **What it passes on says whose finding it is** and from which project (`from csv-export, passing on what developer found out there`). Pixelbots says so from what it keeps, not from the lead's words. A finding from a run that read something from outside marks the lead's run, and so every note and proposal it makes.
  - **How many wait.** At most 20 notes wait for one bot's next run. Findings aren't among them, however long their run goes on: one run may leave the lead at most 20 findings, whatever other runs left. Beyond either, `leave_note` is refused to the bot that calls it, with the reason, so no note is dropped unsaid. Findings that become ordinary notes are kept even beyond the 20, and then count.
  - **It's tried once.** If the lead's run fails or is stopped, if the day's tokens are used up, or if another bot leads by then, the finding is an ordinary note again: the bot it was left for gets it in its next run. Nothing is said of it and nothing waits for you. What that later run passes on says which run and project of the lead's it's from, not who found it.
- **Asking you:** a bot may ask you a question during a run (`ask_you`): what it's about, the question, up to four choices. It goes to Waiting and the run waits until you answer, with a choice or in your own words, on the Mac or on a paired phone (`docs/spec-relay.md` §7.3). At most 10 in a run, one at a time. A roll call and an answer to another bot ask you nothing. A question is no permission: only you answer it and only once, and your answer allows nothing. It holds no secret and neither does your answer, which is cleared of them first. A question from a run that read content from outside may be asked too, and says so where you answer.
- **Requests for work** from one bot to another (an @mention written by a bot) go to Waiting, unless they are steps of a workflow. A bot is told its teammates by name, without the `@`, and that writing `@name` asks for that bot's work and puts a request in front of you, so a plain name is how it only talks about one. Written on a card, the request is asked there and, once you approve it, answered there; it never makes the run the card's own. In a roll call (§6.2) a mention is text and asks for nothing.

**Not built yet — #309/#311/#312.** Inside active §8.7 scope, a structured peer request can start an existing scoped card's work without another typed human root. A marked run may ask a scoped read-only peer question; marks propagate to the answer-only child and back with its answer. Both questions and writable peer starts inherit daemon-recorded ancestry, stop/project state and card/day limits before queueing and at slot claim. Questions remain at most three deep; they do not start writable work. A clean lead cannot detach a marked or stopped parent. Arbitrary mentions in external text, program output, reports, roll calls or finding-delivery replies never select or start work. Outside activation the existing tainted-asker/start restrictions and human approval path remain.

**Not built yet — #311, consumed by #310/#313/#324/#326 and edge approvals.** Person questions have the durable chat/answer contract in §8.7. Several may be outstanding, displayed one at a time by separately designed apps; this is not a daemon-global single-question lock. Generic questions remain no permission, and reserved approval kinds keep their exact authorization semantics. The lead cannot answer any as the person.

### 5.6 Deleting a bot

Only you delete a bot, on the Mac that has the factory: in the Mac app ([docs/spec-mac.md](spec-mac.md) §7) or with `pixelbots bot delete <id>`. No bot has a tool for it, the lead can't propose it, and forged refuses both `bot.deletion` and `bot.delete` from a bot's session or a paired phone or Mac (ADR 71).

- **It asks first:** "This can't be undone." The question names its folder in the factory's repository, how many memories go, how many open cards become unassigned, and the projects that go on without it. It says that committed files remain in Git's history, and warns if changes in them aren't committed. Only a yes deletes; in a script, `--yes` is that yes.
- **What goes:** its folder, its memories in every project and for every project (those already let go too), its name in the projects' lists of bots, and what you always allowed it on this Mac. Notes waiting for it expire. The folder's removal is a change in your checkout: Pixelbots neither commits nor pushes it.
- **What stays:** its messages, runs, cards and commits, under its name and face. Its open cards become unassigned and start nobody; finished cards keep their assignee. A new bot with its id has none of its memories or its "always" answers.
- **Refused, with why and what to do:** the bot that leads until another does; one named by a routine, workflow or policy until that's changed; one with a run or workflow run that isn't over, or an open ask of it or about it. A delete stops nothing. forged reads the factory's files again before deleting, checks their trust, and checks work and asks again in the transaction that deletes.
- **Really erased:** its memories go in that transaction, then from the database's free pages and log and Pixelbots’ older backups, as for a project (§4.4). A new backup is made without them. The transaction also records the folder and local grants still to remove. A forged killed in between finishes that on opening the factory, before loading its files. Removing them is tried once; if something stays, Pixelbots says what and why, and doesn't later remove files you may have made there yourself.
- **A folder deleted by hand, or by a teammate's commit,** works as before: only the bot goes from the loaded team. This Mac's memories, grants and card assignments stay, and the bot gets them back if its folder returns. A delete through Pixelbots on one Mac doesn't erase another Mac's local data.

---

### 5.7 Renaming a bot

Only you rename one, on the Mac with the factory: `pixelbots bot rename <id> <new-id>`. `bot.rename` is refused from a bot's session or a paired phone or Mac. There is no bot tool and no proposal for it.

- The new id must be a valid, unused bot id, not `you` or `all`. An existing bot, its earlier history or personal grants, a reserved old id, or an existing destination folder makes the name taken. Finish its queued, working or waiting runs, workflow runs and open asks first; a rename stops nothing.
- Its memories and their scores, face, cards (open and finished), projects, notes, personal grants and individual model pin move with it. Its earlier messages and runs show the new id. Their words and Git commits are not rewritten.
- Its folder moves, and bot references in trusted settings, policies, routines and workflows change with it, including the lead setting. In prose, only explicit `@id` mentions and backticked ids move; bare words, front matter, URLs and code blocks never do. Files with ambiguous references left are listed for the operator. Command expressions, permission rules and other namespaces such as skill ids stay unchanged. No permission is widened or lost. Linked files and files outside the factory folder, including project `AGENTS.md` files, are left alone and listed for the operator to check.
- A new message or preview that @mentions an old id is refused with the current one; it never silently forwards work. Old ids stay reserved through later renames.
- The resulting factory is loaded from the planned texts before any identity changes; if it would not load, the rename refuses with its reason and changes nothing. Trust checks use the captured original bytes, never a second read, and include trusted paths missing from disk. Settle any trusted guarded file that is missing or differs before renaming, including a deletion you refused. Pending asks and new asks use the same typed bot and factory-file references; a project's paths never identify factory files. The exact file work, original personal grant entry and original pin bytes (including absence) are journaled before it begins. Both ids are barred transactionally from run or workflow admission, new-bot creation, proposals and asks until it finishes. A forged killed in between completes the same plan before loading the factory. Recovery accepts only the exact original or already-moved files, grants and pin; any divergence stops it. Folder and pin moves never replace an intervening destination. The file changes are yours to inspect and commit; Pixelbots never commits or pushes them.

## 6. Chat

### 6.1 The factory's chat, projects and bots

There are three places to write in: the factory's chat, a project's chat and a card (§3). The factory's chat, which is the lead's, and each project's chat are pages in the Mac app (§17.2). What you write on a bot's page goes to the factory's chat with that bot addressed, and is answered there (ADR 58). In the factory's chat is every bot; in a project's chat are the project's bots and the lead. A bot that's in a chat reads what's written there, and the bots you @mention answer; `@all` asks every bot that's in, and only those with something to say write (a roll call, §6.2). While it goes on, the chat shows one line that counts the bots that haven't finished and names none. What names no bot, the factory's lead answers (§6.2). What a project is about stands in its view `about` (§4.4). A project's chat goes with the project when you delete it, and so does what was said on its cards. A message that's only a stop ends the runs going on there (§6.2). A bot's work on a card is said on the card (§10.1).

**Chats with single bots are over** (ADR 51, 58). Nothing new is written in one, by you, a bot or Pixelbots. A message, a stop or a stored shell-output line for `@qa`'s chat is refused, and the refusal says where to write instead. A bot you ask without a card or a project answers in the factory's chat, and asks you there too. Old ones are kept in the database, and no page shows them. What still waited in one as Pixelbots was updated (an ask, a run that isn't over, a workflow run) has moved to the factory's chat with what its run had said, and is answered there.

**A chat has one name in Pixelbots’ words:** `shop's chat`, and `the factory's chat`. `#shop` is what you or a bot writes to name the project (§6.2).

**The factory's chat,** the lead's, is the one chat outside the projects (ADR 50). What you write there is the lead's to answer, unless you name another bot or `@all`; a run it starts works in the main project (§4.4). The lead has no other chat of its own: what was said in one, and in the chat of a bot that becomes the lead, joins this one in the order it was written. When another bot becomes the lead the chat stays, and that one answers there. The wire and the database call it `all`. `pixelbots say` writes there unless you say where, and `pixelbots say --in @lead` does too.

**The lead** is the bot `[chat] default_bot` in `forge.toml` names, or the bot with the id `lead` where that key isn't set. It's in every project, listed among its bots or not: it reads the chat, `@all` asks it, and it can't be taken out of one. Every factory has one: `pixelbots factory init` makes one always, also with `--bots` that leaves it out, and says so. A factory without one doesn't load, and Pixelbots says the line that names one: `default_bot = "qa"` under `[chat]`, or that a bot `lead` has to be added where there's no bot at all.

**What the lead knows** (ADR 48). The lead can say how it's going, since Pixelbots tells it how the whole factory is: the **overview**, made from the store and the config each time, by no model, and never kept.
- **What's in it:** what needs a look (a failed run by the factory page's own rule, §10.4, a routine that switched itself off, an MCP server that isn't connected or failed, the day's tokens used up); what's going on now and since when; what waits for you and since when; each board's open cards by column, with their bot; what ended in the last 24 hours, with the first sentence its bot wrote last; what's due next; and what's paused or switched off. Each part is bounded, newest first (what's due next: the first one first), with a count of what's left out.
- **Its runs open with a short one,** worked out as the run starts: ordinary runs, routines', workflow steps' and user roll calls. It begins with what changed since the lead's last run ended: cards that moved, runs that ended, new items in Waiting. Its answer to another bot doesn't open with it. An unasked report opens with only its batch's changed facts instead; it can read the overview with the same read-only tool. Neither a report nor a run that passes findings on (below) counts as the lead's last run, so what changed before one is still told; your `@all` does.
- **`factory_overview`** gives the lead the whole of it, or one part (`board`, `runs`, `waiting`, `next`), as it is then. It changes nothing and asks nothing, so a roll call and an answer to another bot may use it too. It's offered to the lead alone, and refused to any other bot that calls it, whatever its rules say.
- **What it's told to do with it,** by Pixelbots, after its own instructions: answer you first, in a few sentences, from the overview; ask at most two bots where only they know, and answer in its own words; say whom to ask where it's one bot's work, or make the card if you asked for the work; never guess, but say what it doesn't know and who does; and save what you decide and prefer as a memory, never how things stand.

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
copy of Pixelbots’ line or of the ask beside it. A picture is pointed to only through an existing safe
reference already exposed by Pixelbots to that audience; otherwise omit it and say Pixelbots cannot show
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

**Who is in a project is yours to say,** with `pixelbots project new` and `change` (§4.4). A bot that joins reads what was written before it came; one that leaves reads nothing there any more, though its runs that are going on finish in the chat. A bot that isn't in it reads the chat only for a run you start by tagging it there (§6.2).

**Where a run that no chat asked for writes:** on its card if it's about one, else in its project's chat, else in the main project's. That goes for a routine's run, for what a workflow tells you, and for Pixelbots’ notices about either: a run that a commit started writes in the chat of the project it's for (§9.1), a retro on the card it looks back on, and one on a schedule that names no project in the main one's. It never writes in the factory's, except for the lead's reports above. What Pixelbots tells and asks you about the factory itself (a changed file, an MCP server's tools) is in the main project's chat too.

**Not built yet — #311/#313/#315/#317.** Verified delegated local arrival can supply a completion fact to existing report batching; a lead's prose claim cannot. A typed supervision condition admits a bounded lead-control work run (§9.6), not a privileged report. Reports stay read-only/batched/optional/silent on failure, findings keep their restricted delivery tools, and the overview remains factual. Their automatic starts/use still count factory/day. Omitting marked words from an overview never clears stored provenance from scheduled descendants. Joining projects/fixed-profile assembly is allowed only within activated §8.7 scope; otherwise membership remains the person's choice.

### 6.2 Mentions

`@bot <text>` asks a bot to do something. After the `@` comes the bot's id, or its name in upper or lower case: `@qa` and `@Tester` are one bot where qa's `name` is Tester. A name counts in your messages and in bots' alike. What Pixelbots shows is the id, the lead's too: a name only finds a bot and calls it (ADR 58). An id always comes before a name, and a name is no mention if two bots have it, or if it's `all`, `you`, `forge`, your handle or another bot's id. A name with a space isn't one either.
- **Where one counts** (ADR 33): at the beginning, or after a space or `(`. Marks for bold, italics and strikethrough (`*`, `_`, `~`) don't hide it: `**@qa**` asks qa where `@qa` would, and `a**@qa**` is text as `a@qa` is. **In code nothing counts,** whoever wrote it: no mention, no `@all`, no card's number, and a message with a word in code is no stop. Empty code or punctuation alone in code doesn't cancel a stop. Code is what stands between backticks in one line, closed by as many as opened it, and a block between lines of three or more backticks or tildes. A block ends only at a line of the same mark, at least as many as opened it; one that never ends goes on to the end of the message, or of the quote it's in. Backticks that never close hide nothing. A block can open after list markers, including nested ones. Quotes set in by four or more columns outside a list, and code marks inside a closed HTML comment, are literal as drawn, not code. Backticks in literal pipe rows and link definitions are literal too; a parsed table's cells do read code marks. The page's generated final card line (`from projects · #61`) is read separately: an open block above it cannot hide its card. Clients draw as a link, and mark as your name, exactly what counts.
- Typed by you: the app's line over the prompt says whom the message starts and where it goes; Enter sends it. Bots asked by `@all` alone only read.
- **A message that names no bot**, typed by you in the factory's chat or a project's, starts the lead (§6.1): an ordinary run (`you_confirmed`), at once and without a confirm line. Four things still start nothing: a message with an `@name` nobody has (`@desinger look`), so a slip isn't sent to someone else; one that names only you; stored shell output, and sharing it (§6.5); and anything a bot or Pixelbots wrote.
- Written by a bot, or found in untrusted content (an email, a file, an error message): goes to Waiting.
- Several mentions in one message create one run each. `@all` in the factory's chat or a project's calls the roll of every bot in it (below); one you also mention by itself gets its ordinary run instead, and no bot gets two. No bot may have the id `all` and no handle may be `all`. Written by a bot, `@all` starts nothing, as any mention a bot writes.
- On a card, what you write is a message there, and who answers goes by the card (**Writing on a card**, below).
- The app offers bot mentions after `@`; its spec defines completion (§17.3). The daemon's rules above decide which mentions count, whichever client sent them.

**Roll call.** Your `@all` in the factory's chat or a project's starts one run for each bot in it (mode `roll_call`, authorization `you_confirmed`) that only reads, and says one thing or nothing. So the chat stays quiet, and nothing a bot does there puts anything in front of you.
- **It only reads:** the files in the project's folder and its own skills, where its rules allow that without asking, its own memories (§5.3), the project's own files (§10.2), and for the lead the overview (§6.1). It writes no file, neither in the folder nor one of the project's own, runs no command, uses no MCP server and no browser, asks no bot, makes no card, note, memory or proposal, and is no card's own run, whatever cards the message names. So `@all fix your own flaky tests` gets answers and no work: mention the bots that should do it. Notes other bots left for it wait for a run of its own.
- **It never asks you:** a call a rule says `ask` about, or that no rule covers, is refused, and the bot answers with what it knows. One that reaches a budget or your Claude usage limit, or that forged stops in the middle of, ends as failed. `@bot` and `@you` in its answer are text.
- **It says one thing or nothing:** only its last reply is posted, with nothing streamed or said before it. A bot with nothing to say answers `[nothing to add]`, which is never posted; nor is an empty reply.
- **What it's told:** that you asked every bot at once and they don't see each other's answers; to speak about its own work only, in one or two sentences of at most 40 words, and only of work of its own that was finished or went wrong lately, a problem that holds it up, or an answer that's its to give; that nothing has changed, what it said there before and what already waits for you aren't worth a message; and what Pixelbots knows of its work, since it can't look that up: its cards that aren't done, its runs going on, its last three ordinary runs and what of its waits for you, newest first and bounded. What bots and programs wrote of these is fenced as untrusted (§16.1).
- **Which projects that covers:** in a project's chat only that one, since chats and cards stay in their project (ADR 52). What it has in others is neither named nor counted, and the bot is told that the list doesn't say whether there's any. With nothing there it's told that there's nothing in this project, not that it has nothing to do. An ask is of the project of the run that made it. A run you asked for in the factory's chat works in the main project (§6.1), so it and its asks count as the main project's. In the factory's chat it's told of its work in every project. The lead is told of its own work by the same rule, and knows the rest by its overview (§6.1).
- **When it's over:** if no bot wrote, forge posts one line: `Nobody had anything to add.` If some couldn't answer, one line names them all with one run to look at, in place of a notice for each. Of a roll call you stopped it doesn't say that: what you stop had no chance to speak. Write `stop` in the chat to stop its roll call.

**Stopping.** Your message that's *only* a stop ends the runs it's about and starts none, at once: nothing to confirm, and no model reads it.
- **What a stop is:** `stop`, once or more, in upper or lower case, with nothing beside it but mentions of the factory's bots or `@all`, the words `guys`, `all`, `everyone`, `everybody`, `please`, `now` and `it`, and punctuation. The line the prompt under a page adds (§17.3) isn't counted. With any other word it's an ordinary message, so `@developer stop using unwrap` asks developer.
- **Which runs:** with a bot named, that bot's in this chat; with `@all` or no name, every run in this chat. Queued, running and waiting ones are cancelled as `pixelbots run cancel` does it, with the runs their questions started, and what they asked you is withdrawn. A run elsewhere goes on. So does a workflow's step, unless the stop is on the workflow's card.
- **Which moment:** the runs are those queued, running or waiting as the message is kept, read in one transaction with it. One queued by a message before it is ended and never starts; one a later message queues isn't touched.
- **What came of it:** forge posts one line once they have ended, or after 10 seconds: `Stopped 3 runs: qa #158, ios-developer #153 and #156. developer's #159 had already ended.` It names a run that's still stopping, and in the factory's chat or a project's a workflow that goes on with the command that stops it. With none to stop it says `Nothing is running here.` and where the bots you meant are at work instead, five runs at most: `ios-developer's #137 is running in shop's chat.` In a chat the line always names the cards those bots are at work on, which only a stop on the card ends: `developer is still at work on #83.`
- **On a card** it ends the runs that talk there, the card's workflow run too, whose name the line then says, and none follows.
- **Only yours:** a bot's `stop` and one in stored shell output stop nothing.

**Mac work-page Stop (#347).** Before calling the existing `run.cancel` for the active runs on a card, the app confirms the named work and lists each active run by its bot. “Keep working” is the safe default. A changed list is shown in a fresh confirmation before Stop can be pressed. The sentence “Bots they asked for help stop too.” represents the question-started helpers that `run.cancel` also ends but the current app contract cannot enumerate. Stop stays available; this disclosure does not redefine cancellation or introduce a new backend scope.

**Not built yet — #311; #309/#312/#324/#326/#317 consume the same gate.** The existing card Stop closes its work generation and every recorded causal descendant, active or dormant and across cards. It bars their tools, broker actions, continuations, checks, jobs and arrival at one shared ancestry/effect fence and dispatches cancellation. It does not stop independent siblings or ban later independent work on the same subject. For a broader hold a person pauses the project (§8.7). Day renewal, provider reset, fresh sessions/leads and late completion cannot revive a stopped generation. Existing non-card word-stop selection rules remain; there is no wait-specific stop authority. Proven pre-stop arrival is history, handled by a checked take-back, not rewritten as never having happened.

**Writing on a card.** A card is a place like a project's chat: its comments are messages in `#80`, yours, the bots' and Pixelbots’ lines, in the order they were written. You write there in the prompt of the open card or with `pixelbots say --card 80 "…"`. A bot asked on a card is given the card and what was said on it, and answers there.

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
- The app's line over the prompt says what naming nobody does, whom a message starts, and that they answer on the card.
- Stored shell output can't be put on a card. A message a card has is listed on the other cards it names, never on its own.
- A bot writes there with its `comment` action (§10.1). An `@bot` in that asks as any it writes: it waits for you, on the card (§5.5).

**Naming a card.** `#62` in a message names card 62 (card numbers are unique in a factory, and a project's name starts with a letter, so `#shop` is a project and `#62` a card). It counts where a mention would (above), in bold too (`**#62, the export**`) and never in code, and only as a whole word, so `page#62` and `#62abc` are text, and a number after the word `run` is a run's (`run #5`); the first five a message names count, and the rest are text.
- Typed by you, it gives each bot the message asks the cards it names, as they are when the run starts: column, board, bot, title and description, what a bot wrote there marked untrusted (§16.1). They're there to read; what to do is what the message says. The run is for its own place's project (§4.4), whichever project the named cards are in: to have a card of another one changed, ask on that card.
- **One card and its own bot:** a message in the factory's chat or a project's that names one card and that card's bot, and no other bot and no other card, goes to the card when it starts or continues the work there. It's written on the card and not where you typed it, as if you had written it there (above): `@developer take #62` in the factory's chat or in any project. `channel.preview` says where it goes and the answer to `channel.post` where it went; `pixelbots say` prints it. The app's preview says that it goes to the card, also when it only waits there. The bot has to be named by its `@`, the lead in the factory's chat too. When the card can't be worked, the message stays where it is: the bot answers there with the card to read, and a notice says why.
- With another bot or another card in it, a message stays where it's written, and every bot it asks only reads the cards. So does one that names no bot, whoever answers it.
- Written by a bot, or in stored shell output (§6.5), `#62` starts nothing and gives no bot the card.
- Every message you or a bot writes for bots to read that names a card is listed in the card's activity (which chat, who); forge's notices and messages hidden from bots aren't.
- A card number in a message links to the card by the same rule forged reads cards by. The Mac app's `#` completion and opening a card by number belong to its prompt ([spec-mac.md](spec-mac.md), card #296).

Every message has a visibility: **everyone** (bots in the chat may read it) or **humans** (hidden from bots, e.g. old shell output that was never shared).

Every bot is in the factory's chat; a project's bots and the lead are in its chat. **A bot you tag in a project it isn't in** reads the chat as one that is in it does, for that run only (ADR 64): it doesn't become one of the project's bots, and `@all` doesn't ask it. Only your own message that names it does this. Whatever else starts a bot in a chat it isn't in, such as another bot's request you approved (§5.5), gives it only what asked it. A bot's question, a routine and a workflow's step give their bot nothing of the chat, in it or not.

**What a run reads of its chat** is the newest 30 messages as it starts; Pixelbots’ notices aren't given to it and don't count. It always gets the message that asked it: if 30 or more came after it while the run waited, that one is added before them, once, and it taints the run as it would among them (§16.1). A message hidden from bots stays hidden from the run it started, and a bot's request you approved is given fenced and only so (§5.5).

**How a bot writes in a chat** is told to every bot by Pixelbots, before its own instructions: answer the question first and size the answer to it; don't announce what it's about to do; don't repeat what stands there already; no thanks and no "noted"; and say what it couldn't do, and why. A report on a card is as long as the card asks for.

**Mentioning you.** `@you` is you, the person; so is your handle, if you set one (`pixelbots me <handle>`, kept on this Mac in forged's folder, never in a factory, since each teammate has their own). A handle is a slug that isn't `you`, `forge` or a bot's id; if a bot with that id arrives later, a mention of it is the bot's, and `@you` still reaches you. No bot may have the id `you`. Bots are told both, and to use them only when they need you. A bot that mentions you in what it says puts that message in Waiting, once per run however often it does, with a notice where the run writes; the run goes on and ends as it would. Answering marks it seen or dismisses it; either only clears it, and nothing starts. You mentioning only yourself starts nothing either: it's read, not answered.

### 6.3 Setting up a bot

A bot has no setup of its own: once it's added it works, and what it has to know it asks where you give it work. Until 2026-12-27 a bot could interview you as it was added (ADR 23), in its own chat; that went with those chats (ADR 51).

A `bot.toml` that still has a `[setup]` loads, and nothing in it is read. Pixelbots says that it's ignored: `pixelbots factory validate` for each such file, and a notice in the main project's chat once for each. A setup's run that still waited as Pixelbots was updated goes on in the factory's chat, and only reads the project's files, as before (§10.2).

### 6.4 Slash commands

The Mac app's `/` lists its commands, with a sentence for each. [spec-mac.md](spec-mac.md) owns
that list and its behavior. Commands are only accepted from your own input; a bot's text that
looks like a command is just text.

`/new-project <what for>` asks the lead to propose a project; `/new-bot <what it should do>` asks
it to propose a bot. Neither makes anything until you accept the proposal (§10.1).
`/install` previews a template, including permissions, before writing its files to the factory.
The `forge` command-line client keeps its own commands; `pixelbots --help` lists them.

### 6.5 Commands in Terminal

Run your shell commands in Terminal, outside Pixelbots. Paste the output you want bots to read into
a chat. Existing shell-output messages keep their stored visibility: hidden output stays hidden
unless explicitly shared through a client that supports it. Neither old output nor sharing it
starts a run.

### 6.6 forge messages

The daemon itself posts as **forge** (double-frame avatar `f`) for results of commands and anything waiting on you. Items waiting on you can be answered on their card or in Waiting.

What it posts about an ask is the same message before and after the answer, and stays in the store. Clients draw it by the ask and how it ended, which forged sends with the message (`ended`), and never by the message's words; the same in the factory's chat, a project's chat and on a card, for old messages too:
- **It waits:** the line stands whole, with a way to the ask.
- **No line:** a plain yes, which is a permission for once or for the run, more tool calls or time, or a bot that may start. What came of it stands there anyway. Nor does an ask leave one that Pixelbots took back or asked anew itself.
- **A line stays:** a no, with your words; an ask that ended without your answer; a yes that keeps a rule on this Mac or for the team, that trusts a changed file, or that ran a command you had edited; a yes to "Is it done?" or to a workflow's gate; your answer to a bot's question; and whatever came of any other kind of ask. Where no line of your answer follows, the ask's own line says how it ended, except a mention's. It names a command by its first row, cut with `…` at its first line break or where that saves a row; a rule you allowed, a file and a tool are never cut. An ask that's gone from the store keeps its line, whole.

The lines left out, and all of a command, stand in their place by time with the steps (§17.1). `pixelbots approval show` has what was asked and which answer you gave, but not the words of a no or the command as you edited it; a long text is whole in `pixelbots approval text`. If only such lines came since you last looked, nothing is marked as new.

---

## 7. Runs

### 7.1 Where a run works

**Not built yet — #306/#308/existing #6.** Automatic work in the ADR 72 local class requires a materialized copy plus the enforced §8.6 boundary, in interactive/card/routine/workflow/check/background modes and both providers. The checkout/fallback descriptions below remain the manual path, never an automatic fallback. No missing copy, unsupported isolation or unproved toolchain silently runs in the person's checkout. A non-Git project may use a safely materialized directory for confined read/build/test; it has no Git arrival absent an approved versioned destination contract. LFS/submodule/filter-dependent copies remain unavailable automatically until safe complete materialization is supported. A chosen arrival destination is not part of command reach.

There is one rule for workspaces:
- **Work on a card** happens in the card's own copy of the repository, below: its runs, its workflow's steps, and the questions they or you ask on the card. Where there can be no copy it's done in your checkout, and the card says why.
- **Interactive runs** (you asked in chat) work in your checkout: the folder of the project their place is for, the main one's outside a project (§4.4). There is no repo lock. Every write goes through the file tool, which refuses a write if the file changed since the bot last read it; the bot re-reads and retries.
- **Automated runs that only read** (e.g. review-on-commit) work on a read-only snapshot of the triggering commit.
- **Workflow runs that change code** and are on no card, or on one without a copy, work in a worktree on their own branch (`forge/<workflow>-<n>`), created from the triggering commit, and end as a pull request. One worktree per workflow run, shared by its steps. Worktrees are removed when the branch is merged or the workflow is abandoned, and orphans are swept after 7 days.

**A card's copy** is a Git worktree in Pixelbots’ data folder, on the branch `forge/card-80`. A card has at most one.
- **It's made as the card's first run starts,** from the newest commit of the branch your checkout is on. Pixelbots keeps that branch as the one the work goes back to. If your checkout is on no branch, the card stays in Ready and starts by itself once it's on one (§10.1). If there is a `forge/card-80` that Pixelbots didn't make for this card, the run fails and says what to do.
- **What you haven't committed isn't in it,** nor what Git ignores. The card says once how many of your files that leaves out. `pixelbots folder change shop --bring node_modules,.env` names ignored files and folders to bring along: they're cloned (`clonefile`), so they take no space until they change. One that can't be brought is said on the card. It's kept in `local.toml`, as `--copies off` is.
- **There is none** where the folder isn't the top of a Git repository, has no commit yet, or uses Git LFS, submodules or another filter (Pixelbots runs none, so files would be missing), and where `pixelbots folder change shop --copies off` says so. A card stays where its first run worked: what it left is there.
- **One run at a time writes in it,** however each was started: by the card's move, your message, or a bot's request you approved. Another stays queued, without a slot, until that one has ended, and a line on the card says which run it waits for; one that waits for you, or was cut off, still has its turn. A card's own run is then told what bots said on the card since it was queued. Runs that only answer a question read there beside it. A workflow run has the copy while it runs, and leaves it to others while it waits for you; it starts no step or check while another run works there.
- **When a run ends, however it ends,** Pixelbots commits what it left on the card's branch, with the card's title, as that run's (ADR 14). If the copy isn't on the card's branch, a merge in it isn't finished, Git can't write the commit, or the branch doesn't take it, nothing is committed: the card says `not committed` and why, and you aren't asked whether it's done until it is. If the branch doesn't take a commit and the copy's folder is gone too, the card names the commit for you to merge, and no work starts there until the branch has it.

  **Not built yet — #326.** Ending the model does not release a live writing background job's writer turn or finalize its working-tree commit. Retain the copy, writer turn and pending commit until terminal reconciliation; seal resulting bytes as data. Unknown work quarantines that execution instead of claiming a successful finished commit. Fresh executable follow-on/review/check copies never reuse an uncertain mutable domain. A continuation retains the originating card/work generation; waking alone neither starts unrelated work nor invalidates its own wait.

- **Your "done" brings the work into that branch** (§10.1, "Coming in"). `pixelbots folder change shop --check "cargo test"` names a command that has to pass first, once for each and in their order, `--check none` for none; it's kept in `local.toml` too. A check runs in the card's copy, on the merge, as the card's own commands do.

  **Not built yet — #316/#317.** An attested delegated acceptance may authorize arrival only through §10.1's exact-candidate independent evidence and activated A/B/C destination. Mandatory checks and explicit criteria are required for automatic arrival; `--check none` means not tested, not eligible. Only the integrator touches authorized destination administration. Preserve the human check/arrival path outside activation.

- **It's removed** once the card is done, or after 7 days in which nothing ran there, with what's in it committed first; a copy whose work can't be committed stays. Once the work is in, the card's branch goes too, as the merge has all of it. Otherwise the branch stays, and the copy is made again from it when work goes on.
- **Where it is:** `pixelbots card folder 80` prints the copy's folder, and `pixelbots card show 80` says where the card's work is, how much its branch changed, and which of your files aren't in it.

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
- **Off:** it asks you first (`waiting: go_on`). Choose "Go on" for each run in the app, or use `pixelbots run resume`. Switching it on lets them go on too.

With the switch off, a macOS notification tells you when runs come to ask after the reset, never while they wait for it. One notification counts all runs of the same reset, across factories; a later run or a restart gives no second. Its title is `Claude's limit has reset`, its subtitle names the factories (`acme, shop`), and its body is `May 3 runs go on? Open Pixelbots to answer.`, or `May #83 go on? Open Pixelbots to answer.` for one on a card, or `May developer go on? Open Pixelbots to answer.` for one without. No card title or bot-written words are included. When you were told is kept in `limit_told.toml` in forged's own folder.

`pixelbots run resume` also starts a run still waiting for the reset, as after signing Claude Code in to another account. Its old timer then does nothing; if it meets the limit again it waits again with a new notice.

The switch is this Mac's, in `after_limit.toml` in forged's own folder, never in a factory. A bot's session can neither read nor change it. A paired phone can read it on the limits page but can't change it. A file that doesn't read counts as off. Routines that come due meanwhile keep their own rules.

`waiting: you` is a question of the bot's own to you (§5.5).

A run waiting for you holds no slot. Once you've answered and until it has one again it's `queued`, like one that hasn't begun: nothing of it waits for you, and it says so wherever its state is shown. Only the time a run works counts towards its time budget: not the time it waits for your answer, for another bot's, for Claude Code to start or for a slot.

Workflow runs: `running · waiting_gate · waiting_you · completed · failed · cancelled · interrupted`.

### 7.3 Budgets

Every run has a token budget, a tool-call budget, a wall-clock limit and a per-tool timeout, from `forge.toml` and overridable per bot and per workflow step. A run that reaches a budget pauses (`waiting: budget`) and asks you whether to continue; one of a roll call (§6.2) ends. Every run can be cancelled: with Stop in the app, `pixelbots run cancel`, or a message that's only a stop (§6.2). When the context window fills up, Claude Code compacts the session's older turns into a summary.

### 7.3.1 Pause all work

A person's **Pause all work** applies to one whole factory. `pixelbots pause` sets it and
`pixelbots resume` lifts it (`--factory` selects the factory). It is kept in the factory's database,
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

### 7.3.2 Accepted future card/day and run limits

**Not built yet — #310 ledger/provider conformance; narrow #311 activation, run policy and shared stop/pause gates.** ADR 72 uses a durable factory/UTC-day aggregate, not a budget-bearing accepted-goal/lifetime-root issuance or serial goal queue. Every automatic start/use debits it, including replacements/new projects/cards, factory-control, questions, reports/findings, workflows/routines, retries, setup and wait wakes. Card limits are persistent operational loop brakes, not an anti-evasion boundary. A new independently admitted card may use daily remainder even for the same subject; it does not refund/extend the old card or add daily headroom. Record causal ancestry automatically and apply ancestor card brakes where applicable.

Initial finite defaults, requiring instrumentation/review before activation:

| Meter | Each card/work loop brake | Whole factory UTC day / concurrency |
|---|---:|---:|
| New tokens: uncached input, cache creation counted once, plus output | 14m | 87m/day |
| Cached-input reads, separate | 140m | 870m/day |
| New runs including continuations and descendants | 8 | 360/day |
| Peer nesting / causal depth | 3 / 6 | within totals |
| Recovery/check/acceptance retries | 3 per stage; hold at 2 identical failures | within totals |
| Outstanding waits including retained delivery | 4/card | 8/bot; 64/factory |
| Background commands and checks, shared slots | 2 concurrent/card | 4 concurrent/factory |
| Tool calls | 28,000 | 174,000/day |
| Live model/job/check active time, summed | 14h | 81h/day |
| Lead run extensions | at most 16/run | never increases aggregate bounds |
| New spending | zero unless separately authorized | zero unless separately authorized |

The default command deadline is 10 minutes, maximum 60 minutes. Default live model concurrency is three. Cached/tool/card-time sizing is provisional, not measured percentile data: cache approximately 10×, tools two per thousand new tokens, card time proportional to day allowance. Measure/review before activation; there is no unlimited measurement exemption or hidden smaller card/day gate. Existing stricter routine/report ceilings remain disclosed additional ceilings.

**Run-sized checkpoints, not model-internal turns.** A checkpoint grants at most 1m new tokens, 10m cached tokens, 150 calls and 15 active model minutes, clamped to relevant remaining headroom. The activated deterministic lead policy extends only exhausted meters within headroom, at most 16/run, without a paid lead poll or per-run human-budget ask. Persist extensions and usage across resume; resuming the same admitted run is not another start. A wait continuation counts one new start. Held/tool-using sessions that still consume tokens count concurrency; only actually paused/closed sessions release it. Command/check jobs use their shared slots. At aggregate threshold admit no new start/extension; live work consumes only its prior remainder then holds, never repeatedly refills.

**Honest assurance.** With three live model consumers, maximum planned outstanding allowance is +3m new/+30m cached; a 14m/140m card may settle at 17m/170m, and an 87m/870m day at 90m/900m in allowance accounting. One consumer has +1m/+10m. A changed concurrency C must show C×chunk; old very large token settings cannot leak into this class. Starts/tools/waits are daemon-admitted, not token-style overshoot. Planned summed active-time tail is at most 3×15m + 4×60m = 4h45m, plus termination latency; checks share command slots.

These numbers are not hard actual-provider token/cost maxima. Delayed/missing usage, internal calls, retries or compaction have no inspected pre-usage finite ceiling. Record true use/corrections even when beyond a chunk; never clip reports to the planned allowance. A watchdog bounds duration, not tokens. #310 must prove both adapters' run-level meter/hold/watchdog/unknown-correction path with fake sessions and record versioned provider conformance before activation. Unknown usage holds new starts/extensions across restart. Already authorized subscription use needs independent review and explicit Onur acceptance of the lack of a hard unreported-use bound. Automatic metered spending remains off without a separately approved genuine finite provider/account cost bound covering in-flight/unknown use. A new provider/account/tier/paid fallback always asks.

**Durability and extension.** Admission/continuation/slot claim transactionally check card/ancestor brakes, factory/day, current authority, stop/pause and slots. Charge each unique effect once to the day and applicable card/ancestor records, not once for every observation. Persist starts, usage high-water/corrections, grants/extensions and unknowns; no session/bot/card replacement, deletion/reopen, take-back or activation renewal refunds use. Use a nondecreasing UTC-day/high-water: backward clocks/timezones refund nothing. Midnight resets only daily thresholds, not card brakes, stops, pauses, deadlines or grants. Late use charges the original interval; unresolved cross-day use holds admission until reconciled.

Only the person raises finite card/day bounds. Coalesce overlapping holds into one durable chat question per card-bound generation or factory/day, with old use, requested finite increase and scope. Updates change that question, not create a polling/escalation loop. No model is needed to expose factual exhaustion; the lead never answers as Onur. Record accounted use, outstanding allowances and unknown actual use separately. Day renewal/extension cannot revive a stopped or paused action.

### 7.4 Journal and resume

- Before every step, Pixelbots writes the step as **started**; after it, **finished** with its result. Large outputs go to a blob store; the model sees the first and last 16 KB plus a reference it can page through.
- On restart, a step that was started but not finished becomes **outcome unknown**. Its result tells the model: *Pixelbots stopped while this was running; check the state before retrying.* Side-effecting tools are never retried automatically.
- At run start the effective configuration (bot definition, instructions, skill texts, permissions, model settings, workflow definition) is saved as a content-addressed **config snapshot**. Resuming offers the original snapshot or the current factory; the run screen shows what changed since (files the run read, factory commit).
- Suspended runs resume by themselves, unless the factory is paused (§7.3.1). Interrupted interactive runs wait for you. Interrupted automated runs resume once by themselves if their last step was a model call or a read; otherwise they wait for you. A roll call's run (§6.2) that was going on isn't taken up again, as its answer would come too late: it has failed. One that hadn't begun starts when forged is back.
- What follows a card's run (§6.2) is decided as that run ends, in the same transaction, from the messages and runs that are stored: which of yours came after what the run had read is the event log's order. So a message at that moment, or forged stopping then, gives one run, neither none nor two. A card's interrupted run is still the card's: what you write there waits until you resume or discard it.

- **Not built yet — #311.** Delegated runs record authority/version, provenance, causal ancestry and card/work generations. Resume rechecks current scope, stop/pause, isolation and limits; an old config snapshot cannot restore revoked authority.
- **Not built yet — #324/#326.** Reconcile the same durable wait continuation/run or background job identity on restart. Never blindly rerun an unknown command launch/outcome. Uncertain writers pin/quarantine their domain; fresh executable follow-on copies are required.
- **Not built yet — #316/#317.** Exact candidate, independent evidence, acceptance and local ref movement are journaled. Restart inspects real refs before finalizing or retrying; changed candidates cannot reuse evidence.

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

**Not built yet — #311.** Bots never create authorization or delegation. The daemon may issue a new authorization `delegated` only from a current person-activated §8.7 record, checked transactionally at admission. It covers only the named local worker/peer/control/continuation class and is never `you_confirmed`. Record causal parents, work generations and provenance with authorization. Events are causes, not authority. Workflow/question/report/finding/answer-only restrictions still intersect this scope.

### 7.6 Reproducibility

Each run records its authorization, config snapshot, factory commit (and *dirty* flag), model, every step, every permission decision and grant, timestamps, tokens and cost. Every run and event also carries a **root id** and a **depth**, so any chain of runs can be traced back to what started it.

### 7.7 One-shot waits

**Not built yet — #324, using #310/#311 limits/shared gates and #309 provenance.** A wait is durable typed database activity, not a routine file, held approval or model session. It registers a one-shot condition, absolute deadline and bounded continuation context/result references for the same bot on the same card. Dormancy holds no model session, tokens or run slot. Persist wait identity, factory/project/card/work identity and generations, originating authority/version, causal ancestry and provenance. Reuse the SQLite writer, transactional events/outbox and consumer offsets.

Allowed conditions are: completion of its own admitted command; Done of an accessible scoped card at the intended work generation; accessible scoped run finished/failed; a named passing check for an exact candidate SHA and check-definition hash; or a wall-clock target. Every condition has a mandatory absolute deadline no more than seven days away and no later than authority expiry. A timer target must be strictly before that deadline. Reject registration at/after deadline, missing deadline, cross-factory/inaccessible/unscoped target, own unfinished Done, cycles with waits/blockers and guessed future generations. Validate and insert transactionally, including racing registrations. A future generation must already be authorized in stored work, not guessed by the bot. A condition cannot select another bot/action/credential, grant access, release its own blocker or declare a check passed. Held person approvals never become lead-answerable waits.

**Condition outcome.** Registration evaluates persisted state/outbox position and ends the active session in one transaction. Eligible already-complete conditions settle there; later matching updates state and offsets transactionally. Pending changes once to satisfied, expired or cancelled. Authoritative persisted occurrence strictly before deadline D satisfies; equality/after expires. External payload timestamps cannot backdate occurrence. Matcher delay, sleep or restart cannot turn recorded before-D success into expiry, and late completion cannot rewrite expiry. Save the terminal result/references immutably.

**Continuation delivery is separate.** Persist one wait/outcome continuation identity and one run admission/start claim. Delivery moves through awaiting admission, queued, running, delivered, or cancelled/closed. Restart reconciles that same identity/run, never another continuation. Provider/card/day/project-pause holds preserve outcome, result and a structured delay reason without model polling. Passing D during a hold changes nothing: a before-noon success delivered at 14:00 after a noon deadline remains satisfied. There is no implicit dispatch deadline or wait refresh. An expired condition likewise remains expired when its one continuation later becomes admissible. Every wake rechecks current authority, ancestry, project state, provenance, run slots and card/day limits. A typed event is only a cause; its prose grants no permission or action.

Outstanding limits are four per card, eight per bot and 64 per factory (§7.3.2); retained delivery consumes capacity. Deadline, caps and wake budget are checked before registration/claim. No admission headroom means a retained factual hold, not repeated model starts. Rejected registration reports the failed scope/limit and that no wait was registered.

**Cancellation/removal.** Existing card Stop cancels a pending outcome; if already settled it cancels delivery only. Active deliveries are ordinary causal descendants. Stop wins races with events, clock, restart, provider reset and renewal. Project pause holds admission, not historical outcomes. Authority expiry/removal/deletion can cancel delivery but never rewrite settled outcome. Removed/re-added ids cannot resurrect work. Deletion erases content, retaining only necessary non-content cancellation/deduplication identity under existing deletion safety. No background job is launched by this card.

Provide the runtime list/cancel contract consumed by the apps: bounded safe current wait/delivery state with existing scope/ownership/current-authority enforcement; cancellation uses existing card/work control, never a new permission or wait-only stop authority. Structured diagnostics remain internal; app layout is separate.

**Required #324 proof, fake models/clocks only.** Exercise every supported condition and timeout, already-complete registration, before-D/equal/after-D occurrence, delayed matching, sleep/restart around match/claim/admission, duplicate/replayed events, completion/deadline and stop/event races. Before-D success stays success through budget/provider/pause holds past D. Show one continuation identity/start claim and same-card/bot context, no held model session/slot or polling, and reconciliation of the same run after crash. Refusal cases cover deadline/expiry, caps, missing headroom, targets/generations/SHA/check hash/cycles/access/cross-factory, marked/external payloads, scope/authority changes, deletion and re-added ids. Break each guard to show its refusal proof fails; restore it. Whole check and independent review precede any authority activation or protected-main yes.

### 7.8 Background commands

**Not built yet — #326 after #324, consuming foreground #306/#307/#308/existing #6 and #310/#311 gates.** A background command is daemon-owned, not a model/provider shell or new command language. Before launch persist job identity/digest, launch intent, authority/version, ancestry/project/card/work generation, copy/writer ownership, deadline, finite limits and bounded output references. Release the model only after durable job ownership and wait registration; the job uses a shared command/check slot, not a model slot.

The foreground filesystem/process/network/secret/current-authority boundary applies throughout the job and all descendants. Writing jobs retain the writer turn, copy and pending commit until terminal/reconciled ownership. Cleanup cannot remove a live job's copy. Read-only overlap requires enforced read-only reach. Deadline/cancellation supervise process groups and descendants; caps/deadlines persist across restart. Capture at most 5 MB, keep bounded redacted excerpts and structured success/failure/timeout/cancelled/unknown status, never infer success from missing data.

Restart uses durable supervisor/process-start identity, not PID alone. Proven live work is supervised again; proven terminal outcome is recorded once. Ambiguous launch or outcome is unknown and never blindly relaunched. Quarantine/pin uncertain mutable domains, block their reuse/new jobs and use fresh executable follow-on copies. An unseen child remains confined but is not claimed dead; a model ending cannot commit beside its writer. Stop/current authority/ancestry gates prevent a cancelled ancestor's job/output from reviving continuation or arrival. Project pause permits already executing confined work to settle historically, but holds follow-on admission/effects.

Minimum stop/restart/unknown safety is required before activation; only exhaustive recovery convenience may be later. Proof with fake commands/models includes no active model session/slot during the job, one redacted terminal result/wake, output flooding, timeout/cancel/stop-completion races, crash before/after launch ownership, PID reuse, reconciliation without duplicate execution, pinned-copy cleanup and writing-turn/commit races. Repeat foreground escape/network/secret refusals and wrong ownership/scope/limits/changed-authority/marked-output cases.

---

## 8. Permissions

### 8.1 What can be granted

| Kind | Examples | Rule format |
|---|---|---|
| Commands | `cargo test`, `npx playwright test …`, `pixelbots browser goto …` | exact words, or a prefix ending in `…` |
| MCP tools | `github.get_pull_request`, `sentry.get_issue` | server + tool names |
| Files | read, write, delete | per action, optionally per path glob |
| Git | read, write (commit, branch), push, hooks | per action |
| Board, chat, knowledge | create, move and edit cards, comment, start work on a card, propose a glossary term | per action |

A bot's board actions are `create_card`, `comment`, `move_card`, `edit_card` and `ready_card`, ruled in `[permissions.board]` and in a policy's `board = { … }`; each is decided on its own, like a file action, and asks when no rule covers it. `ready_card` is the exception: it rules what is otherwise yours alone (a card made in Ready, one moved there, one moved to Done, whether or not a card waits for it), whichever tool would do it, and with no rule of the bot's own it's refused, not asked about; a policy's `ask` caps it and opens nothing (ADR 15, ADR 46). In a run that read untrusted content, a move into Ready asks each time, even with `always`, and the OK keeps no rule; a move to Done is refused. A `never` for `move_card` also refuses a move into Ready or to Done, and a policy's `ask` for it asks about one too.

`projects = "ask"` under `[permissions]` lets a bot propose projects and changes to them, and work on every project's board, each only in a run your own typed message started (§10.1). Without it a bot is offered none of these tools and refused if it calls one. There's no `always`: a project and a change to one wait for your yes each time, and no answer keeps a rule. A policy has no say in it, and your grants on this Mac can't give it. For another project's board it comes on top of `[permissions.board]`, which still decides each action. The starter's lead has it.

`bots = "ask"` under `[permissions]` lets a bot read what the factory's bots are told, and propose a new bot or new instructions for one there is, each only in a run your own typed message started (§10.1). It's a rule of its own: `projects` doesn't give it, and a plan that brings a bot needs both. As for `projects`, there's no `always`, no answer keeps a rule, and no policy and no grant gives it. A policy's own `bots` is something else: the bots it's for. No rule lets a bot change what a bot may do. The starter's lead has it, and no bot that a bot proposed can.

A project's own files (§10.2) need no permission and no rule reads them: which runs write them is fixed. *Files* above are those in the folder a run works in.

**Not built yet — #311/#312/#315 and existing #6.** Activation under §8.7 is separate from kept permission answers. It relaxes only the named local/start/Ready/Done/proposal restrictions within current scope, never a `never` or stricter ceiling. Confined command permission is about enforced reach, not a supposedly safe program name. No bot may edit permission files to widen it. Outside activation the existing user-rooted/tainted-start/human-proposal restrictions remain. A delegated run gains no user-rooted general-memory authority.

### 8.2 The command runner

Pixelbots never hands a command string to `sh -c`. It parses a strict shell subset (words, quotes, `|`, `&&`, `||`, `;`, `<`, `>`, `>>`) into separate commands, checks each one against the rules, and runs them itself. Variable expansion (`$`), backticks, subshells, process substitution and a variable set before a command (`NAME=value command`; a bot writes `env NAME=value command`) are refused. Pixelbots reads `env NAME=value command` itself: it sets the variables and starts the command, and every rule and check is about that command, as if `env` weren't there (a `never`, a factory policy, git's forms and safety net, the secrets it's given, a run that read untrusted content). It's asked about each time, and no rule can be kept for it: a variable can change what any program does. `env` is read by its name only, with at least one variable and none of its options, can't set `PATH`, `CI`, a `GIT_` variable or a secret the command is given, nor set any for git or for `forge`; any other way of starting a program through `env` is refused. Another program that starts one (`nice`, `xargs`, `sh -c`) is a program like any other: what it starts is one of its words, which no rule reads, so a `never` can't hold it back; an ask shows it. Rules match word by word; `…` matches any remaining words, so `npm test && rm -rf x` needs both parts allowed. The parser is fuzz-tested.

Commands run with: stdin closed, no terminal, `CI=1`, the variables the bot's `env` lists taken from your login environment (what a login shell of yours sets up without a terminal, so not what `~/.zshrc` adds; captured once, refreshable with `pixelbots doctor`), a 10-minute default timeout, output capped at 5 MB, each in its own process group so it can be stopped as a whole. Stopping one ends all it started, also what has a process group or a session of its own; Pixelbots looks now and then at what a running command started (after 0.1 seconds, then ever less often, at least every 3), and again as it stops it. It can't find a process that left the group and whose parent ended before a look saw it. The result names what can't be ended, and what may still run if Pixelbots can't list processes. What a command that ends by itself leaves running goes on; only if something still holds the output two seconds later, what's left in the line's process groups is killed. A group whose number leads another program's by then is left alone, and so are all if Pixelbots can't list processes.

### 8.3 Modes and how rules combine

Each rule is `always`, `ask` or `never`. Allows add up (team rules + personal grants + run grants); ceilings then apply (factory policy, then the bot's own `never`s); a `never` anywhere always wins; anything not covered is `ask`. Approving a run never adds a permission.

### 8.4 Asking at the moment

When a bot needs something it isn't allowed, the run pauses and asks in its chat, showing the exact parsed command or tool call and the bot's reason. You choose: allow once · allow for this run · always for this bot on this Mac · always, shared with the team (written to `bot.toml` as a proposal) · deny. You can edit the command first. An ask shows all your OK covers, cleared of secrets. What it would act on (the program, the file, the folder, the MCP server, its tool and the names of its arguments) is cleared only of values Pixelbots keeps itself and of key formats, and a program's name, also the one `env` starts, of nothing: a `.env` hides none of them, since a bot may write one. A command whose program's name would tell a part of a secret that starts before it (`env PASS=correct horse battery ./login` runs `horse`) isn't run. A command's other words it can hide, the program another one starts (`nice ./deploy.sh`) too; each then shows as `[redacted]`, so you see that the command does more than the card says. A command names each secret it would be given (§16.2), a file action names the file itself (the one a link leads to) and, for a write, says whether the file is new or left empty and shows the lines that go and come (the first 300, or 64 KB; `pixelbots approval text <n>` prints the whole text), and a board action shows the whole card (title, board, description, labels, priority) or comment, as it would be written; an edit shows each field it changes as it would be and as it is, a description as a diff; a move shows the card, from which column to which, and, if it starts work, the whole card, every bot it starts and on which card, and that keeping the answer covers every card that bot starts or puts in Done later on your own message. What you answered yes to is what's written: if the card, or what the move starts, has changed since, nothing is. Only a command can be edited, and an edit that still has one of Pixelbots’ marks in it (`[redacted]`, `␛`) is refused. What a bot, a server or a file says is set apart from what Pixelbots says, also where a long line goes on (indented under its first row, so none of it starts a row as a label of Pixelbots’ does), and a card too tall for the screen says how much it leaves out and what shows it (a proposed project or bot, and a change to one, must be read to its end before approval), right above the answers when a rule they'd keep doesn't fit: none of it is shown then, rather than its end, and the answer that would keep it says what shows it. The rule an answer would keep is in quotes it can't close, or, if it's long, set apart like a command. Why an answer can't be kept as a rule is said in Pixelbots’ words alone; one is that the rule would hold a secret, or a part of one. The message in the chat says the same in a line, with the bot's words in quotes they can't close, no run of blanks, and the answers this ask takes.

**A new bot's ask,** by itself or in a plan, says what the bot may do without asking, what it asks before and what it never does. Pixelbots makes those words from the rules a yes would write, not from what the bot that proposes it says, and a rule Pixelbots has no words for can't be proposed. What the new bot is told stands under them, whole and as written, apart from Pixelbots’ words. An ask for new instructions shows every line that changes, as it was and as it would be, and counts the lines it leaves out between them. If more changes than can be shown, it isn't asked.

**An ask is one, wherever you see it.** It stands in Waiting, whole once it's open there, and where it arose, on its card or in its chat, with the same answers. The first answer counts: with it the ask is gone from every client, Mac and phone, and a later one is refused. It's always in Pixelbots’ words, never the lead's. A bot's message can copy how an ask looks, but every row of it stands behind the edge a bot's words have, it isn't in Waiting, and it takes no key.

A no can say why (`pixelbots approval resolve 709 deny --say "use edit_file"`). The run reads your words in the call's result (`The person said no: use edit_file`); without words it's told that nothing ran and not to try it another way. It's told your no also when the call couldn't run any more anyway: the command's folder is gone, a `never` came to cover the call, or its MCP tool isn't offered now. Your words are kept with the ask, stand in the chat's line about it, and are cleared of secrets first. At most 4,000 characters; empty words, words with a yes, and words on an ask that is neither for permission nor whether a card is done are refused, and the ask stays open. They count as yours, so only you can give them: a bot's session can't answer an ask, with or without words.

The app's no has a field for your words. Those words are only the answer to that ask, never a chat message or a command. If the ask goes meanwhile, they must not answer a different ask. If the connection ends before forged answers, the no may have arrived: check whether the same ask still waits before trying again. The app specs define the controls and drafts.

In automated runs nobody is at the keyboard: the ask goes to Waiting, you get a macOS notification, and the run waits. You get one for each finished card too, with its ask (§10.1), whoever started its work: `#80 is finished: done? Open Pixelbots to answer.` And you get one if the work of a card that you put in Done didn't come in, or came in without your files, as nothing asks you about that card.

**Whether a card is done** is asked by Pixelbots and answered by you alone (§10.1): no bot has a tool or a command for it. It's answered `once` (done) or `deny` with what's missing in words, never kept as a rule. It comes once nobody works on the card any more, and no bot can hold it back or bring it on: what a bot says about being done changes nothing. What a bot said is shown as a message, apart from what Pixelbots says, and the ask says so if any run on the card since your last no had read content from outside. For a card with a copy, the ask names the branch its work comes into, each check that runs first or that none does, and whether the files in your checkout change. A paired phone may give a signed `once` after Face ID while `pixelbots phone answers` is on, signing the whole current ask including the outside-content mark, what didn't come in and what a yes brings in. After settling the copy, forged revalidates the signed description, holds its folder/check and copy/checkout state through acceptance, and refuses an intervening store change without accepting the yes or starting anything. Arrival still checks Git changes made outside forged. A branch whose arrival cannot be described gets no `shown` and no phone yes. A phone's no is what you write in the card's chat (`channel.post`), not `approval.resolve` with unsigned words. The phone's switch, signature, stale-ask and replay checks are those of [spec-relay.md](spec-relay.md) §6.

**Not built yet — #316/#317.** The human-only Done paragraph above remains for non-delegated and reserved work, including its paired-phone signature/revalidation/switch rules. Eligible activated ordinary local work instead uses independently attested §10.1 acceptance; it records an attributed lead decision, never an answer to the human ask. Protected/promotion/edge asks still need the person's exact current answer. No bot can answer any human Done/permission question as the person.

**Whether the lead may read your code** is asked by Pixelbots once, with a new factory (§13.1). It's answered `once` or `deny`, on the Mac only, and forged refuses any other answer, words with it, and a phone's.

### 8.5 Scopes

- **Team rules** live in `bots/<id>/bot.toml` and reach teammates through Git.
- **Personal grants** live in the daemon's `local.toml` on your Mac and are never shared. They're kept by a bot's id and outlive it: when you make a factory where an earlier one with its id had a bot with the same id, that one's are dropped before the new files are written, or the factory isn't made. Your yes to the lead reading your code (§13.1) is kept so too: two grants, for reading files and for reading Git's history, and nothing that writes, runs a command or reads outside a project's folder. A template's preview shows those its bots would have, and an update's those of the bots it brings. A bot a bot proposes isn't made while there are any (§10.1).

### 8.6 Rules that can't be bypassed

**The factory repo is a privilege boundary.** No bot tool may write to or run commands inside the factory checkout. Bots change factory files only through proposals you accept. Permission, routine, workflow and MCP files take effect only if they match the factory's last commit (so `git pull` still applies team changes, as decided) or were written by a Pixelbots form; an edit made any other way waits for a one-key confirm, which shows what changed since the version in force. Changes to these paths are never auto-merged.

**Git is open, with a safety net.** Bots may use git freely in project repos (commit, branch, push, reset), except: `git config`, `-c` options, aliases, `rebase --exec` and `filter-branch` are refused; hooks don't run unless the bot has `hooks = "always"`; Pixelbots forces safe settings through the environment (no `core.fsmonitor`, no external diff or filter drivers, no credential helpers). Git runs by its name only (`./git` may be a script a bot wrote). A repository named by its path is refused (`protocol.file.allow=never`): git starts the other end of a local push, fetch or clone without Pixelbots’ settings, under that repository's own config and hooks, so a bot could plant one. A remote that is a folder on your Mac therefore doesn't work for bots; you use it yourself. A file git opens itself (`commit -F`, `apply`, `notes add -F`) is checked on disk like a file tool's, from the folder the command runs in and from the repository's top, since some git commands read from there (so in a project that is a folder inside a larger repository, git can't open files for bots); such a command runs on its own, not in a pipeline. Pixelbots keeps what a bot's git commands lose, as the repository shows it, not as their words say. Before a pipeline with a git command that may change the repository (anything but a read like `status`, `log` or `diff`), Pixelbots records every local ref (all but `refs/remotes/` and its own `refs/forge/`), every stash entry and the commits in each branch's reflog, and keeps them reachable in a pending snapshot ref while it runs, so a `gc` beside the command can't take them. After it, the snapshot keeps only what was lost: each ref deleted, made symbolic, or moved where its reflog doesn't keep the commit it held (a branch renamed, whose commit and reflog a new branch holds, loses nothing); each stash entry no longer in the stash; and the commits a reflog kept that none keeps now (a deleted branch's, or one `branch -M` replaced). If nothing was lost, the snapshot goes and nothing is said. A pipeline that was stopped, or after which the refs can't be read, keeps it whole; if the refs can't be read, a restore puts back every ref and stash entry it recorded. Where any of its commands can discard files (`reset --hard`, `clean`, `checkout -- .` with changes), the snapshot also holds the whole worktree, untracked files included; a force push keeps the remote-tracking branches it overwrites. `/git restore` puts back only what that command changed: every ref the snapshot kept, each at its commit (a moved annotated tag comes back as a lightweight one), the stash entries no longer in the stash (a commit in the stash's reflog that isn't a stash entry stays in the snapshot only), and, if it holds files, the branch and the files. It first checks that it can do all of it, then saves what is there as a snapshot of its own, those refs included, and only then changes anything, so a restore can be undone too. If the refs can't be listed first, the command doesn't run. A ref that leads to an object that's gone, the stash's newest entry included, can't be kept: beside one (any ref git lists), a command whose words put refs at risk (a branch, tag or stash entry it deletes or moves) doesn't run, nor does a restore that moves refs, and another write goes on with a note. A stash git can't read (a config `git log` refuses) stops every git write. Reflogs that can't be read are noted: the snapshot then keeps the refs, not what only their reflogs kept. Outside a repository a command that can lose work doesn't run. A Mac's disk ignores case while git compares packed refs byte for byte: a ref a command names is found in any case (`refs/TAGS/v1` is `refs/tags/v1`, `refs/Stash` the stash), and a packed ref that a loose one in another case hides counts as lost. The disk also takes some other letters for ASCII ones (`ſ` for `s`), so a bot can't write or delete a ref whose name isn't ASCII (a fetch's destination, given or configured, `update-ref`, `symbolic-ref`, `tag`, `branch`, a new branch's name, what a push names). Where an option lets a command through a check (`branch --list`, `restore --staged`), it counts as git reads it: the last one given wins and `--no-…` cancels it; where one makes a check refuse, any mention counts (`fetch --prune --no-prune` is refused). What a snapshot can't bring back is refused: `clean -ff` (nested repositories), `worktree remove --force`, `fetch`/`pull --prune` or `--prune-tags` that delete local branches or tags (`tag <pattern>` included), a fetch, pull or `submodule update` that makes a repository shallow (`--depth`, `--deepen`, `--shallow-since`, `--shallow-exclude`, `--update-shallow`), and `reflog expire`, `delete` and `drop`. Pruning that a git config turns on (`fetch.prune`, `fetch.pruneTags`, `remote.<name>.prune`, `remote.<name>.pruneTags`) is off for bots: a fetch prunes only when told to. The refspecs and tag option in your config (`remote.<name>.fetch`, `remote.<name>.tagOpt`), which git follows on every fetch, are checked like given ones before a fetch, pull, `remote update` or `remote prune` runs: a tag they move by force is saved first, and pruning by one that writes local refs, or any fetch by one that writes into `refs/forge/`, is refused. Reflog entries never expire for bots (`gc.reflogExpire` and `gc.reflogExpireUnreachable` are `never`, and a config's `gc.<pattern>.` forms become `never`) and every branch keeps a reflog (`core.logAllRefUpdates`), since that is what keeps the commits a reset, a rebase or `branch -f` moves a branch off.

**In a card's copy a bot's git writes the card's branch alone** (§7.1). All copies share your repository's branches, tags and stash. So there, whatever the rules say, a git command is refused if its words write another branch or a tag, or go on another branch (`switch main`; `switch --detach` is fine); if it's a `checkout` that names anything but the card's branch, `HEAD` or what's counted from it (`HEAD~1`), as `topic` may be a branch (the refusal says that a file goes after `--` and a commit after `--detach`); if it's `stash`, `symbolic-ref` of anything but the card's branch, or any `worktree` but `list`; or if it pushes to another name. What the words don't show (a script that runs git itself) is kept by the safety net, and Pixelbots commits nothing while the copy isn't on its branch. The file tools reach the copy and not your checkout. Commands start in the copy, and only a sandbox keeps them there. A sandboxed bot can't commit by itself, as `.git` is in your checkout and out of its reach; Pixelbots commits for it.

**Only your yes brings a card's work in** (§10.1).
- **No bot can start it,** by a tool, a command, a card's move, a routine or a workflow. Your yes is to one card at one commit, and a commit on the card's branch after it needs a new one.
- **Pixelbots’ own git** merges in the card's copy and moves the one branch the card goes back to: never by force, only to that merge, and only from the commit it was merged with. In your checkout it changes the files that the work changed, and none of them if one has changes of yours. It runs no hook, no filter and no merge driver that the repository names, and pushes nothing.
- **The checks** run what a bot wrote, so they get what the card's commands had and no more: the sandbox if a bot that worked there has it, no secret, and the time a tool has (§7.3). What one printed is cut, cleared of secrets, and given to the bot as what a program wrote.

**What a copy brings along and what's checked is yours to say.** No bot sets `--bring`, `--check` or `--copies`. A name stays inside the folder, by its words and on disk, with no link on the way or at its end; Git ignores it and tracks nothing in it, also by the `.gitignore` you committed, so it never comes on a card's branch.

**Programs are named in ASCII.** APFS takes some other letters for ASCII ones (`ß` for `ss`, `ﬁ` for `fi`, `ſ` for `s`), so `/usr/bin/ßh` runs `ssh` and a rule couldn't tell. A command whose program isn't named in ASCII is refused, whatever the rules say.

**Paths are checked on disk.** macOS file systems ignore case, so `.GIT` is `.git`. Pixelbots resolves the real path after opening a file and refuses anything inside `.git` at any depth, outside the run's workspace, or through a symlink that leaves it.

**Automated commands are sandboxed.** In automated runs, commands run under the macOS sandbox (Seatbelt): they can write only to the run's worktree and temporary folders; network is allowed. They can't change git's settings or hooks in the worktree, or make anything git run there outside the sandbox would obey: another repository, a link in `.git` git would write through, another store of objects. They can't move or change the run's folder itself, or set a flag or an ACL on a file (a copy may carry its source's). The file tools write no file named `HEAD`, which would make its folder a repository. What a command moves in whole, past the sandbox's checks of names, Pixelbots moves to a quarantine folder in its data after it, before its own git or the next command runs, and says so; it deletes nothing there. What's new is what wasn't there when Pixelbots made the worktree (in a folder of yours, when the run's first command ran, also once forged started anew or the run was taken up again). If Pixelbots can't read or move something there (a folder whose permissions hide it), it runs no more sandboxed commands in that folder until you've looked: in a worktree it made, in later runs too, until you've deleted the file it names. Pixelbots guarantees its own git around a sandboxed bot's commands, and for every `/git restore` (ADR 11; its git at a project's own path, fetches and `worktree add` among it, isn't walled yet): it runs walled, in a sandbox of its own that keeps the sandbox's rules on git, lets it write only the run's folder and what git writes as it works in its repository, start only git and reach no network; it runs at the run's root, never in the folder the bot chose, and never runs a hook; a sandboxed bot runs git only in the run's own repository, not in a folder inside it that holds a `.git` or a `HEAD` file. For git you run yourself in a run's folder the check is best-effort: a process a command left running can plant while it reads, or after the run's last command, and a folder that already holds a `HEAD` (a test's bare repository) can be written around, so your git there may still obey a plant. Interactive runs are not sandboxed. Per bot: `sandbox = "automated" | "always" | "never"`.

#### Accepted future automatic execution boundary

**Not built yet — #306 filesystem/process/Git edge; #307 direct-network denial and broker; #308 SwiftPM/toolchain conformance; existing #6 local-command authorization after those proofs.** Reuse the existing workspace, parser, file checks, Git safety/quarantine and native policy. One mandatory outer policy constructor covers every automatic interactive/card/routine/workflow/check/background launcher, both providers, arbitrary programs/languages and all descendants. No setting, approval, retry or provider-native shell removes it. Deny-default is active before first instruction and inherited through fork/exec/setsid/reparenting. Missing/unverified sandbox, copy or platform refuses automatic launch; unsupported work stays asking through a separate supported reserved contract or unavailable, never unsandboxed fallback.

**Objects and state.** Permit reads only from the materialized copy, pinned read-only OS/toolchain/SDK/library/required-support roots and validated immutable cache objects. Writes stay in the copy and private temporary/cache/output areas. No broad reads of home/global temporary areas, other projects/copies, secrets, live factory definitions, daemon data or shared Git administration. Private HOME/TMPDIR/config/security/cache/output, trusted PATH and minimal environment are required. Strip proxy, agent, provider/credential, loader/Git overrides and shell startup. No bot-chosen loader/startup environment may execute in a trusted launcher before confinement. Close every undeclared descriptor at every exec, including concurrent-open races; no inherited host file, daemon/socket/token, terminal or credential-agent handle. Declare only pipes/domain-private handles. Bound/redact output and admit storage under disk-pressure policy. Passing permitted material through the already authorized model adapter grants no command upload power.

**Network/helpers.** No direct IPv4/IPv6/DNS/UDP/raw/multicast/proxy, arbitrary loopback or listeners. No helper acting outside the domain: launchd/LaunchServices/open, AppleEvents/osascript, Docker/agent/daemon sockets, cross-domain Mach/XPC or global shared memory. Name only OS-support services proven unable to execute, read private data, write or send outside on a child's behalf. Test servers/simulators need proven execution-owned endpoint contracts that refuse rebinding/replacement. Mac/iPhone simulator work keeps asking until proven; library-only tests may qualify sooner. No general localhost/home/service exception is inferred.

**Git and file identity.** Commands cannot access live common `.git`. Reuse narrow mediated walled Git, parser/no-network/safe environment/quarantine and hooks/filters/drivers refusals. Pin canonical repository/common-dir/ref identities; planted config/alternates/hooks/links/nested repositories cannot steer privileged Git. Bounded read-only metadata may be materialized or mediated; unsupported direct Git refuses. Only the separately authorized integrator reaches destination refs; that destination never becomes command reach. Validate opened objects beneath pinned roots without canonicalize/reopen races. Refuse escaping links/hardlinks, root/mount swaps, case/Unicode aliases, special files and Git-admin swaps. Use independent inodes and stale-write checks. Mutable execution supplies sealed commit bytes only, never executable verification input; review/check/integration use fresh isolated copies/private output.

**Toolchains.** SwiftPM `--disable-sandbox` removes only its nested policy. The outer boundary remains with private caches/config/security, broker prefetch and offline builds; refusal probes run from an actual build descendant. npm/Python/Gradle/custom scripts and both adapters get the same contract. Unproven adapters/toolchains stay inactive. Authorized provider auth belongs only to the trusted adapter; no provider-native host/web tools.

**Stop/uncertainty.** Stop/deadline terminates tracked groups/descendants and reconciles. Native polling is not perfect whole-tree kill: an unseen child remains confined but may consume resources. Quarantine uncertain domains, pin copies, block reuse/new jobs there and report uncertainty. Sealed candidates and fresh verification preserve integrity without claiming perfect cleanup. Kernel attacks and hard hostile-code aggregate CPU/memory availability are not promised.

**Required #306 proof, fake commands only.** On macOS run arbitrary scripts and children/grandchildren, including reparented/detached children, in every launcher/provider mode. Prove inside-copy/SDK/immutable-cache/private scratch reads/writes/builds succeed. Refuse outside/home/other-copy/factory/daemon/credential/shared-Git reads/writes; link/hardlink/root/mount/case/Unicode/open races; Git/config/hook/filter/driver/alternate/ref/stash plants; inherited handles and loader/startup/environment/agent/token/socket/helper-service escape. Missing isolation/copy/unsupported platform launches nothing automatically. Exercise cancellation/restart cleanup and uncertain-domain reuse refusal; retain existing Git/quarantine tests. Profiles/roots/services/environment must be explicit and proven, not blanket grants. #307 additionally proves actual-child no-network refusals; #308 proves actual toolchain descendants. For each refusal, breaking its guard must fail the refusal test; restore and pass. Measure launch cleanup cost without weakening the contract. This is enforcement only, no broad command auto-allow, broker implementation, SwiftPM adapter or new UI in #306.

**Incremental permission.** Proven reads/offline builds/tests qualify first; unproved parts still ask/refuse. Existing #6 consumes these proofs to add local-command authorization, not a replacement parser/sandbox. No new orchestration/budget/profile bootstrap is required for this first command-ask reduction. Keep new authority inactive until tests, independent review and Onur's protected-main/activation approvals.

**Credentials stay with Pixelbots** (§16.2).

### 8.7 Delegation and the edge

**Not built yet — #311 authority/shared gates/questions; #309 provenance/questions; #312 structured starts; later #315 bootstrap.** A delegation is Onur's stored scoped revocable lead authority, distinct from rules/grants and run authorization. Record outside bot-writable Git: factory/lead, projects/linked folders, permitted action classes, approved worker hashes, source/package policy, finite card/day/run/slot limits, destinations, expiry/revocation generation and stop/project state. Initial expiry is 30 days. Existing factories start off. Only Onur activates, renews or widens it; Git/config/name/session cannot. Changing lead revokes rather than silently transfers. Every existing `never`/stricter ceiling still wins; reports/roll calls/findings/answers/workflows/routines keep their narrower modes.

**Inside the copy** means permitted objects in the §8.6 enforced domain: materialized copy and pinned read-only OS/toolchain/validated immutable-cache inputs, with writes only there and to private scratch/cache/output. A worktree is not itself the boundary. **The edge** is all other access/effects plus identity/authority/shared-knowledge changes and new spending. Broker reads and integrator destination movements are separately authorized daemon purposes, never ambient command powers.

| Capability | Before external reads, within activation | After external reads, within activation | Primary owner/card |
|---|---|---|---|
| Confined local read/edit/command/check | Allow only proven copy/profile/current ceilings | Same reach, keep marks | native/file/permit gates, #306/existing #6 |
| Scoped read-only peer question | Allow within depth/brakes/day | Same; inherit marks both ways | questions/provenance, #309 |
| Structured scoped worker/reviewer start | Allow with recorded ancestry/current card work | Same scope, marked child | request/admission, #312 |
| Lead plan/assign/acyclic blockers/retry/run continuation/local acceptance | Allow within scope/limits/evidence | Same, no clean relabeling | authority/board/budget/evidence, #311/#316 |
| Fixed approved profile/project in linked scope | Later allow exact hashes, at most eight workers | Fixed profile only; no new persistent instructions | existing proposal/form writers, #315 |
| Arbitrary persistent instructions/skills/profile powers | Proposal for Onur, no privilege edits | Refuse arbitrary persistent instructions; exact fixed-profile request only | proposals/authority, #311/#315 |
| New folder/access/authority/routine/workflow activation | Ask Onur | Same, no external-text installation | existing reserved proposal/resolver, #311/#313 |
| Knowledge/memory | Existing read/private scope; knowledge acceptance stays human | Existing marked-only/general-memory restrictions | existing handlers; #318 only follow-up |
| Public package/manual object | Proven broker policy and approved opaque identity only | Same, retain provenance | broker/source resolver, #307 |
| Arbitrary URL/query/upload/DNS/proxy/local helper | Refuse automatic path; separate exact supported edge contract only | Same | kernel/broker/edge resolver, #306/#307 |
| Secrets/signed-in sites/provider/account/tier/new spending | Reserved Onur decision, no local-command grant | Same | existing edge/adapter, #307/#310/#311 |
| PR/push/remote merge/publish/install/deploy/outside execution | Separate reserved Onur decision | Same | edge/integrator, #317 |
| Answer as Onur, raise bounds, remove confinement, delete a project | Refuse bot path | Same | authority/existing deletion gate, #311 |

For every allow, prove a scoped positive and an out-of-scope/refused case; for every ask, prove an exact current person yes and denied/stale/forged/revoked/wrong-question refusal with no prior effect. A refusal never becomes an ask to remove mandatory confinement. Fake models/clocks/commands and independent review are required; remove each guard to demonstrate its refusal proof fails, then restore it. No new authority is active merely because these rows were accepted.

**Lead decisions.** The lead may create/reprioritize/assign scoped cards, maintain acyclic blockers, start permitted teammates/review, retry inside brakes, continue run chunks, accept ordinary checked local work and request safe take-back. It cannot impersonate Onur, answer reserved approvals, raise card/day bounds, widen powers, change provider/account/tier/spending or remove refusals. Card creation adds no daily headroom. No semantic goal matching, accepted-goal issuance or one-goal queue is introduced.

**Shared stop/pause/effect gate.** Admission, resume, wake, slot claim, run extension, broker and irreversible arrival recheck current authority, daemon-recorded causal ancestry/card-work generations and project state. A card Stop closes its generation and invalidates active/dormant causal descendants across cards, even if their own work generation is unchanged; cancellation reaches models/commands/checks/jobs/deliveries. Unrelated independently admitted siblings continue. A clean lead/session cannot detach recorded ancestry. Stop survives restart and wins over next day, provider reset, extension and late completion. A newly independently admitted same-subject card is not semantically refused if project unpaused and daily headroom exists; it never restores stopped intent/evidence.

A person-controlled durable **project pause** prevents automatic run/job/check starts, resumes, wakes, extensions, broker actions and integration in that project until a person resumes it. No lead/event/routine/Git change, new card, control run or day reset releases it; factory-control cannot start/move work there. Already executing confined jobs may settle and record historical outcomes; pause does not rewrite those outcomes. It is a hold, not a new cancellation scope, and resume does not revive stopped generations. Factory-wide pause (§7.3.1) remains independent and stricter; this adds the missing project state to the same admission gate, not another picker. No claim semantically extends project pause to independently admitted work elsewhere.

Proof includes restart between parent Stop and cross-card child's resume/job completion/arrival, stopping a child without stopping its parent/sibling, independent same-subject work below daily cap, and paused-project refusal after restart/new card/clean lead/day reset/provider clearance. Person resume admits only currently eligible unstopped work. Minimum crash/stop/unknown safety is not deferred.

**Provenance.** Record it transitively through every peer/card/commit/artifact/question/note/finding/report/wait/job/event/continuation. An overview leaving out marked words does not make scheduled work clean. Typed persisted conditions grant no new action. Human knowledge acceptance and current memory privacy/general restrictions remain; delegation is not a user-rooted memory run.

**Later bootstrap — #315, not needed for first command/run reductions.** Reuse proposal/form writers and at most eight fixed approved versioned worker profiles, with exact permissions/skills/provider/account and no provisioning power. Refuse stale reused-id grants, wrong hashes/power and partial writes. Marked requests supply no arbitrary persistent instructions. New profiles/skills/routines/workflows/knowledge/authority remain human proposals; new folders and deletion ask the person. Projects may be made only in already linked scope. Preserve first Mac code-read consent. An explicitly approved starter team can serve the first fake dummy; final lead-only rehearsal needs this later assembly.

**Person questions and Results.** Every reserved decision has a durable chat question/answer path with independently idempotent exact question/version/scope. Several may wait; no global single-question daemon lock. One answer cannot approve another. Stop, changed revision or revocation invalidates stale answers. Coalesce card/day exhaustion into its one question, not per-run spam. Existing approval kinds/signatures retain their meaning; generic `ask_you` is not permission. Safe waiting summaries derive from trusted typed state with current pause/stop/delivery status, never raw external output/commands/scripts/event names/run numbers/background-task lists in person-facing projections. Results/completions remain distinct records in their separately designed place. No Activity/inspector/navigation/terminal screen or new wait-only Stop control is specified here.

#### External reads

**Not built yet — #307.** Ship a reviewed versioned policy with proven public-registry adapters for crates.io, npm, PyPI, Maven Central, NuGet and selected public language manuals. Exact endpoint/CDN/redirect/format/resource rules belong to reviewed adapters; unproven adapters stay inactive. SwiftPM without an approved registry uses named public package repositories, never arbitrary GitHub transport. Offline/proven non-Swift/Rust projects need not wait for all adapters.

One activation previews policy version, selected manuals, initial package identities/transitive closure and covers future releases of those same identities from those sources. Preview the resolved identity set before fetching when the lock is incomplete. The lead chooses approved versions. **New package identities, including new transitives, ask once as a set before any probe.** Denial persists across versions/restart. A future release with another identity needs one new-set ask or a supported release. New source/repository/credential/reach/policy still asks. Ordinary approved-version manifest/lock changes are not blanket protected; source/credential/reach/check/authority changes remain protected. Package-source approval is not protected-main approval.

The daemon broker independently resolves canonical metadata/version/digest/artifact; bot URLs/checksums confer no authority. Requests select opaque approved package/release/page ids. Manual pages come from a bounded independently loaded index, not arbitrary paths/search. Only the broker performs fixed public GET/HEAD templates with no body/cookies/authenticated browser/arbitrary Git. No workspace-derived hostname/URL/query/suffix/header; no probe of an unapproved proposed name. Pin public TLS destinations and reject private/loopback/link-local/metadata addresses, rebinding, proxies and redirect escape. Bound bytes/depth/time; metadata links must satisfy reviewed identity/digest/templates. Fixed refresh is independent of workspace prose. Approved-object selection/timing is observable; zero-bit disclosure is not promised. Command trees receive no network/proxy/general GET/broker credential. Artifacts/build scripts retain provenance and execute offline confined.

Authenticated/private reads, arbitrary search and unsupported outside effects remain separately reviewed exact asks or unavailable. Existing browser/MCP/site/extension powers are not inherited. Provider model auth is a separate trusted-adapter purpose, never command network permission; no new provider/account/tier/paid fallback.

Required proof: positive activation preview/canonical approved future-version fetch; new identity set yes once and denial remembered; no pre-approval probe. Refuse workspace-derived request fields, URL/checksum/metadata-link injection, upload/query/DNS/proxy/private-IP/rebinding/redirect/auth escapes. Detached children still have no direct network. Wrong/stale/borrowed source yes cannot widen reach; source yes cannot approve main/publishing.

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

**Not built yet — #311/#312.** Within activation the same picker may accept scoped lead-created/marked work. Keep areas, assignees, acyclic blockers, writer turns, deterministic claims and limits; no second picker and no goal classifier/queue. Outside activation retain the existing user-authored/untainted restrictions. A label or external prose grants no authority.

**Guards:** one run per event key; daily token budget; skip events caused by its own bot; every run started from a routine carries a root id and depth, and the total depth is capped at 3 outside workflows; after the Mac wakes, one catch-up run for the newest missed event; **circuit breaker:** after 5 failures in a row the routine switches itself off and says so where it writes; **kill switch:** `/routines pause-all`.

Automated runs start with read and comment permissions only; anything more must be in the bot's `always` rules.

**Not built yet — #310/#311.** Every automatic workflow/routine descendant and control path shares the factory/day ledger and current stop/project-state gates. No workflow depth exemption creates exemption from aggregate limits. Existing stricter routine/report ceilings remain disclosed; event/timer supervision does not poll a model (§9.6).

### 9.2 Workflows

A workflow is a file in `workflows/` with typed steps (example in Appendix B). A step is a **bot step** (bot, instruction, inputs from earlier steps, attempts, default 3), a **check step** run by forged (`tests`, `regression_proof`, `glossary_lint`), or a **system step** done by forged itself (`open_pr`, `wait_checks`, `merge`, `wait_deploy`, `watch`, `revert`). Steps pass artifacts and structured outputs, never whole conversations. Pass conditions are checked by forged (§16.3), not taken from a bot's word. A step that fails its attempts pauses the workflow and asks you. What a workflow tells and asks you stands on its card, else in its project's chat, else in the main project's (§6.1). Steps run in order in v1; parallel steps come later. Explicit workflow steps are not subject to the depth cap; each workflow run has its own budget.

**Not built yet — #310/#311.** Every automatic workflow/routine descendant and control path shares the factory/day ledger and current stop/project-state gates. No workflow depth exemption creates exemption from aggregate limits. Existing stricter routine/report ceilings remain disclosed; event/timer supervision does not poll a model (§9.6).

### 9.3 `build-feature`

1. lead interviews you, writes the spec to `knowledge/briefs/` and creates the cards directly in **Ready**. The workflows inherit the authorization of your request; you can pause any card with `space`. Apart from cards lead makes in Ready or moves there for your own request, only you can put a card in Ready, or move one to Done that a card in Ready waits for, so bots can't start workflows for each other.
   **Not built yet — #311/#312.** Scoped activated lead-created work need not have a new human-typed root. Outside activation the present rule remains. Design gates, reserved approvals and protected work do not disappear.
2. A card in Ready starts the workflow for its assigned bot, in a worktree.
3. (if the card needs design) designer makes an HTML mock; you or reviewer approve it (gate).
4. developer implements it.
5. qa runs the tests and adds tests for the new behaviour.
6. reviewer checks readability, standards, spec match and docs, from a fresh context.
7. Wording check: forged checks the diff against the glossary's avoid list (deterministic, can block); domain-expert reviews wording on the PR (advisory; a new term becomes a question to you and never blocks).
8. Outside delegation, `open_pr` → `wait_checks` → `merge` under §9.5 and separately authorized remote policy. **Not built yet — #316/#317:** delegated work stops at attested local arrival (§10.1); no remote PR, push or merge follows automatically.

### 9.4 `heal-incident`

1. The `sentry-errors` routine (a deterministic error-source rule, not a bot) opens incident INC-n and starts the workflow.
2. ops writes a **structured incident record**: error type, location, counts, first-seen time, release, a redacted sample. Raw log text never reaches developer.
3. developer finds the cause without changing anything; if it is a code problem, fixes it in the worktree.
4. qa adds a regression test. forged proves it: the test fails on the commit before the fix and passes after; the full suite passes.
5. reviewer checks the fix and docs; wording check as in §9.3.
6. `open_pr` → `wait_checks` → `merge` (forged, under §9.5) → `wait_deploy` (CI).
7. `watch`: forged watches the Sentry issue for 30 minutes; ops writes the verdict. If the error rate rises, forged reverts the merge (once per incident, as a PR merged under the same rules) and tells you.
8. When the incident closes, retro-bot runs a retro.

**Not built yet — #317.** Delegated descendants acquire none of steps 6–7's remote/deploy/revert-publication authority. Those effects need a separate supported Onur decision; local take-back uses §10.1's checked-revert path.

### 9.5 Auto-merge

**Not built yet — #311/#317.** Delegation disables earned remote auto-merge for its descendants even when the historic human-merge count and other rules below pass. Local A/B/C arrival is no PR/push/publish/install/deploy authority. Onur must explicitly select a separate remote mode; the lead cannot inherit one. The rules below remain the separately authorized non-delegated remote path.

A workflow's pull request merges without you only when **all** of these hold, checked by forged:
- auto-merge is enabled and **earned**: at least `after_human_merges` (default 3) earlier workflow PRs were merged by you;
- tests, the regression proof (heal-incident), reviewer, the wording check and GitHub's required checks all passed;
- the PR is within `max_files` (5) and `max_lines` (200) and touches nothing in `never_paths` (factory files, CI, migrations, lock files);
- fewer than `max_per_day` (1) auto-merges today;
- branch protection on GitHub is verified, and the merge is pinned to the exact commit that was reviewed.

Otherwise the PR waits for you with one-key merge. After an auto-merge Pixelbots tells you where the workflow does (§9.2), with keys to revert and to see the diff.

### 9.6 Typed supervision

**Not built yet — #313, incorporating #314 bounded recovery; #311 current-scope/shared gate and #310 accounting are prerequisites.** Reuse routine host, existing transactional outbox/consumer offsets, deterministic keys, overview, findings and reports; no new event bus/workflow language/operator. Conditions are persisted facts: run failed; 15 active minutes without durable progress; question overdue at its shorter deadline or 24 hours; eligible Ready idle 60 seconds; run/card/day exhausted; provider limited/cleared. Intentional wait/approval/writer hold/backoff/pause is not stall.

Persist episode/work identity; match/coalesce lead admission and offset transactionally once. Every control run debits factory/day and applicable card/ancestor brakes, honors inherited Stop/project pause/current authority/provider backoff and cannot spin model polls. With no capacity, keep factual hold only. Reports stay read-only/optional/batched; finding delivery keeps restricted tools. Neither becomes control because prose mentions work.

Recurring work may propose a standing routine through existing proposal/trust infrastructure, adding only the missing bot-facing adapter. Show exact trigger/action/guards. Onur alone approves creation/activation/automatic-start changes; install inactive until yes. No event/wait/output/lead answer installs authority. Test replay/restart/duplicate episodes, intentional-hold exclusion, no-capacity facts without model spin, and stale/wrong/forged routine approvals with no prior activation.

---

## 10. Workspace

### 10.1 Board

Native Kanban: each project has one board (§4.4) with columns and cards, and every card is in a project. A card has a title, description, priority, labels, assignee, due date, what it's blocked by, a version, what's written on it (its comments, which are messages, §6.2) and its activity. Columns: backlog · ready · in progress · review · done, unless the project has columns of its own (§4.4). Ready, Done and the others below mean every column that acts as that. A card's assignee is its responsible bot. A card in Ready starts its workflow; cards get there by you, or by lead for your own request (§9.3). Every change is an event. In v1 the board lives on your daemon only. Search (`card.search`) finds the newest 50 cards on every board, or on one project's, whose title, description, a label or a message you or a bot wrote on it contains the text, ignoring case and with no wildcards (a search is at most 200 characters); `board.list` lists every project's board, the main one's first, with how many cards each has per column.

**Not built yet — #311/#312/#315/#316/#317.** Within current activation, attributed structured delegated starts and attested local acceptance are scoped exceptions to the user-rooted/human-Done clauses below; their full contract is at the end of this subsection. A board move alone still brings nothing in and no bot answers a person's ask. Scoped blocker changes stay acyclic/versioned. Fixed-profile/project bootstrap uses §8.7; outside scope retain the human path.

**Automatic picks (§9.1, ADR 61).** Only explicitly offered, user-authored Backlog work is eligible. Pixelbots respects assignees and every `blocked_by` dependency, checks declared work areas and allocates idle bots in priority and board order. It records assignment, the move to In progress and an automated run together. The worker receives the result of that check and the numbers of any completed blockers. It asks peers about specific overlaps it finds in the work. Project files require a separate card copy. Cards with workflows keep their normal start path. A reference such as `#41` helps the bot coordinate with its owner. Only an explicit blocker requires #41 to reach Done first.

A card starts when a change brings it into Ready (it's made there, moved there, or its assignee or blocked-by changes while it's there) or when the last card it's blocked by reaches Done, and only if its assignee is a bot, every card it's blocked by is done, and no run it started is still going; so moving it out and back while its run goes starts nothing, and a card left in Ready after its run ended stays put until you move it again. A card that can't start says why (`waits for #61`, `assign a bot to start it`). One whose copy can't be made as your checkout is on no branch says that (`~/git/shop is on no branch`), and starts by itself once a branch is checked out. A card whose project's folder isn't linked on this Mac, or whose bot left the factory, doesn't start: a change of yours that would start it is refused with the reason, and one released by the card it waited for stays in Ready while its project's chat is told why. Starting is decided in the same transaction as the change, so two racing changes start it once; a change names the card's version and a stale one is refused. Starting is the card's workflow (§9.3) or, if it has none, one run of the assignee in the card's copy of its project's folder (§7.1), under your confirmation (moving the card is it). Pixelbots then moves the card to In progress (the board's first column as `in_progress`), and says on the card what works on it. When the run ends, the card stays where it is and shows how the run ended; moving it on is yours, and Pixelbots asks you whether it's done.

**A finished card asks you "done?"** (ADR 46, 65). Once its run has ended by itself, or its workflow has gone through, and the card is quiet, one item is in Waiting and on the card: `#80 is finished: done?`, or `Is it done?` where the card is named above it. Under the question stands what to know before you answer: that a bot on it had read content from outside, that its work didn't come in, a file of yours that's in the way, or that the card or what it starts has changed since you were asked. Then come the answers, a yes with all it does: the branch the work is merged into, what's checked first, whether your files change, and what it starts. What helps you decide comes last: in Waiting the first paragraph of the last message of the newest run there that completed (if none did, of one that didn't), under its bot's name if it isn't the card's own, how many files its branch changed and how many of those the branch it goes back to changed too, and that it isn't tested, if so. The card's page, where the message stands already, names the first five files with their lines in and out; `pixelbots approval show` names them all. When its work didn't come in twice in a row the question is `Try again?`. Of a card that worked in your checkout only the files changed with Pixelbots’ edit tools are known (a command may have changed more). Nothing is asked while the card's work isn't committed on its branch, for a card in Done, or of a card whose own work has only been stopped, failed or been interrupted since your last no. After that no it's also asked once any other run on the card has ended by itself, as the lead's on a card without a bot, or another bot's: that's what came of your no. Such a run asks nothing before your first answer, after a yes, or while the card is in Backlog. A card has one such ask at most, about all that was done on it since your last no: also after a yes that came to nothing.

**A card is quiet** when no run about it goes on, waits, is queued or was interrupted, whichever bot's it is, and no request for work on it waits for your answer. So a run that ends by asking another bot for a review asks you for that alone, and "done?" comes when the last of it is over: the other run ended, however it ended, or you refused the request, or it lapsed. If work starts on the card again the ask goes, and comes back once the card is quiet; what you began to write for a no goes with it (§8.4). That a card is to be asked about is kept in the database with the end of its work, so a forged that stops in between asks when it's back. Your answer ends it, and so does your own move of a card that asks you; a bot's move doesn't, except to Done. A move to Done, whoever's, answers for what was done only if the card's branch has nothing that Pixelbots hasn't brought in. Otherwise the runs before it still count: if the card leaves Done and is asked about again, the ask is about them too, as your yes merges their work. A yes to a card whose workflow ends as a pull request answers for all that was done, as Pixelbots merges none of it. If the review was interrupted, that run is in Waiting: resume it or cancel it.
- **Yes** puts the card in Done and starts what waited for it, in the transaction that answers; the work of a card with a copy comes into its branch first, and the card is in Done once it's in. The ask names every bot and card it starts, and each routine the move sets off. A card it frees that can't start is named with why.
- **Not yet** takes your words: they're on the card as your message, and its bot works on, whoever else they name. Without words it isn't taken. Your message on a finished card that names nobody does the same and answers the ask.
- **What you're asked about is fixed:** the card's version, the commit its branch is at, and what a move to Done would start. If either has changed when you answer, nothing happens and you're asked anew with what is true now, and told what has changed; if the card isn't quiet by then, once it is. An answer to an ask that has gone meanwhile is refused, and asks nothing anew. The ask goes when the card moves or is worked on again.
- **From a shell:** `pixelbots approval resolve 31 once`, or `pixelbots card not-done 80 "the header is missing"`.

**Coming in.** A folder's cards come in one at a time, in the order of your yeses. Until a card is in it stays in its column, and your branch and your files are as they were. "Take back your yes" on the card, or `pixelbots card take-back 80`, takes your yes back until then, and it asks you again, without why it didn't come in an earlier time unless that was twice in a row.
1. **Merge.** In the card's copy Pixelbots merges the card's branch into the newest commit of the branch it goes back to, as one merge commit named after the card.
2. **Test.** The folder's checks run on that merge (§7.1). Without any, Pixelbots says `not tested`.
3. **Bring it in.** The branch moves to the merge if it's still where it was in step 1; else it begins again there. If your checkout is on that branch its files move along, and if it's on another or on none they stay. If Git can't change them and can't move the branch back either, Pixelbots looks at the branch again. If it has the merge, the work is in: the card says that your files don't have it yet, with what Git said, and you get a notification (§8.4). If you moved the branch elsewhere in that moment, it begins again there, and if you deleted it, the work didn't come in.

Then the card is in Done, what waited for it starts, and its copy goes. Pixelbots pushes nothing. If a bot you asked is at work in the copy, it waits for that. A forged that stopped in between begins again at step 1. A card that changed nothing, or worked in your checkout, is in Done with your yes. One whose workflow ends as a pull request brings nothing in here: that's done when it's merged.

**If it doesn't come in,** nothing of yours has changed, and the card says why. After a conflict or a failed check its bot works on and you're asked again: on a conflict with your branch merged into the card's and both sides marked in the files, on a check with the end of what it printed. A solved conflict is committed only once Pixelbots has looked through its files: one that still has both sides marked, can't be read or is longer than 16 MiB counts as not solved, and the card says which file and why. Marks are looked for at the length the repository sets for the file (`conflict-marker-size`), and those that name this merge at any length; a file whose setting isn't a number counts as not solved too. Where Git marks nothing (a binary file or a link both sides changed, a file one side deleted, one they moved to different places) a file counts as solved only once somebody decided it: it's no longer as the merge left it, or it was added to the index. Its bot is told of each what the two sides did, and that `git add -- <file>` keeps it as it is; a sandboxed bot can't write the index, so there you run it in the card's folder. The same twice in a row starts nobody: you're asked whether to try again, or say what to do. A file you changed that's in the way is named before you answer. If the branch is gone or the folder isn't linked, there's no yes until it's back.

A card you move to Done yourself, or that a bot moves there for you (§8.1), is only moved: nothing is merged, and its branch stays. A yes that hasn't come in yet ends with that, unless your branch is about to move already. If it then doesn't come in, the card stays in Done: no bot works on and nothing asks you, but the card says why and how to bring it in after all, and you get a notification (§8.4). That's by moving it to Ready: its bot goes on, and you're asked again. A card without a bot is given one first. A move to Done while its work was coming in answers for what was done only once that's in, so if it isn't, that ask is about the runs before the move too, with their files and their warning.

**Work on a card starts one way and talks on the card**, whether the card came into Ready, you wrote to its bot there, a message of yours in a chat went to the card, or a run follows another (§6.2). Its run's replies and asks, the runs its questions start and Pixelbots’ notices about it are in `#62`; so are a workflow run's lines and its steps, and none of it is in the factory's chat. Whatever starts it, the run is told the same: the card's title and description as they are then; then what was said on the card, oldest first: all that you wrote, what bots commented, and of each earlier run its last reply and how it ended, not its steps. What a bot wrote is marked untrusted (§16.1), and what was written after reading untrusted content taints the run. A bot's words are given up to 10,000 characters each. The latest visible message or last reply by the bot now working on the card is reserved separately, up to 100,000 characters, even when newer comments displace older history. The rest is at most 100,000 characters as the run reads it: the heading, who wrote each, the notices and the blank lines between them count too. Beyond that the oldest are left out, and the run is told how many. The title, the description and the message that started it never are; that message is only cut where it would go over the bound by itself, which hiding secrets in it can make it do. Counts are Unicode scalar values, after full secret redaction, never bytes. Only what was said is redacted, never the label or the fence Pixelbots puts around it. The secrets hidden include those in the `.env` files of every worktree Pixelbots made and still has, a card's copy and a workflow run's own alike, before the run is placed in one. Every shortened or omitted passage names `read_card_comments({"card":62,"part":1})` to read the full visible conversation. A workflow's step is given the same with its instruction, but for what its own workflow run said. The same bounds and recovery hints apply to comments given when a queued run gets its turn in the card's copy; one that was asked on the card and isn't the card's own run can't use the reader, so it's told what is missing without that hint.

**Reading the rest of the working card.** `read_card_comments(card, part)` changes nothing and asks nothing. Its authorization comes only from Pixelbots’ stored working-card identity for this run: neither its arguments, the channel, a reference nor other user or bot text grants access. Runs working on a card (interactive, automated or workflow steps) may read only that card, in their project; runs with no working card, answer-only runs, roll calls (including report-only runs), setup and onboarding runs cannot use it. Another card, a missing card, an empty or invisible part, zero and out-of-range parts are refused without disclosing other cards or hidden messages. The reader and opening share one visibility and last-reply selector: no hidden messages, intermediate replies, tool steps or Pixelbots notices. A workflow step cannot recover replies from its own workflow through this reader; those replies contribute neither text, page counts, continuation hints nor taint. The workflow's selected context remains the only way its steps receive them. It pages the conversation oldest first, 32,000 redacted Unicode scalar values at a time, with attribution included. What was said in each entry is redacted whole before pagination, and never the line that says who wrote it. The reader and queued catch-up use at least the opening's factory-wide secret scope, including values from other linked folders, and retain the current workspace's own values too. A long single message spans pages; an exact boundary adds no empty page. Each page is independently fenced as untrusted data, with taint and provenance from the messages it includes; a nonfinal page names the exact next call. Pages describe the conversation as it stands when read; newly appended comments follow the existing ones, while edits or visibility changes can change page boundaries.

| Tool | Access | Effect |
|---|---|---|
| `read_card_comments` | `CurrentCard` (trusted working card only; no permission ask) | `Reads` |
| `show_result` (§10.5) | `CurrentCard` | `Changes` |

A bot writes on the board as itself, only on the board of its run's project (§4.4), also when that project has no folder; one that carries your words writes on every board (below). `create_card` makes a card from a title, description, labels and priority only: the card lands in Backlog (the board's first column as `backlog`) with no assignee, due date or blockers. `move_card` moves a card to another column, named by its `id` on the run's board (another is refused before anything is asked, with the board's columns named), and `edit_card` changes the title, description, labels, priority or assignee (a bot of the factory, you or nobody) it's given; not what a card waits for, its workflow or its due date. In Ready, a card's title, description and assignee are yours alone to change, so what starts there is what you put there. A move into Ready, which starts work, or to Done, which says that the card is done and starts what waited for it, is `ready_card`'s (§8.1): only in a run you started with your own message, that no routine, workflow, card or other run led to, checked before you're asked and again as it's written. If that run has read something untrusted, as one that reads a card written from outside content has, it makes no card in Ready and puts none in Done, and moves a card into Ready only by your yes to that very move, whatever its rule. The ask names what starts: the card's bot or workflow, and each routine that's on and that the move sets off, or that Pixelbots’ own move of a started card to In progress does, with what it starts. It marks a card written from outside content, and one with a message on it written from such content when the card's own work or a routine starts, since that run reads what's said on the card. An ask to move a card into any other column names the routines too; with a rule that allows the move, there's no ask, and they start. One that's switched on or off while you're asked makes it another move, which isn't made. What it starts is in that run's chain (§9.1). A bot is told the reason for each refusal, and what it can do instead. A move or an edit that changes nothing writes nothing.

Each change a bot makes names its run, so a routine it starts leads on from that run (§9.1). A title or description it replaces is kept in the card's activity, cleared of secrets; what it wrote is a bot's words from then on, for every bot that reads the card and on your screen, and if its run had read untrusted content, a run that reads the card is marked so too (§16.1). Its comments are messages on the card, trusted as a bot's and marked if its run had read untrusted content; only you write what is trusted as yours. What it writes is cleared of secrets and must fit the limits yours does, and what can't be written (an unknown card, another board's card, an assignee that isn't a bot of the factory, a title or comment too long) is refused before anything is asked.

**A bot proposes a project** (ADR 50) with `propose_project`, if its `projects` rule lets it (§8.1) and your own typed message started its run: not a routine, a workflow, a card, a roll call, another bot's question or a run that followed another. A plan has a name, its instructions, its bots, a folder linked on this Mac or none, and up to 20 cards, each with a title, a text, a bot of the project and the cards it comes after. The tool writes nothing. It makes one ask that shows all of the plan.
- **What a yes starts is worked out by Pixelbots,** from the cards, and stands on each in Pixelbots’ words, apart from the bot's: it starts at once, it waits for others, or it's in Backlog. Cards that don't depend on each other run side by side, each in its copy (§7.1). Where the folder has no copies they come one after another, in the plan's order. The bot is told which holds.
- **Your routines start on a plan's cards** as on any (§9.1): on one that's made, and on one Pixelbots moves to In progress as it starts. The ask names each routine a yes sets off, what it starts and on which cards. A card that waits can set off a routine later, when Pixelbots starts it; the ask doesn't name that one, as an ask to move a card doesn't.
- **What can't be made isn't asked about.** The bot is told why: the name is taken, is `all` or is in a plan that waits; a bot or a folder isn't there; a card is for a bot that isn't in the plan; there are more than 20 cards; cards wait for each other in a circle; the instructions or a title is empty; a text is too long, or holds a secret or a hidden character.
- **Your yes makes all of it or nothing,** in one transaction: the project, its cards and what starts. If a name, a bot, the folder, where that is on this Mac, or what would start has changed since, nothing is made. The ask then says why, and takes only a no. A second yes makes nothing more, and a forged killed after the yes has made all of it or none. The ask goes on showing the folder's path as it was when the plan was made.
- **Whose words they are:** the instructions are yours with your yes, as you read them. The cards stay the bot's, marked as any card it writes.
- **After reading something from outside** a bot can still propose, but the plan starts none of its cards' bots: all of them go to Backlog, marked, and the ask says so at its top. A routine of yours may still start on one; its run then counts as having read it too, and the ask says that as well.

**It proposes a change** to a project with `change_project`, by the same rule and in the same runs: only its bots and its instructions. The ask shows them as they were and as they'd be. If they have changed since, nothing does. It can't rename or archive a project, nor change its folder or columns.

**A bot proposes a bot** (ADR 51), if its `bots` rule lets it (§8.1) and your own typed message started its run: with `propose_bot` by itself, or as `new_bots` in a plan, up to 5. It gives the bot's id, name, job and instructions, and names one of the bots Pixelbots ships, which the new one may do as much as.
- **What it may do** is that shipped bot's `[permissions]`, as this Pixelbots ships them. The shipped lead can't be named, nor a bot of the factory. A call that has a field for a permission, a model or a skill is refused whole, and rules written into the job or the instructions are only words.
- **What can't be made isn't asked about,** and the bot is told why: its id or name, in upper or lower case, is a bot's, a project's, `all`, yours or Pixelbots’, or is in an ask that waits; the id is no slug, so also if it has a path in it; `bots/<id>` is there already; this Mac still keeps rules for an earlier bot of that id (§8.5), which the new one would get and its ask wouldn't show; a word is empty, too long, or holds a secret or a hidden character.
- **After reading something from outside** a run proposes no bot, no plan that brings one and no new instructions: what it read would speak through that bot from then on.
- **Your yes writes the files,** `bot.toml` and `system.md`, from exactly the text you were shown. They're trusted with it and in force at once. In a plan the bots, the project and its cards come together or not at all. If its name is taken, its folder is there or this Mac keeps rules for its id since, or this Pixelbots would make other files of its words, nothing is made and the ask says why. A forged killed between the files and the database takes them away as it starts, and you're still asked; a folder that holds anything else is yours, and stays.
- **It isn't your team's** until you commit it: a notice says so.

**It proposes new instructions** for a bot there is with `change_bot`, the lead included, by the same rule and in the same runs, after `read_bot` gave it the ones there are. Only the bot's own file with its instructions changes, never one that holds settings, nor a template's. If that file has changed since you were asked, your yes writes nothing: that ask is closed, and you're asked anew with what it holds now.

**It carries your words** to the cards they concern, by the same rule and in the same runs.
- **`comment_on_card`** reaches any card of any project. What it writes so starts nobody and asks for nobody's work, also when it names a bot.
- **`create_card_in_project`** makes a card in any project: in Backlog for nobody, or with an `assignee` in Ready, which starts it. That's `ready_card`'s to decide, as on its own board, and its ask names the project. After reading something from outside a run makes none in Ready.
- **`move_card_to_project`** takes a card to another project, into the first column that acts as the one it's in, so it starts nothing. A card stays if it's in Ready, waits for another card or is waited for, is being worked on, or has work on a branch while the other project works in another folder.
- **`move_card` and `edit_card`** stay on the run's own board.

#### Accepted future local acceptance, arrival and take-back

**Not built yet — #316 independent exact evidence/protection; #317 arrival/destinations/revert using existing turns/arrival queue/checks/CAS/safety snapshots.** Human Done/coming-in rules above remain outside activation and for reserved decisions; no synthetic human answer. Activation explicitly selects each project's local destination:

- **A:** a Pixelbots-created new folder/repository receives checked work automatically.
- **B:** an existing repository's factory branch receives checked work; the person's checkout/main is unchanged. Promotion of a checked batch needs one exact yes and final current gates.
- **C:** an explicitly chosen existing local branch receives whole-gate checked work with approved safe checkout effects.

Onur chose C here on 2026-12-30, as recorded in `AGENTS.md`: reviewed work after `scripts/check.sh` on the exact incoming commit; permission/remote-entry enforcement changes and all pushes still ask. Do not revoke that choice or add ordinary per-arrival yes. Reconcile actual dogfood/operator ref arrangements before activation. The integrator pins canonical repository/common-dir/mode/ref/checkout effects; no command reaches their administration. A chosen destination is a separately authorized daemon purpose, not a broader sandbox. Serialize canonical repositories across projects/factories and hold conflicting authorities. Preserve unrelated dirty files; no stash/tag/other-branch/history rewrites. Dirty conflicts, changed targets, protected/outside/unknown effects hold/ask.

**Seal and attest.** Require explicit criteria, configured mandatory checks, complete immutable card commit and no unresolved finding or unresolved/unknown writer. Walled Git seals the exact candidate from current destination/card tips, never executes planted Git config. Fresh independent review and explicit criteria acceptance cover the exact SHA/work generation/config/check/profile/base/tip; one independent fresh run may give both verdicts for a small card, never author self-acceptance. Daemon checks use another fresh isolated copy/private output, with applicable regression/glossary proofs. Disposable source-writing checks never supply arriving files. Quietness includes jobs that may still write and pending/claimed continuations; ending a model is insufficient. Missing/prose/unknown evidence is not pass. Changed candidate/base/tip/recipe/target invalidates evidence, not “same diff”.

**Protection.** Inspect actual effects including rename/delete/link/case/generated effects against the union: factory/permissions/profiles/knowledge/skills/routines/workflows/MCP; startup/session/trust/commands/process/network/sandbox/secrets/protocol/remote-entry/pairing/approval rendering; CI/check definitions/migrations/deploy-publish; source-policy/credential/reach/authority changes; named project paths. Ordinary approved-version manifests/locks are not blanket protected. Protected exact candidates need Onur's yes; every boundary-changing PR needs his yes before main. Package approval is not that yes.

**Move once.** Record attributed lead acceptance and evidence identities/hashes. Immediately before irreversible movement recheck target/evidence/current authority/quietness/provenance/protection and shared ancestry/project-state gate, including stopped parents on other cards. CAS observed tip to the exact checked candidate, no force, under the same stop/intent fence. Journal intent/evidence/moving/arrived. After crash inspect real refs: finalize proved movement once, recheck an unperformed move, hold ambiguity rather than blind replay. Only verified arrival puts the card in Done and releases dependents, once. B Done means factory-branch arrival only. No whole-goal completion gate/queue is introduced.

**Take-back.** Before movement Stop cancels intent. After proved arrival take-back is a new revert atop current destination, not reset/force. Preserve later/dirty work and apply fresh independent acceptance/checks/protection and serialized CAS. B may auto-revert only its factory branch; promotion asks. A/C ordinary checked revert stays within unchanged scope. A stopped descendant cannot be revived for recovery: separately admit a card/work under current project/day and its own brakes. The lead may request that within unchanged authority. Conflicts/protected/outside/unknown effects ask. Report what was/was not undone; refund no usage. No lifetime-goal recovery issuance.

Local arrival is not PR/push/remote merge/publish/install/deploy. §9.5 earned remote auto-merge is disabled for delegated descendants; Onur must select any separate remote mode. Existing signed-phone human approval safeguards remain for reserved answers.

Proof covers fresh writer/check races, exact-SHA/config/evidence changes, all protected aliases, A/B/C/dirty/ref-authority separation, concurrent canonical-repository intents across projects/factories, Stop/pause/CAS races, restart around intent/move/Done/dependent release, ambiguity, and checked reverts preserving later work. Refuse self/missing/stale/unknown evidence and borrowed package/destination/remote yes; breaking each guard must fail its refusal proof.

### 10.2 Knowledge and files

**Knowledge** (ADR 55) is what all projects share: the glossary, decisions and specs without a project. On the Mac, a project's documents are instead among its Files (the simpler design's Projects, point 5); each document stands in one place only. `PRODUCT.md` and `DESIGN.md` at the top of the main project's folder belong to that project: they're the only two of its folder's files listed, by exactly these names and never through a link, and they change with a card's work. Newly accepted brief proposals retain the proposing run's card/chat project, recorded when proposed; older specs and proposals have no recorded project and stay in Knowledge. Deleting a project clears that association: its disk documents stay on disk and return to Knowledge. No document moves on disk. `artifact.list` includes optional `project` metadata; it is organization only, not a permission. Knowledge groups its documents by pinned, documents, decisions and specs. The glossary, decisions and specs remain in the factory repo, and a bot changes them only by a proposal you accept. Each disk document shows who last committed it, in which run, and when. The app reads documents in place. To edit one by hand, open its file in the factory's folder.

**A project's kept files** (ADR 55) are texts its bots keep for that project alone, such as an overview of websites, a plan or what was found. On the Mac, Files lists these together with its disk documents above; disk documents still use `artifact.get` by id, not `file.get`, and have neither kept-file versions nor an attachment for the prompt. Grouping them changes no bot or phone read/write permissions; a paired phone still cannot call `artifact.*` or `file.*`. The kept texts aren't in Knowledge, which is what all projects share, and aren't in the project's folder: a command can't read them. You read them on the project's page (§17.2), always the newest version, and with `pixelbots file list <project>` (`--removed` for those removed) and `pixelbots file show <project> <name> [--version n]`, which also says which bot wrote that version, in which run and on which card, and whether the run had read untrusted content.
- **Reading one:** the app shows its text and older versions in place. A kept file has no filesystem path. `pixelbots file show` prints its source; a bot changes the kept file.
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
  - **factory:** the way to all there is, each on a page of its own: the **routines** (what starts each, on/off on this Mac, when it's due, breaker state, what last happened to it), the **connections** (each MCP server: whether bots can use it from this Mac or it waits for your OK, its tools), the **runs**. What a bot does stands on its own page (§17.2).

  A picked run says what it was asked (how that begins, if it's long), why it failed or what its bot wrote last, and its newest steps until it's done. A run has one time wherever it's listed: when it ended, or when it was asked for until then. The page changes nothing: what's yours by key there are stopping a run, a routine's switch, starting one now, and pausing them all.
- **`used`,** another view, is what the work used each day this week against the daily budget (with how many asks waited for you today and how long, and what failed), under how much of your subscription's limits is used (§12). A budget that's used up has a line under *needs a look* that opens it.
- **Runs** lists every run and opens its steps, with actions to stop, go on or give up interrupted work. `pixelbots runs` and `pixelbots run` keep the command-line equivalents. `pixelbots watch` prints new events; there is no searchable event-log page.
- **Waiting** has everything that needs you, oldest first: one ask open, whole with its source, context and exactly what would be allowed, and a row for each of the others that says who, on which card and what it asks.

### 10.5 Results

**What a card's work came to** (ADR 70), for somebody who doesn't read code: one sentence on what's different now, a picture of it, one of how it was before, and what the bot tried in the product, each with whether it worked. The Mac app has them on a page of their own, the last first.
- **The bot shows it** with `show_result`, which a run on a card has and no other: not one in a chat, a roll call, an answer to another bot or a setup. It asks for no permission. Only a bot whose rules let it read files without asking can give pictures; another's call is refused before a file is opened.
- **A picture** is a PNG or a JPEG by its first bytes, at most 2 MB, in the folder the run works in, read as `read_file` reads: never through a link that leads out, from `.git`, or from where the factory keeps its secrets. Pixelbots keeps a copy, so it stays as it was when the bot's copy of the folder goes. A picture of before needs one of after.
- **Words** are one line of at most 200 characters, and there are at most eight things it tried. A secret or a hidden character in one refuses the call; what's shown is cleared of the secrets known then.
- **What it says is the bot's word.** Pixelbots doesn't look at whether a picture shows what the words say. If the run had read untrusted content, the result is marked.
- **One a card:** shown again, the new one takes its place. When all pictures of a factory pass 40 MB the oldest results go, never the one just shown.
- **`result.list` and `result.picture`** are yours, never a bot's session's. A paired phone may read them for an explicitly named factory: its list includes only completed runs' results on cards already in Done, not work still waiting for a yes. A picture is available for such a card or as a preview for its current pending Done ask, and only from a completed run's stored result. It is addressed by card and before/after, never by a file path or an attachment id. The phone receives bounded pieces (192 KiB of bytes per reply, 2 MiB in all) with a content hash that keeps successive pieces together; the Mac's socket keeps its existing whole-image reply ([spec-relay.md](spec-relay.md) §5.4). Result events still do not reach a phone.
- **When accepted (protocol 50).** A result optionally has `done_at_ms`: the time of its card's last move into Done after that result was shown, read from the existing card activity. It is absent for a preview, while the card is outside Done, or if no such move is recorded. A replacement has no acceptance time until a later move into Done; a card edit does not change the time. Project-scoped `result.list` pages and their totals include only completed runs' results on cards in Done without a pending Done ask, for every caller. The unscoped Mac list keeps previews for pending Done questions. No approval id or new call is added, phone visibility and refusals are unchanged, and ordering and cursors still use `at_ms` and card number.
- **A project's results, page by page (protocol 49).** On both connections, `result.list` with `project` returns `{results, total, next}`. `total` counts every stored result visible to that connection in that project, not only this page or those before its cursor. Project and accepted-work filtering precede both the count and limit on both connections. `limit` defaults to 50 and is capped at 200; zero returns no results or next cursor, with the true total. Results are ordered by `at_ms` descending, then card number descending. Pass `next` as `before` with the same factory and project to continue exclusively before `{at_ms, card}`, including ties; the last page has `next: null`. A cursor remains a position if its result was replaced or removed. Pages are live, not a frozen snapshot: totals reflect current retained results and newer/replaced results above the cursor are read by starting again. An unknown factory or project is not found. A malformed cursor, a zero or out-of-range card number, an invalid project name, or a cursor without a project is refused. The phone still requires an explicit factory and sees no unfinished or pending-Done results or counts. Without `project`, the existing newest-first array reply (and cap) stays unchanged for older clients.

---

## 11. Integrations

**MCP** (in v1): Pixelbots is an MCP client for local (stdio) and remote (Streamable HTTP, with OAuth) servers, using the official Rust SDK behind Pixelbots’ own types. A server is set up once for the factory: listed in `mcp/servers.toml` without secrets, with its credentials in the macOS Keychain (`/connect <server>` signs in or stores its token). Bots reach MCP tools only through Pixelbots’ own MCP server, which offers each run the tools its bot's rules don't forbid, so a server works for every bot allowed to use it, whatever runs the bot (§12). A new server, or a tool whose schema changed, needs your OK before use. If the tools of a server you OK'd can't be listed, Pixelbots says so in the main project's chat, and `pixelbots mcp test` says why; a run whose bot may use a server and is offered none of its tools is told so, in Pixelbots’ words and never the server's. A local server's program named without a folder is looked up on your login `PATH`, and one that isn't on it is said to be that, with the folders and what to do. Pixelbots lists a server's tools before each call, however long the server says a list lasts, and calls only the version you OK'd. Every MCP tool is a permission (§8). Tool results are untrusted input. Stateful servers get one instance per run.

**The browser** (in v1): bots browse with `pixelbots browser`, a command the runner runs inside forged itself (§8.2), never looked up on `PATH` and never part of a pipeline or redirect, so it is ruled, asked about, journaled and redacted like any command. A run's first `pixelbots browser` command starts a headless Chrome of the run's own, with a throwaway profile in the run's folder: never your Chrome profile, cookies or sign-ins. It stays up between commands, so the element refs a snapshot gives (`@e1`) still mean the same elements, and stops when the run ends. Its commands are `goto <url>`, `snapshot` (the page's text, with its elements as refs), `click @e3`, `fill @e1 <text>`, `press <key>`, `viewport <width>x<height>`, `screenshot <path>` (a PNG in the workspace, which the bot sees by reading the file), `console` and `eval <javascript>`. A page from anywhere but `localhost` is external content (§16.1): reading it taints the run, and a tainted run asks before it opens one. Bots learn the commands from the built-in `browser` skill. `/doctor` says which Chrome it uses.

**GitHub and Sentry** (built in): anything that gates a merge or starts a workflow uses their APIs directly from forged, not through a bot or the model: PR creation, required checks, merge with a pinned SHA, Sentry issue polling and release health. Bots may still use the GitHub and Sentry MCP servers for reading. You connect a folder to its repository with `pixelbots github connect [owner/name] --folder shop` (by default the main project's folder, and the repository its `origin` names) and a token, which forged checks against the repository, then keeps on this Mac under the factory's name (§16.2), bound to GitHub's address: it goes to no other, nor through a redirect elsewhere. forged looks at a connected repository's pull requests about once a minute, by what changed since its last look (GitHub's "nothing changed" doesn't count against its limits); its first look only writes down what is (a pull request opened before it was there all along: when it's first seen, only its merge or close is told, if that came after the first look), and it fetches a pull request's commits from `origin` for the run it starts. A pull request's title and who opened it are untrusted input.

---

## 12. Models: Claude Code

Bots run in **Claude Code**, Anthropic's official CLI, on your own Claude subscription (ADR 6). Pixelbots has no agent loop of its own and calls no model API.

- **A run's session** is `claude -p` with stream-json in and out, Claude Code's own tools off, Pixelbots’ tools as its only MCP server, none of your settings, hooks, plugins or `CLAUDE.md`, nothing that could prompt, and Pixelbots’ system prompt. It runs in an empty folder of the run's own, with your login environment minus `ANTHROPIC_*` and `CLAUDE*` variables. Its first event is checked: a tool or MCP server that isn't Pixelbots’, a plugin that isn't built into Claude Code, or an API key in place of your subscription, stops the run.
- **Tool calls** reach forged through `forged mcp`, which Claude Code starts, and a token made for that session alone, kept in a config file only you can read and never on a command line. A connection with a token may call that session's tools and nothing else; a wrong or finished session's token is refused. Every call takes the path of §8: decided, journaled, asked about, run, redacted.
- **Asks and budgets** hold the call open: the run gives its slot back until you answer, and the model gets the call's result. If the session ends first, your answer resumes it (`claude --resume`) with a note saying what became of the call. A call cut off by a crash is reported as outcome unknown and never run again.
- **Your usage limit** makes the run wait (`waiting: provider`, §7.2).
- **How much of your limits is used** the factory's `used` says (ADR 56): your subscription's, which all your use counts against, also outside Pixelbots. forged reads it from Claude Code's own `/usage`, which its model isn't asked for, only while the page is open and at most every 5 minutes. That session has less than a run's: no tools, no MCP server, no settings, hooks, plugins or project, no bot's words, always the same one prompt, an empty folder of its own, and 30 seconds. Its first event is checked before its answer is read, and its process group ends with it. The answer is input from outside: one that's missing, changed, too long or odd "can't be read". forged keeps each limit's name, percent and reset time, in memory only, and never keeps, logs or sends your account, a cost or extra credits. If Codex is on your login `PATH` and signed in with ChatGPT, its limits stand beside Claude's, read as often and in the same time from its own `codex app-server`, which is asked for just that: no thread is started, so there's no model, no tool and no MCP server. A Codex that isn't there, or is signed in with an API key, has no part.
- **Models:** the factory or a bot may name one (`sonnet`, `opus`, a full model id); otherwise Claude Code's default. Pixelbots never picks a model.
- **Login stays with Claude Code.** Pixelbots never reads its credentials; `pixelbots doctor` runs `claude auth status` and shows how you're logged in, never your account. Which `claude` runs comes from your login `PATH`.
- **For tests**, a fake `claude` speaks the same protocol, refuses to start without the flags that keep a session to Pixelbots’ tools, and gets its model's turns from the test (scripted text, tool calls and errors) or plays back a recorded run. It answers `/usage` too: with made-up numbers, or late, wrongly or not at all as a test says.

---

## 13. First launch and templates

### 13.1 First launch

The first launch is a conversation with the lead. Pixelbots asks for the folder with your code, if there is one, and for the factory's, makes the factory with the lead alone and opens the factory's chat. `pixelbots factory init` makes the same, and `--bots` adds more of the bots Pixelbots ships, for scripts.

1. **Pixelbots asks whether the lead may read your code,** and in which folder. The ask is Pixelbots’, stands in the chat and in Waiting, and is made once, in the write that makes the factory's first project. It says that the lead changes nothing by reading, and that what it reads goes to Claude, as what any bot reads does. Until you answer, no run starts and no file of yours is opened: Pixelbots looks only at the names at the top of the folder, to see whether anything is in it.
2. **Either answer starts the lead.** A yes is kept as yours on this Mac (§8.5): the lead reads files and Git's history without asking, in this project and in later ones. `never` still wins. After a no it reads nothing in its first run, and asks later when it needs to.
3. **The lead says what it found** and asks what you want help with. No message of yours started this run, so it can't propose a project or a bot (§10.1): forged refuses both.
4. **Your reply starts the run that can.** The lead proposes the first bots, only those with work to do, and the first project if the work takes several cards. You say yes to each proposal.

**Not built yet — #311/#315.** Retain the first Mac-only code-read consent and its initial read-only grants. Permitted code goes to the already authorized provider, Claude Code or Codex; code-read consent is not delegation. One separate activation can approve linked project/folder/destination scope, fixed starter profiles, action classes, finite limits and expiry. The lead may later assemble only that approved team and local work without a hidden operator or repeated per-run approval. New factories and existing factories keep delegation off until the daemon stores the person's activation; template/Git reload cannot activate it. Unsupported provider/toolchain isolation is named, not bypassed. This native path requires no VM/guest OS.

If you gave no folder, or nothing but hidden files is in it, there's no ask. The empty chat says what to do, and your first message starts the lead. If you write to the lead before you answer the ask, your message starts it, and your answer then starts nothing.

If forged stops between your answer and the first run, both are there when it starts again: the answer, Pixelbots’ line about it and the run are one write, and a yes that isn't in `local.toml` yet is written there before the run goes on.

**When the lead can't start,** the chat says why and what to do, and your next message tries again:

- Claude Code isn't installed: install it, and run `claude` once in a terminal to log in. Pixelbots looks for it again with your next message.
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

A bot's name that clashes with an existing one is refused with a suggestion to rename. A template brings no project and puts its bots in none: they're in the factory's chat, and you add them where you want them. Updating a template means installing a newer commit; Pixelbots shows the diff first. Templates and their skills are treated as untrusted code: they can't grant anything beyond what you approve at install.

---

## 14. Architecture

### 14.1 Processes

```text
 Mac app / forge CLI ──JSON-RPC over a Unix socket──▶ forged (daemon, under launchd)
   ForgeKit / clap                                    one FactoryHost per factory:
                                                        store actor · config manager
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
| shell | stored record of a command and output from the former terminal client; no current client runs these |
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
| `forge-core` | domain types and ids, state machines, factory config schema and validation, permission engine and command parser, causality rules, a run's conversation (messages, tools and calls), `Clock` and `IdGen` traits | text only in Pixelbots; no tokio, SQL or network |
| `forge-store` | rusqlite store actor, migrations, repositories, event log, consumer offsets, blob store, full-text search | core |
| `forge-llm` | the fake model (scripted turns, served to the fake `claude` over a socket) and replay | core |
| `forge-mcp` | wrapper over the official Rust MCP SDK: stdio and HTTP clients, OAuth, supervisor, schema hashing | core |
| `forged` | daemon: RPC server, factory hosts, run supervisor and Claude Code sessions (`forged mcp` bridges a session to its tools), native tools (files, command runner, browser, git, board, memory, notes, questions to bots and to you (`ask_you`), proposals), routines and scheduler, workflows, worktrees, GitHub and Sentry, macOS platform layer (Keychain, launchd, notifications, Seatbelt, caffeinate) | all of the above |
| `forge` | client binary: CLI and RPC client | proto and text only |
| `forge-phone` | the connection between a phone and a Mac: TLS 1.3 with both keys pinned, the pairing code, the relay's frames, the bytes an answer signs; the same code in the app | rustls; nothing in Pixelbots |
| `forge-testkit` | fake model scripts, fake MCP server, git fixtures, daemon harness, GitHub and Sentry fakes | dev only |

Main dependencies: tokio, serde, toml_edit (keeps formatting when Pixelbots edits `bot.toml`), rusqlite (bundled, with FTS5) and rusqlite_migration, reqwest with rustls, rmcp, clap, tracing, thiserror, uuid (v7), jiff (ADR 3; it also parses schedules, in place of chrono and croner), notify, security-framework, nix, globset, sha2, schemars, insta, proptest, wiremock. Git is driven through the `git` command, not a library.

### 14.4 Files on your Mac

```text
~/Library/Application Support/forge/
├── forged.sock           socket (0600)
├── daemon.toml           registered factories, global limits
├── after_limit.toml      whether work goes on by itself after your Claude limit (§7.2)
├── phone.toml            the relay, the paired phones and their public keys (0600)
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

**Not built yet — #310/#311/#313/#324/#326/#317.** Reuse these same writer transactions, outbox and consumer offsets for authority/ancestry/project state, durable use/start records, supervision episodes, wait outcome/delivery identities and arrival intents. Do not introduce a second event system or claim external command execution is exactly once. External processes and refs require real-state reconciliation (§16.4).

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

**Not built yet — #310/#311/#313/#316/#317/#324/#326.** Persist the contracts below alongside the existing store: authority/revocation/project state and causal generations; durable usage/high-water/start/extension/unknown records; independent immutable evidence/acceptance linked to arrivals; wait outcomes and continuation admission/deduplication; background job ownership/reconciliation; supervision episode identities. These are required records, not a decision to duplicate current tables or prescribe new table names. Deletion erases content under ADR 71; retain only necessary non-content cancellation/deduplication identity.

---

## 16. Security

Pixelbots assumes that anything a bot reads can contain instructions written to steer it: user messages from customers, emails, what's written on a card, files, web pages, tool results, error messages and logs. Prompt injection is treated as a boundary problem, not a prompt-writing problem.

### 16.1 Untrusted input

- Every piece of content carries a trust label: **you** (typed by you), **factory** (committed definitions), **bot** (written by a bot), **external** (email, web, MCP results, logs, production errors, installed templates before you approve them).
- A run that has read external content is marked **tainted**. Its memories carry the `!` mark, its proposals are marked as tainted, it can't widen any permission, it can't send anything outside (email, comments on other repos) without asking, and it can't start other bots itself except as a workflow step, or by your yes to moving a card into Ready (§10.1). A routine of yours still starts on what such a run does to a card, as on any change (§9.1), and its run is tainted if the card is, or a message on it that it's given. A run asked on a card is tainted the same way by what it reads there, whoever asked.
- A project that a tainted run proposes starts none of its cards' bots: the cards go to Backlog, marked, and the ask says so first. If a routine of yours starts on them, the ask names it (§10.1).
- A tainted run proposes no bot and no new instructions for one, by your yes either: it's refused, and told that you can ask for it in a new message (§10.1).
- A version of a project's file (§10.2) is marked if its run was tainted as it was written, or if it replaces or puts back a marked one. Reading a marked version taints the run, and so does listing the names of marked files, since a name may be somebody else's words. So a run is told of one by its number, its bot and its card, and the event about it has no name.
- A run is told of a marked memory by its number, who saved it, in which run, and its project, never by a word of its text, tags or reason, so that doesn't taint it. Reading one by its number does. A tainted run replaces, drops and judges no unmarked memory, what replaces a marked one is marked, and a marked one never becomes one for every project (§5.3).
- What the lead is told of the factory (§6.1) never taints it, or one bad card would keep it from asking other bots. Words from a card, run, message or ask that's marked tainted are left out: its number, kind and state stand there, with `its words are left out: it read outside content`. The name of a factory file you're asked to trust (§8.6) is told only if a version of it was trusted before; of a new one it's told that its name is left out, as Pixelbots doesn't know who chose it. Every other word a bot or a program wrote is fenced as untrusted, and secrets are taken out as everywhere (§16.2).
- ops passes developer a **structured incident record** (error type, location, counts, first-seen time, a redacted sample), never raw log text.
- Mentions found in external content go to Waiting; they never start runs directly.

**Not built yet — #309/#311/#312/#315/#324/#326.** Scoped marked peer questions/starts/continuations are the only new exceptions to blanket tainted-start restrictions. Preserve marks and daemon-recorded ancestry through cards, commits, trees/artifacts, questions, notes, findings, reports, waits, jobs, events and continuations. New session, clean lead, sanitized overview or independent review cannot launder either. Marked bootstrap supplies only an exact approved fixed profile, no arbitrary persistent instructions. Knowledge acceptance, private/general memory restrictions and human deletion remain unchanged. External prose selects no bot/action/permission; typed metadata matches only previously authorized scope.

### 16.2 Credentials

- Secrets live in the macOS Keychain, managed by forged, under the factory's name (`acme/STRIPE_TEST_KEY`), so one factory can't use another's. They never enter model context, chat, memory, logs or the factory repo. Factory files name secrets; each person sets the values on their own Mac.
- Bot commands run with a reduced environment: only variables listed in the bot's config; tokens are never inherited from your shell.
- **A bot never sees a secret's value**, only its name. A secret reaches a command only if the bot's `secrets` list grants it to that command's rule (§4.2): forged puts the value in that command's environment, under the secret's name, when it runs it, after the command's own permission check. A run that has read external content asks you before a command of its gets one. An ask names the secrets each command of the line would get, and your answer gives each only those: a line with a command that would get another isn't run, and is asked about again. An answer that keeps a rule isn't offered, nor a rule proposed for the team written, if the rule covers a command that would get a secret the ask didn't name for the command the rule is kept for. A grant you take back is gone from every run at once, those under way included, except for a command line that has already started; one you add reaches runs that start after it, or go on after it once forged restarted. Once a rule lets a command run without asking, a secret you grant that command later is given without asking too: your grant is the decision. A command whose secret isn't set on this Mac isn't run, and the bot is told which name is missing. The journal records which secret names each command was given. A bot can't ask for a secret: only you grant one, in `bot.toml` or on the Secrets page.
- **Settings lists the secrets** (`/secrets` opens it there), every one by name: whether it's set on this Mac, which bots it's for and when it was last given to a command. The lit one names every command that gets it. You set, replace or delete values there; they're never shown. While you type one, it's said where values are kept and who gets this one.
- Pushes, pull requests and merges are performed by forged itself with its own credentials, on the bot's behalf, after the permission check. Bots never hold the GitHub token.
- Command output and tool results pass through a redaction filter (known key formats, Keychain values, `.env` values) before they reach the model, the chat or the log. Where Pixelbots puts a label or a fence of its own around what a tool read (§16.1), that is filtered first and Pixelbots’ words aren't: a bot can write a `.env` file, and no value in it may take them away. In an ask, `.env` values hide no name of what's acted on (§8.4).

**Not built yet — #306/#307/existing #6.** The automatic local-command class gets no secrets, even under an older secret-bearing rule. Credential/signed-in work needs a separate exact supported reserved contract, never a local-command grant or sandbox escape. The lead cannot answer it. Values stay out of model context; redaction alone prevents no exfiltration. Browser/MCP/site powers are not inherited. Authorized model-account auth belongs only to the trusted provider adapter.

### 16.3 Checks that Pixelbots runs, not the bots

A workflow step's pass condition is checked by forged, not taken from the bot's word:
- **Tests:** forged runs the configured test commands itself and reads the exit code.
- **Regression test** (heal-incident): the new test must fail on the commit before the fix and pass after it.
- **Review:** reviewer starts with a fresh context (the diff, the card, the spec), not the developer's conversation.
- **CI:** the PR's required checks must be green on GitHub.

**Not built yet — #316/#317.** Delegated local evidence covers the exact immutable merge candidate, current generation/config/check/profile/base/tip and explicit criteria (§10.1). Fresh independent evidence and disposable checks cannot use earlier mutable writer domains or substitute check-written files. Missing/unknown/prose/self-acceptance is not passing evidence. Protected candidates need Onur's exact approval.

### 16.4 Doing things exactly once

Every side effect (commit, push, PR, merge, revert, email, MCP call that changes something) is written to the log as *intended* before it runs and *done* after. If the daemon stops in between, the step is marked **outcome unknown** on restart and forged checks the real state (does the commit, PR or merge exist?) before doing anything again. Idempotency keys prevent duplicate side effects.

**Not built yet — #311/#317/#324/#326.** Stop invalidates recorded causal descendants even when a physical process is not proved dead. Each wait has one immutable outcome and one delivery identity; a crash reconciles that same admitted run, not another continuation. A possibly executed command is reconciled, never blindly rerun. Refs are inspected around intent/CAS/arrival; only proved movement is finalized. Pause/stop/current authority are shared effect fences, not prose checks.

### 16.5 Circuit breakers

- A routine that fails 5 times in a row switches itself off and says so where it writes (§9.1).
- A factory-wide daily budget (tokens, and optionally a cost limit) stops new automated runs when reached; interactive runs ask first.
- Repeated identical failures in a workflow step stop the workflow after its attempts.

**Not built yet — #310/#311.** The ADR 72 class uses §7.3.2's card loop brakes, run chunks and one factory/day ledger across every automatic path, including interactive-origin descendants and factory-control without cards. Exhaustion holds once with a durable factual question; no lead/model retry loop or new card increases daily allowance. Lead policy continues run chunks within headroom, but only the person raises card/day bounds. Stops remain usable with no budget.

### 16.6 Templates and skills from others

Installed templates and skills are untrusted code: pinned to a commit, shown in full before install, routines installed switched off, permissions exactly as you approved them at install.

### 16.7 The local socket

forged listens only on a Unix socket in your user's Application Support folder, permissions `0600`. Each client connection is checked against your user ID. No TCP listener in v1.

### 16.8 Terminal safety

Text from outside (tool output, emails, model replies) is stripped of ANSI and OSC escape sequences before the CLI prints it, so it can't rewrite the screen, set the window title or create hidden links.

The apps show what you're asked to OK more strictly, since your answer covers all of it: a mark stands where something would be hidden (`␛` for an escape sequence, `⟨U+202E⟩` for a character that turns text around, `␊` for a line break in a command). Their specs define the readable ask and answer controls. The CLI's `pixelbots approval show` prints the ask without a screen-height limit, with terminal escapes removed; where a file diff is shortened it says how much is left and `pixelbots approval text` prints the full text. `pixelbots approval resolve` answers by ask ID, independently of terminal height.

### 16.9 Accepted risks in v1

**Not built yet — #306/#307/#310/#311/#317.** For the activated ADR 72 class, the current interactive/open-network/earned-remote descriptions below are replaced by mandatory confinement, no command secrets/network and separately authorized remote effects. Native containment is not protection against kernel exploitation or a hard hostile-code aggregate CPU/memory-availability boundary. Polling cannot prove perfect descendant termination: uncertain domains stay confined/quarantined and fresh immutable copies protect integrity. Actual unreported provider tokens have no established finite maximum; the displayed allowance tail is not a hard provider cap. Automatic metered accounts stay off absent a separate hard finite cost bound. Material sent to the already authorized model grants no other upload/spending. Git/team updates cannot activate, widen or renew delegation. Sleeping-Mac limitations remain; persisted waits catch up once after wake, not while asleep.

- **Interactive commands run as you, without a sandbox.** Allowing `cargo test` effectively lets that bot run any code it just wrote.
- **A secret given to a command reaches any code that command runs**, including code the bot just wrote, and the sandbox doesn't cut the network (§8.6). Redaction keeps the value out of what the bot reads, not out of what that code sends. Grant bots only test or staging keys you can revoke, never production ones.
- **Auto-merge without a human** once earned and within limits (§9.5). The guards are forged-run checks, never-auto-merged paths, size and daily limits, the 30-minute watch with automatic revert, and the retro.
- **Command output you share with bots is sent to Anthropic** through Claude Code, after redaction.
- **Team permission rules arrive through `git pull`** and apply once committed.
- **Nothing is watched while the Mac sleeps.**

---

## 17. The apps and the command

Deleting a bot uses the Mac app or `pixelbots bot delete <id>` (§5.6). The app's deletion shortcut and confirmation are in [spec-mac.md](spec-mac.md) §7.

### 17.1 Entry points

The Mac app is Pixelbots’ window ([spec-mac.md](spec-mac.md), ADR 69). The iPhone app is specified in [spec-ios.md](spec-ios.md). Both share ForgeKit. `forge` remains the command-line client: `pixelbots --help` lists its commands; without a command it explains how to open the Mac app and lists the commands. `pixelbots dogfood` does the same for the development factory.

The removal's inventory and Onur's answer are in [tui-to-mac.md](tui-to-mac.md). Its prerequisites #296, #297 and #298 have been settled in `dogfood-run`, including the simpler app's design changes.

### 17.2 Navigation

The Mac app follows [the simpler design](design/simple/README.md): the sidebar has the lead, bots and projects. Only Chat has a prompt, addressed to the lead. A project's page shows Now, Done, Next and Files; a bot's page shows Now and its timeline. Settings holds knowledge, services, permissions, memory, routines and usage. The app specs own navigation and controls; the domain rules in this spec apply whichever client is used.

Questions stand above Chat's prompt, one at a time; the lead's sidebar count includes work that needs a look. There is no Mac Waiting page. An ask is the same ask wherever it appears: its identity, not its position, decides what an answer covers. Warnings about untrusted content and unknown outcomes remain visible. A long proposal or command must be readable before you approve it.

`pixelbots card show`, `pixelbots run show`, `pixelbots memory list`, `pixelbots file show`, `pixelbots project list` and the other commands keep their full output, including facts not drawn in the app. `pixelbots watch` prints events as they arrive; there is no searchable event-log page.

### 17.3 Writing and actions

The prompt says who a message starts and where it goes (§6.2). `/` lists the app's commands and `@` offers bots. A bot's text that looks like a command is only text. Stops, answers and changes use the app's controls or the corresponding `forge` commands; there is no shell prompt inside Pixelbots. Run shell commands in Terminal and paste what you want bots to read.

The app specs define keyboard shortcuts, drafts and reading context. No shortcut may approve a different ask because the list changed.

### 17.4 States every screen needs

Every page needs empty, loading, daemon unavailable, connection missing and error states, with a way on where one exists. The app specs define their words and controls.

forged picks a bot's face from its id when it first sees it: an outline and a hue no other bot of the team has while there are twelve or fewer. `bot.toml` doesn't set it (an old `avatar` key is read and ignored). A bot keeps its face when others join or leave. Its outline never says a state; a word does. forged sends `standing` with each run, bot and card; clients choose its presentation, not its meaning. Roll call gives a bot no status (§6.2).

---

## 18. Testing

- **Determinism:** clock, id generation and randomness are injected; core code never reads the system clock.
- **Fake model** with scripted turns (text, tool calls, errors, chunk boundaries), driving a **fake `claude`** that speaks Claude Code's headless protocol and calls Pixelbots’ tools through `forged mcp`, so every scenario takes the path real bots take; a **replay** feeds a stored run back exactly; `pixelbots run replay <run>` exposes it for debugging.
- **Claude Code:** tests with the real CLI are opt-in (`FORGE_LIVE_CLAUDE=1`), because they spend your subscription.
- **Fakes:** an MCP server (stdio and HTTP, crashes, slow calls, OAuth), temporary git repos, GitHub and Sentry over a mock HTTP server. Browser tests drive a headless Chrome against pages the test serves on `localhost`.
- **Scenario tests:** an in-process daemon on a temporary socket, driven through the real client, with snapshots of the event log.
- **Chaos tests:** kill the daemon at random step boundaries; assert no side effect happens twice and every unknown outcome is shown.
- **Permission engine:** table tests from TOML fixtures; property tests and fuzzing for the command parser.
- **Migrations:** database and factory-schema fixtures from every released version are upgraded in CI.
- **Clients:** command-line output tests, including escape-sequence stripping; shared text fixtures consumed by the apps; Swift tests and Mac app live checks.
- **Bot quality:** evals with the real Claude Code run nightly and never block CI. Past incidents become replay tests for heal-incident.

---

## 19. Release plan

Each milestone ends with a test of what "usable" means. Sizes assume 2–3 engineers; only M3 and M4 can overlap. About 35 weeks to 1.0. From M1 the team builds Pixelbots with Pixelbots (§22).

| # | Milestone | Usable when |
|---|---|---|
| **M0** | Daemon and chat (3 wk): forged under launchd, socket and versioning, factory register and validate, bots from Git, streaming OpenAI-compatible adapter with a Keychain key, the factory's chat and bot chats, run journal, suspend, interrupt and resume, config snapshots, event log and subscriptions, `/doctor`, fake provider | You `kill -9` the daemon mid-reply; it restarts, the run shows interrupted, and `r` resumes it. Two app windows stream the same reply. |
| **M1** | Bots that change code safely (5 wk): file tools with the stale-write check, command parser and runner, environment capture, permission engine with all ask scopes and personal and team rules, git safety net and snapshot refs, event subscriptions, run budgets, factory-file trust | developer fixes a failing test in your checkout after one ask for `cargo test`. `cargo test && rm -rf x` is refused. A `bot.toml` edited by a command isn't applied until you confirm. A bot's `reset --hard` can be restored. |
| **M2** | Workspace (4 wk): board, mentions, Waiting, memory with taint, notes, questions, custom channels, Files, proposals | You @qa from a card comment and press Enter. developer's @qa lands in Waiting. qa's skill change shows as a diff and applies only when you accept it. |
| **M3** | MCP, the browser and secrets (4 wk): stdio and HTTP, OAuth with Keychain, trust for new servers and changed tools, permission mapping, per-run instances; `pixelbots browser` with a headless Chrome per run; secrets for bots' commands and the Secrets page | qa screenshots a page at two widths with `pixelbots browser` and reads them, with `pixelbots browser eval` asking. A remote OAuth server survives a daemon restart. qa's `npm test` gets a test key that the run's model, chat and journal know only by name. |
| **M4** | Routines and worktrees (5 wk): routine files and all triggers, guards and breaker, routine host, local trust, worktree manager, Seatbelt for automated commands, waiting asks with notifications, native GitHub | review-on-commit posts once per commit, even after a restart. Closing the lid across a scheduled time gives exactly one catch-up run. A teammate's daemon that isn't the host doesn't fire. |
| **M5** | Workflows and build-feature (4 wk): workflow engine (bot, check and system steps, attempts, gates), plan → Ready → workflow, lead intake, designer gate, PRs from worktrees with your merge | "Customers want CSV export" becomes a spec and 3 cards; Ready produces a PR with tests while your checkout stays untouched. Killing the daemon in step 3 resumes at step 3. |
| **M6** | First launch, setup, templates, retro (3 wk) | On a fresh repo, a new user goes from `forge` to a working team with a glossary in under 20 minutes. `/install <url>` previews everything and lands uncommitted, routines off. A retro proposal opens the right form. |
| **M7** | heal-incident with your merge (3 wk): Sentry error source, incidents, structured records, regression proof, PR with a human merge, wait for deploy, watch, revert as a proposal | In a staging drill, a seeded error produces INC-n and a PR whose new test fails on the base and passes on the head. After you merge, an injected error spike produces a revert proposal within 5 minutes. |
| **M8** | Earned autonomy (2 wk): auto-merge with every §9.5 rule, auto-revert once per incident, power assertion during watch, caps and kill switch | The drill auto-merges a qualifying fix, sends a fix that touches a migration to you, and auto-reverts a bad deploy exactly once, fully audited. |
| **GA** | Hardening (3 wk): migration and chaos tests, signed and notarized release (unsigned builds trigger Keychain prompts that block a background daemon), docs | All acceptance criteria pass; every M-build database upgrades cleanly. |

---

## 20. Acceptance criteria for 1.0

1. A user installs Pixelbots, runs `forge`, and forged starts under launchd and survives a reboot.
2. After the first launch the lead reads the repo with your consent and proposes bots, and those you say yes to can work at once.
3. Bot definitions load from the factory repo and are validated; invalid files are reported, not half-applied.
4. A message that names no bot is answered by the lead; `@bot` typed by you starts a run after Enter.
5. Every run records exactly one authorization (§7.5). No run starts from bot-written or external text without your approval, except as a workflow step or an answer-only question.
6. Permission asks appear at the moment of need with all five answers; personal and team grants behave as specified; `never` always wins.
7. The command runner refuses unparsable or unpermitted parts of chained commands.
8. No bot can change the factory repo except through a proposal you accept.
9. A daemon crash mid-run never repeats a side effect; unknown outcomes are shown.
10. Memories, notes, questions and skill proposals work as specified, with taint marks.
11. MCP servers connect (stdio and OAuth), set up once and shared by the bots allowed to use them, and their tools are gated by permissions. Bots browse with `pixelbots browser`, each run in a browser of its own.
12. Routines fire once per event on the routine host only, catch up once after sleep, and trip their breaker after 5 failures.
13. build-feature turns a request into a spec, cards and a reviewed PR in a worktree.
14. heal-incident turns a Sentry issue into a PR with a proven regression test; auto-merge happens only under every §9.5 rule; a regression after deploy is reverted once.
15. retro-bot posts a retro after Done or a finished workflow; accepting a proposal opens the matching form.
16. Runtime data never lands in the factory repo; a second person can clone the factory and run the same bots. A secret's value never reaches a bot's model context, chat, memory or log; only the commands granted it get it.
17. Every screen works at 80×24, honors `NO_COLOR`, and shows the keys valid for its focus.
18. The Pixelbots repo is a project of the `forge-dev` factory; at least one Pixelbots feature has shipped through build-feature, and no change to the protected paths (§22.2) was ever auto-merged.

---

## 21. Open decisions and later work

**Confirmed:** forged runs under launchd and starts at login, so schedules and self-healing work after a reboot.

**Kept as you decided:** routine files apply on `git pull` like other team changes; lead's cards start as soon as it creates them.

**Waiting for your decision** (the spec uses these defaults until you choose; each came from the architecture and research reviews):
1. **Auto-merge is earned and limited** (§9.5): first 3 workflow PRs merged by you, at most 5 files and 200 lines, no factory files, CI, migrations or lock files, one per day. The alternative is your original decision: merge whenever all checks pass.
2. **Automated commands run in the macOS sandbox** (writes only to the worktree; network allowed). Interactive runs are not sandboxed. The alternative: no sandbox anywhere.
3. **ops only reports.** Merges and reverts are forged's system steps, checked by forged. The alternative: the ops bot merges and reverts.

**Later:** mail and Datadog (1.1); argument-level MCP rules (1.1); the shared always-on daemon, cross-person approvals and a shared board (2.0); Linux; parallel workflow steps; a template registry; vector search for memory.

**Accepted future ADR 72 delivery — not built yet.** Keep all new authority inactive; each #306–#326 activation needs Onur's yes, and each boundary-changing PR needs refusal proofs, independent review and his yes before main. #300 precedes #306. One PR/card; serialize shared backend edits and split excess rather than broaden silently.

| Stage | Cards and reuse | What it does not depend on yet |
|---|---|---|
| Copy commands stop asking | #306 edge → #307 no-network/proven reads → #308 toolchain proof → existing #6 authorization | new ledger/orchestration/team/waits/arrival; simulators remain reserved |
| Current runs continue | #310 durable ledger and both-provider conformance; narrow #311 activation/run policy/stop-pause | broad peer control, bootstrap, history or goal queue |
| Scoped teammates start | #309 provenance/questions; #311 scope; #312 structured starts; approved starter team and existing picker | automatic arrival or profile assembly |
| Later durable work | #324 waits → #326 jobs; #313 incorporates #314 supervision/recovery/routine proposals | new event bus, model polling or a second operator |
| Later completion/bootstrap | #316 evidence → #317 existing arrival/revert; #315 fixed profiles; #318 only ADR 67 point 16 | memory rebuild, lifetime-goal machinery |
| Apps and final proof | #319/#320 separately designed app work; #321/#322 consolidated QA/review; #323 separately approved real-model trial | terminal screens; consolidated review replacing per-PR gates |

Fake models/commands/clocks until a separate exact live-trial yes. First non-Swift/Rust dummy may use an explicitly approved starter team without auto-Done. Final lead-only rehearsal needs later bootstrap and exercises event/deadline/restart/Stop/project pause/background job/wait and a routine inactive until yes. Record interventions as cards. Rich 180-day records, cross-factory moves and exhaustive crash-recovery convenience are later; minimum stop/unknown/restart/limit safety is never deferred. Never touch installed data, login item or Keychain, and no push/publication.

---

## 22. Building Pixelbots with Pixelbots

Pixelbots is developed with Pixelbots as soon as it can carry the work. Using it on itself every day is the main test of the product.

### 22.1 Two Forges

- **The Pixelbots you run is always an installed, signed release.** Bots never work on the binary or configuration that runs them. They work on the Pixelbots source repo like any other project, in worktrees.
- **Both in one repository.** `pixelbots dogfood`, from any folder of your clone, opens the Pixelbots that develops Pixelbots. It's all in `.dogfood/` at the top of the clone, which Git ignores: `forge/`, a worktree on the branch `dogfood-run` where its bots' finished cards come in; `home/`, its data; `bin/`, the build that runs; `target/`, what was compiled for it. The first time, it makes them. It never reads or changes your own Pixelbots, its data or its login item, and your checkout and its branch stay as you left them. `pixelbots dogfood install` builds what came in (`--back` returns to the build before), and opening it asks whether to, when there's something new. Any other command is run in that Pixelbots: `pixelbots dogfood approval list`.
- **Upgrades are yours.** A merge produces a build; you decide when to switch to it (`forge upgrade`). The previous release stays installed (`forge rollback`), so a broken build never leaves you without the tool you'd use to fix it. The daemon never upgrades itself from its own merges.
- **A factory of its own.** The Pixelbots source repo is the project of a separate factory, `forge-dev`, whose bots, skills and routines are kept apart from the built-in `starter` template that ships to users. It lives in the repo's `forge/` folder; its skills are also linked from `.claude/skills`, so people using other coding agents follow the same rules as the bots.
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

- **From M1:** bots make small fixes and add tests in your checkout of the Pixelbots repo.
- **From M5:** build-feature takes Pixelbots cards end to end. From here, Pixelbots builds Pixelbots.
- **From M7:** ops watches Pixelbots’ own crash reports and daemon logs, and heal-incident runs on Pixelbots with your merge.
- Every run Pixelbots does on itself can be saved as a replay test (§18), and retro-bot's proposals feed the Rust skills.

### 22.4 Cost

Rust builds are slow. qa uses incremental builds per worktree with a shared compiler cache and runs the full suite only before a merge. Model spend on Pixelbots itself is budgeted like any factory (`daily_tokens`).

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
- `deletes_unfinished(id PK, erased, copies, folders)`: a deleted project of which something may still be on disk, without its name; `erased` once the database is rewritten; `copies` are the names of the older copies that are still to go, known from then on; `folders` are its runs' and cards' folders in Pixelbots’ own (§4.4)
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
