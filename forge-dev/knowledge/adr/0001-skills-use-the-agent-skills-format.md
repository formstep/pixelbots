# 1. Skills use the Agent Skills format

Date: 2026-12-14 · Status: accepted

## Context

The spec first described a skill as `skill.toml` plus `instructions.md`. Skills worth reusing
(Microsoft's and Apollo's Rust guidelines, FormStep's thermo-nuclear review) are already written
as `SKILL.md` files with YAML front matter, the format Claude Code, Codex and other agents read.

## Decision

A Forge skill is a folder `skills/<id>/` with a `SKILL.md` (front matter `name` and
`description`, optional `license` and `metadata`) and optional `references/`, `scripts/` and
`assets/`. Forge reads the front matter to decide when to load the skill and loads the body and
references on demand. Forge-specific settings go under `metadata`.

## Consequences

Existing skills work in Forge unchanged, and Forge's skills work in other agents. In this
repository `.claude/skills` links to `forge-dev/skills`, so people using Claude Code and Forge's
bots follow the same rules.
