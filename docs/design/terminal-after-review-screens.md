# The terminal after the review

Drawn by designer for card #175 and accepted by Onur on 2026-12-25 and 26, after two earlier versions they
found too complicated: "Only the columns", and "make stuff simple and not overcomplicate". It holds where an
older drawing, ADR 54 or ADR 55 says something else. Card #149 built the page of a project with what opens from
it, the projects page and their keys. Card #171 built `files`, card #172 `routines` and `used`, card
#184 the header, card #170 the `knowledge` tab, card #182 the usage page, card #183 the limit switch, card #179 the switch for
details, `←/→`, a project's name alone in the prompt, the words `waits for Claude` and what the footer says at a
reached limit. To print what card #179 built:
`cargo test -p forge --locked --bin forge after_the_review_as_drawn -- --nocapture --test-threads 1`.

Since 2026-12-26 the header, a project's page with its rows, the projects page and the table of keys are
replaced by [sidebar-screens.md](sidebar-screens.md) (ADR 58, built with card #196).

What isn't drawn here isn't wanted: leave it out, or ask.

**Three choices Onur accepted**

1. Under the columns the prompt always asks the lead. To write to a card's own bot, open the card first.
2. A project opens with the keys on `chat`. `↓` goes to the cards. After that you come back to where you were.
3. A file's older versions aren't shown. They're kept, and the lead can put one back.

## The header

Built by card #184, and with `knowledge` by card #170. **Every older drawing** in this folder has the
word `forge` at the left of this row. It's gone at every size: the tabs start at the margin, and nothing else in
those drawings changes by it. They aren't redrawn. To print the header:
`cargo test -p forge --locked --bin forge the_header_as_drawn -- --nocapture --test-threads 1`.

60, 80, 120 and 164:
```
   ✹ Travis projects knowledge factory settings    ◆ 3 ^o
────────────━━━━━━━━────────────────────────────────────────
```
```
   ✹ Travis  projects  knowledge  factory  settings     ◆ 3 waiting ^o   acme
─────────────━━━━━━━━───────────────────────────────────────────────────────────
```
```
   ✹ Travis  projects  knowledge  factory  settings                                             ◆ 3 waiting ^o   acme
─────────────━━━━━━━━───────────────────────────────────────────────────────────────────────────────────────────────────
```
```
   ✹ Travis  projects  knowledge  factory  settings                                                                                         ◆ 3 waiting ^o   acme
─────────────━━━━━━━━───────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────
```
The factory page in your own factory, at 80 and 120:
```
   ✹ Travis  projects  knowledge  factory  settings   ◆ 3 waiting   forge-dev
```
```
   ✹ Travis  projects  knowledge  factory  settings                                ◆ 3 waiting ^o   forge-dev / forge
```

- **`^o`** is `muted`. It's there while something waits, on every page but Travis's own.
- **Where it doesn't all fit,** these go in this order: `^o`, the project, the factory's name (cut to 8 columns, then gone), one of the two columns between the tabs, the lead's name (cut to 8), the word `waiting`. The number never goes.
- **`^o` comes back** where something that went leaves it room, as at 60. The tabs never move for it.
- **The project** stands after the factory only on the factory page and in Settings.

## A project

80×24, as it opens:
```
   ✹ Travis  projects  knowledge  factory  settings     ◆ 3 waiting ^o   acme
─────────────━━━━━━━━───────────────────────────────────────────────────────────
   shop
 › chat     ✹ Travis · Semicolons are on #83 now, and #88 waits for it.
   files    ! websites.md · plan.md · 2 more
   about    What belongs to no feature: small fixes, and the upkeep of the s…

   ‹ backlog 11                                                     done 21 ›
   ready 3                    in progress 4              review 1
   #88 Tax rates for 2026     #83 Semicolons, not co…    #80 Refund a part of…
    ✢  waits for #83           ✢  ● working               ✽  ◆ finished
   #90 Unpair a lost phone    #84 Retry a failed pay…
    ✶  waits for #86           ✢  × failed
   #91 Faster search          #85 Check the file in…
    ✢  waits for #83           ❋  ◆ asks you
                              #86 Pair on the same n…
                               ✶  ● working



────────────────────────────────────────────────────────────────────────────────
   Ask Travis for something · @ another bot · / commands
────────────────────────────────────────────────────────────────────────────────
   ↑/↓ pick   ⏎ open   tab ask   esc projects   ←/→ screens     ● Forge is on
```

60×20, with a card lit:
```
   ✹ Travis projects knowledge factory settings    ◆ 3 ^o
────────────━━━━━━━━────────────────────────────────────────
   shop
   chat     ✹ Travis · Semicolons are on #83 now, and…
   files    ! websites.md · plan.md · 2 more
   about    What belongs to no feature: small fixes, and…
   ‹ backlog 11 · ready 3                       done 21 ›
   in progress 4                 review 1
   #83 Semicolons, not commas    #80 Refund a part of an
    ✢  ● working                     order
   #84 Retry a failed payment     ✽  ◆ finished
    ✢  × failed
 › #85 Check the file in Exc…
    ❋  ◆ asks you
   #86 Pair on the same netw…
    ✶  ● working
────────────────────────────────────────────────────────────
   Ask Travis about #85 · @ another bot
────────────────────────────────────────────────────────────
   ↑/↓ card   ←/→ column   ⏎ open   esc projects     ● on
```

164×44, without its rules and the prompt's blank rows:
```
   ✹ Travis  projects  knowledge  factory  settings                                                                                         ◆ 3 waiting ^o   acme

   shop

   chat     ✹ Travis · Semicolons are on #83 now, and #88 waits for it.
   files    ! websites.md · plan.md · 2 more
   about    What belongs to no feature: small fixes, and the upkeep of the shop itself.

   backlog 11                       ready 3                          in progress 4                    review 1                         done 21

   #97 Gift cards                   #88 Tax rates for 2026           #83 Semicolons, not commas       #80 Refund a part of an order    #79 Paginate GET /orders
    ✺  designer                      ✢  waits for #83                 ✢  ● working                     ✽  ◆ finished                    ✢  developer

   #98 Dark mode for the till       #90 Unpair a lost phone          #84 Retry a failed payment                                        #78 Export endpoint
    ✺  designer                      ✶  waits for #86                 ✢  × failed                                                       ✢  developer

   #99 Print a receipt twice        #91 Faster search              › #85 Check the file in Excel                                       #77 Search by customer
   unassigned                        ✢  waits for #83                 ❋  ◆ asks you                                                     ❋  qa

   #101 Sort customers by name                                       #86 Pair on the same network                                      #75 A receipt by mail
    ✢  developer                                                      ✶  ● working                                                      ✢  developer
[15 rows: backlog and done go on]
   3 more                                                                                                                              12 more
   Ask Travis about #85 · @ another bot
   ↑/↓ card   ←/→ column   ⏎ open   tab ask   ⇧tab hide   esc projects   v details                                                 ● Forge is on · 2 bots working
```

- **How many columns:** two at 60, three at 80, and all five from 120. None is wider than 40 cells.
- **An empty column isn't shown.** A project without cards has only the rows, and the prompt says `Ask Travis for a card`.
- **Columns out of view** are named with their counts in one `muted` row, on the side where they are. `asks you` follows in the accent if one of their cards does. The row goes when all columns fit.
- **Where you are:** the lit card with its `›`. At first the middle column is the one at work.
- **`↑`** from a column's top card goes to `about`. `↓` from there goes back to the column you were in.
- **The `chat` row** shows the newest message and who wrote it, or `◆` and the question if something there asks you.
- **`files`** is there once a project has some. A card's number is never cut in half.
- **Styles:** the project's and columns' names are `strong`, the row names `muted`, and the lit row or card `picked`. Without colour the lit one is reversed.
- **Loading, failed and Forge off** say what they say today, under the rows.

## A card, opened

```
   #85 Check the file in Excel
   shop · in progress · ❋ qa
   … what it asks for is above · home
   │ The file opens. Now the tests, before I call it checked.
     · 1 edit · 9 reads

     ◆ qa wants to run a command
     $ cargo test --workspace --locked
     in       ~/code/shop
     reason   check the export
     as you, on this Mac
       1  allow once
       2  allow for this run · recommended
       3  always allow `cargo test …` for qa, on this Mac
       4  always allow, and share with the team · proposes qa's bot.toml
       n  deny
       e  edit the command first

────────────────────────────────────────────────────────────────────────────────
   Write to qa: it reads it when its run ends · @ another bot
────────────────────────────────────────────────────────────────────────────────
   ↑/↓ pick   1–4 allow   n deny   e edit   tab write   esc back         ● on
```

The ask has the keys at once, but no answer is picked, so a second `⏎` does nothing. The project's name is new in the facts row. `esc` always leads to the project, on this card.

## The three rows, opened

**Chat.** It works as Travis's chat does: you type at once.
```
   shop · chat

   ▌ you 14:01
   ▌ Excel here needs semicolons, not commas.

   ✹ Travis 14:03
   │ Then the export should follow the shop's country. I made #83 for
   │ developer; #88 waits for it.
     · 2 steps

     ● #83 started · ✢ developer · 14:06
     ● #85 started · ❋ qa · 14:10

   ▌ you 14:11
   ▌ Is that on a card yet?

   ✹ Travis 14:12
   │ Semicolons are on #83 now, and #88 waits for it.
────────────────────────────────────────────────────────────────────────────────
   Ask Travis for something · @ another bot · / commands
────────────────────────────────────────────────────────────────────────────────
   ⏎ send   pgup/pgdn read   esc back                           ● Forge is on
```

**Files.** It's laid out as the `knowledge` tab is, with the text beside the list from 110 columns.
```
   shop · files
 › ! websites.md                                           researcher · today
   plan.md                                                     writer · today
   contacted.csv                                           writer · yesterday
   mail-texts.md                                              writer · dec 22
────────────────────────────────────────────────────────────────────────────────
   ! Written after its run read untrusted content

   Websites that could link to us
   ──────────────────────────────

   Nine sites, the likeliest first. Checked on December 25.

   Site               Why it fits          Asked
   ─────────────────  ───────────────────  ──────
   tills.example      reviews tills        no
   cafes.example      lists café tools     no
   … 11 more lines · pgdn
────────────────────────────────────────────────────────────────────────────────
   Ask Travis about this file · @ another bot
────────────────────────────────────────────────────────────────────────────────
   ↑/↓ file   pgup/pgdn read   tab ask   esc back               ● Forge is on
```

What the drawing leaves open, designer decided on 2026-12-26 as card #171 was built:

- **The row `files`** names at most two files, then `N more`. One if two don't fit, and that one is cut with `…` if it has to be. `! ` and `N more` are never cut.
- **A long name** goes before who wrote it: first who goes, then the day, and the name is cut only if it doesn't fit alone. What the row drops stands over the text: a cut name `strong`, who and day `muted`.
- **With details** a `muted` row over the text says `run #412 · card #61 · version 9`, on the same row as who and day.
- **A new version while you read** takes the old one's place with its `!`, once it's loaded. You stay where you read, and nothing is said.
- **Files that can't be listed:** the row says `× can't read the files`, and the page why. If they were listed before, they stay, without a `×`. While they load for the first time there's no row.
- **The lit file is removed:** the next one is lit, and the prompt's rule says `that file was removed · its versions stay 30 days`. A draft you had begun is about no file until you light one yourself, so its message ends in `from projects`.
- **Under 110 columns** the list has at most a third of the height, not half as on the `knowledge` tab. Its last row counts the files out of view at every size: `↓ 37 more`.
- **Light another file while you write,** with the wheel or a click, and your draft is about that one. A message you were confirming is a draft again. The wheel at the list's end lights nothing, so the draft stays as it was.
- **The last file is removed:** you're back on the project, on `chat`, and the rule says the same. In the prompt the keys and your draft stay.

**About.** The facts come first, so long instructions never push them away.
```
   shop · about
   folder   ~/code/shop
   bots     ✹ Travis   ✢ developer   ✺ designer   ❋ qa   ✽ reviewer   ✶ ios-dev
   routines check-the-export · next mon 09:00 · starts qa
            nightly-e2e · off after failing
   used     84k tokens today · 410k this week

   What belongs to no feature: small fixes, and the upkeep of the shop itself.

   Prices are kept in the smallest coin, never as decimals.
   A receipt that was printed never changes.
[7 blank rows]
────────────────────────────────────────────────────────────────────────────────
   Ask Travis about shop, or to change it · @ another bot
────────────────────────────────────────────────────────────────────────────────
   tab ask   esc back   ←/→ screens   / commands   ! shell      ● Forge is on
```

What the drawing leaves open, designer decided on 2026-12-26 as card #172 was built:

- **A routine:** its name, when it's next, and what it starts. One that a commit or the like starts says that instead: `review · on a commit to main · starts reviewer`. One that's off says only `off`, or `off after failing` (`bad`). They stand in the factory page's order. One that names no project is the main project's.
- **None starts:** over them stands why, in the accent, as the factory page says it: `None starts anything here: paused, all of them, …`, and what to do about it. While they're paused each says `paused` in the place of when.
- **A row too long** breaks after a `·` and goes on 2 cells further in. Nothing is cut, and all of them show.
- **`used`** with nothing today is `nothing today · 410k tokens this week`, and with nothing at all `nothing this week`.
- **No routines:** no row, also while they load for the first time. `used` says `loading…` then.
- **What can't be read** says so on its own row, `× can't be read: …`, and what was read before stays. With Forge off and nothing read before, neither row is there.

## The projects page

```
   shop                                                            ◆ asks you
   What belongs to no feature: small fixes, and the upkeep of the shop itsel…
   backlog 11 · ready 3 · in progress 4 · review 1         ✢ developer on #83

 › gift-cards
   A customer buys a card with an amount on it, and pays with it later.
   backlog 4

   csv-export                                                      ◆ asks you
   Customers can export their orders as CSV, so that their bookkeeping opens…
   ready 1 · in progress 2 · done 1                         ✺ designer on #62

   refunds
   A shop gives the money back for an order, whole or in part.
   backlog 1 · in progress 3                                ✽ reviewer on #71

   ↓ 13 more   asks you

────────────────────────────────────────────────────────────────────────────────
   Ask Travis for something · @ another bot · / commands
────────────────────────────────────────────────────────────────────────────────
   ↑/↓ project   ⏎ open   tab ask   ←/→ screens                 ● Forge is on
```

`4 quiet` isn't needed: quiet projects simply stand last. `failed`, `new`, `no bot yet` and the time at the right go too.

## The limit switch

Built by card #183. To print it:
`cargo test -p forge --locked --bin forge the_limit_switch_as_drawn -- --nocapture --test-threads 1`.

```
 › go on after a limit         on

   Work that stopped at your Claude limit goes on by itself once it resets.
   Off: Forge asks you first.
```
Forge's line in the chat, with the switch on and then off:
```
     ● Claude's limit is reached · work goes on by itself at 14:05
     ● Claude's limit is reached · Forge asks you at 14:05
```
With it off, this one item stands with Travis after the reset:
```
     ◆ Claude's limit has reset: may 3 runs go on?
     #83 Semicolons, not commas · #86 Pair on the same network · 1 more
       y  go on
```
- **It counts as one** in `◆ N waiting`. Its key is `y`, as yes is everywhere else.
- **On a card** its run says `◆ can go on`. Once opened, `y` lets that run go on and `^c` ends it.

Agreed with designer as it was built:

- **In Settings** it's the last of this Mac's settings, which come first. Until Forge knows the switch it says `loading…`, muted, and one that can't be read or kept `× ‹why›`. No key changes it then.
- **The time in the chat** is the reset's own, with `at` only for one today: `Forge asks you tomorrow 01:00`. Until Forge knows the switch the line ends after `reached`. Once the time has passed it's `● Claude's limit was reached`, with nothing after.
- **The item** stands after the asks, and goes with its last run. One run is `may #83 go on?`, and one without a card `may developer go on?`, with where it talks under it. `y` lets go on the runs it counted when it was drawn, and none that came since. There's no `n`.
- **In a chat** `y` is only a letter: the run is answered in Waiting.

## The usage page

60×20:
```
   ✹ Travis projects knowledge factory settings    ◆ 3 ^o
───────────────────────────────━━━━━━━──────────────────────
   Your limits · all your use counts, also outside Forge

   Claude                            used          resets
   session                            47%  tomorrow 01:00
   week                               49%       tue 10:00
   week, Fable                        41%       tue 10:00

   Used in this factory            tokens     of 2M a day
   wed dec 23                        1.3M             65%
   thu dec 24                        1.2M             60%
   today                             412k             21%

   needed you   3 asks today, answered in 4 min on
   … 2 more lines · pgdn
────────────────────────────────────────────────────────────
   Ask Travis for something · @ another bot · / commands
────────────────────────────────────────────────────────────
   ↑/↓ pick   esc list   pgup/pgdn read   tab ask    ● on
```
80×24:
```
   ✹ Travis  projects  knowledge  factory  settings     ◆ 3 waiting ^o   acme
──────────────────────────────────━━━━━━━───────────────────────────────────────
   Your limits · all your use counts, also outside Forge

   Claude                                                used          resets
   session                                                47%  tomorrow 01:00
   week                                                   49%       tue 10:00
   week, Fable                                            41%       tue 10:00

   Used in this factory                                tokens     of 2M a day
   wed dec 23                                            1.3M             65%
   thu dec 24                                            1.2M             60%
   today                                                 412k             21%

   needed you   3 asks today, answered in 4 min on average
   went wrong   2 runs failed




────────────────────────────────────────────────────────────────────────────────
   Ask Travis for something · @ another bot · / commands
────────────────────────────────────────────────────────────────────────────────
   ↑/↓ pick   esc list   tab ask   ←/→ screens   ! shell        ● Forge is on
```
164×44:
```

   needs a look                                                                             Your limits · all your use counts, also outside Forge
    ×  ops            22:10  failed · cargo test exited 101
    ×  heal-incident  switched itself off after failing                                     Claude                                           used          resets
    !  sentry         needs connecting on this Mac                                          session                                           47%  tomorrow 01:00
                                                                                            week                                              49%       tue 10:00
   now                                                                                      week, Fable                                       41%       tue 10:00
    ◆  designer       #62 Export button · asks you
    ●  developer      #61 Export endpoint GET /orders.csv · 12 min                          Used in this factory                           tokens     of 2M a day
                                                                                            wed dec 23                                       1.3M             65%
   next                                                                                     thu dec 24                                       1.2M             60%
       nightly-e2e    tomorrow 12:00  qa
                                                                                            needed you   3 asks today, answered in 4 min on average
   done lately                                                                              went wrong   2 runs failed
    ✓  reviewer       22:11  The commit is fine as it is.
    ✓  developer      22:09  Two tests were wrong.

   factory
       bots
       routines
       connections
 ›     usage          412k of 2M tokens
       runs
       log
[12 blank rows]
   Ask Travis for something · @ another bot · / commands

   ↑/↓ pick   tab ask   ⇧tab hide   p pause all   ←/→ screens   ! shell                                                                             ● Forge is on
```
- **Today's row** goes beside the list, because the list's own line has it, as now. If today is the week's only day, the table goes too.
- **A used budget:** `Routines start nothing more today: the budget is used.` stands right under the table, in the accent, or in its place with a blank row above and below.
- **Loading or failed:** the heading without its column heads, and `loading…` or `× can't be read: ‹why›` under it, nothing more.
- **A routine that switched itself off** is said after the failed runs where the list isn't beside: `2 runs failed · 1 routine switched itself off`.
- **Where the page is cut** the rows keep their order: today's total isn't said again on top.
- **A wide budget:** `of 1000000M a day` gets the columns it needs, and the tokens move left with their head, so a blank always stands between two columns. Where there's no room left the title or the day is cut with `…`, never a number.
- **Styles:** `Used in this factory` is `strong`, the numbers and column heads `muted`.
- **A full week** still fits whole at 80×24.

## A reached limit

It stands at the right of the footer on every page, in the accent, in place of `● Forge is on`. The longest form that fits is used:

| Form | Without a time |
|---|---|
| `! at Claude's limit until 14:05` | `! at Claude's limit` |
| `! at a limit until 14:05` | `! at a limit` |
| `! at a limit` | the same |

- **The shortest form never goes;** keys give way first. On another day it's `until tomorrow 01:00` or `until tue 10:00`.
- **It comes** when a run of Forge's waits for the reset. **It goes** when none does, and stays while another run works. A limit you reach outside Forge isn't known here until then.
- **The time** is the latest reset still ahead that a waiting run was told of. Where Claude Code gave none, or it has passed and a run still waits, there's no time.
- **Forge off** and another version of Forge come before it.
- **A run that waits for Claude has no mark,** like a card that waits for another card. Its words are `waits for Claude`, `muted`, wherever `asks you` stood. It isn't counted in `◆ N waiting`.
```
   now
       developer      #61 Export endpoint GET /orders.csv · waits for Claude
   factory
 ›     usage          412k of 2M tokens
```
- **Said once:** the factory's usage line loses `! at a limit` and keeps `! near a limit`. While the usage table shows its `! reached` row, the footer says `● Forge is on` as always.

Agreed as card #179 was built, with designer, and with Onur when the mark comes and goes:

- **How many bots work** follows only the longest form, `muted`: `! at Claude's limit until 14:05 · 1 bot working`. It goes first, then the forms get shorter, and only then keys go.
- **Without a time** Forge tries again an hour after. That hour is never shown as `until …`, nor is the minute a run waits past a reset that was given.
- **`! near a limit`** stays in the usage line for a limit from 90% while another is reached.
- **`waits for Claude`** is also what a card's workflow, a bot in `bots` and a card's run with details on (`run #152 waits for Claude`) say. In the runs list the mark's cell is blank and `waiting` is `muted`.
- **What asks you is said first:** `◆ asks you` if the card's workflow or an older run on it does, `asking you` if any run of the bot does.
- **The facts of an opened card** say `workflow build-feature waits for Claude`, and once the limit has reset and its run needs your yes `workflow build-feature can go on`, `muted` as all facts are.

## One switch for details

Changed on 2026-12-30 by [ADR 63](../../forge/knowledge/adr/0063-only-a-runs-steps-fold.md): the switch holds
for chats and open cards, `v` works on an open card only, and Settings has no line for it.

- `details` in Settings, off at first, is the only one: each step, run and step numbers, ids, paths and tokens,
  on every screen. The old values per screen are ignored.
- `v` shows or hides them in any list, and `/details` in a chat. `v details` is its only label.
- The factory page always shows its details, so `v` does nothing there. What an ask must show never depends on it.
- **In Settings** the help's third line is `The factory page always shows them.`
- **`/details`** answers `details show on every screen · /details hides them`, or `details are hidden · /details shows them`.

## `←/→`

They change the tab, except in three places where they have a job of their own: in the prompt they move the
cursor, on a card they change the column, and on an ask that has the keys they do nothing. The `‹…›` round a
tab's name goes. `esc` on a tab's first list does nothing and isn't named.

Decided by designer as card #179 was built:

- **The header never has the keys.** Under 110 columns a factory page that's opened still has `esc list`.
- **In Settings** they change the tab, never a value. While you type in a field they move the cursor.
- **In Travis's chat** the prompt's footer says `esc screens`. After it: `←/→ screens   ↑/↓ scroll   tab what waits   ⏎ or type to write`, with `↑/↓` only if the chat scrolls and `tab` only while something waits. A second `esc` does nothing. In a project's chat `esc` goes to its project at once.
- **In Waiting** they change the tab while no ask has the keys.
- **On an opened card** they do nothing, and the footer doesn't name them.

## `#csv-export` alone in the prompt

The list over the prompt and its rows stay as they are. Once the whole name is there, the footer says what `⏎` does, at 80 and at 60:
```
   ↑/↓ pick   tab fill in   ⏎ open the project   esc close      ● Forge is on
```
```
   ↑/↓ pick   tab fill in   ⏎ open the project       ● on
```

At 164 it's the 80-column row, with Forge's state in full.

- It opens as `⏎` on the projects page does. What you typed is cleared.
- With half a name, or another row picked, `⏎` fills in as today. A name no project has is sent as a message, as a card's unknown number is.

## Every key

| Key | Projects page | A project | A card | Chat | Files, about |
|---|---|---|---|---|---|
| `↑/↓` | project | row or card | scroll, or pick an answer | your text's rows | file, or scroll |
| `←/→` | screens | on a card the column, on a row the screens | nothing | the cursor | screens |
| `⏎` | open | open | give the picked answer | send | nothing |
| `esc` | nothing | projects | its project | its project; in Travis's chat, out of the prompt | its project |
| `tab` | ask Travis | ask Travis | write to its bot | fill in a name | ask Travis |
| `pgup/pgdn` | a page | nothing | read | read | read |
| `home/end` | first, last | `chat`, the column's last card | what it asks for, newest | the line's ends | top, end |
| `^c` | nothing | nothing | stop its run | stop the run there | nothing |
| `space` | nothing | nothing | hold its workflow, or let it go on | a letter | nothing |

- **On an ask,** its own keys work too: `1–4`, `y`, `n`, `e`.
- **Everywhere:** `^o` what waits, `v` details (`/details` in a chat), `⇧tab` hide the prompt, `/`, `!`, `^q`.
- **Gone:** `b`, `i`, `^j/^k`, `o` on a card, and `/board`. `#83` or `#csv-export` alone in the prompt still opens that card or project.

## What each document loses

| Document | What goes |
|---|---|
| **ADR 54** | Point 3's cards at the left with the chat or card at the right, and all of point 4 |
| **project-page-screens.md** | The list and all its rules (parts 1, 3 and 4), `4 quiet`, `b`, the rows under the columns, `^j/^k`. An ask no longer stands beside a list that has the keys |
| **project-files-screens.md** | Files at the end of the list, `routines and use`, older versions on screen, the use by bot |
| **travis-first-screens.md** | Part 7's instructions over a project's chat, and part 8 |
| **usage-limits-screens.md** | Its tables, and `· ! at a limit` in the factory's list |
| **Settings** | `the list's width` |

**Also left out:** `starts a card's bot` under a column's name. A routine that's off shows in `about` and on the factory page. The rows under the columns go because `⏎` shows all of that.
