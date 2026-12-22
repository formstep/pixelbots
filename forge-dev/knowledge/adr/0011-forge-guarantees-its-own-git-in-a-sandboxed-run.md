# 11. Forge guarantees its own git in a sandboxed run; yours there is best-effort

Date: 2026-12-18 · Status: accepted (Onur, 2026-12-18: "Do recommended", read as option a);
holds for Forge's git around a sandboxed bot's commands and for `/git restore`, by a wall;
not for the project-level fetches (see "Open")

## Context

A sandboxed bot's commands may write only in the run's folder and the temporary folders
(spec §8.6). Git run in that folder outside the sandbox, by forged or by you, reads what's
there: another repository's `config` (`core.fsmonitor`, `core.pager`, an alias), its hooks,
a link it writes through, another store of objects. The sandbox refuses each of these by
name as it's made, but a folder moved in whole is checked by its own name only, so forged
reads the folder after each command and moves what's new to a quarantine folder (the plant
scan, `platform/sandbox/planted.rs`).

Five re-reads each found a way past the scan. Three stay open:

- A folder that already holds a `HEAD` (a committed file named `head`, a test's bare
  repository such as `fixtures/x.git/`) can be given a `config` in place, or moved out and
  back with its inode; the scan knows what it found by place and inode.
- A process a command left running (`setsid`) can swap folders while the scan reads, or plant
  after the run's last command, when nothing reads the folder again.
- A link in the run's folder to a repository in a temporary folder (found by the M4
  review, 2026-12-19): the sandbox lets a command make one, and the scan neither follows nor
  flags a link outside the folder's own `.git`, nor reads the temporary folders, so the
  repository can be made after the link. `cd` into it, as your prompt's `git status` or an
  editor does, runs what its `config` names. Forge's git is walled, and git itself refuses
  a submodule reached through a link; your own git there isn't. Closing it would mean
  moving out new links that lead outside the folder, dangling ones too.

## Decision

- **Forge's own git runs walled** wherever a sandboxed bot may have written: around its
  commands, and for every `/git restore`. A Seatbelt profile of its own
  (`platform/sandbox/walled.rs`) lets it write only the run's folder and the repository its
  `.git` is or names, as Forge reads them, not as git finds them; start only git (the `git`
  on `PATH`, its real path, and its exec path), so no filter, driver, alias or pager a
  config names starts; reach no network; and read nothing of Forge's data but the run's
  folder. The sandbox's rules on git hold for it too, even through a link a bot moved in: in
  the folder no other repository (`.git`, a `HEAD` file); in the repository only what git
  writes as it works (`GITS_OWN`) and its own snapshot index, not hooks, config or another
  store of objects. A worktree Forge made is removed by Forge, folder by folder without
  following a link, not by `git worktree remove`, which a process a run left running can
  lead to delete files outside; and of what your repository keeps of worktrees, only the
  folder in the project's own `.git/worktrees` (not where git, led by a broken `HEAD`,
  would look) that git's own record names as that one goes, not by `git worktree prune`.
  Both are reached a folder at a time from `/`, none a link (`platform/beneath.rs`), by
  the real path forged finds for its data folder as it starts, never found again through
  links a bot may have put above it. A tree deeper than 16 folders is moved up before it's
  removed, and a folder is listed 1024 names at a time, so no tree runs forged out of open
  files, stack or memory; three removals go on at once at most, and each stops after a
  minute, leaving what's left (a process adding to it) for the sweep. No git setting stops git going into a nested repository's config, above a broken
  `.git/HEAD`, or through links moved into `.git`: the wall does, whatever git reads.
- **Forge guarantees its own git.** Around a sandboxed bot's command, forged's git (finding
  the repository, the snapshot before a git write, the settings it reads to disarm) runs at
  the run's root, never in the folder the bot chose, and runs no hook, whatever the bot's
  `hooks` says. A sandboxed bot's git runs only in the run's own repository: in a folder
  inside the run's folder that holds a `.git` or a `HEAD` that isn't a folder, in any case,
  found by name without running git there, it's refused. The file tools write no `HEAD`.
- **The scan stays, as a check, not a wall.** It moves out what's new and stops the folder on
  what it can't read or move, so a plant lives at most until the next command in most cases.
  Git you run yourself in a run's folder (or your editor's, or your prompt's) may still obey
  a plant; the spec says so.

## Why a wall

A re-read of the guarantee (2026-12-18) found three ways forged's git, run at the root,
still left the run's folder, each by git itself: down into a nested repository, whose
config's filter `add -A` and `status` run; up past a `.git/HEAD` a bot broke, to an
enclosing repository; and out through links moved into `.git/refs`, `.git/logs` or
`.git/objects` inside a whole folder. No git setting stops the first for `add -A`.

## Open

- forged's git at a project's own path isn't walled: `see_branches` and the pull-request
  fetch with the token (which needs a shell, a helper and the network), `has_commit`,
  `origin`, the trust checks (`committed`, `common_dir`), `last_commits`, the automations'
  `branches` and `moved`, and `worktree add`. In a worktree run the bot can't write the
  project; where a sandboxed bot works in your own checkout (`sandbox = "always"`), the
  project is its folder. Most of these only read; the fetch writes objects, `worktree add`
  a worktree.
- Unwalled, forged's git is the first on your login PATH outside the temporary folders
  (`git::absolute_path`): where a sandboxed bot works in your own checkout and your PATH
  names a folder inside it, the `git` there is the bot's, and the token's fetch would go to
  it. Walled git skips the folders it may write; the unwalled calls should skip every
  project's folder too.
- Around an unsandboxed bot's command (an interactive run, `sandbox = "never"`), forged's
  git isn't walled, in a folder an earlier sandboxed run may have written; the plant scan
  doesn't run there either. Walling every git of Forge's by default, with
  callers that write naming what, would close this list for good.
- What git a walled call may start is read once per `git` (`git --exec-path`): after
  `brew upgrade git`, walled git fails until forged restarts (it fails closed).
- In a folder of yours inside a larger repository, Forge's git can't save a snapshot
  walled (the repository is above the folder), so a sandboxed bot's git writes there are
  refused.

## Options not taken now

- Running bots' commands as a macOS user of their own, so forged can stop every process of a
  run before it scans and when the run ends: closes the leftover process; needs a user made
  with admin rights and a helper to start commands as it.
- Refusing sandboxed runs where the folder already holds a `HEAD` outside `.git`: closes the
  existing `HEAD`; refuses projects whose tests carry bare repositories.

Neither alone closes both. Both are listed in PROGRESS.md's follow-ups.

## Consequences

Forge's snapshots, restores and fetches in a run's folder don't depend on the scan. A bot
can't run git in a test's fixture repository while sandboxed. You shouldn't run git in a
run's worktree under Forge's data while a run that may have left a process is going.
