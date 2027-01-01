# Rename a bot

On the Mac that has the factory:

```sh
pixelbots bot rename reviewer code-reviewer
```

This changes its id and the name shown for its earlier messages and runs. Its memories,
face, cards, projects, notes, personal permissions and individual model choice come along.
Nothing starts, and nothing it may do changes. The old id stays reserved: a new @mention
using it says the current name, rather than forwarding work.

Choose an unused lowercase id. Finish the bot's queued, working and waiting runs, workflow
runs and open asks first. A bot session and a paired device cannot rename it.

Inspect the factory's Git diff afterwards. Pixelbots moved its folder, changed the bot
references in trusted settings, policies, routines and workflows, and carried explicit
@mentions and backticked ids in prose along. Bare words, front matter, URLs and code
blocks stay unchanged; the output lists files with references to check by hand. It did not
change command expressions, permission rules, skill ids, earlier message text or Git
commits, and did not commit or push the change. Links are never followed. Check linked files separately.

The planned factory must load before anything changes. A rename interrupted by a daemon
crash finishes before the factory loads again. Recovery requires the exact original or
already-moved files, personal grants and model pin, including their planned absence. If
any changed meanwhile, recovery stops: restore the named entry to its planned version,
then restart the service. Both ids stay barred from work, creation, proposals and asks until
the rename finishes. An intervening folder or pin is never replaced.

Check any references outside the factory separately, including project instructions,
external skills and scripts. Keep examples from past decisions and old test fixtures intact.
