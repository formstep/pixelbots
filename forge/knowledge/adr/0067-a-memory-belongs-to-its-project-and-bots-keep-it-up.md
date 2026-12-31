# 67. A memory belongs to its project, and bots keep their memories up themselves

Date: 2026-12-30 · Status: accepted by Onur on 2026-12-30 (card #265). What it's for is in his words below. Cards
#279 to #283 build it. Changes ADR 52 (points 2 and 3, where they say that memory is
shared by all projects), the last line of ADR 55, and ADR 63's row for a bot's memory.

The drawing, the new text for the spec and the order of building are in
[docs/design/memory.md](../../../docs/design/memory.md).

## Context

Onur, 2026-12-30: bots should get better over time and not make the same mistake twice, with no work for him in it.
He wants memory by project, general memory beside it, all of it kept up by the bots, a page that shows everything and
changes nothing, and a bot that can say why it believes something. Knowledge stays above memory.

Today a bot has one memory in every project. A run is given up to 8 that share words with its request. A bot can
only add: it can't change or drop one, and at 500 it's refused until Onur prunes. A deleted memory is hidden and
its text is kept for good. A run given one memory that's marked `!` is marked too, so one web page marks many runs
after it.

## Decision

### Whose a memory is

1. **A memory is its project's,** the one of the run that saved it. No tool takes a project's name.
2. **A general memory is for every project.** A bot saves one at once only when you told it so: in a run that your
   own typed message started (the check `ready_card` uses) and that has read nothing from outside. In any other run
   it saves for the project.
3. **A bot makes its own memories general by itself,** not the lead. The lead doesn't see other bots' memories, and
   a run of its own for each would cost what point 3 of the card rules out. It takes both of these, and Forge checks:
   - the bot has said that a memory in one project and one in another say the same;
   - neither is marked, and their scores average 0.8 or more.
4. **Memories stay private to their bot.** What every bot should know is knowledge.

### What a run is given

5. **Its project's memories first, up to 8, then general ones, up to 4.** In each: those that share words with the
   request, the highest score first, then the highest scores of the rest while there's room. All together at most
   6,000 characters, as today, of which 1,500 are kept for the general ones.
6. **A marked memory is told by its number, never its words,** as a project's marked file is (ADR 55): up to 4 that
   share words with the request. The run isn't marked by that. It is once it reads one.
7. **A bot can look up all of its memories,** in every project, by words or by number. That's how it finds the one
   you mean, and how it answers "why do you believe that?".

### How a memory changes

8. **A bot saves, replaces and drops its own memories,** in any run that does work. A roll call and an answer to
   another bot only read them. What holds elsewhere needs your word, in a run that may save a general one (point 2):
   only there does a bot replace a general memory or another project's, or drop an unmarked one of either. Otherwise
   a card in one project could undo what holds in another, or what you said. Any other run saves its own beside it
   and says in its reply which one is wrong. (Dropping added on Onur's word on 2026-12-30, card #280.)
9. **Each has a reason,** a line in the bot's words of what it was learned from. Forge adds the run and the card
   itself.
10. **One that takes another's place is a new memory** with a link to the old. In one project the newer wins. A
    project's memory never replaces a general one: both stand, and the project's comes first there.
11. **Forge points out what's alike.** When a bot saves one that shares at least half its words with others of its
    own, nothing is saved yet. The bot is shown up to 3 and says: it replaces this one, it says the same, or it's
    new. No model compares them.
12. **When you ask in the chat, the bot does it in that run,** and says what it changed. `@developer forget that
    the tests need Postgres` is enough.
13. **What's gone stays readable for 30 days,** with why, and then its text goes for good.

### The score

14. **In hundredths, from 0.30 to 0.90.** Under 0.30 a memory is dropped.

    | What happens | Score |
    |---|---|
    | A bot saves what it learned | starts at 0.50 |
    | You told it, in the sense of point 2 | starts at 0.70 |
    | It's marked | starts at 0.40 |
    | The bot says at the end of its work that it held, or says the same again | + 0.10, once for each card |
    | The bot says that it was wrong here | − 0.20; a general one stops at 0.30 |
    | A week in which its bot worked in its project, in a run that isn't marked, and it neither fitted a request nor held | − 0.02 |
    | You say it's wrong | replaced or dropped at once |

    A project that rests loses nothing. A general memory's weeks are those in which its bot worked at all.

    A bot's "wrong" alone never drops a general memory, as point 8 says of dropping one: from 0.30 only the weekly
    loss takes it under. A marked run's work doesn't count towards the weekly loss: it can't say that an unmarked
    memory held, so its silence proves nothing. Where every run is marked, no memory loses by the week.
    (Both on Onur's word on 2026-12-31, card #282.)
15. **Being given isn't proof.** What Forge counts today (`use_count`, `last_used_at`) only stops the weekly loss.
    It counts a memory that shared words with the request, not one that filled up the room.
16. **No extra run and no model call.** Each run that's given memories is told to say, before its last message,
    which held and which were wrong. If fewer than half of them do so after two weeks, Forge asks in one more turn
    of the same run.
17. **At 500 the lowest score makes room.** Nobody prunes.

### What came from outside

18. A memory saved in a run that had read untrusted content is marked, and stays so through every change:
    - one that replaces a marked one is marked, whichever run saves it;
    - a marked one never becomes general, by itself or by you;
    - a marked run can't replace, drop or score an unmarked memory. It saves its own beside it;
    - a marked one never pushes out an unmarked one when there are 500: without a marked one to go, it's refused.
19. A run that has read nothing from outside may drop a marked memory by its number, without reading it, whichever
    project it's of.
20. The way out of a mark is your own words: tell the bot, in a run that has read nothing from outside, and it saves
    what you said as a new memory.

### Knowledge

21. **Bots only propose changes to knowledge,** as today. No score turns a memory into a rule.
22. **Every run can look up** the glossary, decisions, specs, all the factory's skills and every bot's instructions,
    read-only. Another bot's memories aren't among them. Documents and skills are read as they are on disk now,
    uncommitted edits included, whoever made them, and reading them doesn't mark the run. A bot's instructions are
    read as Forge loaded them, once you trusted them.

### What's there today

23. A memory that names a project stays that project's. One that you wrote becomes general, at 0.70.
24. One from before Forge kept the project is `project not known`: Forge doesn't guess. It's given in any project as
    a general one is, but only if it fits. The first run in which it holds makes it that project's. The rest lose
    their score and go.
25. `forge memory add`, `edit` and `delete` go, with the keys on the page. `list` and `search` stay.

### When a project goes

26. **Card #266 deletes a project,** which nothing does today. As Onur decided there, it goes at once and nothing of it
    is kept. Its memories go in the same transaction, those already gone among them. General memories stay.

## Not taken

- **ECC's observer:** it watches every tool call and has a second model go through them.
- **Only the lead makes a memory general,** as suggested on the call: see point 3.
- **Old memories to the main project:** simple, and wrong for those that were about something else.
- **The score on the page.** You can't do anything with it there. `forge memory list` has it.
- **A key that takes a mark off** (proposed in PROGRESS.md for memories). With point 6 a mark costs little.

## Consequences

- A mistake made in one project can happen once more in another. With the numbers in point 14, two memories a bot
  learned by itself become general after four more cards in which one of them held. What you say is for every
  project is general at once.
- Memory gets better only as far as bots say honestly what held. The numbers in point 14 are a first guess, kept in
  one place in the code.
- A project whose work is reading the web has mostly marked memories, so its runs look them up instead of being
  given them.
- Memories you deleted more than 30 days ago lose their text for good when this is installed.
- The operator's `vouch.py` calls `forge memory add` and `delete`. It stops working, and isn't needed for memories.
- Points 6, 18 and 19 decide what limits bots, so their cards need Onur's yes before they're merged, and each line
  of 18 is a test.
