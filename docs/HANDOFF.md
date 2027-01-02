# Handoff

This file holds current operational precautions, not the history of completed work.
Read [AGENTS.md](../AGENTS.md) for development and integration rules,
[PRODUCT.md](../PRODUCT.md) for product direction and [PROGRESS.md](PROGRESS.md) for open work.

## Sources of truth

1. [spec.md](spec.md) decides behavior unless Onur says otherwise; propose changes rather than
   silently changing it.
2. [The ADR index](../forge/knowledge/adr/README.md) distinguishes surviving decisions from
   replaced ones. Proposed means unaccepted, whether or not an implementation exists.
3. AGENTS and the [skills](../forge/skills/README.md) govern implementation and review.
4. App specs decide behavior where a mockup differs; DESIGN.md decides the current appearance.

## Operational precautions

Keep each checkout's build cache separate. Incremental compilation is off so development and
test builds can reuse dependencies without sharing writable caches across checkouts.
The operator's storage helper is in `.dogfood/operator/forge_storage.py`; from `.dogfood`,
`python3 -I operator/forge_storage.py "$PWD"` reports usage.
With `--trim`, it trims only unlocked operator caches idle for 48 hours when compiler caches
exceed 64 GiB or free space falls below 100 GiB. It counts but never trims live bot caches.
Report remaining pressure and check active cards before starting more builds.
Before an install, use `--backup NAME`; it omits generated build output and verifies the live
database snapshot. Never purge existing backups to free build space.

The operator installs reviewed work in the dogfood by itself, after the whole check passed on that
commit (Onur, 2026-12-29). Onur's own Pixelbots is installed only when Onur asks. Before replacing
a dogfood build, back up its home:
database migrations are one-way. `pixelbots dogfood install` builds the selected work;
`.dogfood/bin/commit` records the running commit. Do not infer it from a branch name.
Dogfood has no login item. After a restart, run `pixelbots dogfood daemon start` in the repository,
then choose Dogfood in the Mac factory menu and select the repository folder if prompted.
When replacing a running binary manually, write a new file and move it over the old one;
overwriting it with `cp` can cause macOS to kill the next launch.

Use the [guide's model commands](guide/bots.md) for local per-bot selection; changes apply at
start or resume and never start work. A provider usage limit pauses runs for automatic recovery;
`pixelbots run resume` refuses a run still waiting for that limit.

Provenance is irreversible. Reading untrusted material marks the run and its outputs;
a marked caller cannot use `ask_bot`. Marked memories are offered by number until read.
Do not remove marks by editing text or replaying it through another bot; follow spec §16.1
and ADR 67. New authority in ADR 72 is not activated by accepting its design.

## Verification

Use AGENTS' commands and isolated development home. Its architecture invariants and safety
rules also apply to client tests. Never test in a worktree under `/tmp` or `/private/tmp`;
stand-in program resolution may otherwise run real Git. After moving a worktree, clean its
build output because test binaries retain old paths.

Before closing a milestone, run the
[thermo-nuclear-code-quality-review](../forge/skills/thermo-nuclear-code-quality-review/SKILL.md)
skill on its commits (`git diff <milestone-start>..HEAD`), with four reviewers, one per part. Fix
what they block, then have the fixes re-read. A milestone ticks only when every reviewer says no
blockers. Bundles of cards between milestones get one review and one whole check (Onur, 2026-12-31).

After that comes the observer pass. It doesn't hold the milestone's tick; what it finds goes to
PROGRESS.md's follow-ups. Use the [observer pass](trials/observer.md), `scripts/observe.sh`
and [newcomer trial](trials/newcomer.md) in addition to automated checks. Real-model trials
need Onur's permission each time. Read the app beside its spec and design; record findings in
PROGRESS rather than claiming an untried behavior works.
