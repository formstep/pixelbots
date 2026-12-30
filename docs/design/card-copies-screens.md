# The screens for a card's own copy

Status: designer's sketch for card #122 (2026-12-25). Parts 1 to 4 and 6 are built (card #124), but for the
lines in a project's chat, which has none of Forge's lines yet, and a pull request's number, as Forge
opens none yet. Part 5 isn't. What was silent, and agreed with designer as it was built, is in
[the last part](#agreed-as-it-was-built). It draws what [card-copies.md](card-copies.md) decides and adds to
parts 1, 2, 3, 5 and 6 of [project-screens.md](project-screens.md). What isn't named here stays as drawn there.
The sentences for the spec and DESIGN.md of the built parts are in them, and wait for Onur's word.
Since card #239 a card's line no longer says `without what Git ignores`, and names what was brought along
as `with .env`; what a card asks for is drawn as `DESIGN.md` says under "A card's page".

The drawings are made by hand. Where 120×40 isn't drawn, it has the same rows with the blank ones DESIGN.md
gives a tall terminal, and what wraps at 80 stands in one row.

## 1. Where a card's work is

One line, under the card's facts. It says another thing at each moment.

### a. Before it starts

What the bot won't have. 80×24:

```
   forge   chat  board  files  factory  settings     ◆ 0 waiting   csv-export
─────────────────━━━━━──────────────────────────────────────────────────────────
   #84 Export button on the orders page
   backlog · ✢ developer · waits for #83
   gets a copy of main · without 2 files you changed, and what Git ignores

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

### b. At work

Its branch, how much so far, and what of yours it lacks:

```
   forge   chat  board  files  factory  settings     ◆ 0 waiting   csv-export
─────────────────━━━━━──────────────────────────────────────────────────────────
   #83 Semicolons, not commas
   in progress · ✢ developer · then #84 starts
   forge/card-83 · 3 files +42 -5 so far · without 2 files you changed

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

### c. Finished

How to try it, and what you'll miss there. The ask under it has the changes, so this line doesn't. The whole
screen is in part 2.

```
   #80 Export endpoint GET /orders.csv
   in progress · ✢ developer · then #83 starts
   forge/card-80 · `cd "$(forge card folder 80)"` · without what Git ignores
```

### d. In

```
   forge   chat  board  files  factory  settings     ◆ 0 waiting   csv-export
─────────────────━━━━━──────────────────────────────────────────────────────────
   #80 Export endpoint GET /orders.csv
   done · ✢ developer
   merged into main as 3f6f845 · 3 files +156 -5
   … what it asks for is above · home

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
     ✓ done 14:12 · `cargo test` passed · your files in ~/git/shop have it
────────────────────────────────────────────────────────────────────────────────
   Leave a note: it starts nobody · @ a bot to ask it
────────────────────────────────────────────────────────────────────────────────
   tab write   v steps   esc board   o open run   / commands    ● Forge is on
```

120×40. The rows left out are blank to the prompt:

```
   forge   chat  board  files  factory  settings                                      ◆ 0 waiting   acme / csv-export
─────────────────━━━━━──────────────────────────────────────────────────────────────────────────────────────────────────

   #80 Export endpoint GET /orders.csv
   done · ✢ developer
   merged into main as 3f6f845 · 3 files +156 -5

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
     ✓ done 14:12 · `cargo test` passed · your files in ~/git/shop have it
```

### e. In your checkout

The line is the same from its start to its end, and goes once the card is done:

```
   #61 Retry a payment
   in progress · ✢ developer
   works in ~/git/shop, your checkout: it uses Git LFS
```

| Why there's no copy | After the colon |
|---|---|
| Git LFS, or submodules | `it uses Git LFS`, `it uses submodules` |
| Not the top of a repository | `it isn't the top of a Git repository` |
| No commit yet | `it has no commit yet` |
| You switched copies off | `copies are off for shop` |

### The rules

- **Place:** right under the facts, in the part that doesn't scroll. It starts a row of its own, is `muted`,
  and wraps between facts as the facts do. Nothing in it is ever cut.
- **What it says, by moment:**

| The card | Its line |
|---|---|
| Hasn't begun | `gets a copy of main · without 2 files you changed, and what Git ignores` |
| At work, or its bot could work on | `forge/card-83 · 3 files +42 -5 so far · without 2 files you changed` |
| Asks "done?" or "try again?" | ``forge/card-80 · `cd "$(forge card folder 80)"` · without what Git ignores`` |
| Comes in | `forge/card-80 · 3 files +156 -5` |
| Is in | `merged into main as 3f6f845 · 3 files +156 -5` |
| Lay still for 7 days | `forge/card-80 · 3 files +156 -5 · its copy is made again when work goes on` |
| Ends as a pull request | `forge/card-80 · 3 files +156 -5 · done when pull request #112 is merged` |

- **`main`** is the branch your checkout is on, or was on when the copy was made.
- **Files you changed** are counted as they were when the copy was made. With none, only `without what Git
  ignores` stands before the start, and nothing at work.
- **Files a folder brings along** (`--bring .env`) make it `without what Git ignores but .env`. All its names
  are there.
- **How much** counts from where the branch left main, uncommitted files too. It's read when the page opens,
  every few seconds while a bot works and the page is open, and when a run ends. `nothing changed yet`
  stands for none. Until it's known it's left out. If it can't be read: `what changed can't be read`.
- **The copy's folder** has no row on the card. `forge card show 80` says it, and `forge card folder 80`
  prints it alone.
- **To see the changes** there's no key: `!git diff main...forge/card-80` shows them, from any screen.
- **A project without a folder** has no such line.
- **60×20:** the same line on two rows, or on three while it asks.

### What the build does, and which sentences change

The card's facts get a second part, from the copy's state. `forge card folder 80` is new and prints the
path alone. If there's no copy, it says why and exits with an error.

**DESIGN.md**
- **Components, "A card's page":** after "its title and one line of facts stay at the top" add ", and under
  them, in a row of its own, where its work is: what its copy won't have, then its branch and how much
  changed, then how to try it, then the commit it came in as".

**Spec**
- **§17.2, board:** add "An open card says where its work is, in one line that follows the work, and why if
  that's your checkout."

## 2. "#80 is finished: done?"

**On the card,** 80×24:

```
   forge   chat  board  files  factory  settings     ◆ 1 waiting   csv-export
─────────────────━━━━━──────────────────────────────────────────────────────────
   #80 Export endpoint GET /orders.csv
   in progress · ✢ developer · then #83 starts
   forge/card-80 · `cd "$(forge card folder 80)"` · without what Git ignores
   … what it asks for is above · home

   ✢ developer 13:34
   │ Dates follow the shop's country now, and so do decimal commas. The tests
   │ cover four countries. `cargo test -p export` passes.
     · 2 earlier messages · 2 edits · 2 commands · 8 reads

     ◆ #80 is finished: done?
     changed  crates/export/src/csv.rs  +84 -3
              crates/export/src/date.rs  +31 -0
              crates/export/tests/csv.rs  +41 -2
       y  done · brings it into main if `cargo test` passes
          your files in ~/git/shop change with it
          then starts developer on #83
       n  not done · say what's missing, and developer works on
────────────────────────────────────────────────────────────────────────────────
   Write to developer, and it works on · @ another bot
────────────────────────────────────────────────────────────────────────────────
   ↑/↓ pick   y done   n not done   esc later  ● Forge is on · no bot working
```

120×40. Over it stands what 1.d shows there. The rows left out are blank to the prompt:

```
   ✢ developer 13:34
   │ Dates follow the shop's country now, and so do decimal commas. The tests cover four countries.
   │ `cargo test -p export` passes.
     · 2 earlier messages · 2 edits · 2 commands · 8 reads


     ◆ #80 is finished: done?


     changed  crates/export/src/csv.rs  +84 -3
              crates/export/src/date.rs  +31 -0
              crates/export/tests/csv.rs  +41 -2


       y  done · brings it into main if `cargo test` passes
          your files in ~/git/shop change with it
          then starts developer on #83
       n  not done · say what's missing, and developer works on
```

**In Waiting,** 80×24:

```
   forge   chat  board  files  factory  settings           ◆ 1 waiting   acme
───────────━━━━─────────────────────────────────────────────────────────────────
 › ◆ waiting              │     › done?        #80 Export endpo…  developer
   # all                  │
                          │   ✢ developer 13:34
   projects               │   │ Dates follow the shop's country now, and so
   shop          8 left   │   │ do decimal commas. The tests cover four
   csv-export asks you    │   │ countries. `cargo test -p export` passes.
                          │
   bots                   │     ◆ #80 is finished: done?
    ✹  Travis             │     changed  crates/export/src/csv.rs  +84 -3
    ✢  developer          │              crates/export/src/date.rs  +31 -0
    ❋  qa                 │              crates/export/tests/csv.rs  +41 -2
    ✺  designer           │       y  done · brings it into main if `cargo
                          │          test` passes
                          │          your files in ~/git/shop change with it
                          │          then starts developer on #83
                          │       n  not done · say what's missing, and
                          │          developer works on
                          │
                          │
                          │
────────────────────────────────────────────────────────────────────────────────
   ↑/↓ item   tab pick   y done   n not done   esc back to the chat      ● on
```

**Without a check for the folder:**

```
       y  done · brings it into main, not tested
          your files in ~/git/shop change with it
          then starts developer on #83
```

**Your checkout is on another branch now:**

```
       y  done · brings it into main if `cargo test` passes
          ~/git/shop is on fix-login: your files stay as they are
          then starts developer on #83
```

**main has moved on,** and changed one of these files too:

```
     ◆ #82 is finished: done?
     changed  src/orders.rs  +52 -9 · main changed it too
              src/export.rs  +20 -0
     main has moved on by 4 commits. They're merged with it first.
       y  done · brings it into main if `cargo test` passes
          your files in ~/git/shop change with it
       n  not done · say what's missing, and developer works on
```

**Asked again after a yes:**

```
     ◆ #82 is finished: done?
     You said yes at 14:40. What's new since then stands first.
     new      src/orders.rs  +12 -9
     changed  src/orders.rs  +58 -12
              src/export.rs  +20 -0
       y  done · brings it into main if `cargo test` passes
          your files in ~/git/shop change with it
       n  not done · say what's missing, and developer works on
```

**It changed nothing.** There's nothing to bring in, so `y` puts it in Done at once:

```
     ◆ #85 is finished: done?
     changed  no files
       y  done
       n  not done · say what's missing, and developer works on
```

### The rules

- **`changed`** is what Git says of the branch, so commands' changes are in it too. A card in your checkout
  keeps `edited`, since only the edit tools' changes are known there, and its `y` stays as built.
- **More than five files:** `⋯ 4 more files, +0 -48: forge approval show 31 shows them`, with the command in
  backticks. Files that main changed too come first.
- **`y`** has a row for each thing it does, in this order: into which branch and on what condition, what
  happens to your files, what it starts. All are in `text`, wrap under one another and are never cut. A row
  for a card that stays in Ready follows as today, `muted`.
- **The checks** are named whole, in backticks, in their order: `` if `cargo test` and `cargo clippy` pass ``.
- **Another card is coming in:** `done · brings it into main after #80, if ... passes`.
- **main's commits, `main changed it too` and your files in the way** (part 4) are true as of now, and are
  read again while the ask is shown. They're `muted` but for the last. They aren't part of what you agree
  to: a new commit on main doesn't ask you anew. A new commit on the card does.
- **`main changed it too`** isn't called a conflict: both may have changed other lines.
- **`new`** leaves out what came from main. Its title stays the same, and the line under it is `muted`.
- **`! developer had read content from outside`** stands where it does today.
- **After `y`** the ask goes, and part 3 stands in its place.

### What the build does, and which sentences change

The ask gets the files from Git, the branch, the checks and where your checkout is. `y` ends the ask at
once, and the card gets a state of its own until it's in.

**DESIGN.md**
- **Done card** becomes: "**Done card:** `#80 is finished: done?`, the files its work changed in the box
  (`changed`, or `edited` where it worked in your checkout and only the edit tools' are known), then `y` with
  a row for each thing it does: the branch it comes into and the check it has to pass, what happens to your
  own files, and every card and bot it starts. `n` hands the keys to the card's prompt. The bot's last
  message stands once, above it."

**Spec**
- **§8.4, "Whether a card is done":** add "For a card with a copy, the ask names the branch its work comes
  into, each check that runs first or that none does, and whether the files in your checkout change."
- **§10.1, "Yes":** "puts the card in Done and starts what waited for it, in the transaction that answers"
  gets "; the work of a card with a copy comes into its branch first, and the card is in Done once it's in".
- **§10.1, "What you're asked about is fixed":** after "the card's version" add ", the commit its branch is
  at".

## 3. While it comes in

**On the card,** 80×24:

```
   forge   chat  board  files  factory  settings     ◆ 0 waiting   csv-export
─────────────────━━━━━──────────────────────────────────────────────────────────
   #80 Export endpoint GET /orders.csv
   in progress · ✢ developer · then #83 starts
   forge/card-80 · 3 files +156 -5
   … what it asks for is above · home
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
     ● comes in… · `cargo test` runs on it and main together
       main and your files in ~/git/shop are as they were
────────────────────────────────────────────────────────────────────────────────
   Leave a note: developer reads it if it comes back · @ a bot to ask it
────────────────────────────────────────────────────────────────────────────────
   ↑/↓ scroll   tab write   ^c take back   v steps   esc board           ● on
```

At 120×40 the two rows are the same, under what 1.d shows there.

**The one behind it,** on #82's page, in the same place:

```
     ● comes in after #80
       main and your files in ~/git/shop are as they were
```

**In the project's chat,** right of the sidebar, while both come in, and once #80 is in:

```
│     ● #80 comes in… · `cargo test` runs
│     ● #82 comes in after #80
```

```
│     ✓ #80 done · ✢ developer · in your files
│   │ Exports 200k rows in 3 s.
│     ● #82 comes in… · `cargo test` runs
```

**On the board,** under each card's title:

```
    ✢  ● comes in…
    ✢  ● in after #80
```

**When it's in,** on the card, in place of the two rows:

| | The line |
|---|---|
| As in 1.d | ``✓ done 14:12 · `cargo test` passed · your files in ~/git/shop have it`` |
| No check | `✓ done 14:12 · not tested · your files in ~/git/shop have it` |
| Your checkout is on another branch | ``✓ done 14:12 · `cargo test` passed · ~/git/shop is on fix-login, as it was`` |

### The rules

- **Forge's line** stands under the run it's about, on the text's edge, as `failed` and `stopped` do. `●` and
  `comes in` are `good`, the rest `muted`. `…` is part of the words and nothing spins, since no bot works.
- **What it's doing** is `merging it with main`, then the check that runs, by its command. If main moves
  meanwhile it begins again, and the line says `main moved on, merging it again`.
- **The second row** stays until it's in or it isn't. If your checkout is on another branch it's
  `main is as it was`.
- **The card stays in its column,** and nothing it frees starts before it's in.
- **`^c`** takes your yes back, also from a card that waits its turn. "Done?" stands there again.
- **What you write** meanwhile is a note, and the rule says `a note: it starts nobody`.
- **In the chat** it's one line a card, as ever: the new state takes the old one's place. `in your files` is
  `in main` if your checkout is on another branch, and `· not tested` follows if so. The second row isn't
  there, as nothing has gone wrong.
- **If forged stops,** the card shows the same line when it's back, and begins again.

### What the build does, and which sentences change

The card has a stored state: waiting its turn, merging, checking, or back with a reason. forged sends it with
the card, as it sends its run.

**DESIGN.md**
- **Components, "Forge's line about a card":** add "While a card's work comes in it's `● #80 comes in…`, and
  for one behind it `● #82 comes in after #80`. On the card a row under it says that your files are as they
  were."

**Spec**
- **§10.1, new after "Yes":** "**Coming in.** A folder's cards come in one at a time, in the order of your
  yeses. Until a card is in it stays in its column, and your branch and your files are as they were. `^c` on
  the card takes your yes back until then, and it asks you again."
- **§6.2 / §17.3:** "What you write on a card while its work comes in starts nobody. Its bot reads it if the
  card comes back."

## 4. When it doesn't come in

### a. A conflict its bot is working on

80×24:

```
   forge   chat  board  files  factory  settings     ◆ 0 waiting   csv-export
─────────────────━━━━━──────────────────────────────────────────────────────────
   #82 Filter the export by status
   in progress · ✢ developer
   forge/card-82 · 2 files +72 -9 so far
   … what it asks for is above · home

   ✢ developer 14:20
   │ You can export only the paid orders now, or the open ones. The filter is
   │ the one the list has.
     · 4 earlier messages · 3 edits · 4 commands · 12 reads
     ! didn't come in 14:41 · conflicts with main ·
       nothing of yours has changed
   │ src/orders.rs

   ✢ developer 14:41
   │ #80 split the function that I added the filter to. I'll move the filter
   │ into its new place.
     · 2 reads
   ✢ working…
────────────────────────────────────────────────────────────────────────────────
   Write to developer: it reads it when its run ends · @ another bot
────────────────────────────────────────────────────────────────────────────────
   tab write   ^c stop   v steps   esc board   o open run       ● Forge is on
```

At 120×40 Forge's line is one row:

```
     ! didn't come in 14:41 · conflicts with main · nothing of yours has changed
   │ src/orders.rs
```

When its bot is through, "done?" asks again, with what's new (part 2).

### b. A check that failed

80×24. The last three rows of what the check printed:

```
   forge   chat  board  files  factory  settings     ◆ 0 waiting   csv-export
─────────────────━━━━━──────────────────────────────────────────────────────────
   #82 Filter the export by status
   in progress · ✢ developer
   forge/card-82 · 2 files +72 -9 so far
   … what it asks for is above · home
   ✢ developer 14:20
   │ You can export only the paid orders now, or the open ones. The filter is
   │ the one the list has.
     · 4 earlier messages · 3 edits · 4 commands · 12 reads
     ! didn't come in 14:44 · `cargo test` failed ·
       nothing of yours has changed
     ⋯ 212 lines before these · v
   │ test filter::keeps_the_totals ... FAILED
   │ assertion failed: left 3, right 4, at tests/filter.rs:41
   │ test result: FAILED. 41 passed; 1 failed

   ✢ developer 14:44
   │ The totals count the orders that the filter leaves out. I'll look why.
   ✢ working…
────────────────────────────────────────────────────────────────────────────────
   Write to developer: it reads it when its run ends · @ another bot
────────────────────────────────────────────────────────────────────────────────
   tab write   ^c stop   v steps   esc board   o open run       ● Forge is on
```

### c. The second time in a row

No bot works on, and the card asks you. 80×24:

```
   forge   chat  board  files  factory  settings     ◆ 1 waiting   csv-export
─────────────────━━━━━──────────────────────────────────────────────────────────
   #82 Filter the export by status
   in progress · ✢ developer
   forge/card-82 · `cd "$(forge card folder 82)"` · without what Git ignores
   … what it asks for is above · home
     · 1 earlier message · 1 edit · 3 commands · 5 reads
     ! didn't come in 15:20 · `cargo test` failed again ·
       nothing of yours has changed
     ⋯ 212 lines before these · v
   │ test filter::keeps_the_totals ... FAILED
   │ assertion failed: left 3, right 4, at tests/filter.rs:41
   │ test result: FAILED. 41 passed; 1 failed

     ◆ #82 didn't come in, twice in a row: try again?
     changed  src/orders.rs  +58 -12
              src/export.rs  +20 -0
       y  try again · brings it into main if `cargo test` passes
          your files in ~/git/shop change with it
       n  not yet · say what to do, and developer works on
────────────────────────────────────────────────────────────────────────────────
   Write to developer, and it works on · @ another bot
────────────────────────────────────────────────────────────────────────────────
   ↑/↓ pick   y try again   n not yet   esc later               ● Forge is on
```

120×40, from Forge's line on:

```
     ! didn't come in 15:20 · `cargo test` failed again · nothing of yours has changed
     ⋯ 212 lines before these · v
   │ test filter::keeps_the_totals ... FAILED
   │ assertion failed: left 3, right 4, at tests/filter.rs:41
   │ test result: FAILED. 41 passed; 1 failed


     ◆ #82 didn't come in, twice in a row: try again?


     changed  src/orders.rs  +58 -12
              src/export.rs  +20 -0


       y  try again · brings it into main if `cargo test` passes
          your files in ~/git/shop change with it
       n  not yet · say what to do, and developer works on
```

### d. A file you changed is in the way

Before your first `y` only the second `!` is there. After it, 80×24:

```
   forge   chat  board  files  factory  settings     ◆ 1 waiting   csv-export
─────────────────━━━━━──────────────────────────────────────────────────────────
   #80 Export endpoint GET /orders.csv
   in progress · ✢ developer · then #83 starts
   forge/card-80 · `cd "$(forge card folder 80)"` · without what Git ignores
   … what it asks for is above · home
   │ cover four countries. `cargo test -p export` passes.
     · 2 earlier messages · 2 edits · 2 commands · 8 reads

     ◆ #80 is finished: done?
     ! It didn't come in at 14:12. Nothing of yours has changed.
     changed  crates/export/src/csv.rs  +84 -3
              crates/export/src/date.rs  +31 -0
              crates/export/tests/csv.rs  +41 -2
     ! crates/export/src/csv.rs has changes of yours that aren't committed.
     Until you commit or stash them, `y` brings nothing in.
       y  done · brings it into main if `cargo test` passes
          your files in ~/git/shop change with it
          then starts developer on #83
       n  not done · say what's missing, and developer works on
────────────────────────────────────────────────────────────────────────────────
   Write to developer, and it works on · @ another bot
────────────────────────────────────────────────────────────────────────────────
   ↑/↓ pick   y done   n not done   esc later  ● Forge is on · no bot working
```

At 120×40 the rows are the same, with the ask's blank ones.

### e. No branch checked out

The card can't start, so this stands where 1.a has its copy. The rest of the page is as there:

```
   #84 Export button on the orders page
   ready · ✢ developer
   ! can't start: ~/git/shop is on no branch · starts once it's on one
```

On the board it's `! can't start`, and in the project's chat `! #84 can't start · ~/git/shop is on no branch`.

A checkout that's on no branch when you say yes changes nothing: the work comes into main, and `y` says
`~/git/shop is on no branch: your files stay as they are`.

### f. The branch is gone, and a copy that left its branch

```
     ◆ #80 is finished: done?
     changed  crates/export/src/csv.rs  +84 -3
     ! The branch main is gone, so there's nowhere to bring it.
       n  not done · say what's missing, and developer works on
```

```
     ! not committed 14:20 · its copy isn't on forge/card-80 any more
```

The first has no `y` until there's a main again. The second stands under the run, and there's no "done?":
you write to its bot, and it works on. `! not committed` is `bad` and the rest `muted`. The reason is one
sentence, so it wraps as `× failed 14:20 · why` does, and is never cut:

```
     ! not committed 14:20 · both sides changed logo.png, which Git can't
       merge, and nobody has decided what becomes of it
```

### In the project's chat

```
│     ! #82 didn't come in · conflicts with main ·
│       nothing of yours has changed
```

```
│     ! #82 didn't come in · `cargo test` failed ·
│       nothing of yours has changed
```

`◆ #82 finished` takes its place when the bot is through. After the second time in a row it's
`◆ #82 didn't come in, twice in a row`.

### The rules

- **One phrase for all of it:** `didn't come in`, then why, then what it did to your files. `!` and
  `didn't come in` are `bad`, the rest `muted`. It stands under the run whose work it was, and stays there.
- **Words that aren't Forge's** never stand on that line. The files in conflict, five at most and then
  `⋯ 4 more files · v`, and what a check printed stand under it in `muted`, behind the `│` in the marks' column.
  Both are cleaned as all a bot writes is.
- **What a check printed** is its last three rows with something in them. `v` shows it all, as a command's
  output. If it ran out of time, the line says ``` `cargo test` took longer than 30 minutes ``` with the
  limit it had.
- **The bot's next run** follows as any other. Nothing announces it, as its head does.
- **Twice in a row** is the same cause twice, with only the bot's own work in between. Your words after `n`
  begin the count anew.
- **"Try again?"** is a done card with another title and the same keys. In Waiting its kind is `done?`, and
  Forge's line and what's under it stand above it, in the place of the bot's message.
- **Your file in the way:** up to three are named, then `and 2 more of these files`. Once you've committed or
  stashed them the line goes by itself, and `y` works. Under the title the time stays until your next `y`.
- **On the board** a card whose bot works on says `● working`. One that asks to try again says
  `◆ didn't come in`, in the accent.

### What the build does, and which sentences change

Your file in the way is looked for before the merge as well as at its end, so you don't wait for the tests to
hear of it.

**DESIGN.md**
- **Components, "Forge's line about a card":** add "Work that couldn't be brought in is `! didn't come in`,
  why, and that nothing of yours has changed. Files' names and what a check printed stand under it behind
  the `│`."

**Spec**
- **§10.1, new:** "**If it doesn't come in,** nothing of yours has changed, and the card says why. After a
  conflict or a failed check its bot works on and you're asked again. The same twice in a row starts nobody:
  you're asked whether to try again, or say what to do. A file you changed that's in the way is named before
  you answer."
- **§10.1, "can't start":** add "or your checkout is on no branch (`~/git/shop is on no branch`); it starts
  once a branch is checked out".

## 5. A bot on two cards at once

**The sidebar,** at 80 columns (26 wide) and at 120 (30 wide):

```
   its bots               │        its bots                   │
    ✹  Travis             │         ✹  Travis                 │
   ·✢· developer    on 2  │        ·✢· developer on 2 cards   │
   ·❋· qa   on #80, #82   │        ·❋· qa       on #80, #82   │
    ✺  designer           │         ✺  designer               │
```

**On its page,** `factory · bots`, 80×24, there's room for the numbers:

```
   factory · bots
    ✹  Travis        Plans the work and hands it on
 › ·✢· developer     on #80, #82 · Implements cards and fixes
    ❋  qa            Runs and writes tests, guards against regres…
```

`⏎` shows it in full. Its runs say the rest, as today:

```
    ✢  developer
   Implements cards and fixes

   recent
   14:31           ● run #312 running · #82 Filter the export by status
   14:06           ● run #310 running · #80 Export endpoint GET /orders.csv
   11:52           ✓ run #301 completed · #80 Export endpoint GET /orde…
```

At 120×40 the list and what's picked stand side by side, with the same words.

**A card in Ready whose bot has enough to do,** on the board, 80×24:

```
   forge   chat  board  files  factory  settings           ◆ 0 waiting   acme
─────────────────━━━━━──────────────────────────────────────────────────────────
   all 15   shop 8   csv-export   ios-pairing 4
   ‹ ready 1                  in progress 2              review 0 ›
   starts a card's bot
 › #103 Faster search         #80 Export endpoint GET
    ✢  waits its turn             /orders.csv
                              ·✢· ● working
                              #82 Filter the export by
                                  status
                              ·✢· ● working






────────────────────────────────────────────────────────────────────────────────
   about       The search over the orders takes 4 s in a big shop.
   waits       developer is on #80 and #82, two cards at a time
────────────────────────────────────────────────────────────────────────────────
   Ask Travis about #103 · @ another bot
────────────────────────────────────────────────────────────────────────────────
   ←/→ column   ↑/↓ card   p project   ⏎ open   tab ask   esc screens    ● on
```

120×40. The rows left out are blank to the rule:

```
   forge   chat  board  files  factory  settings                                                   ◆ 0 waiting   acme
─────────────────━━━━━──────────────────────────────────────────────────────────────────────────────────────────────────

   all 15   shop 8   csv-export   ios-pairing 4

   backlog 0               ready 1                 in progress 2           review 0                done 0
                           starts a card's bot

                         › #103 Faster search      #80 Export endpoint
                            ✢  waits its turn          GET /orders.csv
                                                   ·✢· ● working

                                                   #82 Filter the export
                                                       by status
                                                   ·✢· ● working
```

**On its own page,** in the facts:

```
   #103 Faster search
   ready · ✢ developer · waits its turn: developer is on #80 and #82
   gets a copy of main · without what Git ignores
```

**One that works in your checkout** waits for the folder:

```
   #62 Refund a payment
   ready · ✢ developer · waits its turn: #61 is at work in ~/git/shop
   works in ~/git/shop, your checkout: it uses Git LFS
```

### The rules

- **In the sidebar** it's `on #80, #82` if that fits beside the bot's whole name with a blank cell between,
  else `on 2 cards`, else `on 2`. Only then does the name give way. For one card the number stays, as drawn in
  part 2 of project-screens.md. The numbers are in the order the bot started on them.
- **If it asks you on one of them** the row says `◆ #83` in the accent, and the dots at its spark still say that
  it works.
- **A card that comes in** isn't counted: its bot isn't on it.
- **`waits its turn`** is `muted`, on the board and on the page. The reason stands on the page and under the
  columns. There `for` is left out, as `waits` names the bot.
- **Turns** go in the order the cards came into Ready. One starts by itself when its bot has room.
- **It isn't `waits for #80`:** that's a card that needs another's work, and is said first if both are true.

### What the build does, and which sentences change

A bot has a list of the cards it's on, where it has one run today. forged says why a card in Ready waits.

**DESIGN.md**
- **Layout, "The sidebar":** add "A bot on several cards has their numbers if its whole name fits beside them,
  else how many: `on 2 cards`, `on 2`."

**Spec**
- **§10.1,** at "A card that can't start says why": add "and one whose bot already works on as many cards as
  `runs_at_once` allows says `waits its turn`".
- **§17.2, chat:** at the bots' statuses add "`on #80, #82`, or how many cards where the numbers don't fit".

## 6. Without color

Every word is in the same cell. The box of "done?" has its edge, and Forge's `!` lines have none:

```
     ◆ #80 is finished: done?
     ! It didn't come in at 14:12. Nothing of yours has changed.
   │ changed  crates/export/src/csv.rs  +84 -3
   │          crates/export/src/date.rs  +31 -0
   │          crates/export/tests/csv.rs  +41 -2
     ! crates/export/src/csv.rs has changes of yours that aren't committed.
     Until you commit or stash them, `y` brings nothing in.
       y  done · brings it into main if `cargo test` passes
```

`● comes in…`, `✓ done` and `! didn't come in` differ by glyph and word. What a check printed has its `│`, so a
test that prints `✓ done` can't pass for Forge.

## What the spec leaves open

| | Recommended, and drawn so |
|---|---|
| Taking a yes back while it comes in | `^c` on the card, until it's in |
| When a file of yours in the way is noticed | Also before you answer and before the merge |
| What you can do after twice in a row | Try again, or say what to do |
| When a card starts that found no branch checked out | By itself, once there is one |
| What you write while it comes in | A note. Its bot reads it if the card comes back |
| The card's branch once its work is in | It goes with the copy. The merge commit has it all |
| Showing the changes | No key: `!git diff main...forge/card-80` |

## Left out

- **A key that opens the changes.** card-copies.md has one. It would need a page for diffs, which comes with
  the Git screen.
- **Whether the checks are sandboxed,** in the ask. They run as the card's own commands did, and the command
  itself is there whole.
- **"Not pushed".** Forge never pushes your branch, so it would stand on every card.
- **The disk a copy takes.** It helps when the disk is full, not when you read a card.
- **A time or a bar for the checks.** Forge doesn't know how long they take.

## Agreed as it was built

With designer, for card #124.

**A workflow that ends as a pull request.** Forge opens none yet, so the card's line is `forge/card-80 ·
3 files +156 -5 · comes in as a pull request`, and while it asks the usual one with `cd`. The ask:

```
       y  done · brings nothing into main: that takes a pull request
          Forge doesn't open one yet: forge/card-80 stays for you
          then starts developer on #83
```

**A bot you asked is at work in the copy** when you say yes. It's waited for:

| | |
|---|---|
| On the card | `● comes in once qa is through · it works in the card's copy` |
| It asks you something | `● comes in once you've answered qa` |
| Several | `once qa and reviewer are through`; if one asks you, that one alone |
| On the board | `● comes in…`, or that ask's `◆` if it asks you |

The second row is the usual one. `^c` takes your yes back first, and pressed again it stops qa's run. The
footer names whichever comes next: `^c take back`, then `^c stop`.

**After you take a yes back** the ask no longer says that it didn't come in the time before, nor why, as you
may have mended that since. "Twice in a row" stays.

**Something else goes wrong,** as when Git refuses, the folder isn't linked or a check can't be started:

```
     ◆ #80 is finished: done?
     ! It didn't come in at 14:12. Nothing of yours has changed.
     changed  crates/export/src/csv.rs  +84 -3
     ! `crgo test` couldn't be started: there's no such program.
     Change it with `forge folder change shop --check "…"`, or try again with `y`.
       y  done · brings it into main if `crgo test` passes
```

- The reason is in Forge's words and stands where part 4.d has your file, until your next `y`. `Nothing of
  yours has changed` is left out where that isn't known.
- What Git printed is never in the `!` row. Its last three rows stand under it behind the `│`, `muted`, and `v`
  shows all of it.
- A `muted` row says what you can do, if there's something.
- With the folder not linked there's no `y` until it is.
- It doesn't count to twice in a row.
