# 35. A piece of work gets a channel, and one bot works on several cards at once

Date: 2026-12-21 · Status: points 1 to 6 are replaced by ADR 46 (Onur, 2026-12-25);
7 to 10 stand. Accepted for 0.x on 2026-12-22, with `candidate/0.1`

## Context

Onur asked for two things on 2026-12-21:

- Talking with lead about a project, he wants to let lead make a channel for it, as a team does in
  Slack. The bots post how it's going there, with the cards they worked on and are working on, and
  their discussions can be read there. He wants to stay in the loop "without getting too much
  information", to ask in the channel directly, and to have several projects going at once.
- Bots should be able to "replicate themselves", so several developers work at once with the same
  memory, with Forge directing them and none of it showing, "so it does not get too complex".

A **project** in Forge is a codebase (spec §3). What he means is smaller, such as "CSV export", and
there can be several in one codebase. This ADR calls it a **piece of work**.

What holds today:

- Only you can make a channel (§6.1). `channels.toml` decides which bots read a channel, so its
  changes wait for your trust (§8.6).
- A card started from the board talks in its bot's own chat, as Onur decided on 2026-12-16.
- A message without a mention starts nothing (§6.1, his decision of 2026-12-15).
- **A bot can already work in several runs at once.** Nothing limits a bot to one: the limits are 4
  runs a factory and 6 a Mac, and its memories belong to the bot, not to a run. What makes it unsafe is
  that a card's run works in your own checkout, where two developers would change the same files.
  Only a workflow's run has a worktree and a branch of its own (§7.1, M5).

## Decision

### A channel for a piece of work

1. **Lead proposes it and you open it with one key.** You ask lead for something bigger than a card.
   Lead's proposal shows the channel's name, its goal in a sentence, its bots and its first cards. `y`
   makes the channel and the cards. It's an ask like any other, so a bot can't open channels by
   itself.
2. **A card may belong to a channel.** Its runs then talk in that channel instead of the bot's chat.
   Cards without one stay as they are.
3. **Its progress stands at the top**, drawn from the board and never from a bot's words:
   `3 of 7 done · 2 in progress · 1 waits for you`. A key lists the cards.
4. **Two kinds of updates, and nothing else unasked:**
   - *Forge's*, one muted line for what happened: `#80 done · developer`, `#82 failed`. They cost no
     tokens and can't be wrong.
   - *Lead's*, a few lines when a milestone is reached, the plan changes or something is stuck, and at
     most one a day otherwise: what's done, what's next, what it needs from you.
5. **Bots' discussions are there, folded.** One bot asking another shows as one line, `developer asked
   domain-expert what an order is · 3 replies`, and opens in place.
6. **It ends.** When its cards are done, lead writes what came out of it, the retro runs, and the
   channel leaves the sidebar. It stays readable and searchable.

### One bot on several cards

7. **A card's run that changes code gets its own worktree and branch**, as a workflow's does. Several
   cards of one bot then run at once without touching each other or your checkout.
8. **You see one bot.** The sidebar says `developer · working on #80 and #82`. There's no
   "developer 2" to name, set up or give permissions to. In a channel, a message's head names its card
   (`developer · #80`), or two at once would read as one bot contradicting itself.
9. **Memory is the bot's**, as it is now. What one run saves reaches the runs that start after it; one
   already going gets it as a note.
10. **Forge decides what runs together.** `runs_at_once` in `bot.toml`, 2 unless you change it. Cards
    that wait for each other stay in order, and branches are merged one at a time, with the tests run
    again on what's merged.

## Consequences

- Spec §6.1, §7.1, §7.5, §9.3, §10.1 and §17.2 change. Card channels, lead's proposal and worktrees for
  cards change `forge-proto` and what bots may do (§22.2), so those parts wait for Onur's review.
- More runs at once ask you more often. On 2026-12-21 two bots at work asked about 50 times, nearly
  all to read a file or search with a command. Rules for reading have to come first, or you become
  what everything waits for.
- Two runs at once use up the Claude limit about twice as fast. They finish sooner, not cheaper.
- `docs/PROGRESS.md` lists worktrees as built for workflows on `draft/m5`, so 7 builds on that.

## Order

1. A card's channel, the progress line and Forge's updates. No bot may do anything new.
2. Lead's proposal of a channel, and lead's updates.
3. A worktree for each card, then several cards at once.
4. Folded discussions, and ending a channel.

## To settle

1. Does lead open the channel by itself, or ask first? *Recommended:* it asks; you can later say
   "always", as with any permission.
2. Does a message without `@` in such a channel go to lead? Elsewhere it starts nothing.
   *Recommended:* yes, there only, since asking directly is what the channel is for.
3. Is lead's update at milestones, and at most one a day otherwise, the right amount?
   *Recommended:* start there.
