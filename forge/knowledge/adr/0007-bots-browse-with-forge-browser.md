# 7. Bots browse with `forge browser`; MCP servers are Forge's, shared by bots

Date: 2026-12-16 · Status: accepted (Onur)

## Context

The spec planned the browser as a Chrome MCP server that qa and designer call, and listed
MCP for M3: forged as the MCP client (stdio and remote with OAuth), passing each tool on
through its own MCP server. Since bots run in Claude Code (ADR 6), Onur asked whether
Forge still needs MCP for the browser, and whether anything could be simpler.

Three other ways were weighed:

- **Claude Code as the MCP client.** Third-party servers would go in the run's
  `--mcp-config`, and Forge would decide each call as Claude Code's permission host.
  - This is rejected. It ties a factory's servers to one runtime, where Onur wants a server
    set up once and used by chosen bots whatever runs them (Claude Code now, Codex perhaps
    later).
  - It also rests on undocumented parts of Claude Code: the control protocol's wire format,
    and hooks under `--setting-sources ""`.
  - It can't sign in to OAuth servers under `-p`.
  - Its first event lists tool names but not their schemas, so Forge couldn't ask again
    when a tool changes.
- **`claude --chrome`.** This drives your own Chrome, with your sign-ins. A tainted run
  could then reach your mail, GitHub or bank, so it is never used for bots.
- **Stdio-only MCP in v1, with remote servers and OAuth in 1.1.** This is rejected:
  many servers a factory would add (Linear, Notion, Sentry's hosted one) are remote and
  sign in with OAuth.

Orca drives an embedded browser through its own CLI, which agents learn from a skill. The
page stays up between commands, so element refs from a snapshot still hold. That fits
Forge, whose bots already run commands through its runner.

## Decision

- **Bots browse with `forge browser`** (spec §11). It is a command the runner runs inside
  forged:
  - It is never looked up on `PATH` and is never part of a pipeline or redirect, so it is
    ruled, asked about, journaled and redacted like any command (§8).
  - A run's first use starts a headless Chrome with a throwaway profile in the run's folder,
    never your profile. It stays up between commands and stops with the run.
  - Its commands are `goto`, `snapshot` (text plus `@e1` refs), `click`, `fill`, `press`,
    `viewport`, `screenshot` (a PNG in the workspace, which the bot reads), `console` and
    `eval`.
  - A page outside `localhost` is external content: reading it taints the run, and a
    tainted run asks before it opens one.
  - The built-in `browser` skill teaches the commands.
- **MCP stays as specified, and is Forge's**:
  - forged is the client, for stdio and remote servers with OAuth.
  - A server is set up once for the factory: `mcp/servers.toml`, with its credentials in the
    Keychain through `/connect`.
  - Bots reach its tools only through Forge's own MCP server, which offers a run the tools
    its bot's rules don't forbid. So any runtime that speaks MCP gets them.
- M3 becomes "MCP and the browser", estimated at 4 weeks instead of 3. Its usable-when
  screenshots with `forge browser`, not the Chrome MCP.

## Consequences

- No Chrome MCP server, and no browser state to keep alive behind a proxy. The browser is
  one more process group under forged, like a command's.
- Reading a screenshot needs Forge's read tool to return images.
- Browser tests need a headless Chrome on the machine that runs them, and pages the test
  serves on `localhost`.
- Treating `localhost` as the project's own page is a default. Pages there aren't external,
  so qa's end-to-end checks on the app it is testing don't taint a run.
