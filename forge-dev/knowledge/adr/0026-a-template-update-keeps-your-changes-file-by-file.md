# 26. A template update keeps your changes, file by file

Date: 2026-12-19 · Status: proposed (M6); rewrites files that decide what bots may do, so
Onur's to accept or change

## Context

The end of Appendix B: `forge.lock` records each installed template's source URL, commit and
file hashes, and "updating shows a three-way diff (locked base, your copy, upstream) as a
proposal". §16's table has `template.update`. ADR 21 installed a template from a commit you
previewed and left updating for later: a template installed already is refused, and a newer
version means removing the old one by hand.

The spec doesn't say what an update writes where you and the template both changed a file,
what becomes of an automation the update changes, or what "as a proposal" asks of you.

## Decision

- **Each file is sorted by its hashes**: the lock's (the base), your copy's in
  `templates/<name>/`, and the new commit's.
  - Only the template changed it (or added it, or removed it): the template's is taken.
  - Only you changed it (or added it): yours stays.
  - Both changed it the same way: nothing to do.
  - Both changed it, differently (removing it counts as a change): yours stays, unless you
    take the template's for that file by name. Forge doesn't merge lines: a `[permissions]`
    merged from two would be a rule set nobody wrote or read. What you keep or take is the
    whole file, as one of you wrote it.
- **Shown first, then applied as shown**, as installing is (ADR 21): `template.update` with
  the template's name (and a branch, tag or commit of its repository; its default branch if
  none) reads the new commit the way installing reads one, walled and checked the same way
  (layout, sizes, secrets, what a screen hides), and shows every file it would write or remove
  in full, a file both changed with its three texts (the base, yours, the template's), and
  what the result does to the factory: the bots whose `[permissions]` change, before and
  after, line by line, and the automations it switches off. Nothing is written. Applying
  takes the commit and a digest of what was shown: the new commit's hashes, your copy's, the
  lock's entry and the files you take. If any of them differs, nothing is written: preview
  it again.
- **The base's texts** are read from the locked commit only to show a file both changed, and
  shown only if their hashes are the ones `forge.lock` holds. If that commit can't be read
  any more (a branch force-pushed, a local path gone) or its texts aren't the lock's, the
  update still sorts by the lock's hashes and says the base can't be shown.
- **The result is tried as installing tries a template**, with the loader forged runs on: a
  factory that wouldn't load with it (a bot the template removed that a channel still names,
  a rule for a server the factory lacks) gets no update, saying why.
- **Refused:** a template that isn't installed; a new commit whose `template.toml` names
  another template; a file you take that isn't one both changed; a file of the template's
  that waits for your trust (§8.6), as Forge writes nothing over a change it hasn't asked you
  about; and everything installing refuses.
- **Applying** switches off, on this Mac, every automation of the template that the update
  adds or changes, and every automation (the factory's own too) whose bot is the template's
  and has its `bot.toml` or `system.md` rewritten, before it writes anything: an automation
  runs again, after its bot was rewritten, only when you switch it on. Then it writes and removes the files and `forge.lock` (whose entry now holds
  the new commit and its hashes, so what you kept is still yours at the next update), and
  trusts the guarded files it wrote on this Mac, as installing does. A teammate who pulls the
  commit trusts them as any other change, and a template's automations are among those files.
  A bot it adds with a `[setup]` waits for its setup, as one installed does (ADR 23).
- **Your copy is read file by file**: a name starting with `.` is skipped unless the
  template has a file there, at the commit installed or the new one (a template may hold
  `skills/<id>/.something`, but a `.DS_Store` or Forge's own `.….forge-new` isn't yours); a
  link or a file that isn't plain stops the update, as do more files than a template may
  hold.
- **A copy that has the template's changes already** (written by hand, or by an update a crash
  cut short after the files and before `forge.lock`) has no file to update, but its pin is
  old: the preview says so, and applying writes only `forge.lock`, so the template's next
  change is sorted as its own.
- **The CLI** previews with `forge template update <name> [--at <ref>]`, which prints it all
  and the exact `forge template update <name> --commit … --digest … [--take <file>]…` that
  applies it; `--take <file>` on the preview shows the result with that file taken.
- **"As a proposal"** is read as the preview you apply, as installing is, not a row in Asks:
  an update is something you start, not something a bot asks of you.

## Consequences

- A bot you narrowed keeps your narrowing until you take the template's `bot.toml`, after
  seeing its permissions before and after; the template can't widen a bot you changed
  without you taking it.
- Your change to a file the template also changed means its change doesn't reach you until
  you take the file, losing yours; you redo yours after, by hand.
- A file you added to the template's folder stays yours; one the template removes that you
  changed is kept unless you take the removal.
- A crash after the switches and before the writes leaves the automations off and the files
  as they were; after the writes and before `forge.lock`, files that are the template's, which
  updating again pins; after `forge.lock` and before the trust, files nobody trusted, which
  the next load asks you about.
- An automation not switched off can still run a bot whose skill the update changed: only
  the bot's own files and the automation's switch it off. An automation that starts a
  workflow stays on whatever the update does to its steps' bots.
- The URL an update fetches from is the one in `forge.lock`, which isn't a guarded file: a
  change to it is shown in the preview's first lines, where it reads from, and nowhere
  else.
- The TUI has no `/update` yet: updating is the CLI's until the preview has a form of its own
  in the chat.
