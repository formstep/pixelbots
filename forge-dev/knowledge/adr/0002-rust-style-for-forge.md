# 2. How Forge's Rust is written

Date: 2026-12-14 · Status: accepted

## Context

Forge will be developed mostly by bots, reviewed by people and bots. Rules that are written down
and checked by tools hold up better than taste.

## Decision

- `forge-dev/skills/forge-rust-style` holds the binding house rules. Microsoft's Pragmatic Rust
  Guidelines and Apollo's Rust best practices are the references behind them, in that order.
- Tools enforce what they can: rustfmt, clippy with the `pedantic` group and selected
  `restriction` lints at `-D warnings`, `unsafe_code = "forbid"`, cargo-deny for licenses and
  advisories, a 1000-line limit per source file. All lint levels live in the root `Cargo.toml`.
- Every change is reviewed with the thermo-nuclear code quality review before merging.

## Consequences

Some pedantic lints are switched off where they cost more than they give; each has a reason next
to it in `Cargo.toml`. Bots and people see the same rules, and retro-bot can propose changes to
them like any other skill.
