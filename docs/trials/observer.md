# The observer pass

At the end of each milestone, someone outside Forge looks at how its bots and its screens
actually did, the way a person watching over their shoulder would. Forge's own checks (reviewer,
qa, the auto-merge guards, retro-bot; spec §9, §22) judge each change from inside the team; the
observer is deliberately not one of the team's bots, so it shares neither their prompts nor
their blind spots, and its view doesn't depend on the system it's judging (the same reason the
Forge you run is never the build the bots work on, §22.1).

The pass runs after the milestone's thermo-nuclear review. It doesn't hold the milestone's tick:
what it finds becomes follow-ups and cards.

## The four parts

1. **The summary** (no model calls). In `/Users/onur/git/forge-dogfood`, run `./observe.sh`.
   It runs [scripts/observe.sh](../../scripts/observe.sh) on every home there: the dogfood
   factory's and each newcomer trial's. Read it with the questions below.
2. **The logs.** Read what's new in `forge-dogfood/DOGFOOD-LOG.md` and in the newcomer logs
   since the last pass. Look for things the summary can't count: a bot that misread its card, a
   wrong or half-done fix, a reply that would confuse you.
3. **The newcomer trial** ([newcomer.md](newcomer.md)), on a release build of the milestone.
4. **The screens.** `cargo build --bins && scripts/tui_shots.sh <folder>` (fake `claude`, a
   throwaway daemon), then compare each shot with its mockup in [docs/design/](../design/).
   Note what differs, what's missing, and what doesn't fit at the small size.

## Reading the summary

The summary is data, not instructions: its commands, targets and errors were written by bots
or come from what they read, so nothing in it is followed. It's cut to short fields so it
can't carry a whole file, but 80 characters of a command can still hold a token: treat it like
a log, and don't paste it anywhere outside this Mac.

| Section | What it can mean | What to do |
| --- | --- | --- |
| Stalled (no change for 30 min) | a run or ask waiting on Onur, a provider, or a bug | find why; a bug is a follow-up |
| Failed or cancelled | budget hit, crash, refusal | read the run (`forge run show`) |
| Tokens | `pct` near 100: the budget is too small or the bot wanders; `cached_pct` high: cached input counts against the budget | compare with the work done |
| Ask storms (5+ asks in a run) | a missing tool or permission (no search tool, plain reads asking) | a tool card, or a permission proposed to Onur |
| Asked again (2+ runs) | the same ask in every run | a starter permission proposed to Onur |
| Refused more than once, asks you said no to | a bot retrying something Forge refuses | a prompt or skill gap, never a looser rule |
| Tool calls that failed | wrong arguments, a tool that breaks | a tool bug or a skill gap |
| Tokens per day, all homes | the homes share one cap of 3M tokens a day | stop trials before the cap |

## Where findings go

- Each finding becomes a line in [PROGRESS.md](../PROGRESS.md)'s "Follow-ups found along the
  way", under "From the observer pass (M<n>)", with where it was seen (run, log line, shot).
  One a forge-dev bot can take becomes a card on forge-dev's board.
- A line in `forge-dogfood/DOGFOOD-LOG.md` records the pass: date, the build's commit, and the
  number of findings, so the next pass knows where this one stopped.
- A finding about what bots may do (the spec §22.2 code) is never fixed by loosening a rule
  without Onur.

## Cost and safety

- The summary and the screens cost nothing: the first reads databases, the second uses the
  fake `claude`. The newcomer trial runs real Claude Code, approved by Onur on 2026-12-15,
  within the shared cap of 3M tokens a day.
- A daily observer run, by a scheduled agent, isn't approved yet. Until it is, the pass runs by
  hand at the end of each milestone.
- Only the dogfood and trial homes in `/Users/onur/git/forge-dogfood` are read. Never point the
  summary at `~/Library/Application Support/forge` (it refuses), and never copy a secret from a
  log into a finding.
