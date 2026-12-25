# The screens for Travis first

Status: designer's sketch for card #128 (2026-12-25). Nothing here is built. It draws what
[travis-first.md](travis-first.md) decides (ADR 50, ADR 51). What isn't named here stays as drawn in
[project-screens.md](project-screens.md). Sentences for the spec are proposed and wait for Onur's word.

The drawings are made by hand. Where 120×40 isn't drawn, it has the same rows with the blank ones DESIGN.md
gives a tall terminal. "Travis" is the name in the lead's `bot.toml`: another factory shows its own.

## 1. The sidebar

At 80 columns, 26 wide. From the left: a new factory; Travis picked; `csv-export` picked while Travis has
something to ask.

```
   ◆ waiting              │   ◆ waiting              │   ◆ waiting              │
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
   ◆ waiting                  │
   ✹ Travis         working   │
```

### The rules

- **Travis's row** stands right under `◆ waiting`. His spark is in the column of `◆`, in his hue, and his
  name is bold as every bot's. At the right edge stands `working` in `good`, or `asks you` in the accent, which
  comes first. While he's picked, `asks you` isn't there: his chat has the ask.
- **He's in no list under it,** neither `bots` nor `its bots`.
- **While he's picked,** `bots` has every other bot and what each is on. It's cut as part 2 of
  project-screens.md says. With no other bot the heading goes too.
- **`↑/↓` go through places:** waiting, Travis, the projects, the quiet ones. A bot isn't a place any more, so
  the arrows pass by. A click on a bot opens its page, and `esc` there comes back. By key, bots are on
  `factory · bots`.
- **Under 64 columns** there's no sidebar. Over the chat stands `✹ Travis`, bold.
- **Without color** a row that's picked is reversed, and the words at the right edge say the rest.

### What the build does, and which sentences change

The row `# all` becomes the lead's. A bot's row opens the factory page at that bot.

**DESIGN.md**
- **Layout, "The sidebar",** at its start: "Under `◆ waiting` stands the lead, by its spark and its name. It's in
  no list of bots below." At its end: "The arrows go through the places you can write in. A bot's row is
  opened by a click."

**Spec**
- **§17.2, chat:** "`# all`, the projects" becomes "the lead by its name, the projects".
- **§17.3:** "`↑`/`↓` change the project or bot" becomes "`↑`/`↓` go to the lead's chat or a project".

## 2. Travis's chat

**Empty,** right of the sidebar. A new factory has part 6 here instead:

```
│   Nothing here yet.
```

**A conversation that ends in a plan,** 80×24. The plan has the keys:

```
   forge   chat  board  files  factory  settings           ◆ 2 waiting   acme
───────────━━━━─────────────────────────────────────────────────────────────────
   ◆ waiting              │   │ I've put it in a plan. Nobody here writes for
   ✹ Travis               │   │ your customers yet, so docs is new.
                          │
   projects               │     ◆ Travis proposes csv-export and a new bot
   shop          8 left   │     new bot  docs · Writes the documentation
   ios-pairing asks you   │     may      read your files and their history,
   12 quiet               │              comment on cards
                          │     asks     before it changes a file, commits,
   bots                   │              runs a command or does anything else
   ·✢· developer on #61   │     never    deletes a file or pushes
    ❋  qa                 │     is told  You write the documentation of shop,
    ✽  reviewer           │              for people who run a small shop.
                          │              Show what to press, step by step,
                          │              and never describe how the code
                          │              works.
                          │     … 20 more lines · pgdn: the project, 4 cards
                          │       y  make it · read to its end first
                          │       n  not this · nothing is made
────────────────────────────────────────────────────────────────────────────────
   Ask Travis for something · @ another bot · / commands · ! shell
────────────────────────────────────────────────────────────────────────────────
   pgup/pgdn read   n not this   esc later                      ● Forge is on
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
- **A plan here** leaves three rows for the end of the message over it, and takes the rest. `esc` puts it off;
  it then stays in `◆ waiting`.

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
- **After `y`** the project is picked. One notice in Travis's chat says what's new on disk:
  `docs is new in bots/docs: commit it to share it with your team.`
- **After `n`** nothing is made. To leave out one bot, tell him, and he proposes again.
- **In Waiting** its kind is `plan`, and it says `csv-export, a new bot`.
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
   ◆ waiting              │   ▌ you 15:31
   ✹ Travis               │   ▌ qa should always test with an empty file
                          │   ▌ from factory · bot qa
   projects               │
   shop          8 left   │   ✹ Travis 15:32
   csv-export    3 left   │   │ I'd add it where qa reads which files to use.
                          │     · 1 read
   bots                   │
   ·✢· developer on #83   │     ◆ Travis proposes new instructions for qa
    ❋  qa                 │        1   Run the tests of what a card changed,
    ✽  reviewer           │            and write the ones that are missing.
    ✺  docs               │        3 - Use the files in tests/fixtures.
                          │        3 + Use the files in tests/fixtures, and
                          │            always one that is empty.
                          │          ⋯ 6 unchanged lines
                          │       y  change them · from qa's next run
                          │       n  leave them as they are
                          │
────────────────────────────────────────────────────────────────────────────────
   Ask Travis for something · @ another bot · / commands · ! shell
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
- **In Waiting** its kind is `instructions`, and it says `for qa`.

### What the build does, and which sentences change

A new kind of ask with the diff that's built, and the plan's part that scrolls.

**DESIGN.md**
- **Components, new after "Plan card":** "**Instructions change:** `Travis proposes new instructions for qa`, then
  the diff, whole, then `y` and `n`. A long one is read as a plan is."

**Spec**
- **§17.2, waiting:** the kinds get "instructions" after "plan".

## 5. A bot's page

`factory · bots`, with qa open, 80×24:

```
   forge   chat  board  files  factory  settings           ◆ 1 waiting   acme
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
   forge   chat  board  files  factory  settings                                                   ◆ 1 waiting   acme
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
   ◆ waiting              │   Travis leads the work. Tell him what you want,
   ✹ Travis               │   and he proposes the work and the bots for it.
                          │
   projects               │     ◆ May Travis read your code?
   shop                   │     in       ~/git/shop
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
   Ask Travis for something · / commands · ! shell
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
- **`esc`** leaves the ask in `◆ waiting`. You can write to him at once, and he answers without the code.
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
   forge   chat  board  files  factory  settings           ◆ 3 waiting   acme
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
   forge   chat  board  files  factory  settings                                                   ◆ 3 waiting   acme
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
