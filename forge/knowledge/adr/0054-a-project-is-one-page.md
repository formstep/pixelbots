# 54. A project is one page: its cards, its chat and what it's about

Archive note (card #255): the terminal drawings named below are preserved at commit `5316268a`.
Read one with `git show 5316268a:docs/design/terminal-after-review-screens.md`. The decision's text is unchanged.

Date: 2026-12-25 · Status: accepted (Onur, 2026-12-25). Changes ADR 50, point 1. Points 3 and 4 changed on
2026-12-26, after Onur had used the first version for a day (below). Points 1 to 4 are built (cards #147, #148
and #149). ADR 58 changes points 1 to 5.

## Context

Onur, 2026-12-25: "when you select a project in the chat, there is no connection with the board. I feel
like board and channel is completely separated". The two are linked in the code, but nothing on the screen
shows it: `chat` and `board` are two tabs, and the project is a setting they share. Onur also found it odd
to meet Travis among the projects. Shown three layouts, they took the recommended one.

## Decision

1. In the terminal the tabs are `Travis · projects · files · factory · settings`. `chat` and `board` go.
2. The lead's chat is the first tab, no longer a row in the sidebar.
3. `projects` opens on all projects, or on the only one there is. A project is one page: its cards in
   columns, with the rows `chat`, `files` (ADR 55) and `about` over them. Its chat, files, what it's about and a card each open over
   the whole width, and `esc` leads back.
4. There's no second view of the cards: no list beside the chat, no board behind a key, and none of every
   project's cards. All projects show how many cards each has, by column.
5. The iPhone has three tabs: Travis, Projects, Factory. A project's screen has its chat as the first row
   and then its cards. The Board tab and its `All` menu go, and the amber diamond opens the Travis tab.

**What points 3 and 4 said first:** a project's cards stood as a list at the left, with the chat or the
selected card at the right, and the board in columns was behind `b`. Onur on 2026-12-25, after using it:
"Only the columns", and "make stuff simple and not overcomplicate". They accepted the drawings of the new page on
2026-12-26.

## Consequences

- One shape in both apps. At 80×24 three columns fit, at 60×20 two; a row over them names the others.
- One way to each thing. The list, its groups and its width, `b`, `^j/^k` and `p` go with the old shape.
- The chat and the cards aren't in view together. The row `chat` shows the newest message, or what asks you
  there.
- What waits still stands at the end of the lead's chat (ADR 53).
- Every key has its place in
  [docs/design/terminal-after-review-screens.md](../../../docs/design/terminal-after-review-screens.md).
  `esc` always goes one level out: from a card opened in a chat to that card's project, so the way back to
  the chat is one key longer.
- [docs/design/project-page.md](../../../docs/design/project-page.md) has the study, its pictures and what
  spoke for the others.
