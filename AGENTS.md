# Working on Pixelbots

Pixelbots is the app; a factory is the software factory as a whole; each bot is a pixelbot.
Use those words in new prose ([glossary](forge/knowledge/GLOSSARY.md)). Use `pixelbots` for public commands and `Pixelbots.app` for the app.
Keep internal crate names, file paths, app IDs and `FORGE_*` settings compatible until card #300.
[docs/spec.md](docs/spec.md) decides behavior. Start with [HANDOFF](docs/HANDOFF.md) for
operational precautions and [PROGRESS](docs/PROGRESS.md) for remaining work.

## Rules

Read the applicable [skills](forge/skills/), also linked from `.claude/skills`:

- `forge-rust-style` binds all Rust in `crates/` and decides disagreements.
- `thermo-nuclear-code-quality-review` applies before requesting a merge.
- `pragmatic-rust-guidelines` and `rust-best-practices` supply Rust references.
- `ios-design` and `ios-design-review` govern app screen design and verification.

The code that limits bots changes only with a test for every refusal. Never remove or weaken
a deny test to pass a check. This includes permissions, command parsing, Git safety, command
execution, session startup and tokens (`forged/src/{server,sessions,bridge}.rs`, `runs/claude.rs`),
platform isolation, browser gates, trust, secrets, protocol and external access (`relay/`,
`crates/forge-phone`, `apps/ios/phone`, `apps/ios/Packages/ForgePhone`). It also includes app ask
screens, `marked` in `ForgeText` and pairing (`ForgeStore/Entry.swift`, `ForgeUI/Entry/`).
Runtime remote-auto-merge exclusions remain; local integration follows the rule below.

## Layout and boundaries

| Path | Responsibility |
|---|---|
| `crates/forge-proto` | Protocol types and Unix-socket JSON-RPC. |
| `crates/forge-text` | Shared message reading, without dependencies or I/O (ADR 60). |
| `crates/forge-core` | Domain rules, configuration, command parsing and permissions. |
| `crates/forge-store` | SQLite's single writer, migrations and events. |
| `crates/forge-llm` | The fake model behind tests' fake `claude`, not a model API. |
| `crates/forge-mcp` | The MCP client. |
| `crates/forged` | Pixelbots' background service. |
| `crates/forge` | The command-line client; `extension/` holds the Chrome extension. |
| `crates/forge-phone` | The paired-device connection. |
| `crates/forge-testkit` | Test fixtures. |
| `forge/` | This factory's definitions, skills, glossary and ADRs, under id `forge-dev`. |
| `relay/` | The Cloudflare Worker, tested in workerd. |
| `apps/ios/` | The iPhone app over ForgeKit and ForgePhone; `phone/` is a separate Cargo workspace. |
| `apps/mac/` | Pixelbots' Mac window over ForgeKit, with screens in `ForgeUI/Desk`. |
| `docs/` | Specs, current handoff, remaining work and designs. |
| `scripts/` | Checks, generated Git-option tables and development tools. |

Keep these implementation invariants:

- State changes and events commit together through `FactoryHost::write`; subscribers read the log.
- Tool results and provenance marks commit together; required restrictions follow immediately.
- Store rows become protocol types only at the RPC boundary.
- Core time and ids are injected. `forge-core` does not depend on protocol types.
- An approval shows every field its acceptance covers.
- `forge` depends only on `forge-proto` and `forge-text` among product crates; routing stays out of `forge-text`.

## Development safety

Always isolate development with `FORGE_HOME`, `FORGE_NO_LAUNCHD=1` and a fake provider
(`FORGE_CLAUDE=$PWD/target/debug/forge-fake-claude` after `cargo build --bins`). Never read or
change Onur's real data, login item or Keychain entries, or run `pixelbots secret` against that daemon.
A development home stores its own secrets in files, not the Keychain. Stop the development
daemons you started, and only those.

Real Claude Code spends Onur's subscription and needs Onur's OK, as do model API calls.
Live tests are opt-in (`FORGE_LIVE_CLAUDE=1 cargo test -- --ignored live_`). Never use
`claude --chrome` for bots. Never deploy the relay or change its secrets without Onur's OK.
`/Users/onur/git/formstep` may be read but never changed. Tests must not write to Onur's folders
or open a personal browser; browser tests use headless Chrome with throwaway profiles.
Never commit Onur's email, credentials or account details from authentication commands.

The dogfood lives in ignored `.dogfood/` (ADR 66): `pixelbots dogfood` starts it,
`pixelbots dogfood install` builds it, and `pixelbots dogfood <command>` runs a command there.
Never run `git clean -x` in this clone: it would delete the factory's data.
Keep each checkout's build cache separate. Never purge backups as build-cache cleanup.
Development builds omit debuginfo; set `CARGO_PROFILE_DEV_DEBUG=true` when debugging.

## Checks and trials

```sh
cargo fmt --all
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
bash scripts/check.sh
(cd relay && pnpm install --frozen-lockfile && pnpm run check && pnpm test)
bash apps/ios/scripts/test.sh
cargo test --manifest-path apps/ios/phone/Cargo.toml --locked
bash apps/ios/scripts/build-phone.sh
bash apps/mac/scripts/live.sh
bash apps/ios/scripts/test.sh phone
```

`check.sh` selects the affected checks from the merge base with local `main`, including local edits.
Use `--plan` to inspect the steps, `--base REF` to supply a different comparison point and `--full`
for all checks including Chrome, relay, oldest Rust and cargo-deny. CI, unclassified changes and
missing or ambiguous comparisons use the full suite. SwiftUI changes in ForgeUI run ForgeKit
tests and an iOS simulator build. Public app entry points build both apps. Those builds may need
to compile the phone framework once, but skip Rust tests unless Rust inputs also changed.
For text fixtures, use `FORGE_WRITE_FIXTURES=1 cargo test -p forge-text the_iphone_app_says --locked`.
The fake phone is `cargo run -p forge-testkit --bin forge-fake-phone`.

Never test in a worktree under `/tmp` or `/private/tmp`: program resolution refuses temporary
folders and may run real Git instead of a stand-in. After moving a worktree, clean its build
output because test binaries retain old paths. Do not edit crates while checks build them.
Before calling a flaky test fixed, run its test binary under load: four instances, twenty rounds.
For each refusal change, break the check, observe its test fail, then restore it; target a hanging
test rather than the whole suite. Record uncovered refusals and why in PROGRESS.

## Local integration and publishing

Run `scripts/check.sh` on the exact commit, in a clean worktree outside temporary folders,
and report the result. Finished work, including changes to code that limits bots, goes into
local `main` after independent review and all selected checks pass. Tell Onur plainly what changed.
Every push still needs Onur's yes. The operator may then
install it in the dogfood, after a backup. None of this authorizes installing over Onur's own
Pixelbots, deployment, new spending or activation of new authority; ADR 72's separate activation requirements remain.
GitHub Actions are off: add checks to `scripts/check.sh`, not `ci.yml`, which only calls it.

## Conventions

Work in small slices: show the behavior with a test, make it pass, then simplify.
Commit each verified step locally with explicit paths and a Conventional Commit whose body says
why. Never push, force-push, amend or rewrite history unless Onur asks. Never commit secrets.
New terms go in the glossary; decisions go in `forge/knowledge/adr/`. Propose behavioral spec
changes rather than silently making them. New dependencies need permissive licenses unless Onur agrees otherwise.
