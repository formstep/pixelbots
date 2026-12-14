# forge-dev skills

Skills used by the bots that build Forge, in the [Agent Skills](https://agentskills.io/) format
(`<id>/SKILL.md`, optional `references/`). The same folder is linked from `.claude/skills`, so
Claude Code and other agents working in this repository use the same rules as Forge's bots.

| Skill | Used by | Source | License |
|---|---|---|---|
| `forge-rust-style` | developer, reviewer, qa | written for Forge | MIT |
| `thermo-nuclear-code-quality-review` | reviewer | FormStep's own skill, copied 2026-12-14; `references/rust.md` and the closing "Rust" section added for Forge | FormStep |
| `pragmatic-rust-guidelines` | developer, reviewer | [microsoft/rust-guidelines](https://github.com/microsoft/rust-guidelines) at `28f8306`; guideline files unchanged, `SKILL.md` written for Forge | MIT, see `LICENSE.md` |
| `rust-best-practices` | developer, reviewer | [apollographql/skills](https://github.com/apollographql/skills) at `7bb6475`, unchanged | MIT, see `LICENSE` |

`forge-rust-style` decides when the others disagree. Changes to anything in this folder are never
auto-merged (`never_paths` in `../forge.toml`); retro-bot proposes them as diffs.

To update a copied skill, replace its folder from the upstream commit you want and record the
commit here.
