# 55. A project has files of its own, and what all projects share is Knowledge

Archive note (card #255): the terminal drawings named below are preserved at commit `5316268a`.
Read one with `git show 5316268a:docs/design/terminal-after-review-screens.md`. The decision's text is unchanged.

Date: 2026-12-25 · Status: accepted (Onur, 2026-12-25). Points 2 to 13 and 15 to 18 are built (card #169),
the `knowledge` tab (1, card #170), and a project's files, routines and use in the terminal, as decided on
2026-12-26 (cards #171 and #172, below); what you send (14) isn't yet. Changes ADR 54, point 1 (the `files` tab), and takes the place of
ADR 30 where that says what the Files screen lists.

## Context

Onur, 2026-12-25: "make like project files so the bots can store project specific files in that project,
and maybe we should rename the files that we have currently to something else like knowledge. […] let's say
that I am working on a project to find backlinks. The bots could create an overview of all the websites in
a markdown file."

## Decision

1. **The `files` tab becomes `knowledge`:** the glossary, decisions, specs, and the product and design
   documents. A bot changes the first three only by a proposal you accept. The last two are in the code's
   repository, and change with a card's work, by your yes to "done?".
2. **Each project has files of its own.** Its bots write them without asking.
3. **A file has a name, never a path.** Its text and its versions are rows in the factory's database. So
   no link and no `..` can lead out of it, a write and its result are saved together, and the daily backup
   has them. This is an exception to spec §15.1, which keeps large content out of the database.
4. **The project is the run's own.** No tool takes a project as an argument. A run in the lead's chat
   or a bot's own chat is the main project's, as it is for cards.
5. **Tools:** list, read, write, remove. A write gives the whole text, or a passage and what replaces it,
   or an older version to put back. A long file is read 32 KB at a time.
6. **Who may:**
   - Write: a run in a chat, on a card, of a routine, and a workflow's bot step.
   - Only read: a roll call, an answer to another bot, a setup and the onboarding.
7. **Names:** `a-z`, `0-9` and single `-`, at most 40 characters with the ending, which is `.md`, `.txt`,
   `.csv`, `.json` or `.html`. A bot writes text only.
8. **Limits:** 256 KB a file, 200 files, and 20 MB a project with all versions. When the 20 MB are full
   the oldest versions go first. Each file keeps its newest 5, and if that isn't enough the write is refused.
9. **Versions:** the newest 20 of each file. A run that writes a file again replaces its own newest
   version, under a new number. A write names the version the run read, checked as it's written. Putting an
   older one back makes a new one.
10. **Removed** files keep their versions for 30 days. Writing the name again within that time goes on
    from them.
11. **Secrets:** a secret or a hidden character in a name or a text refuses the write. What's read is
    cleared of secrets again.
12. **What came from outside:** a version is marked if its run had read untrusted content by then, or if
    it replaces or copies a marked one. Reading a marked version taints the run.
13. **Every run in the project is told** the files' names, fenced, and none of their text. A marked file
    is told by its number, its bot and its card, as its name may be somebody else's words. Listing the
    names of marked files taints the run.
14. **What you send in a project** is listed with its files once sending is built. No bot changes or removes
    it. A picture goes after 180 days, as the relay's spec says.
15. **What's useful to every project** a bot proposes as a spec, a decision or a term, as today. From a
    run that read a marked file, the proposal is marked.
16. **Files stay as long as their project.** No project can be ended today. What would end one has to say
    what becomes of its files, and ask first.
17. **Wire:** `file.list`, `file.get` (with a version) and the event `file.changed`, which has the project,
    number, version and run and never the text or the name. They're new, not a part of `artifact.*`, which a
    paired phone may call. A phone is refused them until the relay's spec lists them. `usage.summary` takes a project.
18. **Shell:** `forge file list <project>` (with `--removed`) and
    `forge file show <project> <name> [--version n]`.

**On the screen, 2026-12-26:** the row `files` on a project's page opens the list and the text of the file
that's lit, always its newest version. Older versions are kept (9) but not shown, and nothing on the screen
asks for one: Onur accepted that with
[docs/design/terminal-after-review-screens.md](../../../docs/design/terminal-after-review-screens.md). The
lead can put one back when you ask, and `forge file show … --version n` still prints one (18).

## Tests

The code for points 3 to 13 decides what a bot may write. It's never merged automatically, and each line
here is a test:

- a name that's empty, too long, in capitals, not ASCII, hidden (`.x.md`), with `/`, `\` or `..`, or with
  another ending
- a file's number from another project: refused in the words for one that doesn't exist
- a write from a roll call, an answer, a setup, the onboarding, a check step, and a run that has ended
- a write that names an old version, one that names none for a name that exists, and two at the same time
- 256 KB and one byte, file 201, and a full project where only the newest five of each file are left
- a secret and a hidden character, each in the text and in the name
- a write or removal of what you sent
- a run tainted between its call and its write; its second version; a marked version put back
- a name of a marked file in what a run is told, and in the event
- a phone that calls `file.list` or `file.get`

## Consequences

- Commands (`python`, `cargo`) can't read these files. A bot reads them with its tool.
- A file about the web stays marked for good, since whoever goes on with it has read it. Those runs ask
  before a push, and ask no other bot.
- A project can add 20 MB to each of the 7 daily backups.
- Memory stays shared by all projects (ADR 52).
