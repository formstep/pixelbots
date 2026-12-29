# 52. Projects are features of one product, and findings go through the lead

Date: 2026-12-25 · Status: accepted in its direction (Onur, 2026-12-25, in the words below); how findings
are passed on is the operator's design and is shown to Onur. Built with card #135.

## Context

Onur first thought of a separate copy of each bot in each project, then on 2026-12-25: "I want the
projects to be like for each feature in that repo. […] when I start a new project, I want the bots to have
fresh context, but they can still have the memory and other stuff from the other bots in the different
projects. So they should be able to interchange knowledge, memory, and ADRs. But the session for that bot
in that new project should be clean." And: "Travis should be able to let the other bots in the other
projects to know."

## Decision

1. A factory is one product. Its projects are that product's features. Another product is another factory.
2. The bots are one team. Each run starts with a new session and its own project's chat; memory, the
   glossary, ADRs and skills are shared by all projects.
3. A memory says which project it's from.
4. A bot leaves a finding for the lead. After the card's run the lead passes it on as a note, proposes an
   ADR or a term, or leaves it.

## Consequences

- No copies of bots for each project, and none of their instructions, permissions or memory twice.
- One more short run of the lead for each card that left a finding.
- The mark of what came from outside follows a finding wherever it's passed on.
