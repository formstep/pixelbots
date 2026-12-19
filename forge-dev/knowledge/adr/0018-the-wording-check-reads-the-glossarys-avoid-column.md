# 18. The wording check reads the glossary's Avoid column

Date: 2026-12-19 · Status: proposed (M5); fills in what spec §9.3 leaves open, so Onur's to
accept or change

## Context

Spec §9.3 step 7: "forged checks the diff against the glossary's avoid list (deterministic, can
block)". §9.2 names the check `glossary_lint` and Appendix B's build-feature has a step that
runs it. Neither the spec nor `GLOSSARY.md` says where an avoid list is written, which diff is
checked, or what counts as using a word.

## Decision

- **An `Avoid` column.** A glossary table (a header row with a `Term` and an `Avoid` cell) lists
  in its `Avoid` cell the words not to use for that term, separated by commas; backticks around
  one are dropped. A table with no `Avoid` column avoids nothing, and so does a glossary with
  none. A table runs from its header to the first empty line, and a row may leave out its outer
  `|`, as Markdown allows. A line in it with more or fewer cells than its header (a `|` left
  unescaped in a meaning would put its words under `Avoid`; a line of prose would end the
  table early and leave the rows under it unread), or a glossary over 256 KB, is one forged
  can't read: the check can't be done and the run asks you, as a broken check does.
- **The factory's glossary, as its folder has it.** forged reads `knowledge/GLOSSARY.md` from
  the factory's folder when the check runs, as a bot's `knowledge = ["glossary"]` reads it;
  never from the run's branch, where a bot could take a word off the list. `knowledge/` isn't
  a guarded file (§8.6), so this is the glossary bots change by proposals you accept, not a
  version you trusted.
- **The branch's diff from its base.** The check reads `git diff` from the commit the run's
  branch started at to the commit it's at, with Forge's git walled as for a check (ADR 11) and
  no diff or text-conversion program. Every file is read as text: the branch's own
  `.gitattributes` marking a file binary, or a NUL byte in one, doesn't hide the lines it adds.
  No command of the bots' runs. A diff larger than forged reads is a check that can't be done.
- **Whole words, as written.** An avoided word or phrase is matched in an added line, ignoring
  case, where no letter, digit or `_` touches it on either side: `task` matches "a task," and
  "Task:", not "tasks" or `task_id`. It's a literal, never a pattern. Lines a branch removes
  aren't checked, nor a file named `GLOSSARY.md`, which lists the avoided words.
- **What it says.** A failed check lists each place, `path:line`, the word and the term it's
  avoided for, at most 50 of them; never the line itself, which a bot wrote. A step that fails
  goes as its `on_fail` says, as for `tests`.

## Consequences

- Every added line is checked, code as well as prose: a team that avoids `task` fails a line
  with `tokio::task::spawn` in it. Whether the check should read only prose (Markdown files,
  comments) is Onur's to say; until then a team avoids only words its code doesn't use.
- A team avoids a word by adding it to a row; a glossary that isn't a table avoids nothing,
  so the check passes and says the glossary has no avoid list.
- Plurals and other forms are words of their own: a team that avoids `task` and `tasks` lists
  both.
- Binary files are read as text too, their bytes that aren't UTF-8 as U+FFFD: a word in an
  image's bytes fails the check, and a branch that adds large binaries reaches the size forged
  reads sooner, which makes the check one that can't be done (it asks you).
- forge-dev's own `GLOSSARY.md` has no `Avoid` column yet; adding one (and its words) is
  Onur's, with domain-expert.
- The check runs no command, so an automation on `pull_request` may start a workflow with it
  (ADR 16 refuses only checks that run commands).
