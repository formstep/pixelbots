# 22. First launch suggests starter bots from what the repo holds

Archive note (card #255): the terminal drawings named below are preserved at commit `5316268a`.
Read one with `git show 5316268a:docs/design/Launch.html`. The decision's text is unchanged.

Date: 2026-12-19 · Status: accepted for 0.x, may change (Onur, 2026-12-22, with `candidate/0.1`).
The form and its suggestions are superseded by ADR 51 (card #134); what the bots Forge ships may do stands.

## Context

Spec §13.1: Forge opens straight into `#all` with no bots yet, and forge interviews you. With
your OK it reads the project repo (languages, frameworks, size, tests, CI), asks what the
bots should help with, and suggests bots from the built-in `starter` template, each with its
job and main permissions; bots you don't seem to need start unticked, with the reason. You
tick the ones you want, adjust permissions (`p`) and add them, or `/install` a template
instead; then the new bots set themselves up one at a time (§6.3). §5 says the suggested bots
are ordinary bots defined by files, shipped as the built-in `starter` template. The mockup
(`docs/design/Launch.html`) shows nine: lead, domain-expert, designer, developer, qa,
reviewer, ops, retro-bot, and architect unticked ("add later if the codebase grows").

The spec doesn't say who reads your answer and the repo to make the suggestions (Forge calls
no model API; a bot's run is a Claude Code session on your subscription), where the bots you
add are written, what `forge factory init` writes now that first launch adds the bots, or
which folder "the repo" is. The runs table lists an `onboarding` run mode, which nothing
uses yet.

## Decision

- **Suggestions are a pure function of what Forge reads, not a model's.** Forge reads the
  repo with your OK and says what it found in its own words; what you answer is matched
  against what each starter bot is for. Each suggestion carries its reason, from Forge's own
  table of rules (`forge_core::launch`). No run starts, nothing leaves the Mac, and nothing
  is spent before you have a team. A model-run interview (the `onboarding` run mode) can
  replace the rules behind the same seam later.
- **Reading the repo is bounded and asked for first.** Nothing in the folder is read before
  you say yes, nor after you say no: before asking, Forge only checks where the folder is
  (that it exists, isn't your home, `/` or the factory's, and has a `.git` above it), so as
  not to ask about one it wouldn't read. Forge reads names and a few known files (`Cargo.toml`,
  `package.json`, CI config): a fixed depth and count, no link followed, nothing past a size.
  The repo's folder names reach Forge's sentences as a template's words do: one line,
  closed up, escaped.
- **"The repo"** is the factory's project, if one is linked (`forge project link`), else
  the folder the TUI was started in. Forge names it before you say yes, and reads only the
  folder your yes was to: one linked after you said yes isn't read on it. It isn't read if
  it's your home folder, `/`, in the factory's folder or in no repository: then Forge says
  so before it would ask, doesn't ask, and suggests from your answer alone.
- **The conversation is the TUI's.** Forge's lines and your answer are a form in `#all`
  while the factory has no bots, like `/install`'s; they aren't stored as messages, and
  nothing is kept if you leave: the next `forge` asks again, as nothing was read or
  written. While it's open the form takes your keys, as
  `/install`'s does (`/` still opens commands, and `esc` leaves it). `/starter`
  opens the form again in a factory that has bots; those it has are shown, never added.
- **The `starter` template is files**, in the §13.2 layout, built into forged. The bots you
  tick are written to the factory's own `bots/<id>/` (with `#retro` for retro-bot), as
  `forge factory init` wrote its bots so far; they aren't a template you installed, so
  `forge.lock` doesn't list them. A starter bot carries no MCP rule (the loader refuses one
  for a server the factory lacks): designer and qa say they'd use the browser, and ops says
  it needs Sentry, which you connect when it's there (M7).
- **`p` narrows** a ticked bot as it narrows a template's (ADR 21): your `bot.toml` is taken
  only if nothing but its `[permissions]` differs and they let the bot do less. forged
  checks it again when you add, trial-loads the factory with the bots, writes them and
  trusts what it wrote, as installing a template does.
- **`forge factory init` writes no bots**, as §13.1 has it; `--bots <ids>` (or `--bots all`)
  writes those starter bots at once, for scripts, tests and a quick start without the TUI.
- **What the starter grants.** developer edits files and commits on its own branch without
  asking, and asks before pushing; lead makes cards without asking; designer and qa
  ask before editing files or committing; reviewer, domain-expert and architect ask before
  editing files and never commit; ops and retro-bot only read. None has a command rule, so
  each asks before every command until you give it one.

## Consequences

- First launch works with no Claude Code login and costs nothing; its suggestions are only as
  good as the rules, which are Forge's code and tested.
- The starter's files are reviewed like any change to what bots may do.
- Scripts and docs that relied on `factory init` writing four bots pass `--bots`.
