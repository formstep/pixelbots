# Design: Forge for iPhone

How the iPhone app looks, exact enough to build from. It's the designer's file
(`ios-designer`), and it's kept true: when a screen changes, this file and the mockups change in
the same commit.

- What the app is for: [PRODUCT.md](PRODUCT.md). What each screen does and says:
  [docs/spec-ios.md](../../docs/spec-ios.md). On a word, the spec holds; on a look, this file.
- The mockups: [docs/design/ios/](../../docs/design/ios/README.md), one HTML page for each screen
  and state over one stylesheet, [ios.css](../../docs/design/ios/ios.css). **Every name in this
  file is a name in that stylesheet:** a color is a variable (`--canvas`), a text style a class
  (`.body`), a space a variable (`--space-m`), a component a class (`.row`).
- The terminal's look: [DESIGN.md](../../DESIGN.md) at the root. The two share the accent, what a
  color means, each bot's hue and spark, the state words and the facts' names. Change one of
  those in both files or in neither.

A mockup is a drawing in a browser. It proves a layout, not the app. Apple's own parts in it (the
status bar, the top bar's glass, sheets, menus, switches, the keyboard, the lock screen) are
stand-ins: build them with the system's controls and never from a mockup's numbers. The prompt
and the tabs under it are ours, and are built as drawn.

## The idea

**A quiet page you can write from, with an amber mark where you're needed.**

1. **One ground, three greys, one accent.** A screen is near-white and grey text on a neutral
   ground. Amber is yours: the mark of what waits for you, and the send button when it's ready.
2. **You write from where you are.** A prompt stands at the foot of every screen, over the tabs.
   The app is a team to talk to, not a list to read.
3. **The color is in the mark, not in the word.** An amber tray, then "asks you" in near
   white. A green dot, then "working" in grey.
4. **iOS decides the structure.** The navigation stack, sheets, menus, swipe back, the keyboard,
   text styles and the system's own buttons are the system's. The app draws only what iOS has no part for, and
   the dock.
5. **Room instead of lines.** A row is text on the canvas, 70 high, with nothing under it and no
   arrow. A filled surface means "you act here" or "a machine reads this".
6. **One rhythm for every list:** the page's name, muted labels, and the same row.
7. **Whose words they are is seen at a glance.** Yours are in a bubble at the trailing edge. A
   bot's are plain text at full width. Forge's are small and muted. In an ask, what isn't Forge's
   is in the box.
8. **A thing is said once.** No count stands over a list that shows it. No label names what the
   row or the page's name already says.
9. **An ask is the most careful screen.** Whole, exact, in reading order, with the answers after
   it and neither one easier than the other.

Taken from the Claude app, as ideas only: a prompt over tabs that are symbols alone, neutral
greys, few weights, generous rows, your words in a bubble and the reply as plain text, and, as
Onur asked on 2026-12-25, type of its kind: a warm sans for the interface and a book serif for
what's read. Not taken: its mark, its orange, its own typefaces, its icons, its words.

## Color

A color is a role. Code and mockups use the role's name, never a hex value. The ground, the greys
and the text are this app's own: the terminal's blue black isn't used here. The accent, the bots'
hues and what each color means are the terminal's. The light values keep each role's hue and pass
the contrast below.

| Role | Dark | Light | What it's for |
|---|---|---|---|
| `canvas` | `#181818` | `#F6F6F6` | The ground of every screen. The box inside an ask |
| `panel` | `#232323` | `#EBEBEB` | A sheet, your bubble, an ask's notice, a code block, the chip behind code in a line |
| `raised` | `#2E2E2E` | `#DFDFDF` | The capsule of the chosen tab, the prompt's discs, a button or a choice, a picture's ground, a skeleton |
| `field` | `#101010` | `#FFFFFF` | The prompt |
| `field-edge` | white at 24% | black at 18% | The prompt's outline |
| `edge` | `#707070` | `#7A7A7A` | An outline that must be seen: "Answer in words", the field for the pairing code |
| `text` | `#EDEDED` | `#1A1A1A` | Names, titles, what a bot or you wrote, a button's label, "asks you", the chosen tab, an unread dot |
| `muted` | `#9C9C9C` | `#5C5C5C` | Second lines, labels, times, fact names, Forge's lines, the prompt's hint, the other tabs |
| `accent-fill` | `#D9A55B` | `#B8791F` | Amber: the tray, the send button when it's ready, a first-run button |
| `on-accent` | `#181818` | `#1A1A1A` | Text and symbols on `accent-fill` |
| `good` | `#86C79A` | `#1B6E3F` | The mark of "working", an added line |
| `bad` | `#E39187` | `#AD3527` | The mark of "stopped", a warning's mark, Stop's square, a removed line, "Forget this Mac" |
| `bad-soft` | `#C79A94` | `#854F49` | Red taken halfway to grey: the mark of what failed or was refused, wherever it stands |
| `bot-sky` | `#7FB4E0` | `#1B659F` | A bot's hue, for its spark and its name over a message |
| `bot-violet` | `#B79BE8` | `#6646BC` | |
| `bot-teal` | `#6FC7C1` | `#15716A` | |
| `bot-rose` | `#E59BC0` | `#A83671` | |
| `bot-lime` | `#B5C86A` | `#566810` | |
| `bot-orchid` | `#D97FD9` | `#972F97` | |
| `mark-link` | `#7FB4E0` | `#1B659F` | A link in a bot's Markdown, underlined |
| `code-keyword`, `code-name`, `code-string`, `code-number` | `#BE9CEC` `#8FB8F0` `#C6CF92` `#DFA8CC` | `#7440BC` `#215DA8` `#596412` `#A13D79` | A code block's colors |
| `stage`, `on-stage` | `#000000`, `#F6F6F8` | the same | The ground behind a picture shown whole, and text on it |

**What a color means, and it means only that:**

- **Amber is the person's.** The tray of what waits for you, and the send button when there's
  something to send. Besides those it has two places, as the spec's §2 lists them: the one
  forward button of a first-run screen, and a switch that's on (the system's switch, tinted
  `accent-fill`). It never colors a word, a tab, a link, a title, the cursor or a decoration.
  **An answer of an ask is never amber.**
- **Green is "working" and "added". Red is "stopped", a warning and "removed".** What failed or
  was refused has the softer red, and says so in words. Each
  always stands beside a word. In a status only the mark has the color.
- **A bot's hue belongs to its spark and to its name over a message.** Never to its
  words, a row's background or a button. No bot's hue is close to amber.
- **The link and code colors belong to a bot's Markdown.** They never appear in an ask: an ask's
  text is drawn as it is.

**Contrast, measured** with WCAG's formula by
[contrast.py](../../forge/skills/ios-design/references/contrast.py), which reads the
stylesheet. Run it after any change to a color. Text needs 4.5 to 1; an outline or a symbol that
must be seen needs 3 to 1.

| Role | Dark on canvas | Dark on panel | Light on canvas | Light on panel |
|---|---|---|---|---|
| `text` | 15.17 | 13.42 | 16.10 | 14.60 |
| `muted` | 6.47 | 5.72 | 6.19 | 5.61 |
| `good` | 9.00 | 7.97 | 5.80 | 5.26 |
| `bad` | 7.33 | 6.49 | 5.86 | 5.31 |
| `bad-soft` | 7.17 | 6.35 | 6.05 | 5.48 |
| `bot-sky` | 8.04 | 7.12 | 5.70 | 5.17 |
| `bot-violet` | 7.50 | 6.64 | 6.14 | 5.56 |
| `bot-teal` | 8.98 | 7.94 | 5.39 | 4.89 |
| `bot-rose` | 8.27 | 7.32 | 5.66 | 5.13 |
| `bot-lime` | 9.67 | 8.56 | 5.74 | 5.21 |
| `bot-orchid` | 6.75 | 5.98 | 6.13 | 5.56 |
| `mark-link` | 8.04 | 7.12 | 5.70 | 5.17 |
| `code-keyword` | 7.74 | 6.85 | 6.07 | 5.50 |
| `code-name` | 8.69 | 7.70 | 6.08 | 5.51 |
| `code-string` | 10.77 | 9.54 | 5.97 | 5.41 |
| `code-number` | 8.97 | 7.94 | 5.62 | 5.09 |
| `edge` (needs 3) | 3.59 | 3.17 | 3.97 | 3.60 |
| `accent-fill` as a mark (needs 3) | 8.02 | 7.10 | 3.35 | 3.04 |

| On another ground | Dark | Light |
|---|---|---|
| `text` on `raised` | 11.60 | 13.06 |
| `muted` on `raised` | 4.95 | 5.02 |
| `text` on `field` | 16.25 | 17.40 |
| `muted` on `field` | 6.93 | 6.69 |
| `on-accent` on `accent-fill` | 8.02 | 4.80 |
| `on-stage` on `stage` | 19.46 | 19.46 |

- **Only `text` and `muted` go on `raised`.** `bot-teal` falls to 4.37 there in light. "Forget"
  and the like stand on the canvas or a panel.
- **`accent-fill` is for marks and fills, never for a word:** in light it measures 3.35.
- **`field-edge` isn't needed to find the prompt:** its hint and its two discs are seen without it.
- **A control that's off** is the same control at 40% and is exempt, as a disabled control is. The
  send button with nothing to send isn't dimmed: its arrow is `muted` on `raised`.

**Increase Contrast:** not designed yet. Until it is, the app takes the system's behavior for its
own controls and keeps these values. It's listed under [Not settled](#not-settled).

## Type

Three faces, by the system's text styles, so every size follows Dynamic Type. No size is written
as a number in a view.

- **Figtree** (`--sans`) for everything Forge or a person says: rows, labels, bars, buttons, the
  prompt. It's a file of the app, under the SIL Open Font License 1.1, which lies beside it in
  `Packages/ForgeKit/Sources/ForgeUI/Fonts/Figtree`: `Figtree[wght].ttf` as Google Fonts has it
  at commit `ba5b6e57`, unchanged. Set with `Font.custom(_:size:relativeTo:)` at the style's size
  at Large, so it grows as the style does. With Bold Text each weight is the next heavier one.
- **New York** (`--serif`), the system's serif (`.serif` design), for a page's name and for what's
  read at length (`.reading`): a project's instructions, a bot's reply.
- **The system's monospaced face** (`--mono`, `.monospaced` design) for what a machine reads: a
  command, a path, a branch, code, a change. The sparks are Menlo ([Sparks](#sparks)).

What the system draws stays San Francisco: a menu's rows, the back button's menu, the keyboard, a
confirmation.

| Style (class) | At "Large" | Weight | Used for |
|---|---|---|---|
| Large Title (`.largetitle`) | 34/41 | bold | Nothing but the six digits of pairing, monospaced |
| Title 1 (`.title1`) | 28/34 | bold | The one line of the welcome screen |
| Title 2 (`.title2`, `.page-name`) | 22/28 | bold | Serif. A page's name: Projects, Factory. The one line of a screen that stands alone. A bot's name on its page |
| Title 3 (`.title3`) | 20/25 | semibold | An ask's head. Nothing else |
| Headline (`.headline`) | 17/22 | semibold | A bar's title. A card's title at the top of its chat. A button's label |
| Body (`.body`) | 17/22 | regular | A row's first line. A section label, muted. The prompt. What you wrote, at 24 a line. What's in an ask's box |
| Reading (`.reading`) | 17/24 | regular | Serif. A project's instructions in their sheet. What a bot wrote in a chat |
| Callout (`.callout`) | 16/21 | regular | A command in an ask, monospaced |
| Subheadline (`.subheadline`) | 15/20 | regular | A row's second line. Facts. A status. A fold. What sending starts. A text button (semibold) |
| Footnote (`.footnote`) | 13/18 | regular | A day. Forge's line in a chat. Under the answers. A code block and a change, monospaced |
| Caption 1 (`.caption`) | 12/16 | regular | "no longer kept" in a picture's place. Nothing else |

Sizes are Apple's, read from
[Typography](https://developer.apple.com/design/human-interface-guidelines/typography) on
2026-12-24, which also gives the sizes the mockups use for `data-size` `xxxl`, `ax3` and `ax5`.

- **Three weights:** regular, semibold, and bold for Title 1, Title 2 and Large Title: the faces
  `Figtree-Regular`, `-SemiBold` and `-Bold` of the one file (`-SemiBold`, `-Bold` and
  `-ExtraBold` with Bold Text). A name in a
  list is regular: its place and its spark set it apart. Semibold is for a bar's title, a button,
  a text button, a bot's name over a message, and the bot you name with @. Never a whole
  paragraph.
- **Sentence case** for every label, button and page's name: "Allow once", "Scan the code".
- **Lower case stays lower case** where it's the Mac's own word: a bot's name (`developer`), a
  project (`csv-export`), a state (`working`, `asks you`), a fact's name (`covers`). This is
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
| `lead` | 20 | The column of a row's spark or symbol: one cell. It grows with the text (24, 32, 38) |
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
  sparks. A row's text starts at `margin + lead + space-m`, which is 52, and every row of a list
  with leads does. The dock and the top bar's buttons stand 4 further out, as their round ends
  look set in.
- **No line under a row and no line between groups.** The room does it.
- **No shadow, and no glass of ours.** Depth is the system's: a sheet over a dimmed screen, glass
  under the top bar's buttons. The prompt is solid.
- **No border around a group, no card around a row, no color stripe at a side.**

## Layout

- **Upright, 375 to 440 points wide.** The mockups are checked at 375, 393, 402 and 440.
  Nothing has a fixed width but a picture's thumbnail. Everything else fills from `margin` to
  `margin`.
- **The safe area is the system's.** The mockups assume 59 points at the top on a 393 wide
  phone, 62 on 402 and 20 on 375, which has no island and no home indicator. Those three numbers
  are the mockups' guesses. Never write them in code.
- **Reading order is the layout.** A screen is one column. Two columns exist only as a row's
  lead, text and trailing part, and as the facts' names and values.
- **A list starts at the top.** In a chat the newest is last. One that fits between the bar and the
  dock starts at the top, whoever works on it, with what waits right after its last message; the
  room left over is at the foot. A longer one opens at its newest line; Travis's, while something
  waits, as [What waits](#what-waits-waits) says.
- **Four depths, no more, down from a tab:** its first screen, what a row opens, what that opens (a
  project's chat or a card), and a sheet. A link in a chat and a row of a run open on the tab you're on.
- **Travis's chat is only ever his tab's first screen.** Whatever opens it, the Waiting mark, a line, a
  run's row or a notification, goes to his tab. The tab you left stays as it was.

## Bars and materials

Glass is the system's and belongs to the layer you steer with, never to content
([Materials](https://developer.apple.com/design/human-interface-guidelines/materials)). It's
under the top bar's buttons, sheets and menus. The app adds none of its own.

**The top bar** is the system's toolbar. The system's large title isn't used.

| Screen | Leading | Middle | Trailing |
|---|---|---|---|
| A tab's first screen | The factory's name with `caret-down`: a menu of factories, then Settings | Travis's tab: his spark and name, as his chat has no page's name. The others: nothing, the page says its own | The Waiting mark. In Travis's chat only while what waits is out of view |
| A pushed screen | The system's back button, symbol only | A project and its chat: `hash` and its name. A card: its number, `#61`. A list: its name. A bot, a run: nothing, the page's own head says it | The Waiting mark |
| A sheet | One button: `xmark` | A project's name over its instructions, in Headline as a pushed screen's. An ask has none | Nothing |
| A picture, whole | `xmark` | Nothing | `square.and.arrow.up` |

- **The Waiting mark** is `tray` in `accent-fill` and the count in `text`, on the system's
  glass button. It's on every screen that isn't a sheet or first run. It goes to Travis's tab, with the
  newest item open. With nothing waiting, it isn't there. In Travis's chat it's there only once you've
  scrolled what waits out of view, and brings you down to it. It's the only amber in a bar.
- **Asks in another factory** are a small grey `tray` after the factory's name (`.elsewhere`), 13 points
  wide, in `muted`. It's the sign of an ask, and grey as it isn't about what's shown. Not a
  dot, which says "something new" everywhere else in the app, and not amber: the amber one beside it
  counts this factory's. It has to be there, as the Mac sends no notification while the app is in front.
- **On Travis's tab the bar holds three things.** His name stays in the middle and whole; the factory's
  name gives way and ends in "…".

**The dock** (`.dock`) stands at the foot of every screen but a sheet, first run, the lock and a
whole picture: [the prompt](#the-prompt-dock-field), `space-m` under it the three tabs.

- **The tabs** (`.tabs`) are three symbols without words, bar, glass or line: Travis, Projects, Factory.
  Each is 64 by 44, `space-l` apart, centered. The chosen one is in `text` on a capsule of `raised`, and
  filled if its symbol has a filled form; the others are in `muted`. None is amber.
- **Travis's tab is his spark** (`.tab .spark`), in the tabs' greys and never in his hue: his place is
  him, and it's the terminal's `✹ Travis`. It's the lead's own character, so another factory's tab has
  another. It's set at 30, at every text size, its middle level with the other symbols', and it never
  turns. Before the lead is known, and in a factory without one, it's the two bubbles.
- **One dot is allowed in the tabs** (`.tab .unread`): 8 across in `text`, at the upper right of Travis's
  spark, when he wrote something you haven't seen and you're on another tab. What waits has no sign here:
  the Waiting mark has it. A project's dot is on its row.
- **They're ours and not Apple's tab bar.** The person gains a place to write from wherever they
  are, with the tabs still in reach in a chat, and loses nothing iOS gave them. So the app builds
  what Apple's bar gives:
  - VoiceOver reads them as a tab bar: "Travis, selected, tab, 1 of 3" (`.isTabBar`, `.isSelected`), and
    "Travis, new messages, tab, 1 of 3".
  - A long press at the accessibility sizes shows the large symbol with its word
    (`accessibilityShowsLargeContentViewer`).
  - Each is 44 high to tap.
  - A tap on the chosen one goes to the tab's first screen, and there to its top; in Travis's chat, to its
    end. Each tab keeps its place while you're in another.
- **With the keyboard up the tabs are gone** and the prompt stands `space-s` over the keyboard.
- **The symbols don't grow with the text,** as a tab bar's don't. The prompt does.
- **The chosen tab changes at once:** the capsule doesn't slide.
- **The tabs stand on the system's safe area** (`--foot`, 34 on the drawn phones), or `space-s` over the screen's edge on a phone
  without one.
- **A tap on the chosen tab** from a pushed screen goes to the first screen where you left it; the
  next tap goes to its top.

**What comes over a screen:**

- **A sheet** is the system's, with the grabber, on `panel`. It closes with its button or a
  swipe down. Never two sheets at once.
- **A sheet is as tall as what it holds:** never shorter than the system's medium detent, never
  taller than its large one, where it scrolls. So a short ask doesn't leave half a screen empty,
  its answers sit near the thumb, and the screen it came from shows above it, dimmed. The height
  follows the content when the content changes (an ask that changed, a larger text size). Built
  with `presentationDetents` on a measured height. The height follows a change of
  text size (seen in the Simulator, card #151). A sheet that isn't at its full height stands in from
  the screen's sides, and the system draws all of it about 4% smaller: that's iOS's, and nothing to
  correct.
- **A menu** is the system's `Menu`. In the factory menu a row's subtitle says "4 wait for you", or
  why the factory isn't loaded, with `exclamationmark`. The chosen one has the check.
  **A confirmation** ("Stop ops's run?") is the system's `confirmationDialog`. It's attached to what
  was tapped: for a link, the paragraph, list item or table cell that holds it. The app has no alert
  for an error: an error stands where it happened.

**Where content scrolls under the top bar and the dock** it fades into the canvas. What the fades
must do; on the tabs' first screens the app draws them and the system's scroll edge effect is off.
At the top: solid to the lower edge of the bar, or of the reach line under it, and clear `space-l`
below. Over the dock: solid `space-s` above it, clear at `space-2xl`:

- **At the top,** nothing shows through behind the bar's title or between its buttons. What
  scrolls away is gone by the bar's lower edge. The fade comes with the scrolling. While the list
  rests at its top there's none, so a first line right under the bar has its whole color. Once the
  list has scrolled `space-l`, the fade is whole.
- **Over the dock,** what scrolls is gone before the prompt begins, however tall the prompt has
  grown and also with a line over it. No part of a line stands at the prompt's edge, and nothing
  shows beside or under the prompt and the tabs.
- **When the prompt has grown so tall** that less than one `line` is left clear between the two
  fades (the free height less `space-l` and `space-2xl`), nothing of the list shows there: it's
  plain canvas. A drag on it still closes the keyboard.
- **A list's last line** can be scrolled `space-2xl` clear of the dock.
- **With Reduce Transparency** both are solid.

## Symbols

One family of icons, **Phosphor** (version 2.1.2, MIT License), in two cuts of one weight: Bold
for lines, Fill for the same shapes filled. They're Phosphor's own two icon fonts, in the package
beside their license (`Sources/ForgeUI/Fonts/Phosphor`), so an icon is a character: it takes a
color, grows with the text beside it and stands in a line of words. Never a picture file. The
tabs and the prompt's discs have a fixed size. Below, a name is Phosphor's, and `-fill` says the
filled cut. What the system draws itself keeps the system's SF Symbols: the back button, a
sheet's close button, a menu's rows, the share sheet, Face ID and Touch ID.

The mockups were drawn before, with SF Symbols' shapes as masks in classes named after those
(`.sym-chevron-right`, `.sym-xmark`, `.sym-building-2`). Their class names and shapes are the
old ones; the table says what the app draws. Only what waits for you is
Phosphor's there too, a tray, in the class still named `.sym-diamond-fill`: Onur chose it on
2026-12-25, as a diamond doesn't say that something waits.

| Use | Icon |
|---|---|
| Tab: Travis | his spark, a character and no icon ([Sparks](#sparks)) |
| Tab: the lead before it's known, chosen and not | `chats-fill`, `chats` |
| A project's chat, on its page | `chats` |
| Tab: Projects, chosen and not | `kanban-fill`, `kanban` |
| Tab: Factory, chosen and not | `factory-fill`, `factory` |
| The Waiting mark, an ask's head, "asks you", an ask's notice, an item that waits | `tray` |
| Working, queued | `circle-fill` |
| Quiet | `circle` |
| Done, "answered" | `check` |
| Failed, refused, not sent, a read that failed | `warning-circle` |
| Taking a picture off a message | `x` |
| Stopped, interrupted, paused, the Stop button | `stop-fill` |
| A warning in an ask, the day's tokens used up | `exclamation-mark` |
| A row that opens something | `caret-right` |
| A menu's button | `caret-down` |
| A fold, closed and open | `caret-right`, `caret-down` |
| A project, in a bar's title and before its row | `hash` |
| A card without a bot | `circle-dashed` |
| Send | `arrow-up` |
| To the newest message | `arrow-down` |
| Add a picture | `plus` |
| A picture that's no longer kept | `image` |
| Answer on the Mac, answered on the Mac | `laptop` |
| The Mac isn't connected | `moon-fill` |
| The relay isn't answering | `cloud-slash` |
| This phone is offline | `wifi-slash` |
| Too much was sent at once | `clock` |
| Scan the code | `qr-code` |
| Encrypted | `lock-fill` |
| Try again | `arrow-clockwise` |

| The system's own | SF Symbol |
|---|---|
| Back | `chevron.left` |
| Closing a sheet or a picture shown whole | `xmark` |
| A menu: Settings, a factory with a problem, the chosen factory | `gearshape`, `exclamationmark`, `checkmark` |
| A menu: Photo Library, Take Photo, Paste (the pairing code) | `photo`, `camera`, `doc.on.clipboard` |
| Share a picture | `square.and.arrow.up` |
| An answer that's signed | `faceid`, or `touchid` on a phone with Touch ID |

- **One weight:** Bold, whose line is as heavy as the semibold words and the bold sparks beside
  it. A lighter cut looks thinner than they do. No icon is drawn in another weight.
- **One square:** every icon is drawn in Phosphor's square, and the font puts the middle of that
  square at one height. Its size is a share of the text's beside it, by what it is: a mark of a
  state is smaller than a picture (`Symbol.share`), and in a row's lead a share of the spark's
  (`Symbol.leadShare`).
- **A tab is filled when it's chosen** and an outline when it isn't, in the same shape. Elsewhere
  the line form, except the marks of a state, which are filled so they read at a small size.
- **Factory is a factory, not gears:** without a word under them, gears read as Settings.
- **What failed has a ring with an exclamation mark in `bad-soft`, and not a red cross.** One
  mark in one color wherever it stands: before a row under "Needs a look", on a read that
  failed, as the state "failed" of a card or a run, on a failed step, before a refusal. A red
  cross read as an alarm. The color is quiet, so the words carry it: each of these places says
  "failed" or what went wrong, in `text`, and VoiceOver reads those words. A refusal's words
  are `text` too, not red: one soft mark, then plain words. A warning is another thing:
  `exclamation-mark` has no ring, is `bad`, and stands in a sentence that warns before
  something happens.
- **An icon never stands alone** where it carries meaning: a word is beside it. The exceptions
  are the tabs, whose page says its name, the dashed ring, whose row says who it's for or "no bot
  yet", and the buttons to go back, close, share, send and add. Each has a VoiceOver label.

### Sparks

A bot's spark is the terminal's: one of twelve characters, picked from the bot's id by the rule
in `crates/forge/src/tui/view/avatar.rs`, in the hue that rule gives it. The app works both out
as the Mac does (the spec's §8.8) and never picks its own. In the made-up factory of the
mockups: Travis, who leads, `✹` sky, developer `✢` lime, designer `❋` violet, reviewer `✽` orchid, qa `✺`
teal, ops `✷` rose.

**It's drawn as the terminal draws it: a bold character in a monospaced cell** (`.spark`), not as
an icon. The face is Menlo Bold (`--spark`), which has all twelve characters on a Mac and
on iOS (read from the Simulator on 2026-12-24). The app's tests look each one up.

- **In a list** it's the row's lead: one cell, `lead` wide, at the left margin, centered on the
  row's first line. The character is set at `--lead-size`: 30, 36, 48 and 56 at Large, xxxLarge,
  AX3 and AX5. It grows less than the text, so that names keep their room.
- **Beside a name in running text** (a chat's title, over a message, the line over the prompt)
  it's 1.4 times the text's size, since Menlo draws these characters small in their cell.
- **The spark says who, the second line says what.** Queued, interrupted and asking don't change
  it. The terminal's cells for dots and badges either side aren't used here.
- **A working bot's spark spins in a list:** the terminal's eight frames, `✢ ✶ ✻ ✽ ✻ ✶ ✢ ·`, one
  every 220 ms, so a turn takes 1.76 s. Each frame replaces the last with no fade. A mockup shows
  the frame `✶`. Beside a name it's still, but over a reply being written it spins.
- **It stands still, as the bot's own character,** with Reduce Motion, and while the Mac isn't
  reached: a turning spark says "now", and nobody knows.
- **A bot the factory no longer has** is `·` in `muted`.
- **A project's lead is `hash`,** the icon its name has in a bar, at half of `--lead-size`, in
  `muted` (`.spark.place` in the mockups, which draw it as a character).
- **In the tabs** the lead's spark is the tab's symbol, in grey ([the dock](#bars-and-materials)).
- **Always beside the bot's name,** in a row whose second line has it, or as the lead's tab, so the hue never carries
  who it is. VoiceOver skips the spark.

## Components

Each is named as its class. "Built on" is the system control it's made from.

### Row (`.row`)

The one line of every list. Built on a `List` row without separators
or a `Button` in a `LazyVStack`.

- **Parts:** lead (`.row-lead`, `lead` wide and centered on the first line: a spark, a project's
  `hash`, or an icon at its share of `--lead-size`), main (`.row-title` in Body over `.row-sub` in
  Subheadline, muted, `space-xs` between), tail (`.row-tail`: an unread dot, a count). At the
  accessibility sizes a count goes under the text; an unread dot, which says nothing on a line
  of its own, stays at the end of the first line.
- **A lead without a bot:** a card for you, for Forge or for a word the app doesn't know has
  `circle-dashed`, and its second line says who. A line of the Factory tab that starts a workflow,
  or has no bot, has an empty lead; its text stays where every row's is.
- **Size:** `space-m` above and below: 70 high with two lines, 46 with one.
- **A row is one button.** The whole row is tapped, and it has one job. A row never holds a
  second control.
- **No arrow.** Rows open things; that's what a list is. `caret-right` stands only where rows
  that open something are mixed with one that doesn't: Routines and Runs beside Tokens today.
- **A time stands on the second line,** after " · ", so that a title has the whole width.
- **The first line:** a bot's or a project's name is one line. A card's title wraps whole. A line
  of the Factory tab takes two lines at most (`.two`) and the row opens the rest.
- **A project's chat is the first row of its page:** "Chat" with `chats` in the
  lead, and under it how the newest message there begins (`.row-sub.begins`): who wrote it, "Travis: I put
  it on #61.", in `muted` on one line, three at the accessibility sizes. Yours begins with "You:". An ask
  that arose in the chat itself and on no card is "asks you" there instead. With nothing said yet the row
  is "Chat" alone. The unread dot stands at its end.
- **A project's second line** is "asks you" with its mark if something in it waits, then "3 cards
  left". With no card left it's how its instructions begin. The quiet projects are one line at the
  list's end, "4 quiet" (`.show-more.in-list`), which opens a page of them. If the last one wakes
  while that page is open, it says "No project is quiet now." and stays.
- **A project with nothing to say** (no card left, no instructions, nothing that asks) is one
  line, 46 high.
- **Before the lead's name is known** he's "the lead": "Ask the lead · @ another bot", "from the
  lead's chat". In a factory without a lead the first tab is "#all" and the prompt says "Name a bot with
  @". Alone in a bar's title it's "The lead", without a spark.
- **Unread** is an 8 point dot in `text` at the trailing edge. It isn't amber: unread isn't "waits
  for you".
- **Without leads** (`.no-lead`, for a whole group) the text starts at `margin`.
- **States:** pressed is the system's highlight. Not connected changes nothing in a row but the
  minutes, which go, and a working spark, which stops.
- **Largest sizes:** the tail goes under the text, `space-xs` below it, and every line
  wraps.

### Page name (`.page-name`) and section label (`.section-label`)

- **A page's name** starts the first screens of Projects and Factory: Title 2, in the page, `space-m` over it and
  `space-s` under it. It scrolls away with the list. The tabs have no words, so nothing else says
  it. Travis's chat, a project and a card have theirs in the bar.
- **A section label** names a part of a list: a column of a project's cards with its count, a group
  of the Factory tab. Body, regular, muted, sentence case, `space-2xl` above and `space-xs` below;
  `space-m` above when it's the first thing under the page's name. It's as large as the rows
  under it and starts at `margin`, left of their text. There's one level of label, never two.
- **A column with no cards** is its label alone, with 0.
- **Backlog and Done show five cards,** then "Show all 23", so that what's going on isn't under what isn't:
  the backlog's first five, done's newest. A card that asks you, or is finished and waits for your word,
  is never behind that line. In a column that acts as done, a run that completed says nothing: the column does.

### Status (`.status`)

A mark and a word, always both, in Subheadline. The pairs are the terminal's and the spec's
(§4.9). Only the mark has the color.

| State | Mark | Its color | Word | Its color |
|---|---|---|---|---|
| Asks you | `tray` | `accent-fill` | asks you | `text` |
| Finished, or its work didn't come in twice in a row: a card that waits for your word | `tray` | `accent-fill` | finished, didn't come in | `text` |
| Working | `circle-fill` | `good` | working | `muted` |
| Queued | `circle-fill` | `muted` | queued | `muted` |
| Done | `check` | `muted` | done | `muted` |
| Failed | `warning-circle` | `bad-soft` | failed | `text` |
| Stopped, interrupted, paused, not started | `stop-fill` | `bad` | the state's word | `text` |
| Quiet | none | | the bot's role in its place | `muted` |
| A word the app doesn't know | none | | the word as sent | `muted` |

What follows a state on the same line is joined with " · " in muted: "asks you · to run a
command", "working · 2 min". A round or square mark is set out by the room its symbol has inside,
so that it starts where text would. A mark's middle is the middle of the small letters beside it (half
the x-height over the line they stand on), to within half a point. The mark never parts from the
first word of its state: where they don't fit on a line, both go to the next. "asks you" is held whole with its mark. A longer
state may wrap between its later words ("Claude Code" / "doesn't start"), never inside a word, and
is never shortened.

### Reach line (`.reach`)

Says the Mac can't be reached. First thing under the top bar, on every screen and sheet, over the
page's name and the content, which stays as it stood. Built on a plain view, not a banner that
slides.

- **It has a row's shape:** a symbol in the lead's column in `text` (`moon-fill`, `cloud-slash`,
  `wifi-slash`, `clock`), what's wrong in Body, and under it in Subheadline, muted, how old the
  screen is. No fill and no line.
- **It stays under the bar while the list scrolls,** as it holds for all of it. In a chat the messages
  fade out under it, and under a failure there, as they do under the bar.
- **At the accessibility sizes** it would fill the screen. In a list it scrolls with the rows. A chat
  opens at its end, where a line that scrolls is out of sight, so there its first line stays under the
  bar with `caret-right` at the trailing edge, and a tap opens the rest as a fold does. VoiceOver
  reads all of it either way.
- **Words:** the spec's §4.3, whole, folded only as above.
- **Nothing ever says "connected".** When the line is gone, the Mac is reached.
- **It isn't red.** Being away from the Mac is ordinary.

### Empty line (`.empty`), failure (`.failure`), skeleton (`.skeleton`)

- **Empty:** one sentence in Body, muted, where the list would start. No picture and no button:
  the prompt is right under it.
- **Failure:** `warning-circle` in `bad-soft` in the lead's column, the Mac's words in Subheadline `text`, and
  "Try again" as a text button at the trailing edge when trying again can help. It stands where
  the thing would be: on a tab, under the page's name and over the rows that are still shown; in a project, under
  its Chat row; in a chat, under the bar.
  Never a dialog. At the accessibility sizes "Try again" goes under the words, `space-m` below
  them. When the Mac answered and the app can't read it, the words are "This app can't read what your Mac
  answered."; "Your Mac didn't answer." is only for no answer in time.
- **Skeleton:** three still rows in `raised`, of the list's own shape and height (in Travis's chat without
  leads, at its end, where the newest message will stand), shown only when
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
| Your message | `.mine` and `.bubble` | Body on `panel`, `r-bubble`, at the trailing edge, at most 80% wide |
| Under your message | `.under` | Footnote, muted: "Not sent yet". A refusal in `text` after `warning-circle` in `bad-soft`, which stands on its first line, then "Send again" and "Delete" on the next. Where these two don't fit side by side they stack, `space-s` apart |
| A bot's message | `.says` | Reading, full width, no bubble. `.who` over it, in every chat: spark, name in the bot's hue (Subheadline semibold), time muted |
| What a bot did | `.fold` | 44 high to tap. `caret-right`, "read 3 files, ran 1 command"; Subheadline, muted. What failed is counted last: "ran 2 commands, 1 failed". Open: `caret-down`, and under it `.steps`, one line each: its verb, and what it acted on in the monospaced face. The verbs start at `margin + lead`; a failed step's `warning-circle`, in `bad-soft`, hangs before its verb |
| Forge's line about a card, in its project | `.card-line` in `.card-lines` | One line in Subheadline, muted: the card and its state as a [status](#status-status), " · ", the bot. Under it how its bot's last words begin, Body, two lines at most. `space-2xl` apart. The whole entry opens the card |
| Forge's line when instructions change | `.card-line` | "instructions changed", and under it each line that went or came after "−" or "+", two at most. Opens the instructions |
| Forge's other lines | `.forge-line` | Footnote, muted, with the state's mark if there's one: "stopped · you stopped it at 10:46" |
| A bot's Markdown | `.md-heading`, `code`, `a`, `ul`, `.table` | A heading is Reading, semibold, in `text`: New York, as the words under it. A table is Subheadline, in Figtree, which has no italic here, so a word in italics stands upright in a table; a cell one line unless it's wider than the screen's text. A table wider than the screen runs to the screen's edge and scrolls sideways by itself. Bullets are muted and hang. Code in a line is monospaced on a chip of `panel`. A link is `mark-link`, underlined |
| A code block | `.code-block` | Footnote monospaced on `panel`, `r-box`, no outline, its language in muted over it. It wraps, and where a line goes on it's set in by two characters. Past 40 lines, "Show all 212 lines" |
| A reply being written | `.caret`, `.live` | It stands where it began, and stays there when it's finished. A block caret after the last character, in code too, never on a line alone. Under it the bot's status at the leading edge and Stop at the trailing edge, one such line for each run. A run with no words yet has its line at the chat's end, over what waits, and there it begins with the bot's spark and name |
| An ask where it arose | `.ask-notice` | A `panel` row, `r-box`, at least `control` high: `tray` in `accent-fill`, the ask's head, `caret-right`. It opens the ask's sheet |
| Pictures | `.pictures`, `.picture` | 132 by 96, `r-picture`, at most four. Yours at the trailing edge over your bubble, a bot's under its words |
| A picture's note | `.picture-note` | Footnote, muted: "from outside" |
| A picture not kept | `.picture.gone` | `image` and "no longer kept" on `raised` |
| To the newest | `.to-newest` | A round glass button with `arrow-down`, centered, `space-m` over the prompt, only when you've scrolled up. Not in Travis's chat while something waits: the Waiting mark goes to the same place |

- **Your bubble is `panel`, not amber.** Amber is what you're about to send, not what you sent.
- **A bot's words are never in a bubble,** and yours never out of one.

### A place's head (`.place-head`)

What a project's page and a card begin with, under the bar.

- **A project:** how its instructions begin, two lines in Subheadline, muted. A tap opens them whole, in a
  sheet, with the project's bots and folder. It's the first thing on the project's page and scrolls with
  the cards. Nothing stands between it and the bar's room, and `space-s` is under it. At the
  accessibility sizes the words are "About". The project's chat has none: it's one step back.
- **A card** (`.place-head.card`): its title in Headline, whole, then one line in Subheadline, muted:
  its column, its bot, what it waits for or what starts after it. It stays under the bar: the messages
  run on under it and fade, and it goes while you write, as the tabs do. A tap goes to the top of the chat,
  where what the card asks for is the first message. At the accessibility sizes it scrolls with the
  messages.
- **Travis's chat has none.**

### A project's page

One list, pushed from the Projects tab: the head above, the Chat [row](#row-row), then its cards under
their columns' labels, in the board's own order. It's what the left side of a project is in the terminal.
The prompt writes to the project, as in its chat. A tap on a card pushes the card, so back leads to its
project.

### What waits (`.waits`)

The end of Travis's chat, under the newest message: everything that waits for you, the newest first,
one item open and the rest a row each. Built from the [ask](#ask-ask) and the [row](#row-row).

- **The open item is the ask itself,** as its sheet has it, with one more fact: `asked`, when. It
  stands on `panel` with `r-bubble` corners. The panel reaches `space-m` out of the margins and is
  padded by as much, so the words stand on the screen's one left edge and are as wide as in the sheet.
- **The others** are rows: `tray` in `accent-fill` at `margin`, Forge's one line for it in
  Body, whole, and under it when, "10:20". One the phone can't answer has "09:41 · answer on your Mac".
  The text starts where the open one's head does.
- **Every line is Forge's** and names who asks: "designer asks which mock to build for #62", "Forge ·
  4 new tools of gmail". No spark and no bubble, so none of it can pass for a message, and Travis never
  retells it.
- **Three rows at most.** With more there are two, then "12 more" (`.show-more.in-list`), which shows
  all of them in place. Rows newer than the open item stand over it.
- **A tap on a row** opens it in its place and makes the open one a row. No tap on a row answers.
- **The chat opens at its end** if what waits fits. Else the open item's head stands right under the
  bar, or under the reach line, with nothing of the chat over it, so its answers are never seen before what they cover. A long command is read by scrolling the
  chat: nothing in the item scrolls by itself, folds or is pinned.
- **While you write** all of it is one row, "4 waiting", and it stays one after you've sent, so the
  reply has the room. A tap opens it again, and so does coming back to the tab.
- **After an answer** its item goes and the next one opens, the one under it, or the one over it if it
  was the last. Its answers are off for 2 seconds, as after a change, so a second tap can't answer it.
- **A new one** comes in as a row. It opens nothing and moves nothing you're reading.
- **With nothing waiting** nothing stands there, and no word says so.

### The prompt (`.dock`, `.field`)

Built on `TextField(axis: .vertical)` in a shape of ours: `field` with a `field-edge` outline,
solid, `space-l` from the sides, 56 high with one line. The same in a chat, on a card and on a tab.

- **Parts:** `plus` at the leading edge (the system's menu: Photo Library, Take Photo), the text in
  Body, the send button at the trailing edge. Each button is `tap` by `tap` with a disc of 36 in
  `raised`, 10 from the prompt's end.
- **The hint** says who gets it, the lead by its name. In Travis's chat, in a project and on a page
  it's "Ask Travis · @ another bot", on a bot's page "Ask Travis about developer". On a card it's
  "Write to developer"; once the card is finished, "Say what's missing"; and when its work didn't
  come in twice in a row, "Say what to do". At the accessibility sizes the first and
  the last say only "Ask Travis", and the line over the prompt adds "about developer" once you write.
  VoiceOver always reads "Ask Travis, or another bot with @" and "Ask Travis about
  developer, or to change it". A hint is never cut: it wraps. "Name a bot with @" is the same at
  every size, and at rest all its lines show.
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
sending does (`.starts`): the bot's spark, then "Sending starts" in muted and the bot's name in
`text`, Subheadline.

- **On a page and in a project** it's there whenever there's text. On a bot's page it says what goes
  along: "Sending starts Travis, about developer". In Travis's chat only when you name another bot, or
  one nobody knows.
- **On a card that waits for your word** it says what your words answer: "Not done: developer works on
  with what you write" on a finished one, "Not yet: developer works on with what you write" on one
  whose work didn't come in twice in a row. Only when you name nobody, or only the card's own bot.
  With another bot named it's the usual line, "Sending starts qa", as the card goes on asking.
- **After "@"** the bots that can be named stand over the prompt as chips (`.chip`, `tap` high).
  While a finger is on a chip its ground is `raised` instead of `panel`, at once and with no move. It
  goes back when the finger lifts or the row scrolls. Its spark keeps its hue there, as a mark and
  not a word.
- **Dragging the list down** closes the keyboard, and so does a downward drag on the prompt that
  starts outside its words and its two buttons. Your words stay in the prompt. A drag on the words
  scrolls or selects them.

**After sending from a page that isn't the chat it goes to,** the keyboard goes, the tabs are back, and the same line says "Travis
is on it · its answer is in Travis's chat", or "in the chat" on a project's page, with `caret-right` (`.starts.sent`). The whole line is
tapped, at least `tap` high, and opens that chat. It goes when you write again or leave the
screen. With the Mac away it says "Not sent yet · it's in Travis's chat". A message that wasn't
posted has the Mac's words there in `text` after `warning-circle` in `bad-soft`, and its text is back in the prompt.

**Not connected:** the prompt stays on. In a chat, what you send is held under your bubble as "Not
sent yet".

### Ask (`.ask`)

On `panel`: in place at the end of Travis's chat ([What waits](#what-waits-waits)), and as a sheet
from a card, a project or a run. The same parts in both, in this order, `space-l` apart, in one scroll:

1. **Head** (`.ask-head`): `tray` in `accent-fill` and the Mac's sentence in Title 3.
2. **Warning** (`.warning`), when there is one: `exclamation-mark` in `bad` and the sentence in
   Subheadline `text`.
3. **Box** (`.box`): on `canvas`, `r-box`. Everything that isn't Forge's, and nothing that is but
   the names its parts stand under. A command is `.command`: Callout monospaced, wrapped at
   spaces, later lines set in by two characters. A bot's words are `.bot-words` in Body. A
   change is `.change`: Footnote monospaced, a removed line in `bad` with "−", an added one in
   `good` with "+". Inside the box, `in` and `reason` are facts (`.facts`).
4. **Facts** (`.facts`): the Mac's names in muted, the values in `text`, Subheadline,
   `space-xs` apart, two columns. One column at the accessibility sizes.
5. **Answers** (`.answers`): see below.
6. **Under the answers** (`.under-answers`): Footnote, muted. A refusal is Subheadline in `text`
   after `warning-circle` in `bad-soft` (`.refused`).

**The answers, by what the ask is:**

| Ask | Answers | Look |
|---|---|---|
| Signed (permission, budget, run's start, gate) | Two | Two `.button`s, one above the other, the "once" answer first. Both `raised` with `text`, both the same size and weight, **both with `faceid`** before the label. Neither is amber, neither is red |
| Question with choices | Each choice, then "Answer in words" | Each a `.choice`: `raised`, `r-box`, at least `control` high, the label at the leading edge, whole, wrapping. "Answer in words" is `.choice.in-words`: an `edge` outline, muted. Tapped, it's a text field with the send button (`.writing`) |
| Question without choices | The field at once | `.choice.writing` |
| Mention | "Seen", then a row that opens the chat | A `.button` without a symbol, and a `.row` with `caret-right` |
| Answered on the Mac | None | `.on-mac`: `laptopcomputer`, "Answer this on your Mac" in semibold, the reason in muted |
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
- **Going:** after a tap both are off and the tapped one shows the system's progress view in
  place of its symbol.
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
| Accent | `.button.main` | `accent-fill`, `on-accent` | **Only** the one forward button of a first-run screen: "Scan the code", "Pair", "Turn on notifications", "Scan again" |
| Plain | `.button.plain` | No fill, regular weight | The way out beside an accent button: "Paste the code", "Not now", "Cancel" |
| Destructive | `.button.destructive` | No fill, `bad` | "Forget this Mac" |

One accent button on a screen at most, and never in an ask.

### Page head (`.page-head`), facts, groups

A bot and a run start with a head in the content, not in the bar: the thing's name in Title 2, then
one muted line in Subheadline. Under it, `.block`s `space-l` apart: `.facts`, then lists under
section labels. A bot's page shows the bot and is no chat: what it `may` do, what it `asks` before and
what it `never` does, as the Mac says it, today's tokens, its instructions whole, its runs, and the
messages of its old chat if it had one. The Factory tab is rows under section labels ("Needs a look",
"Now", "Next", "Done lately"). Its last group, Routines, Runs and Tokens today, has no label, as
the page's name says it: it stands `space-3xl` under the rest (`.group`), without leads. Tokens
today has a meter (`.meter`), `muted` on `raised`, as wide as the row, and its numbers in words at
the end of its name's line, where the rows over it have their count. Last on the
page stand the bots under the label "Bots", all of them, in the factory's own order. A row opens the
bot's page.

### First run (`.alone`)

One thing per screen, centered in the upper half, with the buttons at the foot (`.foot`): the
app's mark, one Title 1 line on the welcome screen (Title 2 on the others), one muted Body
sentence. The six digits are Large Title monospaced in two groups of three. The camera's finder
is a square with `r-picture` corners. A failure stands above the buttons as a `.failure`.

### App lock (`.lock`) and notifications

The lock is the canvas with the app's mark and one standard button, "Unlock", with `faceid`. It
shows nothing of the factory. A notification is the system's, with the app's icon and one of two
sentences: "A bot needs you", "A bot answered you".

## Motion

The system's motion, and little of ours. Nothing moves to draw the eye.

| What | How |
|---|---|
| Push, pop, sheet, menu, keyboard | The system's, untouched |
| A change of tab | At once: the page and the capsule change with no move |
| The keyboard rising and going | The prompt moves with it, in its own time and curve, and so does its height where it rests at two lines. The tabs fade out as it rises and in as it goes |
| The line over the prompt | Fade, 0.2 s. The prompt doesn't move for it |
| A reply being written | Text appears as it comes. The view stays at the bottom unless you've scrolled up. No typing dots |
| A working bot's spark | It spins: eight frames, one every 220 ms ([Sparks](#sparks)) |
| A fold opening | The system's default spring (`.snappy`), height only |
| A row arriving or leaving a list | Fade and move, 0.2 s. An answered ask leaving Travis's chat, and an item opening: the same |
| An ask's content changing | Cross fade, 0.2 s, then the answers off for 2 s |
| A skeleton to its list | Cross fade, 0.2 s |
| The reach line arriving or leaving | Fade, 0.2 s; the content moves down with it |
| Progress | The system's `ProgressView`. No bar that fills by itself |

**Reduce Motion:** every move of ours becomes a fade of the same length, the fold opens
without a spring, and a spark doesn't spin. **Nothing pulses, shimmers, bounces or loops** but
a working bot's spark and the system's progress view.

## Haptics

With SwiftUI's `sensoryFeedback`. Few, so each means something.

| When | Feedback |
|---|---|
| An answer was accepted by the Mac | `.success` |
| An answer or a message was refused | `.error` |
| A message left the phone | `.impact(weight: .light)` |
| A run was stopped | `.impact(weight: .medium)` |
| A choice or a tab is tapped | The system's own, nothing added |

No haptic when something arrives, and none on scrolling.

## Words

The spec has every sentence. These rules are how a new one is written.

- **The Mac's words for the Mac's things:** a state, a fact's name, an ask's head and a refusal
  are the terminal's, letter for letter, so "developer wants to run a command" reads the same in
  both.
- **Say what it is, then what you can do.** "Your Mac isn't connected. It may be asleep or off,
  or Forge isn't running."
- **A button says what it does:** "Allow once", "Scan the code", "Send again". Never "OK",
  "Yes", "Continue" or "Submit".
- **A time is as short as it stays true:** "2 min", "10:42", "yesterday 15:20", "12 June".
- **A count is a number and its thing** where the thing isn't already said: "Show all 37".
- **"You" is the person. A bot is "it".** Forge never says "I" or "we".
- **Contractions, no exclamation mark, no "please", no "sorry", no "oops".**
- **A name isn't dressed:** `developer`, not "Developer Bot"; `csv-export`, not "the csv-export
  project".

## States every screen has

Draw and build each for every screen. A screen isn't done without them.

| State | What shows |
|---|---|
| First load | The bar, the page's name and the dock at once. Nothing else for 400 ms, then three skeleton rows |
| Empty | One muted sentence under the page's name that says what would be here and how it comes about |
| Long | Text over 12,000 characters or a block over 40 lines ends in "Show all 48,210 characters" or "Show all 212 lines". A list over its limit ends in "Show all 37". An ask shows everything |
| Failed | The Mac's words where the thing would be, with "Try again" when that can help. What was already shown stays |
| Mac away | The reach line. Content as it stood, counters that would go stale removed, working sparks still, answers and Stop off with "Connect to answer", the prompt on |
| Not known | A state or a kind the app doesn't know is its word in muted with no mark. An ask it doesn't know says so and sends you to the Mac |
| Gone | One muted sentence: "Card #62 isn't there any more." |

## Accessibility

- **Dynamic Type:** every text is a text style. At the accessibility sizes a row's tail goes
  under its text, facts become one column, a command's words may break, buttons and the prompt
  grow with their words, and nothing is cut to one line. Fixed: a picture's thumbnail, the top bar
  and the tabs, which show a large label on a long press.
- **VoiceOver:** a row is one element: its name, its state's word, what a tap does ("developer,
  asks you to run a command, button"). A page's name and a section label are headings, so the
  rotor goes from group to group. The tabs read as a tab bar. An item that waits reads "designer asks which mock to
  build for #62, 10:20, opens it, button", and the open one as an ask. The Waiting mark reads "4 wait
  for you", the factory's button "acme, asks wait in another factory" when it has its dot. "Sending
  starts developer" is read when it changes, not at every letter, and so is the line after
  sending. The reach line is read when it comes. Skeletons are hidden. A spark is hidden; the name
  says who. A status reads its word once, not its mark. An ask reads in its order: head, warning,
  box, facts, answers; a command is read as it's written, with the marks for hidden characters; a
  signed answer reads "Allow once, asks for Face ID". A picture reads who sent it and when.
- **Contrast:** the table under [Color](#color). No text is set at less than 4.5 to 1 but a
  control that's off.
- **Color is never alone:** a state has a mark and a word, a change has "+" and "−", a link is
  underlined, a refusal has `warning-circle` and words.
- **Tap areas:** at least 44 by 44, with at least 8 between two. Where a mark is smaller (the
  prompt's discs, a picture's remove button) the area around it is still 44. The prompt's two
  buttons have the text between them.
- **Reduce Motion, Reduce Transparency:** fades for moves; the system swaps its glass for a
  solid ground, and the fades at the top and over the dock are solid.
- **One hand:** what you tap most (the prompt, send, the tabs, an answer) is in the lower half
  where the content allows. An ask's answers follow its content, which comes first for safety.

**At the accessibility sizes** what stood side by side stacks: a row's tail and a time go
under its text, the facts' names go over their values, "Stop" goes under the status, `space-m`
below it, at the leading edge. A first-run
screen drops its mark and scrolls, with its buttons after the words and no longer pinned. A
command breaks inside a word when a word is longer than the line; nothing is cut but your own
draft while the prompt rests.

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

- Don't use amber for anything but the mark of what waits for you and what you send, and never
  for a word.
- Don't make one answer of an ask bigger, brighter, nearer or earlier than it has to be, and
  never give it the accent or a swipe.
- Don't put a bot's words outside the box of an ask, or Forge's inside it.
- Don't repeat on a screen what it already says: a count over a list, a label that says the page's
  name, a label before a value that explains itself.
- Don't box rows into cards, draw a line under a row or a border around a group, or put a color
  stripe at a side.
- Don't use a gradient, a glow, a shadow or glass of our own. The fades at the top and over the
  dock are the canvas, not a decoration.
- Don't use the system's large title, a centered paragraph outside first run, or all capitals.
- Don't put a word, a count or a fourth symbol in the tabs. The one dot is the lead's, for something new.
- Don't show an error in an alert, or progress that isn't real.
- Don't cut a command, a path, a question or a choice, at any text size.
- Don't write a size, a color value or a safe-area number in code.

## Not settled

| What | Stands now | Who decides |
|---|---|---|
| The app's icon | Settled by Onur: the amber diamond on `canvas`, nothing else (the mockups' mark has it on `panel`). Not a starburst, which would read as another company's mark. Not drawn yet | The designer, on its own card |
| Increase Contrast | Not designed | The designer, on its own card |
| The safe area's numbers, a sheet's corner radius, the keyboard's height | Mockup guesses. The system's own in the app | Nobody: never copied |
| The asks' sheets, pictures in a chat, routines, runs, settings and first run in the new look | Their mockups have the new colors and the old layout. This file holds where they differ | The designer, with their milestones |

## The screens

Every mockup, what the eye lands on first, and what must not go wrong. Files are in
[docs/design/ios/](../../docs/design/ios/README.md).

| File | The eye lands on | Must not go wrong |
|---|---|---|
| `welcome`, `welcome-failed` | The one sentence, then "Scan the code" | One accent button. A failure stands above the buttons in the Mac's words, never in an alert |
| `pair-scan`, `pair-camera-off` | The finder | Without the camera, the way on ("Paste the code instead") is still there |
| `pair-paste` | The field | The code is monospaced and whole. "Pair" is the accent button, "Paste" the standard one |
| `pair-confirm` | The six digits | Large, monospaced, in two groups. The app has no button that confirms: the Mac does |
| `pair-wrong-mac` | "This isn't the Mac that showed the code" | Says that nothing was sent |
| `notifications-ask` | The question | Says exactly what a notification holds. "Not now" is as easy to reach as the accent button |
| `locked` | "Unlock" | Nothing of the factory shows |
| `lock-screen` | The two notifications | Neither names a bot or quotes anything |
| `projects` | The project that asks you | Travis isn't on it: he's a tab. State is a mark and a word. One left edge |
| `projects-new` | The dot on Travis's tab | It says something new, not that something waits |
| `projects-writing` | Your words in the prompt | The line over it says who sending starts. The tabs are gone |
| `projects-quiet` | The names | Each says when something last happened and what it's about |
| `projects-mac-away` | The reach line | Nothing says "connected". The prompt is on |
| `projects-loading`, `projects-failed` | The skeleton, the failure | The bar, the page's name and the dock are there. What's known stays under a failure |
| `factories` | The chosen factory | A factory that isn't loaded says why under its name, and can still be chosen. Settings is last. The tray on the name is grey |
| `travis`, `travis-one` | The open ask | It's Forge's, whole and exact, and can't pass for Travis's words. Both answers alike. The rest are rows that answer nothing |
| `travis-long`, `travis-long-end` | The command, from its first word | Whole at every text size, by scrolling the chat. The answers come after all of it |
| `travis-writing` | Your words, and the chat over them | What waits is one row, "4 waiting", and can't be answered by a slip |
| `travis-mac-away` | The reach line | The answers are off, "Connect to answer" under them. The prompt is on |
| `travis-scrolled` | The messages | The mark is back in the bar, beside his name and the factory's, and leads down to what waits |
| `travis-loading`, `travis-failed` | The skeleton, the failure | It's the first screen anyone sees: the bar and the dock are there at once. What was shown stays |
| `travis-empty` | The one sentence | It says what to do first. The prompt is on |
| `chat` | The newest words, over what waits | Yours in a bubble, the bot's without. Stop is at the trailing edge. "4 waiting" is the last line |
| `chat-held` | "Not sent yet" under your message | Travis's chat with the Mac away. A held message says it isn't sent. What a stopped run had written stays, and who stopped it is said |
| `chat-ask` | The ask's notice | `card-asks` with the fold open. The step that failed has its mark. The notice opens the ask: no answer is given from the chat |
| `chat-long` | The text, then "Show all 212 lines" | Nothing scrolls sideways but a table wider than the screen. The count is said |
| `chat-failed` | The refusal under your message | The Mac's words, then "Send again" and "Delete" |
| `project`, `project-long`, `project-long-end` | The Chat row, then the amber trays | One list. A card's number is muted, its title isn't and wraps whole. Backlog and Done show five and say how many there are. An empty column is its label alone |
| `project-empty`, `project-loading`, `project-failed`, `project-mac-away` | The sentence, the skeleton, the failure, the reach line | The head and the Chat row are there, and the prompt is on |
| `project-sent` | The line over the prompt | It says who is on it and where the answer comes. You're still where you were |
| `project-chat`, `project-lines`, `project-chat-empty` | The newest line | Forge's lines are muted with a mark. A bot's words under one are how its message begins |
| `project-about` | The instructions, whole | Says that every bot follows them here, and who changes them |
| `project-writing` | Your words and the pictures over them | The line over the prompt says which bot sending starts, and on which card |
| `project-pictures` | The pictures | "from outside" stands under a picture that is. A picture not kept says so |
| `project-mention` | The bots that can be named | Each chip is 44 high |
| `picture`, `picture-outside` | The picture, whole | The line under it says a bot made it, and that Forge never asks anything inside one |
| `ask-question`, `ask-question-words` | The question in its box | Every choice whole. The warning about content from outside stands above the choices |
| `ask-command`, `ask-command-light` | The command | Whole, wrapped at spaces. Both answers alike, both with Face ID's symbol, neither amber |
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
| `ask-done` | "#61 is finished: done?" | What a yes does stands before it. Answered on the Mac |
| `ask-mention` | What the bot wrote | "Seen" and "Dismiss it" have no Face ID symbol. The row under them opens the chat |
| `ask-on-mac` | The change | Shown as fully as a signed ask, with no answers |
| `ask-unknown` | "Something new waits for you" | Never a guess at what it is, never an answer |
| `card`, `card-waiting`, `card-loading`, `card-gone` | The newest words, or what the card asks for while no run has started | The title and its facts stay under the bar. A note that starts nobody says so |
| `card-asks`, `card-finished` | The ask's notice | It opens the ask: no answer is given from the chat |
| `card-not-done`, `card-failed`, `card-mac-away` | Your words, the failure, the reach line | Says what sending starts. A failure's words are the Mac's |
| `factory`, `factory-middle`, `factory-bots`, `factory-end`, `factory-empty` | "Needs a look", when there is one | What failed is first. No charts, and no meter but the day's tokens. The bots are last |
| `bot`, `bot-writing` | The spark and name, then what it may do | It's no chat: the prompt says Travis gets it, about this bot |
| `routines`, `routine` | The names | "off after failing" has `warning-circle` in `bad-soft`. No switch: a phone doesn't turn one on |
| `runs`, `run`, `run-failed` | The state | Stop only while it runs. A failure's words are the Mac's |
| `settings`, `settings-forget` | This Mac's name | Nothing says "connected". "Forget this Mac" is last, red, and asks first |
| `update` | "Update Forge on your Mac" or "Update Forge on this phone" | Says which side is older. Nothing kept shows behind it |
| `not-let-in`, `not-your-mac` | The sentence | Says what happened and that nothing was sent. Three ways on: try, pair again, forget |
