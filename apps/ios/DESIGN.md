# Design: Pixelbots for iPhone

How the iPhone app looks, exact enough to build from. It's the designer's file
(`app-designer`), and it's kept true: when a screen changes, this file changes in the same commit.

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

## The idea

**One chat with the lead, the projects, and the people doing the work.** A person can ask,
answer and see what changed without knowing how a bot works.

[The simpler apps](../../docs/design/simple/README.md) and its `iphone-*.png` are the drawings
Onur chose on 2026-12-31. Use three tabs even where an earlier drawing shows four. The phone
has no Files part. The pictures of the built app in dark and light are what we check.

1. The lead's chat is home and the one place to write. What waits takes the prompt's place.
2. The work has one row and one page, wherever you came from.
3. A bot's face says who; the words say what. Never a number in place of the work's name.
4. The ground is the canvas. Rows have no ground or dividing line. The accent belongs to
   what waits and what you're about to send, never to the answer of an ask.
5. The system gives the navigation stack, Back, swipe back, sheets, menus, keyboard, glass
   and text styles. The tabs and prompt are ours.
6. An approval is exact. No drawing is permission to leave out a fact, a warning, a hidden
   character or any part of what the person approves.

## The places

| Place | What it answers | Opens |
|---|---|---|
| Chat | What needs me? What did the bots say or finish? | A question, a project, a bot, a piece of work, a picture |
| Projects | Where does each project stand? | A project or the quiet projects |
| A project | What's going on, done and next? | A bot, a piece of work, all its results or everything next |
| Results of a project | What changed here? | A piece of work or a picture |
| Bots | Who's working on what? | One bot's timeline, a piece of work or the waiting question in Chat |
| A piece of work | What was asked, and what came of it? | Its project, its bot, a picture or Chat |
| A picture | How was it before? How is it now? | The other picture, then back where you were |
| … | How much have I used? What can I change here? | Usage & limits, Settings, and the factory and pairing choices when needed |
| First run | How do I reach my Mac? | Scanning, pasting a code, the six digits |

## Colors

A color is a role. Code and mockups use the role's name, never a hex value. The ground, the greys,
the text and the accent are the iPhone and the Mac app's own, as Onur asked on 2027-01-01, in both apps: soft charcoals like Claude's own app, not black; glass
for the prompt, and a neutral accent, as bright as the ground is dark, in place of amber. The Mac app's sidebar alone has a neutral grey shade (`shade`). The bots' hues and what each other color means are the
terminal's. The light values keep each role's hue and pass
the contrast below.

| Role | Dark | Light | What it's for |
|---|---|---|---|
| `canvas` | `#191919` | `#FFFFFF` | The ground of every screen. The box inside an ask |
| `panel` | `#242424` | `#F0F2F5` | A sheet, your bubble, an ask's notice, a code block, the chip behind code in a line |
| `raised` | `#2F2F2F` | `#E2E5EA` | The prompt's discs, a button or a choice, a picture's ground, a skeleton |
| `field` | `#1D1D1D` | `#FFFFFF` | The prompt |
| `field-edge` | white at 24% | black at 18% | The prompt's outline |
| `edge` | `#7C7C7C` | `#747982` | An outline that must be seen: "Answer in words", the field for the pairing code. The line where a card ends and what's said on it begins |
| `text` | `#F0F0F0` | `#0B0C0E` | Names, titles, what a bot or you wrote, a button's label, "needs you", the chosen tab, an unread dot |
| `muted` | `#A6A6A6` | `#555A63` | Second lines, labels, times, fact names, Pixelbots’ lines, the other tabs |
| `prompt-hint` | `#BDBDBD` | `#555A63` | The hint over the glass prompt |
| `accent-fill` | `#FFFFFF` | `#1F2126` | The accent, the brightest thing on the screen: the count on Chat, the send button when it's ready, a first-run button |
| `on-accent` | `#000000` | `#FFFFFF` | Text and symbols on `accent-fill` |
| `shade` | `#8C8C8C` | `#A6A6A6` | The neutral grey over the Mac app's sidebar, never more than a sixth of it |
| `attention` | `#58ABFF` | `#0064CC` | The blue pixel dot for work that needs you |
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

- **The accent is the person's.** The count of what waits on Chat and the send
  button when there's something to send. Besides those it has one place: the
  one forward button of a first-run screen. It never colors a word, a tab's symbol, a link, a title, the cursor or a
  decoration. **An answer of an ask never has it.**
- **Green is "working", "comes in" and "added". Red is "stopped", a warning and "removed".** What failed or
  was refused has the softer red, and says so in words. Each
  always stands beside a word, but for the tiles of "working" on the Mac ([Marks](#marks)). In a status only the mark has the color.
- **A bot's hue belongs to its face and to its name over a message or below a card’s description.** Never to its
  words, a row's background or a button. No hue is near the accent, which has none.
  On `stage` it has its dark value, in light too.
- **The link and code colors belong to Markdown content, never to Pixelbots’ status words.** They never appear in an ask: an ask's text is drawn as it is. In your bubble code stands on raised, so only text and muted are used there; the syntax roles remain for code on panel.

**Contrast, measured** with WCAG's formula by
[contrast.py](../../forge/skills/ios-design/references/contrast.py), which reads the
stylesheet. Run it after any change to a color. Text needs 4.5 to 1; an outline or a symbol that
must be seen needs 3 to 1.

| Role | Dark on canvas | Dark on panel | Light on canvas | Light on panel |
|---|---|---|---|---|
| `text` | 15.43 | 13.62 | 19.57 | 17.45 |
| `muted` | 7.22 | 6.38 | 6.93 | 6.18 |
| `prompt-hint` | 9.36 | 8.26 | 6.93 | 6.18 |
| `attention` | 7.27 | 6.42 | 5.68 | 5.07 |
| `good` | 8.92 | 7.87 | 6.27 | 5.59 |
| `bad` | 7.26 | 6.41 | 6.33 | 5.65 |
| `bad-soft` | 7.10 | 6.27 | 6.54 | 5.83 |
| `bot-sky` | 7.96 | 7.03 | 6.16 | 5.49 |
| `bot-violet` | 7.42 | 6.55 | 6.63 | 5.91 |
| `bot-teal` | 8.89 | 7.85 | 5.83 | 5.20 |
| `bot-rose` | 8.19 | 7.23 | 6.12 | 5.46 |
| `bot-lime` | 9.57 | 8.45 | 6.21 | 5.53 |
| `bot-orchid` | 6.69 | 5.90 | 6.63 | 5.91 |
| `bot-indigo` | 5.66 | 5.00 | 13.28 | 11.84 |
| `bot-ice` | 13.41 | 11.84 | 9.89 | 8.82 |
| `bot-straw` | 14.62 | 12.91 | 9.95 | 8.88 |
| `bot-plum` | 5.37 | 4.74 | 13.60 | 12.12 |
| `bot-moss` | 5.44 | 4.80 | 13.48 | 12.02 |
| `bot-lilac` | 10.95 | 9.66 | 9.78 | 8.72 |
| `mark-link` | 11.58 | 10.23 | 10.12 | 9.02 |
| `code-keyword` | 7.67 | 6.77 | 6.56 | 5.85 |
| `code-name` | 8.61 | 7.60 | 6.57 | 5.86 |
| `code-string` | 10.67 | 9.42 | 6.45 | 5.75 |
| `code-number` | 8.88 | 7.84 | 6.07 | 5.41 |
| `edge` (needs 3) | 4.21 | 3.72 | 4.38 | 3.90 |
| `accent-fill` as a mark (needs 3) | 17.58 | 15.52 | 16.11 | 14.36 |

| On another ground | Dark | Light |
|---|---|---|
| `text` on `raised` | 11.75 | 15.50 |
| `muted` on `raised` | 5.50 | 5.49 |
| `text` on `field` | 14.79 | 19.57 |
| `muted` on `field` | 6.92 | 6.93 |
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

## Typography

Two faces, by the system's text styles, so every size follows Dynamic Type. No size is written
as a number in a view.

- **Figtree** (`--sans`) for everything Pixelbots or a person says: rows, labels, bars, buttons, the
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
| Title 3 (`.title3`) | 20/25 | semibold | Project names in the list |
| Headline (`.headline`) | 17/22 | semibold | An ask's head (`.ask-head`). A bar's title. A card's title at the top of its chat. A button's label |
| Body (`.body`) | 17/22 | regular | A row's first line. A section label, muted. The prompt. What you wrote, at 24 a line, on a card too. What's in an ask's box |
| Reading (`.reading`) | 17/24 | regular | Serif. A project's instructions in their sheet. What a bot wrote in a chat or as a card's text |
| Callout (`.callout`) | 16/21 | regular | A command in an ask, monospaced |
| Subheadline (`.subheadline`) | 15/20 | regular | A row's second line. The line under an ask's head. Facts. A status. A fold. What sending starts. A text button (semibold) |
| Footnote (`.footnote`) | 13/18 | regular | A day. Pixelbots’ line in a chat. Under the answers. A code block and a change, monospaced |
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
| `hair` | 0.5 | Outlines and separators use at least one physical pixel on a Mac |

- **Rhythm:** lines of one thing sit 4 apart, parts of one thing 12 to 16, separate things 24.
  Two distances that differ by 2 are a mistake.
- **One left edge.** Everything on a screen starts at `margin`: the page's name, the labels, the
  faces. A row's text starts at `margin + lead + space-m`, which is 64, and 72 in the list of bots;
  every row of a list with leads does. The dock and the top bar's buttons stand 4 further out, as
  their round ends look set in. An ask's panel on Waiting reaches 12 out and is padded by as much, so
  its words stand on the same edge.
- **No line under a row and no line between groups.** The room does it. The app has one line of its own:
  `.card-end`, under a [card's text](#what-was-asked).
- **No shadow, and no glass of ours.** Depth is the system's: a sheet over a dimmed screen, glass
  under the top bar's buttons and the phone's prompt.
- **No border around a group, no card around a row, no color stripe at a side.** A result is the one thing
  that's a card (Onur, 2027-01-01): it's something finished, apart from the next.

## Layout

Upright, 402 points wide, normal text. Safe areas belong to the system.

Lists and work pages begin at the top. Chat opens at the newest message. A short conversation
rests over the prompt. The last thing on a page can be scrolled `space-2xl` clear of its dock.
**What scrolls is never cut (Onur, 2027-01-01, in place of the solid grounds).** It runs to the screen's top
and foot behind the bar, the prompt and the tabs, blurred by the system's soft scroll edge. Over it lies
`canvas`, from nothing over `barShade` (0.75) behind a bar's words to `edgeShade` (0.9) at the very edge (`EdgeShade`), so that the words on the controls
win. What floats lies over it and takes no room: To newest, the questions, the receipt.

Every tab keeps its own NavigationStack. A link pushes within the tab you're in. Back and
the system's edge swipe return to the same words, draft, selection and scroll position.
A question that needs you leads to Chat instead.

## Bars and materials

**Chat, Projects, Bots**, in that order, stand at the foot of the first and pushed screens.
Three symbols without words or a bar of their own. The chosen one is filled in `text` on a
64 by 44 glass capsule. The others are `muted`. The capsule glides to the selection on tap
and uses a solid fill with Reduce Transparency.
Chat alone carries the number of questions, 18 high, `on-accent` on `accent-fill`. It grows
sideways and goes at zero.

Each tab is a button in a tab bar, with its name, selected trait and large label on a long
press. A second tap returns to its first screen, and from there to the top. The keyboard
takes the tabs' place while you write. A sheet, the lock and a whole picture have no tabs.

Chat, Projects and Bots each use their tab name in Title 3 at the leading edge of the top bar.
Tapping Chat there opens the lead’s page. The system’s … menu stands alone at the trailing edge.
A pushed page keeps a short, centered Headline beside the system Back button. Project, Next, Done,
Card and Result keep the longer project name, work title or result in the scrolling content.
Bots stays Bots when a face is selected. A specific conversation opened from a receipt keeps its participants.

The menu has Pause all work with `pause.fill` (Resume work with `play.fill` while paused),
Routines, Usage & limits and Settings. Pause appears when the Mac supports it. List every factory
on the paired service, even when there's only one. Check the current factory and offer repository
setup directions under the list. Pair again appears when needed. Usage & limits and Settings open as system sheets.

**Factory pause, both apps (operator, #339).** Directly over the prompt, after all its other notices,
stands “Paused since 14:05”, or “Paused since 31 December, 14:05” if not today. Use the 24-hour clock,
Footnote and `muted`, aligned with the prompt's text. Resume is a plain button in `text` at the right end,
44 points to tap on the phone. No box, icon, accent or movement. Keep it directly over a question
when that replaces the prompt; questions can still be answered. VoiceOver reads the line then Resume.
While the Mac is away the last-known line stays and Resume is disabled.

Glass is the system's and only for what floats. What scrolls has none. Reduce Transparency
uses the system's solid treatment. The phone draws no shadow, and no gradient but `EdgeShade`.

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
`caret-right`, `warning-circle`), and the table says what each is now. The blue pixel dot marks what waits for you on both devices.

| Use | Icon | Was |
|---|---|---|
| Phone Chat tab, chosen and not; Talk | `chat-filled`, `chat` | `chats` |
| A project without bots, on its plate; legacy shared symbols | `chat-multiple-filled`, `chat-multiple` | |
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
| Attach a picture or a file, once Pixelbots can send one | `add` | `plus` |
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
screen with one pixel a point. Both apps draw the same ones (`PixelMark`, `StateMark`).

| Mark | Pixels | Use |
|---|---|---|
| `tiles` | 11 × 7 | Working: five tiles in a room for six, and the free place goes through it in an eight |
| `dot` | 9 × 9 | A solid, stepped circle in `attention` marks work that needs you, an ask’s notice and the head of a question without a pixelbot |
| `crack` | 13 × 9 | Failed, refused, not sent, a read that failed |
| `warning` | 2 × 9 | A warning in an ask, a limit nearly used or reached, a card that can't start |

- **A pixel is a whole point** beside text of the usual sizes, and a mark begins on a whole pixel of the screen, wherever
  the words before it end.
- **On the Mac the tiles stand for the word** in the sidebar and on a board's cards, where they take the place of
  "working": VoiceOver says the word, and it's the tooltip. Everywhere else they stand before it.
- **The tiles move calmly:** one slides on in 0.12 s, then all rest for 0.28 s. All on a screen move together, and the
  system moves them while the app sleeps. They rest with Reduce Motion, while the Mac is away, and on the Mac in a
  window that isn't in front. No other mark moves.
- **The blue dot** stands beside the status or on its own beside a name. VoiceOver reads the status.
  The button over the prompt uses the opposite appearance’s blue on its inverted ground.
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
| Beside a name: over a message, below a card’s description, in a card's head, in the line over the prompt, on a chip. Its middle is the middle of the name's capitals | 16 by 14 |
| Beside a run's title | 24 by 21 |
| A row's lead. An ask's head | 32 by 28 |
| The list of bots | 40 by 35 |
| A bot's own page, and the factory's chat before anything is said | 64 by 56 |

A bot's face looks left and right while the bot works or while that one bot's own things load, never in the sidebar. While loading, “loading…” stands beside it, with no other spinner. With Reduce Motion the face stays still.
- **Every other face is still:** over a finished message, below a card’s description, in a card's head, in an ask, in the line
  over the prompt, on a chip, and in a row whose bot is queued, needs you or waits. So is every face with Reduce
  Motion and while the Mac isn't reached. The word beside it says what goes on, so a still face loses nothing.
- **In a row it begins `space-xs` under the row's top line** and ends with the second line, so it
  belongs to both. It doesn't move when the title wraps.
- **The face says who, the second line says what.** No state changes its shape or its color, and no
  dot or badge stands on it.
- **The Bots tab has three faces in a stack,** one over two, as it leads to a list of bots: outlines without
  tones, each 13 points wide in whole pixels of the screen, in the tabs' greys. None is a bot of the factory.
- **A bot the factory no longer has** has `circle-dashed` in `muted` in a face's place.
- **A project's lead is `hash`** in `muted`.
- **Always beside the bot's name,** in a row whose second line has it, so the hue never carries who it is. VoiceOver
  skips the face.

## Components

### The phone's own measures (`Phone`)

| Name | Points | What |
|---|---|---|
| `pageInset` | 24 | Projects, Bots, a project, a piece of work and its results |
| `chatInset` | 16 | Outside edge of a message |
| `dockInset` | 16 | Outside edge of the prompt, question panel and Talk |
| `headFace` | 48 | Lead over Chat; a face in the Bots strip |
| `projectFace` | 32 | A bot beside a project's name |
| `botChoice` | 68 | Width of one choice in Bots |
| `botChoiceHeight` | 92 | Its height |
| `workRow` | 58 | Minimum height of a two-line row of work |
| `workGap` | 14 | A work row's face to its words |
| `resultWidth` | adaptive | One card fills the row. With more, use 85% of the inset width up to 320. |
| `previewHeight` | 160 | A whole picture in Done |
| `resultHeight` | 119 | One picture in a pair |
| `promptHeight` | 52 | The prompt with one line |
| `bubbleShare` | 0.86 | The widest ordinary reply |
| `bubbleGap` | 3 | Between bubbles of one message |
| `pinnedTint`, `promptTint` | 0.6, 0.7 | Tint in the glass |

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
Inside the quiet list use the regular board symbol in muted grey. On a loaded project with no
visible sections, explain where the first result will appear.

A project's page starts with its name in Title 2 and the faces of its bots at the trailing
edge, 16 by 14 each, without plates. Each opens that bot. Give each its own `tap` square
with `space-s` between targets. If necessary the strip goes under the name and scrolls
sideways. The standing sentence wraps whole. Then Now, Done, Next, omitting empty parts.

**Now** has work in progress, what needs you and what got stuck. **Next** has the first
three things to come, with All when there's more. A row that needs you opens Chat at that
question. The others open the work. Follow the final word of the title with one space and its
underlined number. Wrap them together. Align the status below the start of the title.
Put green moving tiles before a working status, still when Reduce Motion is on.
The number opens the original card independently of the rest of the row.

**Done** is a horizontal ScrollView of the three newest accepted results, newest first.
Use 16 points on each side and 12 between cards. Let the next card show at the edge.
Done, the scrolling bot rows and the prompt choices fade over the outer 24 points only
where more content lies beyond the screen. A row that fits has no fade.
Fit After whole within the card at `previewHeight` with
`r-box` corners; never fill and cut it. After `space-s` put the result sentence in
Subheadline `text` followed by its underlined number and, below, the day in Footnote `muted`. Without a picture put the sentence
in the picture's place, once. The picture and sentence open the work. The number opens the original card.

All opens this project's results only, newest first, with Before and After beside each
other and their labels above in Footnote `muted`. A picture opens large. The sentence
opens the work. No page combines the results of all projects.

A phone has no Files part, even when the Mac has files.

### Bots

The horizontal strip starts with the lead, followed by the other bots in factory order. Each is one button,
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

The same page from every place. End the Title 2 heading with the underlined number that
opens the original card. Inside each chip put a Caption above its Subheadline value.
Use Project, Status and Assigned to on a card, and Project and Completed by on a result.
Show a mark alongside every status, including failed when the reason follows below.
Underline links, include the pixelbot’s face beside its name and tint failures soft red. Leave 8 points
between chips in both directions, without separators. Keep link targets at least 44 points.
Show result dates in lists and omit them from the result heading.

Show each update directly on the page before Details, aligned with the request. Above each update,
use Chat’s author row with the pixelbot’s face, name and timestamp, even when the
same pixelbot appears in the heading. Use the message time or the run’s update time when known.
During active work, put the tinted Stop button at the trailing edge
of the Now heading, with its label and square in `bad`, only while there's work to stop. It asks first in
the system's confirmation dialog.

Finished: the result sentence is the title. Then Before and After, What was tried and
Details. A thing tried has `checkmark` in `good` if it worked, `crack` in
`bad-soft` and words if not. Keep the author visible.
The Details section uses the original description, or the card's original title when the
description is empty, never the result sentence. If both are empty, omit the section.
Without a result don't invent a sentence, a test or a picture.

### Pictures

Before and After stand side by side, `space-s` apart, each in its own labelled room.
Show just the side there is when there's only one. Never substitute one for the other.

In a project's results, on the work, in “Is it done?” and on an ordinary picture in
Chat, a tap opens the picture whole on `stage`. A result bubble and a project's Done
tile are each one link to the work instead.

Begin with the side tapped. Before and After are pages in that order, with the word in
`on-stage` above the picture. Swipe sideways between them, down to close, or use the
system's Close button. Pinch and double tap zoom. A pan of a zoomed picture doesn't
change pages or dismiss it. There is no approval control on this screen.

Keep who made it and the reminder that Pixelbots never
asks anything inside a picture. Don't put text over the image. On closing, restore the
same source, position and draft. A question underneath stays open and unchanged.

### A page's prompt

**Every page has the prompt (Onur, 2027-01-01; in the Mac app a project, a card, a bot and the lists of bots), and it knows the page.** “Write about shop” on a project, its
next work and its results, “Write about this” on a card, “Write to developer” on a bot's page, “Message lead ·
@ a bot” elsewhere. What's written on a card goes to the lead's chat as “#83 skip this”, on a project as
“About shop: …”. Nothing is added when the words name the card already, nor to a command. A draft stays with its
page and never follows to another card. You stay where you are; the receipt says who's at it. A page whose
project, card or bot is gone has no prompt.

### Projects, on iPhone

Each is a row of 52: the projects' symbol in a hue its name decides, the name in Body, the mark of what goes on,
and when it was last used in Subheadline `muted`. Pinned ones stand first under “Pinned”, the rest under
“Others”; with none pinned there are no labels. A long press opens the system's menu: Pin or Unpin, Move up, Move
down. Dragged, a row goes anywhere in both parts. The order is this phone's alone. “4 quiet” and “New project”,
which begins a message to the lead, end the list in `muted`.

### A result, on iPhone

A card: `panel`, `r-field`, a `hair` in `field-edge`, `space-l` to the next. Its pictures stand on `raised` with
`r-bubble`, and open large. Under them what was done in Headline, with an inline number and the bot and day below in Subheadline
`muted`; they open the work. A
project's Done tiles have the same ground.

### Talk, on a file in the Mac app

A `panel` capsule with a `hair` outline in `field-edge`, at least `control` high,
`dockInset` from the sides, above the tabs. The single chat symbol and Headline `text`
are centered, `space-s` apart. No accent.

“Talk to developer” begins `@developer `, “Talk about shop” begins `shop ` and
“Talk about this” begins `#83 ` in Chat. Use the real name or number. Keep the existing
draft after it. Don't repeat a prefix already there. Focus the prompt with the cursor
after the prefix. Nothing is sent.

**After sending, both apps (#341; placement decided by the operator).** A sent message's
receipt follows you to other pages of this factory, never into Chat. On iPhone it
stands directly above the page's prompt while that's empty, on the tab ground described under Chat, with no gap.
The receipt and the prompt remain separate controls. Where there's no prompt it
stands alone as a `tap`-high capsule with fully round ends where that would be,
above the tabs. On Mac it is always the standalone bottom pill described below. A question takes precedence. One Subheadline line in
`muted`, bot names semibold in `text`, a face at the start and the state's mark at
the end; truncate at the end. Fade without moving Talk. No close button. VoiceOver
reads it once per change and names its message destination when focused. It stays
while awaiting a bot, naming only those still awaited; after all bots answer, end, need
you or get stuck, it lasts about 15 visible seconds. Interrupted and suspended work uses
Chat's standing and mark (“can go on”, “waits for Claude”, or the Mac's standing), not the
working mark, and is settled for this lifetime. Opening it or sending again dismisses it.
Offscreen, background, question, enlarged-picture and sheet time doesn't count, including
sheets over any child page in the Mac window. A tap pushes the actual displayed reply row
in Chat (`run_id/reply`), opening its containing fold if necessary; Back returns to the page.
Keep the receipt on one line and truncate at the end. The name and answer are the same
for VoiceOver. Across both apps omit routine outside-content notices and keep all warnings
required for decisions.

### Usage & limits

- Show each provider in a separate panel. Put the verified factory selection first.
  Each reported window has its name, percentage used, progress bar, warning and reset time
  when known. At larger text sizes the percentage can move under the name.
- Then show “Used in this factory” with a row for each day with
  its name, a bar and the percent of a day's share, today's in `text` and `accent-fill`, the
  others in `muted` and `edge`. Then what the bots needed of you today, in sentences. No token is
  named.

### Status

The three marks of work are `PixelMark`'s, never a tray, ring or colored dot.

| How it stands | Mark | Mark's color | Words |
|---|---|---|---|
| Working | `tiles` | `good` | Working, or what the bot is doing, `muted` |
| Needs you | `dot` | `attention` | “needs you”, `text` |
| Got stuck | `crack` | `bad-soft` | “got stuck” and what happens next, `muted` |
| Finished | None in the timeline | | “finished”, `muted` |

Under a face and at the end of a project's row the mark stands for the word.
VoiceOver always has the word. A mark beside words stays with the first word.
An empty place has no mark. A state the phone doesn't know never becomes finished.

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
| Your message | `.mine` and `.bubble` | Body on `raised`, `r-bubble`, at the trailing edge, at most 80% wide. One of more than 40 lines is 80% wide, however short they are |
| Under your message | `.under` | Footnote, muted: "Not sent yet", "Not confirmed". A refusal in `text` after `crack` in `bad-soft`, which stands on its first line, then "Send again" and "Delete" on the next. Where these two don't fit side by side they stack, `space-s` apart. One that couldn't be kept looks like a refusal: "This couldn't be saved here, so it wasn't sent." One first tried over 6 days ago has "Delete" alone: not confirmed, it says, muted, "Not confirmed, and too old to send again. Look on your Mac whether it arrived."; refused, it keeps the Mac's words |
| A bot's message | `.says` | Reading on `panel`, at the leading edge. `.who` over it, in every chat: face, name in the bot's hue (Subheadline semibold), time muted |
| What a bot did | `.fold` | 44 high to tap. `caret-right`, "read 3 files, ran 1 command"; Subheadline, muted. What failed is counted last: "ran 2 commands, 1 failed". A card's comments are no file and have no count: "read 2 files, read comments, ran 1 command". Open: `caret-down`, and under it `.steps`, one line each: its verb, and what it acted on in the monospaced face. The verbs start at `margin + hang`; a failed step's `crack`, in `bad-soft`, hangs before its verb |
| Pixelbots’ line about a card, in its project | `.card-line` in `.card-lines` | One line in Subheadline, muted: the card and its state as a [status](#status), " · ", the bot. Under it how its bot's last words begin, Body, two lines at most. `space-2xl` apart. The whole entry opens the card |
| Pixelbots’ line when instructions change | `.card-line` | "instructions changed", and under it each line that went or came after "−" or "+", two at most. Opens the instructions |
| Pixelbots’ other lines | `.forge-line` | Footnote, muted, with the state's mark if there's one: "stopped · you stopped it at 10:46" |
| Markdown in a message or a card's text | `.md-heading`, `code`, `a`, `ul`, `.table` | A heading is Reading, semibold, in `text`: New York, as the words under it. A table is Subheadline, in Figtree, which has no italic here, so a word in italics stands upright in a table; a cell one line unless it's wider than the text around the table. A table wider than the screen runs to the screen's edge and scrolls sideways by itself. Bullets are muted and hang. Code in a line is monospaced on a chip of `panel`. A link is `mark-link`, underlined. Yours keeps Body/Figtree, including its semibold headings; a bot's keeps Reading/New York. Your bubble spans the available width when it contains code or a table. Its code block is raised, with code in text and the language in muted. |
| A code block | `.code-block` | Footnote monospaced on `panel`, `r-box`, no outline, its language in muted over it. It wraps, and where a line goes on it's set in by two characters. Past 40 lines, "Show all 212 lines" |
| A reply being written | `.caret`, `.live` | It stands where it began, and stays there when it's finished. A block caret after the last character, in code too, never on a line alone. Under it the bot's status at the leading edge and Stop at the trailing edge, one such line for each run. A run with no words yet has its line at the chat's end, and there it begins with the bot's face and name. Under one that can go on stands "Let this run go on from your Mac.", Footnote, muted, `space-xs` below; on a run's page it stands before the facts. The Mac that runs Pixelbots has **Go on** beside Stop instead |
| An ask where it arose | `.ask-notice` | A `panel` row, `r-box`, at least `control` high: `dot` in `attention`, the ask's head, `caret-right`. It opens the ask's sheet |
| Pictures | `.pictures`, `.picture` | 132 by 96, `r-picture`, at most four. Yours at the trailing edge over your bubble, a bot's under its words |
| A picture not kept | `.picture.gone` | `image` and "no longer kept" on `raised` |
| To the newest | `.to-newest` | A round glass button, in the Mac app over a solid `raised` circle, with a 16-point `arrow-down` in `text`. Center its 36-point `Fixed.disc` inside a 44-point square tap target, `space-m` over the prompt, only when you've scrolled up. Prose and table cells never show through its symbol |

- **Decision** uses a muted heading and time with the question when known. Give the answer
  Headline weight. Change decision is a filled button in `accent-fill` with `on-accent` text,
  at least 44 points high. At accessibility sizes allow wrapping inside rounded corners. The button prepares another message in the prompt. Only Send delivers it.
- A card's original request stands without a bubble. On work without a result, use a compact
  state and number above a Headline title and place the latest update above the request.

**Previous message** (`.jump-lane`, `.message-jump`) is a native Button in a lane below the bar, which is solid `canvas` in the Mac app and see-through on a phone, reach/failure and any pinned card head. Center a glass capsule (raised ground in the Mac app) around a 16-point up arrow and the words Previous message in semibold Footnote. Use space-s between them, space-m on the sides and space-xs vertically. The visible surface is at least 36 points high with a minimum 44-point tap target. Let the full label wrap at accessibility sizes. No shadow. Its label for VoiceOver is To your previous message. It floats close under the bar: the lane reserves its measured height during browsing, with space-s under the capsule, so a message you jump to lands clear of it, and the messages pass behind it, out of sight in the Mac app. What the lane says instead of the button (nothing earlier, a failure) is on glass too. To newest floats over the messages on a glass disc, space-m over the prompt, and takes no room of its own; in the Mac app it has its own bottom slot (`.chat-bottom`). The person gains a way to recover their question without losing their draft, and loses no system navigation or readable words. In these mockups `.chat-review`, `.chat-chrome` and `.chat-scroll` depict those measured regions, not fixed safe-area values to copy.

**No readable chat room:** before suppression, measure the candidate reach/card head, complete previous-message lane including feedback, bottom navigation slot, dock and keyboard. The remaining message viewport must accommodate one complete Reading line plus space-l and space-2xl clearances. Otherwise show plain canvas instead of messages and remove Previous message and To newest together. Keep the reach line, search failure with Try again, or bounded-search result with Look further back, whole and independently scrollable if necessary. These recovery actions are not suppressed with positional navigation. Keep the prompt, draft, anchor and live-follow state unchanged. Continue evaluating the unsuppressed candidate geometry, so hiding controls cannot make the fallback oscillate. Restore the same anchor when room returns; geometry changes do not trigger a search or landing. Hidden messages and positional controls are absent from VoiceOver; feedback is announced once, and recovery buttons retain their existing labels.

**Message viewport edges on a phone:** nothing fades and nothing is covered. The messages pass behind the bar, the lane, To newest and the prompt, and only the system's soft blur and `EdgeShade` are on them at the screen's edges. The Mac uses its own viewport edges.

**Mac message viewport bottom** keeps text at full contrast right up to the separate
To newest slot or prompt. The solid canvas under these controls has no gradient.

**Message viewport top, under the lane:** messages fade to canvas over the first `space-l` below the lane. There's no fade while the message at the top starts below the lane, so one you've just jumped to has its full color. The fade grows as that message scrolls away and is whole once `space-l` of it has gone. It follows the message, not the pieces a long one is laid out in, so it never flickers inside one. The lane and its capsule are never faded, and nothing runs behind them. Reduce Transparency uses a solid cutoff.

**Markdown blocks** (`.chat-md`) use space-m between parts. Lists (`.md-list`, `.md-tasks`, `.md-item`) preserve hanging markers, including static task boxes. Code on the bullet's line begins beside its marker and belongs to that item. A quote (`.quote-block`) has a muted one-point rule per level, at most three, and space-m inside; code and tables remain within it. A table (`.md-table-scroll`, `.md-table`) scrolls sideways alone and has real column headers. A Markdown image is picture, its supplied words and its address; nothing loads. Chat/card hard line breaks stay.

- **A bare address** (`.md-link`) is `mark-link`, underlined, whole, and wraps with the words around it. A text that holds one is at least `tap` high, and the address can be hit in all of that room, never where another line stands. Every link, a card's number too, can be hit over its line's whole height, also where the line under it is right below; a long press that begins on a link selects nothing, one beside it does. A tap asks first, with the whole address. The parentheses round a picture's address are muted.
- **Your message over 12,000 characters** is cut inside its bubble. "Show all 17,400 characters" stands under the words, on their left edge: Subheadline, muted, `tap` high. It opens a page without a prompt, "Message" in the bar; a full request keeps “Details” in the bar and shows the work’s title with its card link above the description and the author below. There your words stay yours: a message is Body on `panel`, `r-bubble`, from `margin` to `margin`, and a card's text is Body without a bubble. A bot's are Reading on the canvas. The reach line and the fades are a list's. In a bot's words and in a card's text another card's number is a link; the number of the card you're on is plain text.
- **What a bot is for** is drawn as Markdown on its page, all of it in Subheadline, muted, code and bold words too. Code keeps its chip of `panel`, and a link is `mark-link` and asks first. In the list of bots it has no marks.
- **A table is as wide as its columns,** not as the page. Columns are `space-l` apart, and a cell has half of `space-xs` over and under it. The line under the head is `hair`, muted, as wide as the columns, with `space-xs` over and under it. A cell is one line until it's wider than the text around the table, then it wraps at that width. A wider table scrolls: a bot's runs to the screen's edge, but in a quote, a list or your bubble it stays inside that.

### Details

The card's text belongs to the work, not to a separate conversation. Show it whole,
with the person or bot who wrote it. The rules
below distinguish their words even without color. Without a description, the original title stands under Details only when a loaded result sentence replaced it at the top. Its author is not known from the description's author: VoiceOver says “What the card asks for”, without crediting it to anyone.

- **Yours stands bare,** in Body with 24 a line. Its Markdown is as on the canvas: code on `panel` in its
  language's colors, a wide table to the screen's edge. The bots you name are semibold, as in a bubble.
  A card's number is a link, as in a bot's words.
- **A bot's** (`.theirs`) is Reading, and below it, `space-s` after the last line, stands who wrote it
  (`.written`): its face, `space-s`, "Written by " in `muted` and its name in its hue, all Subheadline, regular.
  A message's name is semibold and has a time; this has neither.
- **When it isn't known who wrote it** a bot may have, so it's drawn as a bot's: `circle-dashed` in `muted`,
  "Written by someone", Reading. Never as yours.
- **Pixelbots’** has "Written by Pixelbots" without a mark, and the text in Body.
- **The line under it** (`.card-end`): `hair` high in `edge`, from one edge of the screen to the other,
  `space-2xl` over and under it. The person gains a place where the card ends and the talk begins, and loses
  nothing. A `---` in a text stops at the margins. The line under a wide table's head can come to both edges
  once the table is scrolled, but it's in `muted` and has the head right over it. The card's line is there once
  anything is under it (a day, a message, one that isn't sent, an ask's notice, a run's line), and not before.
- **Without a text** there's no gap, no "Written by" and no line.
- **A long one** is laid out in pieces with no seam: the visible credit follows the last piece,
  "Show all 14,210 characters" is under the last, and the line after that. The page it opens has the same
  author line below the whole text. VoiceOver announces the author once before reading the text.
- **The page opens** at its newest line, or at the top of this text while no run has started.
- **Previous message** still ends at this text when it's yours: it's the first thing you wrote there.

### Chat and its prompt

Chat is the conversation with the lead. Every reply has its bot's small face, name
and a muted Footnote time over its first bubble, including the lead. Leave 32 points
before the sender line and 12 points between it and the reply or result. At large text
sizes let the time move under the name. Your time sits below the last bubble.
Place Change instruction beside it for a single known card. Your words stand at
the trailing edge on `raised`, a bot's at the leading edge on `panel`. Keep the author's
identity, Markdown, previous-message navigation and the states of a message being sent.

For a saved model setting, show a plain-language request and a reply under the lead’s
name with “Model settings” in the time position. State which model will run, including
when an individual choice is inactive. Show no reply for a pending or failed send.
On the local Mac, preview an exact request like “Use Sonnet for @tester.” as a model
setting above the Chat prompt. Keep other messages, file context and paired chats intact.

An accepted result sits under its bot’s name. Its ground is `panel`, corners `r-bubble`, outline `hair` in `field-edge`. Width `Fixed.resultBubble` (300) on both devices. Hover blends the fill halfway toward `raised`. Pressing uses `raised`. Neither changes the outline, picture or text. Fit After whole in `Fixed.resultPreview` (288 × 198), inset `Fixed.resultInset` (6), corners `r-picture`. The muted heading shows the project, full title and underlined number, as in “shop · Gift cards #97”. Let it wrap. The sentence is Headline `text`, wrapping whole, followed by the filled “See details” action. Use the same action styling as “Change decision”. Inset the text group `space-l` horizontally and `space-m` vertically with `space-m` between items. Without After omit only the picture. Use the same sender spacing for consecutive results. The number opens the original card. The rest opens the work. VoiceOver reads bot, project, card number, title, sentence and “See details”. Replace the acceptance line. Show at most three together, then “4 more in shop” opening that project’s Done.

The preview's height is a maximum, not a reserved letterbox: its visible bottom to the result heading is `space-m` (12), with `Fixed.resultInset` only above and at its sides. Project result lists end each title with its underlined card number. The date follows on its own line. Use “Today” for the same day on both apps; a standalone date begins with a capital. On the phone, start the list `space-2xl` below the head. Leave `space-m` above the picture pair in addition to the text group's `space-s`, and put each Before/After label `space-xs` from its top-aligned picture (Onur, #332).

Existing project, work, file and @bot names in messages are semibold and underlined, including your own. Keep a card’s number and full title. Use `Title #83` and `@bot` as text links. Keep faces outside bubbles. Link only destinations this app can open. Push in the current stack; Back restores position, focus and draft. On Mac mark the work’s project in the sidebar.

The prompt is a vertical TextField. It uses Liquid Glass with a `panel` tint and `hair` outline in `edge`
over charcoal. Light mode uses a `field` tint and `field-edge` outline. Reduce Transparency
keeps the same outline around a solid fill. At rest one line is `promptHeight` high. “Message lead · @ a bot” is Body
`prompt-hint`. The microphone and Send sit at the trailing end and move below the draft during editing and while it has text. Both have `tap` squares.
Send is `muted` on `raised` until there's something to send, then `on-accent` on
`accent-fill`. No attachment button until attaching works.

Recipient previews and errors keep their own readable ground above the prompt. They are not sent receipts and stay in Chat.

The tab stands at least 32 points high, flush with the prompt. The recipient preview wraps to a second line when needed. Continue the prompt’s `hair` outline in the same color around the tab’s top and sides, with no line across their join. On iPhone, reserve `space-m` of transparent tappable room above the tab, making its Button at least `tap` (44) each way. The prompt keeps its whole hit area.

The tab's ground is solid `panel`, inset `r-field` from each side of the prompt.
Round its top corners with `r-box`; its bottom is square. Use one leading Subheadline
line, `muted`, `space-m` horizontal padding, vertically centered in `space-3xl`.
Truncate at the end; the whole words remain available to VoiceOver. No × or shadow.
All other notices, including the pause line, stand above the tab. The prompt doesn't move.

Grow to six lines, then scroll within the field. With the keyboard up hide the tabs.
Keep the recipient preview when another bot is addressed and the choices after @.
Dragging down closes the keyboard without losing the draft. With the Mac away a message
can be written and is shown as “Not sent yet” until it goes.

### What waits

One question over the prompt, in place of it. The oldest first, with the position,
previous and next, and Later. Later restores the prompt and leaves the question-count
button above it with a blue dot and “1 question waits” on the same glass as the prompt.
Nothing in the prompt is lost. A new question doesn't displace words being written.

The question's head reserves its right edge for Later; its words end before the controls.
On the Mac, the position and both arrows share that row too. A one-line head is vertically centered with its face and controls; a longer head starts at the top (operator, #349). On the iPhone only, when
more than one question waits, the controls have their own right-aligned row above the
head, with `space-s` below it, so a long head keeps its width. With one question Later
stays beside the head. Every iPhone control keeps its `tap` target (operator, #348).

The question has a `panel` ground. A long approval scrolls within its panel. Answers
don't work before its end has been seen. An answer and a refusal have the same size,
weight and neutral ground. Two short answers fit side by side; longer ones stack and
wrap whole. Only an action that actually asks for Face ID has `faceid`.

An answered question leaves one quiet line in Chat unless the accepted result replaces
that line. A new or changed ask never inherits the preceding one's readiness to answer.

### Ask (`.ask`)

On `panel`: whole on the [Waiting](#what-waits) tab, and as a sheet from a card, a project's
chat or a run. The same parts in both, in this order, `space-l` apart, in one scroll:

1. **Head** (`.ask-head`): the face of the bot that asks, 32 wide, then Pixelbots’ sentence in
   Headline, and under it where the ask belongs (`.place`), in Subheadline, muted: "shop · #85 Check the
   file in Excel". Both wrap whole. An ask of Pixelbots’ own, or a workflow's, has `field` in `accent-fill` in
   the face's place. The sentence is always Pixelbots’: a bot's question stands in the box and never as the
   head. On Waiting `caret-right` stands at the trailing edge, but not at the accessibility sizes, where the
   words need its room and VoiceOver says it's a button.
2. **Warning** (`.warning`), when there is one: `warning` in `bad` and the sentence in
   Subheadline `text`.
3. **Box** (`.box`): on `canvas`, `r-box`. Everything that isn't Pixelbots’, and nothing that is but
   the names its parts stand under. A command is `.command`: Callout monospaced, wrapped at
   spaces, later lines set in by two characters. A bot's words are `.bot-words` in Body. A
   change is `.change`: Footnote monospaced, a removed line in `bad` with "−", an added one in
   `good` with "+". Inside the box, `in` and `reason` are facts (`.facts`), and so are `conflicts`,
   the files in conflict, and `printed`, what a check printed, in Footnote monospaced.
4. **Facts** (`.facts`): the Mac's names in muted, the values in `text`, Subheadline,
   `space-xs` apart, two columns. One column at the accessibility sizes. The phone shows the request time
   after the answers. The card isn't among them: the line under the head has it. A name stands on the baseline of its
   value's first line, also where the value is monospaced and smaller. After the facts come the Mac's
   notes, when there are any, each a line of its own in Subheadline `text`: "`main` has moved on by 4
   commits. They're merged with it first."
5. **Scope**, in Subheadline `text`, before every answer in both apps, never in an optional detail or an answer footer. The complete question, change and tool definitions come first; a notice that they are missing cannot enable acceptance. On this Mac say why approval is unavailable instead of saying another Mac shows the content. Both apps share one scroll through the complete question and scope to its answers.
6. **Answers** (`.answers`): see below.
7. **Details** after the answers. Only the phone shows the request time. On Mac the arrows and
   Later each have a separate hover background. The count has none. Show the requesting pixelbot’s
   face when present and align a factory request without a pixelbot to the left edge of its content.
8. **Under the answers** (`.under-answers`): Footnote, muted. A refusal is Subheadline in `text`
   after `crack` in `bad-soft` (`.refused`).

**The answers, by what the ask is:**

| Ask | Answers | Look |
|---|---|---|
| Signed (permission, budget, run's start, gate) | Two | Two `.button`s, one above the other, the "once" answer first. Both `raised` with `text`, both the same size and weight, **both with `faceid`** before the label. Neither is amber, neither is red |
| Question with choices | Each choice, then "Answer in words" | Each a `.choice`: `raised`, `r-box`, at least `control` high, the label at the leading edge, whole, wrapping. "Answer in words" is `.choice.in-words`: an `edge` outline, muted. Tapped, it's a text field with the send button (`.writing`), and the dock goes until you're done. From 3,500 characters on the count stands under it, in Footnote, `bad` past 4,000. It takes a tap in all of its outline |
| Question without choices | The field at once | `.choice.writing` |
| A finished card | “Yes, done” and “Not yet” when available | The yes has `faceid` and signs once, only when the Mac permits it and everything it covers has been shown. “Not yet” has no Face ID symbol: it lets you say what's missing in the field for that work. It sends nothing by itself. Without a bot to receive that message, omit it. Preserve every changed file, consequence, check, obstruction and warning before a yes. Before and After are previews, never a substitute for those facts. |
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

### First run (`.alone`)

One thing per screen, centered in the upper half, with the buttons at the foot (`.foot`): the
app's mark, one Title 1 line on the welcome screen (Title 2 on the others), one muted Body
sentence. The six digits are Large Title monospaced in two groups of three. The camera's finder
is a square with `r-picture` corners. A failure stands above the buttons as a `.failure`.

- **Scanning is one full-screen cover** from Welcome and every "Pair again", closed with `xmark`. "Paste the
  code instead" opens the paste sheet over it, and scanning pauses meanwhile. A code that's taken closes both.
- **A code that's wrong** is said in place of the sentence under the finder, as a refusal
  (`.under-answers.refused`), until it has been out of view for 1 s: after 2 s, or at once for a newer Pixelbots’.
- **Without a camera** the finder is black without its corner marks. Refused: the sentence and "Open
  Settings". Doesn't start: the app tries for 3 s with the marks still there, then "Pixelbots can't use the camera."
  and "Try again", a standard button. Restricted, or a phone that can't scan: that sentence alone.
- **Connecting and the digits are one screen.** The sheet closes on Pair. "Connecting to your Mac" stands
  over the system's `ProgressView`, and the digits take their place with a cross fade. Cancel doesn't move.
  The phone stays awake until the pairing ends.
- **A failure stands on the screen the pairing began from,** over its buttons, until the next try. Begun
  over the factory, it stands on the scanner, which opens again. The code just tried isn't taken again
  until it has been out of view for 1 s. When Face ID
  is off for Pixelbots, "Open Settings" is a standard button between the failure and the accent one.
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

**The simpler Mac app** follows [docs/design/simple/README.md](../../docs/design/simple/README.md) and its current
Mac drawings. These replace the earlier layouts below wherever they differ. The iPhone screens are separate.
Questions over Chat's prompt are another card; #327 leaves the existing answering foot and Waiting untouched.

**Writing from Files.** Files has no prompt. Its Talk about shop button opens Chat with the loaded file carried
along. Above Chat's prompt, in muted Subheadline, “With export.md · Version 3”, with × at the trailing edge
(“Remove file” for VoiceOver). Keep the recipient preview. Only the file’s number goes with the message.
× leaves it out of this message alone. No selected lines or context from Knowledge, and no file from another factory.

**The page.** The header and the sidebar toggle share a `Desk.head` row (34) with `space-l` above and `space-s` below.
Keep the page type (Card, Result, Done, Files or Document) beside Back, and its full title in the content.
Inset the page header `space-2xl` from both sides so Back clears the divider.
The toggle, Back and page actions share a horizontal stack even with the sidebar hidden. Large project, team,
pixelbot and work headings start `space-l` below the header. Back uses the system backward chevron in a
circular `Desk.answer` (32) control. Name the origin on hover and for VoiceOver. Back, Escape and ⌘[ return to the same position and draft. A project's, a bot's and a work page have
the prompt of [A page's prompt](#a-pages-prompt) at the foot. There is no Chat/Board/Files switcher. The reach line
is said once in the head, with Start Pixelbots where the local engine can be started. The centered column is
`Desk.page` (720, including margins); a work page is `Desk.workPage` (800), as in `mac-work-finished.png`.
Unfinished work follows `iphone-work.png` in that column (operator, #327). Knowledge and Files retain their list
and reader. A page's name is `title1`, with one line under it and a face before it on a bot's page.

**The Mac receipt (operator, #341).** Always a standalone `tap`-high capsule in `panel`,
with the prompt's `hair` edge in `field-edge`, at the bottom center where Chat's prompt
stands. Fit its words up to the prompt's width (`Desk.page`, inset `space-l` each side),
with `space-m` horizontal padding inside. Reserve room under the page's end so its last
content can scroll above the pill. Its bottom margin is `space-l`. The header and Talk
never change. The phone's Projects and Bots receipt capsules have the same fully round
ends as Talk.

**One work row.** A face, its work's name in `body`, and how it stands in `footnote`. On one bot's page no face
is repeated. Parts are small and muted (`footnote`), not bold. In projects, put the underlined number after the title and align the status with the title.
Omit runs, steps, facts and boxed board cards. Needs you uses `PixelMark.dot` and got stuck uses `PixelMark.crack`. Questions are Now rows that open Chat.
A line, one screen pixel, is drawn only between rows that have controls.

**Projects.** The title has linked bot faces beside it, then the first sentence of its `about`. Now, Done, Next,
Files follow, omitting empty parts. Done has three equal columns, `space-xl` apart: the whole after image,
sentence, card number and day; with no image, the sentence takes its place. That item opens the work page. All n is at the
end of the Done, Next and Files line. Next shows `Desk.few` (three) before unfolding. Done's All opens this
project's comparisons, two `Desk.resultPicture` images (332 each), `space-l` apart. At the existing 200-result
factory window it says All without a number; below that All n (operator, #327; pagination is #334).
Underline the inline card numbers in project rows and results on both devices. Each opens the original card.
Put the file's source number just after its name, sharing one hover and selection background with the file.
Offer each version's source card beside its version choice.

**Work and pictures.** A work page links its title’s suffix to the original card and lists its project and bot underneath, with that project's sidebar row
marked. Both apps use labeled chips, including a separate Blocked by link for each prerequisite.
Show the pixelbot and timestamp above each update, Stop beside Now and the author below the request. Finished: result sentence,
pictures, What was tried, Details. A comparison picture opens the shared large viewer, Before or After
above it; arrows change it, Escape or a click beside it closes it without leaving the page or question.
A click on a project's Done thumbnail opens the work instead.

The work-page Stop uses the system's confirmation dialog: the named work, every active run on the card by its bot, then “Bots they asked for help stop too.” “Keep working” is the default and Escape's safe choice. When the list changes, dismiss the stale dialog and show the new list before Stop is available again. It preserves `run.cancel`'s helper cancellation, not a new scope.

**A bot's face** is 32 wide in a row and 16 in a line of words, so its pixels are whole points and it's as large on
every screen. In a row it has `space-s` to the ground's edge all round and `space-m` to the words: work rows use the `lead` column. The sidebar uses 16-point faces in the same column as project icons. The linked faces beside a project's title are 32, each in the middle of its 44 to tap, side by side. In settings, where the
page is about something else, a small one stands on a symbol's tile.

**Under the pointer** a row gets a ground that hangs out 8 at each side, so nothing moves: the text's color at 0.1,
and at 0.18 while it's pressed or chosen. Chat and project symbols fill on selection. What has a ground
of its own gets the same veil in the color of its words. Grounds never touch: a row that touches the next is no
taller than itself. All of it takes 0.12 s. `FORGE_OVER=1` draws a page as if the pointer were over everything.

**Buttons.** At most one in the accent (`AnswerStyle(isFirst:)`), the others gray, and what's rarely needed only its
words, which end where the controls over and under them do. A menu shows what's chosen and two small arrows. A switch is the app's own, with the accent's track while it's
on, so that it's told from one that's off at a glance. Fields stand on the prompt's glass.

**Sheets** are 560 wide with their name at the top and what ends them at the bottom right. A window with no factory
yet asks one thing in a column of 420, in `title2`.

**The sidebar** uses the Mac’s sidebar material behind the window, with a 32% canvas tint and a
neutral shade fading from 13% to 5%. Use solid `panel` for Reduce Transparency or Increase Contrast.
The ideal `Desk.sidebar` width is 240. Chat (⌘1) stays above the scrolling Projects and Bots lists. It opens the factory’s chat
and carries the waiting count. Each project shows its board icon in the iPhone hue, a blue dot when it needs you and its last-used time.
Each pixelbot gets one named row, the lead first. The tooltip gives the current work or purpose.
Quiet projects start folded and quiet pixelbots start expanded. Each list unfolds independently.
Chat, projects, pixelbots and disclosures share a `Desk.tile` icon column, `space-s` before the name,
`space-xs` above and below and `Desk.divide` between rows. The section headings have `space-m` above
and a separate `Desk.button` add control. The factory menu uses native system images for Pause all work
(Resume work while paused), Routines, Used today, Knowledge on this Mac, Settings and other factories.
Use the same popover on both platforms. Align each icon in a fixed leading column.
Keep names aligned with the actions, place status under the name and the selected checkmark at the trailing edge.
At accessibility sizes omit decorative icons so the names have room to wrap. Keep the selection mark.
Use a single scrollable list when there are many factories or the text is large. The local window offers New factory and Dogfood.
Dogfood opens a separate window on the checkout’s own service. Change connection returns to the Mac chooser.
The pause item is absent on an older Mac without factory-pause support. It has no confirmation.

**Bots and Settings.** Bots opens everyone's Now and timeline by day. A pixelbot's page shows its
face, name and purpose above its timeline. On the Mac running the factory, the ellipsis beside the name
opens Memory or About & permissions. The latter shows instructions, skills, rules and model details.
Both pages keep the pixelbot selected in the sidebar. Back returns to that pixelbot.

Settings holds shared controls for the factory model, concurrent work, usage limits,
services and keys, and paired devices. Used today opens from the factory menu. Settings, Memory and
About & permissions have no prompt.

**Routines.** Open the schedule from the factory menu on Mac or More on iPhone. Each row names the
routine, the pixelbot or workflow it starts, and the schedule or event when known. A routine that
stopped after repeated failures says so. Only the Mac hosting routines can change the list or each routine.
Pausing the list preserves each switch. A paired Mac shows the state in words. The iPhone shows
disabled system switches and says where to manage them. The page has no prompt.

**Motion** is `Desk.quick` for the pointer and `Motion.fade` for what comes and goes. With Reduce Motion nothing
moves from its place: only colors and fades stay, and faces stand still.

**Words.** They're "bots". A failure is said where the page would be, with "Try again". Once a read succeeds, an empty page starts where the first row would.
Use a short Headline for what's missing and one muted sentence for the next step or when entries will appear.
Show loading, failure and disconnection separately. A time under a day's name is only the time.

**Deleting** is asked in the system's dialog: "Delete shop?", what goes in numbers, what stays. Cancel is the
default. If it can't be, the title is "Can't delete shop", the words say why and what to do in this window, never a
`forge` command, and the button is "Close". When no answer came to your yes, the title is "Not known yet", the words
say that it may be deleted or not, and the button is "Close" too. ⌘⌫ is for the open project, and does nothing while a
piece of work is open over it.

## Motion

The system's motion, and little of ours. Nothing moves to draw the eye.

| What | How |
|---|---|
| Push, pop, sheet, menu, keyboard | The system's, untouched |
| A change of tab | The page changes at once. The glass capsule settles under the new tab in 0.24 s as its icon grows by 8% and returns. With Reduce Motion both change at once. |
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
| Previous message and To newest | Both appear and disappear immediately. Keep the lane while browsing. Each jump goes directly to its destination regardless of Reduce Motion. A previous message aligns with the measured top when space permits. |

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

- **Words anyone understands.** Whoever holds the phone may never have written code. Where Pixelbots
  speaks, it says what a bot does and what came of it, never how: "is working", "is finished",
  "got stuck", "needs you". No "run", "step", "session", "token", "script", "tool call", "exit
  code" or "#145" for a run. Read a project row's card number after its title or result sentence.
- **A bot's own words stay its own,** whatever they say.
- **An ask's page is exact, not simple.** Its head, its facts and what it covers are the Mac's
  words, letter for letter, so that "qa wants to run a command" reads the same on both, and what
  a machine reads is shown as the machine reads it.
- **Say what it is, then what you can do.** "Your Mac isn't connected. It may be asleep or off,
  or Pixelbots isn't running."
- **What failed is one sentence and a way on:** "developer got stuck: the payment sandbox answered
  503." Then "Try again", or the prompt.
- **A button says what it does:** "Allow once", "Scan the code", "Send again", "Stop". Never "OK",
  "Yes", "Continue" or "Submit".
- **A time is as short as it stays true:** "2 min", "10:42", "yesterday", "12 June".
- **"You" is the person. A bot is "it".** Pixelbots never says "I" or "we".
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
| Runs | Not on the phone |
| Routines | Read-only under More |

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

- Projects empty: “No projects yet. Ask the lead for one in Chat.”
- On iPhone, keep Now above history when idle and show “No bots are working right now.” A filter with no work keeps its face and purpose and names that bot in the message. Only show idle text with current activity and question data.
- An empty project section isn't drawn. A missing result picture isn't an empty project.
- First read: keep the head and dock. After 400 ms use still skeletons in the real rows'
  or pictures' places. Never show part of an image as a result.
- Failed read: keep what's known, state what failed in its place and offer a retry when
  useful. An older Mac that lacks results isn't a project with nothing done.
- Mac away: the reach line, last known content, still faces and tiles. Keep the draft.
  Stop and answers are off. A picture not kept here says it needs the Mac.
- Gone: “This picture is no longer kept.” or “This work isn't here any more.” No
  invented replacement, no Talk button for a missing destination.
- Long: wrap titles, status words, reasons and result sentences. Scroll lists vertically,
  the face strip and Done horizontally. Never shorten an approval.

VoiceOver reads the bot, work, status and any time together. The separate number says “Open card #83”.
A face button says the name, standing and selected state, then “Show this bot's work”
or “Show all bots”. A result tile reads the sentence and “Opens the work”, then the card link and date.
A picture button says “Before, open picture” or “After, open picture”. The whole picture
announces its side and position; moving between sides and closing have accessible actions.
Returning restores focus to what opened it. The tabs say “Chat, 3”, “Projects”, “Bots”,
with their selected traits. Talk announces where the draft begins.

Use the system's navigation, scrolling, paging and dismissal. No added haptic for Talk,
filtering or viewing pictures. With Reduce Motion, faces and tiles rest, and changes of
selection or picture use a fade rather than movement.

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
- **Contrast:** the table under [Colors](#colors). No text is set at less than 4.5 to 1 but a
  control that's off.
- **Color is never alone:** a state has a mark and a word, or for "working" on the Mac a mark that no other state has, a change has "+" and "−", a link is
  underlined, a refusal has `crack` and words.
- **Tap areas:** at least 44 by 44, with at least 8 between two. Where a mark is smaller (the
  prompt's discs, a picture's remove button) the area around it is still 44. The prompt's two
  buttons have the text between them. Inline card references in a title use the
  underlined text itself for touch and a 44-point VoiceOver frame. The rest of a tile,
  including the date, padding and empty space, opens its result.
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

A card's text begins, on its first piece only, with who wrote it, as one element: "What the card asks for, written by you", "What the card asks for, written by lead", "What the card asks for, written by someone". Then its paragraphs are read as they're written. That element is a heading of level 1, so the rotor goes from the card to its text. A heading in a text, a table's head too, is level 2, whatever it says. The line under the text is hidden.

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

- Don't use the accent for anything but the count of what waits for you and what you send, and
  never for a word.
- Don't make one answer of an ask bigger, brighter, nearer or earlier than it has to be, and
  never give it the accent or a swipe.
- Don't put a bot's words outside the box of an ask, or Pixelbots’ inside it.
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
