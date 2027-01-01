---
name: pragmatic-rust-guidelines
description: Microsoft's Pragmatic Rust Guidelines, one rule per file (M-* ids) with a checklist. Use when designing a crate or API, choosing error types, adding lints, writing docs, or reviewing Rust for structure and correctness.
license: MIT
metadata:
  source: https://github.com/microsoft/rust-guidelines
  source_commit: 28f8306
  copied: "2026-12-14"
---

# Pragmatic Rust Guidelines (Microsoft)

The guidelines are in `references/`, one rule per file, grouped by area. Each rule has an id such
as `M-PANIC-ON-BUG`; cite the id when you apply one in a review.

Start with [the checklist](references/checklist/README.md), then open only the rules that matter
for the change in front of you:

| Working on | Read |
|---|---|
| any change | `universal/` (lints, naming, Debug/Display, logging) |
| a crate's public API, errors, builders, module layout | `libs/ux/`, `libs/resilience/` |
| types crossing crate boundaries, `Send`, I/O in APIs | `libs/interop/` |
| panics, `unsafe`, soundness | `correctness/` |
| hot paths, async tasks, allocations | `performance/` |
| workspace layout, editions, MSRV | `project/` |
| docs and module comments | `docs/` |
| code meant to be read and changed by agents | `ai/` |
| the `forge` and `forged` binaries | `apps/` |

Where these rules and Pixelbots's own [forge-rust-style](../forge-rust-style/SKILL.md) differ, Pixelbots's
rules win. Known differences:

- `M-MIMALLOC-APPS` and `M-TARGET-CPU`: not adopted; Pixelbots's binaries aren't throughput-bound.
- `M-ERRORS-CANONICAL-STRUCTS`: Pixelbots's internal library crates use `thiserror` enums, as allowed
  by `M-APP-ERROR` for crates used only by one application.
- `missing_docs` isn't enforced yet; module docs (`M-MODULE-DOCS`) are.

The images referenced by a few rules weren't copied; the text carries the same meaning.

Copyright (c) Microsoft Corporation. Licensed under the MIT license (see `LICENSE.md`).
