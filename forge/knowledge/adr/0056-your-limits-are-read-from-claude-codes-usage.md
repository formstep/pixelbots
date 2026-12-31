# 56. Your limits are read from Claude Code's own `/usage`

Date: 2026-12-25 · Status: accepted (Onur, 2026-12-25)

## Context

Bots run on your Claude subscription (ADR 6), whose limits all your use counts against, also outside Forge.
Forge said that a run waits for a limit, and never how near one is. Card #159 asks for that on the usage page.

Forge calls no model API and never reads Claude Code's credentials, so it can't ask Anthropic itself. Claude
Code can: `/usage` as the prompt of `claude -p` answers without a model call. In 2.1.353, where it was tried by
hand, that took about 5 seconds, and the answer's event had the limits as data in `usage_report.rate_limits.limits`.
That shape is experimental: Anthropic may change it without a word.

## Decision

1. **The source is `/usage`**, asked of Claude Code in a session of forged's own. Forge reads the data and never
   the text meant for people.
2. **The session is code that limits bots.** It has no tools, no MCP server, no settings, hooks or plugins of
   yours or a project's, no bot's words, no input, and one fixed prompt. It runs in an emptied folder only you can
   open, without `ANTHROPIC_*` and `CLAUDE*` variables. Its first event is checked before its answer is read: a
   tool, an MCP server, a plugin that isn't Claude Code's own, an API key, or a list it leaves out ends it. It gets
   30 seconds and 1 MB of output, and its process group is killed with it.
3. **It lacks one flag of a run's session**, `--disable-slash-commands`, because `/usage` is such a command.
   Without setting sources there are none of yours to run.
4. **The answer is input from outside.** One row that isn't understood refuses the whole report, since half of
   it would look like all of it. Names are cleaned and cut, and a kind Forge doesn't know shows its own words.
5. **Only the limits are kept:** each one's name, percent and reset time, in memory. The account, the cost and
   extra credits are neither kept, logged nor sent, and why it can't be read is said in Forge's own words.
6. **It's read while somebody looks,** at most every 5 minutes, also after a failure. Whoever asks gets
   what's kept at once, with its time.
7. **On the wire** it's `usage.limits`, for the whole Mac and not one factory, with a list of providers: each
   has a name, its rows and when they were read.
8. **A paired phone may not call it** until the relay's spec lists it (card #160). A bot's session can't either.

**Codex, since 2026-12-31** (card #286): bots run in Codex too, so its limits stand beside Claude's. They're
asked of `codex app-server` (`account/rateLimits/read`), which Forge already starts for a run, on your ChatGPT
login alone, in an empty folder of its own. No thread is started: without one there's no model, tool or MCP
server to check for. What holds for Claude's answer holds for this one: whole or not at all, in memory only,
nothing of your account, plan or credits. Codex has a part only once it said that it's signed in with ChatGPT,
and loses it, with its older numbers, once it isn't. Each is read by itself: one that fails leaves the other's.

## Tests

- each thing the session refuses, by itself, and that a run's session starts as before
- a session that's late, silent, stopped, or leaves a child behind
- a report that's missing, changed, too long or odd
- no account, cost or credits in the log, the database, forged's files or the answer
- a bot's session and a paired phone that call `usage.limits`

They use the fake `claude`. The real one is asked only by a test you start yourself:

```sh
FORGE_LIVE_CLAUDE=1 cargo test -p forged --test scenarios -- --ignored --nocapture live_claude_code_says
```

## Consequences

- The fake's answer is written from what was tried by hand. That the real Claude Code takes these flags
  together, and answers `/usage` with them, is shown only by the test above.
- When Anthropic changes the shape, the page says "can't be read" until Forge is changed. Runs aren't touched:
  they still wait for a limit as in ADR 6.
- After forged restarts, the page starts at `loading…`.
- Numbers can be 5 minutes old, and older when they can't be read. Over 10 minutes the page says of when they are.
