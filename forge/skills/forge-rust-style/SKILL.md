---
name: forge-rust-style
description: The house rules for Pixelbots's Rust workspace (layout, modules, types, errors, async, logging, tests, lints) and the checks to run before committing. Use whenever writing, refactoring or reviewing Rust in the Pixelbots repository.
license: MIT
metadata:
  owner: forge-dev
  applies_to: "crates/**"
---

# Pixelbots Rust style

These rules are binding for every change to `crates/`. They are short on purpose: each one is
here because it keeps Pixelbots easy to read and safe to change. When sources disagree, the order is:

1. this file
2. [pragmatic-rust-guidelines](../pragmatic-rust-guidelines/SKILL.md) (Microsoft)
3. [rust-best-practices](../rust-best-practices/SKILL.md) (Apollo GraphQL)
4. the [Rust API Guidelines](https://rust-lang.github.io/api-guidelines/)

Before merging, review the diff with
[thermo-nuclear-code-quality-review](../thermo-nuclear-code-quality-review/SKILL.md).

## Workspace

- All crates are siblings in `crates/`. Library crates are named `forge-*`; the two binaries are
  `forge` (client) and `forged` (daemon).
- Dependencies point one way. Breaking this is a design change, not a refactor:

  | Crate | May depend on |
  |---|---|
  | `forge-proto` | serde, serde_json |
  | `forge-text` | nothing: shared reading of names, card numbers, code and Markdown, and a reply's first sentence; no colors, layout or I/O |
  | `forge-core` | `forge-text`, jiff, serde, serde_json, sha2, similar, thiserror, toml, toml_edit, parsing-only url, uuid. No tokio, SQL, network or clock reads |
  | `forge-store` | `forge-core`, rusqlite, tokio (`sync` only) |
  | `forge-llm` | `forge-core`, async-trait, serde, serde_json, thiserror, tokio; test fake only |
  | `forge-mcp` | `forge-core` |
  | `forge-phone` | rustls, aws-lc-rs, sha2, serde, serde_json, thiserror; with `link`: tokio, tokio-tungstenite, futures-util, tokio-rustls, rustls-platform-verifier. No crate of Pixelbots; without `link` no clock and no I/O |
  | `forged` | everything above |
  | `forge` | `forge-proto` and `forge-text` only among Pixelbots crates, never the daemon's internals |
  | `forge-testkit` | dev-only helpers |

- Every dependency and its version is declared once in the root `[workspace.dependencies]`.
  Crates opt into features. A new dependency needs a sentence in the commit body saying why the
  standard library or an existing dependency isn't enough.
- Every crate has `[lints] workspace = true`. Lint levels live only in the root `Cargo.toml`.
- Overriding a lint uses `#[expect(lint, reason = "...")]`, never a bare `#[allow]`.

## Modules and files

- Name modules after the domain concept they own (`runs`, `messages`, `permissions`), never after
  a kind of code (`utils`, `helpers`, `types`, `common`, `manager`).
- Functions don't repeat their module: `runs::insert`, not `runs::insert_run`.
- Use `foo.rs` with `foo/bar.rs` for submodules. No `mod.rs`.
- Every module starts with a `//!` comment: what it owns, and what it deliberately doesn't.
- An item is reachable through one path. No glob re-exports (`pub use x::*`); a crate root
  re-exports only the few types callers use everywhere.
- A source file past 600 lines gets a look; past 1000 lines it must be split before more code
  lands in it. Split by concept, not by moving tests elsewhere.

## Types

- Validate at the boundary and keep the proof in the type: `Slug::new` returns `Result`, and a
  `Slug` is always valid afterwards. Don't pass raw `String`s for ids past the boundary.
- States are enums with their rules on them (`RunStatus::can_transition_to`). Strings for states
  exist only in SQL rows and on the wire.
- No boolean parameters that switch a function into a mode; use an enum or two functions.
- `Option` means "may genuinely be absent", never "I didn't decide yet".
- Wire types (`forge-proto`) and domain types (`forge-core`) are separate; `forged` converts
  between them at the RPC boundary. The client never sees store rows.

## Errors

- Libraries return `thiserror` enums whose variants a caller actually branches on
  (`StoreError::NotFound` → RPC `NOT_FOUND`, `LlmError::RateLimited` → retry).
- Binaries (`forged`, `forge`) use `anyhow` and add `.context(...)` at every I/O boundary.
- Messages start lowercase, have no trailing period, and say what to do next when there is
  something to do: `project folder is not linked; link it with forge folder link`.
- No `unwrap()` outside tests (enforced by clippy). `expect("...")` only where a failure is a bug
  in Pixelbots; the message names the broken invariant.
- Don't silently drop a `Result`. Best-effort sends (`let _ = tx.send(..)`) carry a comment if
  it isn't obvious why losing the value is fine.
- Panics are bugs. Run tasks catch them at the task boundary and fail the run, nothing more.

## Async and concurrency

- Never hold a `std::sync` lock across `.await`. Keep locked sections to a few lines.
- Every spawned task has an owner: a stored `JoinHandle`, or a `CancellationToken` that someone
  cancels. Fire-and-forget needs a comment saying why nobody waits.
- Blocking work (filesystem walks, SQLite) never runs on the async runtime: use the store actor's
  thread or `spawn_blocking`.
- Core logic takes time and ids from the injected `Clock` and `IdGen`, never from the system.
- Prefer one owner of mutable state (an actor, a single writer) over shared locks.

## Logging

- `tracing` with structured fields and a fixed message:
  `tracing::info!(run = number, bot = %bot, "run started")`.
- No `println!`/`eprintln!` outside the CLI's user-facing output.
- Never log secrets, API keys, prompts or model output above `debug`.

## Safety

- `unsafe_code = "forbid"` for the whole workspace. System calls go through `nix` or the
  standard library. `apps/ios/phone` is outside the workspace because UniFFI writes `unsafe`;
  nobody writes any there by hand (`unsafe_code = "deny"` there).
- The code that limits bots (spec §22.2: permissions, command parser, platform, trust, secrets,
  protocol) changes only with a test for every case it refuses. Deny tests are never removed or
  weakened. Independent review and local integration follow [AGENTS.md](../../../AGENTS.md);
  runtime remote-auto-merge exclusions remain.

## Tests

- Unit tests sit at the bottom of the file in `#[cfg(test)] mod tests`. Tests that need the real
  daemon or more than one crate go in `crates/<crate>/tests/`.
- Test names state the behavior: `never_always_wins`, `refuses_globs`.
- Assert what the code decides, not values you just put in (no tautological tests).
- Deterministic by default: fixed clocks, the fake provider, temporary folders, no sleeping to
  wait for something that can be awaited.
- Shared fixtures go in `forge-testkit`, not copied between crates.

## Before you commit

Run the checks required by [AGENTS.md](../../../AGENTS.md) and report their results;
follow any narrower check scope explicitly assigned to the card.

Commits follow Conventional Commits (`feat(store): ...`, `fix(forged): ...`) with a body that
says why. Then run the thermo-nuclear review on the branch before asking for a merge.
