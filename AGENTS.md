# Working on Pixelbots

Pixelbots is a Mac app where a team of AI bots builds, tests, reviews and repairs software.
It was called Forge until 2026-12-31. Say **Pixelbots** for the product and **factory** for where its
bots work, in everything a person reads. Commands, crates, files and `FORGE_*` keep the old name until
card #300 renames them all at once: rename none of it before.
The spec is [docs/spec.md](docs/spec.md); it's the source of truth for behavior. This file is
for anyone changing the code: people, coding agents, and from milestone M1 Pixelbots' own bots.

**Start here:** [docs/HANDOFF.md](docs/HANDOFF.md) (state, how to work, what needs Onur) and
[docs/PROGRESS.md](docs/PROGRESS.md) (the checklist to 1.0).

## Rules

Read and follow these skills; they're in [forge/skills](forge/skills/) and linked from
`.claude/skills`:

- **forge-rust-style**: binding house rules for all Rust in `crates/`. Read it before writing code.
- **thermo-nuclear-code-quality-review**: run it on your branch before asking for a merge.
- **pragmatic-rust-guidelines** (Microsoft) and **rust-best-practices** (Apollo): references
  behind the house rules. Open the parts that matter for the change.
- **ios-design** and **ios-design-review**: for whoever changes a screen of the iPhone app, to
  design it and to check it once it's built.

The code that decides what bots may do (permissions, command parser, git safety net and
command runner, how bots' Claude Code sessions start and what their tokens reach
(`forged/src/{server,sessions,bridge}.rs`, `runs/claude.rs`), `forged/src/platform`, trust,
secrets, `forge-proto`, and what reaches forged from outside the Mac (`relay/`,
`crates/forge-phone`, `apps/ios/phone`, `apps/ios/Packages/ForgePhone`)) changes only with a test
for every case it refuses, and is never auto-merged. So do the iPhone app's ask screens and
`marked` in its `ForgeText`, which decide what you see before you answer a bot, and its pairing
(`ForgeStore/Entry.swift` and `ForgeUI/Entry/` in ForgeKit).

## Layout

```text
crates/
  forge-proto/    protocol types, JSON-RPC over a Unix socket (serde only)
  forge-text/     reading names, card numbers, code and Markdown in messages (no dependencies or I/O)
  forge-core/     domain: ids, config files, command parser, permissions, run states
  forge-store/    SQLite: one writer thread, migrations, event log
  forge-llm/      the fake model a fake `claude` runs in tests (Pixelbots calls no model API)
  forge-mcp/      MCP client (M3)
  forged/         the daemon
  forge/          the client: TUI and CLI; extension/ is the Pixelbots extension for Chrome
  forge-phone/    the connection between a paired phone and the Mac
  forge-testkit/  test fixtures
forge/            the factory whose bots develop Pixelbots, `forge-dev` by its id (spec §22): bots,
                  skills, glossary, ADRs. The client is crates/forge/
relay/            Pixelbots Relay: a Cloudflare Worker (TypeScript), also run on workerd
apps/ios/         the iPhone app: SwiftUI over the Swift packages ForgeKit and ForgePhone (the
                  way to the Mac); PRODUCT.md and DESIGN.md are `ios-designer`'s; phone/ is
                  forge-phone for Swift, a Cargo workspace of its own
apps/mac/         the Mac app: a window over the same ForgeKit, its own screens in ForgeUI/Desk; it takes the
                  terminal screens' place (ADR 69)
docs/             spec.md, spec-ios.md (the iPhone app), spec-mac.md (the Mac app), HANDOFF.md, PROGRESS.md, design/ (mockups
                  of the TUI, and of the iPhone app in design/ios/)
scripts/          check.sh (every check, the relay's tests among them, for what goes into main),
                  drive_tui.py (drive the TUI in a pseudo-terminal), tui_shots.sh (screenshots of
                  the TUI to put beside docs/design), tui_pages.sh (every screen drawn from the
                  tests' fixtures, in seconds), git_options.py (the git option table in
                  forge-core), try_reader.py (the Pixelbots extension in a throwaway Chrome)
```

`forge` and `forge-core` both depend on `forge-text` for how messages are read (ADR 60).
The client otherwise depends on `forge-proto` alone among Pixelbots crates; `forge-core` does
not depend on protocol types. Who a name calls stays in the domain and client, not `forge-text`.

## Commands

```sh
cargo fmt --all
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
bash scripts/check.sh            # all of these, the Pixelbots extension in Google Chrome, the oldest Rust and
                                 # cargo-deny; from a clean worktree
(cd relay && pnpm install --frozen-lockfile && pnpm run check && pnpm test)   # the relay, in workerd on this Mac
bash apps/ios/scripts/test.sh    # the iPhone app's ForgeKit, on this Mac: no Xcode project, no simulator
cargo test --manifest-path apps/ios/phone/Cargo.toml --locked    # forge-phone for Swift: `--workspace` doesn't see it
bash apps/ios/scripts/build-phone.sh   # the framework of it that ForgePhone needs (`mac`: for this Mac alone)
bash apps/mac/scripts/live.sh          # the Mac app's calls against a throwaway forged
bash apps/ios/scripts/test.sh phone    # the app's ForgePhone; `live` pairs it with a throwaway forged

# Try it without Claude Code (the fake `claude`), in a throwaway daemon:
export FORGE_HOME=/tmp/forge-dev-home FORGE_NO_LAUNCHD=1
cargo build --bins && export FORGE_CLAUDE=$PWD/target/debug/forge-fake-claude
cargo run --bin forge -- factory init /tmp/acme --bots all   # without --bots it has only the lead, which proposes the others
cargo run --bin forge            # the TUI; `forge say "@developer hi"` for one message
cargo run -p forge-testkit --bin forge-fake-phone    # a paired phone without an iPhone (forged pairs none yet)
```

The factory whose bots develop this repository is in `.dogfood/` at its top (Git ignores it; spec
§22.1, ADR 66): `forge dogfood` opens it, `forge dogfood install` builds what its bots brought in,
and `forge dogfood <command>` runs any other command there. It runs bots in the real Claude Code, so
only with Onur's OK. Never run `git clean -x` in the clone: it would delete that factory's data.

`FORGE_HOME` keeps a development daemon apart from the Pixelbots you use every day;
`FORGE_NO_LAUNCHD=1` starts it in the background instead of installing a login item;
`FORGE_CLAUDE` makes its bots run in the fake `claude`. Always set all three when developing,
never touch the real Pixelbots data, login item or Keychain entries, and don't run bots in the real
Claude Code (it spends Onur's subscription) or call model APIs without Onur's OK. Tests with
the real Claude Code are ignored unless asked for: `FORGE_LIVE_CLAUDE=1 cargo test -- --ignored live_`.
Never deploy the relay or change its secrets without Onur's OK.
First launch suggests `~/factories/<name>` for a new factory whatever `FORGE_HOME` is, so set
`HOME` to a temporary folder too when a script drives the TUI.

Development builds carry no debuginfo, so `target/` stays small (`Cargo.toml` says why);
`CARGO_PROFILE_DEV_DEBUG=true` brings it back when you need a debugger.

## Before a merge into main

Run `scripts/check.sh` on the exact commit that goes in, in a clean worktree outside the
temporary folders (`git worktree add --detach <dir> <sha> && bash <dir>/scripts/check.sh`), and
say whether it passed. Then finished, reviewed work goes into the local `main` by itself, as Onur decided
on 2026-12-30. What limits bots, or decides who reaches them (the list under "Rules"), waits for Onur's yes
each time, and so does every push. GitHub Actions are off for the repository, as Onur decided: `ci.yml` calls the same
script, but nothing on GitHub checks a commit. A check that's added goes in the script, not in
`ci.yml`.

## Conventions

- Commits: Conventional Commits (`feat(store): …`, `fix(forged): …`), with a body that says why.
- Commit locally after each verified step. Never push, force-push or rewrite history unless
  Onur asks. Never commit secrets.
- New domain terms go in [forge/knowledge/GLOSSARY.md](forge/knowledge/GLOSSARY.md);
  decisions in `forge/knowledge/adr/`.
