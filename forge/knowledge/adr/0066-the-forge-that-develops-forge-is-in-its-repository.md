# 66. The Forge that develops Forge is kept in its repository

Date: 2026-12-30 · Status: accepted (Onur, 2026-12-30). Adds to ADR 36.

## Context

Forge's own bots ran in a second folder, `~/git/forge-dogfood`: another clone of the repository, a data folder,
a build put in place by hand, a file to `source` before any command, and scripts that only one Mac had. Nobody else
could have set it up, a command given without that file reached the Forge Onur uses every day, and work went from one
clone to the other by hand. Onur asked for one command and one repository.

## Decision

1. `forge dogfood`, from any folder or worktree of a clone of Forge, opens that Forge. The first time it makes it.
   No file to source and no script outside the repository.
2. It's all in `.dogfood/` at the top of the clone: `forge/` (the checkout), `home/` (the data), `bin/` (the build
   that runs) and `target/`. The folder has a `.gitignore` of its own that says `*`, so a clone at any commit
   ignores it.
3. The checkout is a worktree of your clone on the branch `dogfood-run`. Finished cards come in there, as they do in any
   project (ADR 49). It never comes into `main` by itself: how that goes is unchanged, and yours.
4. The build that runs is still one that was installed (spec §22.1). Bots' work reaches it only by
   `forge dogfood install`, which builds a commit, never uncommitted files, in a `target/` apart from the checkout's.
   Opening it asks whether to when there's something new; no answer means no.
5. Every program it starts is told its data folder, its factory and to leave the login item alone, whatever your
   terminal's variables say; one that points at the fake `claude` is dropped. Any command it doesn't know is run in that Forge.

## Consequences

- The cards' copies are worktrees of your clone, so the bots' branches (`forge/card-<n>`) and Forge's snapshots
  (`refs/forge/…`) stand among your own, and its stash and Git settings are shared. What keeps a bot from your
  branches is what did before: a card's commands may write no branch but the card's own, and pushing asks. But
  `origin` is now the one on GitHub, no longer a folder on the same Mac, so an ask to push means it.
- `git clean -x` in the clone deletes `.dogfood/`, data and all, as it does everything ignored. The guide and
  `AGENTS.md` say so.
- Runs can't go on across a move of the data folder, since Claude Code finds a session by the folder it ran in. The
  move from `~/git/forge-dogfood` was made with no run open: cards, chats, copies and branches came along, and a
  card's next run starts from those.
- The path has to be short enough for forged's socket (103 bytes on macOS). `forge dogfood` says so before it makes
  anything.
