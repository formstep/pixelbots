# 22. First launch suggests starter bots from what the repo holds

Date: 2026-12-19 · Status: proposed (M6); fills in what spec §13.1 leaves open, and adds
bots whose files decide what they may do, so Onur's to accept or change

## Context

Spec §13.1: Forge opens straight into `#all` with no bots yet, and forge interviews you. With
your OK it reads the project repo (languages, frameworks, size, tests, CI), asks what the
bots should help with, and suggests bots from the built-in `starter` template, each with its
job and main permissions; bots you don't seem to need start unticked, with the reason. You
tick the ones you want, adjust permissions (`p`) and add them, or `/install` a template
instead; then the new bots set themselves up one at a time (§6.3). §5 says the suggested bots
are ordinary bots defined by files, shipped as the built-in `starter` template. The mockup
(`docs/design/Launch.html`) shows nine: product-owner, domain-expert, designer, developer, qa,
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
  you say yes, nor after you say no. Forge reads names and a few known files (`Cargo.toml`,
  `package.json`, CI config): a fixed depth and count, no link followed, nothing past a size.
  The repo's folder names reach Forge's sentences as a template's words do: one line,
  closed up, escaped.
- **"The repo"** is the folder the TUI was started in, unless that's the factory's own
  folder or holds no repository: then Forge says so and suggests from your answer alone.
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

## Consequences

- First launch works with no Claude Code login and costs nothing; its suggestions are only as
  good as the rules, which are Forge's code and tested.
- The starter's files are reviewed like any change to what bots may do.
- Scripts and docs that relied on `factory init` writing four bots pass `--bots`.
