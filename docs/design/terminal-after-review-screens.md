<!-- designer's report of run #422 on card #175, whole and word for word, saved by the operator. The final version replaces it. -->

@you The drawings are below and need your yes; nothing is built or committed. They cover all eight points, but **I couldn't read `ux.md`**: it's outside the folder I may read, and there's no copy in the repository. I worked from your list, the documents, the code and the screens the tests print. Part 9 settles the contradictions I found there, which may not be all of ux.md's part 2. If you copy that part onto this card, I'll check it against these drawings.

**Four choices to check**
1. **`b` and `esc` in the columns go back to what was lit before, and `⏎` goes to the card you found.** A look at the columns then never loses your place. The earlier drawing always went to the card.
2. **`i` opens the page about a project,** across the whole width.
3. **One `⏎` leads into an ask at every size,** and it never answers.
4. **`· new` goes away when you open the project on the iPhone only if the phone may tell Forge so.** That's a new call in the relay's spec, which is yours. Without it, only opening it on the Mac counts.

A script counted the width of every row. In the 164×44 drawings, `[16 blank rows]` stands for that many. They leave out what's the same on all of them: the header (drawn once, in part 1), the rules and the prompt's blank rows.

## 1. The columns, behind `b`

80×24:
```
   forge   ✹ Travis  projects  knowledge  factory  settings       ◆ 3 waiting
─────────────────────━━━━━━━━───────────────────────────────────────────────────
   csv-export
   ‹ ready 1                  in progress 2              review 0 ›
   starts a card's bot
   #63 Document the CSV     › #61 Export endpoint GET
       columns                    /orders.csv
    ✢  waits for #61           ✢  ◆ asks you
                              #62 Export button
                               ✺  ● working





────────────────────────────────────────────────────────────────────────────────
   about       An endpoint that gives a shop's orders as CSV, for the same
               filters as the list.
   then        #63 starts when #61 is done

────────────────────────────────────────────────────────────────────────────────
   Write to developer: it reads it when its run ends
────────────────────────────────────────────────────────────────────────────────
   ←/→ column   ↑/↓ card   ⏎ in list   tab write   ^c stop   esc back    ● on
```

60×20:
```
   ✹ Travis projects knowledge factory settings       ◆ 3
────────────━━━━━━━━────────────────────────────────────────
   csv-export
   ‹ ready 1           in progress 2       review 0 ›
   starts a card's
   bot
   #63 Document the  › #61 Export
       CSV columns         endpoint GE…
    ✢  waits for #…     ✢  ◆ asks you
                       #62 Export
                           button
                        ✺  ● working
────────────────────────────────────────────────────────────
   #61 Export endpoint GET /orders.csv
   about       An endpoint that gives a shop's orders as…
   then        #63 starts when #61 is done
────────────────────────────────────────────────────────────
   Write to developer: it reads it when its run ends
────────────────────────────────────────────────────────────
   ←/→ column   ↑/↓ card   ⏎ in list   esc back      ● on
```

164×44:
```
   forge   ✹ Travis  projects  knowledge  factory  settings                                                                                 ◆ 3 waiting ^o   acme
─────────────────────━━━━━━━━───────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────

   csv-export

   backlog 0                        ready 1                          in progress 2                    review 0                         done 1
                                    starts a card's bot

                                    #63 Document the CSV columns   › #61 Export endpoint GET                                           #58 Paginate GET /orders
                                     ✢  waits for #61                    /orders.csv                                                    ✢  developer
                                                                      ✢  ◆ asks you

                                                                     #62 Export button
                                                                      ✺  ● working
[16 blank rows]
────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────

   about       An endpoint that gives a shop's orders as CSV, for the same filters as the list.
   then        #63 starts when #61 is done
[4 blank rows]
   Write to developer: it reads it when its run ends · @ another bot

   ←/→ column   ↑/↓ card   ⏎ in list   tab write   ^c stop   esc back   v details   o open run                                      ● Forge is on · 1 bot working
```

- **In:** the lit card stays lit. From the project's name, the first column with a card is lit. With a file lit, `b` does nothing and isn't named. On the page of all projects there is no `b`.
- **Out:** `b` or `esc` goes back to what was lit. `⏎` lights the card in the list, with the keys on the list.
- **`tab`** writes on the lit card, in that card's own draft. `esc` from the prompt comes back to the columns.
- **`for` goes** from the rows below: the prompt names the bot. The card's title stands there only where its column cuts it.
- **`^j/^k`** go to the next project's list. **`/board`** opens the columns of the project you're in, else of the one you were in last, else of the main one.
- **At 60 columns** `tab` and `^c` work but aren't named.
- **No card:** the names and `0`, and the prompt says `Ask Travis for a card · @ another bot`. **Loading, failed and Forge off** stay as the list has them, under the project's name.

## 2. About a project, behind `i`

80×24:
```
   forge   ✹ Travis  projects  knowledge  factory  settings       ◆ 3 waiting
─────────────────────━━━━━━━━───────────────────────────────────────────────────
   csv-export
   in       ~/code/shop
   bots     ✹ Travis   ✢ developer   ✺ designer   ❋ qa

   instructions
   Customers can export their orders as CSV, so that their bookkeeping opens
   them without work by hand.
   Semicolons, not commas.

   routines
   check-the-export                              next mon 09:00
   0 9 * * 1 · starts qa

   used                                           tokens   runs
   today                                             84k      6
   this week                                        410k     31

   … 4 more lines · pgdn
────────────────────────────────────────────────────────────────────────────────
   Ask Travis about csv-export, or to change it · @ another bot
────────────────────────────────────────────────────────────────────────────────
   ↑/↓ scroll   tab ask   esc back   ←/→ screens                ● Forge is on
```

60×20:
```
   ✹ Travis projects knowledge factory settings       ◆ 3
────────────━━━━━━━━────────────────────────────────────────
   csv-export
   in       ~/code/shop
   bots     ✹ Travis   ✢ developer   ✺ designer   ❋ qa

   instructions
   Customers can export their orders as CSV, so that
   their bookkeeping opens them without work by hand.
   Semicolons, not commas.

   routines
   check-the-export                        next mon 09:00
   0 9 * * 1 · starts qa

   … 8 more lines · pgdn
────────────────────────────────────────────────────────────
   Ask Travis about csv-export, or to change it
────────────────────────────────────────────────────────────
   ↑/↓ scroll   tab ask   esc back          ● Forge is on
```

164×44:
```

   csv-export                                                                                        routines
   in       ~/code/shop                                                                              check-the-export                              next mon 09:00
   bots     ✹ Travis   ✢ developer   ✺ designer   ❋ qa                                               0 9 * * 1 · starts qa

   instructions                                                                                      used                                           tokens   runs
   Customers can export their orders as CSV, so that their bookkeeping opens them without work by    today                                             84k      6
   hand.                                                                                             this week                                        410k     31
   Semicolons, not commas.
                                                                                                     today by bot
                                                                                                     ✢ developer                                       61k      4
                                                                                                     ✺ designer                                        14k      1
                                                                                                     ❋ qa                                               9k      1
[23 blank rows]
   Ask Travis about csv-export, or to change it · @ another bot

   tab ask   ⇧tab hide   esc back   ←/→ screens   / commands   ! shell                                                              ● Forge is on · 1 bot working
```

- **`i`** works on the project's list, whatever is lit, and in the text beside it. `i` again or `esc` goes back to what was lit.
- **The footer names `i about`** when the project's name is lit, and beside a card only where every key fits.
- **Two sides from 110 columns:** the right one is 60 wide with 4 blank cells before it. Below that it's one text, and `routines` and `used` are at most 60 wide.
- **Styles:** the name and headings are `strong`. `in`, `bots`, a routine's second row and all numbers are `muted`. Without colour nothing is lost.
- **In the project's chat,** a click on `… more` opens this page instead of unfolding the text there.
- **The main project** has `· main: work that names no project is for it` after its name, `muted`.
- **`in`** can also say `no folder · its bots work without files`, or in the accent `! shop isn't linked on this Mac · forge folder link shop <path>`.
- **No instructions:** `none yet`, `muted`. **No routine, or nothing used:** that group isn't there. Loading and failed stay as in project-files-screens.md part 6.

## 3. A bot's question

80×24, after `⏎`:
```
   forge   ✹ Travis  projects  knowledge  factory  settings       ◆ 3 waiting
─────────────────────━━━━━━━━───────────────────────────────────────────────────
                              #61 Export endpoint GET /orders.csv
   csv-export                 in progress · ✢ developer · then #63 starts
                              … what it asks for is above · home
   backlog 0                    · 1 edit · 2 commands · 9 reads

   ready 1                      ◆ developer wants to run a command
   #63 Document the … ✢         $ cargo test --workspace --locked
                                in       ~/code/shop
   in progress 2                reason   check the fix
   #61 Export endpoi… ✢ ◆       as you, on this Mac
   #62 Export button  ✺ ●         1  allow once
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
   ↑/↓ pick   1–4 allow   n deny   e edit   tab write   esc its cards    ● on
```

60×20, one `⏎` from the list:
```
   ✹ Travis projects knowledge factory settings       ◆ 3
────────────━━━━━━━━────────────────────────────────────────
   #61 Export endpoint GET /orders.csv
     ◆ developer wants to run a command
     $ cargo test --workspace --locked
     in       ~/code/shop
     reason   check the fix
     as you, on this Mac
       1  allow once
       2  allow for this run · recommended
       3  always allow `cargo test …` for developer, on
          this Mac
       4  always allow, and share with the team
          · proposes developer's bot.toml
       n  deny
       e  edit the command first
────────────────────────────────────────────────────────────
   Write to developer: it reads it when its run ends
────────────────────────────────────────────────────────────
   ↑/↓ pick   tab write   esc its cards     ● Forge is on
```

164×44:
```

   csv-export                                     #61 Export endpoint GET /orders.csv
                                                  in progress · ✢ developer · then #63 starts
   backlog 0
                                                  ✹ Travis 10:02
   ready 1                                          An endpoint that gives a shop's orders as CSV, for the same filters as the list.
   #63 Document the CSV columns
    ✢  developer · waits for #61                  ✢ developer 10:28
                                                    The filters are the list's own, so only the writer is new.
   in progress 2                                    · 1 edit · 2 commands · 9 reads
   #61 Export endpoint GET /orders.csv
    ✢  developer · ◆ asks you                       ◆ developer wants to run a command

   #62 Export button
    ✺  designer · ● working                         $ cargo test --workspace --locked

   review 0                                         in       ~/code/shop
                                                    reason   check the fix
   done 1
   #58 Paginate GET /orders
    ✢  developer                                    as       you, on this Mac

                                                      1  allow once
                                                      2  allow for this run · recommended
                                                      3  always allow `cargo test …` for developer, on this Mac
                                                      4  always allow, and share with the team · proposes developer's bot.toml
                                                      n  deny
                                                      e  edit the command first
[8 blank rows]
   Write to developer: it reads it when its run ends · @ another bot

   ↑/↓ pick   1–4 allow   n deny   e edit   tab write   esc its cards   ⇧tab hide                                                   ● Forge is on · 1 bot working
```

In Travis's chat the page stays as drawn in project-page-screens.md part 7. Its footers at 80 and 60 are below; at 164, `o its card` comes before `esc later`:
```
   ↑/↓ pick   1–4 allow   n deny   e edit   tab next   esc later         ● on
```
```
   ↑/↓ pick   tab next   esc later          ● Forge is on
```

- **One `⏎` at every size.** Under 64 columns it opens the card with the ask holding the keys. No answer is picked yet, so a second `⏎` answers nothing, and the ask still takes no key for its first moment on screen.
- **`tab`** on a card or in a project writes there, and the ask takes no key while you write. With Travis it opens the next item, and `⇧tab` the one before. Elsewhere `⇧tab` hides the prompt.
- **In a narrow footer the answers go before `tab`,** because the ask shows each answer by its key.

## 4. `←/→`

They change the tab everywhere, except in five places where they have a job of their own:

| Where | `←/→` |
|---|---|
| The prompt | the cursor |
| An ask that has the keys | nothing |
| The columns | the column |
| A project file's text | its versions; nothing if there's only one |
| The list's width in Settings, while you change it | narrower, wider |

- **The `‹…›` goes.** The header looks the same wherever the keys are, and a tab opens with the keys on its list.
- **`↑` on a list's first row stays there.** `esc` on a tab's first list does nothing and isn't named. On a page that the factory opens, it still goes back.
- **In Travis's chat** `esc` leaves the prompt, and its label is `esc read`, not `esc screens`. The footer is then:
```
   ←/→ screens   ↑/↓ scroll   tab what waits   ⏎ or type to write        ● on
```
- **If you come to Travis by arrows,** the newest ask is open but takes no key until `⏎`. Its answers' keys are `muted`, and typing writes to him. `^o` and `tab` go straight into it.
```
   ←/→ screens   ⏎ answer   tab next   esc later                ● Forge is on
```

## 5. The projects page

80×24:
```
   forge   ✹ Travis  projects  knowledge  factory  settings       ◆ 3 waiting
─────────────────────━━━━━━━━───────────────────────────────────────────────────
   shop                                                          × #84 failed
   What belongs to no feature: small fixes, and the upkeep of the shop itsel…
   backlog 11 · ready 3 · in progress 4 · review 1         ✢ developer on #83

 › gift-cards · new
   A customer buys a card with an amount on it, and pays with it later.
   backlog 4                                                       no bot yet

   csv-export                                                      ◆ asks you
   Customers can export their orders as CSV, so that their bookkeeping opens…
   ready 1 · in progress 2 · done 1                        ✢ developer on #61

   refunds                                            × 2 failed · ◆ asks you
   A shop gives the money back for an order, whole or in part.
   backlog 1 · in progress 3                                      ❋ qa on #71

   ↓ 9 more   failed   asks you
   4 quiet
────────────────────────────────────────────────────────────────────────────────
   Ask Travis for something · @ another bot · / commands
────────────────────────────────────────────────────────────────────────────────
   ↑/↓ project   ⏎ open   tab ask   ←/→ screens                 ● Forge is on
```

60×20:
```
   ✹ Travis projects knowledge factory settings       ◆ 3
────────────━━━━━━━━────────────────────────────────────────
   shop                                      × #84 failed
   What belongs to no feature: small fixes, and the upke…
   backlog 11 · ready 3 · in progress 4 · review 1

 › gift-cards · new
   A customer buys a card with an amount on it, and pays…
   backlog 4                                   no bot yet

   csv-export                                  ◆ asks you
   Customers can export their orders as CSV, so that the…
   ready 1 · in progress 2 · done 1    ✢ developer on #61

   ↓ 10 more   failed   asks you
   4 quiet
────────────────────────────────────────────────────────────
   Ask Travis for something · @ another bot · / commands
────────────────────────────────────────────────────────────
   ↑/↓ project   ⏎ open   tab ask           ● Forge is on
```

164×44:
```

   shop                                                                                    × #84 failed
   What belongs to no feature: small fixes, and the upkeep of the shop itself.
   backlog 11 · ready 3 · in progress 4 · review 1                           ✢ developer on #83 · 14:06

 › gift-cards · new
   A customer buys a card with an amount on it, and pays with it later.
   backlog 4                                                                         no bot yet · 13:50

   csv-export                                                                                ◆ asks you
   Customers can export their orders as CSV, so that their bookkeeping opens them without work by hand.
   ready 1 · in progress 2 · done 1                      ✢ developer on #61 · ✺ designer on #62 · 10:41

   refunds                                                                      × 2 failed · ◆ asks you
   A shop gives the money back for an order, whole or in part.
   backlog 1 · in progress 3                                                       ❋ qa on #71 · dec 24

   4 quiet
[18 blank rows]
   Ask Travis for something · @ another bot · / commands

   ↑/↓ project   ⏎ open   tab ask   ⇧tab hide   ←/→ screens   ! shell                                                                               ● Forge is on
```

- **Failed** means a card that isn't done and whose newest run failed. It goes when a new run starts or the card is done.
- **Its style:** `×` and `failed` are `bad`. The number is a link: a click opens the card.
- **A name too long is cut;** what stands at its right never is. The last row says `failed` in `bad` and `asks you` in the accent if a project out of view has one.
- **`· new`:** the dot is `muted` and the word is `text`. It goes once you've opened the project. Projects from before the update, and a new factory's first one, count as opened.

## 6. A reached limit

It stands at the right of the footer on every page, in the accent, in place of `● Forge is on`. The longest form that fits is used:

| Form | Without a time |
|---|---|
| `! at Claude's limit until 14:05` | `! at Claude's limit` |
| `! at a limit until 14:05` | `! at a limit` |
| `! at a limit` | the same |

The project's list at 60 and 80, with a card that asks lit, and Travis's prompt at 80:
```
   ↑/↓ card   ⏎ answer   esc projects        ! at a limit
```
```
   ↑/↓ card   ⏎ answer   tab write   ^c stop   esc projects      ! at a limit
```
```
   ⏎ send   esc read   tab what waits         ! at Claude's limit until 14:05
```

At 164:
```
   ↑/↓ card   ⏎ answer   tab write   ^c stop   i about   b columns   esc projects   ←/→ screens   v details                       ! at Claude's limit until 14:05
```

- **The shortest form never goes;** keys give way first. On another day it's `until tomorrow 01:00` or `until tue 10:00`.
- **It comes** when one of Forge's own runs hits the limit. **It goes** when the time has passed or a later run gets through. A limit you reach outside Forge isn't known here until then.
- **Forge off** and another version of Forge come before it.
- **A run that waits for Claude has no mark,** like a card that waits for another card. Its words are `waits for Claude`, `muted`, wherever `asks you` stood. It isn't counted in `◆ N waiting`.
```
   now
       developer      #61 Export endpoint GET /orders.csv · waits for Claude
   factory
 ›     usage          412k of 2M tokens
```
- **Said once:** the factory's usage line loses `! at a limit` and keeps `! near a limit`. While the usage table shows its `! reached` row, the footer says `● Forge is on` as always.

## 7. Details and Settings

80×24:
```
   forge   ✹ Travis  projects  knowledge  factory  settings       ◆ 3 waiting
───────────────────────────────────────────────────━━━━━━━━─────────────────────

   This Mac
   How Forge looks and works on this Mac, kept for next time and never shared
   with your team.

 › details                     off
   colors                      on
   the mouse                   Forge takes it
   the prompt                  shown
   the list's width            26 columns, by the terminal's width

   Each step, run and step numbers, ids, paths and tokens, on every screen.
   v shows or hides them in any list, and /details in a chat.

   Secrets
   Values that commands need, such as an API key. Forge gives one only to the
   commands a bot.toml grants it, never to the bot; values stay on this Mac
   and are never shown.
────────────────────────────────────────────────────────────────────────────────
   Ask Travis for something · @ another bot
────────────────────────────────────────────────────────────────────────────────
   ↑/↓ setting   tab ask   ⏎ switch on   ←/→ screens            ● Forge is on
```

60×20:
```
   ✹ Travis projects knowledge factory settings       ◆ 3
───────────────────────────────────────━━━━━━━━─────────────
   This Mac
   How Forge looks and works on this Mac, kept for next
   time and never shared with your team.

 › details                     off
   colors                      on
   the mouse                   Forge takes it
   the prompt                  shown
   the list's width            hidden under 64 columns

   Each step, run and step numbers, ids, paths and
   tokens, on every screen.
   v shows or hides them in any list, and /details in a
   chat.
────────────────────────────────────────────────────────────
   Ask Travis for something · @ another bot
────────────────────────────────────────────────────────────
   ↑/↓ setting   tab ask   ⏎ switch on      ● Forge is on
```

164×44:
```

   This Mac
   How Forge looks and works on this Mac, kept for next time and never shared with your team.

 › details                     off
   colors                      on
   the mouse                   Forge takes it
   the prompt                  shown
   the list's width            46 columns, by the terminal's width

   Each step, run and step numbers, ids, paths and tokens, on every screen.
   v shows or hides them in any list, and /details in a chat.

   Secrets
   Values that commands need, such as an API key. Forge gives one only to the commands a bot.toml
   grants it, never to the bot; values stay on this Mac and are never shown.

   STRIPE_TEST_KEY             not set here

   MCP servers
   Tools from outside Forge that bots can call, listed in the factory's mcp/servers.toml. Some need
   connecting on this Mac first.

   github                      token · not connected · × failed
   files                       needs nothing

   In the factory's files
   The rest of the factory's settings, and the file that holds each. Edit them in the factory's folder;
   a change to permissions waits for your yes.

   the factory                 forge.toml · default model, budgets
   lead                        bots/lead/bot.toml · model, permissions
   developer                   bots/developer/bot.toml · model, permissions
[3 blank rows]
   Ask Travis for something · @ another bot

   ↑/↓ setting   tab ask   ⇧tab hide   ⏎ switch on   ←/→ screens   / commands   ! shell                                             ● Forge is on · 1 bot working
```

- **`v details`** is the only label, whether they're on or off. `v steps` goes, and so do the install form's own words for `v`.
- **The switch starts off.** The old values per screen are ignored.
- **The factory page** always shows its details, so `v` does nothing there. What an ask must show never depends on the switch.
- **Where the two lists went:** a routine is switched on the factory page. A project's folder, and which project is the main one, stand on its `i` page.

## 8. `#csv-export` alone in the prompt

The list over the prompt and its rows stay as they are. Once the whole name is there, the footer says what `⏎` does, at 80 and at 60:
```
   ↑/↓ select   tab fill in   ⏎ open the project   esc close    ● Forge is on
```
```
   ↑/↓ select   tab fill in   ⏎ open the project     ● on
```

At 164 it's the 80-column row, with Forge's state in full.

- It opens as `⏎` on the projects page does: the name lit, the keys in its prompt. What you typed is cleared.
- With half a name, or another row picked, `⏎` fills in as today. A name no project has is sent as a message, as a card's unknown number is.

## 9. Contradictions I found, and how each is settled

1. **`⏎` in the columns** opened the card's page, whose `esc` led back to the columns. Now it leads to the list, and `esc columns` goes.
2. **`tab ask` or `tab write`:** the label follows the prompt. It's `ask` where that begins with `Ask`, and `write` where it begins with `Write`.
3. **`tab` in an ask** was the next answer in one document and the next item in another. Point 3 of your list settles it.
4. **An ask took keys while you were only passing** in Travis's chat, but not beside a project's list. Now it doesn't in either.
5. **`esc screens`** named a place that no longer exists. It's `esc read` in a chat and nothing on a list.
6. **`waits for Claude` stood after `◆`,** the mark for what asks you, though it wasn't in the header's count.
7. **The header at 60 columns:** project-page-screens.md has `◆ 3 waiting`. With `knowledge` only `◆ 3` fits, as project-files-screens.md has it.
8. **`v`** was `steps`, `details` or the install form's words. It's `details`.
9. **`e edit command`** becomes `e edit`, so that `tab write` fits at 80 columns.

## 10. What each earlier drawing loses

| Document | What goes |
|---|---|
| **project-page-screens.md** | In part 5, `all projects`, `esc columns`, "on the card you're at now", the `for` row and `Ask Travis about #61`. `b columns` on the overview. In part 6, the `←/→`, `tab`, `b` and `⏎` rows of the key table, clashes 1 and 5, and `/board` "else of all". `v steps` everywhere. "`←/→` from the lists of files, factory and settings" under Left out |
| **project-files-screens.md** | The row `routines and use` in every drawing, its rules for `end` and `↓ more`, and part 4 as a place: its groups move to the `i` page. `b columns` in the footers with a file lit |
| **travis-first-screens.md** | In part 2b, `esc screens, projects` and "A second `esc` goes to the screens"; "Coming to the chat opens the newest" gets "and by arrows it takes no key until `⏎`". Part 7's unfolded instructions. All of part 8 |
| **usage-limits-screens.md** | `◆` before `waits for Claude`, `· ! at a limit` in the list's line, `esc screens`, and "Header and footer" under Left out |

## 11. Text for the other documents

**DESIGN.md**
- **The board's columns:** "With every project's cards on it, a card's last row is its project's name, muted." goes. Add: "They're behind `b`, for one project."
- **Footer:** add "At a reached limit it says so in place of `● Forge is on`, in the accent, and the shortest form, `! at a limit`, never goes."
- **Your limits:** "the factory list's usage line then ends in `! near a limit` or `! at a limit`" becomes "the factory list's usage line then ends in `! near a limit`; a reached one is in the footer".
- **Ask card:** add "`⏎` goes into it once, at every size. In it `tab` writes, or with the lead opens the next item."
- **New, "About a project":** "Behind `i`, across the whole width: its folder and bots, its instructions whole, its routines and what it used. From 110 columns the last two stand at the right."

**PRODUCT.md:** Projects' "Each is one page: its cards beside what's said." gets "`b` shows the cards in columns, and `i` what the project is told, who's in it and what it used."

**Yours to change**
- **Spec §17.1:** details are "remembered per screen". One switch now.
- **Spec §17.2:** the board's `all` and `p`; the lists of projects and routines in Settings.
- **Spec §17.3:** the navigating state, `‹board›`, `↑` out of a list, and `i`.
- **ADR 27:** the switch per screen.
- **ADR 54, point 4:** "and on the list of projects every project's" goes.

## What the build needs
From developer's answer, by reading the code:
- **The limit's time** needs a new event from forged. After a restart forged knows nothing of it unless it's stored.
- **Failed cards** need a new field in the list of projects.
- **Tokens per project** need a new query.
- **Work that names no project** counts for the main one, so its tokens include that.

I left developer the rules it must not miss, and commented on #149, which would still have built the columns of all projects.

**Left out:** a key from the projects page to the failed card, because the click and `#84` in the prompt do it. Which limit was reached isn't in the footer either: forged drops that today, and the usage page shows it.
