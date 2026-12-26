# 6. Claude Code runs the bots, with Forge's tools; no model APIs

Date: 2026-12-15 · Status: accepted (Onur) · Supersedes [0004](0004-openrouter-instead-of-xai.md)

Amended the same day: an ask holds the session's call open instead of stopping the session,
which is now the fallback; building it showed the fallback is needed either way, and holding
the call gives the model its real result.

Corrected on 2026-12-26 (card #177): it said that forged drives a run "through one interface",
whatever the runtime. There never was one.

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

- **A run is driven by an agent runtime.** Claude Code is the only one, and forged starts,
  resumes and stops a run's session by calling its module (`runs/claude.rs`); there's no
  interface for others. The run's budgets, journal and asks know none of its formats. The
  fake model in tests drives a fake `claude`, so Forge has no agent loop of its own.
- **Bots work with Forge's tools only (Onur's choice).** forged launches
  `claude -p --output-format stream-json` with its built-in tools off (`--tools ""`), only
  Forge's MCP server (`--strict-mcp-config --mcp-config …`, `--allowedTools mcp__forge__*`),
  no settings, hooks, plugins, skills or `CLAUDE.md` of yours (`--setting-sources ""`,
  `--disable-slash-commands`, Forge's own `--system-prompt`), nothing that could prompt
  (`--permission-mode dontAsk --permission-prompts none`). It runs in an empty folder of
  the run's own, never the workspace: a bot can write `.claude/` or `.mcp.json` files there.
  If the session's first event lists any tool or MCP server that isn't Forge's, or says it
  uses an API key (`apiKeySource` other than `none`), forged stops it.
- **Forge's tools reach forged through a per-run token.** Claude Code starts Forge's MCP
  server as a child (`forged mcp`, the daemon's own binary), which talks to forged over its
  socket with a token made for that session alone. The token is in the server's environment
  (macOS doesn't show another process's environment), from a config file only you can read,
  never on a command line. A wrong token, another run's or a finished session's is refused,
  and a token reaches the run's tool calls only: a bot's calls are never taken as yours.
- **Every tool call takes the path it takes today**: decided, journaled, asked about,
  run, redacted. An ask, or a budget the call reaches, holds the call open: the run gives its
  slot back and waits, its session and token alive, and your answer goes to the session, whose
  model gets the call's real result. If the session ends first (forged stops, or the session
  dies), the run waits on as before: your answer runs the call and resumes the session
  (`--resume`) with a note giving its result, since Claude Code records the cut-off call as
  interrupted. If forged dies, the bridge kills the session's process group (it would
  otherwise keep waiting on its call) and the run resumes the same way; a call cut off while
  it ran is reported as outcome unknown, as before. Each model message is a model-call step.
- **Login stays with the CLI.** Forge never reads Claude credentials. It launches `claude`
  with your login environment minus `ANTHROPIC_API_KEY`, `ANTHROPIC_AUTH_TOKEN`,
  `ANTHROPIC_BASE_URL` and `CLAUDE*` variables, so the subscription is used, never an API key.
  `claude auth status` says whether you're logged in.
- **The CLI and its options are per-Mac.** Which `claude` runs comes from your login PATH
  (or `FORGE_CLAUDE` where forged starts), never from factory files (as 0004 fixed base
  URLs). A bot may name a model;
  no other provider option is read.
- **A usage limit makes the run wait** (`waiting: provider`, §7.2) rather than fail.
- **Removed:** forge-llm's HTTP providers (`openrouter`, `openai`, `deepseek`, `xai`, `ollama`,
  `llamacpp`) and the API-key secrets for them.

## Consequences

- Session transcripts are Claude Code's, under `~/.claude/projects/`; Forge keeps its own
  journal and events as before.
- Tests run against a fake `claude` executable that replays scripted tool calls through the
  same MCP path, so every scenario, and every refusal, is tested on the path real bots
  take. Tests with the real CLI are opt-in (`FORGE_LIVE_CLAUDE=1`) and never part of
  the normal gate, because they spend your subscription.
- Other agent CLIs (Codex, Gemini) can be added as runtimes later if they prove what
  [0057](0057-what-a-second-provider-must-prove.md) asks, only Forge's tools first of all.
- Anthropic's terms limit offering claude.ai login inside third-party products. Forge only
  launches the official CLI on your own Mac with your own login; distributing Forge to other
  people needs that checked first.

## Checked with Claude Code 2.1.326

- With the flags above, the session lists only `mcp__forge__*` tools, `apiKeySource: none`
  (the subscription), no user plugins or hooks, and a `CLAUDE.md` in its folder is ignored.
- A killed parent doesn't end a session that waits on a tool call: `claude` keeps waiting.
- Killed with `SIGTERM`, its MCP server dies first and the call is recorded as an error
  (`Connection closed`); killed with `SIGKILL`, `--resume` marks it *outcome unknown*.
- An MCP call held 75 s returned normally; the per-call limit is `MCP_TOOL_TIMEOUT` in
  Claude Code's own environment or the server's `timeout`, at most about 24 days. Forge sets
  the server's `timeout`. A call is moved to the background (and the model goes on without
  its result) only with `CLAUDE_AUTO_BACKGROUND_TASKS` or while the session's input is open;
  Forge removes the first and closes the input after its message. A held call of 150 s ran
  normally with Claude Code 2.1.326.
- The first event lists Claude Code's own plugins as `path: builtin`; any other plugin could
  bring hooks, so a session that loads one is stopped.
