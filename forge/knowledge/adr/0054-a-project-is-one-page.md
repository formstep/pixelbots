# 54. A project is one page: its cards beside its chat

Date: 2026-12-25 · Status: accepted (Onur, 2026-12-25). Changes ADR 50, point 1. In the terminal points 2 and 3
are built (cards #147 and #148); the `board` tab goes and the columns stand on the page with card #149.

## Context

Onur, 2026-12-25: "when you select a project in the chat, there is no connection with the board. I feel
like board and channel is completely separated". The two are linked in the code, but nothing on the screen
shows it: `chat` and `board` are two tabs, and the project is a setting they share. Onur also found it odd
to meet Travis among the projects. Shown three layouts, they took the recommended one.

## Decision

1. In the terminal the tabs are `Travis · projects · files · factory · settings`. `chat` and `board` go.
2. The lead's chat is the first tab, no longer a row in the sidebar.
3. `projects` opens on all projects, or on the only one there is. A project is one page: its cards on the
   left, listed by column; on the right its chat, or the card that's selected.
4. The board in columns stays, behind `b`: a project's, and on the list of projects every project's.
5. The iPhone has three tabs: Travis, Projects, Factory. A project's screen has its chat as the first row
   and then its cards. The Board tab and its `All` menu go, and the amber diamond opens the Travis tab.

## Consequences

- One shape in both apps, and it works at 80×24, where columns don't.
- The list of projects isn't always in sight any more: `^j/^k` go to the next one, `esc` back to them all.
- What waits still stands at the end of the lead's chat (ADR 53).
- Every key has its place in
  [docs/design/project-page-screens.md](../../../docs/design/project-page-screens.md), which Onur accepted
  on 2026-12-25. `esc` always goes one level out: from a card opened in the chat to that project's cards,
  so the way back to the chat is one key longer.
- [docs/design/project-page.md](../../../docs/design/project-page.md) has the study, its pictures and what
  spoke for the others.
