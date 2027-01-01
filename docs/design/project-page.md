# A project as one page: a new layout for Pixelbots’ terminal app and iPhone app

Status: option R accepted (Onur, 2026-12-25), with the study's own answers to its open questions.
Nothing here is built.
[ADR 54](../../forge/knowledge/adr/0054-a-project-is-one-page.md) says it in short.

A design study of 2026-12-25, made outside Pixelbots at Onur's request. Its pictures as text are in
[project-page/](project-page/); `python3 screens.py <folder>` there draws them as HTML, and `ios/` has
the phone's pages. Where a sentence rests on the code it says "verified"; the rest is judgment.

## 1. Today's problem, and its cause

Onur's words: "when you select a project in the chat, there is no connection with the board."

**The connection exists. It just can't be seen.** Verified in the newest code
(`…/worktrees/card-127/crates/forge/src/tui/`, uncommitted work on top of commit `fdf64049`). The
link itself is already committed there (`git show fdf64049:…/messages.rs`, line 369). It is in
neither `main` (`494f245d`) nor the installed Pixelbots (`fcabcbc2`), which have no board for each
project at all: this is about the Pixelbots the bots are building, the one in Onur's pictures.

- Picking a project in the chat's sidebar already turns the board to that project:
  `messages.rs:362-378` (`open` sets `picked` and calls `board.show`), with the rule in
  `picked.rs:67-73` (`board_of_picked`).
- It works the other way too: stepping to a project's board with `p` picks that project in the chat
  (`picked.rs:76-96`).
- Three exceptions blur it. With Travis picked, the board shows every project's cards (`all`,
  `picked.rs:70`). Going to `all` on the board leaves the chat where it was (`picked.rs:91-92`,
  tested in `mouse.rs:404-408`). With one project the board is always that project's
  (`picked.rs:69`).
- What is remembered: switching between the chat and the board keeps the selected column and card
  (`keys/nav.rs:34-48` only clears where a card was opened from). Changing the board to another
  project forgets the column, the selected card and the open card (`board/shown.rs:55-63`).
- A card opened from a card number in the chat jumps to the board screen and remembers the way
  back for `esc` (`cards.rs:45-58`).

**The cause** is the split at the top of the screen. `chat` and `board` are two top-level tabs, so
they are split by the kind of view, and the project is a hidden setting they share. On the chat
screen nothing of the board shows except a count in the sidebar (`3 left`). On the board screen
there is no sidebar; the project is named only in a row over the columns, and that row is drawn
only when there is more than one board (`view/board.rs:109-134`). In the header the board names
only the factory when there are several boards, and `acme / shop` when there is one
(`view/chrome.rs:214-224`; the file was being changed by a bot while I read it). So you change two things at once (the project, in one
place; the view, in another) and nothing on screen shows that they belong together.

## 2. The options

All three were tested against the same things: 80×24 must work; nothing is said twice on a screen;
arrows alone move and typing writes; one prompt under every page; no Waiting screen, no `#all`, no
chats with single bots (ADR 50, 51, 53).

### R. A project is one page (recommended)

**The idea:** the top tabs become places, `✹ Travis · projects · files · factory · settings`, and a
project is one page whose left side is its cards and whose right side is what is said: about the
project, or about the card you are on.

- **How chat and board become one thing.** The left pane is the board, written as a list: the
  project's name first, then its cards under `ready`, `in progress`, `done`. The right pane is the
  talk of whatever is lit on the left. On the project's name that is the project's chat; on a card
  it is the card's page. A card number in the chat lights that card on the left. You never leave the
  project to see its cards, and you never leave its cards to read its chat.
- **Travis** is the first tab, under his own name and spark, with the whole width for his chat.
- **What waits** stands at the end of Travis's chat, as ADR 53 says. `◆ 3 waiting` in the header
  opens that tab. An ask also shows on its card.
- **All projects** is the first screen of the `projects` tab: one block for each project, with what
  it is about, how many cards are in each column, who works on what, and `◆ asks you`.
- **Keys.** A project opens as a chat does today: you write, and `⏎` sends to the project. `esc`
  steps out one level each time: from writing to its cards, from its cards to all projects. On the
  cards, which are a list like today's board: `↑/↓` go through the project's name and its cards and
  the right pane follows at once; `⏎` on a card puts the keys in its text, with the keys a card's
  page has today (`↑/↓ scroll`, `v steps`, `^c stop`, `tab write`, `esc` back to the cards); `⏎`
  on the project's name writes to it again; `tab` writes to what is lit, as on every page with a
  list; `b` shows the cards in columns across the full width (today's board), and on the overview
  every project's cards (today's `all`). `^j/^k` go to the next or previous project from anywhere.
  `←/→` change tabs while the keys are on a list, as today. `^o` beside the header's count goes to
  what waits in Travis's tab and back to where you were, as `travis-first-screens.md` already has
  it. `b` is the one new key; it takes the place of `p`.
- **Mouse.** A click on a card, a card number, a project or a tab goes there, as today.
- **What goes.** The `chat` and `board` tabs. The sidebar's list of projects and its list of bots
  (a card's row shows its bot; the bots are on the factory page). The row of board names over the
  columns and the `p` key. The bookkeeping for "where did I open this card from". The separate page
  of quiet projects could become the end of the overview.
- **What it costs.** The list of projects is no longer always on screen: changing project is
  `^j/^k`, or one step out and one in. The columns view is behind a key. It is a rebuild of the
  sidebar, the board screen and the way a card's page is placed, while other cards are in flight.
  At 80 columns a card's title is cut to about 14 letters in the left pane. A project with many
  cards (the main one has 41 in the drawings' data) needs the list to scroll, with done cut to its
  newest few and a row that counts the rest, as the sidebar's lists are cut today; that isn't drawn.

Pictures: `r1` to `r4` in [project-page/](project-page/), each at 164×44 and 80×24.

### A. Linked tabs (the cheapest)

**The idea:** keep `chat` and `board` as they are, and make the link that already exists visible.

- Over a project's chat stands one row with its cards by column (`ready #63 · in progress #61 ● #62 ◆
  · done #58`); a number opens the card, and `→` goes to its board. The board keeps the sidebar, so
  the lit project is the same on both tabs.
- Travis stays first in the sidebar, as today.
- What waits: the end of Travis's chat.
- Removed: only the sidebar's `3 left` on the picked project, which the new row says.
- Cost: small, perhaps a few days. But it is still two screens, and "Travis on the projects page"
  stays exactly as Onur found it odd.

Its picture: `python3 screens.py <folder>` draws it.

### B. Board over chat

**The idea:** Travis gets his own tab, the sidebar lists only projects, and a project's page has
its board in columns at the top and its chat under it.

- It looks most like "a board with a conversation", and keeps the columns always in view.
- What waits: the end of Travis's chat. Keys as in R, with `esc` going to the columns first.
  Removed: the `board` tab and Travis's row in the sidebar.
- Cost: it only works wide. At 80×24 there are 18 rows and 54 columns beside the sidebar: the
  columns can't stand there, so the board would shrink to a row of counts, which is option A again.
  Five columns in 130 cells are already tight (titles wrap after 20 letters). A long backlog pushes
  the chat off the screen.

Its picture: `python3 screens.py <folder>` draws it.

## 3. Recommendation: R

1. **It answers the complaint at its cause.** The project stops being a hidden setting and becomes
   the page you are on. Cards and chat are two halves of that page at every size, 80×24 included.
2. **It is the board Pixelbots really has.** Bots keep the board; a person mostly reads it. A list by
   column shows every card whole at 80 columns, where today's columns show three of five and cut
   the rest. The columns stay one key away for the wide view.
3. **It settles Travis.** A row in a list headed `projects` makes him look like a project. With
   ADR 53 his chat is also where everything that waits is answered, and the header's count jumps
   there. That is a place of its own, and the same on the phone. The earlier opinion (leave him at
   the top of the sidebar) keeps one keypress, and loses on both points. He stays in view anyway:
   his spark turns in the tab while he works, and `◆ 3 waiting` stands beside it.
4. **It is where the design was already heading.** `travis-first.md` notes that the new version of
   Claude's projects is one conversation with a thread for each piece of work, and says "its
   threads are our cards". R puts the conversation and its threads on one page.
5. **One shape for both apps:** Travis, then projects, each project a list of cards with its chat,
   each card a page. See part 4.

**The strongest argument against it.** The columns board has just been polished, and R puts it
behind a key; and the list of projects, which today is always there with its `asks you` marks,
becomes a screen you step out to. Someone who works in three projects at once pays for that many
times a day. If that weighs more for Onur than the unity of the page, option A gives most of the
visible link for a tenth of the work, and R can still follow.

A middle form exists and I'd keep it in mind rather than build it first: at 140 columns and more,
the overview's list could stay as a third pane at the left. It costs a second layout to keep right.

## 4. The iPhone

The same three levels, and still three tabs:

| Tab | It is | Today |
|---|---|---|
| **Travis** | His chat, as the tab's own first screen, with what waits at its end | A row on Chats, pushed |
| **Projects** | The list of projects, without Travis | Chats |
| **Factory** | As it is | Factory |

- **Board stops being a tab and moves into the project.** A project's screen is what the terminal's
  left pane is: what it is about, a row `Chat` with the newest line and the dot for something new,
  then its cards under `Ready`, `In progress`, `Done`, drawn exactly as the Board tab draws them
  now. A tap on `Chat` pushes the chat; a tap on a card pushes the card. The prompt at the foot
  writes to the project from either.
- **A card is pushed inside Projects**, so back leads to its project, not to a different tab.
- **`All`** has no menu any more. The Projects list says for each project what asks and how many
  cards are left, and Travis answers "how are all my projects".
- **The amber diamond** switches to the Travis tab instead of pushing his chat over the tab you are
  on. The tab you left keeps its place, as tabs do.
- **The look doesn't change:** same rows, same prompt, same quiet tabs. Only the first and second
  symbols mean something new. I used the two existing symbols; a drawn spark for Travis's tab would
  be nicer and needs a new symbol.

Pictures: [project-page/ios/](project-page/ios/).

## 5. Which decisions it touches

- **ADR 50, point 1** says the lead's chat "is first in the sidebar". With R it is the first tab.
  The decision itself (one chat outside the projects, his) holds. This is the one sentence I am
  reopening, for the reasons in part 3.
- **ADR 50's consequence** that `all` is "the board's own view": `all` moves to the overview
  (`b` there). Still a view, not a place.
- **ADR 53** holds whole. Its point 5 ("on the iPhone the diamond opens the lead's chat") now means
  the Travis tab.
- **ADR 51 and 52:** untouched. Three places to write stay: Travis, a project, a card.
- **Say it once:** kept, with two choices to note. The sidebar's `3 left` and `its bots … on #83`
  go, because the cards say both. A project's chat no longer has the notice `◆ designer asks you
  on #62` while that ask waits: the card beside it carries the `◆`, and opening the card shows the
  ask. Pixelbots’ lines in the chat (`✓ #58 done`, with what the bot said) stay: they say when
  something happened and what came of it, which the list of cards doesn't. On the phone the notice
  stays in the chat, as the cards aren't on that screen. Empty columns keep their name and `0`, as
  on the board today.
- **Read-only screens, a prompt on every page, keyboard first:** kept.
- **The approved iPhone look:** kept; the tabs' meaning changes, as Onur already agreed for Travis.
- Written designs that would be replaced: `travis-first-screens.md` parts 1 and 8,
  `project-screens.md` parts 2, 3 and 5 as far as they place things, spec §17.2 and §17.3, and
  spec-ios §2, §5.2 and §5.7.

## 6. What would have to be built, in order

Each step leaves a Pixelbots that works.

1. **Travis's tab** (terminal). `✹ Travis` becomes the first tab in the header and his row leaves
   the sidebar; his chat takes the whole page. Small.
2. **The projects overview** as the `projects` tab's first screen, from data the sidebar already
   has, plus the counts for each column.
3. **The project page:** the left pane of cards (the board's data, drawn as a list), the right pane
   showing the project's chat or the card's page. A card opens in place. This is the large step.
4. **Columns behind `b`**, for a project and for all; remove the `board` tab, `p`, and the row of
   board names.
5. **Clean up:** the sidebar's bots list, the quiet page folded into the overview, the design
   documents and spec.
6. **iPhone:** Travis tab and Projects tab (small), then the project screen with `Chat` and cards
   and the removal of the Board tab.

Steps 1 and 2 are worth doing even if 3 is put off: they already separate Travis from the projects.

## 7. The questions, answered as suggested

1. **In the terminal, is Travis a tab of his own?** I suggest yes.
2. **Do the columns stay, one key away?** I suggest yes for now, and look after a few weeks of use
   whether anyone opens them. If not, they can go, and with them a good deal of code.
3. **Does the always-visible list of projects matter more than one page for each project?** I
   suggest no: `^j/^k` and the overview carry it. If yes, build option A first.
4. **On the iPhone, does a project open on its cards (with `Chat` as the first row) or on its
   chat?** I suggest its cards: the prompt there already writes to the project, and progress is what
   one checks on a phone. It costs one more tap to read the chat.
5. **May `All` go on the iPhone?** I suggest yes.

## 8. What I did not do or could not check

- I ran nothing: no build, no tests, no app. The key handling in part 2 is a proposal on paper and
  was not tried against every screen's existing keys.
- The phone's card screen is the approved mockup unchanged but for the tabs, so it shows #61 as
  working at 10:36 where the other drawings have it asking.
- I did not look on the web. What I say about other tools' habits is from experience, not checked
  today.
- The drawings show one made-up factory. A project with 40 cards, a board with columns of its own,
  no color (`NO_COLOR`), 60×20 and light mode on the phone are not drawn.
- The code in card-127 is uncommitted and was changing while I read it; line numbers are as of
  this afternoon.
