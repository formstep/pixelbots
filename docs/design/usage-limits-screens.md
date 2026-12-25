# Your limits, screens

Designer's sketch for card #159, from the report of run #404 on 2026-12-25. Onur said yes to it that day, with
its three choices: the factory list's usage line warns from 90%; Forge reads the limits while the factory page
is open, at most every 5 minutes; a small table and no meters. The names and numbers are made up.

## All well, 164×44

```
   forge   ✹ lead  projects  board  files  factory  settings                                                                            ◆ 0 waiting   acme / shop
───────────────────────────────────────────━━━━━━━──────────────────────────────────────────────────────────────────────────────────────────────────────────────────

   needs a look                                                                             Your limits · all your use counts, also outside Forge
    ×  ops            22:10  failed · cargo test exited 101
    ×  heal-incident  switched itself off after failing                                     Claude                                           used          resets
    !  sentry         needs connecting on this Mac                                          session                                           47%  tomorrow 01:00
                                                                                            week                                              49%       tue 10:00
   now                                                                                      week, Fable                                       41%       tue 10:00
    ◆  designer       #62 Export button on the orders page · asks you
    ●  developer      #61 Export endpoint GET /orders.csv · 12 min                          Usage today

   next                                                                                     by bot                                         tokens    share   runs
       nightly-e2e    tomorrow 12:00  qa                                                    ✢ developer                                      238k      58%     14
                                                                                            ❋ designer                                       121k      29%      9
   done lately                                                                              ✽ reviewer                                        41k      10%     12
    ✓  reviewer       22:11  The commit is fine as it is.                                   ✺ qa                                              12k       3%      1
    ✓  developer      22:09  Two tests were wrong.
                                                                                            by what started it                             tokens    share   runs
   factory                                                                                  you, in a chat or on a card                      359k      87%     23
       bots                                                                                 review-on-commit                                  41k      10%     12
       routines                                                                             nightly-e2e                                       12k       3%      1
       connections
 ›     usage          412k of 2M tokens                                                     by card                                        tokens    share
       runs                                                                                 #61 Export endpoint GET /orders.csv              164k      40%
       log                                                                                  #62 Export button on the orders page              58k      14%
                                                                                            no card                                          190k      46%

                                                                                            this week                                      tokens     of 2M a day
                                                                                            wed dec 23                                       1.3M             65%
                                                                                            thu dec 24                                       1.2M             60%

                                                                                            needed you   3 asks today, answered in 4 min on average
                                                                                            went wrong   2 runs failed




────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────

   Ask lead · @ another bot

────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────
   ↑/↓ pick   tab ask   ⇧tab hide   p pause all   esc screens   / commands   ! shell                                                                ● Forge is on
```

## All well, 80×24, usage opened

```
   forge   ✹ lead  projects  board  files  factory  settings      ◆ 0 waiting
───────────────────────────────────────────━━━━━━━──────────────────────────────
   Your limits · all your use counts, also outside Forge

   Claude                                                used          resets
   session                                                47%  tomorrow 01:00
   week                                                   49%       tue 10:00
   week, Fable                                            41%       tue 10:00

   Usage today
   412k of 2M tokens

   by bot                                              tokens    share   runs
   ✢ developer                                           238k      58%     14
   ❋ designer                                            121k      29%      9
   ✽ reviewer                                             41k      10%     12
   ✺ qa                                                   12k       3%      1

   by what started it                                  tokens    share   runs
   … 16 more lines · pgdn
────────────────────────────────────────────────────────────────────────────────
   Ask lead · @ another bot
────────────────────────────────────────────────────────────────────────────────
   ↑/↓ pick   esc list   pgup/pgdn read   tab ask            ● Forge is on
```

## The other states

These are the rows above "Usage today", 74 cells wide as at 80 columns. At 164 the part is 69 cells wide, and only the gap before the numbers shrinks.

**One nearly used**
```
Your limits · all your use counts, also outside Forge

Claude                                                used          resets
session · ! nearly used                                93%  tomorrow 01:00
week                                                   49%       tue 10:00
week, Fable                                            41%       tue 10:00
```
The list's line, at every width:
```
       usage          412k of 2M tokens · ! near a limit
```

**One reached while a run waits**
```
Claude                                                used          resets
session · ! reached                                   100%  tomorrow 01:00
week                                                   49%       tue 10:00
week, Fable                                            41%       tue 10:00
Run #152 goes on by itself once the limit resets.
```
The list, where the run's line is as it is today:
```
    ◆  developer      #61 Export endpoint GET /orders.csv · waits for Claude
       usage          412k of 2M tokens · ! at a limit
```

**Not read yet**
```
Your limits · all your use counts, also outside Forge

Claude
loading…
```

**Can't be read, never read before**
```
Claude
× can't be read: Claude Code didn't answer in time
```

**Can't be read, with older numbers**
```
Claude · as of 21:40                                  used          resets
session                                                47%  tomorrow 01:00
week                                                   49%       tue 10:00
week, Fable                                            41%       tue 10:00
× can't be read now: Claude Code didn't answer in time
```

**Old numbers while it reads again, one limit reset since**
```
Claude · as of 19:05                                  used          resets
session                                                             passed
week                                                   49%       tue 10:00
week, Fable                                            41%       tue 10:00
```

**Two providers** (drawing only)
```
Your limits · all your use counts, also outside Forge

Claude                                                used          resets
session                                                47%  tomorrow 01:00
week                                                   49%       tue 10:00
week, Fable                                            41%       tue 10:00

Codex                                                 used          resets
session                                                12%           23:40
week                                                   91%       sun 08:00
```

## Rules

**Layout**
- One blank row stands under the title, between providers and before "Usage today", at every height. The tables below do the same.
- `used` takes 9 cells and `resets` 16, both right-aligned. `used` ends where `tokens` ends below it.
- At 60×20 it all fits in 54 cells. If a day has to stand in the head there (`yesterday 19:05`), `as of` goes.
- Where the page is cut, the day's total stands under "Usage today", not under the first title.

**Styles**
- **Bold:** `Your limits` and the provider's name.
- **Muted:** the rest of the title, the column heads, the numbers, `as of …` and `loading…`.
- **Text:** the rows' names and the sentence about the run.
- **Accent:** `! nearly used`, `! reached`, that row's percent, and the list's `! near a limit` or `! at a limit`.
- **Coral:** `× can't be read…`.
- **`NO_COLOR`:** the same cells. Bold, `!`, `×` and the words carry it all.

**Words**
- `session` and `week` are Claude's own limits, and a limit on one model is `week, Fable`. A kind Forge doesn't know shows its own words, with spaces for `_`.
- The rows keep the server's order. A missing reset time leaves its cell blank.
- Nearly used starts at 90%, by the percent alone. We've only seen the value `normal` in `severity`, so nothing depends on it.
- A long name is cut before `! nearly used` is. In the list, the tokens are cut first.
- The sentence about runs shows only with a limit at 100% and a run waiting for Claude. For several it's `3 runs go on by themselves once the limit resets.` It gives no time, because a run can start later than the reset.
- `as of` shows once the numbers are over 10 minutes old. It stands in the head, so no row moves when new ones come.
- A limit whose reset has passed says `passed`, with no percent, and no longer counts as near or reached.
- Why it can't be read is said in Forge's words, wrapped, never Claude Code's output or the account.
- If Claude sends no limits, the row is `Claude gives no limits now.`, muted.

## Left out
- **Header and footer:** they're on every screen, so Forge would have to read all the time. A reached limit already shows as `waits for Claude`, and in the chat.
- **"needs a look":** a limit resets by itself, so nothing there is yours to put right.
- **A key to read again, the session's cost and extra credits.**

## For the build
- **Reading:** developer says forged can answer at once with what it last read, and the terminal can ask again every 5 seconds. New numbers then show about 10 seconds after the page first opens. After forged restarts, it starts at `loading…`.
- **Tests:** at 80×40 the page is now one row too long to show whole, so the tests at that size change.
