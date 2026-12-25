# 49. A card works in its own copy of the repository

Date: 2026-12-25 · Status: proposed. Built with card #121, after Onur accepted
[docs/design/projects.md](../../../docs/design/projects.md). Written by developer, checked and added by the
operator.

## Context

Cards worked in your checkout, so two cards, or a card and you, changed the same files.

## Decision

- All work on a card happens in one Git worktree in Forge's data folder, on `forge/card-N`, from the newest
  commit of the branch you're on. Workflows on the card use it too.
- A folder that can't have a complete copy, or has copies off, is worked in directly, and the card says why. A
  card stays where it began.
- Forge commits what a run leaves as ADR 14 does, and nothing if the copy isn't on its branch.
- A bot's Git there may write the card's branch alone, by its words. A `git checkout` of a word that may be
  another branch is refused; a file goes after `--`.
- Only you name what a copy brings along: ignored files inside the folder, cloned.
- The copy goes when the card is done or after 7 days without work. The branch stays.

## Consequences

Your checkout stays as it is. A new copy has nothing built and takes its own disk space. A command that isn't
sandboxed can still reach your files. Until step 7b you merge the branch yourself.
