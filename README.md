# Forge

A team of AI bots that builds, tests, reviews and repairs software, controlled from your
terminal. Bots are defined by files in a Git repository (a *factory*); a daemon on your Mac runs
them, remembers everything, and survives crashes and restarts.

Status: milestone **M0** (daemon and chat) in progress. See [the spec](docs/spec.md) §19.

## What works today

- `forged`, the daemon: one per Mac, many factories, a private Unix socket, SQLite with an event
  log, crash recovery. A run killed mid-reply shows as *interrupted* and resumes with `r`.
  Started by launchd at login on macOS.
- The TUI (`forge`): channels and bot chats in a sidebar, replies streamed live to every open
  window, a confirm line before an @mention starts a bot, a runs screen, `/doctor`, and
  reconnecting by itself when the daemon restarts.
- Models through OpenRouter (or OpenAI, DeepSeek, xAI, or Ollama and llama.cpp on your Mac),
  with the key in the Keychain; or a fake provider for trying it without a key.
- Factory files validated with every problem listed at once.

Next: M1, bots that change code safely. See [AGENTS.md](AGENTS.md) to work on Forge.

## Try it

```sh
cargo build --release
./target/release/forge factory init ~/factories/acme --model <model>  # a model id from openrouter.ai/models
./target/release/forge secret set openrouter           # your OpenRouter API key, kept in the Keychain
./target/release/forge                                 # the TUI: talk in #all; @developer asks a bot
```

No key yet? `forge factory init ~/factories/acme --provider fake` gives bots that answer without
calling a model.

## Commands

| | |
|---|---|
| `forge` | the TUI |
| `forge say [-c channel] <text>` | post once, print the replies |
| `forge runs`, `forge run show/resume/cancel/discard <n>` | runs and their journals |
| `forge watch` | every event as it happens |
| `forge factory init/register/validate/reload/list` | factories |
| `forge secret set/list/delete` | API keys |
| `forge status`, `forge doctor` | what's running, what to fix |
| `forge daemon start/stop/restart/install/uninstall` | the daemon |

## Repository

`crates/` holds the Rust workspace, `docs/spec.md` the spec, and `forge-dev/` the factory whose
bots will develop Forge itself, with the skills every change is written and reviewed against.
