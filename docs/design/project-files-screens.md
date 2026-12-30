# A project's files, its routines and use, and the `knowledge` tab: the screens

Drawn by designer for card #164, accepted by Onur on 2026-12-25 with ADR 55.
[terminal-after-review-screens.md](terminal-after-review-screens.md) (2026-12-26) holds where it says something
else: a project's files are built as drawn there (card #171), with part 6's states here where they still have a
place, and no older versions on the screen. A project's routines and use are two rows of `about` there, and
the line under a bot's message is built as part 3 ends (both card #172). The `knowledge` tab is built as part 5 says (card #170).
The widths of the
lists, texts and footers were counted by a script and the full screens put together by hand, so the build
prints them in a test.

What isn't named here stays as in `project-page-screens.md`.

Changed on 2026-12-30 by [ADR 63](../../forge/knowledge/adr/0063-only-a-runs-steps-fold.md): `v` does nothing on
these pages. A file shows its card and the short warning, always, and a document its path and `not committed`.

## 1. A project with files, one lit

80×24. The file is from outside:

```
   forge   ✹ Travis  projects  knowledge  factory  settings       ◆ 3 waiting
─────────────────────━━━━━━━━───────────────────────────────────────────────────
   backlinks                  websites.md
   backlog 2                  researcher · today · 5 older versions
   #117 Trade fairs…  ✽       ! Written after its run read untrusted content
   #118 Suppliers wi… ✽
   ready 1                    Websites that could link to us
   #116 Write to the… ✎       ──────────────────────────────
   in progress 1
   #115 Who links to… ✽ ●     Nine sites, the likeliest first. Checked on
   review 0                   December 25.
   done 1
   #112 Find the fir… ✽       Site               Why it fits          Asked
   files 4                    ─────────────────  ───────────────────  ──────
 › ! websites.md              tills.example      reviews tills        no
   plan.md                    cafes.example      lists café tools     no
   contacted.csv              newshop.example    guide to a new shop  dec 23
   mail-texts.md              markets.example    what a stall needs   no
   routines and use           receipts.example   compares printers    no
                              … 8 more lines · pgdn
────────────────────────────────────────────────────────────────────────────────
   Ask Travis about this file · @ another bot
────────────────────────────────────────────────────────────────────────────────
   ↑/↓ file   ⏎ read   tab ask   b columns   esc projects       ● Forge is on
```

164×44:

```
   forge   ✹ Travis  projects  knowledge  factory  settings                                                                                 ◆ 3 waiting ^o   acme
─────────────────────━━━━━━━━───────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────

   backlinks                                      websites.md
                                                  5 older versions
   backlog 2                                      ! Written after its run read untrusted content
   #117 Trade fairs and who shows there
    ✽  researcher                                 Websites that could link to us
                                                  ──────────────────────────────
   #118 Suppliers with a page for partners
    ✽  researcher                                 Nine sites, the likeliest first. Checked on December 25.

   ready 1                                        Site               Why it fits          Asked
   #116 Write to the first ten                    ─────────────────  ───────────────────  ──────
    ✎  writer · waits for #115                    tills.example      reviews tills        no
                                                  cafes.example      lists café tools     no
   in progress 1                                  newshop.example    guide to a new shop  dec 23
   #115 Who links to others already               markets.example    what a stall needs   no
    ✽  researcher · ● working                     receipts.example   compares printers    no
                                                  bakers.example     a trade paper        dec 23
   review 0                                       popup.example      guide to pop-ups     no
                                                  florists.example   a trade paper        no
   done 1                                         smallshop.example  lists till software  no
   #112 Find the first websites
    ✽  researcher                                 Left out

   files 4                                        • `deals.example` sells its links.
 › ! websites.md         researcher · today
   plan.md                   writer · today
   contacted.csv         writer · yesterday
   mail-texts.md            writer · dec 22

   routines and use





────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────

   Ask Travis about this file · @ another bot

────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────
   ↑/↓ file   ⏎ read   tab ask   b columns   esc projects   ←/→ screens   v details                                                 ● Forge is on · 1 bot working
```

60×20, the list, then the file after `⏎`:

```
   ✹ Travis projects knowledge factory settings       ◆ 3
────────────━━━━━━━━────────────────────────────────────────
   backlinks
   backlog 2
   #117 Trade fairs and who shows there               ✽
   #118 Suppliers with a page for partners            ✽
   ready 1
   #116 Write to the first ten                        ✎
   in progress 1
   #115 Who links to others already                   ✽ ●
   review 0
   done 1
   #112 Find the first websites                       ✽
   files 4
 › ! websites.md                     researcher · today
   ↓ 3 files
────────────────────────────────────────────────────────────
   Ask Travis about this file · @ another bot
────────────────────────────────────────────────────────────
   ↑/↓ file   ⏎ read   tab ask   esc projects        ● on
```

```
   websites.md
   researcher · today · 5 older versions
   ! Written after its run read untrusted content

   Websites that could link to us
   ──────────────────────────────

   Nine sites, the likeliest first. Checked on December
   25.

   Site               Why it fits          Asked
   ─────────────────  ───────────────────  ──────
   tills.example      reviews tills        no
   … 12 more lines · pgdn
────────────────────────────────────────────────────────────
   Ask Travis about this file · @ another bot
────────────────────────────────────────────────────────────
   ↑/↓ scroll   ←/→ versions   esc its cards         ● on
```

**The list**

- **Files stand after the last column,** so the cards stay first. `files` and its count look like a column's heading: `strong`, then `muted`.
- **Order:** last written first. What's lit is held by the file, not by its row.
- **A row:** the name in `text`. In a list of 40 cells or wider, `muted` at the right edge, who wrote it and the day (`today`, `yesterday`, `dec 22`). No spark.
- **Marked:** `! ` in the accent before the name, as in a bot's memory.
- **Too long:** files are cut together with backlog and done, to 3, or 5 from 30 rows. `⏎` on `9 more` opens the rest.
- **The last row** still counts cards, and adds the files while there's room: `↓ 21 more · 4 files`. The files go before `asks you` does. If only files are out of view it's `↓ 3 files`, and if only `routines and use` is, `↓ more`.
- **`end`** goes to `routines and use`, and `↑` from there to the files.

**The file**

- **On top:** its name in `strong`, one `muted` row of facts, the mark's row in the accent, one blank row, then the text. The facts leave out what its row in the list shows whole.
- **The mark's row** wraps under its first word and is never cut or folded. With `v` it goes on: `; a run that reads it counts as having read it too`.
- **The text:** `.md` as Markdown, at most 100 cells wide. All else as written, wrapped and never cut.
- **`v`** shows the source, and adds the run and the version to the facts: `run #412 · version 9`.
- **`⏎`** gives the text the keys and never changes anything. `↑/↓`, `pgup/pgdn`, `home` and `end` scroll it.
- **The prompt** writes in the project's chat. The message's last line is `from projects · file 7`, never the name, which is a bot's word. The prompt's rule shows no number, as the title stands on the page.
- **`^c`** does nothing here.

## 2. An older version

`←` in the text goes one back, `→` one forward. 80×24, between the rules:

```
   backlinks                  websites.md
   backlog 2                  an older version · researcher · dec 22
   #117 Trade fairs…  ✽       2 older · 3 newer
   #118 Suppliers wi… ✽
   ready 1                    Websites that could link to us
   #116 Write to the… ✎       ──────────────────────────────
   in progress 1
   #115 Who links to… ✽ ●     Five sites, the likeliest first. Checked on
   review 0                   December 22.
   done 1
   #112 Find the fir… ✽       Site              Why it fits          Asked
   files 4                    ────────────────  ───────────────────  ─────
   ! websites.md              tills.example     reviews tills        no
   plan.md                    cafes.example     lists café tools     no
   contacted.csv              newshop.example   guide to a new shop  no
   mail-texts.md              markets.example   what a stall needs   no
   routines and use           receipts.example  compares printers    no

────────────────────────────────────────────────────────────────────────────────
   Ask Travis to put this version back · @ another bot
────────────────────────────────────────────────────────────────────────────────
   ↑/↓ scroll   ←/→ versions   tab ask   esc its cards          ● Forge is on
```

60×20:

```
   websites.md
   an older version · researcher · dec 22
   2 older · 3 newer

   Websites that could link to us
   ──────────────────────────────

   Five sites, the likeliest first. Checked on December
   22.

   Site              Why it fits          Asked
   ────────────────  ───────────────────  ─────
   tills.example     reviews tills        no
   … 4 more lines · pgdn
```

At 164 the right side has the same rows from column 50, one blank row down, with the sentence on one line.

- **`an older version`** is `strong`, so it shows without colour too. The rest of both rows is `muted`.
- **Each version has its own mark.** This one was written before anything was read from outside. The list's `!` is about the newest one.
- **No key puts one back.** You ask, and Travis does it. The message ends in `from projects · file 7 version 3`.
- **`esc`,** or another row, brings the newest version back. The footer names `←/→` only if there's an older version.

## 3. No files yet

80×24, between the rules. There's no `files` heading, so the page is as it is today but for its last row:

```

 › backlinks                  Find websites that could link to the shop, and
                              write to the ones that fit.
   backlog 0
                              ✹ Travis 09:12
   ready 1                      researcher looks for them on #112. writer
   #113 Write to the… ✎         writes to the first ten once it is done.
                                · 2 steps
   in progress 1
   #112 Find the fir… ✽ ●       ● #112 started · ✽ researcher · 09:13

   review 0

   done 0

   routines and use


```

- **`routines and use`** isn't there either until the project has a routine or a run.
- At 164 and 60 it's the same: the two drawings in part 1 without `files` and its rows.

**When a bot writes a file,** the line under its message says so:

```
   ✽ researcher 14:06
     Nine sites fit, the likeliest first. #116 can start.
     · wrote websites.md · 12 reads
```

- The name is underlined in the accent, and a click opens the file. The rest of the line opens the steps, as now.
- Two or more files: `wrote 2 files`, and a click lights the newest.
- Where it doesn't fit: `· wrote websites.md · 12 steps`, then `· 13 steps`.
- A write that was refused counts as `failed`. An opened step has the verb `write` and the name.

Designer decided the rest on 2026-12-26, as card #172 was built:

- `! ` stands before the name of a marked file, in the accent and not underlined: `· wrote ! websites.md`. Not before `2 files`, nor in an opened step, which is one write and not the file as it is now.
- A file that's removed is `muted` and not underlined, and a click there opens the steps. `2 files` opens the last written one that's still there.
- One the bot named by a number that's gone is `project file 12`.
- A refused write is no `edit`: `· 12 reads · 1 other step · 1 failed`.
- In the lead's chat and a bot's the files are the main project's.

## 4. Routines and use

80×24, between the rules:

```
   backlinks                  routines
   backlog 2                  find-websites                    next mon 09:00
   #117 Trade fairs…  ✽       0 9 * * 1 · starts researcher
   #118 Suppliers wi… ✽
   ready 1                    chase-replies                 off after failing
   #116 Write to the… ✎       0 8 * * 1-5 · starts writer
   in progress 1
   #115 Who links to… ✽ ●     used                              tokens   runs
   review 0                   today                                84k      6
   done 1                     this week                           410k     31
   #112 Find the fir… ✽
   files 4                    today by bot
   ! websites.md              ✽ researcher                         61k      4
   plan.md                    ✎ writer                             23k      2
   contacted.csv
   mail-texts.md
 › routines and use

────────────────────────────────────────────────────────────────────────────────
   Ask Travis for something · @ another bot · / commands
────────────────────────────────────────────────────────────────────────────────
   ↑/↓ card   ⏎ read   tab ask   b columns   esc projects       ● Forge is on
```

60×20, after `⏎`:

```
   routines
   find-websites                           next mon 09:00
   0 9 * * 1 · starts researcher

   chase-replies                        off after failing
   0 8 * * 1-5 · starts writer

   used                                     tokens   runs
   today                                       84k      6
   this week                                  410k     31

   today by bot
   ✽ researcher                                61k      4
   ✎ writer                                    23k      2
────────────────────────────────────────────────────────────
   Ask Travis for something · @ another bot · / commands
────────────────────────────────────────────────────────────
   tab ask   esc its cards                  ● Forge is on
```

At 164 the right side starts at column 50 and is at most 60 cells wide, so a number stays near its name:

```
routines
find-websites                                 next mon 09:00
0 9 * * 1 · starts researcher

chase-replies                              off after failing
0 8 * * 1-5 · starts writer

used                                           tokens   runs
today                                             84k      6
this week                                        410k     31

today by bot
✽ researcher                                      61k      4
✎ writer                                          23k      2
```

- **Styles:** `routines`, `used` and `today by bot` are `strong`. A routine's second row and all numbers are `muted`. How a routine is has the factory page's words and colours, so `off after failing` is `bad`.
- **What starts one** is in forged's own words, as on the factory page.
- **A group with nothing in it isn't there.** Why none starts (paused, another Mac's) stands on top, in the factory page's sentence.
- **A routine that names no project** stands under the main one.
- **No share of the day's budget:** that's the factory's.
- **It only shows.** Switching a routine stays on the factory page.

## 5. The `knowledge` tab

Built by card #170, and corrected here to what designer and developer agreed on its prints. To print it in all
its states: `cargo test -p forge --locked --bin forge the_knowledge_tab_as_drawn -- --nocapture --test-threads 1`.

80×24:

```
   ✹ Travis  projects  knowledge  factory  settings     ◆ 3 waiting ^o   acme
───────────────────────━━━━━━━━━────────────────────────────────────────────────
   Documents
 › Glossary                                         domain-expert · yesterday
   Product                                                      Onur · dec 21
   Design                                                  developer · dec 23

   Decisions
   1. Orders keep the price they were sold at                    Onur · dec 3
   2. SQLite on each till                                        Onur · dec 4
   ↓ 10 more
────────────────────────────────────────────────────────────────────────────────
   Glossary

   The words of the shop, and what each one means.

   Term      Meaning
   ────────  ────────────────────────────────────────────────────────────────
   Order     What one customer buys at once, paid or not.
   … 10 more lines · pgdn
────────────────────────────────────────────────────────────────────────────────
   Ask Travis · @ another bot
────────────────────────────────────────────────────────────────────────────────
   ↑/↓ documents   tab ask   space pin   pgup/pgdn read   t by folder    ● on
```

60×20:

```
   ✹ Travis projects knowledge factory settings    ◆ 3 ^o
─────────────────────━━━━━━━━━──────────────────────────────
   Documents
 › Glossary                     domain-expert · yesterday
   Product                                  Onur · dec 21
   Design                              developer · dec 23

   Decisions
   ↓ 12 more
────────────────────────────────────────────────────────────
   Glossary

   The words of the shop, and what each one means.

   Term      Meaning
   … 17 more lines · pgdn
────────────────────────────────────────────────────────────
   Ask Travis · @ another bot
────────────────────────────────────────────────────────────
   ↑/↓ documents   tab ask   space pin               ● on
```

164×44, the header and the page. Blank rows, the prompt and the footer follow as in part 1:

```
   ✹ Travis  projects  knowledge  factory  settings                                                                                         ◆ 3 waiting ^o   acme
───────────────────────━━━━━━━━━────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────

   Documents                                                        Glossary
 › Glossary                         domain-expert · yesterday
   Product                                      Onur · dec 21       The words of the shop, and what each one means.
   Design                                  developer · dec 23
                                                                    Term      Meaning
   Decisions                                                        ────────  ─────────────────────────────────────────────────────────────────────
   1. Orders keep the price they were sold at    Onur · dec 3       Order     What one customer buys at once, paid or not.
   2. SQLite on each till                        Onur · dec 4       Refund    Money given back for an order, whole or in part. An order of its own.
   3. A till works without the network           Onur · dec 5       Till      A device that takes orders in a shop. It has a name and one shop.
   4. Receipts are numbered per till             Onur · dec 6       Pairing   Making a phone or a printer known to a till, once.
   5. Refunds are orders of their own            Onur · dec 7       Shift     The time between opening a till and counting its cash.
   6. Tax rates are kept by date                 Onur · dec 8       Customer  Somebody whose name is on an order. An order needs none.
   7. One login for each person                  Onur · dec 9
   8. CSV files use semicolons                  Onur · dec 10
   9. Pairing needs both screens                Onur · dec 11
   10. A shop has one currency                  Onur · dec 12

   Specs
   CSV export                              Travis · yesterday
   Pairing a phone                            Travis · dec 20
```

- **Stays:** the list, the keys, the pins, the text beside the list from 110 columns and under it below that.
- **Groups:** `Pinned`, `Documents`, `Decisions`, `Specs`. `Knowledge` would say the tab's name twice. `Made by runs` and `Brought in` go: no run and no screen puts anything there today, and later that's a project's.
- **A document's kind** stands over its text only while it's pinned, since else its group says it.
- **Product and design** are `PRODUCT.md` and `DESIGN.md` at the top of the main project's folder, by exactly these names. They're always called `Product` and `Design`, after the glossary.
- **What a line can't hold** it leaves out by whole facts, and then the head over the text says them all. With details on the head has the path too, and what isn't committed says `not committed`.
- **`pgdn` and `pgup`** go by what shows, and keep one row of it.
- **By folder** (`t`) the factory's folders come first and the project's own last, its two documents by their files' names.
- **Empty:** `The factory's glossary, its decisions and its specs show here once it has some.`, as now. Under 110 columns no second rule stands under it.
- **The header:** `knowledge` is 4 cells longer than `files`. At 60 the word `waiting` goes for it. That's the header's existing order. This tab names the factory without a project, since it's about all of them.

## 6. Other states

| State | What it shows |
|---|---|
| Files loading | `files`, and `loading…` under it, `muted`, only if it takes longer than 200 ms |
| Files can't be listed | `files`, and `× can't read the files: ‹why›` in `bad`, wrapped. The cards stay |
| A text loading | title and facts, then `loading…` |
| A text can't be read | title and facts, then `× can't read it: ‹why›` in `bad` |
| Routines or use can't be read | `× can't be read: ‹why›` under its own heading. The other part stays |
| An empty file | `Nothing in it.`, `muted` |
| The lit file is removed | the next row is lit, and the prompt's rule says `that file was removed · its versions stay 30 days` |
| A new version while you read | the text stays, and the facts say `a newer version · →` |
| Forge off | what had loaded stays. The footer says the rest |

**Without colour:** the lit row is reversed, `! ` and `×` are characters, headings and `an older version` are bold, and the list's edge is a line.

**A picture or file you sent,** once that's built: a row `picture dec 24 09:10`, or the file's own name, and `you` as who. At the right a picture says `You sent this on #115. The terminal doesn't show pictures.`

# Words and documents to change with the build

**Glossary,** as domain-expert would accept it. Until it's built it stands under "Words that change with projects":

| Term | Meaning |
|---|---|
| Knowledge | What all projects share, on the `knowledge` tab: the glossary, the decisions, the specs, and the product and design documents. In Git. A bot changes the first three only by a proposal you accept; the last two change with a card's work. A bot's runs are given the glossary, decisions and specs only if its config lists them. |
| Project file | A text a project's bots write and read without asking, such as `websites.md`, or a picture or file you sent there. It belongs to that project alone and is kept on your Mac, outside Git, with its older versions. Not a file in the project's folder, which is code. "File" alone only in the project's own list of them. |
| Version (of a project file) | One state of a project file, numbered from 1, with who wrote it: a run, or you. Putting an older one back makes a new one. |

- "File (artifact)" goes. "Page prompt" says Knowledge for Files. "Tainted run" gets "a project file" among what such a run may have written.

**DESIGN.md**

- **"Files"** becomes: "**Knowledge** names only the groups that hold something. A document's head is its title, and its kind while it's pinned."
- **"A project's list"** gets: "After the last column stand its files, last written first, once there are any, then `routines and use`. Files are cut with backlog and done."
- **"Tool call"** gets: "A project file a run wrote is named in the folded line, and a click on the name opens it."

**PRODUCT.md:** "**Board, files, factory, settings**" becomes "**Board, knowledge, factory, settings**". Projects gets "Each is one page: its cards beside what's said, then its files, its routines and what it used."

**Spec,** which is yours: §3 (Knowledge), §5.1 (designer's mocks are project files), §6.2 ("the files in the project's folder"), §8.1, §10.2, §14.2, §15.1 (the exception), §15.2, §16.1 and §17.2.

**Left out**

- **Folders:** a name is enough for 200 files.
- **What changed between two versions,** and opening a file in your own app: cards of their own if you miss them.
- **The iPhone:** ios-designer's, once the relay's spec allows it.

**After your yes** I'd make four cards, in this order: the store and tools; the wire, the list and reading; the chat's line with routines and use; the `knowledge` tab. The tab needs none of the others, so it could go first.
