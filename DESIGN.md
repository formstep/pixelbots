---
name: Forge
description: A calm terminal interface. One monospace size, two weights, one accent; green and coral for status and diffs only; cool colors for what a message marks up.
colors:
  canvas: "#101114"
  panel: "#1B1D22"
  rule: "#24272D"
  text: "#D9DBE0"
  muted: "#8E929B"
  accent: "#D9A55B"
  good: "#86C79A"
  bad: "#E39187"
  bot-sky: "#7FB4E0"
  bot-violet: "#B79BE8"
  bot-teal: "#6FC7C1"
  bot-rose: "#E59BC0"
  bot-lime: "#B5C86A"
  bot-orchid: "#D97FD9"
  bot-indigo: "#8E8EBE"
  bot-ice: "#A3EDF7"
  bot-straw: "#F2F06E"
  bot-plum: "#A882A6"
  bot-moss: "#8D9607"
  bot-lilac: "#C8C8F8"
  mark-heading: "#A4B4F4"
  mark-code: "#8CCBDA"
  mark-link: "#7FB4E0"
  code-keyword: "#BE9CEC"
  code-name: "#8FB8F0"
  code-string: "#C6CF92"
  code-number: "#DFA8CC"
typography:
  body:
    fontFamily: "the terminal's own monospace font"
    fontWeight: 400
  strong:
    fontFamily: "the terminal's own monospace font"
    fontWeight: 700
spacing:
  mark: "2 cells"
  margin: "3 cells"
  card-pad: "2 cells"
  answer-key: "3 cells"
  measure: "100 cells"
  verb: "9 cells"
  block-gap: "1 row"
---

# Design System: Forge

**For the Mac app and the iPhone app read [apps/ios/DESIGN.md](apps/ios/DESIGN.md) instead,** also when a skill
names `DESIGN.md`: they have their own color, type, components and marks of a state, say "needs you" where a
terminal says "asks you", and take the place of these screens.

How Forge's terminal screens look today, for whoever changes them. A draft taken from the code, the
spec ([docs/spec.md](docs/spec.md) §17) and the [mockups](docs/design/README.md). The spec decides
how screens behave, and `crates/forge/src/tui/theme.rs` holds the colors: change them there first,
then here.

## Overview

Forge is read in glances. Most of a screen is plain text on a dark canvas; what asks for the person
is in the one accent; a bot is told by its face and its hue. Space does the work that boxes and
lines do elsewhere. A gray background means "you act here": the row the keys are on, an ask, and a list or a
box open over the page. Nothing else has one: not a side pane, a message, code, the prompt or a
form's field.

## Colors

- **Text** and **muted** carry nearly everything. Muted is for what helps but isn't the point:
  times, hints, Forge's own notices, a label before a value.
- **Accent** is the person's: "you", the selection, a question waiting on them, the answer Forge
  recommends, a card number that opens. Never decoration.
- **Good** and **bad** are for status and diffs only, always with a glyph or a word.
- **Bots' hues** color a bot's face and its name, nothing else. None is near the accent, green or
  coral.
- **Marks** color what's marked up in a message, a card's text or a file, yours or a bot's:
  a heading and a list's bullets, code between backticks (the backticks themselves are muted),
  a link's words, and the parts of a code block that names its language; a block that names none
  is in the color of code. They're cool colors, none near the accent, green or coral, so nothing
  marked up looks like a status. Whose words they are, the edge and the head say, never a mark's
  color. An added or removed line of a `diff` block is green or coral: it's a diff.
- **Canvas, panel, rule** are the screen, an ask or an open list, and what's picked. The thin
  dividers and a bot's bar have the last one's color too.

Every row of a bot's words starts with a muted `│` in the marks' column, with color and without;
nothing of Forge's or the person's has one there. Every row of what the person said, in a chat or on
a card, starts with a thick `▌` there, in the accent, and so does a form's field while they write in
it; nothing else has that. What a card of theirs asks for has neither: it's the card's own text (see
"A card's page"). What a `!` command printed has a faint bar of its own under theirs, set in by 2 cells: they
didn't write it, and it can say anything. With `NO_COLOR` there is no color at all, backgrounds
included. Every difference must survive that: bold, a glyph, a word, a `│` edge or reversed video
carries it. There, a code block and an ask's box, told apart by colors otherwise, get a `│` edge of
their own. The prompt needs nothing more there: its two rules are drawn either way. The one
exception is the QR code of `forge phone pair`, always black on white: a camera reads it, and many
can't read one with its colors swapped.

## Typography

One font and one size, the terminal's. Two weights:

- **Bold** for a name, a title, and what the person must not miss in a sentence.
- **Regular** for the rest. Underline marks only what can be opened.

In a message, a card's text and a file, marks are drawn as what they mean, whoever wrote them.
`**bold**` is bold in the text color and
`*italic*` is italic. Headings are bold in their color: a first has a muted rule under it, as wide
as its words, and those below a second are italic too. A list's bullets are `•`, a list item's rows
hang under its first word, and a fenced block is set in by 2 cells with its spaces kept. Code is in
its color between muted backticks, so every word is in the same cell with `NO_COLOR` too. Struck words keep their `~~` and a task its box, muted, and each row of a
quote starts with a muted `▎`. A link is its words, in their color, then its address in parentheses,
muted and whole, never underlined: only a card's number opens. A bare address has a link's color.
A picture is the muted word `picture`, its words and its address: nothing is loaded. Code under a
list item or in a quote is set in from the words it's under. A text cut to a line or two loses its
marks, but for `~~`. Full Project About text is all muted, retaining block layout, bold and italics.

Each line stays a line in messages, cards and asks. Only `.md` files join hand-broken paragraph
lines and list continuations, then wrap to the window. Two-space breaks, a line-ending `\`, code,
tables, headings, quotes' own lines and literal blocks keep their source breaks. Leading front matter
keeps its source line breaks and indentation. Joining already-read words recognizes no new marks
across a source break and changes no stored text. Other allowed file endings, including a log kept
as `.txt`, stay as written. No key switches to the source:
`forge file show` prints a kept file's source, and Knowledge's source remains at its path.

Anything else, and any mark that doesn't close, stays as written. An ask is never read for markup;
a mention's message is a message, not an ask, and is drawn as one.

A line of a message is at most 100 cells wide. Sentences start with a capital; labels, views and
keys are lower case. `·` joins short facts on a line, `…` marks a cut, `⋯` marks rows left out, or
a long run of blanks (`⋯ 400 blanks`).

## Layout

Space is counted in cells across and rows down.

- **One left edge.** Every screen has 3 blank cells at its left and right, the header and the footer
  too, and a pane's text starts on that column (`view::MARGIN`).
- **Where the keys are,** one row of the screen is lit, and no other: from edge to edge of its pane, its mark `›` in
  the accent. Every other list's selected row, and the place and the view you're in, have a muted `›` and no
  background: that's where you come back to, never the cursor. In the prompt the cursor blinks, so nothing is lit.
  Without color what's lit is reversed. `view/cursor.rs` has the rule, and every page calls it.
- **A list's selected row** has its mark `›` in the margin, 1
  cell in, never against the lit edge. In a panel (an ask) the marks stand on
  the text's edge instead, and what isn't marked keeps their 2 cells blank.
- **Lines are solid.** A line down the side of something is a background, never a character: a
  terminal that spaces its rows shows a column of `│` or `▌` as dashes. `Theme::solid` draws a bar so.
  Without color the characters are all there is, and they stay.
- **The sidebar** is 29 cells and its line, at the left from 110 columns; the page has the rest. Its marks are in
  cell 1, its headings start in cell 3, and what stands at the right ends in cell 27. Every name starts in cell 7:
  cells 3 to 5 hold a bot's face, or the `◆` or `↓` of a row in their middle, or nothing. One blank row stands
  between two bots, so their faces don't touch, and two between the groups. Where not all of it fits, the groups'
  second row goes first, then the ones between bots, all at once, then the groups' other one, and then projects and
  bots scroll as one list under `waiting` and `factory`, which stay, down to the sidebar's last row. The place
  you're on has its `›`, its name in bold. `+ new project` is the last row under the projects, muted, with its `+` in
  cell 4 and no blank row before it. It's no place: while it's lit the page beside it stays, with its view's `›`
  muted, and the place that page is of has no `›`. Under 110 columns it has the screen to itself, once you ask for it.
- **What a project is about** has its facts over its text, their names muted in a column of 9 cells: `folder`,
  `main` if it's that one, `bots`, `routines` and `used`. A folder that isn't linked on this Mac says so in the
  accent, with the command that links it. A routine too long for its row breaks after a `·` and goes on 2 cells
  further in, so the next one's name stands out.
- **The columns** share every cell of the page's width, up to 40 each, the first ones taking what an even split
  leaves over: two at 60 cells, three at 80, all five from 120. A card's text ends 1 cell before its
  column does: inside its own lit card, and clear of one lit in the next column. A column without cards
  isn't there. Those out of view are named in a muted row over the others, with their counts, on the side
  where they are. A title takes up to two rows. Where the screen has no blank rows between its parts, it does
  so only if all of its column then fits, else one. Without any card the prompt says what brings one: `Write to shop for a first card`. An open card's facts name only what it has: no
  priority while it's normal, no missing description.
- **Waiting** has the asks under each other, oldest first. One is open, the lit one, with a blank row before it and
  after it, and every other is a row: the face, who, the card's number and title, and at the right what it asks in a
  word or two (`done?`, `run a command?`), after `!` or `×` in coral if there's something to know. Once you've
  answered one, `answering…` stands there instead, muted, until Forge replies. The title gives way first, then the
  bot's name, never the number or what's asked. A project's name stands there only for an ask from a chat. The
  open one is on a panel, under its first row, and has its answers' keys in the accent; while the keys are
  elsewhere it stays open without either. Its first row keeps the `!` at the right only where nothing under it says
  in words that its run read content from outside. A bot's question and its last message have their `│` there too.
  Inside an ask there are no blank rows here, at any size, but for one in a done card between its answers and what
  helps you decide, while there's room for it.
- **Knowledge** names only the groups that hold something. A document's head is its title, and its kind
  while it's pinned. Who made it and when is on its line in the list, and in the head only where that line
  cuts it. Its path stands under them, muted, and `⏎` opens the document there. The prompt's rule says
  nothing of one that opens. Of one that doesn't it says `× not opened:` and why, in coral, until the next
  key, without its name: that's the lit row. A project's file that doesn't open says the same. Of a document
  that isn't plain Markdown a copy opens, and the rule says so, muted, as for a project's file.
- **A project's files** are one row each: the name, and at the right who wrote it and when, which give way
  to a long name. `! ` in the accent stands before the name of one written after its run read untrusted
  content, and is never cut. Over the text, and staying there, stands why, and the number of the card it was
  written for, which opens it. No path is shown, as it has none: `⏎` opens a copy, and the prompt's rule
  says so, muted, until the next key.
- **Two panes side by side,** where the page has 110 columns: a list with what's selected in it beside it. Space is
  the edge between them, and a lit row is lit up to it. Without color it's a line.
- **The chat** has a margin of 3 cells on each side. A chat shorter than its page ends at the
  prompt, with the blank rows above it; a card's page starts at the top. One blank row stands between blocks: a message
  with what was done under it, Forge's notices, the ask. A bot's messages in one run stand under one
  name until someone else speaks or 5 minutes pass; with details on, each has its own. Inside a
  message one blank row stands around a fenced block, above a heading and wherever the bot left some;
  a table's rows are spaced where one wraps. Above the oldest loaded message, 3
  rows are held for what's said of older ones, its words at the bottom: a longer reason grows up
  into them, so the messages never move.
- **A card** starts in the marks' columns, with 2 cells inside each side, and is at most 102 cells
  wide. Its parts are the head, the box, the facts and the answers. An answer's key has a column of
  3 cells, and what the answer does wraps beside it, not under the key. A name (`in`, `reason`, a
  fact's `as`) has a column of 9 cells, as a tool call's verb has, and its words wrap beside it. In
  a card with less than 24 cells left for them, a name is followed by its words.
- **Blank rows around a screen's parts,** and between a card's, appear from 30 rows up. A card's box
  then has one inside its top and its bottom, and one between what it holds of different kinds: the
  command or file, a file's change, the named rows. Below that, words come before space: a
  card's facts follow one another in a line (`in the project · as you`) where that takes fewer rows,
  and in the chat an ask that needs it has the blank row under what stands at its top too. Every page under a header but
  a chat then has a blank first row, on both sides where it has two panes, and
  `activity` has one between its groups. One stands over the header and the sidebar too, so nothing touches the
  terminal's edge; a page without a header starts on the sidebar's first row. The prompt has one
  over what you write and one under it in a terminal of 38 rows or more, where the screen above
  keeps its own. The rows your text grows by never take a screen's blank ones, so nothing jumps.
- **The terminal's size decides:** from 60×20 up, every screen at 80×24.

## Elevation & Depth

Two steps, by background only: a panel on the canvas, and inside a panel a box back on the canvas's
color. What's picked is lit one step lighter than a panel, on a panel or not. The box holds words
that aren't Forge's: the exact command, the folder, a bot's reason. The box starts 1 cell inside the
panel, and its text is on the card's text edge. What Forge says about the box stands outside it,
but for the muted names of its rows: words that go on to another row stay beside the names'
column, so nothing a bot wrote starts a row where a name does.

## Components

- **Header:** the views of the place you're on, 4 cells between them, the current one in bold with a `›` 2 cells
  before it. That's lit where the keys are on the views alone, and in the accent among the places too, as `←/→`
  change the view from there. Waiting has no views, so beside the sidebar it has no header. Where the sidebar is
  hidden the place's name stands first, in bold, and **◆ N waiting** is at the right with a muted `^o`. Where it
  doesn't all fit, these go in this order: one of the cells between the names, `^o`, the word `waiting`, the name,
  which the page then says in its first row. The number never goes.
- **Footer:** one row across the terminal, the keys that work now, how to move first, then how Forge is doing:
  `● Forge is on`, or `● on` where the keys need the room. It names no key that what's selected
  doesn't take, nor what the page says already: an empty composer names `@` and `/`. `⏎` says what it goes into
  (`⏎ cards`, `⏎ open #85`). Where they don't all fit, the hints you can do without go first, then the state
  gets shorter, then an ask's answers go, all at once, as its card has each by its key, then the other keys,
  from the end. `esc projects and bots` is `esc back` where that saves a key.
- **Message:** the bot's face and name, and with details the time, then its words, then what it did. A face has 3
  cells and the name follows after one; the bar stands under the face's third cell, and the words under the name.
- **A card's page:** its title and one line of facts stay at the top, and under them, in a row of its
  own, where its work is: how many of your files its copy won't have and what's brought along, then its
  branch and how much changed, then how to try it, then the commit it came in as. It doesn't name its
  copy's folder: `forge card show` does. What it asks for is the card's own text, not a message: on the
  title's edge, with no name, time or bar. A bot's has one muted line over it, `▟█▙ written by lead`, the
  name in its hue and not bold, then `· ! tainted` in the accent if a run that had read untrusted content
  wrote its title or its text, and `│` down its side, so it never passes for yours. Over a text of yours or
  Forge's the mark is about the title, so it's the first of the facts: `! tainted title` in the accent.
  Without a text it's `! tainted` there. It never stands in both places, and never on your text. A muted
  rule as wide as the text's column, a blank row on each side, parts the text from what was said; without a
  text, or with nothing said, there's none. What was said follows, drawn as in the chat. The card's history
  is hidden: `v` shows it among the messages, by time, with the runs' steps. It opens at the newest message,
  or at its top while no run has started. Where its details don't load, all else is there: its text is drawn
  as a bot's under `·  written by someone`, and why (`× who wrote its text didn't load: can't reach forged`)
  stays under the facts in rows of its own until they do, over the row that's blank or says what's above.
  What a key came to takes the reason's place until the next key. Without a text, the first fact is
  `title by someone`, muted, until it's known who wrote it, and the reason is `× who wrote its title didn't
  load: …`.
- **Forge's line about an ask:** muted, on the text's edge. While the ask waits it's whole and ends in
  `^o shows it`. A plain yes leaves none, and neither does an ask Forge took back: `v` or `/details` shows them
  with the steps, each in its place by time. One that stays (a no, a rule you kept, a command you edited, an ask
  that ended without you) names a command by its first row, cut with `…` before its closing quote:
  ``you denied `cargo fmt --all && …`, and developer is told why: "…"``. Your words, a rule, a file and a tool
  are never cut, and a command only at its first line break or where that saves a row. With less than 12 cells
  left in the row, the command gets the next row too. An ask that ended with no answer line under it says how at
  its end: `· you said no`, `· you said yes`, `· ended without your answer`, or `· Forge took it back`. A mention
  doesn't.
- **Roll call's line:** while bots read for your `@all`, one muted line stands last in the chat, on
  the text's edge: `9 bots haven't finished reading`. It names no bot, not even the last, and has no
  face and no time. It goes when the last has finished.
- **Table in a message:** no borders. The head is bold over a muted rule, with 2 cells between
  columns. Cells wrap in their column. Where the columns can't fit, each row is stacked: a muted
  label, then its value.
- **Mouse:** a click goes where a key goes and does nothing a key would be needed to confirm: a place, a view, a
  row, a card's number, a card's run, a folded line. A card's number that opens is
  underlined in the accent, in a message and on a card alike. The wheel turns what's under it,
  and a click on a row that counts what's out of view (`↓ 8 more`) brings it in. A click in a list of
  commands picks one; `⏎` runs it.
- **Tool call:** a muted verb in a column of 9 cells, then what it acted on: `propose  term Order`,
  `call     github create_issue`. Folded, one muted line under the last of a bot's messages in a
  row, for all it did there, edits first: `· 2 edits · 3 commands · 4 reads · × 1 failed`, or
  `· 9 steps · × 1 failed` where that doesn't fit. A run that has ended stands as its last message, and
  the line under it counts the others too: `· 6 earlier messages · 4 edits · × 1 failed`. Opened, all
  of it stands above that line, which keeps its row. A click on the line shows that run's calls above
  it, each under the message it followed and set in by 2 cells, and another folds them; the line
  stays where it is. A project file a run wrote is named first in the folded line, underlined in the
  accent, `! ` before it if it's marked, and a click on that opens the file:
  `· wrote ! websites.md · 12 reads`, or `· wrote 2 files · 12 reads`. One that's gone is muted.
- **A cut line of short facts** (`a · b · c`) loses whole facts from its end, not half of one.
- **Prompt:** one composer at the foot of every page, the chat's too, from edge to edge of the page. It stands between two rules, its own and the footer's, on the canvas:
  no background, no box and no bar. A clickable `❯` in the margin marks the input, muted away from
  the prompt and amber while typing. The recipient is brighter than the shortcut hints.
  Your text starts at the margin, where the header's and the
  footer's words do. The cursor is in it while the keys are the prompt's own, and only then. It grows with what you write, up to a third of the body and 12 rows at
  most, then shows the rows around the cursor. With the keys elsewhere it has one row of text: what
  you could write, or a draft's first row, ending in `…` if there's more. Its rows come off the
  screen above. The places, where they have the screen to themselves, have none. `n` on a permission ask or
  a finished card, or `e` on a bot's question, puts the keys in the prompt of the page you're on. The rule says who goes on with what you
  write, and your draft is set aside until you're done. If the ask goes, `⏎` sends nothing, and `esc` leaves
  your words in a line where it stood. Wherever that line isn't in view, the rule says where:
  "your words are on #80". Where the words of two went, a no that may have arrived is told of first, and where
  the other's words are once that's gone, never while you write.
- **What the prompt's rule says** is set into it with a blank to each side, so the rule goes on
  around the words. At the left is who a message starts while you confirm it, then what came of the
  last one: the bot's face and name and `is on it · its answer is in shop's chat`, or `×` and why
  it wasn't sent, and first where it is if you've begun another draft (`× not sent, it's in the factory's
  chat: can't reach forged`), or `!` in coral where Forge can't know whether your no arrived (`! may have
  arrived, your words are on #80: its ask is gone`). A message that goes to a card names it first: `goes to #80, and starts developer`,
  `… starts its workflow` or `… waits there until its work ends`. Once sent, in the chat too, the
  rule says `its answer is on #80`, and the number opens the card. The keys and the wording give way
  before the number, which is never cut. Bots that only `@all` asks are counted there, not listed: `asks all 13: they only
  read, and answer if they have something to say`, and once sent from a page `asked all 13 · any
  answers are in the factory's chat`. One alone is named. While you confirm, the wording, the keys and the named
  bots' projects give way before the count, which is never cut. At the right, in bold, is the number
  a message from this page is about (`#61`, `run #152`) while you write. It never gives way: the
  words at the left are cut first. It names no place, since the sidebar or the header does. What a key on a card came to stands at the left too,
  until the next key. A project's file has
  no number there: its row keeps its `›` while you write. On a card's own page it isn't there: the title
  says it. In the chat, `↓ newer messages pgdn` stands on the same rule while there's more below. It's
  the only hint about scrolling there, in the same words whether or not you've written something.
- **Under a page** the empty prompt says where you'd write and about what: `Write to shop about #61 · @
  a bot`, `Write to lead · @ another bot` where the factory's lead answers, and on a bot's page `Write to developer in
  the factory's chat`. `@ another bot` goes while there's none. Every bot is shown by its id, the lead too. The completion list lies over the page, right above the prompt, and its rows are
  blank to each side.
- **Hidden prompt:** `⇧tab` hides it on every screen and the screen gets its rows, down to the
  footer's rule. It's drawn again while you write (`tab` on a page, any letter in the chat) or while
  it says what came of a message, and `esc` puts it away. It never has the keys unseen.
- **Ask card:** the head, in bold after `◆`, the sign of what waits, who wants what in as few words
  as say it (`developer wants to run a command`: that it isn't allowed yet goes without saying), and
  a warning under it if there's one, after `!`; the box with the exact command alone, then the
  secrets it's `given`, `in` its folder and the bot's `reason`; the facts, each a muted name and its words (`as  you, on this Mac`,
  a proposal's `file` and what `accept` does to it), and over them, after `!` too, what makes an
  answer fail or what Forge can't show; the answers, each by its
  key, `e` too, only the recommended one's key in the accent. `↑/↓`
  pick an answer, marked `›` and lit across the card, and `⏎` gives it. None is picked at first, so
  a `⏎` meant for something else answers nothing.
- **An ask that doesn't fit** says what it leaves out in one row, in the accent: `⋯ 3 more lines · forge
  approval show 7`, or `⋯ 3 more · …` in a narrow one. On a card's page all that's under the card's title
  goes first. A command's ask then gives up its `reason` from the end, the row of `e` (uncounted, and never
  once it's picked), a long `rule` whole, `in`, its facts and what it's `given`, and only then rows of the
  command, from its end and never the first. Where a command's row ends in a muted `…`, more of it is left
  out. Every other ask is cut from the end of its box. A done card in Waiting gives up the bot's words, then
  the line of the files, and nothing else. Once none of those words show, the `⋯` row stands right under the
  answers and counts all that's left out. It never goes: below that the page is read on in, with `… 2 more
  lines · pgdn`.
  On its card's page it gives up the files, then `not tested`, then what `y` does from its end, and says so in
  the `⋯` row; the question, the keys and the warnings stay longest.
  In what an answer covers (a command, its folder, a
  file, a call, a rule) more than 8 blanks in a row are a muted `⋯ 400 blanks`, and the words after them stay
  in that row. A `⋯` of the bot's own there is `⟨U+22EF⟩`.
- **Forge's own item on Waiting that doesn't fit** (an interrupted run, one that isn't started yet) keeps its
  first row, its title and its keys. What explains it gives way from its end, and its last row ends in `…`.
  The runs that may go on after a limit are never left out: `y` is about them.
- **Mention card:** the head, a muted line that says where its message is and what `o` does, while `o`
  would do something, then `y` and `n`. The message itself stands once, as a message: in the chat
  where the bot wrote it, and in Waiting drawn the same way above the card.
- **Question card:** `asks you`, the question behind `│`, then its choices, each by its key, and `e`. The
  choices are the bot's words without a `│`: the key before them is Forge's, and picking one only sends those
  words back. If its run read content from outside, a warning stands right above the answers. `e` takes your
  words as `n` does (see Prompt), and an empty `⏎` sends nothing. `y` and `n` do nothing.
- **Done card:** the question in bold, `Is it done?`, or `Try again?` when its work didn't come in
  twice. Under it, after `!`, what to know before you answer. Then `y` with a row for each thing it
  does: the branch it's merged into and the check it has to pass, what happens to your own files, and
  every card and bot it starts; and `n`, which takes your words first (see Prompt). Both keys are
  in the accent, in Waiting and on the card's page. What helps you decide comes last. In Waiting,
  where the question has no `◆`, that's the first paragraph of the last report on the card behind `│`,
  at most 3 rows of it, under its bot's face and name if that isn't the card's own, then `… 9 more
  lines` if there's more; a line that counts the files (`12 files changed, 1 of them in main too`);
  and `not tested`, if so. On the card's page, where the message
  stands above it, it's the first five files in the box (`changed`, or `edited` where it worked in
  your checkout and only the edit tools' are known) and `not tested`.
- **Plan card:** what the lead wrote is in the box, whole: what the project is about, and each card
  with its text, after Forge's own words for its bot and whether it starts, waits or goes to Backlog.
  Taller than its room, its title, its warning and its answers stay, the rest is read with
  `pgup/pgdn` or the wheel, and `y` is taken once its end was in view. The rows that say what's cut
  also name what's wholly out of view: `… 6 more lines · pgdn: 2 cards`. A change to a project is the
  same card, with its bots and its instructions as they'd be and as they were. A new bot comes first:
  its name and job, what it `may` do, what it `asks` before and what it `never` does, in Forge's words
  from its rules, then what it `is told`, whole. One proposed by itself is the same card without the
  project.
- **Instructions change:** `proposes new instructions for qa`, then the diff, whole, then `y` and `n`.
  A long one is read as a plan is.
- **Forge's line about a card:** while a card's work comes in it's `● #80 comes in…`, and for one
  behind it `● #82 comes in after #80`. On the card, where the number is left out, a row under it says
  that your files are as they were. Work that couldn't be brought in is `! didn't come in`, why, and
  that nothing of yours has changed. Files' names and what a check printed stand under it behind the
  `│`. On a card in Done, which asks nothing, a sentence before them says how to bring it in after
  all. Work that can't be committed is `! not committed` and why, whole. Only the card has these lines
  so far: a project's chat has none yet.
- **Box over the page:** a panel for a warning or a command's form, at most 72 wide, 3 rows down. It
  stands in the chat's pane where that's at least 66 wide, else across the page, and its rows are
  blank to each side, so no cut words show beside it. Its text starts 3 cells in; `›` and `!` hang 2
  cells before that.
- **Warning:** `!` in coral and the question in bold, then `goes` and `stays`, muted, each with its
  words beside it, then `y` in coral and `any other key`. Nothing in it is lit and it has no `⏎`.
- **Form:** a title that says the whole action and names what it changes, at most a line or two
  on what comes of it, then its parts: a name in bold, with a muted hint after `·` if it may stay
  empty or takes more than one, and a field or a list under it. The line the keys are on is marked
  `›`; a choice is lit too, a field isn't: the cursor blinks in it.
- **A field in a form** shows up to 4 rows, 2 where the box wouldn't fit. One that's cut counts the
  rows out of view after its name, muted: `↑ 8 ↓ 3`. `↑/↓` move by its rows before they leave it.
- **A form's last line** says what it does with what you've filled in (`make #releases`) and is always
  in view. What else comes of it stands after `·`. Until it can be sent it's muted and names what it
  needs. Its words stand after a column of 3 cells, which has `⏎` while the keys are on it. Under it,
  `×` and Forge's reason in coral if it was refused; a part that's missing says so beside its name
  instead. Neither moves another row.
- **A list in a form** has at most 12 rows, and fewer before the last line would go out of view. Its
  last row then counts the rest: `↑ 2 more · ↓ 3 more`. Blank rows stay while each list has 5 rows;
  after that they go, but for the one above the last line.
- **Choice:** `[ ]` and `[x]` where you may pick several, `( )` and `(x)` where you pick one. A bot has
  its face before its name.
- **Status:** a glyph and a word, the same pair everywhere.
- **Settings** has only what you set there. A part is its bold heading, right over its rows, and a
  blank row after them; the first, this Mac's display, has no heading, and a part with nothing in it
  isn't there. No sentence introduces a part. A row is a name at the text edge and its value in one
  column, 28 cells on; what can't be changed there has no mark. One sentence is said of the lit row,
  under its part. A number is typed in its row, in the value's place, and holds only from `⏎`. A
  secret's sentence names each command that gets it, a server's its address, whole. A failure is
  `×` and why, in coral, on its row. A server's row says only `× failed`, and why stands under its
  part, over its address. Why a number in `local.toml` can't be stands under the one that holds. When
  a secret or a number wasn't kept or a server wasn't connected just now, `×` and why stand under the
  row's value, in its column, and wrap there, also once you've moved to another row, if all of that
  row is in view then; else the chat says it, and only the chat. The
  server's older `× failed` and its reason give way to it. The last line, muted, says where
  everything else is.
- **What came of a key on a line** (`space` or `r` on a routine) stands on the line it's about, under
  it in the factory's lists, from the column after the name. It's muted, or `×` and why in coral, and lit with its line. It
  wraps there and stays when you move, until the next such key in that part or until the screen
  opens again. The help under a list, and then the other lines, give way to it. It's cut only where
  it alone is taller than that list, and its last row is then `…`.
- **A line of what goes on** (the factory's `activity`, ADR 41): a mark in its status's color, the bold name
  of whose it is, and why the line is there. Times stand in one column within a group. Coral says
  that something went wrong, the accent that it asks for you, was interrupted or is tainted; all
  else is in the text's own colors, so a quiet page has neither.
  What waits for your Claude limit to reset asks you nothing: `waits for Claude`, muted, without a mark.
- **Your limits** (the factory's `used`): what your account has used of each provider's limits, a table for each,
  over one of what the factory used each day this week. All of it is at most 100 cells wide, so a number stays near
  its name. The title says once that all your use counts. A limit from 90% says
  `! nearly used` after its name, and one at 100% `! reached`, in the accent with its percent;
  `activity`'s line for a used-up budget ends in `! near a limit` for the first. While a run waits for a reached limit to
  reset, the footer says `! at Claude's limit until 14:05` in the accent in place of `● Forge is on`, or
  shorter before a key goes, but not where the table's own `! reached` is in view. Numbers over 10 minutes old say
  `as of 19:05` after the provider's name, so no row moves when new ones come. No meters.
- **What's cut of a text you read** (a file, what's picked in `activity`) is said on a muted row
  where it's cut: `… 24 more lines · pgdn` below, `… 12 lines above · pgup` above. A click on the row
  goes there.
- **What's about all the routines** (why they can't be listed, what came of pausing them or
  letting them go on, why none starts) stands above the list in `activity` and above the routines'
  own, and doesn't scroll with it. Where it and the picked line don't both fit, the picked line and its result keep their rows,
  and this is cut: its last row is then `…`.
- **Face:** 6×3 pixels in 3 cells on one row, then 1 blank cell and the name; 6 cells on two rows beside the list on a bot's
  `work` page, from 80 columns. Small faces fill their rows, so in the sidebar a blank
  row parts two of them while there's room for it. In the lists that open over the prompt they touch.
  forged picks its outline and hue once, twelve of each, and it's never bold. It looks left and right while its
  bot works, and while its bot's own page or the lead's chat loads, with the word beside it and no other spinner. It's
  still otherwise, and still while all its bot does is read for your `@all`. The outline never says a
  state: where one is shown, a word beside it does. Without color a lit row's face isn't reversed.

## Do's and Don'ts

**Do**

- Say a thing once on a screen. A list says what's in it: no line over it sums it up, and its name has
  no count, but for a column of cards, which scrolls. The detail of what's picked starts where its
  line stops: it leaves out what the line shows whole, as drawn. One of two that say the same goes, unless a small window can hide the other.
- Show what a person approves whole, and say when a row is left out and what shows it.
- Keep a bot's words in the box or under its name, so they can't pass for Forge's.
- Give things of one kind the same space around them on every screen.
- Leave at least one blank cell between two columns, whatever is in the first.
- Keep a list still while what's picked in it is in view, so a row you point at stays there.

**Don't**

- Don't draw a border where a blank row will do.
- Don't use the accent for anything the person can't act on or that isn't theirs.
- Don't show a Forge tool's internal name anywhere, nor an id or a path where a word says it.
- Don't put a fact of a page behind a key. It's useful there and shows always, or it's left out and a
  `forge` command has it (ADR 63). Only the steps of a run fold, and with them a card's history and
  Forge's lines about a plain yes: in a chat by `/details` or, for the steps, a click, on an open card by
  `v` too.
- Don't add a color, a glyph or a key for one screen.
- Don't color what an ask asks: its command, folder, rule and reason stay plain, as they are.
