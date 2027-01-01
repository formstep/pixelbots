# A roll call while it goes on

Status: designer's sketch for card #105 (run #179, 2026-12-24). Nothing here is built. The spec
sentences at the end are proposed and wait for Onur's word.

While bots read for your `@all`, the chat has one muted line that counts those that haven't finished. No bot is named until it has said something.

Since card #123 the row `# all   every bot is in it` is gone: the messages start on the first row.

The drawings are what the TUI's tests print. The `│` beside the sidebar is only space in color.

## 1. Just sent: four read, five are queued

80×24:

```
   forge   chat  board  files  factory  settings    ◆ 0 waiting   acme / shop
───────────━━━━─────────────────────────────────────────────────────────────────
   ◆ waiting              │   # all   every bot is in it
                          │
   channels               │   ▌ you 14:02
   # all                  │   ▌ @all anything new?
                          │
   bots                   │     9 bots haven't finished reading
    ✹  lead               │
    ✢  developer          │
    ❋  qa                 │
    ✽  reviewer           │
    ✺  designer           │
    ✻  domain-expert      │
    ✷  ios-designer       │
    ✶  ios-developer      │
    ❉  retro-bot          │
                          │
                          │
                          │
────────────────────────────────────────────────────────────────────────────────
   Ask for something · @ a bot · / commands · ! shell
────────────────────────────────────────────────────────────────────────────────
   ⏎ send   esc screens, channels   ^c stop reading             ● Pixelbots is on
```

120×40 has the same chat rows, placed as in state 2.

## 2. Halfway: two answered, one couldn't, six are left

80×24:

```
   forge   chat  board  files  factory  settings    ◆ 0 waiting   acme / shop
───────────━━━━─────────────────────────────────────────────────────────────────
   ◆ waiting              │   # all   every bot is in it
                          │
   channels               │   ▌ you 14:02
   # all                  │   ▌ @all anything new?
                          │
   bots                   │   ❋ qa 14:03
    ✹  lead               │   │ The export test fails on main since 13:40:
    ✢  developer          │   │ the file has no header row. It's #58.
    ❋  qa                 │     · 5 reads
    ✽  reviewer           │
    ✺  designer           │   ✺ designer 14:03
    ✻  domain-expert      │   │ The settings sketch is ready to read on #61.
    ✷  ios-designer       │     · 3 reads
    ✶  ios-developer      │
    ❉  retro-bot          │     6 bots haven't finished reading
                          │
                          │
                          │
────────────────────────────────────────────────────────────────────────────────
   Ask for something · @ a bot · / commands · ! shell
────────────────────────────────────────────────────────────────────────────────
   ⏎ send   esc screens, channels   ^c stop reading             ● Pixelbots is on
```

120×40:

```
   forge   chat  board  files  factory  settings                                            ◆ 0 waiting   acme / shop
───────────━━━━─────────────────────────────────────────────────────────────────────────────────────────────────────────
                              │
   ◆ waiting                  │   # all   every bot is in it
                              │
   channels                   │   ▌ you 14:02
   # all                      │   ▌ @all anything new?
                              │
   bots                       │   ❋ qa 14:03
    ✹  lead                   │   │ The export test fails on main since 13:40: the file has no header row. It's #58.
    ✢  developer              │     · 5 reads
    ❋  qa                     │
    ✽  reviewer               │   ✺ designer 14:03
    ✺  designer               │   │ The settings sketch is ready to read on #61.
    ✻  domain-expert          │     · 3 reads
    ✷  ios-designer           │
    ✶  ios-developer          │     6 bots haven't finished reading
    ❉  retro-bot              │
                              │
                              │
                              │
                              │
                              │
                              │
                              │
                              │
                              │
                              │
                              │
                              │
                              │
                              │
                              │
                              │
────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────

   Ask for something · @ a bot · / commands · ! shell

────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────
   ⏎ send   esc screens, channels   ^c stop reading   ↑ your last message   ⇧tab hide                   ● Pixelbots is on
```

## 3. Over

The sidebar and the prompt stay as in state 2. `^c` leaves the footer.

**Nobody had anything to add.** Pixelbots’ notice takes the line's own row, so nothing moves:

```
   channels               │   ▌ you 14:02
   # all                  │   ▌ @all anything new?
                          │
   bots                   │     forge 14:05 · Nobody had anything to add.
```

```
   ⏎ send   esc screens, channels   ↑ your last message         ● Pixelbots is on
```

**Two answered, one couldn't,** 80×24:

```
    ✺  designer           │   ✺ designer 14:03
    ✻  domain-expert      │   │ The settings sketch is ready to read on #61.
    ✷  ios-designer       │     · 3 reads
    ✶  ios-developer      │
    ❉  retro-bot          │     forge 14:05 · retro-bot couldn't answer:
                          │       run #209 says why.
```

At 120×40 each notice is one row, and the footer is:

```
   ⏎ send   esc screens, channels   ↑ your last message   ⇧tab hide                                     ● Pixelbots is on
```

**Two answered and none failed:** the line and its blank row go, and nothing takes their place.

## 4. A bot named beside `@all`

developer has an ordinary run, drawn as today. The line stands after it.

80×24:

```
   forge   chat  board  files  factory  settings    ◆ 0 waiting   acme / shop
───────────━━━━─────────────────────────────────────────────────────────────────
   ◆ waiting              │   # all   every bot is in it
                          │
   channels               │   ▌ you 14:02
   # all                  │   ▌ @all @developer fix the export test
                          │
   bots                   │   ✶ developer
    ✹  lead               │
   ·✶· developer worki…   │     8 bots haven't finished reading
    ❋  qa                 │
    ✽  reviewer           │
    ✺  designer           │
    ✻  domain-expert      │
    ✷  ios-designer       │
    ✶  ios-developer      │
    ❉  retro-bot          │
                          │
                          │
                          │
────────────────────────────────────────────────────────────────────────────────
   Ask for something · @ a bot · / commands · ! shell
────────────────────────────────────────────────────────────────────────────────
   ⏎ send   esc screens, channels   ^c stop run                 ● Pixelbots is on
```

120×40, where the sidebar has room for developer's second line. The rows below are blank to the prompt:

```
   channels                   │   ▌ you 14:02
   # all                      │   ▌ @all @developer fix the export test
                              │
   bots                       │   ✶ developer
    ✹  lead                   │
   ·✶· developer              │     8 bots haven't finished reading
       working                │
    ❋  qa                     │
```

## 5. Without color

Every word is in the same cell. The sidebar's edge is a real line, joined to the rules, and the open channel's row is reversed. The line is told apart by what it lacks: no `▌` (yours), no `│` (a bot's), and no `forge 14:05 ·` (a notice that's kept).

```
   forge   chat  board  files  factory  settings    ◆ 0 waiting   acme / shop
───────────━━━━───────────┬─────────────────────────────────────────────────────
   ◆ waiting              │   # all   every bot is in it
                          │
   channels               │   ▌ you 14:02
   # all                  │   ▌ @all anything new?
                          │
   bots                   │     9 bots haven't finished reading
    ✹  lead               │
    ✢  developer          │
    ❋  qa                 │
    ✽  reviewer           │
    ✺  designer           │
    ✻  domain-expert      │
    ✷  ios-designer       │
    ✶  ios-developer      │
    ❉  retro-bot          │
                          │
                          │
                          │
──────────────────────────┴─────────────────────────────────────────────────────
   Ask for something · @ a bot · / commands · ! shell
────────────────────────────────────────────────────────────────────────────────
   ⏎ send   esc screens, channels   ^c stop reading             ● Pixelbots is on
```

## The rules

**The line**
- **Words:** `9 bots haven't finished reading`, and for the last one `1 bot hasn't finished reading`. That's true of a queued bot too; `9 bots are reading` wouldn't be.
- **No name, even for the last bot:** it may finish and say nothing.
- **What it counts:** the different bots with a queued or running roll call run in this channel. Two roll calls at once share one line.
- **Place:** last in the chat, after any reply being written and any bot at work. One blank row stands above it. It starts on the text's edge, 2 cells after the marks' column.
- **Style:** `muted`. No spark, spinner, time or glyph; the falling count shows that it goes on.
- **Width:** 31 cells, and a chat pane has at least 36 for text, so it never wraps.
- **Details on:** the same line. The factory page has each run.

**`^c`**
- With only the roll call going, it stops all of it, queued bots included. The footer says `^c stop reading`.
- With an ordinary run going here too, it stops that one first, as today: `^c stop run`. Once that has ended, the footer says `^c stop reading`.
- After a stop the line goes and the answers stay. Pixelbots adds nothing, unless a bot had already failed.
- `/cancel` still stops a single run.

**Sidebar:** it says nothing of a roll call. Nine `working` would repeat the line and seem to type. In a tall terminal each would also add a row, so the list would jump. A bot's other work still shows.

**Footer:** it leaves out the count of working bots while the chat's line is in view. In another channel, or with the line scrolled away, it counts them as now: `● Pixelbots is on · 4 bots working`.

**Other states**
- **60×20:** no sidebar, the same line. The footer is `⏎ send   esc screens, channels   ^c stop reading` and `● on`, which fits exactly.
- **Long chat:** at the newest message the line is always in view, and older rows scroll out above it.
- **A bot couldn't answer:** the count falls, and Pixelbots’ one notice at the end names it.
- **Pixelbots stopped:** the line stays, and the footer says `× Pixelbots stopped`.

**Left out**
- `2 have answered`: the answers are right above.
- `4 reading · 5 queued`: that's machinery.
- The line right under your message: answers would push it out of view.

## What the build does, and which sentences change

In the chat, runs with mode `roll_call` lose their blocks and get the one line, and `^c` and its hint follow the rules above. In forged, `bot.list` takes a bot's status and run from its newest open run that isn't a roll call; the protocol stays as it is. Two things in the TUI depend on that status and need care: the footer's count takes a quiet sidebar row as "not working", and the screen only animates while a bot's status is `working`. `a_roll_call_as_drawn` prints the five states at 60×20, 80×24 and 120×40, with color and without.

**DESIGN.md**
- **Components, new after "Message":** "**Roll call's line:** while bots read for your `@all`, one muted line stands last in the chat, on the text's edge: `9 bots haven't finished reading`. It names no bot, not even the last, and has no spark and no time. It goes when the last has finished."
- **Footer:** "without the count where the page shows the line of each bot that works" becomes "without the count where the page shows the line of each bot that works, or the chat's line counts those that read for your `@all`".
- **Spark:** "spins while it works, still otherwise" becomes "spins while it works, still otherwise, and still while all its bot does is read for your `@all`".

**Spec, yours to accept**
- **§6.1,** after "(a roll call, §6.2).": "While it goes on, the channel shows one line that counts the bots that haven't finished and names none."
- **§6.2,** at the end of "When it's over": "`^c` in the channel stops all of it, once no other run is going there."
- **§17.1,** after "shows the line of each one that is": ", or where the chat's line counts those that read for your `@all`".
- **§17.2,** after the list of bot statuses: "A roll call (§6.2) gives a bot no status: the sidebar shows its other work, or idle."
- **§17.4,** after "which says it without a word": " (one that reads for your `@all` is only counted, §6.1)".
