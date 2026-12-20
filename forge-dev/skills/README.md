# forge-dev skills

Skills used by the bots that build Forge, in the [Agent Skills](https://agentskills.io/) format
(`<id>/SKILL.md`, optional `references/`). The same folder is linked from `.claude/skills`, so
Claude Code and other agents working in this repository use the same rules as Forge's bots.

| Skill | Used by | Source | License |
|---|---|---|---|
| `forge-rust-style` | developer, designer, reviewer, qa | written for Forge | MIT |
| `thermo-nuclear-code-quality-review` | reviewer | FormStep's own skill, copied 2026-12-14; `references/rust.md` and the closing "Rust" section added for Forge | FormStep |
| `pragmatic-rust-guidelines` | developer, reviewer | [microsoft/rust-guidelines](https://github.com/microsoft/rust-guidelines) at `28f8306`; guideline files unchanged, `SKILL.md` written for Forge | MIT, see `LICENSE.md` |
| `rust-best-practices` | developer, reviewer | [apollographql/skills](https://github.com/apollographql/skills) at `7bb6475`, unchanged | MIT, see `LICENSE` |
| `impeccable` | designer | [pbakaus/impeccable](https://github.com/pbakaus/impeccable) at tag `skill-v4.13.1` (`1fa36c1`), the version FormStep uses; `SKILL.md` and `reference/` unchanged, `scripts/` left out | Apache-2.0, see `LICENSE` and `NOTICE.md` |

`forge-rust-style` decides when the others disagree. Changes to anything in this folder are never
auto-merged (`never_paths` in `../forge.toml`); retro-bot proposes them as diffs.

`impeccable`'s `scripts/` hold a launcher that downloads a program and runs it, and tools for web
pages. Forge's designer works on a terminal and needs neither: the skill says how to go on without
them ("Launcher unavailable"), and what it would load is read from `PRODUCT.md` and `DESIGN.md` at the
repository's root.

To update a copied skill, replace its folder from the upstream commit you want and record the
commit here.
