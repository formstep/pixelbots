# Design: Pixelbots for iPhone

How the iPhone app looks, exact enough to build from. It's the designer's file
(`ios-designer`), and it's kept true: when a screen changes, this file changes in the same commit.

- What the app is for: [PRODUCT.md](PRODUCT.md). What each screen does and says:
  [docs/spec-ios.md](../../docs/spec-ios.md). On a word, the spec holds; on a look, this file.
- **The app's own pictures are the design** since 2026-12-31, when Onur asked for a new look: every
  place below is drawn by the app itself on the made-up factory (`-demo -open <place>`, with
  `-light` for the light look), and its picture from the Simulator is what a change is held against.
  [The places](#the-places) names each.
- The mockups in [docs/design/ios/](../../docs/design/ios/README.md) are drawings of the look
  before that. Their stylesheet, [ios.css](../../docs/design/ios/ios.css), still carries the names of
  this file's colors, text styles and spaces, and the tests hold the code to it: a color is a
  variable (`--canvas`), a text style a class (`.body`), a space a variable (`--space-m`). No page
  is drawn there for a new screen.
- The terminal's look: [DESIGN.md](../../DESIGN.md) at the root. The Mac app's: [The Mac app](#the-mac-app)
  below. The three share what a color means, each bot's hue and face, and the state words. The
  phone and the Mac app also share the ground, the greys, the accent and the pages Results,
  Activity and Used.

## The simpler phone: staged build (#331)

[The simpler apps](../../docs/design/simple/README.md) and its `iphone-*.png` are the design
Onur chose. They supersede the older phone descriptions below where they differ. The Mac's
parts are unchanged by this card.

The first build has three tabs, **Chat, Projects, Bots**. Chat is the lead's conversation, not a
list of conversations. Its symbol carries the white count of questions on every tab. Projects
is a plain list that opens each project's page. Bots has the other bots' faces in a horizontal
row and one timeline; tap a face to filter, tap it again for everyone. The marks remain
`PixelMark`'s field, tiles and crack. Each tab retains its own navigation stack.

The top-right **…** is a system menu with **Used today** and **Settings**; other factories and
Pair again remain available when needed. Pause all work waits for #330. There is no Waiting,
Results, Activity or Used tab. Until #328's shared tray arrives, the white count button above
the prompt opens the existing ask pages without changing their contents or answers.

This is not the finished drawing yet. Projects now opens the project's Now and Next, with
All for the full Next list. Its small faces each have their own 44-point target. Files and
About are absent. A card now opens a work page, not a card conversation: its title, project
and bot links, attributed text, latest bot words, confirmed Stop and Talk. The bot strip uses
the measured 48-point faces and 68 by 92 choices; only other faces dim, not names or marks.
Projects and Bots put their titles alongside the menu rather than in a second band.

Still to build: Done and complete project results with #329, finished work and picture viewing,
the chat's new head and prompt, and obsolete-screen/test cleanup. `project.list` doesn't supply
a standing sentence yet: neither project instructions nor invented progress stand in for it.
The legacy ask pages remain reachable and unchanged until #328.

**Talk buttons.** The selected bot's timeline, the existing bot page and the project page have
one `panel` capsule, `control` high, `dockInset` from the sides: the chat symbol and “Talk to
developer” or “Talk about shop” in Headline, `text`. It replaces the phone bot page's prompt.
Tapping chooses Chat, begins `@developer `, `shop ` or `#83 ` in its prompt and focuses it.
Existing draft words stay after that prefix; tapping twice never repeats it. Nothing is sent.
The work page uses “Talk about this”. #332 owns result bubbles and names as links. The phone
measures and the Work, Projects, Bots and A piece of work components below are ios-designer's
exact replacement text. Other superseded descriptions remain only until their staged replacement.

## The idea

**A chat with your bots on a black page: big faces, short bubbles, glass at the edges, and one
bright mark where you're needed.** It's the Mac app's sibling, made for a thumb.

Onur, on 2026-12-31: simple enough that anyone understands it, the complexity hidden, more like
the Mac app, and after the chat app whose pictures he gave: a list of conversations with large
round faces, a chat with the bot's face over it and bubbles on both sides, glass for what floats.
Taken from those pictures as ideas only; no mark, name, mascot or color of theirs.

1. **The home is a list of conversations.** The lead's chat first, pinned, then the projects,
   then the bots. A large face, a name in semibold, one grey line, the time. No lines between
   rows, much air.
2. **The chat is the heart.** The face of who answers stands over it with its name in a small
   glass capsule. A bot's words are in quiet dark bubbles at the leading edge, yours in a lighter
   one at the trailing edge. A long reply is several short bubbles. What waits for you is a card
   in the chat that opens the ask.
3. **What the bots do is said in one plain line.** "developer is working", not a run, its steps,
   its commands or its tokens. Stopping it is one plain "Stop". What failed is one sentence and
   what you can do. The pages of runs, routines and models are the Mac's.
4. **An ask is the exception, and the most careful screen.** On its page everything the answer
   covers is whole and exact, in reading order, with two answers of which neither is easier or
   louder than the other. It's never answered from a list or from a chat: both only open it.
5. **Black, three greys, one accent.** The ground is pure black, or white in light. The accent,
   white on black and black on white, is yours: what waits for you, and the send button when it's
   ready. No blue.
6. **Glass is the system's Liquid Glass, and only on what floats:** the top bar's buttons, the
   name under a face, the prompt, the button to the newest message. Content has none, and the tabs
   stand on the canvas with no bar behind them.
7. **iOS decides the structure.** The navigation stack, sheets, menus, swipe back, the keyboard
   and the text styles are the system's. The tabs and the prompt are drawn, after Claude's own
   app, which Onur gave as the pattern on 2026-12-31, and bring what the system's would.
8. **The color is in the mark, not in the word.** A bright field, then "needs you" in near white.
   Green tiles, then "working" in grey.
9. **A thing is said once.** No count over a list that shows it. No label that names what the row
   or the page's name already says.
10. **A bot's face stays still but for small movements:** a blink, eyes that look around, a little
    more while its bot works.

## The places

Five tabs at the foot of each one's first screen: symbols alone, the chosen one filled, near white,
on a quiet capsule. No first screen says its name: the tab does, and the first row. On Chats the
prompt floats over the tabs and writes to the lead. A chat, an ask and a bot's page are pushed
over the tabs, which aren't there while one is open.

| Place | What it answers | Opens |
|---|---|---|
| **Chats** (home) | "Whom do I talk to, and who needs me?" The lead's chat, the projects, the bots | A chat, a bot's page, the quiet projects, the factory's menu |
| **Waiting** | "What waits for me?" One row for each ask, the oldest first | The ask's page |
| **Results** | "What did they finish?" Each result in its bot's sentence, before and after to slide, what was tried | The card |
| **Activity** | "What's going on?" Who works now, then what happened, day by day on one line | The card or chat a line is about |
| **Used** | "How much of my limits is left?" A ring for each limit, a bar for each day | Nothing |
| A chat | The factory's, a project's or a card's: the words, what waits as a card, who works as one line | An ask, a card, a project's cards, a bot's page, a long message whole |
| An ask's page | "May it?" The ask whole, and its answers | The chat it arose in |
| A project's cards | "How does the work stand?" Its cards under their columns, and its instructions | A card |
| A bot's page | "Who is this, and what is it doing?" Its face large over its name and what it's for, then its cards by project | A card. Its prompt writes to it in the factory's chat |
| The quiet projects | The projects where nothing goes on, each as a row of Chats | A project's chat |
| Settings | This phone's lock. Pairing again is in the factory's menu | Nothing |
| First run | Welcome, scanning the code, the six digits | The app |

**What became of the screens before 2026-12-31:**

| Before | Now |
|---|---|
| The tab Waiting, each ask whole in a list with its answers | The tab Waiting as a list of rows; each opens the ask's page, where it's whole |
| The tab Projects | Chats: a project is a row, and opens its chat |
| The tab Bots, with the row "Chat" | Chats: the lead's chat is the first row, pinned; the other bots are the rows under the projects. The lead's page opens from the face over its chat |
| A project's page: the Chat row, then the cards | A project's chat. Its cards are one step behind the button at the top's trailing side |
| Quiet projects | Stays, behind the last row of the projects |
| The factory's chat, a project's chat, a card | One chat, in bubbles, with a face over it |
| A message whole | Stays |
| A bot's page | Stays: the face large and in the middle, its cards by project, without their numbers |
| Activity, behind the factory's name, with "Needs a look", "Now", "Next" and the links to Routines and Runs | A tab: the Mac app's timeline. Nothing in it opens a run |
| Used, behind the factory's name, as rows of numbers | A tab: the Mac app's rings and bars, without the word "tokens" |
| Results | New on the phone, as on the Mac |
| Runs, a run with its steps | Gone from the phone. A chat says "is working" and how it ended |
| Routines, a routine with its history | Gone from the phone. They're the Mac's |
| The fold "read 14 files, ran 2 commands" over a bot's words | Gone from the phone |
| Settings: the lock, Models | The lock. Choosing a model is the Mac's |
| The prompt on every screen, over three tabs with words | The prompt on Chats, where it writes to the lead, in a chat and on a bot's page. Five tabs, symbols alone |
| The factory's menu: Activity, Used, the factories, Settings | The factories and Settings |

## Color

A color is a role. Code and mockups use the role's name, never a hex value. The ground, the greys,
the text and the accent are the iPhone and the Mac app's own, as Onur asked on 2026-12-31: black, high contrast, glass
for the prompt, and a neutral accent, as bright as the ground is dark, in place of amber. The Mac app's sidebar alone has a light blue shade (`shade`). The bots' hues and what each other color means are the
terminal's. The light values keep each role's hue and pass
the contrast below.

| Role | Dark | Light | What it's for |
|---|---|---|---|
| `canvas` | `#000000` | `#FFFFFF` | The ground of every screen. The box inside an ask |
| `panel` | `#16171A` | `#F0F2F5` | A sheet, your bubble, an ask's notice, a code block, the chip behind code in a line |
| `raised` | `#26282D` | `#E2E5EA` | The capsule of the chosen tab, the prompt's discs, a button or a choice, a picture's ground, a skeleton |
| `field` | `#0C0D10` | `#FFFFFF` | The prompt |
| `field-edge` | white at 24% | black at 18% | The prompt's outline |
| `edge` | `#6E727B` | `#747982` | An outline that must be seen: "Answer in words", the field for the pairing code. The line where a card ends and what's said on it begins |
| `text` | `#F5F6F8` | `#0B0C0E` | Names, titles, what a bot or you wrote, a button's label, "needs you", the chosen tab, an unread dot |
| `muted` | `#A0A4AD` | `#555A63` | Second lines, labels, times, fact names, Forge's lines, the prompt's hint, the other tabs |
| `accent-fill` | `#FFFFFF` | `#1F2126` | The accent, the brightest thing on the screen: the field of what waits for you, the count on the Waiting tab, the send button when it's ready, a first-run button |
| `on-accent` | `#000000` | `#FFFFFF` | Text and symbols on `accent-fill` |
| `shade` | `#5F8FC4` | `#7FA8DA` | The light blue over the Mac app's sidebar, never more than a sixth of it |
| `good` | `#86C79A` | `#1B6E3F` | The mark of "working", an added line |
| `bad` | `#E39187` | `#AD3527` | The mark of "stopped", a warning's mark, Stop's square, a removed line, "Forget this Mac" |
| `bad-soft` | `#C79A94` | `#854F49` | Red taken halfway to grey: the mark of what failed or was refused, wherever it stands |
| `bot-sky` | `#7FB4E0` | `#1B659F` | A bot's hue, for its face and its name over a message |
| `bot-violet` | `#B79BE8` | `#6646BC` | |
| `bot-teal` | `#6FC7C1` | `#15716A` | |
| `bot-rose` | `#E59BC0` | `#A83671` | |
| `bot-lime` | `#B5C86A` | `#566810` | |
| `bot-orchid` | `#D97FD9` | `#972F97` | |
| `bot-indigo` | `#8E8EBE` | `#0B2285` | |
| `bot-ice` | `#A3EDF7` | `#104A52` | |
| `bot-straw` | `#F2F06E` | `#563F07` | |
| `bot-plum` | `#A882A6` | `#491B4C` | |
| `bot-moss` | `#8D9607` | `#20340C` | |
| `bot-lilac` | `#C8C8F8` | `#443E6B` | |
| `mark-link` | `#CDD2DB` | `#3C424C` | A link in Markdown, underlined. Neutral, as the line under it says that it opens |
| `code-keyword`, `code-name`, `code-string`, `code-number` | `#BE9CEC` `#8FB8F0` `#C6CF92` `#DFA8CC` | `#7440BC` `#215DA8` `#596412` `#A13D79` | A code block's colors |
| `stage`, `on-stage` | `#000000`, `#F6F6F8` | the same | The ground behind a picture shown whole, and text on it |

**What a color means, and it means only that:**

- **The accent is the person's.** The field of what waits for you, how many wait on its tab, and the send
  button when there's something to send. Besides those it has one place: the
  one forward button of a first-run screen. It never colors a word, a tab's symbol, a link, a title, the cursor or a
  decoration. **An answer of an ask never has it.**
- **Green is "working", "comes in" and "added". Red is "stopped", a warning and "removed".** What failed or
  was refused has the softer red, and says so in words. Each
  always stands beside a word, but for the tiles of "working" on the Mac ([Marks](#marks)). In a status only the mark has the color.
- **A bot's hue belongs to its face and to its name over a message or over a card's text.** Never to its
  words, a row's background or a button. No hue is near the accent, which has none.
  On `stage` it has its dark value, in light too.
- **The link and code colors belong to Markdown content, never to Forge's status words.** They never appear in an ask: an ask's text is drawn as it is. In your bubble code stands on raised, so only text and muted are used there; the syntax roles remain for code on panel.

**Contrast, measured** with WCAG's formula by
[contrast.py](../../forge/skills/ios-design/references/contrast.py), which reads the
stylesheet. Run it after any change to a color. Text needs 4.5 to 1; an outline or a symbol that
must be seen needs 3 to 1.

| Role | Dark on canvas | Dark on panel | Light on canvas | Light on panel |
|---|---|---|---|---|
| `text` | 19.42 | 16.58 | 19.57 | 17.45 |
| `muted` | 8.41 | 7.18 | 6.93 | 6.18 |
| `good` | 10.65 | 9.09 | 6.27 | 5.59 |
| `bad` | 8.67 | 7.40 | 6.33 | 5.65 |
| `bad-soft` | 8.48 | 7.24 | 6.54 | 5.83 |
| `bot-sky` | 9.51 | 8.11 | 6.16 | 5.49 |
| `bot-violet` | 8.87 | 7.57 | 6.63 | 5.91 |
| `bot-teal` | 10.62 | 9.06 | 5.83 | 5.20 |
| `bot-rose` | 9.78 | 8.35 | 6.12 | 5.46 |
| `bot-lime` | 11.43 | 9.76 | 6.21 | 5.53 |
| `bot-orchid` | 7.99 | 6.82 | 6.63 | 5.91 |
| `bot-indigo` | 6.76 | 5.77 | 13.28 | 11.84 |
| `bot-ice` | 16.01 | 13.67 | 9.89 | 8.82 |
| `bot-straw` | 17.46 | 14.91 | 9.95 | 8.88 |
| `bot-plum` | 6.41 | 5.47 | 13.60 | 12.12 |
| `bot-moss` | 6.50 | 5.55 | 13.48 | 12.02 |
| `bot-lilac` | 13.07 | 11.16 | 9.78 | 8.72 |
| `mark-link` | 13.84 | 11.81 | 10.12 | 9.02 |
| `code-keyword` | 9.16 | 7.82 | 6.56 | 5.85 |
| `code-name` | 10.28 | 8.78 | 6.57 | 5.86 |
| `code-string` | 12.74 | 10.88 | 6.45 | 5.75 |
| `code-number` | 10.61 | 9.06 | 6.07 | 5.41 |
| `edge` (needs 3) | 4.36 | 3.72 | 4.38 | 3.90 |
| `accent-fill` as a mark (needs 3) | 21.00 | 17.92 | 16.11 | 14.36 |

| On another ground | Dark | Light |
|---|---|---|
| `text` on `raised` | 13.64 | 15.50 |
| `muted` on `raised` | 5.91 | 5.49 |
| `text` on `field` | 17.97 | 19.57 |
| `muted` on `field` | 7.78 | 6.93 |
| `on-accent` on `accent-fill` | 21.00 | 16.11 |
| `on-stage` on `stage` | 19.46 | 19.46 |

- **Only `text` and `muted` go on `raised`.** `bot-teal` falls to 4.37 there in light. "Forget"
  and the like stand on the canvas or a panel.
- **`accent-fill` is for marks and fills, never for a word:** in light it is nearly `text`, so it would say nothing.
- **`field-edge` isn't needed to find the prompt:** its hint and its two discs are seen without it.
- **A control that's off** is the same control at 40% and is exempt, as a disabled control is. The
  send button with nothing to send isn't dimmed: its arrow is `muted` on `raised`.

**Increase Contrast:** not designed yet. Until it is, the app takes the system's behavior for its
own controls and keeps these values. It's listed under [Not settled](#not-settled).

## Type

Two faces, by the system's text styles, so every size follows Dynamic Type. No size is written
as a number in a view.

- **Figtree** (`--sans`) for everything Forge or a person says: rows, labels, bars, buttons, the
  prompt. It's a file of the app, under the SIL Open Font License 1.1, which lies beside it in
  `Packages/ForgeKit/Sources/ForgeUI/Fonts/Figtree`: `Figtree[wght].ttf` as Google Fonts has it
  at commit `ba5b6e57`, unchanged. Set with `Font.custom(_:size:relativeTo:)` at the style's size
  at Large, so it grows as the style does. With Bold Text each weight is the next heavier one.
- **No serif on the phone** since 2026-12-31: a bot's reply and a project's instructions
  (`.reading`) are Figtree too, as a chat in bubbles is no page to read at length. `.reading`
  keeps one thing of its own: what a bot stresses leans (italic). The Mac app sets everything in
  the system's face, and `--serif` in the stylesheet is the old mockups'.
- **The system's monospaced face** (`--mono`, `.monospaced` design) for what a machine reads: a
  command, a path, a branch, code, a change.

What the system draws stays San Francisco: a menu's rows, the back button's menu, the keyboard, a
confirmation.

| Style (class) | At "Large" | Weight | Used for |
|---|---|---|---|
| Large Title (`.largetitle`) | 34/41 | bold | Nothing but the six digits of pairing, monospaced |
| Title 1 (`.title1`) | 28/34 | bold | The one line of the welcome screen |
| Title 2 (`.title2`, `.page-name`) | 22/28 | bold | Serif. A page's name: Waiting, Projects, Bots. The one line of a screen that stands alone. A bot's name on its page |
| Headline (`.headline`) | 17/22 | semibold | An ask's head (`.ask-head`). A bar's title. A card's title at the top of its chat. A button's label |
| Body (`.body`) | 17/22 | regular | A row's first line. A section label, muted. The prompt. What you wrote, at 24 a line, on a card too. What's in an ask's box |
| Reading (`.reading`) | 17/24 | regular | Serif. A project's instructions in their sheet. What a bot wrote in a chat or as a card's text |
| Callout (`.callout`) | 16/21 | regular | A command in an ask, monospaced |
| Subheadline (`.subheadline`) | 15/20 | regular | A row's second line. The line under an ask's head. Facts. A status. A fold. What sending starts. A text button (semibold) |
| Footnote (`.footnote`) | 13/18 | regular | A day. Forge's line in a chat. Under the answers. A code block and a change, monospaced |
| Caption 1 (`.caption`) | 12/16 | regular | "no longer kept" in a picture's place. How many wait, on the Waiting tab (`.count`, semibold, 12/18 at every text size). Nothing else |

Sizes are Apple's, read from
[Typography](https://developer.apple.com/design/human-interface-guidelines/typography) on
2026-12-24, which also gives the sizes the mockups use for `data-size` `xxxl`, `ax3` and `ax5`.

- **Three weights:** regular, semibold, and bold for Title 1, Title 2 and Large Title: the faces
  `Figtree-Regular`, `-SemiBold` and `-Bold` of the one file (`-SemiBold`, `-Bold` and
  `-ExtraBold` with Bold Text). A name in a
  list is regular: its place and its face set it apart. Semibold is for a bar's title, a button,
  a text button, a bot's name over a message, and the bot you name with @. Never a whole
  paragraph.
- **Sentence case** for every label, button and page's name: "Allow once", "Scan the code".
- **Lower case stays lower case** where it's the Mac's own word: a bot's name (`developer`), a
  project (`checkout`), a state (`working`, `asks you`), a fact's name (`covers`). This is
  where the phone leaves the terminal, whose labels are all lower case.
- **Numbers line up:** tabular figures everywhere (`monospacedDigit()`, the face's `tnum`).
- **Lines aren't cut to fit** where they're content. A row's first line may end in "…" at the
  default sizes only when the row opens the whole thing; at the accessibility sizes it wraps.
- **A word longer than the line** breaks at the line's end with nothing added: no hyphen, in any
  text that shows the Mac's, a bot's or the person's words.
- **Text under 11 points is never used.**

## Space and shape

One scale. A distance is one of these or a sum of two.

| Name | Points | Where |
|---|---|---|
| `space-xs` | 4 | A row's first line to its second. A label to its rows, besides the row's own 12 |
| `space-s` | 8 | Between two buttons. Under a page's name. The prompt to the keyboard |
| `space-m` | 12 | Above and below a row. A row's lead to its text. The prompt to the tabs. Inside a box. Between a reply's paragraphs |
| `space-l` | 16 | Between an ask's parts. A bubble's sides. The dock and the top bar's buttons to the screen's side. Between two tabs |
| `space-xl` | 20 | Under a sheet's content |
| `space-2xl` | 24 | Before a section label. Between messages. The last line of a list to the dock |
| `space-3xl` | 32 | Before a group without a label. The side margin of a first-run screen |
| `margin` | 20 | **The one left and right edge of every screen and sheet** |
| `lead` | 32 | The column of a row's face or icon; 40 in the list of bots (`.faces`). It doesn't grow with the text |
| `hang` | 20 | How far the steps under a fold are set in |
| `line` | 22 | The height of a line of Body, which a row's lead is centered on. It grows with the text |
| `tap` | 44 | The least a thing you tap measures, each way. The height of the tabs |
| `control` | 50 | The least height of a button and of a choice |

| Shape | Points | Where |
|---|---|---|
| `r-box` | 12 | An ask's box, a choice, a code block, an ask's notice |
| `r-picture` | 14 | A picture in a chat |
| `r-bubble` | 20 | Your bubble |
| `r-field` | 28 | The prompt: with one line its ends are fully round |
| capsule | half the height | A button. A bar's button. The chosen tab |
| `hair` | 0.5 | The outline of the prompt, and `edge` around what needs one |

- **Rhythm:** lines of one thing sit 4 apart, parts of one thing 12 to 16, separate things 24.
  Two distances that differ by 2 are a mistake.
- **One left edge.** Everything on a screen starts at `margin`: the page's name, the labels, the
  faces. A row's text starts at `margin + lead + space-m`, which is 64, and 72 in the list of bots;
  every row of a list with leads does. The dock and the top bar's buttons stand 4 further out, as
  their round ends look set in. An ask's panel on Waiting reaches 12 out and is padded by as much, so
  its words stand on the same edge.
- **No line under a row and no line between groups.** The room does it. The app has one line of its own:
  `.card-end`, under a [card's text](#a-cards-text-card-text).
- **No shadow, and no glass of ours.** Depth is the system's: a sheet over a dimmed screen, glass
  under the top bar's buttons. The prompt is solid.
- **No border around a group, no card around a row, no color stripe at a side.**

## Layout

- **Upright, on the latest iPhone.** One size only: the iPhone 18 Pro, 402 points wide, at the
  normal text size (Onur, 2026-12-30). Nothing has a fixed width but a face and a picture.
  Everything else fills from `margin` to `margin`.
- **The safe area is the system's.** No number of it is written in code.
- **Reading order is the layout.** A screen is one column. Two columns exist only as a row's
  face, text and time, and as the facts' names and values in an ask.
- **A list starts at the top.** In a chat the newest is last. One that fits between the top and the
  prompt starts at the top; the room left over is at the foot. A longer one opens at its newest line.
- **Three depths, no more:** a tab's first screen, what a row opens (a chat, an ask, a bot), and
  what that opens (a card, a project's cards, a long message). A sheet is over all of them.
- **A chat opens on the tab you're on,** whatever opened it: a row, an ask's head, a line of
  Activity, a result.
- **A list runs to the screen's edges.** Its rows pass behind the bar, the prompt and the tabs and
  stay to be seen there; at its end the last row stands clear of the prompt.

## Bars and materials

Glass is the system's Liquid Glass and belongs to the layer you steer with, never to content
([Materials](https://developer.apple.com/design/human-interface-guidelines/materials)). The system
draws it under the top bar's buttons, sheets and menus. The app adds it in four places, each of
which floats over what scrolls: the name under a chat's face, the prompt, the button to the
newest message, and the factory's name on the first screens. Nothing that scrolls has glass.

**The tabs** (`PhoneTabs`) are drawn, after Claude's own app: five symbols in a row at the foot of
each tab's first screen, with no bar, no glass and no words behind or under them. The person
gains a foot that's as quiet as the page, with the prompt right over it, and loses nothing iOS
gave them, as what the system's bar brings is built too.

- **Five tabs: Chats, Waiting, Results, Activity, Used,** in that order, each a fifth of the width
  between `space-l` and `space-l`. Chats is where the app opens.
- **The four that aren't chosen are outlines in `muted`. The chosen one is the same symbol
  filled, in `text`, on a capsule of `raised`,** 64 by 44. The capsule doesn't slide: it's there
  at once.
- **Waiting has the count** of the asks that wait in this factory: `on-accent` on `accent-fill`,
  18 high, at the symbol's upper trailing corner, growing sideways with its number and never
  "9+". With none there's no count. Chats has none: a row's own dot says what's new.
- **What the system's bar would bring:** each is a button with its name for VoiceOver ("Waiting,
  3"), chosen or not, in a group that's a tab bar; a long press shows the large label with the
  name; 44 points high and 64 wide to tap; and a tap on the chosen one goes to its first screen,
  and from there to its top. Each tab keeps its place.
- **They aren't there while a chat, an ask or a bot's page is open,** nor while you write: the
  prompt and an ask's answers have the foot to themselves.

**The top bar** is the system's toolbar, with the system's glass under each button.

| Screen | Leading | Middle | Trailing |
|---|---|---|---|
| Chats, Waiting, Results, Activity, Used | The factory's name with `chevron-down`, on glass: [its menu](#behind-the-factorys-name) | Nothing: the chosen tab says where you are | Nothing |
| A chat | The system's back button | [The faces of who's in it](#a-chats-head) | A project's chat: `board`, which opens its cards. Else nothing |
| An ask, a bot's page, a project's cards, a message whole, the quiet projects | The system's back button | A list: its name. Else nothing, the page's own head says it | Nothing |
| A sheet | One button: `xmark` | Its name in Headline | Nothing |
| Scanning the code | `xmark` | Nothing | Nothing |

- **Asks in another factory** are a small grey `mail-inbox` after the factory's name (`.elsewhere`), 13
  points wide, in `muted`. Grey, as it isn't about what's shown.
- **The system's large title isn't used,** and no first screen has a name of its own in the page.

**The prompt** is drawn after Claude's own app too: a rounded field (`corner-field`) on glass with
a thin light rim (`field-edge`, a hairline). The words are on top. Under them, at the trailing
end, stand the button to talk and the button to send, each a disc of 36 in a 44 square: `raised`
with the symbol in `text`, and send in `muted` until there's something to send, when its disc is
`accent-fill` and its arrow `on-accent`. The leading end of that row is left free: what attaches a
file goes there once Forge can send one, and no button stands there that does nothing. With one
line it's 100 high, and it grows to six lines.

- **On Chats it floats over the tabs,** `space-m` above them, and writes to the lead ("Write to
  lead · @ another bot"). What's sent from there is in the lead's chat, and a line over the prompt
  says so and opens it.
- **In a chat and on a bot's page it stands alone** at the foot, `space-s` over the screen's safe
  foot or over the keyboard.
- **No other screen has one:** Waiting, Results, Activity and Used are for reading and answering.

**What comes over a screen:**

- **A sheet** is the system's, with the grabber, on `panel`. It closes with its button or a
  swipe down. Never two sheets at once. It's as tall as what it holds, between the system's medium
  and large detents.
- **A menu** is the system's `Menu`. **A confirmation** ("Stop developer?") is the system's
  `confirmationDialog`, attached to what was tapped. The app has no alert for an error: an error
  stands where it happened.

**Where content scrolls under the top bar and over the foot** it runs on to the screen's edges,
behind the bar's glass buttons and its title, the glass prompt and the tabs, and stays to be seen
there. The app draws no fade and no canvas over it: the only thing on it is the system's own scroll
edge effect, in its soft style, which blurs what passes under a bar. The head of a screen and its
dock are bars of the scroll itself (`safeAreaBar`), so the system's blur reaches under them and the
last line rests clear of the prompt.

- **What stays under the bar while the screen scrolls** (the reach line, a failure in a chat, a
  card's head in its chat) stands on a panel of the system's glass, `r-bubble`, as wide as the
  prompt, with `pinnedTint` of the canvas in the glass: it must read over whatever passes behind.
- **The prompt's glass** has `promptTint` of the canvas in it, so that what you write reads over a
  chat's messages while they still show through.
- **With Reduce Transparency** the system swaps its glass and its blur for a solid ground.
- **The Mac app** has no glass bar over its pages. There a page still fades into the canvas, drawn
  by the app: clear `space-l` under the head, and at the foot solid from the window's edge to
  `space-s` above the dock, clear at `space-2xl`.

## Symbols

One family of icons, **Fluent System Icons** (Microsoft, version 1.1.348, MIT License), which Onur
chose on 2026-12-31 from four sets drawn side by side. Two cuts: **regular**, a line, for what
rests, and **filled** for the chosen tab and the small marks that read only when they're filled.
They're the project's own two fonts, whole and unchanged, in the package beside their license
(`Sources/ForgeUI/Fonts/Fluent`), so an icon is a character: it takes a color, grows with the text
beside it and stands in a line of words. Never a picture file. The tabs and the prompt's discs
have a fixed size. Below, a name is Fluent's, and `-filled` says the filled cut. What the system
draws itself keeps the system's SF Symbols: the back button, a sheet's close button, a menu's
rows, the share sheet and Face ID.

`Symbol.swift` is the one place that says which icon a use has, and `Faces` which fonts: another
set is swapped there and in this table. Fluent draws each icon for several sizes, and
`Symbol.cut` says which drawing a use takes: the one for 24 on a tab, for 20 on a button, and for
16 as a mark beside words, where its line is heavier against its square.

The old mockups keep the icons they were drawn with, Phosphor's, from `docs/design/ios/fonts`;
older parts of this file and of the specs still call an icon by Phosphor's name (`tray`,
`caret-right`, `warning-circle`), and the table says what each is now. What waits for you is an
inbox: Onur chose a tray on 2026-12-25, as a diamond doesn't say that something waits.

| Use | Icon | Was |
|---|---|---|
| Tab: Chats, chosen and not. A project without bots, on its plate | `chat-multiple-filled`, `chat-multiple` | `chats` |
| Tab: Waiting, chosen and not | `mail-inbox-filled`, `mail-inbox` | `tray-fill`, `tray` |
| Tab: Results, chosen and not | `image-filled`, `image` | |
| Tab: Activity, chosen and not | `history-filled`, `history` | |
| Tab: Used, chosen and not | `data-pie-filled`, `data-pie` | |
| Projects tab, chosen and not; the earlier project's cards button | `board-filled`, `board` | `kanban` |
| The lead's chat, after its name | `pin-filled` | `push-pin-fill` |
| Asks in another factory | `mail-inbox` | `tray` |
| Queued, comes in | `circle-filled` | `circle-fill` |
| Done, "answered", something tried that worked | `checkmark` | `check` |
| Stopped, interrupted, paused | `stop-filled` | `stop-fill` |
| A row that opens something, a name that opens a page | `chevron-right` | `caret-right` |
| The handle between before and after, with `chevron-right` | `chevron-left` | |
| A menu's button | `chevron-down` | `caret-down` |
| A project, before its row | `number-symbol` | `hash` |
| A card without a bot. A card's text when it isn't known who wrote it | `circle-hint` | `circle-dashed` |
| Send, and to your previous message | `arrow-up` | `arrow-up` |
| To the newest message | `arrow-down` | `arrow-down` |
| Attach a picture or a file, once Forge can send one | `add` | `plus` |
| Hold to talk | `mic` | `microphone-fill` |
| Answer on the Mac, answered on the Mac | `laptop` | `laptop` |
| The Mac isn't connected | `weather-moon-filled` | `moon-fill` |
| The relay isn't answering | `cloud-off` | `cloud-slash` |
| This phone is offline | `wifi-off` | `wifi-slash` |
| Too much was sent at once | `clock` | `clock` |
| Scan the code | `qr-code` | `qr-code` |
| Encrypted | `lock-closed-filled` | `lock-fill` |

Working, needs you, failed and warning have marks of our own ([Marks](#marks)).

The Mac app's own buttons, rows and settings, each at 16:

| Use | Icon |
|---|---|
| The factory, a project, a bot or a model to choose from | `chevron-up-down` |
| Search, clear and close, open as a page, show or hide the sidebar | `search`, `dismiss`, `arrow-maximize`, `panel-left` |
| Pin a document (pinned is `pin-filled`) | `pin` |
| The kinds of knowledge: glossary, decision, brief, product, design, any other | `book`, `certificate`, `clipboard-text-ltr`, `box`, `paint-brush`, `document` |
| Settings, and in it: bots at once, going on after a limit, the model, starting by themselves | `settings`, `people`, `arrow-clockwise`, `brain`, `flash` |
| A service, a key, a phone, this Mac, another Mac | `plug-connected`, `key`, `phone`, `desktop`, `phone-laptop` |
| The first window: just look around, the folder with your code | `eye`, `folder` |

| The system's own | SF Symbol |
|---|---|
| Back | `chevron.left` |
| Closing a sheet, the scanner or a picture shown whole | `xmark` |
| A menu: Settings, a factory with a problem, the chosen factory | `gearshape`, `exclamationmark`, `checkmark` |
| The factory menu: Pair again | `qrcode` |
| A menu: Photo Library, Take Photo, Paste (the pairing code) | `photo`, `camera`, `doc.on.clipboard` |
| Share a picture | `square.and.arrow.up` |
| The app or the Mac is too old for the other | `arrow.down.circle` |
| An answer that's signed, on the iPhone and on a Mac | `faceid`, `touchid` |

- **One weight:** Fluent's regular, a calm even line, lighter than the semibold words beside it.
  Where a mark that small wouldn't read as a line, it's the filled cut, and no icon is drawn in
  another weight.
- **One square:** every icon is drawn in Fluent's square, which the fonts stand on the line of the
  text, so the middle of every square is at one height. Its size is a share of the text's beside it, by what it is: a mark of a
  state is smaller than a picture (`Symbol.share`), and in a row's lead a share of `--lead-size`,
  which grows with the text up to the width of `lead` (`Symbol.leadShare`).
- **A tab is filled when it's chosen** and an outline when it isn't, in the same shape. Elsewhere
  the line form, except the marks of a state, which are filled so they read at a small size.
- **What failed is a broken block in `bad-soft`, and not a red cross.** One
  mark in one color wherever it stands: before a row under "Needs a look", on a read that
  failed, as the state "failed" of a card or a run, on a failed step, before a refusal. A red
  cross read as an alarm. The color is quiet, so the words carry it: each of these places says
  "failed" or what went wrong, in `text`, and VoiceOver reads those words. A refusal's words
  are `text` too, not red: one soft mark, then plain words. A warning is another thing:
  `warning` is `bad`, and stands in a sentence that warns before
  something happens, or before "can't start", where nothing has failed yet.
- **An icon never stands alone** where it carries meaning: a word is beside it. The exceptions
  are the tiles of "working" on the Mac ([Marks](#marks)), the tabs, which have their names for VoiceOver and on a long press, the dashed ring, whose row says who it's for or "no bot
  yet", and the buttons to go back, close, share, send and add, and To the newest. Each has a VoiceOver label.

### Marks

Four marks are drawn in whole pixels, as the faces are, and not from the icons' font, whose thin lines blur on a
screen with one pixel a point. Onur chose the first three on 2026-12-31. Both apps draw the same ones (`PixelMark`, `StateMark`).

| Mark | Pixels | Use |
|---|---|---|
| `tiles` | 11 × 7 | Working: five tiles in a room for six, and the free place goes through it in an eight |
| `field` | 13 × 9 | What waits for you: "needs you", "finished", "didn't come in", "can go on", an ask's notice, the head of an ask that no bot asks. An empty field with a cursor that doesn't blink |
| `crack` | 13 × 9 | Failed, refused, not sent, a read that failed |
| `warning` | 2 × 9 | A warning in an ask or over a card's text, a limit nearly used or reached, a card that can't start |

- **A pixel is a whole point** beside text of the usual sizes, and a mark begins on a whole pixel of the screen, wherever
  the words before it end.
- **On the Mac the tiles stand for the word** in the sidebar and on a board's cards, where they take the place of
  "working": VoiceOver says the word, and it's the tooltip. Everywhere else they stand before it.
- **The tiles move calmly:** one slides on in 0.12 s, then all rest for 0.28 s. All on a screen move together, and the
  system moves them while the app sleeps. They rest with Reduce Motion, while the Mac is away, and on the Mac in a
  window that isn't in front. No other mark moves.
- **A tray is a place, a field is a thing that waits:** the tray is on the Waiting tab, on the sidebar's "Waiting for
  you", and at the factory's name.
- **The mockups** still draw what these replaced: a dot, a tray, a ring and a thin exclamation mark.

### Faces

A bot's face is drawn in pixels, sixteen across, in tones of its hue: a lighter edge at the top, a darker one at the
foot, dark eyes with a glint, and a mouth. Both apps draw the same one, the same in light and dark (`Creature`,
`CreatureTones`). The first twelve shapes have the outline the terminal gives them; there are twelve more, for a
factory with more than twelve bots. **The Mac sends shape and hue by number, the app draws them** and never picks or
works out its own. A number it doesn't know is taken modulo how many there are. In the made-up factory: lead dome sky,
developer cat lime, mobile bug teal, qa squid rose, reviewer mouse orchid, designer block violet. The shapes' names are
for the code; no screen shows one.

**A pixel is a whole one of the screen,** so its edges are sharp, and a face never leaves its room: where the room
isn't a whole number of pixels, as in the list of bots, the face is a little narrower. It doesn't grow with the text,
except beside a name.

| Where | The room |
|---|---|
| Beside a name: over a message, over a card's text, in a card's head, in the line over the prompt, on a chip. Its middle is the middle of the name's capitals | 16 by 14 |
| Beside a run's title | 24 by 21 |
| A row's lead. An ask's head | 32 by 28 |
| The list of bots | 40 by 35 |
| A bot's own page, and the factory's chat before anything is said | 64 by 56 |

- **It never leaves its place, and is still nearly all the time.** A face that stands for the bot itself, in the list
  of bots, on its page and in the Mac app's sidebar, blinks now and then, looks aside or twitches an ear, each at times
  of its own. **While its bot works it does so more often and opens its mouth:** in a row whose second line says
  "working", over a reply being written, before the name in the line of a run with no words yet, and on the bot's own
  page. In a chat each run has one such face.
- **Every other face is still:** over a finished message, over a card's text, in a card's head, in an ask, in the line
  over the prompt, on a chip, and in a row whose bot is queued, needs you or waits. So is every face with Reduce
  Motion and while the Mac isn't reached. The word beside it says what goes on, so a still face loses nothing.
- **In a row it begins `space-xs` under the row's top line** and ends with the second line, so it
  belongs to both. It doesn't move when the title wraps.
- **The face says who, the second line says what.** No state changes its shape or its color, and no
  dot or badge stands on it.
- **The face on the Bots tab is no bot's:** the cat's outline without its tones, 8 by 7 pixels of 3 points, in the
  tabs' greys.
- **A bot the factory no longer has** has `circle-dashed` in `muted` in a face's place.
- **A project's lead is `hash`** in `muted`.
- **Always beside the bot's name,** in a row whose second line has it, so the hue never carries who it is. VoiceOver
  skips the face.

## Components

The first sections are the look since 2026-12-31, and hold where a later section still describes
a part as it was before: the rows of the chats, a chat in bubbles, what waits, Results, Activity,
Used and a bot's page. The sections after them stay true for what they share with that look: a
row's height, a status, the reach line, a card's text, an ask, the first run.

### The phone's own measures (`Phone`)

| Name | Points | What |
|---|---|---|
| `pageInset` | 24 | Projects, Bots, a project, a piece of work and its results |
| `chatInset` | 16 | Outside edge of a message |
| `dockInset` | 12 | Outside edge of the prompt, question panel and Talk |
| `headFace` | 48 | Lead over Chat; a face in the Bots strip |
| `projectFace` | 16 | A bot beside a project's name |
| `botChoice` | 68 | Width of one choice in Bots |
| `botChoiceHeight` | 92 | Its height |
| `workRow` | 58 | Minimum height of a two-line row of work |
| `workGap` | 14 | A work row's face to its words |
| `resultWidth` | 173 | Half the 354-point content width after `space-s` |
| `resultHeight` | 119 | The picture's room in Done and in a pair |
| `promptHeight` | 52 | The prompt with one line |
| `bubbleShare` | 0.86 | The widest ordinary reply |
| `bubbleGap` | 3 | Between bubbles of one message |
| `ring`, `ringLine` | 84, 5 | A limit on Used today |
| `pinnedTint`, `promptTint` | 0.6, 0.45 | Canvas in the glass |

During #331's staged replacement only, `plate` (52), `plateFace` (32), `plateFaces` (16),
`headFaces` (24) and `line` (2) remain for the old ask-list and rendering fixtures. They aren't
measures for the new project or bot screens.

### Work

One Button or NavigationLink per row. A 32 by 28 face beside two lines: the work's name
in Body `text`, then how it stands in Subheadline. The words begin at
`pageInset + lead + workGap`. Keep the face with the first two lines when the title wraps.
A time, where there is one, stands at the trailing edge in Footnote `muted`, with tabular
figures. No chevron. On one bot's timeline omit its face and the space for it.

Section labels are Subheadline regular `muted`, `space-2xl` after the preceding part.
An All button stands at the trailing edge of the same line, Subheadline `muted` with
`chevron-right`. Its number is the number of things the page it opens actually contains.

### Projects

A project's name in Title 3 semibold `text`, its standing sentence below in Subheadline
`muted`, two lines at most in the list. At the trailing edge stand its most important mark
and `chevron-right`. Needs you comes before got stuck, then working. Don't guess a state or
invent progress. The quiet projects are one row, “4 quiet projects” with `chevron-right`.

A project's page starts with its name in Title 2 and the faces of its bots at the trailing
edge, 16 by 14 each, without plates. Each opens that bot. Give each its own `tap` square
with `space-s` between targets. If necessary the strip goes under the name and scrolls
sideways. The standing sentence wraps whole. Then Now, Done, Next, omitting empty parts.

**Now** has work in progress, what needs you and what got stuck. **Next** has the first
three things to come, with All when there's more. A row that needs you opens Chat at that
question. The others open the work.

**Done** is a horizontal ScrollView of the three newest accepted results, newest first.
Start at `pageInset`, `space-s` between them; let the third show at the screen's edge.
Each result is one button. Fit After whole into `resultWidth` by `resultHeight` with
`r-box` corners; never fill and cut it. After `space-s` put the result sentence in
Subheadline `text` and its day in Footnote `muted`. Without a picture put the sentence
in the picture's place, once. The whole button opens the work, the picture too.

All opens this project's results only, newest first, with Before and After beside each
other and their labels above in Footnote `muted`. A picture opens large. The sentence
opens the work. No page combines the results of all projects.

A phone has no Files part, even when the Mac has files.

### Bots

A horizontal ScrollView, the other bots in the factory's order. Each is one button,
`botChoice` by `botChoiceHeight`, with `space-s` between. The face is 48 by 42, the
name Footnote regular, the mark underneath in its own nine-point-high room. Reserve that
room when there is no mark. A long name widens its button and the strip scrolls.

Tap a face to put `raised` with `r-bubble` corners under it. The other faces recede;
their names stay `muted`, not disabled, and their marks stay readable. The selected
bot's purpose is one sentence in Body `text` below the strip. Tap it again for everyone.

One timeline: Now, Today, Yesterday, then the days. Questions stand only under Now.
One piece of work waiting for your answer isn't a second finished row elsewhere.
Under Now the second line names the project unless the work needs you or got stuck.
A past row says “finished” or “got stuck” and what follows, when known. Never infer
that something finished merely because there's no explanation of its failure.

### A piece of work

The same page from every place. A Title 2 name and a Subheadline line with the project
and bot as underlined links, the small face beside the bot. A day is `muted`.

Under way: what was asked, then Now with the bot's face and last words. Stop is a text
button with the square in `bad`, only while there's work to stop. It asks first in
the system's confirmation dialog.

Finished: the result sentence is the title. Then Before and After, What was tried and
What was asked. A thing tried has `checkmark` in `good` if it worked, `crack` in
`bad-soft` and words if not. Keep attribution and the warning about outside content.
Without a result don't invent a sentence, a test or a picture.

### A row of Chats (`ChatsRow`)

The face or faces on the plate, then the name in Headline over one line in Subheadline, `muted`,
and the time at the trailing end of the first line in Footnote, `muted`: "10:33", "yesterday",
"Friday", "14 December". 76 high, no line between rows.

- **The lead's chat is first, with `pin-filled`** after its name, small and `muted`. Its second
  line is how the newest message there begins.
- **A project** has the faces of its bots, four at most. While it waits for you its second line
  is the status "needs you" and the cards left; else how its newest message begins, or the cards
  left. Something you haven't read is a dot of `text`, 8 wide, at the end of the second line.
- **"4 quiet projects"** is a row of one line in `muted`, set in as far as the names.
- **Bots** is a section label, and each bot but the lead a row: its card and how it stands, or
  what the bot is for. The lead isn't said twice: its page opens from the face over its chat.
- **Waiting's rows** are the same shape: the face of who asks, Forge's sentence of the ask in
  Headline, two lines at most with its code in the monospaced face, then the project and the card
  in `muted`. A row opens the ask's page and has no answer.

### A chat in bubbles

- **Over it:** the faces of who answers and the chat's name beside them, in the middle of the bar
  and in the row of its buttons (`headFace`; a project's bots at `headFaces`; the name as every
  bar's title). A single bot's face and name are one button that opens its page. Nothing of the
  chat's own stands under the bar but what's pinned there.
- **A bot's words** are bubbles of `raised` at the leading edge, `r-bubble`, at most `bubbleShare`
  wide. Each paragraph is a bubble of its own, `bubbleGap` apart; a heading stays with what it
  heads and a list with the line that leads to it. Code and a table take the whole width. Over the
  first: the small face, the name in the bot's hue and the time.
- **Yours** is one bubble of `raised` at the trailing edge, at most 80% wide.
- **No fold of what a bot did,** and no steps. While it works, one line says so at the foot, with
  "Stop" at its trailing end; "Stop developer?" is the system's confirmation.
- **What waits for you** is a card of `panel`, `r-bubble`, the whole width: the mark and Forge's
  sentence of the ask, and under it one pill, "Read and answer", in `accent-fill` with
  `on-accent`. It opens the ask's page. The card has no answer of its own, and once it's answered
  it's the sentence alone.

### Results

Each result, the last first, `space-3xl` apart: the bot's small face and "developer shows Refund a
part of an order" in Subheadline, `muted`; its sentence in Title 2; the picture; then "Tried by
developer" in Headline, the sum in Subheadline, `muted` ("It says it used what it built, as you
would, and both worked."), and each thing tried after `checkmark` in `good` or `error-circle`.

- **Before and after are one frame** with `r-picture`: how it is from the line to the trailing
  edge, how it was before it. The line is 2 wide with a round handle of 28 that has `chevron-left`
  and `chevron-right`; a drag anywhere on the picture moves it. "Before" and "After" are Caption on
  a dark capsule at the upper corners, and go where the line comes near them.
- **A result with one picture** shows it whole. While a picture is on its way its room is a
  rectangle of `panel`, 16 to 10.
- **A result written after reading something from outside** says so over its picture, with
  `important-filled` in `bad`.
- **Without the newer Forge on the Mac** the page is one line: "Results need a newer Forge on your
  Mac. Until then they're in the Mac app."

### Activity and Used on the phone

- **Activity** is one line of time: a section for Now and for each day, and in each a row with
  the time in Footnote, `muted`, the bot's face, and one sentence, "developer finished **Paginate
  GET /orders**", with how it ended under it in Footnote, `muted`. A hairline in `edge` joins the
  faces of a section. A row opens the chat or the card it's about, never a run.
- **Used** has a ring for each limit (`ring`, `ringLine`): the track in `raised`, the part used in
  `text`, the percent in Title 3 in the middle, the limit's name in Subheadline semibold under
  it and when it resets in Footnote, `muted`. Then "Used in this factory": a row for each day with
  its name, a bar and the percent of a day's share, today's in `text` and `accent-fill`, the
  others in `muted` and `edge`. Then what the bots needed of you today, in sentences. No token is
  named.

### A bot's page on the phone

The face large and in the middle (a pixel of 8), the name in Title 2 under it, what the bot is for
in Subheadline, `muted`: one line stands in the middle, a longer one is read from the leading
edge. Then its cards by project: the title in Body, how it stands in
Subheadline, and for one that goes on or failed how its bot's last words begin. No card has its
number here. The prompt at the foot writes to the bot.

Each is named as its class. "Built on" is the system control it's made from.

### Row (`.row`)

The one line of every list. Built on a `List` row without separators
or a `Button` in a `LazyVStack`.

- **Parts:** lead (`.row-lead`, `lead` wide: a face, which stands by both lines, or a project's
  `hash` or an icon, centered on the first), main (`.row-title` in Body over `.row-sub` in
  Subheadline, muted, `space-xs` between), tail (`.row-tail`: an unread dot, a count, a value). At the
  accessibility sizes a count goes under the text; an unread dot, which says nothing on a line
  of its own, stays at the end of the first line.
- **A lead without a bot:** a card for you, for Forge or for a word the app doesn't know has
  `circle-dashed`, and its second line says who. A line of Activity that starts a workflow,
  or has no bot, has an empty lead; its text stays where every row's is.
- **Size:** `space-m` above and below: 70 high with two lines, 46 with one.
- **A row is one button.** The whole row is tapped, and it has one job. A row never holds a
  second control.
- **No arrow.** Rows open things; that's what a list is. `caret-right` stands only where a row looks like
  one that opens nothing: Routines and Runs at the end of Activity, and an ask's head.
- **A time stands on the second line,** after " · ", so that a title has the whole width.
- **The first line:** a bot's or a project's name is one line. A card's title wraps whole. A line
  of Activity takes two lines at most (`.two`) and the row opens the rest.
- **A chat is the first row of its page:** "Chat" with `chats` in the lead, on a project's page and on
  the Bots tab, where it's the factory's. Under it stands how the newest message there begins
  (`.row-sub.begins`): who wrote it, "lead: Semicolons are on #83 now.", in `muted` on one line, three at
  the accessibility sizes. Yours begins with "You:". An ask that arose in the chat itself and on no card
  is "needs you" there instead. With nothing said yet a project's row is "Chat" alone, and the factory's
  says "Ask for a project, or anything else". The unread dot stands at its end.
- **A bot's words in a row have no Markdown marks.** A Chat row and Done lately show the first sentence, by
  the Mac's rule; a bot's page goes on from it for two lines. A message that's only code or a table begins
  with the first line inside it, on a Chat row and on a bot's page. Done lately says what the run was for.
- **A bot in the list of bots** (`.row-sub.stands`) has its card and how that stands on the second
  line: "#83 Semicolons, not commas · working". The title gives way with "…", the state never does and
  stands right after it. Without work it's what the bot is for. At work outside a card it's where: "The
  factory's chat", a routine's name. With several at once it's the one that needs you first: needs you,
  finished or didn't come in, can go on, Claude Code doesn't start or can't start, failed, working,
  comes in, queued, waits for Claude, and last paused or interrupted.
- **A project's second line** is "needs you" with its mark if something in it waits, then "3 cards
  left". With no card left it's how its instructions begin. The quiet projects are one line at the
  list's end, "4 quiet" (`.show-more.in-list`), which opens a page of them. If the last one wakes
  while that page is open, it says "No project is quiet now." and stays.
- **A project with nothing to say** (no card left, no instructions, nothing that asks) is one
  line, 46 high.
- **Before the lead's name is known** the prompt says "Write to the lead · @ another bot". In a
  factory without a lead it says "Name a bot with @".
- **Unread** is an 8 point dot in `text` at the trailing edge. It hasn't the accent: unread isn't "waits
  for you".
- **Without leads** (`.no-lead`, for a whole group) the text starts at `margin`.
- **States:** pressed is the system's highlight. Not connected changes nothing in a row but the
  minutes, which go.
- **Largest sizes:** the tail goes under the text, `space-xs` below it, and every line
  wraps.

### Page name (`.page-name`) and section label (`.section-label`)

- **A page's name** starts the first screens of the three tabs: Title 2, in the page, `space-m` over it and
  `space-s` under it. It scrolls away with the list. The tabs have no words, so nothing else says
  it. A project, a card and a chat have theirs in the bar.
- **A section label** names a part of a list: a column of a project's cards with its count, a group
  of Activity, a project on a bot's page. Body, regular, muted, sentence case, `space-2xl` above and
  `space-xs` below; `space-m` above when it's the first thing on the page, or under the page's name or the
  reach line, so it stands where a first row's words do. It's as large as the
  rows under it and starts at `margin`, left of their text. There's one level of label, never two.
- **A column with no cards** isn't there. A project with no card at all has one sentence instead.
- **Backlog and Done show five cards,** then "Show all 23", so that what's going on isn't under what isn't:
  the backlog's first five, done's newest. A card that waits for you is never behind that line: one
  that needs you, is finished, didn't come in, can go on, or whose Claude Code doesn't start. In a column that acts as done, a run that completed says nothing: the column does.

### Status (`.status`)

A mark and a word, both but for "working" on the Mac ([Marks](#marks)), in Subheadline, and in Footnote in the
Mac's sidebar and on its cards. The states are the spec's (§4.9). Only the mark has the color.

| State | Mark | Its color | Word | Its color |
|---|---|---|---|---|
| Needs you: a bot asks you something | `field` | `accent-fill` | needs you | `text` |
| Finished, or its work didn't come in twice in a row: a card that waits for your word | `field` | `accent-fill` | finished, didn't come in | `text` |
| Can go on: the Claude limit has reset, and the run goes on once you say so on the Mac | `field` | `accent-fill` | can go on | `text` |
| Working | `tiles` | `good` | working | `muted` |
| Comes in: a card's work comes into your branch, on your yes | `circle-fill` | `good` | comes in, comes in after #81 | `muted` |
| Queued | `circle-fill` | `muted` | queued | `muted` |
| Waits for Claude: a limit is reached | none | | waits for Claude | `muted` |
| A limit from 90%, a limit at 100% | `warning` | `bad` | nearly used, reached | `text` |
| Done | `check` | `muted` | done | `muted` |
| Failed | `crack` | `bad-soft` | failed | `text` |
| Claude Code was started and says nothing | `crack` | `bad-soft` | Claude Code doesn't start | `text` |
| A card in Ready can't start: your checkout is on no branch | `warning` | `bad` | can't start | `text` |
| Stopped, interrupted, paused, not started | `stop-fill` | `bad` | the state's word | `text` |
| Quiet | none | | the bot's role in its place | `muted` |
| A word the app doesn't know | none | | the word as sent | `muted` |

A card without a bot and one that waits for other cards have no status: "no bot yet" and "waits for
#83" say it. "Claude Code doesn't start" isn't "needs you", as on the Mac's board: the phone has no ask
to open for it. No time follows "comes in" or "can't start": the one the app has is the last run's.

What follows a state on the same line is joined with " · " in muted: "working · 2 min". A round or square mark is set out by the room its symbol has inside,
so that it starts where text would. A mark's middle is the middle of the small letters beside it (half
the x-height over the line they stand on), to within half a point. The mark never parts from the
first word of its state: where they don't fit on a line, both go to the next. "needs you" is held whole with its mark. A longer
state may wrap between its later words ("Claude Code" / "doesn't start"), never inside a word, and
is never shortened.

### Reach line (`.reach`)

Says the Mac can't be reached. First thing under the top bar, on every screen and sheet, over the
page's name and the content, which stays as it stood. Built on a plain view, not a banner that
slides.

- **It has a row's shape:** a symbol in the lead's column in `text` (`moon-fill`, `cloud-slash`,
  `wifi-slash`, `clock`), what's wrong in Body, and under it in Subheadline, muted, how old the
  screen is. No fill and no line.
- **It stays under the bar while the list scrolls,** as it holds for all of it, on the glass panel of
  what's pinned there: rows and messages pass behind it. A failure in a chat stands on the same
  panel.
- **At the accessibility sizes** it would fill the screen. In a list it scrolls with the rows. A chat
  opens at its end, where a line that scrolls is out of sight, so there its first line stays under the
  bar with `caret-right` at the trailing edge, and a tap opens the rest as a fold does. VoiceOver
  reads all of it either way.
- **Words:** the spec's §4.3, whole, folded only as above.
- **Nothing ever says "connected".** When the line is gone, the Mac is reached.
- **It isn't red.** Being away from the Mac is ordinary.
- **It has no button.** While the Mac isn't connected, "Pair again" is the last row of the factory menu. Before any factory is known, the menu carries the Mac's name and holds only that row.

### Empty line (`.empty`), failure (`.failure`), skeleton (`.skeleton`)

- **Empty:** one sentence in Body, muted, where the list would start. No picture and no button:
  the prompt is right under it. Only the factory's chat has the lead's face and name with it, as on the lead's
  page: a new factory begins there.
- **Failure:** `crack` in `bad-soft` in the lead's column, the Mac's words in Subheadline `text`, and
  "Try again" as a text button at the trailing edge when trying again can help. It stands where
  the thing would be: on a tab, under the page's name and over the rows that are still shown; in a project, under
  its Chat row; in a chat, under the bar.
  Never a dialog. At the accessibility sizes "Try again" goes under the words, `space-m` below
  them. When the Mac answered and the app can't read it, the words are "This app can't read what your Mac
  answered."; "Your Mac didn't answer." is only for no answer in time.
- **Skeleton:** three still rows in `raised`, of the list's own shape and height, shown only when
  a first load takes over 400 ms. No shimmer.

### Text button (`.text-button`) and "show more" (`.show-more`)

A text button is Subheadline semibold in `text`, at least `tap` high: "Try again", "Send again",
"Delete". Stop is "Stop" in `text` after `stop-fill` in `bad` (`.text-button.stop`). "Show all
37" is Subheadline muted, at least `tap` high, and says the number; in a list it starts where the
rows' text does (`.in-list`).

### Chat (`.chat`)

Messages `space-2xl` apart, the parts of one message `space-m`. Text is Body with 24 a line, also
where a line holds code. Built on a `ScrollView` with a `LazyVStack`, at the top while it fits, else
anchored at the bottom.

| Part | Class | Look |
|---|---|---|
| A day | `.day` | Footnote, muted, centered: "Today", "12 June" |
| Your message | `.mine` and `.bubble` | Body on `panel`, `r-bubble`, at the trailing edge, at most 80% wide. One of more than 40 lines is 80% wide, however short they are |
| Under your message | `.under` | Footnote, muted: "Not sent yet", "Not confirmed". A refusal in `text` after `crack` in `bad-soft`, which stands on its first line, then "Send again" and "Delete" on the next. Where these two don't fit side by side they stack, `space-s` apart. One that couldn't be kept looks like a refusal: "This couldn't be saved here, so it wasn't sent." One first tried over 6 days ago has "Delete" alone: not confirmed, it says, muted, "Not confirmed, and too old to send again. Look on your Mac whether it arrived."; refused, it keeps the Mac's words |
| A bot's message | `.says` | Reading, full width, no bubble. `.who` over it, in every chat: face, name in the bot's hue (Subheadline semibold), time muted |
| What a bot did | `.fold` | 44 high to tap. `caret-right`, "read 3 files, ran 1 command"; Subheadline, muted. What failed is counted last: "ran 2 commands, 1 failed". A card's comments are no file and have no count: "read 2 files, read comments, ran 1 command". Open: `caret-down`, and under it `.steps`, one line each: its verb, and what it acted on in the monospaced face. The verbs start at `margin + hang`; a failed step's `crack`, in `bad-soft`, hangs before its verb |
| Forge's line about a card, in its project | `.card-line` in `.card-lines` | One line in Subheadline, muted: the card and its state as a [status](#status-status), " · ", the bot. Under it how its bot's last words begin, Body, two lines at most. `space-2xl` apart. The whole entry opens the card |
| Forge's line when instructions change | `.card-line` | "instructions changed", and under it each line that went or came after "−" or "+", two at most. Opens the instructions |
| Forge's other lines | `.forge-line` | Footnote, muted, with the state's mark if there's one: "stopped · you stopped it at 10:46" |
| Markdown in a message or a card's text | `.md-heading`, `code`, `a`, `ul`, `.table` | A heading is Reading, semibold, in `text`: New York, as the words under it. A table is Subheadline, in Figtree, which has no italic here, so a word in italics stands upright in a table; a cell one line unless it's wider than the text around the table. A table wider than the screen runs to the screen's edge and scrolls sideways by itself. Bullets are muted and hang. Code in a line is monospaced on a chip of `panel`. A link is `mark-link`, underlined. Yours keeps Body/Figtree, including its semibold headings; a bot's keeps Reading/New York. Your bubble spans the available width when it contains code or a table. Its code block is raised, with code in text and the language in muted. |
| A code block | `.code-block` | Footnote monospaced on `panel`, `r-box`, no outline, its language in muted over it. It wraps, and where a line goes on it's set in by two characters. Past 40 lines, "Show all 212 lines" |
| A reply being written | `.caret`, `.live` | It stands where it began, and stays there when it's finished. A block caret after the last character, in code too, never on a line alone. Under it the bot's status at the leading edge and Stop at the trailing edge, one such line for each run. A run with no words yet has its line at the chat's end, and there it begins with the bot's face and name. Under one that can go on stands "Let this run go on from your Mac.", Footnote, muted, `space-xs` below; on a run's page it stands before the facts. The Mac that runs Forge has **Go on** beside Stop instead |
| An ask where it arose | `.ask-notice` | A `panel` row, `r-box`, at least `control` high: `field` in `accent-fill`, the ask's head, `caret-right`. It opens the ask's sheet |
| Pictures | `.pictures`, `.picture` | 132 by 96, `r-picture`, at most four. Yours at the trailing edge over your bubble, a bot's under its words |
| A picture's note | `.picture-note` | Footnote, muted: "from outside" |
| A picture not kept | `.picture.gone` | `image` and "no longer kept" on `raised` |
| To the newest | `.to-newest` | A round glass button with `arrow-down`, centered, `space-m` over the prompt, only when you've scrolled up |

- **Your bubble is `panel`, not the accent.** The accent is what you're about to send, not what you sent.
- **A bot's words are never in a bubble,** and what you say never out of one. Only the text of a card you
  wrote stands without one, as it isn't said to anyone: [a card's text](#a-cards-text-card-text).

**Previous message** (`.jump-lane`, `.message-jump`) is a native Button in a clear lane below the bar, reach/failure and any pinned card head. A centered capsule of the system's glass (the raised ground in the Mac app), text, Subheadline semibold, arrow-up and words Previous message, space-s apart; space-l at the sides and space-m vertically. Minimum tap each way; whole wrapped label at accessibility sizes. No shadow. Its label for VoiceOver is To your previous message. It floats close under the bar: the lane reserves its measured height during browsing, with space-s under the capsule, so a message you jump to lands clear of it, and the messages pass behind the lane and stay to be seen. What the lane says instead of the button (nothing earlier, a failure) is on glass too. To newest floats over the messages on a glass disc, space-m over the prompt, and takes no room of its own; in the Mac app it has its own bottom slot (`.chat-bottom`). The person gains a way to recover their question without losing their draft, and loses no system navigation or readable words. In these mockups `.chat-review`, `.chat-chrome` and `.chat-scroll` depict those measured regions, not fixed safe-area values to copy.

**No readable chat room:** before suppression, measure the candidate reach/card head, complete previous-message lane including feedback, bottom navigation slot, dock and keyboard. The remaining message viewport must accommodate one complete Reading line plus space-l and space-2xl clearances. Otherwise show plain canvas instead of messages and remove Previous message and To newest together. Keep the reach line, search failure with Try again, or bounded-search result with Look further back, whole and independently scrollable if necessary. These recovery actions are not suppressed with positional navigation. Keep the prompt, draft, anchor and live-follow state unchanged. Continue evaluating the unsuppressed candidate geometry, so hiding controls cannot make the fallback oscillate. Restore the same anchor when room returns; geometry changes do not trigger a search or landing. Hidden messages and positional controls are absent from VoiceOver; feedback is announced once, and recovery buttons retain their existing labels.

**Message viewport edges on a phone:** nothing fades and nothing is covered. The messages pass behind the bar, the lane, To newest and the prompt, and only the system's soft blur is on them at the screen's edges. The two fades that follow are the Mac app's.

**Message viewport bottom:** `.chat-scroll` fades to canvas over its final space-2xl, before the separate navigation slot. Its bottom padding is space-2xl so the final line or control can scroll wholly above the fade. Reduce Transparency uses a solid cutoff instead. Neither navigation button nor search feedback is faded.

**Message viewport top, under the lane:** messages fade to canvas over the first `space-l` below the lane. There's no fade while the message at the top starts below the lane, so one you've just jumped to has its full color. The fade grows as that message scrolls away and is whole once `space-l` of it has gone. It follows the message, not the pieces a long one is laid out in, so it never flickers inside one. The lane and its capsule are never faded, and nothing runs behind them. Reduce Transparency uses a solid cutoff.

**Markdown blocks** (`.chat-md`) use space-m between parts. Lists (`.md-list`, `.md-tasks`, `.md-item`) preserve hanging markers, including static task boxes. Code on the bullet's line begins beside its marker and belongs to that item. A quote (`.quote-block`) has a muted one-point rule per level, at most three, and space-m inside; code and tables remain within it. A table (`.md-table-scroll`, `.md-table`) scrolls sideways alone and has real column headers. A Markdown image is picture, its supplied words and its address; nothing loads. Chat/card hard line breaks stay.

- **A bare address** (`.md-link`) is `mark-link`, underlined, whole, and wraps with the words around it. A text that holds one is at least `tap` high, and the address can be hit in all of that room, never where another line stands. Every link, a card's number too, can be hit over its line's whole height, also where the line under it is right below; a long press that begins on a link selects nothing, one beside it does. A tap asks first, with the whole address. The parentheses round a picture's address are muted.
- **Your message over 12,000 characters** is cut inside its bubble. "Show all 17,400 characters" stands under the words, on their left edge: Subheadline, muted, `tap` high. It opens a page without a prompt, "Message" in the bar, or "#83" for a card's text. There your words stay yours: a message is Body on `panel`, `r-bubble`, from `margin` to `margin`, and a card's text is Body without a bubble. A bot's are Reading on the canvas. The reach line and the fades are a list's. In a bot's words and in a card's text another card's number is a link; the number of the card you're on is plain text.
- **What a bot is for** is drawn as Markdown on its page, all of it in Subheadline, muted, code and bold words too. Code keeps its chip of `panel`, and a link is `mark-link` and asks first. In the list of bots it has no marks.
- **A table is as wide as its columns,** not as the page. Columns are `space-l` apart, and a cell has half of `space-xs` over and under it. The line under the head is `hair`, muted, as wide as the columns, with `space-xs` over and under it. A cell is one line until it's wider than the text around the table, then it wraps at that width. A wider table scrolls: a bot's runs to the screen's edge, but in a quote, a list or your bubble it stays inside that.

### A card's head (`.place-head.card`)

Its title in Headline, whole, then one line in Subheadline, muted: its column, its bot with the face,
what it waits for or what starts after it. It stays under the bar on the glass panel of what's pinned
there: the messages pass behind it. It goes while you write, as the tabs do. A tap goes to the top of the page, where the card's
text begins. At the accessibility sizes it scrolls with the messages. A
project's chat and the factory's have none: the bar says where you are.

### A card's text (`.card-text`)

What the card asks for, first on its page and under its title, on `margin` and as wide as the screen's
text. It's the card's own text and no message: no bubble, no speaker, no time.

- **Yours stands bare,** in Body with 24 a line. Its Markdown is as on the canvas: code on `panel` in its
  language's colors, a wide table to the screen's edge. The bots you name are semibold, as in a bubble.
  A card's number is a link, as in a bot's words.
- **A bot's** (`.theirs`) is Reading, and over it, `space-m` above the first line, stands who wrote it
  (`.written`): its face, `space-s`, "Written by " in `muted` and its name in its hue, all Subheadline, regular.
  A message's name is semibold and has a time; this has neither.
- **After content from outside** a warning stands `space-xs` under that line, when a bot wrote the text:
  `warning` in `bad`, then "A run that read content from outside wrote on this card" in `text`,
  Subheadline. Its mark is centered under the face, so both lines' words start on one edge. Never folded or cut.
  Over a text of yours or of Forge's it would accuse the wrong one: what such a run wrote was the title then. So it
  stands under the title, `space-xs` below, as "A run that read content from outside wrote its title". On a card
  without a text it stands there too, with the words for the card.
- **When it isn't known who wrote it** a bot may have, so it's drawn as a bot's: `circle-dashed` in `muted`,
  "Written by someone", Reading. Never as yours.
- **Forge's** has "Written by Forge" without a mark, and the text in Body.
- **The line under it** (`.card-end`): `hair` high in `edge`, from one edge of the screen to the other,
  `space-2xl` over and under it. The person gains a place where the card ends and the talk begins, and loses
  nothing. A `---` in a text stops at the margins. The line under a wide table's head can come to both edges
  once the table is scrolled, but it's in `muted` and has the head right over it. The card's line is there once
  anything is under it (a day, a message, one that isn't sent, an ask's notice, a run's line), and not before.
- **Without a text** there's no gap, no "Written by" and no line.
- **A long one** is laid out in pieces with no seam: who wrote it and the warning are over the first alone,
  "Show all 14,210 characters" is under the last, and the line after that. The page it opens has the same
  line and warning over the whole text, and yours has no bubble there either.
- **The page opens** at its newest line, or at the top of this text while no run has started.
- **Previous message** still ends at this text when it's yours: it's the first thing you wrote there.

### A project's page

One list, pushed from the Projects tab: the Chat [row](#row-row), then its cards under their columns' labels: Ready, In progress, Review, Backlog, Done. So what's going on comes before what isn't. After the columns a group of no-lead rows opens Files, Routines, Used and About, in that order. Files remains when empty; Routines is omitted when no routine belongs to the project; Used remains. About has how the instructions begin under it, two lines in Subheadline, muted, and opens the existing sheet with the instructions, bots and folder. A project without instructions has no About row. All four rows use Body text and no arrow. The prompt writes to the project. A tap on a card pushes it, so back leads to its project.

### A project's Files (`.file-list`, `.file-preview`, `.file-reader`)

One newest-first list for maintained project texts and delivered pictures/files, in month groups. It isn't a view of the repository. A maintained text appears once, by its newest write. A delivered item is its sent version. Its name is Body text, whole, its author and time Subheadline muted; the card number follows when known. Its preview occupies a `tap` square in the row lead (`--lead: tap` in `.file-list`), with `r-box` corners on `raised`. An image thumbnail may crop, but the image opened from it never does. A text's preview is its real extension in Footnote monospaced, muted. The whole row is one button, not two. No bot hue is used for a file's name. At accessibility text sizes decorative previews are omitted, the name starts at `margin`, and all author/time/warning words wrap; this trades a tiny preview for room to read provenance.

The preview’s top aligns with the filename’s first line box. Its glyph is centered within the `tap` square, not on the filename’s first line. This exception applies only inside `.file-list .row-lead > .file-preview`; ordinary row leads retain first-line centering.

`.file-reader` has a Title 2 serif file name in the content, not repeated in the bar, then its author and time in Subheadline muted. After `space-l` comes Show in chat, a standard text button, when a source message is recorded. Without one, a known card can be opened by Show card #83; nothing invents a message. After `space-l` the Markdown is Reading; other text is Footnote monospaced, literal, selectable and wrapped. There is no HTML execution. The normal long-text rule applies. Neither file content nor a picture has approval controls.

A marked text carries the Mac's sentence, "Written after its run read untrusted content", after `warning` in `bad`, before its text. Its row has the same sentence after its author/time. The mark isn't amber. “no longer kept” belongs to expired pictures; a removed maintained text instead says "that file was removed · its versions stay 30 days". No versions browser or restore button.

**Show in chat** pushes the source's real chat at that message. `.source-mark` is the Forge line "From Files", Footnote muted, immediately before its author. No panel, border, amber or bubble marks it. VoiceOver announces it and focuses the source. Back restores the file/version and reading position, and Back from there restores Files' position. A stale or missing source is reported as missing, not guessed.

### A whole file picture (`.file-stage`)

Uses the existing black `stage`, Close and system Share, without the dock. Inside `.file-stage-content` the fitted whole image and `.file-stage-about` are in one vertical scroll, not overlapping absolute layers. Attribution is the existing who line; the filename is Subheadline, the warning Footnote, and Show in chat a text button. Their gaps are `space-m`, with `space-2xl` between image and metadata. At large accessibility sizes all metadata remains reachable by scrolling, and none covers or cuts the image. On stage neutral copy is `on-stage`; bot hues keep their dark values. With expired pixels Share is absent but attribution and Show in chat stay. Close pops to Files; Show in chat pushes on the same stack and Back returns to the viewer. System transitions; no added haptic.

### Knowledge

Reached from the factory menu. Plain no-lead rows under Pinned, Documents, Decisions and Specs, empty groups omitted, a pinned item only under Pinned. Titles wrap whole; second lines are Git author/time, Subheadline muted. Missing commit metadata says "not committed", never an invented bot or time. The reader uses the file reader's layout without Show in chat or a file's external flag. Markdown remains faithful to its source. No pin control, repository browser, edit or acceptance action. Its prompt writes to the lead in the factory's chat.

### A project's routines and use

Each is a pushed page with the project prompt. Routines uses the existing rows and routine/history destination, filtered by actual project membership, without a switch or Run now. Used has Today and This week as no-lead rows with tokens and runs in their second lines; no share of a factory budget, no Claude limits and no account. Known zero uses the terminal's "nothing today" or "nothing this week". Cached use carries its as-of time and actual interval. These pages follow the normal load/failure/reach rules independently.

### Waiting (`.ask-list`)

The first tab: every ask, whole, each on a panel of its own. Built from the [ask](#ask-ask) in a
`ScrollView`.

- **An ask is the same here as in its sheet:** the same parts in the same order. It stands on `panel`
  with `r-bubble` corners, `space-m` from the next, and reaches `space-m` out of the margins, padded by as
  much. Its head (`.ask-head`) opens the card, or the chat, where it arose: `caret-right` says so. An ask
  that arose nowhere the phone can show has no arrow and opens nothing.
- **The oldest is first.** A new one comes in at the end and moves nothing you're reading.
- **Nothing is folded.** With fourteen waiting there are fourteen, whole. A long command is read by
  scrolling the page; nothing in an ask scrolls by itself or is pinned. The answers come after what they cover.
- **After an answer** its panel goes and the next moves up. All answers on the page are off for 2 seconds,
  as after a change, so a second tap can't answer the next one.
- **While you write** every answer is off, so none is hit by a slip.
- **The prompt writes to the bot of the ask at the top of the screen,** about its card: "Write to qa
  about #85". It's the first ask whose answers aren't past the bar yet. Once you've scrolled to the
  list's end it's the last ask, which can't come up to the bar. A list that doesn't scroll keeps the first.
  It stays that bot's from the
  tap on the prompt until you've sent or put the keyboard away without words. Where that ask is
  Forge's own, the prompt is the lead's.
- **Empty:** "Nothing waits for you.", and the prompt is the lead's.

### The prompt (`.dock`, `.field`)

Built on `TextField(axis: .vertical)` in a shape of ours: `field` with a `field-edge` outline,
solid, `space-l` from the sides, 56 high with one line. The same in a chat, on a card and on a tab.

- **Hold to talk** (`microphone-fill`, `text` on the disc) stands at the leading edge until pictures can be
  sent. The mockups show the `plus` that comes then, and the microphone moves beside the send button. Held, it's
  `on-accent` on `accent-fill`, and an empty prompt says "Listening…" in the hint's place, as your finger
  covers the button. It answers with the system's start haptic. What went wrong is said in a popover at the
  button. On a phone that doesn't know your language it's gone, and the words start `space-l` from the edge.
- **Parts:** `plus` at the leading edge (the system's menu: Photo Library, Take Photo), the text in
  Body, the send button at the trailing edge. Each button is `tap` by `tap` with a disc of 36 in
  `raised`, 10 from the prompt's end.
- **The hint** says who gets it, by name, with "Write to". On the pages of the factory it's the lead:
  "Write to lead · @ another bot", without the second part while the lead is the only bot. On Waiting it's the bot of the ask at the top: "Write to qa about
  #85". In a project it's the project: "Write to shop · @ a bot". On a bot's page and on its card it's
  the bot: "Write to developer". On a card in Backlog, Ready or Done and while its work comes
  in, "Leave a note", with a bot or without: what names nobody starts nobody there. Once the card is finished, "Say what's missing"; and when its work didn't come in twice in a row, "Say what to do". At
  the accessibility sizes what follows the first name goes, and the line over the prompt says it once
  you write. VoiceOver always reads it whole: "Write to lead, or to another bot with @". A hint is
  never cut: it wraps. At rest all its lines show.
- **Send** has a muted arrow on `raised` when there's nothing to send, and `on-accent` on
  `accent-fill` when there is (`.ready`). The cursor is `text`, and so is the bot you name, in
  semibold.
- **Attached pictures** stand in the prompt above the text, 68 square, each with a remove button
  whose tap area is `tap` by `tap`. They stay while the words under them scroll, so you see what you
  send. When the largest sizes leave no whole line for the words, the pictures go while you write, and
  the line over the prompt is only its bot and card: "designer, on #62". VoiceOver reads both whole.
- **It grows** to six lines, or until its top is `space-s` under the top bar, then scrolls inside.
  At the accessibility sizes the text stands over the two buttons once you write.
- **At rest at the accessibility sizes,** while you aren't writing, it shows at most the first two
  lines of your draft, ending in "…" when there's more, over the two buttons. So the list stays
  in reach on every tab. A tap on the words brings back the keyboard, the full height and the
  cursor where it was. VoiceOver reads the whole draft. At the other sizes it keeps its height.

**While you write** the tabs are gone and the prompt stands on the keyboard. Over it stands what
sending does (`.starts`): the bot's face, then "Sending starts" in muted and the bot's name in
`text`, Subheadline.

- **On a page and in a project** it's there whenever there's text, and says where the message goes:
  "Sending starts lead, in the factory's chat", "Sending starts qa, on #85". A message from a bot's page
  goes to the factory's chat with that bot addressed: "Sending starts developer, in the factory's chat".
  In the factory's chat it's there only when you name another bot, or one nobody knows.
- **On a card that waits for your word** it says what your words answer: "Not yet: reviewer works on
  with what you write". Only when you name nobody, or only the card's own bot.
  With another bot named it's the usual line, "Sending starts qa", as the card goes on asking.
- **After "@"** the bots that can be named stand over the prompt as chips (`.chip`, `tap` high).
  While a finger is on a chip its ground is `raised` instead of `panel`, at once and with no move. It
  goes back when the finger lifts or the row scrolls. Its face keeps its hue there, as a mark and
  not a word.
- **Dragging the list down** closes the keyboard, and so does a downward drag on the prompt that
  starts outside its words and its two buttons. Your words stay in the prompt. A drag on the words
  scrolls or selects them.

**After sending from a page that isn't the chat it goes to,** the keyboard goes, the tabs are back, and
the same line says "lead is on it · its answer is in the factory's chat", or "in the chat" on a
project's page, "on #85" from Waiting, with `caret-right` (`.starts.sent`). For a bot at work it says
"developer reads it when its run ends · its answer is in the factory's chat". The whole line is tapped,
at least `tap` high, and opens that chat on the tab you're on. It goes when you write again or leave the
screen. With the Mac away it says "Not sent yet · it's in the factory's chat". A message that wasn't
posted has the Mac's words there in `text` after `crack` in `bad-soft`, and its text is back in the prompt.

**Not connected:** the prompt stays on. In a chat, what you send is held under your bubble as "Not
sent yet".

### Ask (`.ask`)

On `panel`: whole on the [Waiting](#waiting-ask-list) tab, and as a sheet from a card, a project's
chat or a run. The same parts in both, in this order, `space-l` apart, in one scroll:

1. **Head** (`.ask-head`): the face of the bot that asks, 32 wide, then Forge's sentence in
   Headline, and under it where the ask belongs (`.place`), in Subheadline, muted: "shop · #85 Check the
   file in Excel". Both wrap whole. An ask of Forge's own, or a workflow's, has `field` in `accent-fill` in
   the face's place. The sentence is always Forge's: a bot's question stands in the box and never as the
   head. On Waiting `caret-right` stands at the trailing edge, but not at the accessibility sizes, where the
   words need its room and VoiceOver says it's a button.
2. **Warning** (`.warning`), when there is one: `warning` in `bad` and the sentence in
   Subheadline `text`.
3. **Box** (`.box`): on `canvas`, `r-box`. Everything that isn't Forge's, and nothing that is but
   the names its parts stand under. A command is `.command`: Callout monospaced, wrapped at
   spaces, later lines set in by two characters. A bot's words are `.bot-words` in Body. A
   change is `.change`: Footnote monospaced, a removed line in `bad` with "−", an added one in
   `good` with "+". Inside the box, `in` and `reason` are facts (`.facts`), and so are `conflicts`,
   the files in conflict, and `printed`, what a check printed, in Footnote monospaced.
4. **Facts** (`.facts`): the Mac's names in muted, the values in `text`, Subheadline,
   `space-xs` apart, two columns. One column at the accessibility sizes. `asked`, when it came, is the
   last. The card isn't among them: the line under the head has it. A name stands on the baseline of its
   value's first line, also where the value is monospaced and smaller. After the facts come the Mac's
   notes, when there are any, each a line of its own in Subheadline `text`: "`main` has moved on by 4
   commits. They're merged with it first."
5. **Answers** (`.answers`): see below.
6. **Under the answers** (`.under-answers`): Footnote, muted. A refusal is Subheadline in `text`
   after `crack` in `bad-soft` (`.refused`).

**The answers, by what the ask is:**

| Ask | Answers | Look |
|---|---|---|
| Signed (permission, budget, run's start, gate) | Two | Two `.button`s, one above the other, the "once" answer first. Both `raised` with `text`, both the same size and weight, **both with `faceid`** before the label. Neither is amber, neither is red |
| Question with choices | Each choice, then "Answer in words" | Each a `.choice`: `raised`, `r-box`, at least `control` high, the label at the leading edge, whole, wrapping. "Answer in words" is `.choice.in-words`: an `edge` outline, muted. Tapped, it's a text field with the send button (`.writing`), and the dock goes until you're done. From 3,500 characters on the count stands under it, in Footnote, `bad` past 4,000. It takes a tap in all of its outline |
| Question without choices | The field at once | `.choice.writing` |
| A finished card | "Not yet", then done on the Mac | "Not yet" is a `.button` without a symbol: it signs nothing, opens the card and puts the cursor in its prompt. Under it stands what that does (`.under-answers`): "Say what's missing, and reviewer works on." Then `.on-mac`: "Say it's done on your Mac", "That brings its changes into your files." What a yes does stands in the facts before it. The second line of `.on-mac` is there only when a yes does change your files. When its work didn't come in twice in a row, the first is "Answer this on your Mac". With nowhere to bring it there's no `.on-mac`, but "It takes no yes until there's a place to bring it." under the answer |
| Mention | "Seen" and "Dismiss it", then a row that opens the chat | Two `.button`s without a symbol, and a `.row` with `caret-right` |
| Answered on the Mac | None | `.on-mac`: `laptop`, "Answer this on your Mac" in semibold, the reason in muted |
| Already answered | None | `.answered`: `check` and how it stands, muted: "Allowed once on your Mac at 10:45." |
| Not sent whole, or with a part the app can't show | None | `.on-mac`, with the spec's sentence in semibold: "12 more changed lines aren't shown here." and "Your Mac shows the whole change." under it |

- **Why both signed answers carry the Face ID symbol:** both are signed, so both ask for it. An
  answer that needs Face ID must never look like one that doesn't, and a "Deny" without the
  symbol would.
- **Why they're stacked and not side by side:** each label stays whole at every text size ("Go
  on with 150 more tool calls"), and neither is nearer the thumb by being on one side.
- **Nothing is pinned.** The answers come after everything they cover, so they can't be reached
  without passing it.
- **Off** (`.off`): both at 40%, with the reason under them: "Connect to answer". After a
  change, they're off for 2 seconds under "This ask changed. Read it again."
- **Going:** after a tap neither takes another. The tapped one stays at full strength and shows the
  system's progress view in place of its symbol, or before its label where it has none; the other is at
  40%. VoiceOver reads "Seen, sending".
- **Failed:** both are on again, and under them stands a refusal (`.refused`): the Mac's words, or "Your
  answer didn't reach your Mac. Answer again." It goes with the next tap. With the Mac away "Connect to
  answer." stands there instead: never two lines.
- **While Face ID asks** the ask stays in sight under its dialog: the cover doesn't come for it.
- **A hidden character** in a command (`.hidden-mark`) is drawn as the spec's mark (`␊`, `␉`) in
  `bad`, so it can't pass for a space. A new line starts after `␊`.
- **A command's words** are each a `.w`: a line wraps between words only, and a word longer than
  a line breaks at the line's end.
- **A change** shows each line's number in muted before its "+" or "−", and a gap as "⋯ 6
  unchanged lines" in muted.
- **Kinds without a mockup use these parts as they are:** a comment a bot wants to write is the
  comment in the box as `.bot-words` (as in `ask-card`, without title and labels); a move or an
  edit of a card is the Mac's sentence as head and what changes in the box; every ask answered
  on the Mac (a proposal, a skill's change, a connection's tools, a brief, a term, a decision) is
  `ask-on-mac`: head, box, the Mac's line on why it matters, `.on-mac`.
- **The facts say "your Mac"**, not "this Mac": on a phone "this" is the phone. `as` reads "you,
  on your Mac".

### Buttons (`.button`)

Built on `Button` with the system's capsule shape, at least `control` high, Headline.

| Kind | Class | Look | Where |
|---|---|---|---|
| Standard | `.button` | `raised`, `text` | An ask's answers. "Open Settings". "Unlock" |
| Accent | `.button.main` | `accent-fill`, `on-accent` | **Only** the one forward button of a first-run screen: "Scan the code", "Pair", "Turn on notifications", "Pair again" (after the wrong Mac) |
| Plain | `.button.plain` | No fill, regular weight | The way out beside an accent button: "Paste the code", "Not now", "Cancel" |
| Destructive | `.button.destructive` | No fill, `bad` | "Forget this Mac" |

One accent button on a screen at most, and never in an ask.

### The bots, and a bot's page

- **The Bots tab:** its name, the factory's Chat [row](#row-row), then the whole team (`.faces`), the lead
  first and the rest in the factory's own order. No labels and no groups: a bot without work says what
  it's for in the same place.
- **A bot's page is no chat.** Its head (`.page-head.who-is`) is the face, 64 wide, and beside
  it the bot's name in Title 2 over what it's for in Subheadline, muted. Under it is what it works on, by
  project: a section label for each, the one with work going on first, and in it what goes on before what
  waits, and that before what's done. What can go on, comes in or doesn't start is among what goes on;
  a card that can't start is among what waits. A row has no lead, as the whole page is that bot's: the card, how
  it stands and since when, and at work or after a failure how the bot's last words begin
  (`.row-sub.two`), two lines. Five done cards, then "Show all 12".
- **What isn't there:** what the bot may do, its instructions, its tokens and its old messages. Nothing on
  the way from the Mac has the first two and the tokens for each bot yet.

### Behind the factory's name

The factory's name in the bar of a tab's first screen opens the system's `Menu`, in three sections:

1. **Activity**, with "2 need a look" as its subtitle when something failed, **Used**, and **Knowledge**. Each pushes a page on the tab you're on. Knowledge is shared by all projects and never a fourth tab.
2. **The factories,** the chosen one with the check, each with "3 wait for you" or why it isn't loaded.
3. **Settings,** a sheet.

A limit that's nearly used isn't said in the menu: the Mac reads the limits only when somebody looks.

**Activity** is rows under section labels ("Needs a look", "Now", "Next", "Done lately"). Its last
group, Routines and Runs, has no label: it stands `space-3xl` under the rest (`.group`), without leads.

**Settings, "This phone"** stands over Models: a no-lead row, "Face ID to open Forge", with the system's
switch, tinted `muted` when it's on: its knob is white, and on the accent's white it couldn't be seen. Without a passcode the switch is off and disabled, and the row's second line, which wraps, says
"Set a passcode on this phone to use this."

Settings contains a Models row under the selected factory’s name. It pushes a factory-wide draft editor within the same sheet. Provider and Model are separate native menus with two-line row triggers. Values wrap whole. Restore defaults edits the draft only. The exact command precedes the standard Save button and plain Cancel button. No change is sent until Save. Unknown support and an unreachable Mac disable writes with a reason; neither is shown as defaults. A failed save preserves the draft and requires a read-only reload before another Save.

### Used

What's used, in two parts, all rows without leads. Nothing here is tapped, and nothing is a meter: a
number is read faster and can be read aloud.

- **Your Claude limits:** a row for each limit the Mac names, in its order and by its name: "session",
  "week", "week, Fable". Under the name when it resets, at the trailing edge the percent (`.value`, Body,
  `text`). Never the account, its address or its plan.
- **From 90%** the second line begins with `warning` and "nearly used", at 100% with "reached",
  and then in Subheadline, under the rows, what Forge does: "Run #152 goes on by itself once the limit
  resets." The percent keeps its color. Several runs: "2 runs go on by themselves once the limit
  resets." With the Mac's setting off: "Forge asks you about run #152 once the limit resets.", or "about
  2 runs". It needs a limit at 100% whose reset hasn't passed and a run that waits for it. While the app
  doesn't know the setting, it says nothing.
- **Can't be read:** a [failure](#empty-line-empty-failure-failure-skeleton-skeleton) with the Mac's reason,
  in the rows' place, or under them when there are older numbers. Older numbers have their time in the
  label: "Your Claude limits · as of 10:02". So have numbers over ten minutes old, and any once the last
  try to read them failed or the Mac is away. From another day: "as of yesterday 23:50". There's no "Try
  again": pulling down reads them again.
- **The Mac away:** the reach line, and the last numbers with their time. A limit whose reset has gone by
  since has no percent, as nobody knows it: "its reset has passed".
- **Under them,** in Footnote, muted: "All your use of Claude counts, also outside Forge."
- **No limits named:** "Claude gives no limits now." as an empty line under the label, without the
  footnote. **A Mac that doesn't let the phone ask:** the whole part is left out.
- **Used in this factory:** a row for each day with its tokens, today first with its limit ("412k of 2M
  tokens"). Then two facts: `needed you` and `went wrong`. If the newest day isn't today's any more, it has
  its weekday's name and only its tokens, and the facts are left out.
- **The facts:** `needed you` is "not today", "once today, answered in 4 min" or "3 times today, answered in
  4 min on average", and without an answer yet only how often. `went wrong` is "no run failed today", "1 run
  failed today" or "2 runs failed today".
- **Its days can't be read:** the failure stands under its own label with "Try again", and the days already
  shown stay under it. If the limits fail with the same words, one failure stands at the top of the page, and
  its "Try again" reads both.

### Page head (`.page-head`), facts, groups

A bot and a run start with a head in the content, not in the bar. A run's is its bot's face at 3 points a
pixel and its title in Title 2, then one muted line in Subheadline. Under it, `.block`s `space-l` apart:
`.facts`, then lists under section labels.

### First run (`.alone`)

One thing per screen, centered in the upper half, with the buttons at the foot (`.foot`): the
app's mark, one Title 1 line on the welcome screen (Title 2 on the others), one muted Body
sentence. The six digits are Large Title monospaced in two groups of three. The camera's finder
is a square with `r-picture` corners. A failure stands above the buttons as a `.failure`.

- **Scanning is one full-screen cover** from Welcome and every "Pair again", closed with `xmark`. "Paste the
  code instead" opens the paste sheet over it, and scanning pauses meanwhile. A code that's taken closes both.
- **A code that's wrong** is said in place of the sentence under the finder, as a refusal
  (`.under-answers.refused`), until it has been out of view for 1 s: after 2 s, or at once for a newer Forge's.
- **Without a camera** the finder is black without its corner marks. Refused: the sentence and "Open
  Settings". Doesn't start: the app tries for 3 s with the marks still there, then "Forge can't use the camera."
  and "Try again", a standard button. Restricted, or a phone that can't scan: that sentence alone.
- **Connecting and the digits are one screen.** The sheet closes on Pair. "Connecting to your Mac" stands
  over the system's `ProgressView`, and the digits take their place with a cross fade. Cancel doesn't move.
  The phone stays awake until the pairing ends.
- **A failure stands on the screen the pairing began from,** over its buttons, until the next try. Begun
  over the factory, it stands on the scanner, which opens again. The code just tried isn't taken again
  until it has been out of view for 1 s. When Face ID
  is off for Forge, "Open Settings" is a standard button between the failure and the accent one.
- **The field for the code** (`.paste-field`) is Footnote monospaced in `text`, with the hint `FORGE1:…` in
  `muted`. It grows to six lines, then scrolls.
  A line that wraps ends with nothing added, no hyphen, and the cursor is `text`.
  What's wrong with a text stands under it as a refusal (`.under-answers.refused`), and Pair is off.
- **Apple's Paste button** is a capsule in `raised`, `control` high. Its label and symbol are Apple's.
- **At the start** the launch screen has the app's mark in the middle of the canvas, and it stays there until the pairing is read.
- **An update comes before pairing.** On `update` "Pair again" is a standard button, as it fails until then.

### App lock (`.lock`) and notifications

The lock is the canvas with the app's mark, centered, and at the foot one standard button, "Unlock", with
`faceid`. It shows nothing of the factory. The button is there as long as the app is locked, also while
Face ID asks and after it was refused or cancelled, with no line of its own. **The cover** is the same
without the button: it stands over everything, sheets too, whenever the app isn't active and isn't
locked. The mark doesn't move between the two.

A notification is the system's, with the app's icon and one of two sentences: "A bot needs you", "A bot answered you".

## The Mac app

It has the iPhone app's colors, type, faces, chat and asks, and this of its own. Its measures are `enum Desk`
in `Tokens.swift`.

**Writing from Files.** Above the loaded file’s prompt, in muted Subheadline, “With export.md · Version 3”, with × at the trailing edge (“Remove file” for VoiceOver). Keep the recipient preview. Only the file’s number goes with the message. × leaves it out of this message alone. No selected lines or context from Knowledge.

**The page.** One head, 34 high, with the page's name at the left, the way back before it, and what the page can
switch between in its middle ("Chat, Board, Files"). That Forge isn't reached is said there, once, and nowhere on
the page, with "Start Forge" at the right where it only isn't running. Under it stands one column, at most 720 wide, in the middle. A page that's a list with what's chosen in it
(what waits, knowledge, files) has the list at the left, 280 wide, and what you read right beside it. Results are as
wide as 1,200, a board as wide as the window. What a page is about stands at its top in `title1` with one line
under it, and a bot's face before it where it's a bot's.

**Rows, not boxes.** What belongs together stands under a label in `headline` (in a narrow list, a small gray one), as
rows whose words all begin at the page's edge. A line, one of the screen's pixels, is drawn only between two rows
that have controls. Only an ask, a card on a board and your own words have a ground. A list shows its first few and
then "Show 10 more".

**A bot's face** is 32 wide in a row and 16 in a line of words, so its pixels are whole points and it's as large on
every screen. In a row it has `space-s` to the ground's edge all round and `space-m` to the words: the sidebar, what
waits and activity have the same column for it (`lead`), with a symbol's tile in its middle. In settings, where the
page is about something else, a small one stands on a symbol's tile.

**Under the pointer** a row gets a ground that hangs out 8 at each side, so nothing moves: the text's color at 0.1,
and at 0.18 while it's pressed or chosen. A chosen row in the sidebar has its symbol in the accent. What has a ground
of its own gets the same veil in the color of its words. Grounds never touch: a row that touches the next is no
taller than itself. All of it takes 0.12 s. `FORGE_OVER=1` draws a page as if the pointer were over everything.

**Buttons.** At most one in the accent (`AnswerStyle(isFirst:)`), the others gray, and what's rarely needed only its
words, which end where the controls over and under them do. A menu shows what's chosen and two small arrows. A switch is the app's own, with the accent's track while it's
on, so that it's told from one that's off at a glance. Fields stand on the prompt's glass.

**Sheets** are 560 wide with their name at the top and what ends them at the bottom right. A window with no factory
yet asks one thing in a column of 420, in `title2`.

**The sidebar** is the Mac's own material, made darker, with the blue shade from its top to its foot. Its symbols,
letters and faces stand in one column. At the right is one word on how things stand, its color in the mark before it and not
in the word. It fades out where it scrolls.

**Motion** is `Desk.quick` for the pointer and `Motion.fade` for what comes and goes. With Reduce Motion nothing
moves from its place: only colors and fades stay, and faces stand still.

**Words.** They're "bots". A failure is said where the page would be, with "Try again". An empty page says what will
stand there. A time under a day's name is only the time.

**Deleting** is asked in the system's dialog: "Delete shop?", what goes in numbers, what stays. Cancel is the
default. If it can't be, the title is "Can't delete shop", the words say why and what to do in this window, never a
`forge` command, and the button is "Close". When no answer came to your yes, the title is "Not known yet", the words
say that it may be deleted or not, and the button is "Close" too. ⌘⌫ is for the open project, and does nothing while a
card is open over it or beside its board.

## Motion

The system's motion, and little of ours. Nothing moves to draw the eye.

| What | How |
|---|---|
| Push, pop, sheet, menu, keyboard | The system's, untouched |
| A change of tab | At once: the page and the capsule change with no move |
| The keyboard rising and going | The prompt moves with it, in its own time and curve, and so does its height where it rests at two lines. The tabs fade out as it rises and in as it goes |
| The line over the prompt | Fade, 0.2 s. The prompt doesn't move for it |
| A reply being written | Text appears as it comes. The view stays at the bottom unless you've scrolled up. No typing dots |
| A bot's face | Blinks, looks aside, twitches an ear, and opens its mouth while its bot works: 0.15 to 0.9 s each, seconds apart, with no fade ([Faces](#faces)). Still with Reduce Motion |
| The tiles of "working" | One after the other slides on, 0.12 s, then all rest for 0.28 s ([Marks](#marks)). Still with Reduce Motion |
| A fold opening | The system's default spring (`.snappy`), height only |
| A row arriving or leaving a list | Fade and move, 0.2 s. An answered ask leaving Waiting: the same |
| The count on the Waiting tab | Changes at once, with no move |
| An ask's content changing | Cross fade, 0.2 s, then the answers off for 2 s |
| A skeleton to its list | Cross fade, 0.2 s |
| The reach line arriving or leaving | Fade, 0.2 s; the content moves down with it |
| The cover and the lock | Come at once, with no fade. Go with a fade, 0.2 s |
| Progress | The system's `ProgressView`. No bar that fills by itself |
| Previous-message capsule | Fade, 0.2 s, no lane collapse while browsing. A jump places the message at its measured top at once, with no travel animation, whether or not Reduce Motion is on |

**Reduce Motion:** every move of ours becomes a fade of the same length, the fold opens without a spring, and
faces and tiles stand still. **Nothing pulses, shimmers, bounces or loops** but the system's progress view and the tiles.

## Haptics

With SwiftUI's `sensoryFeedback`. Few, so each means something.

| When | Feedback |
|---|---|
| An answer was accepted by the Mac | `.success` |
| An answer or a message was refused | `.error` |
| A message left the phone | `.impact(weight: .light)` |
| A run was stopped | `.impact(weight: .medium)` |
| A choice or a tab is tapped | The system's own, nothing added |

Previous message and To newest add no haptic; they are scrolling.

No haptic when something arrives, and none on scrolling.

## Words

The spec has every sentence. These rules are how a new one is written.

- **Words anyone understands.** Whoever holds the phone may never have written code. Where Forge
  speaks, it says what a bot does and what came of it, never how: "is working", "is finished",
  "got stuck", "needs you". No "run", "step", "session", "token", "script", "tool call", "exit
  code" or "#145" for a run. A card's number is said only where two cards could be confused, and
  always after its title.
- **A bot's own words stay its own,** whatever they say.
- **An ask's page is exact, not simple.** Its head, its facts and what it covers are the Mac's
  words, letter for letter, so that "qa wants to run a command" reads the same on both, and what
  a machine reads is shown as the machine reads it.
- **Say what it is, then what you can do.** "Your Mac isn't connected. It may be asleep or off,
  or Forge isn't running."
- **What failed is one sentence and a way on:** "developer got stuck: the payment sandbox answered
  503." Then "Try again", or the prompt.
- **A button says what it does:** "Allow once", "Scan the code", "Send again", "Stop". Never "OK",
  "Yes", "Continue" or "Submit".
- **A time is as short as it stays true:** "2 min", "10:42", "yesterday", "12 June".
- **"You" is the person. A bot is "it".** Forge never says "I" or "we".
- **Contractions, no exclamation mark, no "please", no "sorry", no "oops".**
- **A name isn't dressed:** `developer`, not "Developer Bot"; `lead`, and no name of its own for it;
  `checkout`, not "the checkout project".

| Before | Now |
|---|---|
| `working · 5 min`, with "Stop" and "Stop developer's run?" | "developer is working · 5 min", with "Stop" and "Stop developer?" |
| `#84 Retry a failed payment · failed` | "Got stuck on Retry a failed payment" |
| `asks you` | "needs you" on a row; "needs your answer on …" in a sentence |
| `read 14 files, edited 3, ran 2 commands` | Not said |
| "412k of 2M tokens" | "A fifth of today's allowance", and a bar |
| "1 run failed today" | "1 thing went wrong today" |
| Runs, Routines | Not on the phone |

## States every screen has

Draw and build each for every screen. A screen isn't done without them.

| State | What shows |
|---|---|
| First load | The bar, the page's name and the dock at once. Nothing else for 400 ms, then three skeleton rows |
| Empty | One muted sentence under the page's name that says what would be here and how it comes about |
| Long | Text over 12,000 characters or a block over 40 lines ends in "Show all 48,210 characters" or "Show all 212 lines". A list over its limit ends in "Show all 37". An ask shows everything |
| Failed | The Mac's words where the thing would be, with "Try again" when that can help. What was already shown stays |
| Mac away | The reach line. Content as it stood, counters that would go stale removed, answers and Stop off with "Connect to answer", the prompt on |
| Not known | A state or a kind the app doesn't know is its word in muted with no mark. An ask it doesn't know says so and sends you to the Mac |
| Gone | One muted sentence: "Card #62 isn't there any more." The prompt stays and writes to the factory's chat. |

## Accessibility

- **Dynamic Type:** every text is a text style. How large text looks isn't worked on or tested
  (Onur, 2026-12-30); what it does today stays. At the accessibility sizes a row's tail goes
  under its text, facts become one column, a command's words may break, buttons and the prompt
  grow with their words, and nothing is cut to one line. Fixed: a picture's thumbnail, the top bar
  and the tabs, which show a large label on a long press.
- **VoiceOver:** a row is one element: its name, its state's word, what a tap does ("qa, card 85, Check
  the file in Excel, needs you, button"). A page's name and a section label are headings, so the
  rotor goes from group to group; on Waiting each ask's head is one too, so it goes from ask to ask. The
  tabs read as a tab bar: "Waiting, 3", "Bots, new messages". The factory's button reads "Factory acme,
  asks wait in another factory. Its activity, what was used, knowledge, factories and settings, button". "Sending
  starts developer" is read when it changes, not at every letter, and so is the line after
  sending. The reach line is read when it comes. Skeletons are hidden. A face is hidden; the name
  says who. A status reads its word once, not its mark. An ask reads in its order: head, warning,
  box, facts, answers; a command is read as it's written, with the marks for hidden characters; a
  signed answer reads "Allow once, asks for Face ID". After an answer VoiceOver goes to the next ask's
  head. A limit reads "session, 93 percent, nearly used, resets 14:05". A picture reads who sent it and when.
- **Contrast:** the table under [Color](#color). No text is set at less than 4.5 to 1 but a
  control that's off.
- **Color is never alone:** a state has a mark and a word, or for "working" on the Mac a mark that no other state has, a change has "+" and "−", a link is
  underlined, a refusal has `crack` and words.
- **Tap areas:** at least 44 by 44, with at least 8 between two. Where a mark is smaller (the
  prompt's discs, a picture's remove button) the area around it is still 44. The prompt's two
  buttons have the text between them.
- **Reduce Motion, Reduce Transparency:** fades for moves; the system swaps its glass and its
  blur at a scroll's edge for a solid ground, and the Mac app's fades are solid.
- **One hand:** what you tap most (the prompt, send, the tabs, an answer) is in the lower half
  where the content allows. An ask's answers follow its content, which comes first for safety.

**At the accessibility sizes** what stood side by side stacks: a row's tail and a time go
under its text, the facts' names go over their values, "Stop" goes under the status, `space-m`
below it, at the leading edge. A first-run
screen drops its mark and scrolls, with its buttons after the words and no longer pinned. A
command breaks inside a word when a word is longer than the line; nothing is cut but your own
draft while the prompt rests.

A card's text begins, on its first piece only, with who wrote it, as one element: "What the card asks for, written by you", "What the card asks for, written by lead. A run that read content from outside wrote on this card", "What the card asks for, written by someone". Then its paragraphs are read as they're written. That element is a heading of level 1, so the rotor goes from the card to its text. A heading in a text, a table's head too, is level 2, whatever it says. The line under the text is hidden.

After Previous message finds and lays out its target, VoiceOver focuses that message's start, announces You and its time (on a card's text of yours: what the card asks for, written by you), and reads onward from its actual contents. No repeated top-of-chat reading and no focus stolen for every streamed delta. Looking, no earlier message, bounded-search result and failure are announced once when they change. Task markers are read as their completed/not-completed state, not as an interactive checkbox. Table headers stay associated with cells, and a horizontally scrollable table remains readable in logical row order. A link reads its complete destination and says that opening asks first.

## Do's and don'ts

**Do**

- Use a role's name, a text style and a space from this file. Add one here before using a new
  one.
- Put the thing that needs the person first on the screen.
- Keep one left edge, and the same row in every list.
- Put a state's color in its mark, and leave its word grey or near white.
- Check what stands just over the dock and just under the bar.
- Show an ask whole, in its order, in the Mac's words.
- Draw every state before calling a screen done.
- Take the system's control when there is one.

**Don't**

- Don't use the accent for anything but the mark and the count of what waits for you and what you send, and
  never for a word.
- Don't make one answer of an ask bigger, brighter, nearer or earlier than it has to be, and
  never give it the accent or a swipe.
- Don't put a bot's words outside the box of an ask, or Forge's inside it.
- Don't repeat on a screen what it already says: a count over a list, a label that says the page's
  name, a label before a value that explains itself.
- Don't box rows into cards, draw a line under a row or a border around a group, or put a color
  stripe at a side. An ask on Waiting has a panel as you answer in it; a row never has one.
- Don't use a gradient, a glow or a shadow, nor glass but the system's. On a phone, don't cover
  what scrolls with a fade or the canvas: at an edge it has the system's soft blur and nothing else.
- Don't use the system's large title, a centered paragraph outside first run, or all capitals.
- Don't put a word or a fourth symbol in the tabs. The count is Waiting's, the one dot is Bots'.
- Don't show an error in an alert, or progress that isn't real.
- Don't cut a command, a path, a question or a choice, at any text size.
- Don't write a size, a color value or a safe-area number in code.

## Not settled

| What | Stands now | Who decides |
|---|---|---|
| The app's icon | A P that is a bot, in whole pixels; the green pixel is its cursor. Light, dark and tinted, the same for both apps: `App/AppIcon.icon`, made for Icon Composer. Onur chose it on 2026-12-31 from four | Onur |
| Increase Contrast | Not designed | The designer, on its own card |
| The safe area's numbers, a sheet's corner radius, the keyboard's height | Mockup guesses. The system's own in the app | Nobody: never copied |
| Six more hues (`bot-indigo` to `bot-lilac`) | Built as in this file | Onur, from the pictures of card #214 |
| Whether a phone may say a card is done | "Say it's done on your Mac" | Onur: it needs ADR 42 and the specs changed |

## The screens

Every mockup, what the eye lands on first, and what must not go wrong. Files are in
[docs/design/ios/](../../docs/design/ios/README.md).

| File | The eye lands on | Must not go wrong |
|---|---|---|
| `welcome`, `welcome-failed` | The one sentence, then "Scan the code" | One accent button. A failure stands above the buttons in the Mac's words, never in an alert |
| `pair-scan`, `pair-camera-off`, `pair-camera-missing` | The finder | Without the camera, the way on ("Paste the code instead") is still there |
| `pair-paste` | The field | The code is monospaced and whole. "Pair" is the accent button, "Paste" the standard one |
| `pair-confirm` | The six digits | Large, monospaced, in two groups. The app has no button that confirms: the Mac does |
| `pair-wrong-mac` | "This isn't the Mac that showed the code" | Says that nothing was sent |
| `welcome-face-id-off` | The one sentence, then the failure | One accent button. Face ID off says where to turn it on |
| `pair-connecting` | "Connecting to your Mac" | Cancel is there from the start |
| `pair-paste-empty`, `pair-paste-wrong` | The field | Pair is off, and a wrong text says so under the field |
| `keys-closed`, `pairing-unreadable` | The sentence | Never Welcome, as the phone may be paired. Nothing is deleted |
| `notifications-ask` | The question | Says exactly what a notification holds. "Not now" is as easy to reach as the accent button |
| `locked` | "Unlock" | Nothing of the factory shows |
| `lock-screen` | The two notifications | Neither names a bot or quotes anything |
| `waiting`, `waiting-end` | The first ask | Every ask is Forge's, whole and exact, with its bot's words in the box only. The signed answers are alike and have Face ID's symbol; a question's choices and "Not yet" don't |
| `waiting-long` | The command, from its first word | Whole at every text size, by scrolling the page. The answers come after all of it |
| `waiting-mac-only` | "Answer this on your Mac" | Shown as fully as the others, with no answers, and the reason. It has the field and no face: no bot asks it |
| `waiting-writing` | Your words, and the ask over them | The line over the prompt says whom sending starts and on which card. The answers are off |
| `waiting-mac-away` | The reach line | The answers are off, "Connect to answer." under them. The prompt is on |
| `waiting-loading`, `waiting-failed`, `waiting-empty` | The skeleton, the failure, the one sentence | It's the first screen anyone sees: the bar and the dock are there at once. What was shown stays. No count on the tab at zero |
| `projects` | The project that needs you | State is a mark and a word. One left edge |
| `projects-new` | The dot on the Bots tab | It says something new in the factory's chat, not that something waits |
| `projects-writing` | Your words in the prompt | The line over it says who sending starts. The tabs are gone |
| `projects-quiet` | The names | Each says when something last happened and what it's about |
| `projects-mac-away` | The reach line | Nothing says "connected". The prompt is on |
| `projects-loading`, `projects-failed` | The skeleton, the failure | The bar, the page's name and the dock are there. What's known stays under a failure |
| `factories` | Activity, then the chosen factory | A factory that isn't loaded says why under its name, and can still be chosen. Settings is last. The tray on the name is grey |
| `factory-chat`, `factory-chat-empty`, `factory-chat-loading`, `factory-chat-failed` | The newest words, the sentence, the skeleton, the failure | It's the factory's, so its name is in the bar and every reply says who wrote it. One that fits starts at the top |
| `chat` | The newest words | Yours in a bubble, the bot's without. Stop is at the trailing edge |
| `chat-held` | "Not sent yet" under your message | The factory's chat with the Mac away. A held message says it isn't sent. What a stopped run had written stays, and who stopped it is said |
| `chat-ask` | The ask's notice | `card-asks` with the fold open. The step that failed has its mark. The notice opens the ask: no answer is given from the chat |
| `chat-long` | The text, then "Show all 212 lines" | Nothing scrolls sideways but a table wider than the screen. The count is said |
| `chat-failed` | The refusal under your message | The Mac's words, then "Send again" and "Delete" |
| `project`, `project-long`, `project-end` | The Chat row, then the bright fields | One list. A card's number is muted, its title isn't and wraps whole. What goes on is before the backlog. Backlog and Done show five and say how many there are. An empty column isn't there. "About" is last |
| `project-empty`, `project-loading`, `project-failed`, `project-mac-away` | The sentence, the skeleton, the failure, the reach line | The Chat row is there, and the prompt is on |
| `project-sent` | The line over the prompt | It says who is on it and where the answer comes. You're still where you were |
| `project-chat`, `project-lines`, `project-chat-empty` | The newest line | Forge's lines are muted with a mark. A bot's words under one are how its message begins |
| `project-about` | The instructions, whole | Says that every bot follows them here, and who changes them |
| `project-writing` | Your words and the pictures over them | The line over the prompt says which bot sending starts, and on which card |
| `project-pictures` | The pictures | "from outside" stands under a picture that is. A picture not kept says so |
| `project-mention` | The bots that can be named | Each chip is 44 high |
| `project-files` | Project-only files, newest first, with author and time | See the component rules above. |
| `project-files-empty`, `project-files-loading`, `project-files-failed`, `project-files-mac-away` | No files, first load, a failed refresh, the Mac away | See the component rules above. |
| `project-files-many`, `project-files-many-end` | Many files in months, top and end | See the component rules above. |
| `project-files-gone`, `project-files-unknown` | An expired image still has its source; an unknown kind | See the component rules above. |
| `project-file` | A maintained Markdown file, whole, with source action | See the component rules above. |
| `project-file-outside` | A marked maintained text, in the Mac's words | See the component rules above. |
| `project-file-empty`, `project-file-long` | Empty text; the existing long-text limit and way on | See the component rules above. |
| `project-file-loading`, `project-file-failed`, `project-file-mac-away` | Reader first load, failed read, kept text with Mac away | See the component rules above. |
| `project-file-removed`, `project-file-unknown` | Removed maintained text; a type the phone cannot show | See the component rules above. |
| `project-file-picture`, `project-file-picture-outside` | Whole picture, attribution and source; from outside | See the component rules above. |
| `project-file-picture-gone`, `project-file-picture-loading`, `project-file-picture-failed`, `project-file-picture-mac-away` | No pixels kept, whole picture loading, read failure, kept picture with Mac away | See the component rules above. |
| `project-file-source`, `project-file-source-chat`, `project-file-source-gone` | Exact source message on a card, in project chat, or no longer there | See the component rules above. |
| `project-files-writing`, `project-files-sent` | Writing from Files and where the answer comes | See the component rules above. |
| `project-routines`, `project-routines-empty`, `project-routines-loading`, `project-routines-failed`, `project-routines-mac-away` | Project membership, empty, load, failure, reach | See the component rules above. |
| `project-used`, `project-used-empty`, `project-used-loading`, `project-used-failed`, `project-used-mac-away` | Project tokens/runs, zero, load, failure, kept numbers | See the component rules above. |
| `knowledge`, `knowledge-pinned` | Shared documents in their groups; pinned only once | See the component rules above. |
| `knowledge-empty`, `knowledge-loading`, `knowledge-failed`, `knowledge-mac-away` | Empty, load, failed refresh, the Mac away | See the component rules above. |
| `knowledge-document`, `knowledge-document-gone` | Shared Markdown read faithfully; missing document | See the component rules above. |
| `picture`, `picture-outside` | The picture, whole | The line under it says a bot made it, and that Forge never asks anything inside one |
| `ask-question`, `ask-question-words` | The question in its box | Every choice whole. The warning about content from outside stands above the choices |
| `ask-command`, `ask-command-light` | The command | Whole, wrapped at spaces. Both answers alike, both with Face ID's symbol, neither in the accent |
| `ask-command-long` | The command, all of it | Nothing folded or cut. A hidden character is marked. The answers come after it |
| `ask-command-away` | The reach line | Answers off, "Connect to answer" under them |
| `ask-command-refused` | The Mac's refusal under the answers | The Mac's words. The answers are on again |
| `ask-command-mac-only` | "Answer this on your Mac" | No answers at all, and the reason |
| `ask-answered` | How it stands | No answers. Who answered, where and when |
| `ask-file`, `ask-file-more` | The path, then the change | "+" and "−" beside the colors. A change not shown whole has no answers and says where the whole is |
| `ask-card`, `ask-tool` | What the bot would write or send, in the box | The title, the text and the arguments are whole. The facts say as whom and where |
| `ask-budget` | The head | No box: nothing here is a bot's. Each answer's label says what it does |
| `ask-run-start` | The asking bot's words in the box | The facts say whose words the started bot reads them as |
| `ask-gate` | The head, with its names in the monospaced face | "Stopped there, it waits for you…" stands under the answers |
| `ask-done` | "reviewer finished #80. Is it done?" | What a yes does stands before it. Done is said on the Mac; "Not yet" opens the card |
| `ask-mention` | What the bot wrote | "Seen" and "Dismiss it" have no Face ID symbol. The row under them opens the chat |
| `ask-on-mac` | The change | Shown as fully as a signed ask, with no answers |
| `ask-unknown` | "Something new waits for you" | Never a guess at what it is, never an answer |
| `card`, `card-waiting`, `card-loading`, `card-gone` | The newest words, or what the card asks for while no run has started | The title and its facts stay under the bar. A note that starts nobody says so |
| `card-text-yours`, `card-text-outside`, `card-text-someone` | The title, then what the card asks for | It can't be taken for a comment, and a bot's never for yours. The warning is whole. The line is there only with something under it |
| `card-text-long` | The newest words | The page opens at its newest line, however long the text is. Who wrote it is over its first piece alone |
| `card-can-go-on`, `run-can-go-on` | The field beside "can go on" | The line under it says where: the phone has no answer for it. No button |
| `card-asks`, `card-finished` | The ask's notice | It opens the ask: no answer is given from the chat |
| `card-not-done`, `card-failed`, `card-mac-away` | Your words, the failure, the reach line | Says what sending starts. A failure's words are the Mac's |
| `bots`, `bots-new`, `bots-states` | The faces, then the bright fields | The whole team, the lead first. The state after the card is never cut; the title is. The Chat row is the factory's chat and not a bot |
| `bots-loading`, `bots-failed`, `bots-mac-away` | The skeleton, the failure, the reach line | What's known stays. The prompt is on |
| `bot`, `bot-end`, `bot-empty` | The face and name, then what it works on | It's no chat. What goes on is before what waits, and that before what's done |
| `bot-writing`, `bot-sent` | Your words, then the line over the prompt | It says that this bot starts and that the answer comes in the factory's chat. You're still on its page |
| `activity`, `activity-end`, `activity-empty` | "Needs a look", when there is one | What failed is first. No charts and no numbers: those are under Used |
| `used`, `used-near`, `used-reached` | The limits and their percent | Never the account. A limit nearly used or reached says so in words after its mark. Nothing is a meter |
| `used-unread`, `used-old`, `used-loading`, `used-mac-away` | The failure, the time of the numbers | Older numbers never pass for new ones: their time is in the label |
| `routines`, `routine` | The names | "off after failing" has `crack` in `bad-soft`. No switch: a phone doesn't turn one on |
| `runs`, `run`, `run-failed` | The state | Stop only while it runs. A failure's words are the Mac's |
| `settings`, `settings-forget` | This Mac's name | Nothing says "connected". "Forget this Mac" is last, red, and asks first |
| `update` | "Update Forge on your Mac" or "Update Forge on this phone" | Says which side is older. Nothing kept shows behind it |
| chat-previous, chat-previous-landed, factory-chat-previous, card-previous, chat-previous-looking, chat-previous-failed, chat-previous-more, chat-previous-none, chat-previous-away, chat-previous-down, chat-previous-newest, chat-previous-writing | The message being read | Previous message never covers words, a fold, an ask or To newest; landing preserves draft and live-follow state |
| chat-markdown-mine, chat-markdown-mine-end, chat-markdown-bot, chat-markdown-bot-end, chat-markdown-quote-table, chat-markdown-link | Whose words they are | Your full-width bubble remains yours; nested code/quotes/tables retain structure; every address asks first and no remote image loads |
| `not-let-in`, `not-your-mac` | The sentence | Says what happened, and `not-your-mac` also that nothing was sent. Three ways on: try, pair again, forget |
