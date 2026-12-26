# The terminal with a sidebar, pixel faces, and the iPhone's tabs

Drawn on 2026-12-26 with Onur, outside Forge, on a canvas only Onur can open:
https://claude.ai/artifact/3Et4MEaiDmkJRJphbnnhuV

**Accepted by Onur on 2026-12-26**, as they stand. What's under "Older decisions this reopens" is
replaced by them. The faces' shapes are placeholders: Onur sees the real ones first (card #195).

This folder has the same nine drawings as pictures and as HTML. They are
drawings in a browser, not prints of the terminal: the cell grid is close, not exact. Every page
shows the made-up factory acme and its project shop.

| File | Shows |
|---|---|
| `terminal-1-project-board` | A project lit in the sidebar, its header `board · chat · files · about`, the columns |
| `terminal-2-project-chat` | The same project's chat |
| `terminal-3-bot-work` | A bot lit in the sidebar: its cards in every project, the one it works on first |
| `terminal-4-waiting` | What waits for Onur, each ask whole, answered there |
| `terminal-5-factory-chat` | The factory's chat, where the lead answers what belongs to no project |
| `terminal-6-80x24` | 80×24: the sidebar is hidden, `esc` brings it back |
| `iphone-1-waiting`, `iphone-2-project`, `iphone-3-bots` | The three tabs: tray, projects, a pixel face |

## What Onur said

- A left sidebar with projects, bots (for the selected project), factory, settings. A header over
  the page for what is selected: chat, board. A selected bot shows what it's working on.
- "I want to get rid of Travis." Asked whether the lead should go too, become a hidden router or be
  called manager, Onur kept it: a bot like the others, named `lead`.
- "Make the bot avatars special", as pixel art. Then: "Make them smaller."
- The iPhone uses the faces too, and its bottom tabs may change.

## What the drawings add (not Onur's words)

- The top tab row goes. The sidebar is: `◆ waiting 3`, projects, bots, knowledge, factory, settings.
- A bot's header: `work · instructions · permissions · skills · memory`.
- Waiting is a page again, since Travis's chat held what waits. The factory gets a `chat`.
- Sidebar rows of bots show a face and a name, no state: the cards and the bot's page say it.
- Faces: 6×3 pixels in three cells on one row, which needs sextant characters; 6 cells on two rows
  in half blocks on a bot's page; 8×7 square pixels on the iPhone. The shapes are placeholders.
- iPhone tabs: tray (waiting), projects, a pixel face (bots). Use and settings behind the factory's
  name at the top, not drawn.

## Older decisions this reopens

- No `chat` or `board` tab, and "only the columns" (ADR 54, `terminal-after-review-screens.md`).
- No Waiting screen (ADR 53). Travis's own tab (`travis-first.md`).
- The iPhone's tabs Travis, Projects, Factory.

## Settled since

- The bots list always shows the whole team: bots are one team (ADR 52).
- The prompt on a bot's page writes in the factory's chat, with that bot addressed; the answer
  stands there. Chats with single bots don't come back (ADR 51).

## Open

- Under which width the sidebar hides. Drawn: hidden at 80 columns, shown at 160.
- Whether sextants draw in iTerm2 and Terminal.app. Not tested.
- At 160 columns with the sidebar, a card's title wraps where it stood whole before.
