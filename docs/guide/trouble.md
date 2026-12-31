# When something goes wrong

## Start with `forge doctor`

```sh
forge doctor
forge status
```

`doctor` checks what Forge needs and says what to fix: that its data folder and socket are
yours alone, that forged runs as a login item, what your login environment gives commands, that
each factory loads, that Claude Code is installed and logged in, and that Google Chrome is
there for the browser. It also says when the forged that runs is another build than your
`forge`, as after an upgrade until forged is restarted; the TUI's footer says so too. It exits
non-zero when a check fails. `/doctor` in the TUI shows the same.
`status` shows forged's version, its factories and how many runs are going.

A factory that doesn't load says why in both. Check its folder for every problem at once, fix
them, then load it again:

```sh
forge factory validate ~/factories/acme
forge factory reload
```

A fix you made by hand may wait for your yes, as every change to those files does
([asks](asks.md)): `validate` reads the folder, and forged only what you trust. `reload` then
says which change waits and how to apply it.

## The daemon

forged starts by itself: `forge` starts it when it isn't running, and on macOS it's a login
item, started each time you log in.

```sh
forge daemon restart
forge daemon stop
forge daemon install
```

`restart` suspends running runs, and they go on by themselves when forged is back. `stop` waits
until forged has ended, which can take a minute or two while runs reach the end of a step; the
next `forge` command starts it again, and a TUI that's open waits for it. `install` sets up the
login item if `forge doctor` says forged wasn't started by launchd; `uninstall` removes it. A Forge
you keep apart with `FORGE_NO_LAUNCHD` refuses both: a Mac has one login item, the Forge's you use.

## Runs

```sh
forge runs
forge run show 12
```

`show` prints a run's journal: every model turn and tool call, with how each ended. In the TUI,
`runs` in the factory's `activity` lists them; `log` there shows every event, and `f` searches it. `forge
watch` prints events as they happen.

**A run waits.** It's `waiting` for your answer to an ask (`permission`), for more budget
(`budget`), for another bot's answer (`question`), or until your Claude subscription's usage
limit resets. Answer what's in Waiting (`forge approval list`). A usage limit needs nothing: the
run goes on by itself once it resets, also if Forge was restarted meanwhile. With `go on after a
limit` off in the settings it asks you first (`go_on`): press `y` in Waiting, or `forge run
resume 12`. Forge sends one macOS notification when those runs come to ask, across all
factories, and doesn't repeat it after a restart.

Signed Claude Code in to another account? `forge run resume 12` starts a run now even while it
still waits for the old limit's reset. In the terminal, open Runs and press `r` (`go on now`).
The old timer won't start it twice; if it reaches the limit again, it waits again.

**Claude Code doesn't start.** A run is `waiting` for `start` when Claude Code was started and
has said nothing for a minute. macOS may be holding it to ask you about it, as it can after an
update of Claude Code: look for its window, also behind others and on other desktops. The run
goes on by itself once Claude Code starts, and the time it stood still doesn't count towards its
budget. If there's no window, run `claude` in a terminal to see what it says.

**A bot says it has no tools of an MCP server.** Forge couldn't list them, or you haven't OK'd
them. `forge mcp test <server>` starts the server and says what went wrong, and `forge approval
list` shows an ask about it that waits ([MCP servers](connections.md#mcp-servers)).

**A run failed.** `forge run show 12` says why. Ask the bot again, in its chat or by moving its
card back into Ready.

**A run was cut off.** If forged was killed or your Mac lost power while a run was going, the
run is `interrupted` and waits for you in the TUI's Waiting. `forge approval list` shows it too,
after the asks, with the two commands that answer it:

```sh
forge run resume 12
forge run discard 12
```

`resume` goes on from the last saved step; Claude Code is told what became of the calls it had
made. A tool call that had started when forged stopped is marked "outcome unknown" and is never
run again by itself: `forge run show` says which, so check what it did before asking for it
again. A run stopped by a clean shutdown (`suspended`) goes on without you.

Stop a run that's going wrong:

```sh
forge run cancel 12
```

Or write `stop` in the chat it's in: that ends every run there, and `@docs-writer stop` only
that bot's. A workflow goes on; Forge's line says how to stop it.

A command a bot started isn't stopped if forged itself is killed (not built yet): after a
crash, look for a stray `cargo` or `npm` before you start again.

## Where Forge keeps things

| What | Where |
|---|---|
| forged's data | `~/Library/Application Support/forge/` |
| one factory's runs, messages, cards and memories | `factories/<id>/forge.db` there |
| copies of it, one a day, the last seven | `factories/<id>/backups/daily-<date>.db` there |
| this Mac's folders, personal grants and how many bots work at once | `factories/<id>/local.toml` there |
| workflow runs' worktrees | `factories/<id>/worktrees/` there |
| the TUI's display settings | `tui.toml` there |
| forged's log | `~/Library/Logs/forge/forged.log`, older parts in `.1` to `.3` |
| secrets and MCP connections | the Keychain |

Your factory's own files stay in its folder, in Git. With `FORGE_HOME` set, everything above
is under that folder instead, the log in its `logs/` and secrets in files there, which is how
to try Forge apart from the one you use every day.

**To go back to a day's copy**, put it in place of `forge.db`, as
[going back to an older build](installing.md#go-back) does with the copy from before an upgrade.
What happened since that copy was made is only in the database you put aside. Deleting a project removes
the copies made before it, and leaves one new one. The copies are on
the same disk as the rest, so they're no replacement for backing up your Mac.
