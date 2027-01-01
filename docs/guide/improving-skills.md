# Improving skills

Ask the lead to look for gaps in a factory or ask the process coach to review a finished card.
For example, “We have had to redo release notes twice. Find the cause, check the existing
skills and propose a reusable fix if one would help.”

Every pixelbot can look up the shipped originals in Knowledge under `core/<id>/SKILL.md`.
When starting work, a pixelbot sees the descriptions of its assigned skills. The full text
is available on demand. A local skill of the same name takes precedence within its own
factory or template.

| Skill | When to use it | Starter assignment |
|---|---|---|
| `skill-creator` | Draft or improve a reusable procedure | Process coach |
| `skill-evaluator` | Compare versions against real examples and near misses | Tester and code reviewer |
| `factory-auditor` | Find conflicts, broken references and gaps | Lead and process coach |
| `knowledge-maintainer` | Reconcile shared facts and decisions | Glossary keeper |
| `retrospective` | Review a card's history and identify preventable problems | Process coach |
| `automation-advisor` | Identify work better handled by tests, scripts or routines | Lead and process coach |

## Review a proposal

A pixelbot can propose an entirely new skill through `propose_new_skill`. It can also
propose edits to a local or template skill assigned to it through `propose_skill_change`.
A working run continues while the proposal waits. Read the reason, origin mark, destination
and diff in Waiting. For a long proposal, use `pixelbots approval text 42` with the actual
approval number. Review every line before accepting. Rejecting writes nothing.

Accepting a new skill creates only `skills/<id>/SKILL.md`. All pixelbots can now find it
in Knowledge. To advertise it to a factory-local pixelbot, add the id to its existing
`[context].skills` in `bots/<id>/bot.toml`. Keep its other assignments. A template pixelbot resolves assigned files in its own template. Review and commit
your factory changes as usual. Never put credentials in a skill. Scripts and references
need their own review. No skill grants permission to run a command.

## Choose when the coach runs

A new factory created with `--bots process-coach` or `--bots all` includes the improvement
template. A lead-only factory and existing factories keep their current teams. To add the
routines to an existing factory, first ensure it has a pixelbot named `process-coach`, then
add the coach's skill assignments and use the template installer from a Pixelbots checkout.
Run `pixelbots template preview "$PWD" forge/templates/improvement`, review the files
and use the exact install command it prints. The installer switches the new routines off.
Copying files manually could reuse an earlier switch on this Mac.
A pixelbot created from a proposed permission profile needs its own assignments.

The two switches start off. If you choose to spend tokens on these runs, set a
[routine host](board-and-routines.md) and switch on only what you need.

- `pixelbots routine on card-retro` reviews a card when it moves to Done, once per card.
  The daily token guard is 30,000.
- `pixelbots routine on weekly-audit` checks factory skills and instructions on Mondays at
  09:00 on the host Mac. The daily token guard is 20,000.
- `pixelbots routine off weekly-audit` or `pixelbots routine off card-retro` stops future triggers.

The weekly check uses available evidence. It cannot attest to upstream freshness without
a current source. Review upstream differences and rerun the relevant examples before
changing a pin. A routine may suggest a change. It cannot accept it.

## Compare results offline

Start with the [synthetic example](skill-evaluation.json). Run
`pixelbots skill evaluate docs/guide/skill-evaluation.json` from this repository.
The command scores observations you supply. It does not run a model or measure whether a
real pixelbot selected the skill by itself.

For each distinct case use identical inputs for the baseline and candidate. Compare with
no skill for a new procedure, or with the previous version for an edit. Include at least
one case that should use the skill and one close alternative that should skip it. Record
whether the skill was actually read, the same named pass/fail checks for both outputs
and optionally tokens. Derive the checks from tests or independent review. Include a
previous failure and keep an unseen case to catch overfitting. Keep private traces out of Git.

A missed use, false activation or failed candidate check gives a nonzero exit status.
The report distinguishes a regression from a check that failed in both versions.
A passing report alone says nothing about untested work or subjective quality.
