# 71. Only you delete a project, and nothing brings it back

Date: 2026-12-31 · Status: proposed. That a project can be deleted, by one shortcut and a confirmation, and that
it's gone at once are Onur's (2026-12-30, card #266). It's built, in forged, the shell and the Mac app.

## Context

A project was for good: its name, its board, its chat. Onur asked for a way to delete one: "Like when it's
selected, it should be like one easy shortcut. And confirmation."

ADR 38 says that screens change nothing and that you ask a bot instead. ADR 67 already says that a project's
memories go with it.

## Decision

1. **An exception to ADR 38.** Deleting a project is yours by hand, in the Mac app and with `forge project delete`.
   It's quick, it's rare, and it can't be undone, so it has to be your own hand and not a bot's reading of your words.
2. **Only you, on the Mac that has the factory.** No bot has a tool for it and the lead can't propose it. forged
   refuses both calls, `project.deletion` and `project.delete`, from a bot's session, a paired phone and a paired Mac.
3. **It asks first,** and says what goes in numbers that forged counts: the cards, how many of them are open, and the
   files. It begins "This can't be undone." To cancel is the default.
4. **What goes:** the board and its cards, the chat and what was said on the cards, the project's files, its
   memories (those already let go among them), its asks and results, what its runs said and did, and the copies of the
   folder that its cards worked in.
5. **What's never touched:** your folder, its branches and commits, the bots, other projects and general memories.
   What a card's copy holds that isn't committed is committed on that card's branch first, as when a card is done.
   Where Git can't do that, nothing is deleted: the refusal names the card, so its work is never lost with the copy.
   So it is with a commit that Forge wrote and the branch hasn't taken, also where the copy's folder is gone.
6. **Refused, with the reason and what to do:** the main project, and one that has a run or a workflow run that isn't
   over, a card whose work is coming in, a card with work that Git can't commit, or an open ask, one that would move a
   card into it among them. A delete stops nothing. forged checks all but the commits in the transaction that deletes,
   so nothing can start in between; the commits are made just before it.
7. **Gone at once, and really erased.** All rows go in one transaction, and the search index is made anew. Right after
   it forged rewrites the database file, so the words aren't left in its free pages or its write-ahead log, and
   removes the older copies and the folders. A table says what's left to do, so forged goes on with it after a crash,
   and each hour if something couldn't be done. None waits for another: a copy or a folder that can't be removed is
   tried again alone.
8. **Forge's older copies of the database go too:** the daily ones, and those from before an upgrade. They hold the
   project whole. One new copy is made first, without it. A copy you made yourself under another name stays. Which
   ones are older is written down once for each delete, so a copy made after it is never removed for a folder or an
   older copy that's still there.
9. **What still names it says so without its words.** The event `project.deleted` has the name and nothing else. A run
   keeps its row with its bot, times and tokens, since what was used is counted from it, and a memory keeps its number,
   which is never given again.
10. **A card elsewhere that waited for one of its cards** waits for it no more. If it was in Ready it goes back to
    Backlog, so a delete starts nothing.

## Deleting a bot (card #267)

Onur asked the same of a bot on 2026-12-30. This is the same exception to ADR 38: quick, rare and irreversible, so yours alone, through the same confirmation dialog or `forge bot delete <id>`. No bot has a tool or proposal for it. `bot.deletion` and `bot.delete` are local `DeskMethod`s; forged refuses them from a bot's session or a paired phone or Mac.

- The question begins "This can't be undone." It names its folder and the projects that go on without it, counts its memories and open cards, and says what stays. Cancel is the default. Committed files stay in Git's history, and uncommitted changes are lost.
- Its folder goes from the factory's checkout, uncommitted and unpushed. Its memories are erased at once, including those let go and those for every project, using the same erasure and backup removal as a project's. Its name goes from projects' bot lists; its open cards become unassigned and start nobody. Notes waiting for it expire, and its local "always" grants are forgotten. A new bot with its id gets none of those memories or grants.
- Its messages, runs, cards and commits keep its name and face; finished cards keep their assignee. Clients are told `bot.deleted` with its id alone, and can read its face with the factory's summary after reconnecting.
- The lead stays until another leads. A bot needed by a routine, workflow or policy stays until that's changed. One with unfinished work or an open ask of it or about it stays until that's over. forged reads the factory's files again before deleting, checks their trust, and rechecks work and asks in the transaction. Nothing is stopped by a delete.
- The transaction records the folder and grants still to remove. If forged is killed after it, it finishes on opening the factory, before reading the files. That removal is tried once: if it fails, what's left is said, and no later attempt removes a folder you may have recreated there. Erasing database words and backups is retried as for a project.
- A folder removed by hand or by a teammate's commit works as before: only the loaded team changes, not local memories, grants or card assignments. A deletion through Forge on one Mac doesn't erase another Mac's local data.

## Alternatives

- **Archive, or keep it for 30 days** as a memory that goes. Onur decided against it: gone at once.
- **Ask the lead.** Then a bot has a way to delete, and what a bot can be talked into, a web page it reads can try.
- **Stop what's running and then delete.** A click meant for one thing would stop another.
- **Leave the older copies of the database.** Seven days of them would still hold every word.

## Consequences

- After a delete there's one copy of the database, from that moment. You can't go back to an earlier day, nor to the
  build from before an upgrade by the copy made then. The question in the shell says so.
- **What isn't erased:** what was written in another chat, such as the lead's report of a finished card; memories of
  which Forge doesn't know the project, as those from before it noted one; the list of Git snapshots
  (`forge git snapshots`), which has the command line a bot ran and which run moved a branch, and is what brings a
  branch in your folder back; what the bots' Claude Code sessions wrote in `~/.claude/projects`, which is Claude Code's
  and which it removes itself, after 30 days unless you set that otherwise; Forge's log; Time Machine and any other
  backup of the Mac.
- An iPhone removes what you wrote there to the project or its cards and it hadn't sent, once it's connected and finds
  the project gone. If one of the same name was made before it was connected again, it can't tell the two apart.
- The branches of its cards stay in your repository. They're yours to delete.
- A routine that names the project starts nothing, and says that there's no such project.
- A phone is sent `project.deleted`, so that it doesn't show a project that's gone.
- The name is free again. A project made under it begins empty, and its cards have new numbers.
