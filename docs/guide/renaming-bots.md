# Rename a bot

On the Mac that has the factory:

```sh
forge bot rename reviewer code-reviewer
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
then restart forged. Both ids stay barred from work, creation, proposals and asks until
the rename finishes. An intervening folder or pin is never replaced.

## This factory: operator's checklist for card 335

The card changes the descriptions, **not** the live ids or `forge/bots` folder names. Once
this build is installed, with the bots' runs and asks finished, the operator runs:

```sh
forge dogfood bot rename developer backend-developer
forge dogfood bot rename ios-developer app-developer
forge dogfood bot rename ios-designer app-designer
forge dogfood bot rename reviewer code-reviewer
forge dogfood bot rename qa tester
forge dogfood bot rename domain-expert glossary-keeper
forge dogfood bot rename retro-bot process-coach
```

`lead`, `developer-two` and `designer` keep their ids. Whether `designer` goes stays Onur's
decision. New factories' shipped bot names are already updated; existing factories are
not migrated automatically. Pending proposals made with the old shipped role names keep
exactly the same permission profiles.

The rename covers plain files inside the factory (`forge/bots`, `forge/skills`,
`forge/knowledge`, routines and workflows). These are outside it and need an operator's
check afterwards; update references where they name the current team, not historical
examples or tests of an older factory:

- Repository-root `AGENTS.md` (including its iPhone app ownership and development examples).
- `docs/HANDOFF.md`, `docs/PROGRESS.md` and other current operating instructions in `docs/`.
- App ownership notes in `apps/ios/PRODUCT.md`, `apps/ios/DESIGN.md` and equivalent project
  guidance, where present.
- Project `AGENTS.md` files, external skill/instruction links, kept project files and
  factory knowledge stored outside the repository. The rename does not edit those stores.

Search for each old id as a whole identifier. Do not blindly replace command patterns,
permission expressions, historical decisions, database fixtures or names of other bots
(such as `developer-two`).
