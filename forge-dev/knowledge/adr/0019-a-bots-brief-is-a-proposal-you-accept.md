# 19. A bot's brief is a proposal you accept

Date: 2026-12-19 · Status: proposed (M5); changes what bots may do in the factory folder, so
Onur's to accept

## Context

Spec §9.3 step 1: product-owner interviews you and "writes the spec to `knowledge/briefs/`".
The factory layout (§2) calls that folder "specs proposed by product-owner", and §5 has
domain-expert "propose to `knowledge/`". Bots don't write the factory folder: it's a privilege
boundary (`workspace.rs`), and a bot changes a factory file only by a proposal you accept, as
with a skill (§5.2) or rules for the team (§8.4). Appendix A's proposal kinds name no brief.
Nothing says which bots may propose one, or what happens to a brief that's there already.

## Decision

- **A proposal.** A bot proposes a brief with the tool `propose_brief`: a name, the whole
  text, and why. The ask (kind `brief`) shows the file it would make, the text as a diff from
  nothing, why, and whether the run read untrusted content; nothing is written until you
  accept it, and you may edit the text first (`e`), as with a skill change. The run goes on
  meanwhile: the proposal is itself the ask, so the tool asks no permission of its own.
- **A name, never a path.** The bot gives a name (lowercase letters, digits and `-`, as a
  bot's id); forged makes the file `knowledge/briefs/<name>.md` when it's proposed and again
  when it's accepted.
- **New briefs only.** A name something has (a file, a folder, a link) is refused when it's
  proposed, and when it's accepted: forged makes the file only if nothing has the name, so a
  brief written since is never overwritten. One brief of a name waits at a time, from any
  run. Changing a brief is yours, or a later decision's.
- **Written as Forge writes the factory folder.** On your accept forged makes
  `knowledge/` and `knowledge/briefs/` if they're missing, only as plain folders really inside
  the factory folder (a link there is refused), writes the text beside the file and links it
  into place only if no file has the name, and answers the proposal. The text is checked when
  it's proposed, edited and accepted: not empty, at most 64 KB, no character a diff wouldn't
  show, and no secret the run's project knows; the reason is one plain line. The file is left
  uncommitted, for you to commit. `knowledge/` isn't a guarded file, so no trust is kept.
- **Its own rule.** `propose_brief` is a fourth board action (§8.1 puts knowledge in that
  family): `board = { propose_brief = "always" }`. With no rule it's `never`, and the tool
  isn't offered; `ask` and `always` both offer it, as the proposal asks anyway. A call is
  decided as a board call is and journaled with the run's other decisions: one that can't be
  proposed (a name that's no file's name, a text or reason that can't be shown) is refused
  before it's decided; then a `never` refuses it, and `ask` or `always` lets it through,
  journaled `allow`, as the proposal is the ask. No bot has the rule until this is accepted;
  then the default team's product-owner gets it.
- A brief accepted is made at most once: a plain file there with its very text is that brief,
  written before forged stopped or its answer failed, and accepting answers it.
- `run`, `mac` and `team` answers are refused: a proposal is accepted (`once`) or rejected
  (`deny`), once.

## Consequences

- §9.3's intake is: you ask product-owner for a feature; it interviews you, proposes the brief
  and makes the cards in Ready (ADR 15). The cards don't wait for the brief: you accept it in
  Waiting while the work goes on, and a rejected brief takes no card back.
- A brief of a name that's taken needs a new name; rewriting one by proposal would be a
  change like a skill's, with its diff and its stale check, and isn't built.
- M6's glossary terms and decisions (domain-expert's proposals) are the same kind of whole-file
  proposal to `knowledge/`, and can follow this one.
