# Glossary

Forge's shared vocabulary. Maintained by domain-expert; every entry here was accepted by a person.
The spec (docs/spec.md §3) is where these terms were first defined.

| Term | Meaning | In code |
|---|---|---|
| Factory | A Git folder with bot definitions, skills, knowledge, channels, automations and workflows. One daemon serves many. | `forge_core::config::Factory` |
| Project | A codebase a factory works on, mapped to a local path on each Mac. | (M1) |
| Bot | A configured AI worker: id, name, avatar, model, instructions, skills, knowledge, permissions. | `bots/<id>/bot.toml`, `config::Bot` |
| Channel | A shared conversation. `#all` always exists. | `channels` table |
| Bot chat | A one-to-one conversation with a bot, the channel `@<bot-id>`. | `chat::bot_chat` |
| Run | One execution of one bot for one request. | `runs` table, `RunStatus` |
| Step | One saved unit inside a run: a model reply, a tool call, a question. | `run_steps` table |
| Authorization | The one recorded reason a run was allowed to start. | `authz::Authorization` |
| Interrupted | A run that was running when forged died; waits for you to resume or discard it. | `RunStatus::Interrupted` |
| Suspended | A run stopped at a step boundary by a clean shutdown; resumes by itself. | `RunStatus::Suspended` |
| Config snapshot | The effective configuration a run started with, stored by content hash. | `config_snapshots` table |
| Event | An entry in a factory's log: the outbox and the audit trail. | `events` table |
| Skill | A reusable instruction package in the Agent Skills format (`SKILL.md`). | `skills/<id>/SKILL.md` |
| Knowledge | Shared documents a bot may read only if its config lists them. | `context.knowledge` |
| forge | The client: CLI and TUI. | `crates/forge` |
| forged | The daemon. | `crates/forged` |
