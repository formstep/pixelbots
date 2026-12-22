# 30. A file says what kind it is, who made it and who reads it

Date: 2026-12-20 · Status: proposed; Onur's to accept

## Context

On the same voice call as ADR 28 Onur said the Files screen doesn't tell who made a file, who
can read it, why it's there or who it's for, with the glossary as his example. He also asked
for files to be flexible: people make their own kinds, each kind becomes a group by itself
(ADRs, glossaries, of which there may be several), and it just works.

What `draft/m6` does: a file's kind comes from its place. `knowledge/GLOSSARY.md` is the
glossary, `knowledge/adr/*.md` are decisions, `knowledge/briefs/*` are specs, and anything else
in `knowledge/` isn't listed. Who made a file and when is shown, from its last commit or its
run. What it's for and which bots read it isn't shown, though the factory knows the second: a
bot is given the knowledge documents its config lists (spec §5.2).

## Decision

- **Each file shows who it's for:** one line says what its kind is for ("the words every bot
  uses"), and one names the bots whose config lists it, or says none does. It isn't an access
  list: what a bot may read is decided by its permissions (spec §8), and the line says
  "given to", not "can read".
- **A folder in `knowledge/` is a kind.** Any folder there becomes a group, named after it.
  `adr/` and `briefs/` stay as they are. A group needs no list to keep and no change to Forge.
- **A file may name its kind and what it's for** in a short head at its top (`kind`, `about`),
  which wins over its folder. Without one, the folder and the first paragraph do.
- **The product and design documents are in Files; skills aren't.** Onur agreed to this split on
  a call on 2026-12-20 (transcribed by software). A project's `PRODUCT.md` and `DESIGN.md`, at
  its root, are listed as a group of their own, to read and to open and edit like any document:
  designer decides what they say, developer builds from them, and a person looks them up. A
  skill is how a bot works, not something the project says, so it stays with the bot's setup, on
  the `skills` tab spec §17.2 gives a bot's own page, where you see which bot has which. Forge
  shows a skill as it is and changes nothing in it.

## Consequences

- Only `knowledge/GLOSSARY.md` feeds the wording check that can block a merge (ADR 18). Other
  glossary files would be there to read. Making several count is a change to that check.
- It needs fields on `artifact.list`, so a `forge-proto` change (spec §22.2), which bots don't
  build. The listing limit (500 files) and the rule that links out of the factory aren't
  followed stay.
- Spec §10.2 changes.
- Files lists only the factory's own files today. These two are the project's, so `artifact.list`
  has to read them from the project's checkout on this Mac, by those two names and nothing else
  there. Opening one to edit is ADR 28's `o`. A bot's own page isn't built yet beyond its chat and
  its memory.

## To settle

Folder alone (*recommended*: one rule, visible in Finder and Git), or the head in the file too.
