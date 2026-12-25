# The screens for projects

Since [ADR 54](../../forge/knowledge/adr/0054-a-project-is-one-page.md) Travis is a tab and a project is one
page. Where things stand and which keys go there is in
[project-page-screens.md](project-page-screens.md), and where they differ, that holds.

Status: designer's sketch for card #109 (2026-12-25). Part 1 (card #114), part 6 (card #119) and parts 2, 3
and 5 (card #123) are built, but for Forge's lines about cards in part 3; nothing else here is. It draws what [projects.md](projects.md) decides. Sentences for the spec are proposed
and wait for Onur's word.

Taken as drawn by the operator on 2026-12-25, with one word changed as designer proposed: the sidebar's
last row says `12 quiet` and not `12 finished`, since a card is finished when its run has ended. Where this
and projects.md differ in how something looks, this holds.

Part 1's drawings are printed by a test, in every state at 80×24 and 120×40, with color and without
(`cargo test -p forge --locked --bin forge a_cards_page_as_drawn -- --nocapture --test-threads 1`), and part
6's by `a_finished_card_as_drawn`, parts 2, 3 and 5's by `the_projects_screens_as_drawn` and the page of all
projects by `the_overview_as_drawn` in the same way.
The others are made by hand, and so are Forge's lines in part 3. In color, the `│` beside the
sidebar is only space.
Where 120×40 isn't drawn, it has the same rows with the blank ones DESIGN.md gives a tall terminal.

## 1. A card's page

It's the chat's page about one card: the card's title and one line of facts stay at the top, and
everything else is one text in time order. What the card asks for is its first message.

### a. In Backlog, with a note of yours

```
   forge   chat  board  files  factory  settings     ◆ 0 waiting   csv-export
─────────────────━━━━━──────────────────────────────────────────────────────────
   #84 Export button on the orders page
   backlog · ✢ developer · waits for #83

   ✹ lead 09:12
   │ A button over the list of orders that downloads what the list shows,
   │ with its filters.
   │
   │ • It's called Export, and stands right of the search field
   │ • While the file is made it says so, and can't be pressed again
   │ • Without an order in the list it isn't there

   ▌ you 09:40
   ▌ Not on the phone's layout yet: the bar is full there.





────────────────────────────────────────────────────────────────────────────────
   Leave a note: developer reads it once the card starts · @ a bot to ask it
────────────────────────────────────────────────────────────────────────────────
   tab write   esc board   / commands          ● Forge is on · no bot working
```

While you write, the prompt's rule says what comes of it:

```
── a note: it starts nobody ────────────────────────────────────────────────────
   And on the tablet it's an icon.
────────────────────────────────────────────────────────────────────────────────
   ⏎ send   esc back to the page               ● Forge is on · no bot working
```

### b. At work

The bot's steps are folded, and your message waits until its run ends:

```
   forge   chat  board  files  factory  settings     ◆ 0 waiting   csv-export
─────────────────━━━━━──────────────────────────────────────────────────────────
   #83 Semicolons, not commas
   in progress · ✢ developer · then #84 starts

   ✹ lead 14:03
   │ Excel in German and Norwegian opens a CSV with commas as one column.
   │ Shops there need semicolons; the others keep their commas.

   ✢ developer 14:06
   │ I'll start with how the writer quotes a field today.

   │ The separator is an argument of the writer, so that's one line. The
   │ quotes are the real work: an address has commas in it.
     · 2 edits · 3 commands · 9 reads
   ✢ working…

   ▌ you 14:20 · developer reads it when its run ends
   ▌ Keep the comma for the API: only the download changes.

────────────────────────────────────────────────────────────────────────────────
   Write to developer: it reads it when its run ends · @ another bot
────────────────────────────────────────────────────────────────────────────────
   tab write   ^c stop   v steps   esc board   o open run       ● Forge is on
```

With an ask, which stands where it stands in the chat:

```
   forge   chat  board  files  factory  settings     ◆ 1 waiting   csv-export
─────────────────━━━━━──────────────────────────────────────────────────────────
   #83 Semicolons, not commas
   in progress · ✢ developer · then #84 starts
   … what it asks for is above · home

   ▌ you 14:20 · developer reads it when its run ends
   ▌ Keep the comma for the API: only the download changes.

     ◆ developer wants to run a command
     $ cargo test -p export --locked
     in       /code/shop
     reason   check the quotes against the files shops have now
       1  allow once
       2  allow for this run · recommended
       3  always allow `cargo test …` for developer, on this Mac
       4  always allow, and share with the team · proposes developer's
          bot.toml
       n  deny
       e  edit the command first
────────────────────────────────────────────────────────────────────────────────
   Write to developer: it reads it when its run ends · @ another bot
────────────────────────────────────────────────────────────────────────────────
   ↑/↓ pick   1–4 allow   n deny   e edit command   esc later   ● Forge is on
```

Its run ended while you read. Nothing you read goes, and your message has been read:

```
   ✢ developer 14:06
   │ I'll start with how the writer quotes a field today.

   │ The separator is an argument of the writer, so that's one line. The
   │ quotes are the real work: an address has commas in it.
     · 2 edits · 3 commands · 9 reads

   ▌ you 14:20
   ▌ Keep the comma for the API: only the download changes.


────────────────────────────────────────────────────────────────────────────────
   Write to developer, and it works on · @ another bot
────────────────────────────────────────────────────────────────────────────────
   tab write   v steps   esc board   o open run   / commands    ● Forge is on
```

A click on its line opens the steps, as for a run that goes, and the next one folds it to its last
message, the line still on its row:

```
   #83 Semicolons, not commas
   in progress · ✢ developer · then #84 starts



   ✹ lead 14:03
   │ Excel in German and Norwegian opens a CSV with commas as one column.
   │ Shops there need semicolons; the others keep their commas.

   ✢ developer 14:08
   │ The separator is an argument of the writer, so that's one line. The
   │ quotes are the real work: an address has commas in it.
     · 1 earlier message · 2 edits · 3 commands · 9 reads

   ▌ you 14:20
   ▌ Keep the comma for the API: only the download changes.
```

### c. A run ended, and one before it

```
   forge   chat  board  files  factory  settings     ◆ 0 waiting   csv-export
─────────────────━━━━━──────────────────────────────────────────────────────────
   #80 Export endpoint GET /orders.csv
   in progress · ✢ developer · then #83 starts
   … what it asks for is above · home
   │ • It streams: a shop may have 200,000 orders
   │ • Only the shop's owner may call it

   ✢ developer 11:52
   │ The endpoint works, and streams: 200k rows take 3 s and 40 MB. Dates are
   │ written as 2026-12-25.
     · 6 earlier messages · 4 edits · 5 commands · 31 reads · 1 failed

   ▌ you 13:10
   ▌ Dates as the shop writes them, please: 25.12.2026.

   ✢ developer 13:34
   │ Dates follow the shop's country now, and so do decimal commas. The tests
   │ cover four countries. `cargo test -p export` passes.
     · 2 earlier messages · 2 edits · 2 commands · 8 reads
────────────────────────────────────────────────────────────────────────────────
   Write to developer, and it works on · @ another bot
────────────────────────────────────────────────────────────────────────────────
   ↑/↓ scroll   tab write   v steps   esc board   o open run    ● Forge is on
```

The first run opened, by a click on its line. The line stays on its row, and what was folded stands
above it:

```
   #80 Export endpoint GET /orders.csv
   in progress · ✢ developer · then #83 starts
   … what it asks for is above · home
   │ The test's shop had no country. I gave it one; the code was right.

     run      cargo test -p export

   │ The endpoint works, and streams: 200k rows take 3 s and 40 MB. Dates are
   │ written as 2026-12-25.
     · 6 earlier messages · 4 edits · 5 commands · 31 reads · 1 failed

   ▌ you 13:10
```

120×40, where the whole card is in view. The rows left out are blank to the prompt:

```
   forge   chat  board  files  factory  settings                                      ◆ 0 waiting   acme / csv-export
─────────────────━━━━━──────────────────────────────────────────────────────────────────────────────────────────────────

   #80 Export endpoint GET /orders.csv
   in progress · ✢ developer · then #83 starts

   ✹ lead 09:05
   │ Shops ask for their orders in a file their bookkeeping can open. GET /orders.csv gives the owner the
   │ orders of a month.
   │
   │ • It streams: a shop may have 200,000 orders
   │ • Only the shop's owner may call it

   ✢ developer 11:52
   │ The endpoint works, and streams: 200k rows take 3 s and 40 MB. Dates are written as 2026-12-25.
     · 6 earlier messages · 4 edits · 5 commands · 31 reads · 1 failed

   ▌ you 13:10
   ▌ Dates as the shop writes them, please: 25.12.2026.

   ✢ developer 13:34
   │ Dates follow the shop's country now, and so do decimal commas. The tests cover four countries.
   │ `cargo test -p export` passes.
     · 2 earlier messages · 2 edits · 2 commands · 8 reads

────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────

   Write to developer, and it works on · @ another bot

────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────
   tab write   ⇧tab hide   v steps   esc board   o open run   / commands   ! shell     ● Forge is on · no bot working
```

### d. Failed, and stopped

Forge's line stands right under the run it's about. The rest of the page is as in c.

```
   ✢ developer 14:31
   │ I'll run the whole suite once more before I write it up.
     · 3 earlier messages · 1 edit · 4 commands
     × failed 14:52 · its budget of 2 hours is used up
```

```
   ✢ developer 14:31
   │ I'll run the whole suite once more before I write it up.
     · 3 earlier messages · 1 edit · 4 commands
     ■ stopped 14:40
```

One that wrote nothing has its bot's head, with the time it started:

```
   ✢ developer 14:05
     · 3 reads
     × failed 14:40 · claude exited with 1
```

### e. A long text over a long conversation

What beats what when the card opens:

1. An ask that waits, whole.
2. The newest message.
3. What the card asks for, but only while no run of it has started. The card then opens at its top.

`home` goes to what it asks for, `end` to the newest. While you're at the top:

```
   forge   chat  board  files  factory  settings     ◆ 0 waiting   csv-export
─────────────────━━━━━──────────────────────────────────────────────────────────
   #83 Semicolons, not commas
   in progress · ✢ developer · then #84 starts

   ✹ lead 14:03
   │ Excel in German and Norwegian opens a CSV with commas as one column.
   │ Shops there need semicolons; the others keep their commas.
   │
   │ Where it goes wrong today
   │ • An address has a comma in it, and the rest of its row moves over
   │ • A note with a line break starts a new row
   │ • A price of 1.200,50 is read as two numbers
   │
   │ What it should do
   │ • Take the separator from the shop's country
   │ • Quote a field only where it needs it
   │ • Keep the API's own CSV as it is, as others read it
   │
   │ Try it with
─────────────────────────────────────────────────────── ↓ newer messages end ───
   Write to developer: it reads it when its run ends · @ another bot
────────────────────────────────────────────────────────────────────────────────
   ↑/↓ scroll   tab write   ^c stop   v steps   esc board   o open run   ● on
```

### f. Beside the board's columns

It isn't shown there today, at any width: `⏎` gives an open card the whole page, and under the columns
stand a few rows about the picked one. Both stay so.

### The rules

**The top, which doesn't scroll**
- **Title:** `strong`, from column 4. It wraps and is never cut.
- **Facts:** one line under it, `muted`, with a bot's spark and name in its hue and card numbers as
  links. In this order: column, bot, `waits for #83`, `then #84 starts`, workflow, priority unless it's
  normal, labels, due. It wraps. Only the labels are cut where it would take more than 3 rows, and `v`
  shows them whole. A card with no bot says `no bot`.
- **Then one blank row.** While the card's first message is out of view it says
  `… what it asks for is above · home`, muted. A click goes there.
- From 30 rows up there's a blank row over the title, as in the chat.

**The text under it**
- It's drawn with the chat's own rows, gaps and measure. The head over what the card asks for names who
  wrote it as it stands now, and when, so a bot's change is never drawn as yours.
- **A run that has ended** is its last message and one line: `· 6 earlier messages · 4 edits ·
  5 commands · 31 reads · 1 failed`. Without room for that it's
  `· 6 earlier messages · 42 steps · 1 failed`. A run with one message has no `earlier messages`.
- **Opened,** a run is drawn as details draw it. Everything opens above the line, and the line keeps its
  row on screen. A click opens one run, `v` opens all.
- **A run that goes** shows all its messages. If it ends while its card is open, it stays open until you
  leave the card, so nothing you're reading goes away.
- **Your message to a bot at work** stands last until it's read, and then stays where it is. After a stop
  or a failure its head says `developer reads it when it works on`.
- **How a run ended** is Forge's line on the text's edge: `×` and `failed` in `bad`, `■` and `stopped` in
  `bad`, the rest `muted`. A long reason wraps, set in by 2. A run that ended by itself has no such line:
  its last message says it, and from step 4 on the ask does.
- **Who moved or changed the card** shows with `v` only, as Forge's notices in their time.
  `comments 3` and `activity` go as headings.

**The prompt**

| The card | It says | Its rule, while you write |
|---|---|---|
| In Backlog or waiting in Ready | `Leave a note: developer reads it once the card starts · @ a bot to ask it` | `a note: it starts nobody` |
| Done | `Leave a note: it starts nobody · @ a bot to ask it` | `a note: it starts nobody` |
| Begun, and nobody's at work | `Write to developer, and it works on · @ another bot` | `developer works on` |
| At work | `Write to developer: it reads it when its run ends · @ another bot` | `developer reads it when its run ends` |

- With no bot on a card that hasn't begun it's `its bot reads it`. On one that has begun, the lead
  stands in the bot's place.
- One `⏎` sends each of these, as the rule has said what it does. Naming a bot is confirmed as today.
- The card's number at the right end of the rule goes on this page: the title says it.
- Where it doesn't fit, `· @ …` goes first.

**60×20:** the same. The facts take two rows more often, and `v steps` and `o open run` leave the footer
before `esc board`.
**Loading:** `loading what was said…`, muted, under the facts, until all of the card is here. **Nothing said
yet:** what the card asks for alone. **No text at all:** `It has only its title.`, muted.

### What the build does, and which sentences change

The page draws the chat's rows from a place instead of from the open channel. The top gets two fixed
parts, and the card's text gets a spot of its own, so older messages that load under it move nothing.
A run's messages that are folded stay in the flow without rows, so a place at one of them holds. `c`,
its line and the comment's confirm row go.

**DESIGN.md**
- **Components, new:** "**A card's page:** its title and one line of facts stay at the top. What it asks for
  is the first message under them, and all that was said and done on it follows, drawn as in the chat. It
  opens at the newest message, or at its top while no run has started."
- **Tool call,** after "for all it did there, edits first": ". A run that has ended stands as its last
  message, and the line under it counts the others too: `· 6 earlier messages · 4 edits · 1 failed`.
  Opened, all of it stands above that line, which keeps its row."
- **What the prompt's rule says,** at "At the right, in bold": add "On a card's own page it isn't there: the
  title says it."

**Spec**
- **§17.2, board:** "What stays yours by key is a comment (`c`), the stops …" becomes "What stays yours by
  key are the stops …". Add: "An open card has a prompt that writes on the card, and says before you send
  whether it starts somebody."
- **§17.3:** the row `comment | c` goes from the table of keys. Add `home` / `end`: "a card's text / its
  newest message".

**Decided, and Onur may want otherwise:** a card that has begun opens at its newest message and not at what
it asks for; a stop starts nobody, also with a message of yours waiting.

## 2. The sidebar

Since card #147 it stands beside a project's chat only, and has its two lists alone. The rows `◆ waiting`, `# all`
and `12 quiet` and the page of the quiet ones are gone: Travis is a tab, what waits is a part of it, and the quiet
ones are listed under all projects (project-page-screens.md, part 2). The sidebar itself goes with card #148.

Three of them at 80×24, each 26 columns wide. From the left: one project with `# all` picked;
`csv-export` picked among three; `refunds` picked among fifteen.

```
   ◆ waiting              │   ◆ waiting              │   ◆ waiting              │
   # all                  │   # all                  │   # all                  │
                          │                          │                          │
   projects               │   projects               │   projects               │
   shop          3 left   │   shop          8 left   │   shop          8 left   │
                          │   csv-export    3 left   │   refunds       1 left   │
   bots                   │   ios-pairing asks you   │   customer-por… 3 left   │
    ✹  Travis             │   12 quiet               │   accounting… asks you   │
   ·✢· developer on #61   │                          │   ↓ 11 more   asks you   │
    ❋  qa                 │   its bots               │   12 quiet               │
    ✽  reviewer           │    ✹  Travis             │                          │
    ✺  designer           │    ✢  developer  ◆ #83   │   its bots               │
                          │    ❋  qa                 │    ✹  Travis             │
                          │    ✺  designer           │   ·✢· developer on #61   │
                          │                          │   ·✢· ios-deve… on #83   │
                          │                          │    ❋  qa                 │
                          │                          │    ✽  reviewer           │
                          │                          │   ↓ 4 more               │
```

Cut on both sides, with one that asks you out of view:

```
   projects               │
   tax-reports            │
   ios-pairing   4 left   │
   p-8           8 left   │
   p-7           7 left   │
   ↑ 5 · ↓ 6   asks you   │
   12 quiet               │
```

**The quiet ones.** `12 quiet` is a row you go to, as `◆ waiting` is. The page beside it then lists
them, the last written in first, with what the picked one was about under them:

```
   forge   chat  board  files  factory  settings           ◆ 3 waiting   acme
───────────━━━━─────────────────────────────────────────────────────────────────
   ◆ waiting              │     › csv-import                         dec 18
   # all                  │       checkout-retry                     dec 17
                          │       new-shop-page                      dec 16
   projects               │       order-search                       dec 15
   shop          8 left   │       invoices                           dec 14
   csv-export    3 left   │       a-second-warehouse-for-the-nordic… dec 13
   ios-pairing asks you   │       vat-2026                           dec 12
 › 12 quiet               │       stock-alerts                       dec 11
                          │       faster-start                       dec 10
   its bots               │       gift-wrap                           dec 9
    ✹  Travis             │       dark-emails                         dec 8
   ·✢· ios-deve… on #91   │       first-shop                          dec 7
                          │
                          │     Shops bring their orders from another
                          │     system as a CSV file. Nothing is written
                          │     until the shop has seen what would change.
```

`⏎` steps into the list, `↑/↓` pick, `⏎` opens that project's chat, `esc` steps back out. The project you open
has its row above `12 quiet` for as long as you're in it, and keeps it if something is written there.
There's nothing to fold up again.

### The rules

- **Order:** the main project, then the others in the order they were made, newest first. A row never
  moves because something was written.
- **A project's row:** its name in `text`, then at the right edge `8 left` in `muted` or `asks you` in the
  accent. The project you're in keeps its count: its chat says what it asks. With no card open there's no
  count. One blank cell at least stands between the two, and the name gives way with `…`.
- **The heading over the bots** is `its bots` for a project and `bots` for `# all`, which lists every bot.
- **A bot has one line at every size.** The two-line form goes, so the list never jumps. At its right edge
  stands what it's on: `on #83` in `good` while it works there, `◆ #83` in the accent while it asks you
  there. A card's number is never cut: the name gives way. The other words (`working`, `queued`,
  `asking you`, `interrupted`) stay as they are, and give way to the name as today.
- **Too many rows:** the projects and the bots are cut each by itself, so the bots of what's picked stay in
  view. The bots get half of the rows under `# all` at most, and what either doesn't use goes to the
  other. The last row of a cut list counts the rest, `↑ 2 more · ↓ 8 more`. It ends in `asks you` if a
  project out of view does. `12 quiet` stands under that row and isn't cut.
- **The picked row** is lit across, and marked `›` while you navigate, as now.
- **120:** 30 columns, so a name has 4 cells more.
- **Under 64 columns** there's no sidebar, as now. `esc` then `↑`/`↓` go through the same rows.
- **No quiet project:** no such row. **Projects not loaded:** `loading…`, muted, under `projects`.

**Agreed with designer as it was built** (card #123):
- A project where something waits for you is never quiet.
- **A bot's own chat** opens over what's picked, which stays picked: its name turns bold, and its row says
  `asks you` if something waits there.
- **Waiting and the quiet ones** open over what's picked too, and its name is bold there as well.
- **Cut on both sides with one that asks,** the counts are written in short, `↑ 5 · ↓ 6   asks you`. In less
  room the counts go, `asks you` never. The bots' count never ends in it.
- **A bot's notes** (`working · 1 note`) go whole before its word gives way, and aren't said beside a card's
  number.
- **No project at all:** no heading either.
- **The bots' half** counts their heading and the blank row over it, and an odd row is the projects'.
- **`^j`/`^k`** go through the chats alone, from Waiting and the quiet ones to the nearest one that way.
- **The quiet ones** have the day each was last used, at the right edge, or was made. If the last one wakes
  while you're there, the chat you came from is back. If the picked one does, the next takes its place, and
  `⏎` opens it only once it has been on screen long enough to be seen.

### What the build does, and which sentences change

The list becomes two, each with its own window. The page of quiet projects takes Waiting's list and
keys. The sidebar needs from forged each project's open cards, whether something waits there, and the
card of a bot's run.

**DESIGN.md**
- **Layout, new after "Two panes side by side":** "**The sidebar** has two lists, the projects and the bots of
  what's picked, and each is cut by itself and counts its rest in its last row. What a row says of its
  name stands at the right edge. The name gives way to a count or a card's number."

**Spec**
- **§17.2, chat:** "sidebar with ◆ waiting, channels (…)" becomes "sidebar with ◆ waiting, `# all`, the
  projects, each with how many of its cards are left or that it asks you, `N quiet`, which opens the
  others' list, then the bots of what's picked, each with the card it's on".

**Decided, and Onur may want otherwise:** the quiet ones open as a page; `# all` lists every bot.

## 3. A project's chat

80×24, with Forge's lines, which aren't built. The rest is as it's printed:

```
   forge   chat  board  files  factory  settings           ◆ 3 waiting   acme
───────────━━━━─────────────────────────────────────────────────────────────────
   ◆ waiting              │   Customers can export their orders as CSV, so
   # all                  │   that their bookkeeping opens them without… more
                          │
   projects               │   ▌ you 14:02
   shop          8 left   │   ▌ semicolons, not commas: Excel needs them here
   csv-export    3 left   │
   ios-pairing asks you   │   ✹ Travis 14:03
   12 quiet               │   │ I put it on #83 ◆. #80 ✓ isn't touched by it.
                          │     · 3 steps
   its bots               │
    ✹  Travis             │     ✓ #80 done · ✢ developer
    ✢  developer  ◆ #83   │   │ Exports 200k rows in 3 s.
    ❋  qa                 │     ◆ #82 finished · ❋ qa
    ✺  designer           │   │ The header row is missing.
                          │     ! #84 can't start · it has no bot
                          │
                          │     ◆ developer asks you on #83
                          │
────────────────────────────────────────────────────────────────────────────────
   Ask Travis for something · @ another bot · / commands · ! shell
────────────────────────────────────────────────────────────────────────────────
   ⏎ send   esc screens, projects   ↑ your last message         ● Forge is on
```

120×40. The rows left out are blank to the prompt:

```
   forge   chat  board  files  factory  settings                                                   ◆ 3 waiting   acme
───────────━━━━─────────────────────────────────────────────────────────────────────────────────────────────────────────
                              │
   ◆ waiting                  │   Customers can export their orders as CSV, so that their bookkeeping opens them
   # all                      │   without work by hand. It begins with one shop's orders of a month, and a… more
                              │
   projects                   │   ▌ you 14:02
   shop              8 left   │   ▌ semicolons, not commas: Excel needs them here
   csv-export        3 left   │
   ios-pairing     asks you   │   ✹ Travis 14:03
   12 quiet                   │   │ I put it on #83 ◆. #80 ✓ isn't touched by it.
                              │     · 3 steps
   its bots                   │
    ✹  Travis                 │     ✓ #80 done · ✢ developer
    ✢  developer      ◆ #83   │   │ Exports 200k rows in 3 s.
    ❋  qa                     │     ◆ #82 finished · ❋ qa
    ✺  designer               │   │ The header row is missing.
                              │     ! #84 can't start · it has no bot
                              │
                              │     ◆ developer asks you on #83
                              │
```

What it's about, whole, at 80×24:

```
   ◆ waiting              │   Customers can export their orders as CSV, so
   # all                  │   that their bookkeeping opens them without work
                          │   by hand. It begins with one shop's orders of a
   projects               │   month, and an accountant in Oslo and one in
   shop          8 left   │   Berlin try each version before it's out.
   csv-export    3 left   │
   ios-pairing asks you   │   ▌ you 14:02
```

At 60×20, without a sidebar:

```
   csv-export   with Travis, developer, qa, designer
   Customers can export their orders as CSV, so that
   their bookkeeping opens them without work by han… more

   ▌ you 14:02
```

After `^c` while developer works on #83:

```
                          │   ✹ Travis 14:03
                          │   │ I put it on #83. #80 isn't touched by it.
                          │     ■ stopped 14:40
                          │
                          │     forge 14:40 · Stopped here. developer is
                          │       still on #83.
```

The other two of Forge's lines:

```
     × #83 failed · its budget of 2 hours is used up
     ■ #83 stopped
```

### The rules

**The top**
- What the project is about, in `text`, on the first two rows at most. There's no name over it: the
  sidebar's lit row has it. Where there's no sidebar (under 64 columns) the name stands over it, bold.
- **Longer than two rows,** the second ends in `…` and a muted `more`. A click shows it whole and another
  folds it. `/details` shows it whole too. Whole, it takes what it needs and leaves the messages 5 rows at
  least.
- `# all` has nothing there, and its messages start on the first row.

**Forge's lines**
- They stand on the text's edge, without a time and without `forge`. The sign and the state's word are in
  the state's color: `✓ done` in `good`, `◆ finished` in the accent, `× failed`, `■ stopped` and
  `! can't start` in `bad`. The number is a link. The rest is `muted`.
- **The bot's sentence** is the row under it, behind the muted `│` that all of a bot's words have. It's the
  first sentence of its last message, on two rows at most, then `…`. In projects.md it stands on Forge's own
  line, where only a name parts the two.
- Lines that follow one another have no blank row between them, as Forge's notices.
- **One line a card.** A new state takes the old line away and stands where it belongs in time. With
  details on they all stay, each with its time.
- **`◆ developer asks you on #83`** is always last, one row for each card that asks, with a blank row above.
  `◆` and `asks you` are in the accent. It goes when it's answered.
- A long reason wraps, set in by 2.

**The prompt:** `Ask Travis for something · @ another bot · / commands · ! shell`. A message that names a bot
and a card of its own goes to the card, and the rule says so before you send:
`goes to #82, and starts developer · ⏎ start · esc edit`.

**`^c`** is there while a run goes in this chat. After it, a notice names who's still at work:
`forge 14:40 · Stopped here. developer is still on #83.`

**The header** names the factory alone in the chat, since the sidebar names the project.

**Nothing said yet:** `Nothing here yet.`, muted. `# all` adds `@all asks every bot.` While a form is open
it isn't said.

**Agreed with designer as it was built** (card #123):
- **A bot's own chat** has what the bot does in the same place, in the same way. A bot with no row in the
  sidebar has its name over it, bold.
- **Without a sidebar** the name of a project has `with Travis, developer, qa` after it, muted and cut with
  `…`; the name gives way last. One blank row stands under it, also for `# all`.
- **Whole,** the text has no word at its end, and a click anywhere on it folds it; dragging over it doesn't.
  After `/details` it's as details are until the next click. Too long to be whole it's cut with `…`. Where
  opening it would show no more, and while an ask or a form has the room, it doesn't say `more`.
- **The notice after `^c`** comes once the run has stopped. It names the bots at work now on a card of this
  project, with `# all` on any, and in a bot's chat that bot. With none at work, or if the run ended by
  itself first, there's none.
- **On the rule** a run's project (` in csv-export`) is left out only in that project's own chat.

### What the build does, and which sentences change

A kind of row in the chat that forged keeps by card and not by message, with its state, its reason and
its bot's sentence. The name's row goes where the sidebar shows. The notice `run #1 ended` goes.

**DESIGN.md**
- **Components, new after "Message":** "**Forge's line about a card:** a sign, the number and a word on the
  text's edge, `✓ #80 done · ✢ developer`, and under it, behind the `│` of a bot's words, the first sentence
  of what its bot wrote last. One line a card. What asks you stands last in the chat."
- **Under a page:** "In a channel it names the bot that answers a message without `@` (`Ask lead for
  something …`)" becomes "In a project and in `# all` it names Travis (`Ask Travis for something …`)". The
  lead is shown by its name, every other bot by its id.

**Spec**
- **§17.1, "Overview first":** add "A project's chat has one line for each card whose work ended, failed,
  stopped or can't start, and one for each card that asks you."
- **§17.2:** the channel's name and its bots over the messages go where the sidebar shows them.

**Decided, and Onur may want otherwise:** the bot's sentence takes a row of its own, so a card takes two.

## 4. `# all`, with cards named in it

80×24, right of the sidebar. At 120 the same words take two rows:

```
│   ▌ you 15:10
│   ▌ how's it going? and we need a dark mode
│
│   ✹ Travis 15:11
│   │ I made #102 ○ for it, in shop. In csv-export,
│   │ #80 ✓ is done, #82 ◆ needs your word, and
│   │ #83 ● goes on. #61 × broke off this morning:
│   │ its budget was used up.
│     · 4 steps
```

| Mark | The card | Style |
|---|---|---|
| `○` | hasn't begun: in Backlog, or waits in Ready | `muted` |
| `●` | a bot is on it, or about to be | `good` |
| `◆` | waits for you: an ask, or finished | accent |
| `✓` | is done | `good` |
| `×` | failed | `bad` |
| `■` | was stopped or interrupted | `bad` |
| `!` | can't start | `bad` |

- **They read without color:** seven shapes, the ones the board and the runs have for the same states.
- **One cell each, after one blank cell that can't wrap.** Every state has one, so a message never wraps
  anew because a card moved on. A card Forge doesn't know has none, and its number is no link.
- **Once in a message,** at the first place it names the card.
- **In a bot's messages only.** Yours stay as you wrote them, and an ask is never touched. Code isn't
  either.
- The number alone is underlined and takes the click. The mark is Forge's, and the first one after a
  card's number always is: a `✓` that a bot types itself comes after it.

### What the build does, and which sentences change

The marks go in before the words are wrapped, and the rows kept of a message are kept by its cards'
states. The TUI has the states of the shown board only, so forged has to send those of every card a
message names, and tell of their changes.

**DESIGN.md**
- **Components, new:** "**A card's number in a bot's message** has its state after it, in one cell: `#80 ✓`. It's
  the one status without a word: the card, a click away, has it."

**Spec**
- **§17.1,** after "Every status uses a glyph and a word, never color alone": "but for a card's number in a
  message, which has the glyph alone".

**Decided, and Onur may want otherwise:** `◆` stands both for a card that asks and for one that's finished,
since both wait for you.

## 5. The board

**`csv-export` picked,** 80×24:

```
   forge   chat  board  files  factory  settings           ◆ 3 waiting   acme
─────────────────━━━━━──────────────────────────────────────────────────────────
   all 15   shop 8   csv-export   ios-pairing 4
   ‹ ready 1                  in progress 2              review 0 ›
   starts a card's bot
   #84 Export button on     › #83 Semicolons, not
       the orders page            commas
    ✢  waits for #83           ✢  ◆ asks you
                              #82 Check the file in
                                  Excel
                               ❋  qa · ◆ finished




────────────────────────────────────────────────────────────────────────────────
   about       Excel in German and Norwegian opens a CSV with commas as one
               column. Shops there get semicolons.
   for         developer
   then        #84 starts when #83 is done
────────────────────────────────────────────────────────────────────────────────
   Ask Travis about #83 · @ another bot
────────────────────────────────────────────────────────────────────────────────
   ←/→ column   ↑/↓ card   p project   ⏎ open   tab ask   esc screens    ● on
```

**`# all` picked,** 80×24. Each card has its project's name as its last row:

```
   forge   chat  board  files  factory  settings           ◆ 3 waiting   acme
─────────────────━━━━━──────────────────────────────────────────────────────────
   all   shop 8   csv-export 3   ios-pairing 4
   ‹ ready 3                  in progress 4              review 0 ›
   starts a card's bot
   #84 Export button on     › #83 Semicolons, not co…
       the orders page         ✢  ◆ asks you
    ✢  waits for #83              csv-export
       csv-export             #82 Check the file in …
   #103 Faster search          ❋  qa · ◆ finished
    ✢  ● queued                   csv-export
       shop                   #91 Pair over the same…
   #92 Unpair a lost phone    ·✢· ● working
    ✶  waits for #91              ios-pairing
       ios-pairing            1 more
────────────────────────────────────────────────────────────────────────────────
   #83 Semicolons, not commas
   about       Excel in German and Norwegian opens a CSV with commas as one …
   for         developer
   then        #84 starts when #83 is done
────────────────────────────────────────────────────────────────────────────────
   Ask Travis about #83 · @ another bot
────────────────────────────────────────────────────────────────────────────────
   ←/→ column   ↑/↓ card   p project   ⏎ open   tab ask   esc screens    ● on
```

120×40:

```
   forge   chat  board  files  factory  settings                                                   ◆ 3 waiting   acme
─────────────────━━━━━──────────────────────────────────────────────────────────────────────────────────────────────────

   all   shop 8   csv-export 3   ios-pairing 4

   backlog 2               ready 3                 in progress 4           review 0                done 2
                           starts a card's bot

   #97 A month's orders    #84 Export button on  › #83 Semicolons, not                             #80 Export endpoint
    ✢  developer               the orders page         commas                                          GET /orders.csv
       csv-export           ✢  waits for #83        ✢  ◆ asks you                                   ✢  developer
                               csv-export              csv-export                                      csv-export
   #102 Dark mode
    ✺  designer            #103 Faster search      #82 Check the file                              #88 Pair once, keep
       shop                 ✢  ● queued                in Excel                                        it paired
                               shop                 ❋  qa · ◆ finished                              ✶  ios-developer
                                                       csv-export                                      ios-pairing
                           #92 Unpair a lost
                               phone               #91 Pair over the
                            ✶  waits for #91           same network
                               ios-pairing         ·✢· ● working
                                                       ios-pairing

                                                   #61 Retry a payment
                                                    ✢  × failed
                                                       shop

────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────

   about       Excel in German and Norwegian opens a CSV with commas as one column. Shops there get semicolons.
   for         developer
   then        #84 starts when #83 is done


────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────

   Ask Travis about #83 · @ another bot

────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────
   ←/→ column   ↑/↓ card   p project   ⏎ open   tab ask   esc screens   o open run      ● Forge is on · 1 bot working
```

### The rules

- **The row of boards** stays, with `all` first. The one that's picked is bold and has no count: its columns
  have theirs. The others count their open cards, as the sidebar does. Where they don't all fit it's
  `csv-export · 3 of 16`, as today.
- **What's picked is one thing in Forge.** `p` on the board changes it in the chat too, and the other way
  round.
- **A project's name on a card** is its last row, `muted`, under the title's words. It's there only with `all`
  picked. The name is cut with `…` in a narrow column.
- **`all` has the five usual columns.** A card from a project with columns of its own stands in the one its
  column acts as.
- **Too little height:** titles go to one row first, as now.
- **A card whose run ended says `◆ finished`** in the accent, in place of `✓ completed`. In Done it says
  nothing: the column does.
- **`p` is called `project`, and `o` stands after `esc`,** so 80 columns keep the way out.
- **A project with no card:** the prompt says `Ask Travis for a card · @ another bot`, as today.

**Agreed with designer as it was built** (card #123):
- **A column of `all`** says under its name only what it starts in every project, and what's off in every
  one.
- **The row of boards** leaves the quiet ones out, but for a picked one, and `3 of 16` counts what `p` goes
  through.
- **Another project's card** that you open changes nothing in what's picked. The header names its project,
  and `esc` says where it goes back to.
- **In Done** the rows under the columns may say `✓ run #152 finished`. The page of the runs keeps
  `✓ completed`.

### What the build does, and which sentences change

forged gives one board with every project's cards, each with its project. `card_rows` gets one more row,
and `p` steps through `all` too.

**DESIGN.md**
- **The board's columns:** add "With every project's cards on it, a card's last row is its project's name,
  muted."

**Spec**
- **§17.2, board:** "`p` the next project's board" becomes "`p` the next project's board, or all of them in one.
  What's picked there is picked in the chat too". After "Each card is two lines": ", or three with all
  projects, the last its project's name".

**Decided, and Onur may want otherwise:** cards of one project aren't kept together in a column. They stand in
the board's order.

## 6. "#80 is finished: done?"

**On the card,** 80×24. What the bot said is the message above, so the ask doesn't say it again:

```
   forge   chat  board  files  factory  settings     ◆ 1 waiting   csv-export
─────────────────━━━━━──────────────────────────────────────────────────────────
   #80 Export endpoint GET /orders.csv
   in progress · ✢ developer · then #83 starts
   … what it asks for is above · home

   ▌ you 13:10
   ▌ Dates as the shop writes them, please: 25.12.2026.

   ✢ developer 13:34
   │ Dates follow the shop's country now, and so do decimal commas. The tests
   │ cover four countries. `cargo test -p export` passes.
     · 2 earlier messages · 2 edits · 2 commands · 8 reads

     ◆ #80 is finished: done?
     edited   crates/export/src/csv.rs  +84 -3
              crates/export/src/date.rs  +31 -0
              crates/export/tests/csv.rs  +41 -2
       y  done · starts developer on #83
       n  not done · say what's missing, and developer works on
────────────────────────────────────────────────────────────────────────────────
   Write to developer, and it works on · @ another bot
────────────────────────────────────────────────────────────────────────────────
   ↑/↓ pick   y done   n not done   esc later  ● Forge is on · no bot working
```

After `n` the keys are in the prompt, under the same page:

```
     ◆ #80 is finished: done?
     edited   crates/export/src/csv.rs  +84 -3
              crates/export/src/date.rs  +31 -0
              crates/export/tests/csv.rs  +41 -2
       y  done · starts developer on #83
       n  not done · say what's missing, and developer works on
── not done: developer works on with what you write ────────────────────────────
   What's missing?
────────────────────────────────────────────────────────────────────────────────
   ⏎ send   esc back to the page   ⇧tab hide   ● Forge is on · no bot working
```

**In Waiting,** 80×24. The bot's message stands over the ask, as a mention's does:

```
   forge   chat  board  files  factory  settings           ◆ 2 waiting   acme
───────────━━━━─────────────────────────────────────────────────────────────────
 › ◆ waiting              │     › done?        #80 Export endpo…  developer
                          │       mention      mentioned you in…  developer
   channels               │
   # all                  │   ✢ developer 13:34
                          │   │ Dates follow the shop's country now, and so
   bots                   │   │ do decimal commas. The tests cover four
    ✹  lead               │   │ countries. `cargo test -p export` passes.
    ✢  developer          │
    ❋  qa                 │     ◆ #80 is finished: done?
                          │     edited   crates/export/src/csv.rs  +84 -3
                          │              crates/export/src/date.rs  +31 -0
                          │              crates/export/tests/csv.rs  +41 -2
                          │       y  done · starts developer on #83
                          │       n  not done · say what's missing, and
                          │          developer works on
                          │
                          │
                          │
                          │
                          │
────────────────────────────────────────────────────────────────────────────────
   ↑/↓ item   tab pick   y done   n not done   esc back to the chat      ● on
```

The sidebar is today's until part 2 is built. In a wider terminal the footer names `o its card` too.

At 120×40 the rows are the same, with the ask card's blank rows between its parts.

### The rules

- **`y`** says what it starts: `done · starts developer on #83`, every bot and card by name, wrapped and never
  cut. If it starts nothing it's `done`.
- **`n`** opens the card, from Waiting too, with the keys in its prompt. Nothing is sent without words. `esc`
  leaves the ask as it was. The ask stays drawn above the prompt while you write, with nothing picked. Any
  message of yours on a finished card that names nobody does the same as `n`.
- **`edited`** is the files the run changed with its edit tools, each with its lines in and out, in the box,
  uncolored. That's why it isn't called `changed`: a command may have changed more, and the line of
  steps over it counts the commands. Five files, then `⋯ 4 more files: forge approval show 31 shows them`.
  With none it's `edited   no files`.
- **A message too long for Waiting** is cut from its end, as a mention's is, and a line says how much is left
  and that `o` opens the card. Where not even its first row fits, `⋯ its message: o opens card #80` stands
  right above the ask, with no blank row between. The message never cuts an ask that fits whole: the line takes
  a blank row if there is one, and is left out if there isn't. An ask too tall for the page is cut anyway, with
  its own line that counts the rest. There the line takes one more row of the ask's box, but never one of its
  title, a `!` line or its answers: where it would, it's left out.
- **If the run had read content from outside,** `! developer had read content from outside` stands under the
  title, in `bad`, after the line that says what has changed.
- **If the card or what it starts has changed,** your answer isn't taken, and the ask comes again with
  `! What it starts has changed since. This is how it is now.` under its title, in `bad`.
- **The kind in Waiting's list** is `done?`, and it stands before the others: it holds up the most.
- **A workflow's end** asks the same, with `#80 has gone through feature: done?`.

### What the build does, and which sentences change

A new kind of ask, made when a card's run ends by itself, with the edits of that run and what a move to
Done would start, checked again when you answer. The way Waiting shows a mention's message is used for the
bot's.

**DESIGN.md**
- **Components, new after "Mention card":** "**Done card:** `#80 is finished: done?`, the files its run edited in
  the box, then `y` with every card and bot it starts, and `n`, which hands the keys to the card's prompt. The
  bot's last message stands once, above it."

**Spec**
- **§17.2, waiting:** the kinds become "done, permission, run start, plan, gate, question, proposal, interrupted
  run".
- **§10.1:** "When the run ends, the card stays where it is and shows how the run ended; moving it on is yours"
  gets ", and Forge asks you whether it's done".

**Decided, and Onur may want otherwise:** `n` needs words. "Not done" alone would start a bot with nothing to go
on.

## 7. A plan

**In Waiting,** 80×24. A plan is taller than its room there, so its title and its answers stay and the rest is
read:

```
   forge   chat  board  files  factory  settings           ◆ 3 waiting   acme
───────────━━━━─────────────────────────────────────────────────────────────────
 › ◆ waiting              │     › plan         the project csv-exp…  Travis
   # all                  │       ↑ 2 more
                          │     ◆ Travis proposes the project csv-export
   projects               │     about    Customers can export their orders
   shop          8 left   │              as CSV, so that their bookkeeping
   ios-pairing   4 left   │              opens them without work by hand.
   12 quiet               │     bots     Travis, developer, qa, designer
                          │     in       ~/git/shop
   bots                   │     starts   1 developer · Export endpoint GET
    ✹  Travis             │                /orders.csv
   ·✢· developer on #61   │                It streams, as a shop may have
    ❋  qa                 │                200,000 orders. Only the owner
    ✽  reviewer           │                may call it.
    ✺  designer           │     waits    2 developer after 1 · Semicolons,
                          │                not commas
                          │                Excel in German and Norwegian
                          │                opens commas as one column.
                          │     … 13 more lines · pgdn
                          │       y  make it · read to its end first
                          │       n  not this · nothing is made
────────────────────────────────────────────────────────────────────────────────
   ↑/↓ item   pgup/pgdn read   o where it arose   esc back to the chat   ● on
```

After `pgdn`, at its end:

```
│     › plan         the project csv-exp…  Travis
│       ↑ 2 more
│     ◆ Travis proposes the project csv-export
│     … 13 lines above · pgup
│                opens commas as one column.
│     waits    3 developer after 2 · Export
│                button on the orders page
│                Right of the search field. It
│                downloads what the list shows.
│     waits    4 qa after 3 · Check the file in
│                Excel
│                Open an export of three shops in
│                Excel, and say what's wrong.
│     backlog  5 designer · The export's empty
│                state
│                What you see without an order.
│     backlog  6 developer · A month's orders
│                Let the owner pick the month.
│       y  make it · starts developer on card 1
│       n  not this · nothing is made
```

120×40, where all of it fits. Right of the sidebar:

```
│
│     › plan         the project csv-export                                      Travis · #all · 15:20
│       permission   run `cargo test -p shop`                                 developer · #61 · 15:02
│
│
│     ◆ Travis proposes the project csv-export
│
│
│     about    Customers can export their orders as CSV, so that their
│              bookkeeping opens them without work by hand.
│     bots     Travis, developer, qa, designer
│     in       ~/git/shop
│
│     starts   1 developer · Export endpoint GET /orders.csv
│                It streams, as a shop may have 200,000 orders. Only the owner may
│                call it.
│     waits    2 developer after 1 · Semicolons, not commas
│                Excel in German and Norwegian opens commas as one column.
│     waits    3 developer after 2 · Export button on the orders page
│                Right of the search field. It downloads what the list shows.
│     waits    4 qa after 3 · Check the file in Excel
│                Open an export of three shops in Excel, and say what's wrong.
│     backlog  5 designer · The export's empty state
│                What you see without an order.
│     backlog  6 developer · A month's orders
│                Let the owner pick the month.
│
│
│       y  make it · starts developer on card 1
│       n  not this · nothing is made
```

**When Travis had read something from outside,** 80×24. The warning stays on screen with the title and the
answers, whatever you've scrolled to:

```
│     ◆ Travis proposes the project csv-export
│     ! Travis had read something from outside:
│     nothing starts, and its cards go to
│     Backlog, marked.
│     about    Customers can export their orders
│              as CSV, so that their bookkeeping
│              opens them without work by hand.
│     bots     Travis, developer, qa, designer
│     in       ~/git/shop
│     backlog  1 developer · Export endpoint GET
│                /orders.csv
│                It streams, as a shop may have
│                200,000 orders. Only the owner
│                may call it.
│     backlog  2 developer after 1 · Semicolons,
│     … 17 more lines · pgdn
│       y  make it · read to its end first
│       n  not this · nothing is made
```

At its end `y` says `make it · starts nothing`.

### The rules

- **Everything Travis wrote is in the box,** beside Forge's muted names in their column of 9 cells: what it's
  about, and each card's title and text. All of it is there, whole.
- **A card's row** starts with Forge's words: its number in the plan, its bot, what it comes after, then `·`.
  A bot's id can't hold a `·`, so what a title says can't pass for one of them. The title is bold. Its text
  is set in by 2 under it.
- **Its name says what comes of it:** `starts` (at once, by your `y`), `waits` (starts by itself after another),
  `backlog` (an idea: it starts nothing). It's said on every card, so it's in view wherever you've scrolled.
- **The numbers are the plan's,** 1 to 20. The board's own come with your `y`.
- **The title, the warning and the answers stay.** The rest is read with `pgup/pgdn` or the wheel.
  `y` is taken once the last line was in view, and says so until then. `n` is always taken. In a room where
  all fits, there's nothing to read first.
- **`y`** names every bot it starts and on which card.
- **After `y`** the new project is picked, and its chat shows what's about it. After `n` nothing is made, and you
  tell Travis what to change where he asked.
- **A plan Forge can't make any more** (its name is taken, a bot has left) says why in `bad` over the answers,
  and has only `n`.
- **In the chat,** where it was asked, it's the same card with the same reading.

### What the build does, and which sentences change

A new kind of ask with its own part that scrolls: the ask card has no such part today, and `/install`'s form
has the rule for reading to the end. Forge works out what starts and what waits, not the bot.

**DESIGN.md**
- **Components, new after "Done card":** "**Plan card:** what Travis wrote is in the box, whole: what the project
  is about, and each card with its text, after Forge's own words for its bot and whether it starts, waits or
  goes to Backlog. Taller than its room, its title, its warning and its answers stay, the rest is read with
  `pgup/pgdn`, and `y` is taken once its end was in view."

**Spec**
- **§8.4,** after "a card too tall for the screen says how much it leaves out and what shows it": "; a plan is
  read on the card itself, and approved only once it was read to its end".
- **§17.3,** at "in Waiting the wheel steps the list only over the list": add ", and over a plan it reads the
  plan".

**Decided, and Onur may want otherwise:** you read a long plan to its end before `y` works. The other way is
`⋯ 13 more lines: forge approval show 31`, and at 80×24 almost every plan would then be approved unseen.

## 8. Without color

A project's chat, 80×24. Every word is in the same cell as in part 3. The row `csv-export` is reversed.

```
   forge   chat  board  files  factory  settings           ◆ 3 waiting   acme
───────────━━━━───────────┬─────────────────────────────────────────────────────
   ◆ waiting              │   Customers can export their orders as CSV, so
   # all                  │   that their bookkeeping opens them without… more
                          │
   projects               │   ▌ you 14:02
   shop          8 left   │   ▌ semicolons, not commas: Excel needs them here
   csv-export    3 left   │
   ios-pairing asks you   │   ✹ Travis 14:03
   12 quiet               │   │ I put it on #83 ◆. #80 ✓ isn't touched by it.
                          │     · 3 steps
   its bots               │
    ✹  Travis             │     ✓ #80 done · ✢ developer
    ✢  developer  ◆ #83   │   │ Exports 200k rows in 3 s.
    ❋  qa                 │     ◆ #82 finished · ❋ qa
    ✺  designer           │   │ The header row is missing.
                          │     ! #84 can't start · it has no bot
                          │
                          │     ◆ developer asks you on #83
                          │
──────────────────────────┴─────────────────────────────────────────────────────
   Ask Travis for something · @ another bot · / commands · ! shell
────────────────────────────────────────────────────────────────────────────────
   ⏎ send   esc screens, projects   ↑ your last message         ● Forge is on
```

- Forge's line has nothing in the marks' column and the bot's sentence has its `│`, so neither passes for the
  other.
- A bot that works has dots beside its spark and `on #83`. One that asks has none, and `◆ #83`.
- In a plan and in "done?" the box has its `│` edge, on every row that isn't Forge's:

```
│     ◆ Travis proposes the project csv-export
│   │ about    Customers can export their orders
│   │          as CSV, so that their bookkeeping
│   │          opens them without work by hand.
```

### What the build does, and which sentences change

Nothing of its own: each part's test prints it with color and without. No sentence changes, and there's
nothing in it for Onur to decide.

## Left out

- **A sign for what you haven't read** in a project's row. projects.md doesn't ask for one, and `asks you` is
  what needs you.
- **The day in a message's time.** A card lives for days, and the chat shows only the hour today. It's true of
  every chat, so it's a card of its own.
- **Opening one run by key.** The chat has no picked line to open. `v` opens all of them.
