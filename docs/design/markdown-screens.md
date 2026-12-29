# Markdown everywhere: the places, the reader and the screens

Listed and drawn by designer for card #163, accepted by Onur on 2026-12-25 with its three parts: your own
words are drawn as Markdown too, the reader changes as in part 2, and hard-wrapped lines are joined in `.md`
files but not in chats and cards. Built for the terminal by #166, with the later-layout clarifications
below. The iPhone's look is settled here in words only; its pictures come with its own card.

## 1. Every place

**Terminal** — the original inventory; the later-layout clarifications below take precedence.

| Place | At the sketch | Should be |
|---|---|---|
| Card's text by a bot, by Forge or by `someone` | Markdown | stays |
| **Card's text by you** | plain | **Markdown** |
| Board, `about` under the columns | plain, whoever wrote it | removed by the sidebar; not restored |
| **Your messages, notes on cards too** | plain | **Markdown** |
| Bots' messages, also in Waiting and on the factory page | Markdown | stays |
| What a project is about: whole | plain | Markdown, all muted |
| What a bot does: whole | plain | not currently exposed; not added to Work |
| The same in a line or two; a run's `asked` | marks show | words without marks |
| A memory: picked / in the list | plain | Markdown / words without marks |
| `.md` files (Knowledge and project files) | Markdown | stays, with file-only paragraph joining |
| Other allowed project-file endings, including logs kept as `.txt` | as written | stays; ADR 55 has no log kind |
| Card titles, other files, a routine's `does` | as written | stays |
| Asks, the prompt, `!` output, `its description was` | as written | stays |

The original inventory predates ADR 55 and the sidebar. Clarifications agreed with designer and domain-expert while building #166:
- The sidebar design removes the board's `about` and the description above a bot's work. Neither is restored by this card. A whole bot description is not currently exposed. Project About keeps its full Markdown text, all muted, below its facts; its H1 underline and full-page spacing stay. The two-row rule applies only where a compact description still exists.
- ADR 55 removes the separate run-made file kinds, including logs. Project files: `.md` is Markdown; other allowed endings are shown as written. A literal log can use `.txt`; there is no log-kind metadata, and a file named `log.md` is not guessed to be a log. Factory Log and saved run steps already stay literal. A run's last reply is a message, not a log.
- Compact descriptions and Work's three-row excerpt join all readable lines, not just a first sentence. Keep heading/list words, inline code, link labels, bare URLs and `~~`; omit recognized syntax, explicit link addresses, tables and code blocks. Unrecognized or unclosed syntax stays literal. Apply the existing row limit and ellipsis afterward.
- A selected memory omits its body only when its source is a single line, unchanged by words-only conversion, and visible whole in the list. Otherwise its detail restores the Markdown, including link addresses, even if that repeats a short label.
- File-only joining changes layout, never the stored text or the reader's recognition of marks. Join already-read paragraph lines and continuations at a list item's hang with one space. Keep blank rows, two-space hard breaks, a line-ending `\`, headings/rules, code/tables, quotes' own lines, new list items, intentional extra indentation, definitions and literal table/tag/comment lines. Leading front matter keeps its source line breaks and indentation. Marks split across source lines stay literal even when their words flow together.
- The original `v`-for-source line is stale after ADR 55: `v` keeps the global Details behavior; no new source view is added. `forge file show ‹project> ‹name> [--version n]` prints a kept file's source; Knowledge's source remains at its existing path.

**iPhone**

| Place | Now | Should be |
|---|---|---|
| Bots' messages and card texts | Markdown | stays |
| **Card's text by you, your messages** | plain | **Markdown, in your bubble** |
| Project's instructions, bot's description: whole | plain | Markdown |
| The same in a line or two | marks show | words without marks |
| A chat's newest line, what came of a run | first line, marks and all | the first sentence, as on the Mac |
| Asks, titles, "instructions changed" lines | as written | stays |

## 2. The reader

**Right today:** nested lists, numbers that go on after a paragraph, tasks, wide tables, code and links in cells, quotes in quotes, struck words, and breaks by two spaces.

**To change, in both apps:**

| Text | Today | Should be |
|---|---|---|
| Code opened on the bullet's line (`` - ```sh ``) | **the rest of the message can turn into code** | a block under the item |
| Code under a list item | at the message's left edge | under the item's words |
| Code or a table in a quote | as written | drawn, inside the quote |
| `**✓ Done**`, `**“Export”**` | the stars show | bold |
| `_two words_`, `__two words__` | as written | italic, bold; only with a space inside, so `__init__` stays a name |
| `\*`, `\#`, `\|` in a cell | the backslash shows | it goes, only before `* _ ~ [ ] < > # \|` and a backtick |
| Bare `https://…` | plain; can't be tapped on the iPhone | the link's color; a tap asks first |
| `![Export](https://…)` | as written | `picture Export (https://…)`, nothing loaded |
| `[^1]: a **note**` | nothing in it is read | its words are read, `[^1]` muted |
| `<br>` in a cell | shows | a new row in the cell |
| Table without outer `\|` | as written | a table |

Reader details agreed with designer for #166:
- An opening star run before ASCII `/`, `\` or `.` stays literal, so globs still do; Unicode symbols and punctuation may open emphasis.
- Underscores match on one line only when the enclosed words contain whitespace; single-word names stay literal.
- Bare `http://` and `https://` addresses keep balanced brackets. Sentence punctuation and unmatched closing brackets remain visible, outside link styling. Code, tags, comments and explicit link addresses aren't bare links.
- A complete picture reads its alternative words and shows its whole address; incomplete syntax stays literal. A footnote mutes only its `[^label]`, retaining the colon and reading the words after it. Its inline block ends at the source newline, not a wrapped screen row: same-line comments remain literal and visible, but an unclosed comment cannot consume code on the next line (drawing and routing alike).
- Only unescaped ASCII `<br>` breaks a table cell, outside code, comments and other tags. `\<br>` is literal `<br>`. Outerless tables need a real pipe in both the header and separator; escaped pipes and pipes in code don't divide cells.

Review corrections on #166:
- A fence opener wins over a table header even when it contains a pipe and is followed by a separator. A new quote ends an ordinary table before its pipe row. Drawing and recipient/card-reference reading share these boundaries in `forge-text`.
- A page's fallback recipient must not change the names or card references read from your draft. Explicit names outside code win, including when an ask's draft is restored to its chat. Otherwise the shared reader puts the page bot on its own line before an opening fence, a recognized table (quoted, sparse or without outer pipes), or a literal pipe/address-definition row. It also keeps the first line of a multi-line list, quote, heading, footnote or leading comment apart: changing its identity can change code further below. Ordinary prose and email, including ordinary multi-line prose and inline code, keep `@bot ` on the same line. One-line lists and quotes without those block starters keep the same-line prefix too. Names, cards and the separator are read from the draft without the blanks around it, since that's what is posted: those before the first line can decide whether it opens a quote or code. The iPhone sender must follow this same separator contract; the pinned phone reader fixture is unchanged.
- A blank line leaves its list open, for drawing as for routing: a quote, its code or a table set in under an item after one still belongs to that item.
- Heading identity does not depend on the title's inline voices: a heading made entirely of links or code still stays apart from its body in a Markdown file.
- Compact first-sentence run summaries keep `~~` by the same rule as other compact descriptions. A sentence never ends inside struck words. The selected detail omits that sentence only when its meaning stands whole in the summary.
- A selected tainted memory reserves visible rows for its whole untrusted-content explanation before truncating expanded Markdown. In a tight quoted code block, reduce list indentation and spare right padding to keep a two-column character and the two-column left padding inside the available width.

**Stays as written:**
- **Links by reference, `[a][b]`:** developer calls them the costliest and riskiest, and I found none in `forge/knowledge`. The address on their `[b]:` line does become a link.
- **`&amp;`, tags and comments:** hiding them would hide text.
- **A `\` at a line's end:** it may be part of a command.
- **`===` under a line, and bold that runs over two lines.**

## 3. The drawings

A card's text by you, as typed:

````
**Why:** shops in Norway open the CSV in Excel, see `export.rs`.

## What it should do
- [ ] Semicolons, by the shop's country
  ```sh
  cargo test export
  ```
- [ ] Say it under the button

| Country | Separator |
|---|---|
| Norway, Germany | `;` |
| all others | `,` |

Format: https://docs.example.com/csv
````

At 80×24. The header, prompt and footer stay as they are, and the rest is a scroll away:

```
                          │
   csv-export             │   #84 Export button on the orders page
                          │   backlog · ✢ developer · waits for #83
   backlog 1              │
   #84 Export button… ✢   │   ▌ you 09:12
                          │   ▌ Why: shops in Norway open the CSV in Excel,
   ready 0                │   ▌ see `export.rs`.
                          │   ▌
   in progress 1          │   ▌ What it should do
   #83 Semicolons, n… ✢   │   ▌ • [ ] Semicolons, by the shop's country
                          │   ▌
   review 0               │   ▌         sh
                          │   ▌         cargo test export
   done 0                 │   ▌
                          │   ▌ • [ ] Say it under the button
                          │   ▌
                          │   ▌ Country          Separator
                          │   ▌ ───────────────  ─────────
```

At 120×40:

```
                                              │
   csv-export                                 │   #84 Export button on the orders page
                                              │   backlog · ✢ developer · waits for #83
   backlog 1                                  │
   #84 Export button on the orders page       │   ▌ you 09:12
    ✢  developer · waits for #83              │   ▌ Why: shops in Norway open the CSV in Excel, see `export.rs`.
                                              │   ▌
   ready 0                                    │   ▌ What it should do
                                              │   ▌ • [ ] Semicolons, by the shop's country
   in progress 1                              │   ▌
   #83 Semicolons, not commas                 │   ▌         sh
    ✢  developer                              │   ▌         cargo test export
                                              │   ▌
   review 0                                   │   ▌ • [ ] Say it under the button
                                              │   ▌
   done 0                                     │   ▌ Country          Separator
                                              │   ▌ ───────────────  ─────────
                                              │   ▌ Norway, Germany  `;`
                                              │   ▌ all others       `,`
                                              │   ▌
                                              │   ▌ Format: https://docs.example.com/csv
```

The board's `about`, today and then:

```
   about    **Why:** shops in Norway open the CSV in Excel, see `export.rs`.
            ## What it should do
            - [ ] Semicolons, by the shop's country

   about    Why: shops in Norway open the CSV in Excel, see `export.rs`.
            What it should do
            • [ ] Semicolons, by the shop's country
```

The reader's changes, in a bot's message:

```
   ✢ developer 14:06
   │ ✓ Done, both of them. 2 * 3 stays, and so does *.rs
   │
   │ •   sh
   │     cargo test export
   │
   │ ▎ The log says:
   │ ▎
   │ ▎   2 passed
   │ ▎
   │ ▎ > so it's in
   │
   │ picture Export button (https://docs.example.com/a.png)
   │ [^1]: a note, with its marks read
```

**Rules**
- **Whose words:** `▌` in the accent stands on every row of yours, blank rows and code too. A bot has the muted `│`. Marks have the same colors in both.
- **Code:** 2 cells in from the words it's under, with one blank row around it. Opened on the bullet's line, its first row stands beside the bullet, with no blank row between.
- **Quotes:** `▎` on every row, once for each level, also on the blank rows around code. Past half the width a quote stays as written, as today.
  A written blank merges with code's required blank, using the code's quote level, even if that source blank is outside the quote.
  Adjacent code blocks at the same quote level share a blank; at different levels they keep two, first at the ending block's level, then at the next block's.
- **Muted texts at a page's top:** bold, italics and lists are drawn, without the marks' colors or a heading's rule. They fold to two rows as now.
- **A line or two:** marks, bullets and a link's address go. `~~` stays, because without it struck words say the opposite. Tables and code are passed over.
- **`about`:** where it's cut, its last row ends in `…`.
- **NO_COLOR:** the same cells. Code gets its `│`, and `▌` still differs from `│`.
- **60×20:** the same rules, without the list beside it.
- **Empty and failed:** as now. `someone` keeps the bot's edge.

**iPhone:** ios-designer has settled the look in words, and nothing is drawn yet:
- Your words stay in your bubble, which goes margin to margin when it holds code or a table.
- Code in the bubble stands on `raised`.
- Quotes have one line for each level, three at most.

Its pictures should come with the iPhone's card.

## 4. Text to change with the build

**DESIGN.md**
- **Front matter:** "cool colors for what a bot marks up" → "cool colors for what a message marks up".
- **Colors, Marks:** "what a bot marks up in its words" → "what's marked up in a message, a card's text or a file, yours or a bot's". Its reason → "so nothing marked up looks like a status. Whose words they are, the edge and the head say, never a mark's color."
- **Typography:** "In a bot's message, marks are drawn as what they mean." → "In a message, a card's text and a file, marks are drawn as what they mean, whoever wrote them."
- **Typography, added:** "A bare address has a link's color. A picture is the muted word `picture`, its words and its address: nothing is loaded. Code under a list item or in a quote is set in from the words it's under. A text cut to a line or two loses its marks, but for `~~`."
- **Typography:** "Each line the bot wrote stays a line." → "Each line stays a line."

**Yours to change**
- **spec §4.4:** what a project is about "is plain text in your words" → "is text in your words, drawn as Markdown".
- **ADR 28:** add your own words, and the joined lines in files if you say yes to 3.
- **spec-ios:** the line that allows Markdown "only in messages and cards", and §8.6.

The terminal build and file-only joining are in #166; the iPhone remains separate.

## 5. Terminal test prints

Every command prints 60×20, 80×24, 120×40 and 164×40 in color and NO_COLOR:

```sh
cargo test -p forge --locked --bin forge list_code_and_quoted_blocks_as_drawn -- --nocapture --test-threads 1
cargo test -p forge --locked --bin forge remaining_reader_cases_as_drawn -- --nocapture --test-threads 1
cargo test -p forge --locked --bin forge markdown_surfaces_as_drawn -- --nocapture --test-threads 1
cargo test -p forge --locked --bin forge markdown_files_as_drawn -- --nocapture --test-threads 1
```

The surface states include both ends of your sample card and the reader's combined message,
your chat and card note, `someone`, full muted About, memory and compact descriptions, an unchanged
prompt and literal `.txt`, and loaded-empty/failed states. Review regressions also print a fence above
a pipe separator, a quote after an ordinary table, expanded tainted memory and struck run summaries
with their selected detail, one of them struck in parts, both in the list and opened. The file states include inline-only headings and the original `AGENTS.md`,
`DESIGN.md` and `docs/spec.md`, at the start, one page on and the end. There are 352 whole-screen prints;
`markdown_narrow_code_as_drawn` adds ten-text-column code in both themes. Reader fixtures pinned for the
iPhone are unchanged. An additive `crates/forge/tests/phone/markup-review.json` has the three new
block-boundary examples, whole/writing blocks and completed-source mentions/cards. The examples also
stand in `forge-testkit::random::card_texts`. Swift reading and sender parity on #168 and #220 still
require their own checks; no Swift files or pinned `markup.json` expectations were changed.
