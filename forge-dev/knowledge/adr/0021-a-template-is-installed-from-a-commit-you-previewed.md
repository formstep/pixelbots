# 21. A template is installed from a commit you previewed

Date: 2026-12-19 · Status: proposed (M6); fills in what spec §13.2 and the end of Appendix B
leave open, and installs files that decide what bots may do, so Onur's to accept or change

## Context

Spec §13.2: a template is a folder in any Git repo (`template.toml`, `bots/`, `skills/`,
`channels.toml`, `automations/`). `/install <git url>` fetches it pinned to a commit, shows
everything it would add with the full text of every file, lets you adjust permissions, and
copies it to `templates/<name>/` in the factory, uncommitted, with its automations switched
off. Names that clash are refused with a suggestion to rename; templates never hold secrets
and can't grant anything beyond what you approve at install. The end of Appendix B:
`forge.lock` records each template's source URL, commit and file hashes; ids are namespaced
internally (`<template>/<bot>`) and shown by their short name when unique; updating shows a
three-way diff as a proposal.

The spec doesn't say how a template inside a repository is named, which URLs and credentials
a fetch may use, what makes "switched off" hold on a teammate's Mac (the factory is shared
through Git, but whether an automation runs is kept per Mac), or what installing trusts.

## Decision

- **Where from.** `/install <url> [<folder>] [--at <ref>]`: the repository, the template's
  folder in it (its root if none), and a branch, tag or commit (its default branch if none).
  forged resolves the ref to a commit once, at preview; everything after is that commit.
  The URL is `https://` or a local repository (`file://` or a path); not SSH, and no
  credentials: no credential helper, no prompt, never your GitHub token. A private template
  is cloned by you and installed from the local path.
- **How it's read.** From `https://`: fetched into a new bare repository under Forge's data,
  never the factory, `git fetch --depth 1` of that one commit, with no hooks, no submodules,
  no tags, only the `https` protocol, and a time and size limit; the copy is dropped once read.
  From this Mac: read where it is, not fetched, by a git walled as Forge's own git is walled
  where a bot wrote (ADR 11), but writing nothing at all. Either way git gets nothing of
  yours (no `HOME`, global or system config), fetches no object a repository lacks (a
  promisor's), replaces no object (`refs/replace`), and nothing is checked out: forged reads
  the commit's tree (`ls-tree`, `cat-file`).
- **What it may hold.** Only the layout of §13.2: `template.toml`, `channels.toml`,
  `bots/<id>/bot.toml` and `bots/<id>/system.md`, `skills/<id>/…` and
  `automations/<name>.toml`. Anything else is refused by name, as are links, submodules, a
  path that isn't UTF-8, a file over 1 MB, more than 500 files or 16 MB in all. A file that
  holds a secret Forge keeps, or text shaped like a key Forge redacts (`ghp_…`, `sk-…`), is
  refused (templates never hold secrets). So is a file holding what a screen shows otherwise
  or not at all, since a preview shows the text and a bot reads it as it is: a control
  character but a tab, a line break, or a carriage return before one; a bidirectional control;
  a character drawn as nothing (Unicode's format characters such as U+200B and U+FEFF, the tag
  characters U+E0000–E007F, which can spell text a model reads and you don't, the supplementary
  variation selectors, the Hangul fillers). Zero-width joiners and non-joiners stay, as emoji
  and some scripts need them.
- **`template.toml`.** `[template]` with `name` (a slug: its folder under `templates/`),
  `author`, `version`, `description`, and `[requires]` with `forge` (the oldest Forge it runs
  on; a newer one is refused) and `mcp` (server names, shown, each with whether the factory
  has it; one it lacks doesn't stop the install, but a template bot's rule that names it is
  refused at preview as any bot's rule for a server not in `mcp/servers.toml` is).
- **Names.** A template's bot, skill, channel and automation keep their ids. One that clashes
  with the factory's or another template's is refused at preview and at load, naming the other
  and suggesting `<template>-<id>`. The internal `<template>/<bot>` ids of Appendix B aren't
  built: with clashes refused, every short name is unique, and an id with a `/` would reach
  every place a bot's name is a folder, a branch or a mention.
- **The preview** shows the commit, every bot with its permissions as they'd be in force (its
  own `[permissions]`, which a factory policy can only narrow, and any grant this Mac kept for
  a bot of its id, which it would have too), the
  channels, skills, automations and MCP needs, and the full text of every file, all as text
  from outside: each line of a file after a gutter (`│`) no line of Forge's has, so none can
  pass for Forge's own, such as the command that installs. Installing takes the preview's commit and file
  hashes: if the fetched files differ, nothing is written.
- **Adjusting permissions (`p`)** opens a bot's `bot.toml` in your editor before install;
  what's written is what you saw. forged takes what you save only as a narrowing
  (`forge_core::config::narrowed`): nothing but its `[permissions]` may differ, and they may
  only let the bot do less, as the rules decide. A mode moves only toward `never` (a board
  action the template left out, which is `never` for Ready and briefs, stays out); the
  sandbox only toward `always`; an `env` name or a secret's command only goes; a `never` rule
  stays, or one that covers more takes its place; an `always` rule stays, goes or gives way
  to one that covers less; and an `ask` rule, which decides nothing an `always` doesn't,
  comes and goes. MCP rules are read the same way (one with no `tools` covers every tool).
  Anything wider is refused with every way it widens, and nothing changes. The preview then
  shows the bot's permissions line by line against the template's (`−` and `+`), to be read
  to its end again, and installing checks the narrowing again. Widening is your own edit
  afterwards, as any change to a bot. With several bots `p` takes the bot's number (1–9).
- **`forge.lock` keeps the template's hashes**, as fetched: the preview's digest is of them,
  and a bot you narrowed is your first change to the template, as a team rule you accept for
  its bot is later. Nothing compares the lock with the files when the factory loads; an
  update (not built) tells your changes from upstream's by the lock's hashes.
- **The CLI** installs in two steps: `forge template preview <url> [<folder>] [--at <ref>]`
  prints it all and the exact `forge template install … --commit … --digest …` that installs
  that; a template that can't be installed exits non-zero with no command. A path on this Mac
  is made absolute and plain in the client. It doesn't narrow: `p` is `/install`'s, as §13.2
  has it; a bot installed from the CLI is narrowed by editing it after.
- **The TUI's `/install`** shows the same preview inline in the chat, where an ask's card
  goes, and settles like one (not over a draft, no key for 400 ms). `⏎` installs only once
  the form has been read to its end: every bot, permission, channel, skill, automation, MCP
  need and file path in it was on screen. A file's text is on screen only if you press `v`,
  as §13.2 has it ("one key away"). The template's words in Forge's lines have one space
  between them, and a row they wrap onto hangs a column in, so none starts where a line of
  Forge's does; a path that isn't ASCII is said escaped.
- **Installing** writes `templates/<name>/` and `forge.lock` together, uncommitted, and
  trusts the guarded files it wrote on this Mac, as a form you filled in would (§8.6): you
  approved them at install. A teammate who pulls the commit trusts them as any other change.
- **Switched off.** An automation in `templates/` is off on every Mac until you switch it on
  there: its switch starts at `off`, not `on`. So a teammate's Mac doesn't run it on pull.
- **`forge.lock`** lists each installed template: `name`, `url`, `folder`, `commit`, and each
  file's SHA-256. A template already installed is refused for now; updating (the three-way
  diff) comes later.

## Consequences

- Templates load from `templates/<name>/` beside the factory's own files: a bot there is a bot
  like any other, its folder `templates/<name>/bots/<id>/`, its guarded files guarded. A
  folder there with no `template.toml`, or whose `template.toml` names another folder, doesn't
  load.
- What you change for a template's bot goes in your copy: a rule you share with the team in
  its `bot.toml`, a skill change you accept in its `skills/`, a channel you change in its
  `channels.toml`. Updating will show those as yours in its three-way diff. `#all` is the
  factory's: a template can't define it, and a new channel can't take a template's name.
- Whether an automation runs is kept per Mac by its name. A Mac that still keeps a switch for
  an automation of the same name the factory once had (one you deleted) starts the template's
  as that one was. Installing switches each of the template's automations off on the Mac that
  installs it.
- An automation you never switched on that you start by hand and that fails, however often,
  stays off rather than switching itself off.
- A template from an SSH-only or private host needs a local clone first. Its path on this Mac
  is what `forge.lock` records as its URL, in a file the team shares.
- A local repository isn't fetched because git would start the other end
  (`git-upload-pack`) through a shell under that repository's own config, which may name any
  program; reading it in place, walled, leaves git nothing to start but itself. Its
  `.git/objects/info/alternates` may still point elsewhere on this Mac: Forge's data is
  walled off, anything else you can read is read as yours.
- A preview finds what a template would do with the loader forged runs on, not a second
  set of checks: what the loader reads in the factory is copied under Forge's data with the
  template in it, and loaded with the versions in force plus the template's guarded files.
  A factory that doesn't load gets no template.
- Installing writes the folder, then `forge.lock`, then trusts and switches off in one
  transaction: a crash between leaves files nobody trusted, which the next load asks you
  about, never trust in files that aren't there.
- The size limit is checked while git fetches, by the bare repository's size on disk every
  tenth of a second, and once more when it ends; a fetch over it is stopped with all it
  started.
- Until updating is built, a newer version means removing the old one by hand.
