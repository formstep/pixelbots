# 24. A bot's glossary term or decision is a proposal you accept

Date: 2026-12-19 · Status: proposed (M6); changes what bots may do in the factory folder, so
Onur's to accept

## Context

Spec §5 has domain-expert "propose glossary terms and ADRs" with "propose to `knowledge/`",
§8.1 lists "propose a glossary term" as a board action of its own, and the glossary entry for
Proposal names a glossary term and an ADR among the files a bot proposes to change. ADR 19
made a brief such a proposal. Nothing says what a term looks like in `GLOSSARY.md`, which the
spec leaves free, how a term proposed while another waits is written, or how a decision gets
its number.

## Decision

- **Two tools, each by its own rule.** `propose_glossary_term` (a term, what it means, the
  words the team doesn't use for it, and why) and `propose_adr` (a name, the whole text, and
  why) are board actions of their own, as `propose_brief` is:
  `board = { propose_glossary_term = "ask", propose_adr = "ask" }`. With no rule of the bot's
  or a grant of yours, never, and the tool isn't offered; a policy only caps. `ask` and
  `always` both let the bot propose, as the proposal is the ask. A call that can't be proposed
  is refused before its rule decides it, and nothing of it is journaled.
- **A term is a row.** The glossary is the Markdown table in `knowledge/GLOSSARY.md` with a
  Term column, as the wording check reads it (ADR 18). A term's row is put in place of
  the term's row (whatever its case), keeping the cells it doesn't say, such as an In code
  column, or after the table's last row; with no file or no table, a Term, Meaning and Avoid
  table is made. Refused, when it's proposed and when it's accepted: a second table with a
  Term column, a row whose cells aren't its header's, a table with no Meaning column, words to
  avoid where it has no Avoid column, two rows for the term, a cell on more
  than one line, with no letter or digit, with a `\` or with something a person wouldn't see,
  a term or a word to avoid with a `` ` `` (Forge's own lines quote them), a word to avoid
  with a `,` or a `|`, a word that's another row's term or is avoided for
  another, a term that's avoided for another, what looks like a secret, and a glossary that
  would be larger than Forge shows. What it writes must read back with the wording check.
- **Written into the glossary as it is then.** The proposal keeps the term, its words and its
  meaning, never the file: you see its row as a diff of the glossary as it is when you look,
  and accepting writes it into the glossary as it is when you accept. Terms proposed one after
  another don't stale each other. One proposal of a term waits at a time, from any run. Your
  edit (`e`, `forge approval edit`) replaces its meaning.
- **A decision is numbered when it's accepted.** The bot gives a name, never a number;
  accepting makes `knowledge/adr/<number>-<name>.md`, the number one after the highest there
  then (four digits, as forge-dev's own), so decisions proposed one after another don't take
  each other's number. You see the number it would get now. A name a decision has, whatever
  its number, is refused when it's proposed and when it's accepted, and one proposal of a name
  waits at a time. A decision with its very text there already was written before forged
  stopped or its answer failed: accepting answers it, and never makes it twice.
- **Written as Forge writes the factory folder (ADR 19).** Only in plain folders really inside
  the factory folder, made if they're missing; a glossary that's a link is never read or
  written through; the file is left uncommitted, for you to commit. `knowledge/` isn't a
  guarded file, so no trust is kept.
- The starter's domain-expert gets both rules as `ask`, as §5 gives it "propose to
  `knowledge/`". No other bot has them.

## Consequences

- The wording check blocks a term's avoided words from the next workflow run on, once you
  accept and commit it.
- Changing a decision, or taking a term out, is yours: a proposal adds or changes one row, or
  makes one new decision.
- Files' glossary page (§10.2) can show a term list once a format is fixed; this ADR fixes only
  what Forge writes and reads, not how you write the rest of the file.

## Alternatives considered

- *A term proposal as the whole new glossary text*, like a brief: a second term proposed
  while the first waits would be made to the old file, and accepting one would make the other
  stale or undo it.
- *A decision numbered when it's proposed*: two proposals would take the same number, and the
  second would be stale as soon as the first is accepted.
