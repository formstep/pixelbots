# The terminal with a sidebar

Drawn by designer for card #194, from the nine drawings Onur accepted on 2026-12-26
([sidebar/](sidebar/README.md)). They decide; this says the same in cells, at every size, and settles
what they left open. It's built (card #196). The decision is
[ADR 58](../../forge/knowledge/adr/0058-places-at-the-left-and-their-views-on-top.md). Since card #269 `factory` stands
under `◆ waiting` and has `knowledge` and `settings` among its views
([ADR 68](../../forge/knowledge/adr/0068-knowledge-and-settings-are-views-of-the-factory.md)); the drawings here have it so.

It takes the place of these parts of older documents:

| Document | What goes |
|---|---|
| [terminal-after-review-screens.md](terminal-after-review-screens.md) | The header with its tabs, a project's page with the rows `chat`, `files` and `about`, the title rows `shop · chat`, `shop · files` and `shop · about`, the projects page, `←/→`, and the table of keys. The rest holds: a card opened, what's in files and about, the usage page, the limit switch, a reached limit, one switch for details |
| [travis-first.md](travis-first.md), [travis-first-screens.md](travis-first-screens.md) | Travis's own tab, and what waits at the end of his chat |
| ADR 50, 53, 54 | The points that ADR 58 names |

**The faces here are stand-ins** made of three block characters each. Card #195 has the real ones. They
keep their places: 3 cells on one row, and 6 cells on two rows on a bot's page.

## The shape

- **From 110 columns** the sidebar stands at the left: 29 cells and its line. The page has the rest, so
  never less than the 80 columns every page is drawn for. It's also the width from which a list has its
  text beside it, so the terminal has one such number.
- **Under 110** it's hidden. The header then names the place, and `esc` opens the places over the whole
  screen.
- **Five columns of cards** show from 150 columns, three from 110.
- **A list with its text beside it** (files, knowledge, the factory's `activity`) needs 110 columns for the
  page alone, so a terminal of 140. Under that they stand as they do in a narrow terminal today.

## The sidebar

- **Rows, in this order:** `◆ waiting` and how many, with `factory` right under it; `projects`; `bots`. One
  blank row between two bots, whose faces would touch without it (card #254), and two between the groups, so that a
  gap in a group is never as wide as one after it (Onur, 2026-12-30: "polish the sidebar"). None after a heading, and
  none between projects, which have no faces. The headings can't be lit, and a blank row is no place: `↑/↓` pass it
  and a click on it does nothing.
- **Cells:** `›` in cell 1, a heading from cell 3, and what stands at the right ends in cell 27. Every name starts in
  cell 7. Cells 3 to 5 before it are for its mark: a bot's face, or in the middle of them the `◆` of what waits or
  the `↓` of what's below. A place without a mark has them blank.
- **Projects** stand as they do on today's projects page: the main one, then the newest, the quiet ones last.
  A project that waits for you has a `◆` before its name and `asks you` at the right; else neither. A long name is cut before that is.
- **`+ new project`** (card #130) is the last row under the projects, also when there's none yet: `+` in cell 4, the
  words from cell 7, all `muted`. It scrolls with the list, and `↓ 9 more` doesn't count it. It's there only where a
  bot may propose a project. `↑/↓` go to it as to a place, but it has no page: the one you came from stays, and
  `←/→` do nothing. While it's lit its words are `strong`, the page's place has no `›`, and the footer says `⏎ new
  project`. `⏎` or a click opens the factory's chat with `/new-project ` in the prompt, or with what you had begun
  there.
- **`factory`** has the factory's name at the right. What waits in its chat is counted by `◆ waiting`, so it says no
  `asks you`.
- **Bots** are the whole team, whatever project is lit, the lead first. Each stands by its id, the lead too,
  and without a state: the cards and the bot's page say it.
- **Too many rows:** the second blank row between the groups goes first, then the ones between bots, all at once, then
  the other between the groups.
  Then projects and bots scroll as one list under `◆ waiting` and `factory`, which stay, down to the sidebar's last row.
  That row counts the rest, `↓ 9 more`, with `asks you` at the right in the accent if a project out of view does. It
  counts projects and bots, not headings or `+` rows.
- **Nothing waits:** `◆ waiting` with a `muted` `◆` and no number. The narrow header then says nothing of it.
- **No projects or no bots:** the heading isn't there either, unless `+ new project` stands under it.
- **Without a factory** only `factory` is there, with the views `new`, the form that makes one, and `settings`, with this
  Mac's display. Forge starts on `new`: `⏎` puts the keys in the form, `esc` takes them out and keeps what's filled in.
  There's no other place to go to, so the footer names neither `↑/↓` nor the way to the places. Once there's a factory
  `new` is gone, and its chat opens.
- **Styles:** headings and the factory's name `muted`. The place you're in has its name `strong` and a `›`.
  While the keys are here it's lit over its 29 cells. The number, `◆` and `asks you` are in the accent. The line is
  drawn as the edge between two panes is today.

## The header

- **It's there where the place has views:** a project `board · chat · files · about`, a bot `work ·
  instructions · permissions · skills · memory`, the factory `chat · activity · used · knowledge · settings`. Only Waiting
  has none, so with the sidebar its page starts on its first row, beside `◆ waiting`.
- **A view that isn't built isn't named.** `files` is there once the project has some.
- **With the sidebar** it doesn't say whose the views are, since that's lit beside it.
- **Without it** the place's name stands first, `strong`, then the views, and at the right `◆ 3 waiting ^o`. Where
  that doesn't fit, these go in this order: one of the cells between the names, `^o`, the word `waiting`, the name.
  `^o` comes back where the word left it room. The number never goes; the margin beside it does, once nothing else
  can.
- **4 cells between two names,** and the current view's `›` two cells before its own, so it stands nearer to that
  than to the one before.
- **Where the name went,** the page's first row says it, with the face (a bot's page at 60).
- **Styles:** the view you're on is `strong`, the others are `muted`. Its `›` and what's lit follow the one rule
  below.
- **A blank row over it,** and over the sidebar, from 30 rows up. Under that every row is the page's.

## Where the keys are

One thing on the screen is lit, and it's what the arrows move: its `›` in the accent, and the `picked` background
(reversed without color). Wherever else a list is on a row, that row has a `›` too, `muted` and on no background:
you find it again when you come back, and it can't pass for the cursor.

| The keys are | Lit | On what they were on: a quiet `›` |
|---|---|---|
| in the sidebar | the place | the view's `›` in the accent, since `←/→` change it from here; the page's card, ask, file or row |
| on a page's views, under 110 columns | the view | the page's card, ask, file or row |
| in the page | the card, ask, file or row | the place, the view |
| in the prompt | nothing: the cursor blinks there | the place, the view, and the card, ask, file or row you may write about |
| in a list over the prompt, an ask or a form | its row | all of the page's |

## 1. A project's board

60×20
```
   shop › board   chat   files   about     ◆ 3 waiting ^o
────────────────────────────────────────────────────────────
   ‹ backlog 11 · ready 3                       done 21 ›
   in progress 4                 review 1
 › #83 Semicolons, not commas    #80 Refund a part of an
   ▙█▟ ● working                     order
   #84 Retry a failed payment    ▜█▛ ◆ finished
   ▙█▟ × failed
   #85 Check the file in
       Excel
   ▛█▜ ◆ asks you
   #86 Pair on the same
       network
   ▚█▞ ● working


────────────────────────────────────────────────────────────
 ❯ Write to shop · @ a bot · / commands
────────────────────────────────────────────────────────────
   esc projects and bots   ←/→ view   ⏎ cards        ● on
```
80×24
```
   shop  › board    chat    files    about                     ◆ 3 waiting ^o
────────────────────────────────────────────────────────────────────────────────
   ‹ backlog 11                                                     done 21 ›
   ready 3                    in progress 4              review 1
   #88 Tax rates for 2026   › #83 Semicolons, not        #80 Refund a part of
   ▙█▟ waits for #83              commas                     an order
   #90 Unpair a lost phone    ▙█▟ ● working              ▜█▛ ◆ finished
   ▚█▞ waits for #86          #84 Retry a failed
   #91 Faster search              payment
   ▙█▟ waits for #83          ▙█▟ × failed
                              #85 Check the file in
                                  Excel
                              ▛█▜ ◆ asks you
                              #86 Pair on the same
                                  network
                              ▚█▞ ● working




────────────────────────────────────────────────────────────────────────────────
 ❯ Write to shop · @ a bot · / commands
────────────────────────────────────────────────────────────────────────────────
   esc projects and bots   ←/→ view   ⏎ cards   tab ask         ● Forge is on
```
120×32
```
                             │
    ◆  waiting             3 │ › board    chat    files    about
       factory          acme ├──────────────────────────────────────────────────────────────────────────────────────────
                             │
                             │   ‹ backlog 11                                                               done 21 ›
   projects                  │
 ›  ◆  shop         asks you │   ready 3                       in progress 4                 review 1
    ◆  checkout     asks you │
       mobile till           │   #88 Tax rates for 2026      › #83 Semicolons, not commas    #80 Refund a part of an
    +  new project           │   ▙█▟ waits for #83             ▙█▟ ● working                     order
                             │                                                               ▜█▛ ◆ finished
                             │   #90 Unpair a lost phone       #84 Retry a failed payment
   bots                      │   ▚█▞ waits for #86             ▙█▟ × failed
   ▟█▙ lead                  │
                             │   #91 Faster search             #85 Check the file in
   ▙█▟ developer             │   ▙█▟ waits for #83                 Excel
                             │                                 ▛█▜ ◆ asks you
   ▚█▞ mobile                │
                             │                                 #86 Pair on the same
   ▛█▜ qa                    │                                     network
                             │                                 ▚█▞ ● working
   ▜█▛ reviewer              │
                             │
   ▛▀▜ designer              │
                             │
                             │
                             │
                             │
                             ├──────────────────────────────────────────────────────────────────────────────────────────
                             │ ❯ Write to shop · @ a bot · / commands
─────────────────────────────┴──────────────────────────────────────────────────────────────────────────────────────────
   ↑/↓ project or bot   ←/→ view   ⏎ cards   tab ask   ^o what waits                                    ● Forge is on
```
164×44. Rows left out are blank and counted in brackets, here and below:
```
                             │
    ◆  waiting             3 │ › board    chat    files    about
       factory          acme ├──────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────
                             │
                             │   backlog 11                 ready 3                    in progress 4              review 1                   done 21
   projects                  │
 ›  ◆  shop         asks you │   #97 Gift cards             #88 Tax rates for 2026   › #83 Semicolons, not        #80 Refund a part of an    #79 Paginate GET
    ◆  checkout     asks you │   ▛▀▜ designer               ▙█▟ waits for #83              commas                     order                      /orders
       mobile till           │                                                         ▙█▟ ● working              ▜█▛ ◆ finished             ▙█▟ developer
    +  new project           │   #98 Dark mode for the      #90 Unpair a lost phone
                             │       till                   ▚█▞ waits for #86          #84 Retry a failed                                    #78 Export endpoint
                             │   ▛▀▜ designer                                              payment                                           ▙█▟ developer
   bots                      │                              #91 Faster search          ▙█▟ × failed
   ▟█▙ lead                  │   #99 Print a receipt        ▙█▟ waits for #83                                                                #77 Search by customer
                             │       twice                                             #85 Check the file in                                 ▛█▜ qa
   ▙█▟ developer             │   unassigned                                                Excel
                             │                                                         ▛█▜ ◆ asks you                                        #75 A receipt by mail
   ▚█▞ mobile                │   #101 Sort customers by                                                                                      ▙█▟ developer
                             │        name                                             #86 Pair on the same
   ▛█▜ qa                    │   ▙█▟ developer                                             network                                           #74 Round to the cent
                             │                                                         ▚█▞ ● working                                         ▙█▟ developer
   ▜█▛ reviewer              │   #102 Export to PDF
                             │   unassigned                                                                                                  #73 A till on two
   ▛▀▜ designer              │                                                                                                                   phones
                             │   #103 A discount by code                                                                                     ▚█▞ mobile
                             │   ▛▀▜ designer
                             │                                                                                                               #72 Empty cart message
                             │   #104 Stock count on the                                                                                     ▛▀▜ designer
                             │        till
                             │   unassigned                                                                                                  #71 Log in with a code
                             │                                                                                                               ▙█▟ developer
                             │   #105 Remember the last
                             │        printer                                                                                                #13 Long done
                             │   ▚█▞ mobile                                                                                                  unassigned
                             │
                             │   ↓ 3 more                                                                                                    ↓ 12 more
                             │
                             │
                             ├──────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────
                             │
                             │ ❯ Write to shop · @ a bot · / commands
                             │
─────────────────────────────┴──────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────
   ↑/↓ project or bot   ←/→ view   ⏎ cards   tab ask   ^o what waits                                                                                ● Forge is on
```

- **A long title wraps** onto a second row, under its first word. That settles the open point at 160 columns:
  a card is a row taller, nothing is cut, and a column counts only the cards that don't fit. Without blank
  rows between the cards a title has one row where its column wouldn't fit otherwise, as today.
- **The columns** share the page's width as they do today: at least 24 cells each and at most 40, 3 blank
  cells before a card's words and 1 after. A column without cards isn't there.
- **A card's second row** is the face, 1 cell, and its state, or its bot's name where it has none.
- **With the keys in the sidebar** no card is lit. `⏎` lights the one you were on, at first the top one of the
  column at work.
- **A project opens on `board`.** After that each place opens on the view you left it on.
- **No cards yet:** the page is blank and the prompt says `Write to shop for a first card`.

## 2. A project's chat

60×20
```
   shop   board › chat   files   about     ◆ 3 waiting ^o
────────────────────────────────────────────────────────────
   ▟█▙ lead
     │ Semicolons are on #83 now, and #88 waits for it.

     ▌ you
     ▌ Does the export still open in Excel after that?

   ▟█▙ lead
     │ qa checks exactly that on #85. It needs your yes
     │ for one command before it can.

   ▙█▟ developer
     │ #83: the export writes semicolons now. The tests
     │ for the import are next.
       · 3 edits · 14 reads · 2 commands
────────────────────────────────────────────────────────────
 ❯ Then start #88 as soon as #83 is in▏
────────────────────────────────────────────────────────────
   ⏎ send to shop   esc then ←/→ view       ● Forge is on
```
80×24
```
   shop    board  › chat    files    about                     ◆ 3 waiting ^o
────────────────────────────────────────────────────────────────────────────────
     │ #84 failed: the payment sandbox answered 503 three times. I stopped
     │ there, and nothing was charged.
       · 1 edit · 4 commands · × 1 failed

   ▟█▙ lead
     │ Semicolons are on #83 now, and #88 waits for it.

     ▌ you
     ▌ Does the export still open in Excel after that?

   ▟█▙ lead
     │ qa checks exactly that on #85. It needs your yes for one command
     │ before it can.

   ▙█▟ developer
     │ #83: the export writes semicolons now. The tests for the import are
     │ next.
       · 3 edits · 14 reads · 2 commands
────────────────────────────────────────────────────────────────────────────────
 ❯ Then start #88 as soon as #83 is in▏
────────────────────────────────────────────────────────────────────────────────
   ⏎ send to shop   @ a bot   # a card   esc then ←/→ view      ● Forge is on
```
120×32
```
                             │
    ◆  waiting             3 │   board  › chat    files    about
       factory          acme ├──────────────────────────────────────────────────────────────────────────────────────────
                             │
                             │
   projects                  │   ▜█▛ reviewer
 ›  ◆  shop         asks you │     │ #80 reads well and its tests pass. One note on rounding is on the card. It's
    ◆  checkout     asks you │     │ finished if you say so.
       mobile till           │       · 14 reads · 1 command
    +  new project           │
                             │   ▙█▟ developer
                             │     │ #84 failed: the payment sandbox answered 503 three times. I stopped there, and
   bots                      │     │ nothing was charged.
   ▟█▙ lead                  │       · 1 edit · 4 commands · × 1 failed
                             │
   ▙█▟ developer             │   ▟█▙ lead
                             │     │ Semicolons are on #83 now, and #88 waits for it.
   ▚█▞ mobile                │
                             │     ▌ you
   ▛█▜ qa                    │     ▌ Does the export still open in Excel after that?
                             │
   ▜█▛ reviewer              │   ▟█▙ lead
                             │     │ qa checks exactly that on #85. It needs your yes for one command before it can.
   ▛▀▜ designer              │
                             │   ▙█▟ developer
                             │     │ #83: the export writes semicolons now. The tests for the import are next.
                             │       · 3 edits · 14 reads · 2 commands
                             │
                             ├──────────────────────────────────────────────────────────────────────────────────────────
                             │ ❯ Then start #88 as soon as #83 is in▏
─────────────────────────────┴──────────────────────────────────────────────────────────────────────────────────────────
   ⏎ send to shop   @ a bot   # a card   esc then ↑/↓ project or bot, ←/→ view                          ● Forge is on
```
164×44. From here on only what stands right of the sidebar's 29 cells is drawn at this size. The sidebar is
the board's, with its `›` on the place, and the footer goes on under it as at 120.
```
│
│   board  › chat    files    about
├──────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────
[14 blank rows]
│   ▜█▛ reviewer
│     │ #80 reads well and its tests pass. One note on rounding is on the card. It's finished if you say so.
│       · 14 reads · 1 command
│
│   ▙█▟ developer
│     │ #84 failed: the payment sandbox answered 503 three times. I stopped there, and nothing was charged.
│       · 1 edit · 4 commands · × 1 failed
│
│   ▟█▙ lead
│     │ Semicolons are on #83 now, and #88 waits for it.
│
│     ▌ you
│     ▌ Does the export still open in Excel after that?
│
│   ▟█▙ lead
│     │ qa checks exactly that on #85. It needs your yes for one command before it can.
│
│   ▙█▟ developer
│     │ #83: the export writes semicolons now. The tests for the import are next.
│       · 3 edits · 14 reads · 2 commands
│
├──────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────
│
│ ❯ Then start #88 as soon as #83 is in▏
│
```

- **A message:** the face in the first 3 cells, 1 cell, the bot's name in its hue and `strong`. Under it a bar 2
  cells in from the face, 1 cell, then the words, so they start under the name. A line of words is at most 100
  cells. What the run did stands under the words, `muted`, with `× 1 failed` in `bad`.
- **The bars stay,** though the drawing in a browser has none: `│` before each row of a bot's words, `▌` before
  each of yours (spec §8.4, §17.1). A bot could write a line that looks like yours or Forge's without them.
- **No clock** after a name, as drawn. It's there with `/details`.
- **A short chat ends at the prompt:** its blank rows are above the first message. That holds for a project's chat
  and the factory's. A card's page and the welcome form start at the top. From 30 rows up one blank row stands
  between the last message and the prompt's rule.
- **Everything else** in a chat is as it's built: Forge's lines, asks, folds, `↓ newer messages pgdn`.
- **Empty:** `Nothing here yet.`, `muted`, where `loading…` stood, and the prompt says
  `Write to shop · @ a bot · / commands`. An ask, a form or a bot at work takes its place.

## 3. A bot's work

60×20
```
 › work   instructions   permissions   skills   memory  ◆ 3
────────────────────────────────────────────────────────────
   ▙█▟ developer
   shop
 › #83 Semicolons, not commas                   ● working
   │ The export writes semicolons now. The tests for the
   │ import are next.
     · 3 edits · 14 reads · 2 commands
     $ cargo test -p shop-export

   #84 Retry a failed payment                    × failed
   │ The payment sandbox answered 503 three times. I
   │ stopped there, and nothing was charged.
     · 1 edit · 4 commands · × 1 failed

   ↓ 13 more
────────────────────────────────────────────────────────────
 ❯ Write to developer in the factory's chat
────────────────────────────────────────────────────────────
   esc projects and bots   ←/→ view   ⏎ cards        ● on
```
80×24
```
   developer › work   instructions   permissions   skills   memory     ◆ 3 ^o
────────────────────────────────────────────────────────────────────────────────
   █ ▄▄ █  shop
    ▀▀▀▀ › #83 Semicolons, not commas                               ● working
           │ The export writes semicolons now. The tests for the import are
           │ next.
             · 3 edits · 14 reads · 2 commands
             $ cargo test -p shop-export

           #84 Retry a failed payment                                × failed
           │ The payment sandbox answered 503 three times. I stopped there,
           │ and nothing was charged.
             · 1 edit · 4 commands · × 1 failed

           #88 Tax rates for 2026                               waits for #83
           #91 Faster search                                    waits for #83
           #101 Sort customers by name                                backlog

           #79 Paginate GET /orders                                      done
           ↓ 9 more
────────────────────────────────────────────────────────────────────────────────
 ❯ Write to developer in the factory's chat · @ another bot
────────────────────────────────────────────────────────────────────────────────
   esc projects and bots   ←/→ view   ⏎ cards   tab ask         ● Forge is on
```
120×32
```
                             │
    ◆  waiting             3 │ › work    instructions    permissions    skills    memory
       factory          acme ├──────────────────────────────────────────────────────────────────────────────────────────
                             │
                             │   █ ▄▄ █  shop
   projects                  │    ▀▀▀▀ › #83 Semicolons, not commas                                         ● working
    ◆  shop         asks you │           │ The export writes semicolons now. The tests for the import are next.
    ◆  checkout     asks you │             · 3 edits · 14 reads · 2 commands
       mobile till           │             $ cargo test -p shop-export
    +  new project           │
                             │           #84 Retry a failed payment                                          × failed
                             │           │ The payment sandbox answered 503 three times. I stopped there, and nothing
   bots                      │           │ was charged.
   ▟█▙ lead                  │             · 1 edit · 4 commands · × 1 failed
                             │
 › ▙█▟ developer             │           #88 Tax rates for 2026                                         waits for #83
                             │           #91 Faster search                                              waits for #83
   ▚█▞ mobile                │           #101 Sort customers by name                                          backlog
                             │
   ▛█▜ qa                    │           #79 Paginate GET /orders                                                done
                             │           #78 Export endpoint                                                     done
   ▜█▛ reviewer              │           #75 A receipt by mail                                                   done
                             │           ↓ 6 more
   ▛▀▜ designer              │
                             │           checkout
                             │           #41 A second address                                           waits for #40
                             │
                             │
                             ├──────────────────────────────────────────────────────────────────────────────────────────
                             │ ❯ Write to developer in the factory's chat · @ another bot
─────────────────────────────┴──────────────────────────────────────────────────────────────────────────────────────────
   ↑/↓ project or bot   ←/→ view   ⏎ cards   tab ask   ^o what waits                                    ● Forge is on
```
164×44, right of the sidebar
```
│
│ › work    instructions    permissions    skills    memory
├──────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────
│
│   █ ▄▄ █  shop
│    ▀▀▀▀ › #83 Semicolons, not commas                                                                 ● working
│           │ The export writes semicolons now. The tests for the import are next.
│             · 3 edits · 14 reads · 2 commands
│             $ cargo test -p shop-export
│
│           #84 Retry a failed payment                                                                  × failed
│           │ The payment sandbox answered 503 three times. I stopped there, and nothing was charged.
│             · 1 edit · 4 commands · × 1 failed
│
│           #88 Tax rates for 2026                                                                 waits for #83
│           #91 Faster search                                                                      waits for #83
│           #101 Sort customers by name                                                                  backlog
│
│           #79 Paginate GET /orders                                                                        done
│           #78 Export endpoint                                                                             done
│           #75 A receipt by mail                                                                           done
│           ↓ 6 more
│
│           checkout
│           #41 A second address                                                                   waits for #40
[13 blank rows]
├──────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────
│
│ ❯ Write to developer in the factory's chat · it reads it when its run ends · @ another bot
│
```

- **The face** is in the first 6 cells and the list starts 2 cells after it. Under 80 columns the small face and
  the name have a row of their own, and the list starts at the margin.
- **A row** is at most 100 cells wide: number and title at the left, state at the right. A title that doesn't
  fit is cut with `…`, never its number or the state.
- **Its cards** are those assigned to it, and the one its run is on if that's somebody else's. A run that
  only answers in a card's comments counts too: the card has one row, with that run's state and words until
  it ends. A card that isn't loaded is its number alone, never `chat`.
- **Their order:** projects with work under way first, then as in the sidebar. In a project: at work; what
  failed, asks you or is finished; ready; backlog; then the three done last and `↓ 6 more`, which `⏎` opens.
- **Under a card at work:** the bot's last message behind `│`, what the run did, and its newest command. Under a
  failed one: the message and what it did. Under any other nothing. A message has at most 3 rows and then `…`.
  A command has one row; it's not an ask, so it may be cut.
- **Work without a card** stands as a row too: `chat`, or the routine's name, under its project or `factory`.
- **A page that doesn't fit** counts the cards below in its last row, and scrolls with the lit card.
- **Styles:** project names, done cards, `·` and `$` rows `muted`; numbers underlined; states as on the board.
- **While the cards aren't read** the runs that go on are there, and under them, after a blank row, why the cards
  aren't, in the board's words (`loading…`). `↓ N more` doesn't count it; with the last run lit it's in view.
- **Nothing yet:** `What developer works on stands here.`, `muted`, beside the face.
- **The prompt** writes in the factory's chat, and Forge puts `@developer` before your words there. The answer
  stands there too, and the prompt's rule says so once sent: `developer is on it · its answer is in the
  factory's chat`. `it reads it when its run ends` is there only while it works, and goes first where it
  doesn't fit; then `@ another bot` goes. The place never goes.
- **A run in an old chat with one bot** leads to the bot's page: from Waiting the footer says `⏎ open developer`, and
  `work` opens with that run's row lit if it has one. An interrupted run's row reads like a failed one, with the
  state `interrupted`. `/memory developer` opens that bot's `memory`.

## 4. Waiting

60×20
```
   ◆ 3 waiting
────────────────────────────────────────────────────────────
 › ▛█▜ qa · #85 Check the file in Excel
       ◆ wants to run a command
       $ cargo test --workspace --locked
       in       ~/code/shop
       reason   check the export
       as       you, on this Mac
       1  allow once
       2  allow for this run · recommended
       3  always allow `cargo test …` for qa, on this Mac
       4  always allow, and share with the team ·
          proposes qa's bot.toml
       n  deny · say why if you like
       e  edit the command first
       ↓ 2 more
────────────────────────────────────────────────────────────
 ❯ Write to qa about #85 · @ another bot
────────────────────────────────────────────────────────────
   ↑/↓ ask   ⏎ open #85   tab write   esc back       ● on
```
80×24
```
   ◆ 3 waiting
────────────────────────────────────────────────────────────────────────────────
 › ▛█▜ qa · #85 Check the file in Excel
       ◆ wants to run a command
       $ cargo test --workspace --locked
       in       ~/code/shop
       reason   check the export
       as       you, on this Mac
         1  allow once
         2  allow for this run · recommended
         3  always allow `cargo test …` for qa, on this Mac
         4  always allow, and share with the team · proposes qa's bot.toml
         n  deny · say why if you like
         e  edit the command first

   ▜█▛ reviewer · #80 Refund a part of an order                         done?
   ▛▀▜ designer · #40 Apple Pay on the web                       mentions you



────────────────────────────────────────────────────────────────────────────────
 ❯ Write to qa about #85 · @ another bot
────────────────────────────────────────────────────────────────────────────────
   ↑/↓ ask   1–4, n, e answer   ⏎ open #85   tab write   esc back        ● on
```
120×32
```
                             │
 ›  ◆  waiting             3 │ › ▛█▜ qa · #85 Check the file in Excel
       factory          acme │       ◆ wants to run a command
                             │       $ cargo test --workspace --locked
                             │       in       ~/code/shop
   projects                  │       reason   check the export
    ◆  shop         asks you │       as       you, on this Mac
    ◆  checkout     asks you │         1  allow once
       mobile till           │         2  allow for this run · recommended
    +  new project           │         3  always allow `cargo test …` for qa, on this Mac
                             │         4  always allow, and share with the team · proposes qa's bot.toml
                             │         n  deny · say why if you like
   bots                      │         e  edit the command first
   ▟█▙ lead                  │
                             │   ▜█▛ reviewer · #80 Refund a part of an order                                   done?
   ▙█▟ developer             │   ▛▀▜ designer · #40 Apple Pay on the web                                 mentions you
                             │
   ▚█▞ mobile                │
                             │
   ▛█▜ qa                    │
                             │
   ▜█▛ reviewer              │
                             │
   ▛▀▜ designer              │
                             │
                             │
                             │
                             │
                             ├──────────────────────────────────────────────────────────────────────────────────────────
                             │ ❯ Write to qa about #85 · @ another bot
─────────────────────────────┴──────────────────────────────────────────────────────────────────────────────────────────
   ↑/↓ ask   1–4, n, e answer   ⏎ open #85   tab write   esc projects and bots                          ● Forge is on
```
164×44, right of the sidebar
```
│
│ › ▛█▜ qa · #85 Check the file in Excel
│       ◆ wants to run a command
│       $ cargo test --workspace --locked
│       in       ~/code/shop
│       reason   check the export
│       as       you, on this Mac
│         1  allow once
│         2  allow for this run · recommended
│         3  always allow `cargo test …` for qa, on this Mac
│         4  always allow, and share with the team · proposes qa's bot.toml
│         n  deny · say why if you like
│         e  edit the command first
│
│   ▜█▛ reviewer · #80 Refund a part of an order                                                 done?
│   ▛▀▜ designer · #40 Apple Pay on the web                                               mentions you
[22 blank rows]
├──────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────
│
│ ❯ Write to qa about #85 · @ another bot
│
```

- **One ask is open,** the lit one. Every other is one row, also where it would fit whole. They stand oldest first, a
  blank row before the open one and after it. What else waits stands in the same form: an interrupted run with `r`
  and `d`, runs that may go on after a limit with `y`.
- **An ask's first row** says who and on which card. The project's name stands there only for an ask from a chat. At
  the right of one that isn't open stands what it asks, in a word or two: `done?`, `run a command?`, `write a file?`,
  `start reviewer?`, `go on?`, `asks you`, `try again?`. Before that `!` says its run had read content from outside,
  and `×` that it failed before. The title gives way first, then the bot's name, never the number or what it asks.
  Open, it keeps the `!` there only if nothing under it says so in words. Once you've answered it, `answering…`
  stands there until Forge replies.
- **The open ask** has its rows 4 cells further in than its first one, the answers 2 more, and under 80 columns the
  answers don't. It has `›` in the page's margin, its first row lit as any list's is, the `panel` background from
  there to its last row and at most 102 cells wide, and its answers' keys in the accent.
- **Those without room for their row** are counted: `↓ 2 more`, `↑ 1 more`. A click on that opens the next of them.
- **An ask that comes in or goes** leaves the open one open, and the keys on it.
- **An open ask taller than the page** is cut by DESIGN.md's rule "An ask that doesn't fit", with its row `⋯ 3
  more lines · forge approval show 7`.
- **A finished card** asks `Is it done?`, without a `◆`: then what to know first, the answers with all that `y` does,
  the first paragraph of its bot's last message in at most 3 rows, how many files changed, and `not tested`. Where
  the page is too small the message goes first, then the files, and `⋯ 3 more lines · forge approval show 31` counts
  them; the rest is read on in with `pgdn` or the wheel. A key whose answer is out of view only brings the answers
  back.
- **The wheel** opens no other ask. It reads on in the open one if that's taller than the page.
- **A bot's words** have `│` before them here too, its question and its last message.
- **Keys:** the page's keys act only once you're in it (`⏎` from the sidebar, or `^o` from anywhere). In the
  sidebar a digit does nothing. A new ask in the place of one that went takes no key for a moment, as today.
- **While the keys are in the sidebar or the prompt** no ask is lit: the one they come back to stays open, its `›` is
  quiet, there is no panel, and the answers' keys are `muted`. In the sidebar the footer says `⏎ answer`.
- **`⏎`** opens the lit ask's card, or the chat it stands in: `⏎ open shop's chat`. It gives no answer.
- **The prompt** writes where the ask stands, and Forge puts `@qa` before your words unless you name another bot:
  `Write to qa about #85 · @ another bot`, and without a card `Write to qa in shop's chat · @ another bot`. What
  waits for no single bot has `Write to lead · @ another bot`.
- **Each ask has its own draft,** as each bot's page has. If the ask goes while you write, the prompt stays about it
  until you send or leave it. Otherwise the draft moves to where it would have gone, with `@qa` written out, under
  any draft there, and the prompt's rule says `your draft is on #85`.
- **A mention in an old chat with one bot** shows its message whole above its answers, or `× its message can't be
  read: ‹why›`.
- **Nothing waits:** `Nothing waits for you.`, and the prompt says `Write to lead · @ another bot`.

## 5. The factory's chat

60×20
```
 › chat   activity   used   knowledge   settings   ◆ 3 ^o
────────────────────────────────────────────────────────────
   factory

   ▟█▙ lead
     │ mobile till has two cards left, both with mobile.
     │ Nothing there waits for you.

     ▌ you
     ▌ Customers ask for gift cards. Can we do that?

   ▟█▙ lead
     │ Yes. It touches the till and the checkout, so I'd
     │ make it a project of its own, gift cards: designer
     │ first, developer after. #97 would move there from
     │ shop's backlog. Shall I make it?
────────────────────────────────────────────────────────────
 ❯ Yes, make it▏
────────────────────────────────────────────────────────────
   ⏎ send to lead   esc then ←/→ view       ● Forge is on
```
80×24
```
   factory › chat   activity   used   knowledge   settings     ◆ 3 waiting ^o
────────────────────────────────────────────────────────────────────────────────







   ▟█▙ lead
     │ mobile till has two cards left, both with mobile. Nothing there waits
     │ for you.

     ▌ you
     ▌ Customers ask for gift cards. Can we do that?

   ▟█▙ lead
     │ Yes. It touches the till and the checkout, so I'd make it a project of
     │ its own, gift cards: designer first, developer after. #97 would move
     │ there from shop's backlog. Shall I make it?
────────────────────────────────────────────────────────────────────────────────
 ❯ Yes, make it▏
────────────────────────────────────────────────────────────────────────────────
   ⏎ send to lead   @ a bot   esc then ←/→ view                 ● Forge is on
```
120×32
```
                             │
    ◆  waiting             3 │ › chat    activity    used    knowledge    settings
 ›     factory          acme ├──────────────────────────────────────────────────────────────────────────────────────────
                             │
                             │
   projects                  │
    ◆  shop         asks you │
    ◆  checkout     asks you │
       mobile till           │
    +  new project           │
                             │
                             │
   bots                      │
   ▟█▙ lead                  │
                             │
   ▙█▟ developer             │
                             │
   ▚█▞ mobile                │   ▟█▙ lead
                             │     │ mobile till has two cards left, both with mobile. Nothing there waits for you.
   ▛█▜ qa                    │
                             │     ▌ you
   ▜█▛ reviewer              │     ▌ Customers ask for gift cards. Can we do that?
                             │
   ▛▀▜ designer              │   ▟█▙ lead
                             │     │ Yes. It touches the till and the checkout, so I'd make it a project of its own,
                             │     │ gift cards: designer first, developer after. #97 would move there from shop's
                             │     │ backlog. Shall I make it?
                             │
                             ├──────────────────────────────────────────────────────────────────────────────────────────
                             │ ❯ Yes, make it▏
─────────────────────────────┴──────────────────────────────────────────────────────────────────────────────────────────
   ⏎ send to lead   @ a bot   esc then ↑/↓ project or bot, ←/→ view                                     ● Forge is on
```
164×44, right of the sidebar
```
│
│ › chat    activity    used    knowledge    settings
├──────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────
[25 blank rows]
│   ▟█▙ lead
│     │ mobile till has two cards left, both with mobile. Nothing there waits for you.
│
│     ▌ you
│     ▌ Customers ask for gift cards. Can we do that?
│
│   ▟█▙ lead
│     │ Yes. It touches the till and the checkout, so I'd make it a project of its own, gift cards: designer
│     │ first, developer after. #97 would move there from shop's backlog. Shall I make it?
│
├──────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────
│
│ ❯ Yes, make it▏
│
```

- **It's today's chat of the lead,** in another place, with all its messages. What waits no longer stands at its
  end. Empty, the prompt says `Write to lead · @ another bot · / commands`.
- **`activity`** is today's list on the factory page, which the drawings don't show: `needs a look`, `now`, `next`,
  `done lately`, and a last group `factory` with `routines`, `connections`, `runs` and `log`. The rows `bots` and
  `usage` leave that group: each bot has its page, and usage its view. A used-up budget still stands under
  `needs a look`, and `⏎` on it opens `used`. The keys stay (`space`, `r`, `^c`, `p`).
- **`used`** is the usage page, at most 100 cells wide.
- **`knowledge` and `settings`** keep their pages as they were when each was a place (card #269). Their prompt writes
  here too.

## 6. The places, under 110 columns

60×20
```
    ◆  waiting             3
       factory          acme

   projects
 ›  ◆  shop         asks you
    ◆  checkout     asks you
       mobile till
    +  new project

   bots
   ▟█▙ lead
   ▙█▟ developer
   ▚█▞ mobile
   ▛█▜ qa
   ▜█▛ reviewer
   ▛▀▜ designer


────────────────────────────────────────────────────────────
   ↑/↓ project or bot   ⏎ open   ^o what waits       ● on
```
80×24
```
    ◆  waiting             3
       factory          acme

   projects
 ›  ◆  shop         asks you
    ◆  checkout     asks you
       mobile till
    +  new project

   bots
   ▟█▙ lead

   ▙█▟ developer

   ▚█▞ mobile

   ▛█▜ qa

   ▜█▛ reviewer

   ▛▀▜ designer

────────────────────────────────────────────────────────────────────────────────
   ↑/↓ project or bot   ⏎ open   ^o what waits                  ● Forge is on
```

- **The same rows in the same cells** as beside a page. The place you came from is lit. There's no page beside
  them: what's left of 80 columns is too narrow for one, and a page cut in the middle of its words says nothing.
- **No prompt:** `⏎` on the lit place brings back the page with its prompt.

## Every key

There are three steps, and `⏎` goes in as `esc` goes out: the places, the page, what you opened in it.

| Key | In the sidebar | Under 110: on a page's views | In the page | In the prompt |
|---|---|---|---|---|
| `↑/↓` | another place, and its page shows | nothing | card, ask, file or row | your text's rows |
| `←/→` | another view | another view | the column, on the board; else nothing | the cursor |
| `⏎` | into the page: `cards`, `write`, `answer`, `files`, `documents`, `settings` | the same | opens what's lit | sends |
| `esc` | nothing, and it isn't named | the places | out by one step | to the page over it, from a chat out; your draft stays |
| `tab` | to the prompt | to the prompt | to the prompt | fills in a name |
| `pgup/pgdn` | read | read | read | read |

- **Under 110 columns** the places are the first step, a page's views the second, and the page the third. Only Waiting
  has no views, so `⏎` on it goes straight into the page and `esc` straight back.
- **A chat's `⏎`** puts the keys in its prompt. So does `tab`. A letter in the sidebar does nothing.
- **A card opened** from the board, from a bot's page or from Waiting stands under its project's header with
  `board` as the current view, and its project is the sidebar's. Its line of facts no longer names the project. `esc`
  goes to that board, from the card's prompt to the card first, and `^o` to what waits.
- **On an open card** `v` shows and folds the details (`/details` in a chat), and on no other page
  ([ADR 63](../../forge/knowledge/adr/0063-only-a-runs-steps-fold.md)).
- **Everywhere:** `^o` what waits, `⇧tab` hides the prompt, `/`, `!`, `^c`, `^q`.
- **A click** on a place or a view goes there. The wheel over the sidebar scrolls it.
- **The terminal gets narrower or wider:** the keys stay on the step they're on. From the sidebar that's the page's
  views, and from the places it's the sidebar.

## While you move through the places

- **The page follows `›` at once** with what Forge has already loaded. It loads the rest once `›` has rested for a
  quarter of a second, so passing five projects doesn't load five.
- **Nothing loaded yet:** the header is there, and `loading…` stands `muted` on the page's first row of text.
- **It couldn't be loaded:** `× can't be read: ‹why›` in that place. What was loaded before stays.
- **Passing a place isn't opening it.** It drops no draft, closes no open card, folds nothing and counts nothing
  as read. A place's own draft is in the prompt as you come to it.
- **The lit place goes away** (a project ends): the next one is lit, and the prompt's rule says which went.

## The footer

- **At the right** only `● Forge is on`, or what's wrong in its place. How many bots work is no longer said there.
- **Where it doesn't fit,** hints you can do without go first, then the state shortens to `● on`, then an ask's
  answers go, then the other keys from the end. `esc projects and bots` is `esc back` where that saves a key.
  In the places under 110 columns the state shortens before `^o what waits` goes. In a chat `@ a bot` and `# a card`
  go first.
- **In the sidebar and on a page's views** the footer has the hints drawn here and no others. `alt+⏎` and
  `↑ reuse…` are only in `/help`. In the page it has the page's keys, without `←/→ screens`, `⇧tab hide`, `/`, `!` and
  `^q`; `esc` is always there: `esc projects and bots` from 110 columns, `esc back` under that.
- **`↑/↓` say what they go through** where that has a name: `card`, `ask`, `file`, `memory`. Where it has none, as
  in the list over the prompt or among an ask's answers, they `pick`; in a form they `move`.
- **`⏎` says what it goes into,** by the page: `cards`, `write`, `answer`, `files`, `documents`, `settings`,
  `memories`, `activity`, and `read` where a text doesn't fit. A page that's here with nothing to do in it isn't
  gone into, and `⏎` isn't named there: a board without cards, a text that shows whole, also where that says what
  couldn't be read. While a page loads, or its list can't be read, `⏎` is named and goes in.
- **`^o what waits`** is there while something waits. `^c` stands right after `⏎ send to …`, while there's something to stop.
- **What a key on a card came to** is left on the prompt's rule until the next key: `── #64 · ready ──` in `muted`,
  or `×` and why in `bad`. The words are cut, never the number. A hidden prompt shows for as long as it says this.

## Without colour

- What's lit is reversed, and nothing else is: that says where the keys are. A quiet `›` isn't. The sidebar's line is
  `│`.
- The place and the view you're in keep their `›` and bold. The lit ask's card gets the `│` edge an ask has without
  colour.
- Faces are told apart by their shapes, and in the sidebar and in chats by the name beside them. On a card of
  the board only the shape says who: real shapes that can't be told apart without colour aren't good enough.

## Said once

Every page was read for things said twice. What changed for it, against the accepted drawings:

| Where | What |
|---|---|
| Waiting | `qa` stood in both the first row and `◆ qa wants to run a command`. The second says `◆ wants to run a command` |
| Under 110 columns | Waiting's header is its name and count in one, `◆ 3 waiting` |
| A card opened | Its facts lose the project, which the sidebar or the header names |
| Factory's `activity` | It loses its row `bots`, since the sidebar lists them |

These look double and stay: `◆ waiting 3` beside `◆ asks you` (how many, and where), and a place's name in the
sidebar and in the prompt (where you are, and where your words go).

## Where this differs from the accepted drawings

| Where | Here | Why |
|---|---|---|
| Chats, Waiting | `│` before a bot's words | They mustn't pass for Forge's or yours (spec §8.4) |
| Waiting | A bot's question has a row of its own under `◆ asks you` | The same |
| Waiting | A finished card shows how many files it changed and all that `y` does | You see what you say yes to |
| Waiting | The lit ask has a gray background | Three asks stand there and one takes the keys |
| 80×24 | Long titles wrap instead of being cut | They fit |
| A bot's prompt | It names the factory's chat | That was settled after the drawings |
| The factory's header | Its second view is `activity`, not `bots` | It holds what needs a look, what goes on, what was done lately, routines, connections, runs and the log. The bots stand in the sidebar. Settled by the operator after the drawings |

## Left out

- A state on the sidebar's bots, a count on a project, cards or messages you haven't seen: nobody asked for them.
- A setting for the sidebar's width, or a key that hides it.
- The page of all projects. What a project is about stands in its `about`, its cards on its board.
- Old chats with single bots. They're kept, but no page shows them (ADR 58; confirmed by the operator).
- **Not drawn here:** a bot's `instructions`, `permissions` and `skills`. Forge can't send them to the terminal
  yet, so until that's built a bot's header is `work · memory`.

## What other documents say since it's built

These texts went in with #196, a few of them with more words, and those documents say what holds now. Where they name
the places, card #269 has changed them since.

### PRODUCT.md

The list under "What each screen is for", up to `## Personality`, becomes:

```
- **The sidebar** has every place: what waits, the projects, the bots, knowledge, the factory, the settings. It
  says which project asks you. In a narrow terminal it's hidden until you ask for it.
- **Waiting** has everything that waits on you, each ask whole, and you answer there.
- **A project** has its cards in columns, its chat, its files and what it's about.
- **A bot** shows what it works on in every project, and how it's set up.
- **The factory** has a chat, where the lead answers what belongs to no project; its activity; and what was used.
- **Knowledge and settings** are views of the same work.
```

### DESIGN.md

**Layout.** "A project's page" goes. New, after "Lines are solid":

```
- **The sidebar** is 29 cells and its line, at the left from 110 columns; the page has the rest. Its marks are in
  cell 1, its words start in cell 3, and what stands at the right ends in cell 27. One blank row stands between
  its groups while all of it fits. The place you're on is on the panel's color with `›`, its name in bold. Under
  110 columns it has the screen to itself, once you ask for it.
```

**Layout, "The columns":** `two at 60 cells, three at 80, all five from 120` stays, and is of the page's width, not
the terminal's. `Ask Travis for a card` becomes `Write to shop for a first card`.

**Layout, "Waiting's list"** becomes:

```
- **Waiting** has the asks under each other, oldest first, a blank row between them. Each is whole, or its first row
  alone where it doesn't fit under the lit one. Only the lit one is on a panel and has its answers' keys in the
  accent. A bot's question and its last message have their `│` there too.
```

**Components, "Header"** becomes:

```
- **Header:** the views of the place you're on, 3 cells between them, the current one over a `━` in the accent. A
  place without views has none beside the sidebar. Where the sidebar is hidden the place's name stands first, in
  bold, the views have 2 cells between them, and **◆ N waiting** is at the right with a muted `^o`. Where it doesn't
  all fit, these go in this order: `^o`, the word `waiting`, one of the two cells between views, the name, which
  the page then says in its first row. The number never goes.
```

**Components, "Footer":** `· 1 bot working` goes, with the words about when it's said. The state is `● Forge is on`,
or `● on` where the keys need the room.

**Components, "Message":** `the time` moves behind details. New: `A face has 3 cells and the name follows after one;
the bar stands under the face's third cell, and the words under the name.`

**Components, "Prompt":** `from edge to edge` becomes `from edge to edge of the page`, and `Waiting and a bot's memory
have none` goes.

**Components, "Under a page":** `Ask Travis …` becomes `Write to ‹place> …`: the project, the card, the factory's
lead, or `Write to developer in the factory's chat` on a bot's page. Everywhere `Travis's chat` becomes `the
factory's chat`.

**Components, "Spark"** is card #195's to change.

### docs/spec.md, which is Onur's

| Part | What has to change, and why |
|---|---|
| §17.1 | The header line and the footer's count of bots, by the drawings. "Every chat has the whole width" isn't so beside a sidebar |
| §17.2 | The row of tabs, "the lead", "projects" and a project's page, "waiting" as a part of the lead's tab, and a bot's tabs `chat · … · knowledge` |
| §17.3 | The four focus states become three steps: places, page, prompt, and an ask that has the keys. `←/→` change the view, no longer the screen. Which screens have a prompt, and where a bot's page sends |
| §17.4 | A bot's avatar and where it stands: with card #195 |
| §10.4 | The factory page is the view `activity`, usage the view `used`. Waiting lists asks by age, not by kind |
| §6.1 | The lead's chat is the factory's |

What doesn't change: §8.4. What you approve is shown whole, in Forge's words, on Waiting as on a card.

### "Not yet"

The accepted drawing of Waiting says `n  not yet` on a finished card. So it's the word for both cases: the ask's key
(`asks/done.rs`), the footer's hint and the prompt's rule while you write say `not yet`, also the first time.
Forge's `not done: developer works on with what you write` becomes `not yet: developer works on with what you
write`. The first time the key goes on `· say what's missing`, after a second miss `· say what to do`, as now.
