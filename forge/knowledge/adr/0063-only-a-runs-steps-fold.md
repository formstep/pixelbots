# 63. Only a run's steps fold: every other page shows what's useful, always

Date: 2026-12-30 · Status: accepted (Onur, 2026-12-30, card #237). Changes ADR 27: its rule for every page, its
table of what moves behind `v`, and the details in Settings. What never folds stays as ADR 27 has it.

## Context

Onur, on a project's files page: "The v command here does nothing special, so we should remove it", and then "Go
through and see if we can simplify".

ADR 27 gave every page two levels, with `v` between them. Built, most pages had little behind it: a longer word
for a state, a run's number, an id. Some of it was useful and nobody saw it, such as the card a file was written
for, or how to let paused routines start again. The rest was in `forge` commands already.

## Decision

1. A page shows what's useful, always, and leaves the rest out. It has one level.
2. Only what a run did step by step folds: in a chat by `/details` or a click, on an open card by `v`, `/details`
   or a click. With the steps go the time and the run's number over each message, who changed the card, and all of
   what a command or a check printed.
3. `v` works on an open card only. No other page takes it or names it. `/install`'s form has a `v` of its own,
   which shows every file in full.
4. There is one switch, for chats and open cards. It's kept on this Mac, and a file from before is read as it is.
   Settings has no line for it.
5. What never folds stays: all that an ask shows, and the marks for `failed`, `outcome unknown`, `tainted` and
   `interrupted`.

| Page | Shows now, always | Left out |
|---|---|---|
| A project's files | the card a file was written for, as a link | its run and version |
| A bot's memory | the lit one's tags, and when it was last used | its id and run, how often it was used, how many a bot may have |
| Knowledge | the lit document's path, and `not committed` | the run that wrote it |
| Board, a bot's work | the state in its short words | a run's number |
| An open card | its labels as they fit | the labels that don't fit, and its copy's folder |
| What a project is about, Settings | why no routine starts, with what to do about it | |
| Settings | the projects' folders, a routine's file, the servers' addresses | the names of the keys in the factory's files, how a server runs, where this Mac's display is kept |
| The line that confirms a message | the bots, and their project where it isn't the main one | the model, and that a bot isn't in the project |

## Consequences

- There is one key less to learn, and nothing to look for behind it.
- Most of what's left out is in `forge file show`, `forge memory list`, `forge run show`, `forge card show`, on
  the factory page, or in the list after `@`. The run that wrote a document in Knowledge is in `git log`, as its
  commit's `Forge-Run`, and where `tui.toml` is stands in the guide (`docs/guide/trouble.md`). The run that
  wrote a project's file is in `forge file show` since card #238.
- The model a message will start isn't said before it starts. It's in the run's first step. The factory's default
  model is in Settings, and a bot's own in its file.
- A page that gets a new fact has to decide whether it's useful there. "Behind `v`" is no answer any more.
