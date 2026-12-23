# 12. Bots search and edit files with Forge's own tools

Date: 2026-12-18 · Status: accepted for 0.x, may change (Onur, 2026-12-22, with `candidate/0.1`)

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
  - It is bounded, so no project or pattern holds `forged`'s thread long or fills its
    memory (a stopped run can't stop a file tool's thread):
    - 100 lines shown, each cut at 240 characters after redaction;
    - files over 1 MB or not UTF-8 are skipped;
    - it stops after reading 20,000 files or 256 MB, after looking at 100,000 entries
      (skipped ones too, and a folder's listing past that isn't held), or after 15 seconds,
      asked between lines: one line, at most 1 MB, can run past it (the worst found took
      18 s more).
  - Asked about, it asks to read its folder, as `read_file` would: that's what the OK covers.
    The pattern isn't shown; the lines the bot gets are fewer than the OK allows. A pattern
    or name Forge can't use is refused before anything is asked.
  - What a `.gitignore` names without wildcards (`target/`, `/dist`, `node_modules`) is
    skipped and listed, so build output doesn't fill the search; the bot searches one by
    giving it as the path. The `.gitignore`s above the folder searched count too. Lines with
    wildcards aren't read. Forge doesn't run git to find ignored files: a project's git
    config could start a program. A `.gitignore` is read like any file the search reads and
    counts against its limits; one over 64 KB isn't read, and no more than 1,000 names, 64 KB
    in all, are in force at once. What one past those names is searched, not skipped.
  - Patterns use the `regex` crate, which never backtracks. Its work still grows with the
    pattern's size as well as the text's: a 1 MB pattern took 12 seconds on a 1 MB line, so
    patterns are held to 256 KB compiled (the worst found there took 15 ms per 100 KB) and the
    time limit bounds the rest. It's a new dependency of `forged`.
  - `name` takes `*` and `?` only, matched against whole file names.
- **`edit_file`**: exact text replaced, the arguments named as in Claude Code's Edit
  (`old_string`, `new_string`, `replace_all`).
  - It's a write: it needs `write` permission, asks as a write does (showing the lines that
    change), and the file must be as the bot last saw it. What it writes is what the bot last
    saw, so a second edit needs no read between.
  - The text must be in the file once, or every place with `replace_all`. An edit that can't
    be made is refused before anything is asked.
  - It changes a file that's there and never makes one, nor its folders. It makes no file
    over 8 MB as the bot sees it, which `read_file` couldn't read again, measured before it's
    made: a short text in many places can't fill `forged`'s memory, and the size tells no
    secret's length. Each line is compared with its redacted form once, however many places
    are on it.
  - **Secrets:** the text is looked for in the file as the bot sees it, never as it is, so
    whether it's found says nothing a read doesn't. Redaction keeps every line end, so a
    line that redaction left alone is the same line in the file, and the edit is made there.
    An edit that touches a line holding a secret is refused: the bot can't see what it
    would change. A line holding the mark `[redacted]` as text is edited like any other;
    telling the two apart says only that a line has a secret, never what.
  - An OK covers the edit its ask showed. Which places the text is found in depends on
    what's hidden, so if a `.env` changed while the ask waited and the edit would now change
    the file otherwise, it isn't made, and the bot is told to ask again. The check, the ask
    and the edit use the secrets read once for the call.
- **An OK to write covers what its ask showed** (this changes `write_file` too): if the file
  would hold otherwise than the person was shown, or a file is or isn't there that the ask
  said wasn't or was, it isn't written and the bot asks again. Before, only a file made where
  the ask showed a new one was refused; now a file that went while the ask waited isn't made
  again in its place either. The lines shown changing aren't compared: a diff stops looking
  for the shortest after 500 ms and may then come out otherwise. That the file is as the bot
  last saw it is checked as it's written.

## Consequences

- Fewer asks and shorter runs while bots work on code; a bot finds code without a shell.
- A line with a secret can only be changed by `write_file`, which writes the mark, not the
  secret, or by you. `write_file` already did that; it's in PROGRESS follow-ups.
- `.gitignore` is read in part. A file ignored by a wildcard pattern (`*.log`) is searched;
  one re-included with `!` is still skipped if a plain line named it.
- The spec's §8.1 is unchanged: these are tools for the read and write actions it lists.
- Known, not fixed here:
  - An edit's size is measured as the bot sees the file, so in a file with long secrets
    what it writes can pass 8 MB; Forge's file tools then refuse that file until a person
    makes it smaller. It takes secrets of megabytes.
  - A folder swapped for a link while a search walks it is listed: no file in it is read,
    but how many it holds, and whether a name is there, can show. It takes a program running
    beside the search, and commands already run unsandboxed.
  - Only the project's top `.env` files feed redaction (as for `read_file`), so a search for
    `=` in `.env*` files shows the values of nested ones in one call.
  - Redaction's work grows with the number of secret values times the text, and a bot can
    write a `.env` with many: a search reads up to 256 MB, where `read_file` reads 8 MB. The
    time limit bounds a search, not one file's redaction. Both are for the redaction fix in
    PROGRESS, as is a `.env` value that uncovers a kept secret.
