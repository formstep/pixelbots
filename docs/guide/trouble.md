# When something goes wrong

## Start with `pixelbots doctor`

```sh
pixelbots doctor
pixelbots status
```

`pixelbots doctor` checks your data folder, login service, factories and tools.
It reports missing dependencies and tells you if the command and service
come from different builds. The Mac app’s **About** page also shows service
checks. Use `pixelbots status` to see the service version, factories and active runs.

A factory that doesn't load says why in both. Check its folder for every problem at once, fix
them, then load it again:

```sh
pixelbots factory validate ~/factories/acme
pixelbots factory reload
```

If you edited a file by hand, Pixelbots may ask you to
[approve it](asks.md). The reload command lists any changes awaiting approval.

## The daemon

The service starts at login. To restart it, stop it or set up the login item, use

```sh
pixelbots daemon restart
pixelbots daemon stop
pixelbots daemon install
```

A restart pauses active work at the end of a step, then resumes it.
Stopping can take a minute or two. A later command may start the service
again. You can also choose **Start Pixelbots** in the app.

## Runs

```sh
pixelbots runs
pixelbots run show 12
```

`show` prints a run's journal: every model turn and tool call, with how each ended. In the Mac app,
Activity's "Every run" lists them. `pixelbots watch` prints events as they happen.

**A run waits.** It's `waiting` for your answer to an ask (`permission`), for more budget
(`budget`), for another bot's answer (`question`), or until your Claude subscription's usage
limit resets. Answer what's in Waiting (`pixelbots approval list`). A usage limit needs nothing: the
run goes on by itself once it resets, also if Pixelbots was restarted meanwhile. With `go on after a
limit` off in the settings it asks you first (`go_on`): choose "Go on" on the run, or `pixelbots run
resume 12`. Pixelbots sends one macOS notification when those runs come to ask, across all
factories, and doesn't repeat it after a restart.

Signed Claude Code in to another account? `pixelbots run resume 12` starts a run now even while it
still waits for the old limit's reset. The app's "Go on" on the run does the same.
The old timer won't start it twice; if it reaches the limit again, it waits again.

**Claude Code doesn't start.** A run is `waiting` for `start` when Claude Code was started and
has said nothing for a minute. macOS may be holding it to ask you about it, as it can after an
update of Claude Code: look for its window, also behind others and on other desktops. The run
goes on by itself once Claude Code starts, and the time it stood still doesn't count towards its
budget. If there's no window, run `claude` in a terminal to see what it says.

**A bot says it has no tools of an MCP server.** Pixelbots couldn't list them, or you haven't OK'd
them. `pixelbots mcp test <server>` starts the server and says what went wrong, and `pixelbots approval
list` shows an ask about it that waits ([MCP servers](connections.md#mcp-servers)).

**A run failed.** `pixelbots run show 12` says why. Ask the bot again, in its chat or by moving its
card back into Ready.

**A run was cut off.** If the service was killed or your Mac lost power while a run was going, the
run is `interrupted` and waits for you in the app's Waiting. `pixelbots approval list` shows it too,
after the asks, with the two commands that answer it:

```sh
pixelbots run resume 12
pixelbots run discard 12
```

`resume` goes on from the last saved step; Claude Code is told what became of the calls it had
made. A tool call that had started when the service stopped is marked "outcome unknown" and is never
run again by itself: `pixelbots run show` says which, so check what it did before asking for it
again. A run stopped by a clean shutdown (`suspended`) goes on without you.

Stop a run that's going wrong:

```sh
pixelbots run cancel 12
```

Or write `stop` in the chat it's in: that ends every run there, and `@docs-writer stop` only
that bot's. A workflow goes on; Pixelbots’ line says how to stop it.

A command a bot started isn't stopped if the service itself is killed (not built yet): after a
crash, look for a stray `cargo` or `npm` before you start again.

## Where Pixelbots keeps things

Run `pixelbots doctor` to find the data folder. Each factory keeps its database,
local settings and backups under `factories/<id>/`. Workflow checkouts live
in `worktrees/`. The team’s shared files stay in your Git repository.
Secrets and MCP credentials stay in the Mac Keychain.

Pixelbots keeps the last seven daily database backups on the same disk.
Deleting a project removes backups from before its deletion. Keep a separate
backup of your Mac and read the [rollback instructions](installing.md#go-back)
before restoring data.
