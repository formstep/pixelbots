# 59. Codex for dogfood

2026-12-27 · Proposed for dogfood only, following ADR 57

Onur wants existing card work to continue on GPT-6.1 Sol when Claude runs out.
The operator selects a model in chat. A file in the daemon's data directory
keeps the selection per factory. A checkout cannot switch the subscription.
Claude Code remains the default.

Codex CLI 0.180.0 runs an app server over private pipes. Forge clears the
environment except for login paths and basic user settings, forces ChatGPT
login and checks the account before creating a thread. It requests an ephemeral
thread with no environments, isolated dynamic tools, explicit instructions and
the run's tool schemas. It checks the isolation acknowledgement, instruction
sources, provider, model and thread id before sending the task. The isolation
flag is the CLI's guarantee about built-ins and MCP. There is no independent
enumeration. Project AGENTS.md goes through the ordinary file tools.

`[defaults] effort` in `forge.toml` goes with the turn, as it does to Claude Code. Left
out, Codex takes the one in your own Codex settings.

The pipe identifies the session. Calls must match the thread, turn and offered
tools and wait for the same run handler as Claude. The process group uses the
existing session cleanup. A fresh thread receives journal context on resume.
The stored Codex marker can never become a Claude session id.

Journal replay into every fresh Codex thread is capped at 256 KiB of UTF-8 text,
well below the app server's 1,048,576-character input limit. The task, people's
messages and the bot's own words stay whole; the oldest tool results are omitted
first, only until it fits. The newest eight tool results stay whole. A line says
older results were omitted, remain in the journal and can be read from their
sources again with Forge tools. Each retained result is attributed once to its call's
name and first 300 argument characters (marked when truncated), identifying its source.
That attribution counts toward the cap and is omitted with its result. The journal
itself is unchanged. The cap includes separators, speaker labels, that line and any
resume note; the note does not repeat
results already in the replay. If the required text alone cannot fit, the run fails
before starting a session and asks for a new run with a shorter task and summary.

A refused `thread/start` or `turn/start` reports Codex's reason and numeric error
code, never the request or the response's error data. Unexpected server requests
and mismatched response ids remain refusals. A run-start ask and a message preview
name the locally selected model, including an active per-bot pin, before falling
back to the factory's configuration, just as starting the run does.

A live Sol smoke run called list_kept_files and reported token usage. Scripted
responses exercise refusal before dispatch. The store tests cover replacing a
Claude quota timer exactly once. Codex failures currently end the turn as errors.
Claude's quota display and automatic reset scheduling remain Claude-specific.

Before general release verify hard-kill cleanup, long approval waits, managed
hooks and subscription terms, and add Codex quota handling and replay tests.
