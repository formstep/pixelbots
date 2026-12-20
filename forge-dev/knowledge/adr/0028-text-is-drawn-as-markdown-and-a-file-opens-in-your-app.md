# 28. Text is drawn as Markdown, and a file opens in your own app

Date: 2026-12-20 · Status: proposed; Onur's to accept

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

- **One module draws Markdown for every page:** chat messages, a card's description and
  comments, and a file's text. Headings, bold, italics, lists, quotes, code, links and tables.
  With the page's details on (`v`) a file shows its source text, as ADR 27 says `v` does.
- **Drawing hides nothing that matters.** A link shows its address beside its text, so a bot's
  message can't name one page and point to another. Escape sequences are stripped first
  (spec §16.8). What you approve isn't drawn as Markdown: an ask shows its exact text.
- **`o` on the Files screen opens the file** in the app your Mac uses for it. It starts
  `/usr/bin/open` with the path as one argument and no shell, only for a file that
  `artifact.list` names and whose real path is inside the factory, and only for text: a
  downloaded program or script must not start because someone pressed `o`.
- **`f` on the board searches** what's on it by title, label, number and who it's for, as you
  type. A label picker at the top shows only the cards with one label.

The parser would be a new dependency of the `forge` crate (`pulldown-cmark` is the usual one);
its licence and what it brings along get checked before it goes in.

## Consequences

- All of it is in the client. No `forge-proto` call, nothing that decides what bots may do, so
  forge-dev's bots can build it from cards.
- Spec §17.2 (files, board), §17.3 (`f`, `o`) and §17.4 change. One board per project, as
  `board.list` has it today, stays underneath; the picker works on the board you see.

## To settle

Which app opens a file: the Mac's own choice (*recommended*), or a setting that names one.
