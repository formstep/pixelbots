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

A live Sol smoke run called list_kept_files and reported token usage. Scripted
responses exercise refusal before dispatch. The store tests cover replacing a
Claude quota timer exactly once. Codex failures currently end the turn as errors.
Claude's quota display and automatic reset scheduling remain Claude-specific.

Before general release verify hard-kill cleanup, long approval waits, managed
hooks and subscription terms, and add Codex quota handling and replay tests.
