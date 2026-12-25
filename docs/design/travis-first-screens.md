# The screens for Travis first

Since [ADR 54](../../forge/knowledge/adr/0054-a-project-is-one-page.md) Travis is a tab and a project is one
page. Where things stand and which keys go there is in
[project-page-screens.md](project-page-screens.md), and where they differ, that holds.

Status: designer's sketch for card #128 (2026-12-25). Card #127 built his row, his chat and the
board of the only project; what waits still has its own screen, the other bots their own chats, and a new
factory its form, until the cards that change those. It draws what
[travis-first.md](travis-first.md) decides (ADR 50, ADR 51, ADR 53). What isn't named here stays as drawn in
[project-screens.md](project-screens.md). Part 2b draws ADR 53: what waits stands in Travis's chat. Where
project-screens.md draws the Waiting screen, its ask is now an item there. Sentences for the spec are
proposed and wait for Onur's word.

The drawings are made by hand. Where 120×40 isn't drawn, it has the same rows with the blank ones DESIGN.md
gives a tall terminal. "Travis" is the name in the lead's `bot.toml`: another factory shows its own.

## 1. The sidebar

At 80 columns, 26 wide. From the left: a new factory; Travis picked; `csv-export` picked while Travis himself
asks something.

```
   ✹ Travis               │   ✹ Travis     working   │   ✹ Travis    asks you   │
                          │                          │                          │
   projects               │   projects               │   projects               │
   shop                   │   shop          8 left   │   shop          8 left   │
                          │   csv-export    3 left   │   csv-export    3 left   │
                          │   ios-pairing asks you   │   ios-pairing asks you   │
                          │   12 quiet               │   12 quiet               │
                          │                          │                          │
                          │   bots                   │   its bots               │
                          │   ·✢· developer on #83   │   ·✢· developer on #83   │
                          │    ❋  qa         ◆ #82   │    ❋  qa         ◆ #82   │
                          │    ✽  reviewer           │                          │
```

At 120, 30 wide:

```
   ✹ Travis         working   │
```

### The rules

- **Travis's row is the first.** His spark is in his hue, and his name is bold as every bot's.
- **At its right edge** stands `asks you` in the accent, only for an ask that arose in his own chat, as on a
  project's row. Else `working` in `good`. That other things wait isn't said here: the header counts them. While
  he's picked, `asks you` isn't there.
- **He's in no list under it,** neither `bots` nor `its bots`.
- **While he's picked,** `bots` has every other bot and what each is on. It's cut as part 2 of
  project-screens.md says. With no other bot the heading goes too.
- **`↑/↓` go through places:** Travis, the projects, the quiet ones. `↑` stops at Travis. A bot isn't a place, so
  the arrows pass by. A click on a bot opens its page, and `esc` there comes back. By key, bots are on
  `factory · bots`.
- **Under 64 columns** there's no sidebar. Over the chat stands `✹ Travis`, bold, while there's a row for it: an
  open ask takes it.
- **Without color** a row that's picked is reversed, and the words at the right edge say the rest.

### What the build does, and which sentences change

The rows `◆ waiting` and `# all` go, and the lead's row takes their place. A bot's row opens the factory page at
that bot.

**DESIGN.md**
- **Layout, "The sidebar",** at its start: "First stands the lead, by its spark and its name. It's in no list of
  bots below, and its row doesn't say what waits: the header does." At its end: "The arrows go through the
  places you can write in. A bot's row is opened by a click."

**Spec**
- **§17.2, chat:** "sidebar with ◆ waiting, `# all`, the projects" becomes "sidebar with the lead by its name,
  the projects".
- **§17.3:** "`↑`/`↓` change the project or bot, with waiting above them" becomes "`↑`/`↓` go to the lead's chat or
  a project".

## 2. Travis's chat

**Empty,** right of the sidebar. A new factory has part 6 here instead:

```
│   Nothing here yet.
```

**A conversation that ends in a plan,** 80×24, with two older things waiting:

```
   forge   chat  board  files  factory  settings           ◆ 3 waiting   acme
───────────━━━━─────────────────────────────────────────────────────────────────
   ✹ Travis               │   │ I've put it in a plan. Nobody here writes for
                          │   │ your customers yet, so docs is new.
   projects               │
   shop          8 left   │     ◆ Travis proposes csv-export and a    15:20
   ios-pairing asks you   │       new bot
   12 quiet               │     new bot  docs · Writes the documentation
                          │     may      read your files and their history,
   bots                   │              comment on cards
   ·✢· developer on #83   │     asks     before it changes a file, commits,
    ❋  qa         ◆ #82   │              runs a command or does anything else
    ✽  reviewer           │     never    deletes a file or pushes
    ✺  designer           │     is told  You write the documentation of shop,
                          │              for people who run a small shop.
                          │              Show what to press, step by step,
                          │     … 23 more lines · pgdn: the project, 4 cards
                          │       y  make it · read to its end first
                          │       n  not this · nothing is made
                          │     ↓ 2 more
────────────────────────────────────────────────────────────────────────────────
   Answer above, or press esc to write to Travis
────────────────────────────────────────────────────────────────────────────────
   pgup/pgdn read   tab next   n not this   esc later           ● Forge is on
```

**`@` in his chat:**

```
     ✢ @developer   Builds features and fixes bugs
     ❋ @qa          Tests the app
     ✽ @reviewer    Reviews every change
       @all         every bot in the factory
       @you         yourself; starts nothing
```

### The rules

- **Nothing stands over the messages:** no name, no `every bot is in it`.
- **`@developer`** answers in this chat, in the main project's folder. The line that confirms it names that
  project. **`@all`** asks every bot and is confirmed as today. Sent from a page, the rule says
  `asked all 4 · any answers are in Travis's chat`.
- **He isn't in his own chat's list,** as every message without a name is his. In a project he is.
- **An ask of a bot that has no card and no project** stands here, with that bot's name.
- **The prompt:** as drawn. While he's the only bot it's `Ask Travis for something · / commands · ! shell`.
- **A plan here** is an item, as part 2b says. It scrolls, so it can spare rows: three stay for the end of the
  message over it, and one counts what else waits. `pgup/pgdn` read the plan, the wheel what's under it.

### What the build does, and which sentences change

`all` and the lead's own chat become one place, with `#all`'s old messages at its start.

**DESIGN.md**
- **What the prompt's rule says:** "its answer is in lead's chat" becomes "its answer is in Travis's chat", and
  "any answers are in #all" becomes "any answers are in Travis's chat".
- **Under a page:** "In a chat it names the bot that answers a message without `@`" gets "; `@ another bot` goes
  while there's none".

**Spec**
- **§6.1:** "There are four places to write in" becomes "There are three places to write in: the lead's chat, a
  project's chat and a card."

## 2b. What waits for you

What waits stands at the end of Travis's chat, the newest first: one item open, the rest one line each.

**One thing,** 80×24:

```
   forge   chat  board  files  factory  settings           ◆ 1 waiting   acme
───────────━━━━─────────────────────────────────────────────────────────────────
   ✹ Travis               │   ✹ Travis 14:50
                          │   │ csv-export is halfway: the endpoint works,
   projects               │   │ and developer is on the button.
   shop          8 left   │
   csv-export    3 left   │     ◆ developer wants to run a command    15:02
   ios-pairing asks you   │     $ cargo test
   12 quiet               │     in       ~/git/shop
                          │     reason   check the fix
   bots                   │     asked on #61 · as you, on this Mac
   ·✢· developer on #83   │       1  allow once
    ❋  qa         ◆ #82   │       2  allow for this run · recommended
    ✽  reviewer           │       3  always allow `cargo test …` for
    ✺  designer           │          developer, on this Mac
                          │       4  always allow, and share with the team
                          │          · proposes developer's bot.toml
                          │       n  deny
                          │       e  edit the command first
                          │
────────────────────────────────────────────────────────────────────────────────
   Answer above, or press esc to write to Travis
────────────────────────────────────────────────────────────────────────────────
   ↑/↓ pick   1–4 allow   n deny   e edit command   esc later   ● Forge is on
```

**Three:**

```
   forge   chat  board  files  factory  settings           ◆ 3 waiting   acme
───────────━━━━─────────────────────────────────────────────────────────────────
   ✹ Travis               │   │ csv-export is halfway: the endpoint works,
                          │   │ and developer is on the button.
   projects               │
   shop          8 left   │     ◆ developer wants to run a command    15:02
   csv-export    3 left   │     $ cargo test
   ios-pairing asks you   │     in       ~/git/shop
   12 quiet               │     reason   check the fix
                          │     asked on #61 · as you, on this Mac
   bots                   │       1  allow once
   ·✢· developer on #83   │       2  allow for this run · recommended
    ❋  qa         ◆ #82   │       3  always allow `cargo test …` for
    ✽  reviewer           │          developer, on this Mac
    ✺  designer           │       4  always allow, and share with the team
                          │          · proposes developer's bot.toml
                          │       n  deny
                          │       e  edit the command first
                          │     ◆ qa asks developer for work on #82   14:40
                          │     ◆ developer · #80 is finished: done?  13:34
────────────────────────────────────────────────────────────────────────────────
   Answer above, or press esc to write to Travis
────────────────────────────────────────────────────────────────────────────────
   ↑/↓ pick   tab next   o its card   esc later                 ● Forge is on
```

**Fifteen.** The same, but for the last two rows:

```
│       n  deny
│       e  edit the command first
│     ◆ qa asks developer for work on #82   14:40
│     ↓ 13 more
```

**The next one,** after `tab`:

```
   forge   chat  board  files  factory  settings          ◆ 15 waiting   acme
───────────━━━━─────────────────────────────────────────────────────────────────
   ✹ Travis               │   ▌ how far is the export?
                          │
   projects               │   ✹ Travis 14:50
   shop          8 left   │   │ csv-export is halfway: the endpoint works,
   csv-export    3 left   │   │ and developer is on the button.
   ios-pairing asks you   │     · 6 reads
   12 quiet               │
                          │     ◆ developer · run `cargo test`        15:02
   bots                   │     ◆ qa asks developer for work on #82   14:40
   ·✢· developer on #83   │     The total is wrong when an order has two
    ❋  qa         ◆ #82   │     currencies. Can you look?
    ✽  reviewer           │     starts developer on sonnet on #82, for
    ✺  designer           │     shop · in your checkout of shop · reads it
                          │     as qa's words, not yours
                          │       y  start it
                          │       n  start nothing
                          │     ◆ developer · #80 is finished: done?  13:34
                          │     ↓ 12 more
────────────────────────────────────────────────────────────────────────────────
   Answer above, or press esc to write to Travis
────────────────────────────────────────────────────────────────────────────────
   ↑/↓ pick   tab next   y start it   n start nothing   esc later        ● on
```

**Writing to Travis,** after `esc`. Nothing is open, and the conversation has the rows:

```
   forge   chat  board  files  factory  settings          ◆ 15 waiting   acme
───────────━━━━─────────────────────────────────────────────────────────────────
   ✹ Travis               │   ▌ you 14:49
                          │   ▌ how far is the export?
   projects               │
   shop          8 left   │   ✹ Travis 14:50
   csv-export    3 left   │   │ csv-export is halfway: the endpoint works,
   ios-pairing asks you   │   │ and developer is on the button.
   12 quiet               │     · 6 reads
                          │
   bots                   │
   ·✢· developer on #83   │
    ❋  qa         ◆ #82   │
    ✽  reviewer           │
    ✺  designer           │
                          │
                          │     ◆ developer · run `cargo test`        15:02
                          │     ◆ qa asks developer for work on #82   14:40
                          │     ↓ 13 more
                          │
────────────────────────────────────────────────────────────────────────────────
   is the test on #61 safe to run?
────────────────────────────────────────────────────────────────────────────────
   ⏎ send   esc screens, projects   tab what waits              ● Forge is on
```

**Three, at 120×40.** With one, the two lines under it are blank rows of the conversation instead:

```
   forge   chat  board  files  factory  settings                                                   ◆ 3 waiting   acme
───────────━━━━─────────────────────────────────────────────────────────────────────────────────────────────────────────
                              │
   ✹ Travis                   │   ▌ you 14:49
                              │   ▌ how far is the export?
   projects                   │
   shop              8 left   │   ✹ Travis 14:50
   csv-export        3 left   │   │ csv-export is halfway: the endpoint works, and developer is on the button.
   ios-pairing     asks you   │     · 6 reads
   12 quiet                   │
                              │
   bots                       │
   ·✢· developer     on #83   │     ◆ developer wants to run a command                                        15:02
    ❋  qa             ◆ #82   │
    ✽  reviewer               │
    ✺  designer               │     $ cargo test
                              │
                              │     in       ~/git/shop
                              │     reason   check the fix
                              │
                              │
                              │     asked    on #61, for shop
                              │     as       you, on this Mac
                              │
                              │       1  allow once
                              │       2  allow for this run · recommended
                              │       3  always allow `cargo test …` for developer, on this Mac
                              │       4  always allow, and share with the team · proposes developer's bot.toml
                              │       n  deny
                              │       e  edit the command first
                              │
                              │     ◆ qa asks developer for work on #82                                       14:40
                              │     ◆ developer · #80 is finished: done?                                      13:34
                              │
────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────

   Answer above, or press esc to write to Travis

────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────
   ↑/↓ pick   tab next   1–4 allow   y allow for this run   n deny   e edit command   esc later         ● Forge is on
```

**Fifteen, at 120×40.** Under the ask:

```
│       n  deny
│       e  edit the command first
│
│     ◆ qa asks developer for work on #82                                       14:40
│     ◆ developer · #80 is finished: done?                                      13:34
│     ◆ designer mentioned you on #58                                           11:20
│     ◆ ops · run `gh run list --limit 5`                                       09:12
│     ↓ 10 more
│
```

**60×20.** The ask is whole, and one row counts the rest:

```
   forge   chat board files factory settings  ◆ 3 waiting
───────────━━━━─────────────────────────────────────────────
     ◆ developer wants to run a command           15:02
     $ cargo test
     in       ~/git/shop
     reason   check the fix
     asked on #61 · as you, on this Mac
       1  allow once
       2  allow for this run · recommended
       3  always allow `cargo test …` for developer, on
          this Mac
       4  always allow, and share with the team
          · proposes developer's bot.toml
       n  deny
       e  edit the command first
     ↓ 2 more
────────────────────────────────────────────────────────────
   Answer above, or press esc to write to Travis
────────────────────────────────────────────────────────────
   ↑/↓ pick   tab next   esc later                   ● on
```

### An item with a bot's message

A finished card, the third of fifteen, 80×24:

```
│   ✹ Travis 14:50
│   │ csv-export is halfway: the endpoint works,
│   │ and developer is on the button.
│
│     ↑ 2 more
│     ◆ #80 is finished: done?              13:34
│   ✢ developer
│   │ Dates follow the shop's country now, and so
│   │ do decimal commas. The tests cover four
│   │ countries. `cargo test -p export` passes.
│
│     edited   crates/export/src/csv.rs  +84 -3
│              crates/export/src/date.rs  +31 -0
│       y  done · starts developer on #83
│       n  not done · say what's missing, and
│          developer works on
│     ◆ designer mentioned you on #58       11:20
│     ↓ 11 more
```

A mention with a long message:

```
│     ◆ designer mentioned you on #58       11:20
│   ✺ designer
│   │ Two ways to show an empty export. Which one?
│   │
│   │ 1. The table's head, and one sentence.
│     ⋯ 6 more lines: o opens card #58
│
│       y  seen
│       n  dismiss it
```

The finished card without color. The blank row keeps the message's `│` apart from the box's:

```
│     ◆ #80 is finished: done?              13:34
│   ✢ developer
│   │ Dates follow the shop's country now, and so
│   │ do decimal commas. The tests cover four
│   │ countries. `cargo test -p export` passes.
│
│   │ edited   crates/export/src/csv.rs  +84 -3
│   │          crates/export/src/date.rs  +31 -0
│       y  done · starts developer on #83
│       n  not done · say what's missing, and
│          developer works on
```

### The rules: the list

- **Newest first,** by when it was asked. There are no groups by kind. Old asks sink by themselves, so they never
  push a new one out of view. They stay in the count until you answer them.
- **An item's line:** `◆` in the accent, what's asked in `text`, and when in `muted` at the right edge: `15:02`
  today, `24 dec` before. What's asked gives way with `…`, never the time.
- **The open item** is the ask card, in place of its line, on its panel. Its title is bold and has the same time at
  the right edge. The title wraps short of the time. The lines have no panel.
- **How many lines show:** under 30 rows, one over the open ask and two under it. From 30 rows, two and five.
  If more are left out, the row farthest from the ask counts them: `↑ 2 more`, `↓ 13 more`.
- **With nothing open** the first two show and a row counts the rest. From 30 rows, the first five.
- **A new one comes in over the open one,** so the ask and what's under it stay on their rows.
- **One blank row** stands between the conversation and the first item. With nothing open there's one under the
  lines too.
- **Nothing waits:** nothing stands there, and no word says so.

### The rules: a long ask

- **What gives way, in this order:** the ask card's blank rows; the conversation, down to nothing; the lines, down
  to one row that counts them (`↑ 2 more · ↓ 12 more`); then the ask itself, cut with the row that says what's left
  out, as today. The row that counts never goes.
- **A plan and new instructions** scroll, so they leave three rows to the end of the conversation if they were
  asked here.
- **A bot's message** in an item is cut from its end before its ask is, and a row says how much is left and
  what `o` does.
- **The conversation scrolls over it all** by the wheel, and by `pgup/pgdn` unless a plan has them. The items stay
  where they are.

### The rules: keys

- **Coming to the chat opens the newest,** however you come. From a card you opened with `o`, `esc` comes back to the
  item you left.
- **`tab` opens the next one,** `⇧tab` the one before, around the ends: `⇧tab` from the newest is the oldest. The
  one you leave is a line again. That's putting one off: it keeps its place.
- **A click on a line** opens it, and on `↓ 13 more` the first one it counts. No click answers.
- **`↑/↓`, `⏎` and the answers' keys** are the card's, as everywhere. `e` edits a command here too. If the prompt
  holds a draft, `e` says so and the draft stays.
- **`o`** opens where it arose: its card, or its project's chat. There's no `o` for what arose here.
- **`esc`** makes the open one a line, and the prompt has the keys. `tab` opens it again, from a draft too, which
  stays in the prompt. A second `esc` goes to the screens, as now.
- **While you're in the chat,** only an ask that arises there opens by itself, such as Travis's plan, and never while
  you write. Any other comes in as a line.
- **After an answer** the line says `answering…` until Forge has it. The next one under it opens, or the last one
  over it. It takes no key until it has been in view for a moment, as now.
- **An answer that's refused:** its item opens again, with `×` and why under its title, in `bad`.
- **The prompt,** while an item is open: `Answer above, or press esc to write to Travis`, or the first row of your
  draft.

### The rules: the header's count

On every page but Travis's chat its key stands beside it, `muted`:

```
   forge   chat  board  files  factory  settings     ◆ 3 waiting ^o   csv-export
```

- **`^o` or a click** on the count goes to Travis's chat with the newest open, from every page, a card's too, and
  from the middle of a draft. The draft stays in the prompt, and the ask has the keys.
- **`^o` there goes back** to the page as you left it: the same card, the same row, the same place in the text. The
  footer says where to:

```
────────────────────────────────────────────────────────────────────────────────
   Answer above, or press esc to write to Travis
────────────────────────────────────────────────────────────────────────────────
   ↑/↓ pick   tab next   esc later   ^o back to #83             ● Forge is on
```

- **It names** the card (`#83`), the project, or the page (`back to files`). Going anywhere else by yourself
  forgets it. After the last answer nothing moves: you stay, and `^o` still goes back.
- **If you came by yourself,** `^o` in Travis's chat does nothing, and no key is named.
- **`◆ 0 waiting`** has no key beside it. A click goes to his chat.
- **Too narrow:** the key goes before any part of the factory's or project's name does. `^o` still works.
- **In the footer** `^o back to #83` stays when the answers go.
- **An open warning or form** keeps its keys, and `^o` waits.

### The rules: the same ask in two places

- **On its card and in its project** it stands as now, under the bot's own message. Nothing there changes: no time on
  its title, no `asked`, and `esc` puts it off there.
- **Each place is by itself.** Put off on the card, it still waits with Travis. Made a line with Travis, it's still
  open on the card.
- **What you do with it is shared:** an edited command, and your answer.
- **Answered in Travis's chat:** it's gone from the card. Where Forge writes a notice today, it stands there:
  `you allowed cargo test once`. `asks you` and `◆ #82` in the sidebar go. Travis's chat keeps no trace, unless the
  ask arose there.
- **Answered on the card, or on the iPhone:** its line goes from Travis's chat. If it was the open one, the next
  opens, and the prompt's rule says so until your next key:

```
── developer's ask on #61 was answered elsewhere ───────────────────────────────
```

- **It doesn't say where:** Forge keeps every answer as yours, not from which app.
- **In its own place** the notice of an ask you put off says `waits for you · ^o shows it`, where it says `/asks`
  today.

### The rules: whose words are whose

- **An item is Forge's.** It starts with `◆`. A message starts with a spark and a name, and each of its rows with
  `│`. So nothing Travis writes can look like an item, and no item has his spark and time over it.
- **It names who asks,** first of all. Travis's own asks do too: `Travis proposes csv-export`. What Forge itself asks
  starts with `forge ·` on its line.
- **A line holds Forge's words,** and names that identify the thing: a command, a path, a title. Those stand in
  backticks or quotes, one of them at most, and last. How a mention or a request begins isn't on the line, as
  a bot's sentence there would read as Forge's.
- **In the open item** a bot's words stand in the box, or as its message under its own spark and name, right under
  the title. Its head has no time, as the title has it.
- **You answer only what's open.** No key and no click on a line answers.
- **Travis's word on an item is a message.** It changes nothing in it.

### Each kind of ask

| What waits | Its line | What changes in the open item |
|---|---|---|
| A finished card | `developer · #80 is finished: done?` | The bot's message goes under the title. `n` opens the card's prompt, as from Waiting |
| A command | ``developer · run `cargo test` `` | `asked` |
| A file | ``developer · write `src/retry.rs` `` | `asked` |
| A new card | `lead · create the card "Export"`, or `lead · create a card for qa, which starts work: "Export"` | `asked` |
| A comment, a move, an edit | `qa · comment on #61`, `lead · move #61 to Ready, which starts work`, `lead · edit #61` | `asked`, if it's from another card or a project |
| A tool | ``ops · call `create_issue` of github`` | `asked` |
| A budget | `developer · reached its time limit` | `asked` |
| Work for a bot | `qa asks developer for work on #82` | Nothing |
| A gate | ``forge · feature on #61 waits at `approve` `` | Nothing: its title says where |
| A mention | `designer mentioned you on #58` | The message goes under the title. The note that says where it is goes |
| A file changed outside Forge | `forge · bots/qa/bot.toml changed` | Nothing |
| A server's tools | `forge · 3 new tools of github` | Nothing |
| A rule, skill, brief, term, decision | `qa proposes a change to the skill test-design`, and so on, without its path | `asked` |
| A plan | `Travis proposes csv-export and a new bot` | Nothing |
| New instructions | `Travis proposes new instructions for qa` | Nothing |
| May he read | `forge · may Travis read your code?` | Nothing |
| A run that doesn't start | `qa · Claude Code doesn't start on #82` | New title and answer, below |
| An interrupted run | `developer was interrupted on #61` | New title and answers, below |

- **`!`** stands after `◆` on a line, in `bad`, if the run had read something from outside, as in Waiting's list.
- **`asked`** is a fact of Forge's, the first under the box: `on #61, for shop`, or `in csv-export`. In a tight card
  it's `asked on #61`, in one line with the others. It's left out where the title says it, and for what arose here.
- **A mention of you in Travis's own chat** isn't written twice: its message stands in the conversation, and the item
  has today's note, `Its message of 13:34 is above · o shows it`.
- **Runs get a title and answers** as asks have. `d` still asks once more:

```
│     ◆ developer was interrupted on #61    09:12
│     Forge stopped while it worked. A step that
│     may have run is marked unknown.
│       r  go on from its last finished step
│       d  end it · asks once more
```

  One that doesn't start says what Waiting says today, then `^c  stop it`.

### What the build does, and which sentences change

The Waiting screen, its row, its keys and the kinds' names go. Its card, its way to show a bot's message and its
hold on the item you picked stay, at the foot of the lead's chat.

**DESIGN.md**
- **Layout:** "Waiting's list is as wide as the card under it. The first item of a kind […] as a form's does."
  becomes "**What waits** stands at the end of the lead's chat, the newest first: one item open as its ask card, the
  rest one line each, with when at the right edge. One line stands over the open one and two under it, two and five
  from 30 rows up, and the last row counts the rest. An ask's words come before the conversation, and the
  conversation before the lines, but one row always counts them."
- **Layout, "A list's selected row":** "(the ask card, Waiting's list)" becomes "(the ask card)".
- **Header:** after "**◆ N waiting**" add ", with `^o` beside it where that goes there".
- **Footer:** at its end: "In the lead's chat `^o back to #83` says where you came from."
- **Prompt:** "Waiting and a bot's memory have none" becomes "A bot's memory has none".
- **Ask card,** at its end: "In the lead's chat its title has the time at the right edge, and the fact `asked` says
  on which card or in which project it arose."
- **Mention card:** "and in Waiting drawn the same way above the card" becomes "and in the lead's chat under the
  item's title, without the note".
- **Done card:** "The bot's last message stands once, above it" becomes "The bot's last message stands once: above it
  on the card, under its title in the lead's chat".
- **Mouse:** after "a folded line" add ", a line of what waits, which opens it".

**PRODUCT.md**
- **What each screen is for:** "**Waiting** is everything that waits on the person, on every screen as **◆ N
  waiting**" becomes "**What waits on the person** stands at the end of the lead's chat, and is counted on every
  screen as **◆ N waiting**, which goes there".

**Spec**
- **§2, "Waiting item":** "Listed under **◆ waiting**" becomes "Listed at the end of the lead's chat, and counted as
  **◆ N waiting**".
- **§6.1, forge's posts:** "or on the Waiting screen" becomes "or in the lead's chat".
- **§10.4:** its name becomes "The factory page and what waits". "**Waiting** lists everything that needs you,
  grouped by kind" becomes "**What waits** stands at the end of the lead's chat, the newest first".
- **§17.2:** the point "waiting" becomes "**what waits:** everything waiting on you, at the end of the lead's chat,
  the newest first: one item open with its keys, the rest one line each. Each is also where it arose, and answered in
  either place it goes from both. An item is Forge's: it names the bot that asks and shows exactly what it asks for,
  and the lead never retells it. `tab` and `⇧tab` open the next and the one before, `esc` closes the open one and
  gives the prompt the keys, `o` opens where it arose. The open item is held, so one answered elsewhere never moves a
  key onto another, and the next settles before it takes a key."
- **§17.3, the prompt:** "every screen but Waiting and a bot's memory" becomes "every screen but a bot's memory".
- **§17.3, the mouse:** "an item in Waiting" becomes "an item in the lead's chat", and "in Waiting the wheel steps the
  list only over the list, so it never changes the ask you're reading" becomes "it never changes which ask is open".
- **§17.3, the keys:** new: "go to what waits, and back: `^o`".
- **Elsewhere** (§5, §6.2, §8.4, §10.1, §16): "goes to Waiting" and "is in Waiting" become "waits for you".

**Decided**
- **Newest first,** also before a card that's finished (Onur, 2026-12-25). Waiting had those first.
- **`esc` closes the open one and opens no other,** so one key is enough to write to Travis.

## 3. The plan, with a new bot

What's seen first is what decides most: that there's a new bot (in the title, which stays), then what it may
do, then what it's told. The project and its cards follow.

After `pgdn`, at its end, right of the sidebar at 80×24:

```
│     ◆ Travis proposes csv-export and a new bot
│     … 20 lines above · pgup: docs, the project
│                may call it.
│     waits    2 developer after 1 · Export button
│                on the orders page
│                Right of the search field.
│     waits    3 qa after 2 · Check the file in
│                Excel
│                Open an export of three shops in
│                Excel, and say what's wrong.
│     waits    4 docs after 3 · Explain the export
│                One page: where the button is, and
│                how to open the file.
│       y  make it · starts developer on card 1
│       n  not this · nothing is made
```

120×40, where all of it fits. Right of the sidebar:

```
│   ▌ you 15:18
│   ▌ yes, for Excel. And explain it on the site.
│
│   ✹ Travis 15:20
│   │ I've put it in a plan. Nobody here writes for your customers yet, so docs is new.
│
│     ◆ Travis proposes csv-export and a new bot
│     new bot  docs · Writes the documentation
│     may      read your files and their history, comment on cards
│     asks     before it changes a file, commits, runs a command or does anything else
│     never    deletes a file or pushes
│     is told  You write the documentation of shop, for people who run a small shop.
│              Show what to press, step by step, and never describe how the code
│              works.
│     bots     Travis, developer, qa, docs
│     are told Customers export their orders as a file that Excel opens by itself.
│              Semicolons, not commas.
│     in       ~/git/shop
│     starts   1 developer · Export endpoint GET /orders.csv
│                It streams, as a shop may have 200,000 orders. Only the owner may
│                call it.
│     waits    2 developer after 1 · Export button on the orders page
│                Right of the search field.
│     waits    3 qa after 2 · Check the file in Excel
│                Open an export of three shops in Excel, and say what's wrong.
│     waits    4 docs after 3 · Explain the export
│                One page: where the button is, and how to open the file.
│       y  make it · starts developer on card 1
│       n  not this · nothing is made
```

**It can't be made any more:**

```
│     ! There's a bot called docs now.
│       n  not this · nothing is made
```

**Without color** the box has its `│` edge. Forge's rows have none:

```
│     ◆ Travis proposes csv-export and a new bot
│   │ new bot  docs · Writes the documentation
│   │ may      read your files and their history,
│   │          comment on cards
```

### The rules

- **The title** says what kinds of things are made: `Travis proposes csv-export`, `… csv-export and a new bot`,
  `… csv-export and 3 new bots`, `… 3 bots for shop` where the project is there already.
- **The order:** each new bot whole, then the project, then its cards as in part 7 of project-screens.md. With
  rows to spare, a blank one stands between these.
- **A new bot's rows,** each name muted in its column of 9 cells:

| Row | What it is | Whose words |
|---|---|---|
| `new bot` | Its name in bold, `·`, its job | Travis's. A name can't hold a `·` |
| `may` | What it does without asking | Forge's |
| `asks` | What it asks you before | Forge's |
| `never` | What it can't do. Left out if there's nothing | Forge's |
| `is told` | Its instructions, whole and as written, no marks drawn | Travis's |

- **`may`, `asks` and `never`** are made from the rules that will be written, not from what Travis says of
  them. Bots with the same rules have the same words:

| As the bot Forge ships | `may` | `asks` | `never` |
|---|---|---|---|
| developer | read and change your files, commit, comment on cards | before it deletes a file, pushes, runs a command or does anything else | |
| qa, designer | read your files and their history, comment on cards | before it changes a file, commits, runs a command or does anything else | deletes a file or pushes |
| reviewer, architect | read your files and their history, comment on cards | before it changes a file, runs a command or does anything else | deletes a file, commits or pushes |
| domain-expert | read your files and their history, comment on cards | before it changes a file, proposes a term or a decision, runs a command or does anything else | deletes a file, commits or pushes |
| ops | read your files and their history, comment on cards | before it makes a card, runs a command or does anything else | changes or deletes a file, commits or pushes |
| retro-bot | read your files and their history, comment on cards | before it runs a command or does anything else | changes or deletes a file, commits or pushes |

- **The project's rows:** `bots`, then `are told`, its instructions, then `in`, its folder. They take the place
  of `about`. A plan for a project that's there has only what's new.
- **The row that's cut** names what's wholly out of view, in order: a bot by its name, or `2 bots`;
  `the project`; `4 cards`. Where the row is too narrow, the word `lines` goes first. The names never do. When only
  the rest of what's in view is left, it's `… 5 more lines · pgdn`.
- **The title, a `!` line and the answers stay.** `y` is taken once the last line was in view. The footer names
  `y` from then on.
- **After `y`** you stay in Travis's chat, as more may wait there, and the new project is in the sidebar. One
  notice says what's new on disk:
  `docs is new in bots/docs: commit it to share it with your team.`
- **After `n`** nothing is made. To leave out one bot, tell him, and he proposes again.
- **As a line** among what waits it's its title: `Travis proposes csv-export and a new bot`.
- **60×20:** the same. The title may take two rows, and at least five rows are left to read in.

### What the build does, and which sentences change

The plan's scrolling part records which rows each bot, the project and each card take. One function makes the
three permission rows, for this ask and for a bot's page. A test holds every rule to its word.

**DESIGN.md**
- **Components, "Plan card":** after "what the project is about, and each card with its text" add ". A new bot
  comes first: its name and job, what it `may` do, what it `asks` before and what it `never` does, in Forge's
  words from its rules, then what it `is told`, whole. The row that's cut names the bots, the project and the
  cards that are out of view."

**Spec**
- **§8.4:** add "A plan with a new bot says what it may do without asking, what it asks before and what it can't
  do, made by Forge from the rules that will be written, and shows its instructions whole."

**Decided:** one `y` makes the project, all its new bots and its cards, once it's read to its end.

## 4. New instructions for a bot

80×24:

```
   forge   chat  board  files  factory  settings           ◆ 1 waiting   acme
───────────━━━━─────────────────────────────────────────────────────────────────
   ✹ Travis               │   ▌ you 15:31
                          │   ▌ qa should always test with an empty file
   projects               │   ▌ from factory · bot qa
   shop          8 left   │
   csv-export    3 left   │   ✹ Travis 15:32
                          │   │ I'd add it where qa reads which files to use.
   bots                   │     · 1 read
   ·✢· developer on #83   │
    ❋  qa                 │     ◆ Travis proposes new instructions    15:32
    ✽  reviewer           │       for qa
    ✺  docs               │        1   Run the tests of what a card changed,
                          │            and write the ones that are missing.
                          │        3 - Use the files in tests/fixtures.
                          │        3 + Use the files in tests/fixtures, and
                          │            always one that is empty.
                          │          ⋯ 6 unchanged lines
                          │       y  change them · from qa's next run
                          │       n  leave them as they are
────────────────────────────────────────────────────────────────────────────────
   Answer above, or press esc to write to Travis
────────────────────────────────────────────────────────────────────────────────
   ↑/↓ pick   y change them   n leave them   esc later          ● Forge is on
```

At 120×40 the rows are the same, with the ask card's blank rows between its parts.

### The rules

- **Before and after** are the lines of a diff, as a skill change has them: `-` in `bad` is how it was, `+` in
  `good` how it would be. The signs say it without color. A changed paragraph stands whole, twice.
- **All that changes is there.** A long change is read like a plan: the title and the answers stay, `y` waits
  for the end, and the cut row says `… 12 more lines · pgdn`. Only unchanged lines are left out, and counted.
- **Permissions aren't in it,** as this ask can't change them.
- **If they've changed since,** you're asked anew with `! qa's instructions changed since. This is how they are
  now.` under the title, in `bad`.
- **After `y`** a notice says `qa's instructions are changed: commit bots/qa to share them.`
- **As a line** among what waits it's its title: `Travis proposes new instructions for qa`.

### What the build does, and which sentences change

A new kind of ask with the diff that's built, and the plan's part that scrolls.

**DESIGN.md**
- **Components, new after "Plan card":** "**Instructions change:** `Travis proposes new instructions for qa`, then
  the diff, whole, then `y` and `n`. A long one is read as a plan is."

## 5. A bot's page

`factory · bots`, with qa open, 80×24:

```
   forge   chat  board  files  factory  settings        ◆ 1 waiting ^o   acme
───────────────────────────────━━━━━━━──────────────────────────────────────────
   factory · bots
    ❋  qa
   Tests the app

   may      read your files and their history, comment on cards
   asks     before it changes a file, commits, runs a command or does
            anything else
   never    deletes a file or pushes
   messages 212 in its old chat · o reads them

   is told  Run the tests of what a card changed, and write the ones that are
            missing.

   recent
   14:31           ◆ run #312 waiting · #82 Check the file in Excel
   11:20           ✓ run #298 completed · #77 Search by customer
   24 dec 16:02    ✓ run #281 completed · #71 Refund a payment
   … 8 more lines · pgdn
────────────────────────────────────────────────────────────────────────────────
   Ask Travis about qa, or to change it · @ another bot
────────────────────────────────────────────────────────────────────────────────
   pgup/pgdn read   tab ask   ⏎ its newest run   esc back       ● Forge is on
```

120×40, beside the list, which has its job. The rows left out are blank to the prompt:

```
   forge   chat  board  files  factory  settings                                                ◆ 1 waiting ^o   acme
───────────────────────────────━━━━━━━──────────────────────────────────────────────────────────────────────────────────

   factory · bots

    ✹  Travis        Turns requests into plans                  ❋  qa
   ·✢· developer     on #83 · Builds features and fixes…
 ›  ❋  qa            asking you · Tests the app                may      read your files and their history, comment on
    ✽  reviewer      Reviews every change                               cards
    ✺  docs          Writes the documentation                  asks     before it changes a file, commits, runs a
                                                                        command or does anything else
                                                               never    deletes a file or pushes
                                                               messages 212 in its old chat · o reads them

                                                               is told  Run the tests of what a card changed, and
                                                                        write the ones that are missing.
                                                                        Use the files in tests/fixtures.

                                                               recent
                                                               14:31           ◆ run #312 waiting · #82 Check the fi…
                                                               11:20           ✓ run #298 completed · #77 Search by …
```

While you write, the rule says where it goes. The second is with `@qa` in it:

```
── goes to Travis, about qa ────────────────────────────────────────────────────
   it should always test with an empty file
```

```
── goes to Travis's chat, and asks qa · ⏎ start · esc edit ─────────────────────
   @qa which files do you test with?
```

**Its old messages,** after `o`:

```
   factory · bots · qa's old chat

   ▌ you 18 dec 10:02
   ▌ which browsers do you test in?

   ❋ qa 18 dec 10:03
   │ Chrome and Safari. Firefox once a week.

   Nobody writes here any more. @qa works in Travis's chat and in projects.
```

### The rules

- **The order:** what it may do, where its old messages are, what it's told, its newest runs. Notes and
  routines stand before `messages`, as today, if it has some.
- **It's one page with one end.** The instructions are whole, and `pgdn` reads on. At least three runs stay in
  view under them.
- **`messages`** is there only for a bot that had a chat with something in it. `o` or a click opens it over the whole
  page. It scrolls like a chat, loads older messages and takes no message. `esc` comes back.
- **The prompt** says both things you can do: ask about it, or have it changed. On Travis's own page it's
  `Ask Travis for something · @ another bot`.
- **The rule** names the bot, so nothing stands at its right end here. Without an `@`, one `⏎` sends, as the
  rule has said what it does. Then: `✹ Travis is on it · its answer is in Travis's chat`.
- **Not loaded:** `loading what it's told…`, muted, in place of the rows from `may` to `is told`. **Can't be
  read:** `×` and why there, in `bad`.
- **No run yet:** `nothing yet`, as today.

### What the build does, and which sentences change

A new call gives a bot's instructions and its three permission rows. The message's last line is
`from factory · bot qa`: one line, in a form forged knows, so a stop is still read as a stop.

**DESIGN.md**
- **Under a page:** add "On a bot's page it's `Ask Travis about qa, or to change it`, and while you write the rule
  says `goes to Travis, about qa`."

**Spec**
- **§17.2:** "A bot's own page has tabs `chat · instructions · permissions · skills · knowledge · memory`.
  `/new-bot` opens the same form empty." becomes "A bot's page, on the factory page, shows what it may do, its
  instructions and its newest runs, and opens the messages of a chat it had."
- **§17.3, "Where it goes":** becomes "to the picked project from the board, else to the lead's chat, where the
  bots it names answer".

## 6. The first launch

The page that asks for your code's folder and the factory's stays as it is. Once the factory is made,
Travis's chat opens.

**Forge asks first,** 80×24:

```
   forge   chat  board  files  factory  settings           ◆ 1 waiting   shop
───────────━━━━─────────────────────────────────────────────────────────────────
   ✹ Travis               │   Travis leads the work. Tell him what you want,
                          │   and he proposes the work and the bots for it.
   projects               │
   shop                   │     ◆ May Travis read your code?          14:01
                          │     in       ~/git/shop
                          │     He changes nothing by it. What he reads goes
                          │     to Claude, as what any bot reads does.
                          │       y  yes · the code of later projects too
                          │       n  not now · he asks before he reads any
                          │
                          │
                          │
                          │
                          │
                          │
                          │
                          │
                          │
────────────────────────────────────────────────────────────────────────────────
   Answer above, or press esc to write to Travis
────────────────────────────────────────────────────────────────────────────────
   ↑/↓ pick   y yes   n not now   esc later                     ● Forge is on
```

**After `y`,** right of the sidebar. These are his own words, so they differ each time:

```
│   ✹ Travis 14:02
│   │ shop is a Rust server with a web app. It has
│   │ 212 tests, and CI runs them on GitHub.
│   │ What do you want help with first?
│     · 14 reads
```

**After `n`:**

```
│   ✹ Travis 14:02
│   │ What do you want help with first? Tell me what
│   │ the code does too, as I haven't read it.
```

**The plan with the first bots,** once you've answered:

```
│   │ Then you need one who builds, one who tests
│   │ and one who reviews. Two bugs are first.
│
│     ◆ Travis proposes 3 bots for shop
│     new bot  developer · Builds features and
│              fixes bugs
│     may      read and change your files, commit,
│              comment on cards
│     asks     before it deletes a file, pushes,
│              runs a command or does anything else
│     is told  You build what a card asks for, and
│              nothing beside it. Follow the style
│              of the code around it. Every change
│              comes with a test. If a card can be
│              read two ways, ask before you build.
│     … 25 more lines · pgdn: 2 bots, 2 cards
│       y  make it · read to its end first
│       n  not this · nothing is made
```

120×40 has the same rows, and the whole plan at once if it fits.

### The rules

- **The question is Forge's,** and so are the two muted lines over it. Travis hasn't said anything yet, so
  nothing is written in his name. The lines go with his first message.
- **Either answer starts him.** He asks one thing at a time, and at most what he needs for a plan.
- **`n` isn't for good:** he asks again when he needs to read, as any bot does.
- **`esc`** makes the ask a line. You can write to him at once, and he answers without the code.
- **No folder chosen:** there's nothing to ask. The two muted lines stand alone, the prompt under them is the
  one step there is, and your first message starts him.
- **The plan is part 3's.** He proposes only bots he has work for.
- **If he can't start,** Forge's line stands there with the reason, as on a card: `× failed 14:02 · …`. Your
  next message tries again.

### What the build does, and which sentences change

A new kind of ask that Forge makes once, with the factory. The lead ships with reading files and Git's
history on `ask`; `y` is kept as yours on this Mac. The first run can't propose bots, as no message of yours
started it. Your answer to his question starts the one that can.

**DESIGN.md**
- **Components, new after "Instructions change":** "**First launch:** two muted lines say who the lead is, and
  Forge asks whether it may read your code, in which folder and where what it reads goes. Nothing stands in the
  lead's name before it has said something."

**Spec**
- **§13.1** becomes: "Forge asks for the folder with your code and the factory's, makes the factory with the
  lead alone and opens the lead's chat. There it asks whether the lead may read your code. The lead then asks
  what you want help with, and proposes the first bots and cards as a plan."

**Decided, and Onur may want otherwise:** your yes covers the code of later projects too, and the ask says so.

## 7. A project's instructions

Where "what it's about" stood, on one row. 80×24, right of the sidebar:

```
│   instructions  Customers export their orde… more
│
│   ▌ you 14:02
│   ▌ semicolons, not commas: Excel needs them here
│
│   ✹ Travis 14:03
│   │ It's in the instructions now, and on #83 ◆.
│     · 3 steps
│
│     instructions changed
│   │ + Semicolons, not commas.
```

Opened by a click, or with `/details`:

```
│   instructions  less
│   Customers export their orders as a file that
│   Excel opens by itself.
│   Semicolons, not commas.
│
```

120×40, where they fit on the row, so there's no `more`:

```
│   instructions  Customers export their orders as a file. Semicolons, not commas.
```

### The rules

- **One row:** `instructions` in `muted`, two blank cells, then how they begin in `text`, lines joined by a
  blank, cut with `…`, then `more` in `muted`. One blank row under it.
- **Opened,** they're as written, wrapped, and leave the messages five rows at least. If they're longer,
  they scroll by themselves under the wheel, and `… 6 more lines` counts the rest.
- **None:** no row, and the messages start at the top. Travis's chat never has one.
- **When they change,** Forge's line `instructions changed` stands in the chat, `muted`, on the text's edge.
  Under it are the lines that went and came with `-` and `+`, behind the `│`, two at most, then
  `⋯ 3 more changed lines`. `/details` shows them all.
- **In a plan** they're the row `are told`.

### What the build does, and which sentences change

What a project is about is kept as its instructions, and what's there today is brought along.

**DESIGN.md**
- **Layout, "The chat":** add "Over a project's messages one row has its instructions: how they begin, and
  `more`, which opens them."

**Spec**
- **§4.4:** "**What it's about** is plain text in your words" becomes "**Its instructions** are plain text that
  every bot working in it follows", and "What a project is about shows at the top of its chat" (§6.1) becomes "A
  project's instructions open from the top of its chat".

## 8. The board's `all`

The cards and columns stay as drawn in part 5 of project-screens.md, at both sizes. What changes is what
`all` is. 80×24, its top and its prompt:

```
   forge   chat  board  files  factory  settings        ◆ 3 waiting ^o   acme
─────────────────━━━━━──────────────────────────────────────────────────────────
   all   shop 8   csv-export 3   ios-pairing 4
   ‹ ready 3                  in progress 4              review 0 ›
```

```
────────────────────────────────────────────────────────────────────────────────
   Ask Travis about #83 · @ another bot
────────────────────────────────────────────────────────────────────────────────
   ←/→ column   ↑/↓ card   p project   ⏎ open   tab ask   esc screens    ● on
```

120×40, its top:

```
   forge   chat  board  files  factory  settings                                                ◆ 3 waiting ^o   acme
─────────────────━━━━━──────────────────────────────────────────────────────────────────────────────────────────────────

   all   shop 8   csv-export 3   ios-pairing 4

   backlog 2               ready 3                 in progress 4           review 0                done 2
```

### The rules

- **`all` is a view, not a place,** and is written in lower case as every label. (The iPhone app says "All".)
- **From the chat to the board:** with a project picked the board has its cards, with Travis picked it has
  `all`.
- **From the board to the chat:** `p` onto a project picks it in the chat too. `p` onto `all` leaves the chat
  where it is.
- **What you ask under `all`** goes to Travis's chat, under a project's board to that project.
- **With one project** the row isn't there: `all` would have the same cards. No card has its project's name
  then.

### What the build does, and which sentences change

The board keeps what it shows by itself. A pick in the sidebar sets it.

**Spec**
- **§17.2, board:** "`p` the next project's board, or all of them in one. What's picked there is picked in the
  chat too" becomes "`p` the next project's board, which is then picked in the chat too, or all of them in one,
  which picks nothing there".

## Left out

- **A way to untick one bot in a plan.** `n` and a word to Travis does it, and a plan stays one thing.
- **Which shipped bot a new one is like.** The three rows say what that means. The name would only be true
  until somebody changes the shipped one's copy.
- **The changed words marked inside a paragraph.** Nothing in Forge compares by word yet, and the ask reads
  without it. A card of its own if whole paragraphs turn out hard to compare.
- **A tour of the first launch.** Travis answers questions about Forge as he answers all others.
- **The kinds as names or groups.** Each line says what it is.
- **Folding or ending old asks by themselves.** An ask is yours to answer, and the oldest is one `⇧tab` away.
- **Sending an item along with a question to Travis.** He can read what waits, so naming the card is enough. A card
  of its own if that turns out not to be so.
- **`/asks`** can go: `^o` does the same from everywhere.
