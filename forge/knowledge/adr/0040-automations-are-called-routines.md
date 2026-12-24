# 40. Automations are called routines

Date: 2026-12-24 · Status: accepted (Onur, 2026-12-24: "rename automation to routines", "rename
existing automations folder").

## Context

What starts a bot without a message was an *automation*: a file in `automations/`, a table in it, a
section of `forge.toml`, a command, a method, a word on five screens. Onur prefers *routine*.

A bot's first setup was called its "setup routine" in the spec (ADR 23), which would now be a
second meaning of the word.

## Decision

1. **One word everywhere:** `routines/<name>.toml` with a `[routine]` table, `[routines] host` in
   `forge.toml`, `forge routine …`, `/routines`, `routine.*` between the client and forged, and in
   the database, the log and the code. `/automate pause-all` is `/routines pause-all`.
2. **The old names are refused, not read.** A second name for the same thing would have to be
   guarded, documented and tested for good. This is schema 3 of a factory: an older Forge says to
   upgrade, and this one names what to change. A file left in `automations/` is an issue, because
   it would start nothing and nobody would be told; the folder is guarded and read no more.
3. **What a Mac knows stays:** which routines are on, off or tripped, what each event started, the
   pause and how far the log was read. Migration 39 renames it, the log's own words included, and
   keeps a copy of the database from before. A routine is known by its file's name, so moving the
   folder switches nothing. It asks what any change of guarded files asks: nothing for a commit
   of yours, and for each file where bots commit to the same repository.
4. **An *automated* run stays one:** it's a run no person is watching, whatever started it, and the
   permission rules that say `automated` mean that.
5. **A bot's first setup is its setup**, not a routine.

## Consequences

- A factory from before has to be changed by hand once: move the folder, rename the two tables,
  set `schema_version = 3`; and in `forge.lock`, the paths of a template's files in the old folder.
  Forge doesn't edit your repository to do it.
- A client and a forged of protocol 20 and 21 don't speak to each other. The client's second hello,
  to a forged of before, is gone with the last forged it could have reached.
- ADRs from before this one, and the mockups in `docs/design`, say *automation* and mean a routine.
