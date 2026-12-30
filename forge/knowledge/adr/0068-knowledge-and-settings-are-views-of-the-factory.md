# 68. Knowledge and settings are views of the factory

Date: 2026-12-30 · Status: accepted (Onur, 2026-12-30). Built with card #269. Changes ADR 58, points 1 and 4.

## Context

The sidebar ended with three places that are all about the factory: knowledge, the factory and the settings. They
stood under the bots, where a long list pushes them away from what waits, though the factory's chat is where you
talk to the lead and where a project or a bot is asked for.

## Decision

1. The places are, in this order: what waits, the factory, the projects, the bots. What waits and the factory are
   one group and always in view; only the projects and the bots scroll.
2. The factory has `chat`, `activity`, `used`, `knowledge` and `settings`. It opens on its chat the first time, then
   on the view you left it on. What the two pages hold stays as it was.
3. `/knowledge`, `/settings`, `/secrets` and every link to the two go straight to the view.
4. Without a factory there's one place, `factory`, with the views `new`, the form that makes one, and `settings`.
5. The iPhone keeps its tabs.

## Consequences

- The list of places is two rows shorter and ends with the bots.
- From 110 columns knowledge and the settings have a header, so two rows less. Under that they're one step further
  from the places.
- At 60 columns the five views fill the header, and the place's name stands in the page's first row.
- Only what waits has no views.
