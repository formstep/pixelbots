# 28. Text is drawn as Markdown, and a file opens in your own app

Date: 2026-12-20 · Status: Markdown accepted: chat on 2026-12-20, your own words and file-only
paragraph joining on 2026-12-25 (#163, #166). Opening files in another app and the board proposals
below remain proposed or are superseded by later decisions; this acceptance does not accept them.
Since card #238 `⏎` opens a project's file or a Knowledge document, always as text (spec §10.2).
`open -t` alone doesn't make it text: the Mac's own editor draws a web page by its ending, or by how
a `.md` begins. So only a document of plain Markdown opens itself, and of anything else a copy whose
name ends in `.txt`, kept in Forge's data folder for a day, where sandboxed commands don't reach.

## Context

Onur asked for this on a voice call (transcribed by software, so the wording below is a
summary, not a quote): chat messages, cards and files such as the glossary show raw Markdown
(`**bold**`, `| a | b |`), which is hard to read, and a file can't be opened in VS Code or
another app from the Files screen. He also asked for a search on the board by title and by who
works on a card, and for labels with a picker at the top that shows only the cards with one,
instead of a board per project.

What `draft/m6` does: no crate in the workspace parses Markdown for showing. The Files screen
reads a file in the TUI and has no key that opens it elsewhere. `card.search` exists and only
`forge` on the command line uses it; it looks at titles, descriptions, labels and comments, not
at who a card is for. Cards have labels, and a bot may set them on a card it makes.

## Decision

- **One reader draws Markdown wherever words are read:** messages, a card's description and
  comments, whoever wrote them; project instructions, selected memories and `.md` files.
  Headings, bold, italics, lists, quotes, code, links and tables. Your words keep the accent `▌`
  on every row, a bot's the muted `│`; the marks have the same colors in both. Full Project About
  is all muted. Compact descriptions lose recognized marks, bullets and explicit link addresses,
  but keep `~~`, bare URLs and unrecognized text; tables and code blocks are passed over.
- **Only `.md` files join soft source breaks.** Paragraphs and continuations of one list item
  flow and wrap to the window. Blank rows, two-space breaks, a line-ending `\`, code, tables,
  headings/rules, quotes' own lines, new items, intentional indentation and literal definitions,
  tags and comments keep their source breaks. Leading front matter keeps its source line breaks
  and indentation. Already-read pieces join with one space, without reparsing: marks split across
  source lines remain literal, and word ranges keep pointing at the original source. Messages,
  cards, asks, memories and project instructions never join.
- **Source is unchanged.** Bots receive exactly what was typed. Prompts, command output, saved
  run steps, Factory Log and `its description was` stay literal, as do asks. ADR 55 removes the
  old file kinds, including logs: `.md` means Markdown and other allowed endings mean literal
  text; no name-based log guess is made. A literal log can use `.txt`.
  The old `v`-for-source proposal here is superseded by ADR 55 and the global Details behavior
  of spec §17.1: `v` shows metadata, not a source view.
  `forge file show ‹project> ‹name> [--version n]` prints a kept file's source; Knowledge's source
  remains at its existing path.
- **Drawing hides nothing that matters.** A link shows its address beside its text, so a bot's
  message can't name one page and point to another. Escape sequences are stripped first
  (spec §16.8). What you approve isn't drawn as Markdown: an ask shows its exact text.
- **`o` on the Files screen opens the file** in the app your Mac uses for it. It starts
  `/usr/bin/open` with the path as one argument and no shell, only for a file that
  `artifact.list` names and whose real path is inside the factory, and only for text: a
  downloaded program or script must not start because someone pressed `o`.
- **`f` on the board searches** what's on it by title, label, number and who it's for, as you
  type. A label picker at the top shows only the cards with one label.

Forge reads Markdown itself, in the small line reader card #51 wrote (`tui/markup.rs`), with no new
dependency. `pulldown-cmark` was the first choice here. Designer's sketch (card #53) then settled
what the chat shows wherever CommonMark reads text otherwise, and the reader's rule won nearly every
time: message lines never join, four spaces of indent stay text, `---` never makes a heading of
the line above, tags and `&amp;` show as written, `__init__` is a name. The crate can't switch those
off, so it would have been left with little more than splitting a table's cells. A source character
is kept unless it became a recognized style or an eligible file-only soft break; unknown text never
disappears. The later file-only joining keeps the same line reader and its source positions.

Onur asked about `streamdown-parser` (0.1.4, MIT), which is made for text that's still being
written. From its source it isn't used: each `*` and `**` switches a style on or off wherever it
stands, so `**/*.rs` would show as `/.rs`; a line that starts with `</think` is dropped, text and
all; and it gives no positions in the source. A message being written is read again from its start
each time it grows, which needs nothing from the parser.

## Consequences

- Drawing and file-only joining are client-side, with no new `forge-proto` call or change to bot
  input. Shared code/name/card detection follows ADR 60; reader fixes that affect routing retain
  their command and routing refusal tests.
- Spec §17.2 (files, board), §17.3 (`f`, `o`) and §17.4 change. One board per project, as
  `board.list` has it today, stays underneath; the picker works on the board you see.

## To settle

Which app opens a file: the Mac's own choice (*recommended*), or a setting that names one.
