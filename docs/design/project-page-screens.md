# A project is one page: every screen and every key

Since 2026-12-26 [terminal-after-review-screens.md](terminal-after-review-screens.md) holds where this says
something else, and card #149 built its page of a project: only the columns, with the rows `chat` and `about`
over them. Gone from here are the list at the left and all its rules (parts 1, 3 and 4), `4 quiet` (part 2),
`b` and the rows under the columns (part 5), `^j/^k` (part 6), and an ask that stands beside a list which has
the keys. What part 6 says of drafts, of messages that weren't posted and of cards that can't be opened still
holds. The next two paragraphs tell how it was before.

Status: designer's drawings for card #146, accepted by Onur on 2026-12-25 with the seven changes below.
Card #147 built Travis's tab across the whole width (part 7, but for what waits at the end of his chat) and
the overview (part 2), with their keys. Card #148 built a project's page (parts 1 to 4, and its keys in part 6);
the columns (part 5) and what waits (part 7) aren't built. Until they are, `b` opens the `board` tab on the lit
card, `⏎` there opens a card on its project's page and `esc` goes to its cards. The header at 80 columns has no
room for the factory's name while that tab stands. The list of a project is printed in every state by
`cargo test -p forge --locked --bin forge a_projects_page_as_drawn -- --nocapture --test-threads 1`. It completes [project-page.md](project-page.md) and
[ADR 54](../../forge/knowledge/adr/0054-a-project-is-one-page.md); where it differs from the pictures in
[project-page/](project-page/), this holds.

Cards #147 (Travis's tab and the overview), #148 (a project's page) and #149 (the columns, and what goes)
build it. Parts 7 and 8 list what changes in the older documents. Each correction goes in with the card that
builds what it describes, so that those documents don't describe screens nobody can open.

## What changes in the pictures accepted first

1. **A card with an ask at 80×24 (r3)** shows the whole ask, with the folder, the reason and `as you`. The
   conversation gives way to it.
2. **Every ask shows all its answers at every size.**
3. **While an ask has the keys, the footer names its answers.**
4. **The prompt loses `in csv-export`.** The list beside it says so.
5. **The overview has the main project first, then the newest,** so rows don't move under your keys.
6. **With only one project, `projects` opens on it.**
7. **`esc` from a card you opened in the chat goes to its cards, not back to the chat.** `home` then goes to
   the chat.

## 1. A project with 40 cards

Gone since card #149, with all its rules.

80×24, with the keys on the list:

```
   forge   ✹ Travis  projects  files  factory  settings    ◆ 3 waiting   acme
─────────────────────━━━━━━━━───────────────────────────────────────────────────
   shop                       #83 Semicolons, not commas
   backlog 11                 in progress · ✢ developer · then #88 starts
   #97 Gift cards     ✺       … what it asks for is above · pgup
   #98 Dark mode for… ✺         Shops there need semicolons; the others keep
   #99 Print a recei…           their commas.
   8 more
   ready 3                    ✢ developer 14:06
   #88 Tax rates for… ✢         I'll start with how the writer quotes a
   #90 Unpair a lost… ✶         field today.
   #91 Faster search  ✢
   in progress 4                The separator is an argument of the writer,
 › #83 Semicolons, n… ✢ ●       so that's one line. The quotes are the real
   #84 Retry a faile… ✢ ×       work: an address has commas in it.
   #85 Check the fil… ❋ ◆       · 2 edits · 3 commands · 9 reads
   #86 Pair on the s… ✶ ●     ✢ working…
   review 1
   #80 Refund a part… ✽ ◆
   ↓ 21 more
────────────────────────────────────────────────────────────────────────────────
   Write to developer: it reads it when its run ends
────────────────────────────────────────────────────────────────────────────────
   ↑/↓ card   ⏎ read   tab write   ^c stop   b columns   esc projects    ● on
```

The list at its end:

```
   shop
   ready 3
   #88 Tax rates for… ✢
   #90 Unpair a lost… ✶
   #91 Faster search  ✢
   in progress 4
   #83 Semicolons, n… ✢ ●
   #84 Retry a faile… ✢ ×
   #85 Check the fil… ❋ ◆
   #86 Pair on the s… ✶ ●
   review 1
   #80 Refund a part… ✽ ◆
   done 21
   #79 Paginate GET … ✢
   #78 Export endpoi… ✢
   #77 Search by cus… ❋
 › 18 more
   ↑ 11 more
```

120×40:

```
   forge   ✹ Travis  projects  files  factory  settings                                         ◆ 3 waiting ^o   acme
─────────────────────━━━━━━━━───────────────────────────────────────────────────────────────────────────────────────────

   shop                                           #83 Semicolons, not commas
                                                  in progress · ✢ developer · then #88 starts
   backlog 11
   #97 Gift cards                         ✺       ✹ Travis 14:03
   #98 Dark mode for the till             ✺         Excel in German and Norwegian opens a CSV with commas as one
   #99 Print a receipt twice                        column. Shops there need semicolons; the others keep their commas.
   #101 Sort customers by name            ✢
   #102 A shop in two currencies                  ✢ developer 14:06
   6 more                                           I'll start with how the writer quotes a field today.

   ready 3                                          The separator is an argument of the writer, so that's one line.
   #88 Tax rates for 2026                 ✢         The quotes are the real work: an address has commas in it.
   #90 Unpair a lost phone                ✶         · 2 edits · 3 commands · 9 reads
   #91 Faster search                      ✢       ✢ working…

   in progress 4
 › #83 Semicolons, not commas             ✢ ●
   #84 Retry a failed payment             ✢ ×
   #85 Check the file in Excel            ❋ ◆
   #86 Pair on the same network           ✶ ●

   review 1
   #80 Refund a part of an order          ✽ ◆

   done 21
   #79 Paginate GET /orders               ✢
   #78 Export endpoint                    ✢
   #77 Search by customer                 ❋
   #75 A receipt by mail                  ✢
   #74 Pair once, stay paired             ✶
   16 more
────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────

   Write to developer: it reads it when its run ends · @ another bot

────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────
   ↑/↓ card   ⏎ read   tab write   ^c stop   b columns   esc projects   ←/→ screens   v steps           ● Forge is on
```

As in the main pictures, a message's bar (`│`, `▌`) is a background colour, so it doesn't show in these drawings. Part 3 shows the bars without colour.

### The rules

- **Width of the list:** 22 cells from 64 columns, 26 from 80, 46 from 120. You can drag its edge from 16 to 48 cells, and the right side keeps at least 44. The right side's text starts 4 cells after the list's edge.
- **A row:** the number in `muted`, the title in `text` (`muted` in done), cut with `…`. The spark and the state's mark stand in 3 cells at the right edge, after one blank cell.
- **Marks:**

| Mark | Means | Style |
|---|---|---|
| `●` | at work | `good` |
| `◆` | waits for you | accent |
| `×` | failed | `bad` |
| `■` | interrupted or paused | `bad` |
| `○` | stopped by you | `muted` |
| `!` | can't start | `bad` |

- A card where nothing goes on has no mark.
- **The lit row** is `picked`, up to the list's edge. It has `›` only while the keys are on the list.
- **When it doesn't all fit,** these give way in this order:
  1. A card's second row, where the list is 40 cells or wider.
  2. The columns that act as backlog and done are cut to 3 cards, or 5 from 30 rows. A `muted` row counts the rest: `18 more`. One card is never hidden behind such a row.
  3. The blank rows.
  4. The list scrolls.
- **Ready, in progress and review are never cut.** They only scroll.
- **The project's name never scrolls.**
- **Done has the newest first.** Backlog keeps the board's order.
- **`⏎` on `18 more`** puts the rest in its place, until you leave the project. A card you go to by its number opens the row it's under. Opening it never changes a card back to two rows.
- **The last row counts the cards out of view:** `↓ 21 more`, or `↑ 5 · ↓ 6`. Those behind a `more` row in view aren't counted again. It ends in `asks you`, in the accent, if a card out of view does.
- **The right side follows at once** with the title and facts. What was said loads after 200 ms at rest, or at once with `⏎`. Until then it says `loading what was said…`.
- **What names a key names the one that works.** With the keys on the list it's `… above · pgup`, and in the text `… above · home`. Below it's `↓ newer messages pgdn` in both, since `pgdn` always works (Onur, 2026-12-30).
- **The title stands on both sides on purpose.** The row is how you find the card, and it's often cut.

**Agreed with designer as it was built** (card #148):

- **`18 more`, lit,** is as the project's name for the right side, the prompt, `tab`, `pgup/pgdn` and `^c`. Only
  `⏎` differs.
- **The marks** are the board's. A run that waits for another bot is `●`. Work that didn't come in is `◆` only
  where it asks you. The spark turns only while its bot works on this card.
- **The blank row on top:** from 30 rows both sides have it. Under 30 the right side has it when the list has its
  blank rows and no ask stands at the right. Under 64 columns and under 30 rows neither has it.
- **The lit card leaves the project:** the row now in its place is lit, the last one's is the one above, and with
  none left the name. The keys go to the list, which takes none until you've stopped typing for a moment. The
  prompt's rule says `#83 is no longer in shop` until the next key the list takes, and the draft stays with #83.
  A card that changes its column stays lit, with the keys where they were.

### A card that asks

Keys on the list, 80×24. The ask is shown and takes no key:

```
   forge   ✹ Travis  projects  files  factory  settings    ◆ 3 waiting   acme
─────────────────────━━━━━━━━───────────────────────────────────────────────────
                              #61 Export endpoint GET /orders.csv
   csv-export                 in progress · ✢ developer · then #63 starts
                              … what it asks for is above · pgup
   backlog 0                    · 1 edit · 2 commands · 9 reads

   ready 1                      ◆ developer wants to run a command    10:41
   #63 Document the … ✢         $ cargo test --workspace --locked
                                in       ~/code/shop
   in progress 2                reason   check the fix
 › #61 Export endpoi… ✢ ◆       as you, on this Mac
   #62 Export button  ✺ ◆         1  allow once
                                  2  allow for this run · recommended
   review 0                       3  always allow `cargo test …` for
                                     developer, on this Mac
   done 1                         4  always allow, and share with the team
   #58 Paginate GET … ✢              · proposes developer's bot.toml
                                  n  deny
                                  e  edit the command first
────────────────────────────────────────────────────────────────────────────────
   Write to developer: it reads it when its run ends
────────────────────────────────────────────────────────────────────────────────
   ↑/↓ card   ⏎ answer   tab write   b columns   esc projects            ● on
```

After `⏎` the ask has the keys. Three things change: the `›` goes, `pgup` becomes `home`, and the footer is:

```
   ↑/↓ pick   1–4 allow   n deny   e edit command   esc its cards        ● on
```

- **Not taking keys:** the answers' keys are `muted` and regular, none in the accent. Everything else is as always.
- **Taking keys:** they're bold, and the recommended one's is in the accent.
- `⏎` on the way in never answers.

## 2. The other states

The list alone, 26 cells wide. A board with columns of its own:

```
   shop-page
   idea 2
   #41 What a shop s…
   #44 Prices with t…
   to write 1
   #43 How to refund  ✎
   writing 1
   #42 Export, step … ✎ ●
   with a reader 0
   out 6
   #40 Pair a phone   ✎
   #39 First day      ✎
   #38 Opening hours  ✎
   3 more
```

Its columns keep their names and order. What a column acts as decides whether it's cut. What a column starts is said only in the columns view.

| No cards | Loading | Failed | Forge off |
|---|---|---|---|
| `refunds` | `shop` | `shop` | `shop` |
| `backlog 0` | `loading…` | `× can't read the board: the database is busy` | `Forge stopped, and is starting again. The cards come back with it.` |
| `ready 0`, and so on | | | |

- **No cards:** each column has its name and `0`, with a blank row between them. The right side says `Nothing here yet.` The prompt says `Ask Travis for a card · @ another bot`.
- **Loading** is `muted`. The right side says `loading what was said…` until what was said is here, and
  `Nothing here yet.` only once it's known that nothing was.
- **Failed** is `×` and the reason in `bad`, wrapped and never cut, set in by 2 cells. The right side
  says `× what was said didn't load: ‹why›` in the same way, only in the place it's about, until it loads.
- **Forge off** is `muted` and stands only if no cards had loaded. Cards already there stay. The footer says `× Forge is off · waiting for it…`.
  At 80 columns the hints for `tab`, `b`, `^c` and `←/→` go before this gets shorter.
- **Each side fails by itself.** A chat that didn't load says so at the right.
- **The overview** says the same in its first row: `loading the projects…`, `×` and why, or Forge's sentence with `The projects come back with it.`
- **One project only:** the tab opens on it, with the keys on its list. `esc` there does nothing, and the footer names neither `esc projects` nor `^j/^k`. Once there's a second one, the overview is there.

**The overview with 14 projects,** 80×24:

```
   forge   ✹ Travis  projects  files  factory  settings    ◆ 3 waiting   acme
─────────────────────━━━━━━━━───────────────────────────────────────────────────
   shop
   What belongs to no feature: small fixes, and the upkeep of the shop itsel…
   backlog 11 · ready 3 · in progress 4 · review 1         ✢ developer on #83

   refunds
   A shop gives the money back for an order, whole or in part.
   idea 1 · writing 1                                      ✢ developer on #66

 › order-search
   Find an order by its customer, its number or what was bought.
   backlog 4                                                       no bot yet

   csv-export                                                      ◆ asks you
   Customers can export their orders as CSV, so that their bookkeeping opens…
   ready 1 · in progress 2 · done 1                        ✢ developer on #61

   ↓ 9 more   asks you
   4 quiet
────────────────────────────────────────────────────────────────────────────────
   Ask Travis for something · @ another bot · / commands
────────────────────────────────────────────────────────────────────────────────
   ↑/↓ project   ⏎ open   b columns   tab ask   ←/→ screens     ● Forge is on
```

- **A project with nothing written about it** has two rows: its name, then its cards.
- **The counts lose whole facts from their end,** so done goes first. At least 2 cells stand between them and who's at work. Under 64 columns who's at work goes first.
- **It scrolls by whole blocks.** `4 quiet` is always its last row.
- **`⏎` on `4 quiet`** lists them in its place, one row each with the day at the right edge. `⏎` again folds them. The page of quiet projects goes.
- From 120 columns a block is 106 wide, as in the main picture.

## 3. Without colour, 80×24

Gone since card #149.

```
   forge   ✹ Travis  projects  files  factory  settings    ◆ 3 waiting   acme
─────────────────────━━━━━━━━───────────────────────────────────────────────────
                          │
 › csv-export             │   Customers can export their orders as CSV, so
                          │   that their bookkeeping opens them… more
   backlog 0              │
                          │     ✓ #58 done · ✢ developer
   ready 1                │   │ Paginated GET /orders, with 3 tests.
   #63 Document the … ✢   │
                          │   ▌ you 09:10
   in progress 2          │   ▌ Excel here needs semicolons, not commas.
   #61 Export endpoi… ✢ ◆ │
   #62 Export button  ✺ ◆ │   ✹ Travis 09:12
                          │   │ I put it on #61. #62 and #63 aren't touched
   review 0               │   │ by it.
                          │     · 3 steps
   done 1                 │
   #58 Paginate GET … ✢   │     ● #61 started · ✢ developer · 10:28
                          │     ● #62 started · ✺ designer · 10:29
                          │
──────────────────────────┴─────────────────────────────────────────────────────
   Ask Travis for something · @ another bot · / commands
────────────────────────────────────────────────────────────────────────────────
   ↑/↓ card   ⏎ write   b columns   esc projects   ←/→ screens  ● Forge is on
```

- The lit row is reversed. The list's edge is a line.
- Every state has a shape of its own, and a bot at work has `●`.
- An ask's box has its `│` edge. The keys of an ask that takes none are regular, and those of one that does are bold.

## 4. 60×20: one level at a time

Gone since card #149, and its rule about the header since card #184: see "The header" in
[terminal-after-review-screens.md](terminal-after-review-screens.md).

```
   ✹ Travis projects files factory settings   ◆ 3 waiting
────────────━━━━━━━━────────────────────────────────────────
   csv-export
   Customers can export their orders as CSV, so that
   their bookkeeping opens them without work by… more

     you 09:10
     Excel here needs semicolons, not commas.

   ✹ Travis 09:12
     I put it on #61. #62 and #63 aren't touched by it.
     · 3 steps

     ● #61 started · ✢ developer · 10:28
     ● #62 started · ✺ designer · 10:29

────────────────────────────────────────────────────────────
   Ask Travis for something · @ another bot · / commands
────────────────────────────────────────────────────────────
   ⏎ send   esc its cards   ^j/^k next project       ● on
```

```
   ✹ Travis projects files factory settings   ◆ 3 waiting
────────────━━━━━━━━────────────────────────────────────────
   shop
   backlog 11
   #97 Gift cards                                     ✺
   #98 Dark mode for the till                         ✺
   #99 Print a receipt twice
   8 more
   ready 3
   #88 Tax rates for 2026                             ✢
   #90 Unpair a lost phone                            ✶
   #91 Faster search                                  ✢
   in progress 4
 › #83 Semicolons, not commas                         ✢ ●
   #84 Retry a failed payment                         ✢ ×
   ↓ 24 more   asks you
────────────────────────────────────────────────────────────
   Write to developer: it reads it when its run ends
────────────────────────────────────────────────────────────
   ↑/↓ card   ⏎ read   tab write   esc projects      ● on
```

- **Under 64 columns** the list or the right side has the page, whichever has the keys. The keys are the same.
- **A card** is drawn as in project-screens.md part 1, across the page.

## 5. The columns, behind `b`

Never built like this: since card #149 the columns are the project's page, and there are none of all projects.

**One project,** 80×24:

```
   forge   ✹ Travis  projects  files  factory  settings    ◆ 3 waiting   acme
─────────────────────━━━━━━━━───────────────────────────────────────────────────
   csv-export
   ‹ ready 1                  in progress 2              review 0 ›
   starts a card's bot
   #63 Document the CSV     › #61 Export endpoint GET
       columns                    /orders.csv
    ✢  waits for #61           ✢  ◆ asks you
                              #62 Export button
                               ✺  ◆ asks you





────────────────────────────────────────────────────────────────────────────────
   about       An endpoint that gives a shop's orders as CSV, for the same
               filters as the list.
   for         developer
   then        #63 starts when #61 is done
────────────────────────────────────────────────────────────────────────────────
   Ask Travis about #61 · @ another bot
────────────────────────────────────────────────────────────────────────────────
   ←/→ column   ↑/↓ card   ⏎ open   tab ask   esc its cards     ● Forge is on
```

**All projects,** 80×24:

```
   forge   ✹ Travis  projects  files  factory  settings    ◆ 3 waiting   acme
─────────────────────━━━━━━━━───────────────────────────────────────────────────
   all projects
   ‹ ready 5                  in progress 7              review 1 ›
   starts a card's bot
   #63 Document the CSV…    › #61 Export endpoint G…     #80 Refund a part of…
    ✢  waits for #61           ✢  ◆ asks you              ✽  ◆ finished
       csv-export                 csv-export                 shop
   #88 Tax rates for 2026     #62 Export button
    ✢  waits for #83           ✺  ◆ asks you
       shop                       csv-export
   #90 Unpair a lost pho…     #83 Semicolons, not c…
    ✶  waits for #86          ·✢· ● working
       shop                       shop
   2 more                     4 more
────────────────────────────────────────────────────────────────────────────────
   #61 Export endpoint GET /orders.csv
   about       An endpoint that gives a shop's orders as CSV, for the sam…
   for         developer
   then        #63 starts when #61 is done
────────────────────────────────────────────────────────────────────────────────
   Ask Travis about #61 · @ another bot
────────────────────────────────────────────────────────────────────────────────
   ←/→ column   ↑/↓ card   ⏎ open   tab ask   esc projects      ● Forge is on
```

**120×40** is the drawing in project-screens.md part 5, with `all projects` or the project's name in place of the row of boards, and this footer:

```
   ←/→ column   ↑/↓ card   ⏎ open   tab ask   esc projects   o open run              ● Forge is on · 1 bot working
```

- **In:** `b` on a project's list keeps its lit card. From the project's name, or from the overview, the first column that has a card is lit.
- **Out:** `esc`, or `b` again, goes back to the list, on the card you're at now. From all projects it goes to the overview, on that card's project.
- **`⏎`** opens the card on its project's page. `esc` there goes back to the columns, and the footer says `esc columns`.
- **The title row** is `strong`, and has what came of a key after it, as now.
- **`all projects`** has the five usual columns. No project of its own is called that.
- **No cards, loading, failed, off:** as the board has them today.

## 6. The keys

The keys of a project's pages are in terminal-after-review-screens.md, "Every key".

**Three levels:** the right side (prompt, a card's text or its ask), then its cards, then all projects. `esc` goes one out.

| Key | Prompt | A card's text | Its cards | Overview | Columns |
|---|---|---|---|---|---|
| `↑/↓` | its rows, then your last message | scroll, or pick an answer | the row | the project | the card |
| `←/→` | the cursor | nothing | the screen | the screen | the column |
| `⏎` | send | give the picked answer | name: write; card: read or answer; `more`: open | open | open |
| `esc` | its cards | its cards, or the columns | overview | nothing | the list |
| `tab` | fill in a name | write; in an ask, the next answer | write to what's lit | ask Travis | ask Travis about it |
| `b` | a letter | columns | columns | columns of all | the list |
| `home` / `end` | the line's; empty, as in the text | what it asks for / newest | the name / last row | first / last | nothing |
| `pgup/pgdn` | the right side | the right side | the right side; nothing under 64 columns | a page | nothing |
| `^c` | the run in this place | its run | its run; on the name, the chat's | nothing | its run |
| `space`, `o` | letters | its workflow, its run | the same | nothing | the same |
| `v` | a letter (`/details`) | steps | steps | nothing | details |

**Everywhere:** `^j/^k` next and previous project, `^o` what waits and back, `⇧tab` hide the prompt (in an ask, the answer before), `/`, `!`, `^q`.

### Each clash, and how it's settled

1. **`←/→` was the column on the board and the screen in the header.** On the two lists it's the screen. In the columns it's the column, and `esc` comes first.
2. **Typing wrote after `esc` in a chat, and letters are keys on a list.** A project opens with the keys in its prompt, so typing writes there. On its cards a letter is a key, and one that has no use does nothing. In Travis's tab typing always writes, as it has no list.
3. **An ask's keys worked while you moved around.** Beside the list they don't, or a key could answer an ask you only passed.
4. **`esc` put an ask off, and is now the way out.** On a card it goes to its cards, and the ask stays where it is. In Travis's tab it still makes the open one a line.
5. **`tab` on the board asked Travis about a card.** On the list it writes on the card, whose page is in view. In the columns it asks Travis, as now. The prompt says which.
6. **`home` was what a card asks for.** On the list it's the project's name, the way back to the chat.
7. **`^j/^k` went through Travis, projects and bots.** Now they go through projects only, in the overview's order and around the ends, and pass over quiet ones. From another tab the first press goes to the project you were in. You land in its prompt if you were writing, else on its list. A draft goes along.
8. **`↑` from the top went to the header.** On the lists and in the columns it stops there.
9. **`p` and `P` go.** `^j/^k` do that. `p` on the factory page stays.
10. **`tab` for a bot's memory, `↑/↓` through the sidebar, and the keys of Waiting and the quiet page go** with those places.
11. **`/` opened the chat.** From a project it opens in that project's prompt, and what comes of it is said there. From everywhere else it's Travis's tab.
12. **`!`** goes to Travis's tab, as now.
13. **`^o` is Zellij's own key.** A click on the count does the same, and so do `esc` and `←`.

- **`j/k`** stay as unlisted aliases on the lists, and `h/l` in the columns.
- **Commands:** `/projects` is new. `/board` opens the columns of the project you're in, else of all. `/chat` opens Travis's tab. `/asks` goes.
- **`projects`** opens on the overview the first time, then where you left it, with the keys on the list. A click on the tab while you're there goes to the overview.
- **Mouse:** a click on a card lights it, and a second one is `⏎`. A click on the name writes there. A card's number opens it in its project.
- **When the footer is too narrow,** `v steps`, `o open run`, `space` and `←/→ screens` go first, then
  `b columns`, then `tab write`. How to move, `⏎` and `^c stop` stay, and `esc` outlasts them all. With Forge
  off nothing can be stopped, so `^c stop` goes with the first ones.

**Agreed with designer as it was built** (card #148):

- **Drafts:** Travis's chat, each project and each card keep their own, and the pages that write to Travis share
  his. `^j/^k` carry what you're writing only between prompts that ask Travis, and only to one without a draft.
- **`⏎` on the overview** lights the project's name, with the keys in its prompt. With the keys on a list, `^j/^k`
  and the tab keep that project's lit card and stay on the list.
- **An ask in the project's own chat** is as one on a card: `⏎` on the name goes into it, `tab` writes from the
  list, `esc` leaves it open. While you write it takes no key.
- **The wheel over the list** moves the lit row while the list has the keys, and else only turns the list. The
  next `↑/↓` brings the lit row back.
- **A click on a card** gives the list the keys. The second one goes in only if the list had them already, and on
  an ask it never answers. One click is enough on the name, on `18 more` and on `↓ 21 more`.
- **Another bot's own chat** has the whole width, with its name on top. `esc` goes back to where it was opened,
  and the footer says where.
- **What didn't load stands where it's missing:** over what came by itself, or, once something had loaded, under
  the last message there when it was read again, with later ones below. On a card it takes the place of
  `loading what was said…` only if nothing of the card had loaded.
- **A message that isn't posted** is the draft again of the place it was for. If you're there the prompt's rule
  says why; else that place does, as `forge: ‹why›`. If another draft is there, that place says
  `forge: ‹why›. You wrote: ‹text›`, the text whole. A page that shows no messages then says on the prompt's
  rule `× not sent, it's in Travis's chat: ‹why›`. So does a project's list under 64 columns, which covers them:
  `it's in #shop`, or `it's on #83` on a card, until your next key on the list or
  until that place is on screen.
- **A card that can't be opened** says so in the chat you're in: `the boards are still loading; try again in a
  moment`, `can't open #97: the boards didn't load: ‹why›`, or, once every board is here, `there's no card #97`.
  Asked for from what waits, it opens that chat at its newest message, where the line stands.
- **An ask that's cut** is cut at the latest where a bot's words go on with a row of nothing but blanks, so no
  words behind them stand alone above the answers.

## 7. Travis as a tab: what waits, and the first launch

**Three waiting,** 80×24. This replaces r1 at this size:

```
   forge   ✹ Travis  projects  files  factory  settings    ◆ 3 waiting   acme
───────────━━━━━━━━─────────────────────────────────────────────────────────────
     csv-export is halfway: the endpoint works, and designer is on the
     button. #63 waits for #61.

     ◆ developer wants to run a command                               10:31
     $ cargo test --workspace --locked
     in       ~/code/shop
     reason   check the fix
     asked on #61 in csv-export · as you, on this Mac
       1  allow once
       2  allow for this run · recommended
       3  always allow `cargo test …` for developer, on this Mac
       4  always allow, and share with the team
          · proposes developer's bot.toml
       n  deny
       e  edit the command first
     ◆ designer asks which mock to build for #62                      10:20
     ◆ forge · 4 new tools of gmail                                   09:12

────────────────────────────────────────────────────────────────────────────────
   Answer above, or press esc to write to Travis
────────────────────────────────────────────────────────────────────────────────
   ↑/↓ pick   1–4 allow   n deny   tab next   esc later         ● Forge is on
```

**The first launch,** 80×24:

```
   forge   ✹ Travis  projects  files  factory  settings    ◆ 1 waiting   shop
───────────━━━━━━━━─────────────────────────────────────────────────────────────
   Travis leads the work. Tell him what you want, and he proposes the work
   and the bots for it.

     ◆ May Travis read your code?                                     14:01
     in       ~/git/shop
     He changes nothing by it. What he reads goes to Claude, as what any bot
     reads does.
       y  yes · the code of later projects too
       n  not now · he asks before he reads any









────────────────────────────────────────────────────────────────────────────────
   Answer above, or press esc to write to Travis
────────────────────────────────────────────────────────────────────────────────
   ↑/↓ pick   y yes   n not now   esc later                     ● Forge is on
```

- **`esc`** makes the ask a line and gives the prompt the keys. A second `esc` leaves the prompt: `←/→ screens   ↑/↓ scroll   tab what waits   ⏎ or type to write`.
- **`←/→`** change the screen past an open ask too, if you came by arrows.

### Corrections to `travis-first-screens.md`

- **Status,** add: "Since ADR 54 Travis is a tab and a project is one page. Where things stand and which keys go there is in project-page-screens.md."
- **Part 1** becomes: "**Travis is the first tab,** by his spark and his name. The spark turns while he works, but not for a roll call. His chat has the whole width, and no list stands beside it. His tab doesn't say what waits: the count does." Its drawings, rules and changed sentences go.
- **Parts 2, 2b, 4 and 6:** in every full drawing the list at the left goes and the header has the new tabs. The two drawings above replace "Three" and "Forge asks first". Fragments headed "right of the sidebar" start at column 4, and their text wraps at the page's width.
- **Part 2, "`@developer`":** stays. "Nothing stands over the messages" stays.
- **Part 2b, keys:** "From a card you opened with `o`, `esc` comes back to the item you left" becomes "From a card you opened with `o`, `^o` comes back to the item you left; `esc` goes to that card's list". "A second `esc` goes to the screens" stays.
- **Part 2b, "The same ask in two places":** "and `esc` puts it off there" becomes "and `esc` goes to its cards; it stays as it is". "`asks you` and `◆ #82` in the sidebar go" becomes "its `◆` in the list goes". The rule about an ask you put off in its own place goes.
- **Part 3, "After `y`":** "the new project is in the sidebar" becomes "is on the overview".
- **Part 5:** the header has the new tabs.
- **Part 7:** the row `instructions … more` goes. The instructions stand at the top of the project's chat as in the main picture: `muted`, two rows at most, then `… more`. The rest of the part stays.
- **Part 8** becomes: "See project-page-screens.md, part 5."

### Corrections to `project-screens.md`

- **Status,** add the same sentence as above.
- **Part 1:** a card's page stands at the right of its project's list. `esc board` becomes `esc its cards`, or `esc columns`. Section f becomes: "`⏎` in the columns opens the card on its project's page." In section e, the row that points up names `pgup` while the keys are on the list.
- **Part 2** goes: "The sidebar is gone. Its projects are the overview, its bots are on the factory page." Its rule for a cut list's last row stands in part 1 of the new document.
- **Part 3:** the drawings get the project's list at the left. Forge's lines gain `● #61 started · ✢ developer · 10:28`, and still one line a card. The line `◆ developer asks you on #83` goes, as the list has `◆`. Under 64 columns the project's name stands over the chat without its bots.
- **Part 5:** the row of boards, its rules and `p` go. The cards and columns stay. "What's picked is one thing in Forge" goes.
- **Parts 6 and 7:** what's drawn in Waiting stands in Travis's chat, as travis-first-screens.md part 2b has it.
- **Part 8** becomes: "See project-page-screens.md, part 3."

## 8. Sentences for the other documents

**DESIGN.md**

- **"The sidebar"** becomes: "**A project's list:** its name, which never scrolls, then its cards under their columns. The spark and the state's mark stand at the right edge. Too long for its place, a card gets one row, then backlog and done are cut and count their rest, then the blank rows go, then it scrolls and its last row counts what's out of view."
- **"The board's columns"** gets: "They're behind `b`, under the project's name or `all projects`."
- **"Header"** gets: "Where the tabs don't fit one column apart `forge` goes, then the lead's name is cut." Its sentence on the chat's sidebar and the board's row goes.
- **"Ask card"** gets: "Beside a list that has the keys it takes none: its answers' keys are muted and regular until `⏎` goes into the card."
- **"Under a page":** "from the board" becomes "from the columns".

**PRODUCT.md,** "What each screen is for":

- "**Travis** is where you ask and answer. **Projects** has each project as one page: its cards beside what's said. **Files, factory, settings** are views of the same work."

**Spec,** which is yours to change:

- **§17.2,** first line: "`Travis · projects · files · git · factory · settings`, the first by the lead's name". The points *chat* and *board* become one, *projects*, from ADR 54 and parts 1 to 5 here.
- **§17.3:** `esc` "steps one level out: from what's said to its cards, from there to all projects". In the table, "next / previous project" is `^j` / `^k`, and new are "cards in columns, and back: `b`" and "what waits, and back: `^o`".
- **§17.3, "What's attached":** `from board · #61` becomes `from projects · #61`, and from the overview `from projects`. forged must know both forms, or it won't read a stop as a stop.
- **§17.2, settings:** details are kept for `Travis` and `projects` in place of `chat` and `board`, and the sidebar's width is the list's.

**ADR 54, point 3:** "`projects` opens on all projects" gets ", or on the only one there is".

### Left out

- **`←/→` from the lists of files, factory and settings.** They'd be free there too, but those screens still have their header step. A card of its own if you miss it.
- **When a card was done,** and newest first across projects. forged doesn't send that time.
- **A third pane with all projects on a wide screen,** as the study said.
