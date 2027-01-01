# 73. Pixelbots proposes improvements to shared skills

Status: Proposed for spec §§5.2, 5.4 and 13.1

## Problem

A pixelbot can remember a correction or propose an edit to a skill it uses.
The process coach needs a way to propose a missing procedure after reviewing
a card. Copying a provider plugin wholesale could also import commands that
start paid runs outside the factory.

## Proposed behavior

Ship six original Agent Skills with Pixelbots. Advertise assigned descriptions
and load text on demand. Explicit Knowledge lookups of `core/<id>/SKILL.md`
read the shipped version, even where a factory has its own. Assignment resolves
in the pixelbot's own namespace. A template's missing local entry point falls
back to the shipped one, keeping the template's scope.

An ordinary working run may call `propose_new_skill`. Keep read-only modes
read-only. Show the complete proposed entry point in Waiting, including its
origin mark, destination and reason. One creation per destination may wait.
On acceptance recheck the text and name, publish a fresh folder exclusively
and leave it unassigned and uncommitted. A retry can finish the answer only
for that exact single file. Edits remain restricted to assigned skills.

A factory initialized with the starter process coach gets two optional
template routines. A Done card can trigger one retrospective. A Monday
audit can inspect available Knowledge. Both start off and the person controls
the host and switches. A new factory must never inherit an enabled switch
from an earlier one. Adding a pixelbot through a proposed reference profile
still inherits only the permissions covered by its existing approval.

Skill quality is assessed separately from approval. Compare paired observations,
keep failed checks visible and report missing data. The offline comparison
cannot authorize provider spending or execute helpers. External updates stay
pinned until their differences have been reviewed.

## Boundaries

A skill conveys no authority. Scripts, supporting files, assignment changes,
retirement and upstream replacement still require separate review. This
proposal adds no power to a delegated run and does not activate ADR 72.

## Before a factory can delegate this work

Under [ADR 72](0072-a-factory-runs-under-its-lead-with-an-enforced-edge.md),
the lead may coordinate review. The person still controls standing routines,
skill acceptance and changes to worker profiles. Before enabling delegated use,
verify these cases with the shared controls in place.

- An automatic retrospective, audit or model comparison consumes the same
  factory allowance as other work. A routine guard cannot replenish it.
- Card Stop reaches the retrospective and its descendants. Project pause
  blocks automatic work for that project, including delayed triggers.
- The approved worker profile identifies the exact skills it uses. A changed
  skill or local override cannot silently change a delegated worker's instructions.
- Delegated work retains its origin marks through review. A marked run cannot
  use the lead or the coach to install arbitrary persistent instructions.

These are integration requirements for the future delegated path. The current
tests exercise ordinary runs and person-controlled routines with a fake provider.
