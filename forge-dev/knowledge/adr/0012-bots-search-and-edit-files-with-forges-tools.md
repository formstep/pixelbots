# 12. Bots search and edit files with Forge's own tools

Date: 2026-12-18 · Status: proposed (accept or say otherwise; listed under "Needs you")

## Context

Bots run in Claude Code with its built-in tools off (ADR 6): every file action goes through
Forge's tools, so permissions, the stale-write check, the journal and redaction apply. The spec
names the file actions (read, write, delete, §8.1) but not the tools. Forge offered
`read_file`, `list_files`, `write_file` and `delete_file`.

Dogfooding (forge-dev's cards, `DOGFOOD-LOG.md`) showed two gaps:

- **No search.** A bot greps with `run_command`, and each `grep -rn` is a command you're asked
  about: 8 asks in one run.
- **No edit.** A bot rewrites a whole file to change a line, which costs output tokens and
  twice cut a file short.

Turning Claude Code's own Grep and Edit back on would skip Forge's checks, so they stay off.

## Decision

Two tools of Forge's own:

- **`search_files`**: a regular expression matched a line at a time, like `grep -rn`.
  - It needs the bot's `read` permission and is offered where `read_file` is, in a run that
    only answers a question too.
  - Each file is opened through the same checks as `read_file`: nothing in `.git`, the
    factory or Forge's data folder, nothing outside the project, and no link followed.
  - The pattern is matched against the text as `read_file` shows it, with secrets already
    removed, so a pattern can't tell what a secret holds.
  - A search doesn't count as reading a file for the stale-write check.
  - It is bounded: 100 lines shown, each cut at 240 characters after redaction; files over
    1 MB or not UTF-8 are skipped; it stops after reading 20,000 files or 256 MB, or after
    looking at 100,000 entries, skipped ones too, and a folder's listing past that isn't held.
  - Asked about, it asks to read its folder, as `read_file` would: that's what the OK covers.
    The pattern isn't shown; the lines the bot gets are fewer than the OK allows.
  - What a `.gitignore` names without wildcards (`target/`, `/dist`, `node_modules`) is
    skipped and listed, so build output doesn't fill the search; the bot searches one by
    giving it as the path. The `.gitignore`s above the folder searched count too. Lines with
    wildcards aren't read. Forge doesn't run git to find ignored files: a project's git
    config could start a program.
  - Patterns use the `regex` crate, which matches in linear time, so no pattern can make a
    search run long. It's a new dependency of `forged`.
- **`edit_file`**: exact text replaced, the arguments named as in Claude Code's Edit
  (`old_string`, `new_string`, `replace_all`).
  - It's a write: it needs `write` permission, asks as a write does (showing the lines that
    change), and the file must be as the bot last saw it. What it writes is what the bot last
    saw, so a second edit needs no read between.
  - The text must be in the file once, or every place with `replace_all`. An edit that can't
    be made is refused before anything is asked.
  - It changes a file that's there and never makes one, nor its folders.
  - **Secrets:** the text is looked for in the file as the bot sees it, never as it is, so
    whether it's found says nothing a read doesn't. Redaction keeps every line end, so a
    line that redaction left alone is the same line in the file, and the edit is made there.
    An edit that touches a line holding a secret is refused: the bot can't see what it
    would change. A line holding the mark `[redacted]` as text is edited like any other;
    telling the two apart says only that a line has a secret, never what.
  - An OK covers the edit its ask showed. Which places the text is found in depends on
    what's hidden, so if a `.env` changed while the ask waited and the edit would now change
    the file otherwise, it isn't made, and the bot is told to ask again.

## Consequences

- Fewer asks and shorter runs while bots work on code; a bot finds code without a shell.
- A line with a secret can only be changed by `write_file`, which writes the mark, not the
  secret, or by you. `write_file` already did that; it's in PROGRESS follow-ups.
- `.gitignore` is read in part. A file ignored by a wildcard pattern (`*.log`) is searched;
  one re-included with `!` is still skipped if a plain line named it.
- The spec's §8.1 is unchanged: these are tools for the read and write actions it lists.
