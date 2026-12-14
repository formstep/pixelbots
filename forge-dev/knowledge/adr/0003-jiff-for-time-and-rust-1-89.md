# 3. jiff instead of chrono, and Rust 1.89 as the minimum

Date: 2026-12-14 · Status: accepted

## Context

`cargo deny check` failed on two advisories. RUSTSEC-2026-0459: the SQLite bundled by
`libsqlite3-sys` before 0.39 can return uninitialized page-cache memory for a crafted database
and WAL pair. RUSTSEC-2026-0543: `chrono` is unmaintained. The spec (§14.3) lists `chrono`
among the main dependencies.

## Decision

- `rusqlite` 0.41, which bundles SQLite 3.54. It declares Rust 1.89, so the workspace's
  `rust-version` and the CI MSRV job move from 1.88 to 1.89.
- `jiff` replaces `chrono` for the little time handling Forge does (local clock times in the
  TUI). Core logic still takes time from the injected `Clock`. The spec's `croner` depends on
  `chrono`, so schedules (M4) are parsed by Forge itself on top of `jiff` instead.

## Consequences

Builds need Rust 1.89 or newer; the pinned toolchain (1.97) is unaffected. A spec dependency
was swapped for its recommended successor; behavior doesn't change.
