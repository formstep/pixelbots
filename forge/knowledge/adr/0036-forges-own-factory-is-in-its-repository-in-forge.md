# 36. Forge's own factory is in its repository, in `forge/`

Date: 2026-12-23 · Status: accepted (Onur, 2026-12-23)

## Context

Forge is built by its own bots, so its repository is also the first example people see of Forge in
use. Onur asked on 2026-12-22 for what belongs to that (skills, knowledge, the design files) to be
in Forge's folder and not loose in the root, and why the folder was called `forge-dev`. That was the
factory's id, there to tell it from the `starter` bots Forge ships. As a folder's name it says
nothing to someone who opens the repository.

## Decision

- **The factory stays in the repository** and isn't one of its own in `~/factories/`, which is what
  Forge suggests for a new one. Its skills go with the code: `.claude/skills` links to them and
  `AGENTS.md` names them, so people and other coding agents work by the rules the bots do.
- **Its folder is `forge/`**, a name any project can use for its factory.
- **Its id stays `forge-dev`.** Data, history and `FORGE_FACTORY` go by the id, so nothing kept on a
  Mac changes but the folder's path.
- **`PRODUCT.md` and `DESIGN.md` stay in the root**, where impeccable makes them, designer reads them
  and ADR 30 has Files find them. `AGENTS.md` and `CLAUDE.md` stay there too: coding agents look
  nowhere else.

## Consequences

- Spec §22.1 and §22.2 name the new folder, and so does `never_paths` in `forge.toml`. A test fails if
  a path there names nothing anymore, since a moved one would silently protect nothing.
- A Forge that serves this factory has to be told its new folder. No command does that yet
  (`forge factory register` refuses the id from another path): close its TUI, which starts forged by
  itself, and stop forged; bring the checkout to the new folder, change the `path` in its `daemon.toml`, and start it. It then asks once whether to trust
  `forge.toml`, whose `never_paths` changed. If forged starts between those steps, it takes the files
  for deleted and asks about each, until the path is right.
