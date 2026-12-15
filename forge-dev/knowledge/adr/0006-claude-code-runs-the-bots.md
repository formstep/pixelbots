# 6. Claude Code runs the bots, with Forge's tools; no model APIs

Date: 2026-12-15 · Status: accepted (Onur) · Supersedes [0004](0004-openrouter-instead-of-xai.md)

## Context

Onur wants bots to use the subscriptions he already pays for, starting with Claude, instead
of API keys billed per token, and asked to remove OpenRouter. The spec (§12) had Forge run
its own agent loop against an OpenAI-compatible API. A Claude subscription is usable only
through the official Claude Code CLI, which runs its own agent loop and keeps its own login.

Forge's safety model (§8) lives in its tools: every command goes through the command parser
and the git safety net, every file action through the workspace and the stale-write check,
every call is journaled, and anything not allowed waits for you. Claude Code's own tools
(Bash, Edit, …) would bypass all of that.

## Decision

- **A run is driven by an agent runtime.** forged starts, resumes and stops a run's session
  through one interface; the run, its budgets, journal and asks don't know which runtime it
  is. Claude Code is the only real runtime. Forge's own loop stays only to drive the fake
  model in tests.
- **Bots work with Forge's tools only (Onur's choice).** forged launches
  `claude -p --output-format stream-json` with its built-in tools off (`--tools ""`), only
  Forge's MCP server (`--strict-mcp-config --mcp-config …`, `--allowedTools mcp__forge__*`),
  no settings, hooks, plugins, skills or `CLAUDE.md` of yours (`--setting-sources ""`,
  `--disable-slash-commands`, Forge's own `--system-prompt`), nothing that could prompt
  (`--permission-mode dontAsk --permission-prompts none`), in the run's workspace. If the
  session's first event lists any tool that isn't Forge's, forged stops it.
- **Forge's tools reach forged through a per-run token.** Claude Code starts Forge's MCP
  server as a child (`forge mcp`), which talks to forged over its socket with a token made
  for that run alone. A wrong token, another run's or a finished run's is refused; a bot's
  tool calls are never taken as yours.
- **Every tool call takes the path it takes today**: decided, journaled, asked about,
  run, redacted. An ask holds the call open until you answer. If forged dies, the session
  resumes with `--resume`, and a call that was running is reported as outcome unknown.
- **Login stays with the CLI.** Forge never reads Claude credentials. It launches `claude`
  with your login environment minus `ANTHROPIC_API_KEY`, `ANTHROPIC_AUTH_TOKEN`,
  `ANTHROPIC_BASE_URL` and `CLAUDE*` variables, so the subscription is used, never an API key.
  `claude auth status` says whether you're logged in.
- **The CLI and its options are per-Mac.** Which `claude` runs comes from your PATH or
  `local.toml`, never from factory files (as 0004 fixed base URLs). A bot may name a model;
  no other provider option is read.
- **A usage limit makes the run wait** (`waiting: provider`, §7.2) rather than fail.
- **Removed:** forge-llm's HTTP providers (`openrouter`, `openai`, `deepseek`, `xai`, `ollama`,
  `llamacpp`) and the API-key secrets for them.

## Consequences

- Session transcripts are Claude Code's, under `~/.claude/projects/`; Forge keeps its own
  journal and events as before.
- Tests run against a fake `claude` executable that replays scripted tool calls through the
  same MCP path. Tests with the real CLI are opt-in (`FORGE_LIVE_CLAUDE=1`) and never part of
  the normal gate, because they spend your subscription.
- Other agent CLIs (Codex, Gemini) can be added as runtimes later behind the same interface
  if they can run with only Forge's tools.
- Anthropic's terms limit offering claude.ai login inside third-party products. Forge only
  launches the official CLI on your own Mac with your own login; distributing Forge to other
  people needs that checked first.
