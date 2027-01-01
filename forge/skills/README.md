# forge-dev skills

Skills used by the bots that build Forge, in the [Agent Skills](https://agentskills.io/) format
(`<id>/SKILL.md`, optional `references/`). The same folder is linked from `.claude/skills`, so
Claude Code and other agents working in this repository use the same rules as Forge's bots.

| Skill | Used by | Source | License |
|---|---|---|---|
| `forge-rust-style` | backend-developer, app-developer, code-reviewer, tester | written for Forge | MIT |
| `thermo-nuclear-code-quality-review` | code-reviewer | FormStep's own skill, copied 2026-12-14; `references/rust.md` and the closing "Rust" section added for Forge | FormStep |
| `pragmatic-rust-guidelines` | backend-developer, code-reviewer | [microsoft/rust-guidelines](https://github.com/microsoft/rust-guidelines) at `28f8306`; guideline files unchanged, `SKILL.md` written for Forge | MIT, see `LICENSE.md` |
| `rust-best-practices` | backend-developer, code-reviewer | [apollographql/skills](https://github.com/apollographql/skills) at `7bb6475`, unchanged | MIT, see `LICENSE` |
| `swiftui-pro` | app-developer | [twostraws/SwiftUI-Agent-Skill](https://github.com/twostraws/SwiftUI-Agent-Skill) (Paul Hudson) at `f2920b6`, version 2.0.0; its texts unchanged, without `agents/` and `assets/`, which are for another app | MIT, see `LICENSE` |
| `ios-design` | app-designer | written for Forge | MIT |
| `ios-design-review` | app-designer | written for Forge | MIT |
| `impeccable` | designer | [pbakaus/impeccable](https://github.com/pbakaus/impeccable) at tag `skill-v4.13.1` (`1fa36c1`), the version FormStep uses, unchanged | Apache-2.0, see `LICENSE` and `NOTICE.md` |

`forge-rust-style` decides when the others disagree. Changes to anything in this folder are never
auto-merged (`never_paths` in `../forge.toml`); process-coach proposes them as diffs.

Skills from others are kept as they are: what Forge needs said differently goes in the bot's own
`system.md`. `impeccable`'s launcher, `scripts/impeccable`, downloads a program once (into
`~/.impeccable`, checked against `engine-checksums.txt`) and runs it. No bot has a rule for it, so
Forge asks before one runs it; the skill says how to go on without it ("Launcher unavailable").

To update a copied skill, replace its folder from the upstream commit you want and record the
commit here.
