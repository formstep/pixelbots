# Bots' memory

Accepted by Onur on 2026-12-30 (card #265). Cards #279 to #283 build it, and each changes its part of
`docs/spec.md`. What's decided and why is in
[ADR 67](../../forge/knowledge/adr/0067-a-memory-belongs-to-its-project-and-bots-keep-it-up.md). This has the page,
the new text for the spec and the order of building.

## The page

A bot's `memory`, read-only. The groups, the last one and the missing score are as designer advised for this card.

80×24, a memory lit
```
   developer    work  › memory                                 ◆ 3 waiting ^o
────────────────────────────────────────────────────────────────────────────────
   every project
 › Read parts of files with read_file, never with sed.
   Say which tests you ran, and with which command.                     yours

   shop
   The import's tests need Postgres up: start it first.
   ! The bank's CSV has two header rows.

   checkout
   Test cards go to the sandbox, which answers 503 at times.

   gone lately
   Use npm for the shop's scripts.                       replaced · yesterday

   learned on #84: each sed stopped you until you allowed it
   tools, read-file · last used 11:17


────────────────────────────────────────────────────────────────────────────────
 ❯ Write to developer in the factory's chat · @ another bot
────────────────────────────────────────────────────────────────────────────────
   ↑/↓ memory   ⏎ open #84   tab write   esc back               ● Pixelbots is on
```
60×20, one that's gone lit
```
   developer    work  › memory             ◆ 3 waiting ^o
────────────────────────────────────────────────────────────
   ↑ 4 more
   checkout
   Test cards go to the sandbox, which answers 503 at t…

   gone lately
 › Use npm for the shop's scripts.   replaced · yesterday
   Orders export in one go.              dropped · dec 12

   now: Use pnpm for the shop's scripts.
   replaced on #88: the lockfile is pnpm's now
   from shop · learned on #72: the lockfile was npm's
   npm · last used dec 12 09:40


────────────────────────────────────────────────────────────
 ❯ Write to developer in the factory's chat
────────────────────────────────────────────────────────────
   ↑/↓ memory   ⏎ open #72   tab write   esc back    ● on
```

- **Groups, in this order:** `every project`; the projects, as in the sidebar; `project not known`; `gone lately`.
  Only those that hold something. Headings and blank rows as in knowledge. In a group the newest is first, so the line
  `newest first` goes.
- **Under the list,** at every width: the text where its row cut it, what `!` means, then why the bot believes it,
  then its tags and when it was last used.
- **Why:** `learned on #84` is Pixelbots’ and what follows the colon is the bot's. Without a card it's `learned in shop's
  chat`. A memory from before reasons were kept has only the card, if its run had one.
- **`⏎` or a click on the number** opens that card. Without one the footer doesn't name the key.
- **`yours`** stands at the right of what Onur once wrote or edited. On a gone row it moves under the list.
- **Gone rows** are `muted`, and lit like any row. Under one stand what took its place, why it went and its project.
  One that lost its score says `dropped: not needed for a while`, one that made room `dropped: made room`, and one
  kept by an earlier bot with this one's id `dropped: an earlier bot's`, in Pixelbots’ words.
- **A marked one** keeps its `!` and the explanation under it, also once it's gone.
- **What goes:** the keys that write, edit, delete and sort by least used.
- **Empty:** `developer saves what it learns as it works.` Loading and a failed read stay as they are.

## The bots' tools

| Tool | What it takes | What it does |
|---|---|---|
| `save_memory` | the text, tags, why; `every_project`; `replaces` or `same_as` a number, or `new` | Saves one. If others are alike and none of the last three is given, it saves nothing and shows them |
| `drop_memory` | a number, why | Drops one. An unmarked one that's general or of another project only when you told the bot |
| `find_memories` | words, or a number | Reads the bot's own, in every project. A marked one is only named, unless asked for by its number |
| `judge_memories` | the numbers that held, the numbers that were wrong | Moves their scores |
| `read_knowledge` | nothing, or a name from its list | Lists or reads the glossary, decisions, specs, skills and bots' instructions |

`save_memory` tells a bot what to save: when it applies, what to do, one thing. And when: you corrected it, a review
found something, or something failed and it found out why.

## The new text for the spec

### 5.3 Memory

> A bot saves short notes for its later runs, freely. They stay on your Mac, are private to the bot and never hold a
> secret. You see all of them on the bot's page, in `memory`, and change none by hand: tell the bot in the factory's
> chat, and it replaces or drops the memory in that run.
>
> **Whose it is.** A memory is of the project its run was in, and goes when that project is deleted. A general one is
> for every project. A bot saves a general one only in a run that your own typed message started and that has read
> nothing from outside. Otherwise one becomes general by itself: when the bot has said that two memories, each from
> another project, say the same, neither is marked, and their scores average 0.8 or more. One from before Pixelbots kept
> the project says `project not known`, until it holds in a run, which makes it that project's.
>
> **What a run is given:** up to 8 of its project, then up to 4 general ones, at most 6,000 characters, of which 1,500
> are kept for the general ones. In each, those that share words with the request come first, by score, then the
> highest scores of the rest. They're fenced as data, each with its number and its project. A marked one is told by
> its number alone. With `find_memories` a bot looks up any of its own.
>
> **Why.** Each memory has a line from the bot on what it was learned from. Pixelbots adds the run and its card. One that
> replaces another is a new memory with a link to the old. What was replaced or dropped can be read for 30 days, with
> why, and is then deleted.
>
> **The score** goes from 0.3 to 0.9. A memory starts at 0.5, at 0.7 if you told the bot, at 0.4 if it's marked. It
> gains 0.1 when its bot says that it held, once for each card, and loses 0.2 when its bot says that it was wrong,
> which takes a general one no lower than 0.3. It loses 0.02 in a week in which its bot worked in that project, in a
> run that isn't marked, and it neither fitted a request nor held. Under 0.3 it's dropped. A bot keeps at most 500, and the lowest score makes room. A bot is asked at the end of its run, in
> the same run.
>
> **Marked `!`** is one saved after its run read untrusted content (§16.1). The mark stays through every change. A
> marked memory never becomes general and never replaces, drops, scores or pushes out an unmarked one. Reading one
> marks the run, and being told its number doesn't. A run that has read nothing from outside may drop one by its number.
>
> A roll call and an answer to another bot read memories and change none.

### 5.4 Getting better over time

The first point becomes two, and the rest stays:

> - **Memories:** each bot keeps its own up, without asking you (§5.3): what you corrected, what a review found, what
>   failed and why.
> - **Knowledge stands above them.** It's the rules and facts for every bot, in Git, and a bot only proposes a change
>   to it. A memory is something to weigh and never a rule, whatever its score. With `read_knowledge` every run looks up
>   the glossary, the decisions, the specs, the factory's skills and any bot's instructions. Another bot's memories
>   it can't read.

### Elsewhere

These change with the card that builds each: §3 (Memory, Knowledge), §5.2, §15.2 (the 500, and the 30 days), §16.1
(a marked memory by its number), §17.1 (`pixelbots memory list`), §17.2 (`memory` on a bot's page), Appendix A, the
glossary's Memory, and the guide's `bots.md`.

## Building it

Each step works without the next. The first three are what Onur asked for first: memory by project, and a page that
shows it all and changes nothing. The page is third, as its keys can only go once a bot can do the same (ADR 38).

The cards are #279 to #283, in this order.

1. **A memory belongs to its project.** Points 1, 2, 4, 5, 23 and 24 of the ADR. Until there's a score, the best match
   comes first, then the newest, and one with `project not known` stays so.
2. **Bots replace, drop and look up their memories.** Points 6 to 13, and 18 to 20. A marked memory is told by its number
   from here on, as a bot can then read it.
3. **The page only shows.** The drawing above, and point 25.
4. **The score.** Points 3 and 14 to 17. Until then the least used one makes room at 500, from step 2 on.
5. **Every run can look up knowledge.** Points 21 and 22. Today no run is given the glossary, the decisions or the
   specs, although §5.2 says so and nearly every bot here lists them: the key is checked and then read by nothing.

Deleting a project is card #266. Point 26 says what it does with the memories.
