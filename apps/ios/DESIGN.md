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
status bar, the bars' glass, the tab bar, sheets, menus, switches, the lock screen) are stand-ins:
build them with the system's controls and never from a mockup's numbers.

## The idea

**A quiet page that turns amber where you're needed.**

1. **One ground, one accent.** A screen is text on the canvas. Amber is yours: what waits for
   you, and what you're about to send. Nothing else is amber.
2. **iOS decides the structure.** The tab bar, the navigation stack, sheets, menus, swipe back,
   text styles and SF Symbols are the system's. The app draws only what iOS has no part for: a
   spark, a status, an ask's box, a chat's parts.
3. **Lists, not cards.** A row is text on the canvas with a hairline under it. A filled surface
   means one thing: "you act here" (a sheet, the message field, your own bubble, an ask's notice).
4. **Whose words they are is seen at a glance.** Yours are in a bubble at the trailing edge. A
   bot's are plain text under its spark and name. Forge's are small and muted. In an ask, what
   isn't Forge's is in the box.
5. **A thing is said once.** No title repeats the tab. No count stands over a list that shows
   it. No label names what the row already says.
6. **An ask is the most careful screen.** Whole, exact, in reading order, with the answers after
   it and neither one easier than the other.

Taken from the Claude app, as ideas only: your words in a bubble and the reply as plain text,
round glass buttons in the top corners, muted section labels, a message field that floats, and
restraint. Only its App Store pictures were seen. Its message field, tab bar and dark appearance
were not, so nothing here claims to match them.

## Color

A color is a role. Code and mockups use the role's name, never a hex value. The dark values are
the terminal's own. The light values are this app's, chosen to keep each role's hue and to pass
the contrast below.

| Role | Dark | Light | What it's for |
|---|---|---|---|
| `canvas` | `#101114` | `#F6F6F8` | The ground of every screen. The box inside an ask |
| `panel` | `#1B1D22` | `#EAEBEF` | "You act here": a sheet, the message field, your bubble, an ask's notice |
| `raised` | `#2C3038` | `#DADCE2` | A button or a choice on a panel or the canvas. A picture's ground. A skeleton |
| `rule` | `#24272D` | `#DADCE2` | The hairline under a row |
| `edge` | `#6A6F7B` | `#7E828C` | An outline that must be seen: a code block, "Answer in words" |
| `text` | `#D9DBE0` | `#1B1D22` | Names, titles, what a bot or you wrote, a button's label |
| `muted` | `#8E929B` | `#5A5E68` | Second lines, times, fact names, Forge's lines, section labels |
| `accent` | `#D9A55B` | `#85530E` | Text and marks that are yours: `◆`, "asks you", the Waiting mark |
| `accent-fill` | `#D9A55B` | `#B8791F` | A filled accent control: the send button when ready, a first-run button |
| `on-accent` | `#101114` | `#1B1D22` | Text and symbols on `accent-fill` |
| `good` | `#86C79A` | `#1B6E3F` | "working", an added line |
| `bad` | `#E39187` | `#AD3527` | "failed", "stopped", a refusal, a removed line, Stop |
| `bot-sky` | `#7FB4E0` | `#1B659F` | A bot's hue, for its spark and its name over a message |
| `bot-violet` | `#B79BE8` | `#6646BC` | |
| `bot-teal` | `#6FC7C1` | `#15716A` | |
| `bot-rose` | `#E59BC0` | `#A83671` | |
| `bot-lime` | `#B5C86A` | `#566810` | |
| `bot-orchid` | `#D97FD9` | `#972F97` | |
| `mark-heading` | `#A4B4F4` | `#3A4CB4` | A heading and a list's marker in a bot's Markdown |
| `mark-code` | `#8CCBDA` | `#156476` | Inline code in a bot's Markdown |
| `mark-link` | `#7FB4E0` | `#1B659F` | A link in a bot's Markdown, underlined |
| `code-keyword`, `code-name`, `code-string`, `code-number` | `#BE9CEC` `#8FB8F0` `#C6CF92` `#DFA8CC` | `#7440BC` `#215DA8` `#596412` `#A13D79` | A code block's colors |
| `stage`, `on-stage` | `#000000`, `#F6F6F8` | the same | The ground behind a picture shown whole, and text on it |

**What a color means, and it means only that:**

- **Amber is the person's.** What waits for you and what you send. Besides those it has two
  places, as the spec's §2 lists them: the one forward button of a first-run screen, and a
  switch that's on (the system's switch, tinted `accent-fill`). It never marks a brand, a
  selected tab, a link, a title or a decoration. **An answer of an ask is never amber.**
- **Green is "working" and "added". Red is "failed", "stopped", "refused" and "removed".** Each
  always stands beside a mark and a word.
- **A bot's hue belongs to its spark and to its name over a message.** Never to its words, a row's
  background or a button. No bot's hue is close to amber.
- **The mark colors belong to a bot's Markdown.** They never appear in an ask: an ask's text is
  drawn as it is.

**Contrast, measured** with WCAG's formula by
[contrast.py](../../forge/skills/ios-design/references/contrast.py), which reads the
stylesheet. Run it after any change to a color. Text needs 4.5 to 1; an outline or a symbol that
must be seen needs 3 to 1.

| Role | Dark on canvas | Dark on panel | Light on canvas | Light on panel |
|---|---|---|---|---|
| `text` | 13.63 | 12.17 | 15.62 | 14.15 |
| `muted` | 6.05 | 5.41 | 6.01 | 5.45 |
| `accent` | 8.53 | 7.61 | 6.00 | 5.44 |
| `good` | 9.57 | 8.55 | 5.81 | 5.26 |
| `bad` | 7.79 | 6.96 | 5.87 | 5.32 |
| `bot-sky` | 8.55 | 7.63 | 5.71 | 5.17 |
| `bot-violet` | 7.97 | 7.12 | 6.14 | 5.57 |
| `bot-teal` | 9.54 | 8.52 | 5.40 | 4.89 |
| `bot-rose` | 8.79 | 7.85 | 5.67 | 5.14 |
| `bot-lime` | 10.28 | 9.18 | 5.75 | 5.21 |
| `bot-orchid` | 7.18 | 6.41 | 6.14 | 5.56 |
| `mark-heading` | 9.36 | 8.36 | 6.77 | 6.14 |
| `mark-code` | 10.49 | 9.37 | 6.24 | 5.66 |
| `mark-link` | 8.55 | 7.63 | 5.71 | 5.17 |
| `code-keyword` | 8.23 | 7.35 | 6.08 | 5.51 |
| `code-name` | 9.24 | 8.26 | 6.09 | 5.52 |
| `code-string` | 11.45 | 10.23 | 5.97 | 5.41 |
| `code-number` | 9.54 | 8.52 | 5.62 | 5.10 |
| `text` on `raised` | 9.55 | | 12.30 | |
| `on-accent` on `accent-fill` | 8.53 | | 4.65 | |
| `on-stage` on `stage` | 19.46 | | 19.46 | |
| `edge` (needs 3) | 3.75 | 3.35 | 3.56 | 3.23 |
| `accent-fill` (needs 3) | 8.53 | 7.61 | 3.36 | 3.04 |

**Only `text` goes on `raised`.** `muted` on `raised` measures 4.24 in dark, and four colored
roles fall under 4.5 on it in light, so a button or a choice holds `text` and nothing else. A
control that's off is the same control at 40% and is exempt, as a disabled control is.

**Increase Contrast:** not designed yet. Until it is, the app takes the system's behavior for its
own controls and keeps these values. It's listed under [Not settled](#not-settled).

## Type

The system's font, by the system's text styles, so every size follows Dynamic Type. No size is
written as a number in code. San Francisco for everything Forge or a person says; the system's
monospaced face (`.monospaced` design) for what a machine reads: a command, a path, a branch,
code, a change.

| Style (class) | At "Large" | Weight | Used for |
|---|---|---|---|
| Large Title (`.largetitle`) | 34/41 | bold | Nothing but the six digits of pairing, monospaced |
| Title 1 (`.title1`) | 28/34 | bold | The one line of the welcome screen |
| Title 2 (`.title2`) | 22/28 | bold | The one line of every other screen that stands alone. A card's title, a bot's name on its page |
| Title 3 (`.title3`) | 20/25 | semibold | An ask's head. A list's heading: a board's column, a group of the Factory tab |
| Headline (`.headline`) | 17/22 | semibold | A bar's title. A button's label. The reach line's first words |
| Body (`.body`) | 17/22 | regular | A row's first line. What a bot or you wrote. What's in an ask's box |
| Callout (`.callout`) | 16/21 | regular | A command in an ask, monospaced |
| Subheadline (`.subheadline`) | 15/20 | regular | A row's second line. Facts. A status. A fold. A text button (semibold) |
| Footnote (`.footnote`) | 13/18 | regular | A section label. A day. Forge's line in a chat. Under the answers. A code block and a change, monospaced |
| Caption 1 (`.caption`) | 12/16 | regular | "no longer kept" in a picture's place. Nothing else |

Sizes are Apple's, read from
[Typography](https://developer.apple.com/design/human-interface-guidelines/typography) on
2026-12-24, which also gives the sizes the mockups use for `data-size` `xxxl`, `ax3` and `ax5`.

- **Three weights:** regular, semibold, and bold for Title 1, Title 2 and Large Title. Semibold marks a
  name or a thing you tap, never a whole paragraph.
- **Sentence case** for every label, button, tab and title: "Allow once", "Scan the code".
- **Lower case stays lower case** where it's the Mac's own word: a bot's name (`developer`), a
  channel (`#csv-export`), a state (`working`, `asks you`), a fact's name (`covers`). This is
  where the phone leaves the terminal, whose labels are all lower case.
- **Numbers line up:** tabular figures everywhere (`monospacedDigit()`).
- **Lines aren't cut to fit** where they're content. A row's first line may end in "…" at the
  default sizes only when the row opens the whole thing; at the accessibility sizes it wraps.
- **Text under 11 points is never used.** The tab bar's labels are the system's.

## Space and shape

One scale. A distance is one of these or a sum of two.

| Name | Points | Where |
|---|---|---|
| `space-xs` | 4 | A label to its group. Lines inside one part |
| `space-s` | 8 | A row's padding above and below. Between two buttons. Parts of one message |
| `space-m` | 12 | A row's lead to its text. Inside a box |
| `space-l` | 16 | Between an ask's parts. A bubble's sides |
| `space-xl` | 20 | Between messages |
| `space-2xl` | 24 | Before a section label |
| `space-3xl` | 32 | Before a list's heading. The side margin of a first-run screen |
| `margin` | 20 | **The one left and right edge of every screen and sheet** |
| `lead` | 48 | The column of a row's avatar or symbol: three cells. It grows with the text (52, 64, 74) |
| `line` | 22 | The height of a line of Body, which a row's lead is centered on. It grows with the text |
| `tap` | 44 | The least a thing you tap measures, each way |
| `control` | 50 | The least height of a button and of a choice |

| Shape | Points | Where |
|---|---|---|
| `r-box` | 12 | An ask's box, a choice, a code block, an ask's notice |
| `r-picture` | 14 | A picture in a chat |
| `r-bubble` | 20 | Your bubble |
| `r-field` | 24 | The message field |
| capsule | half the height | A button. A bar's button |
| `hair` | 0.5 | A hairline: `rule` under a row, `edge` around an outline |

- **Rhythm:** related things sit 4 to 8 apart, parts of one thing 12 to 16, separate things 20 to
  24. Two distances that differ by 2 are a mistake.
- **One left edge.** Everything on a screen starts at `margin`. A row's text starts at
  `margin + lead + space-m` when the list has leads, and every row of that list does.
- **A row's hairline** starts under the text, not under the lead, and runs to the screen's
  trailing edge. The last row of a group has none.
- **No shadow on content.** Depth is the system's: a sheet over a dimmed screen, glass over
  what scrolls. The message field is the one thing of ours that floats, and it takes the
  system's material.
- **No border around a group, no card around a row, no color stripe at a side.**

## Layout

- **Upright, 375 to 440 points wide.** The mockups are checked at 375, 393, 402 and 440. Nothing has a fixed width but a picture's thumbnail.
  Everything else fills from `margin` to `margin`.
- **The safe area is the system's.** The mockups assume 59 points at the top on a 393 wide
  phone, 62 on 402 and 20 on 375, which has no island and no home indicator. Those three numbers
  are the mockups' guesses. Never write them in code.
- **Reading order is the layout.** A screen is one column. Two columns exist only as a row's
  lead, text and trailing part, and as the facts' names and values.
- **A list starts at the top.** A chat starts at the bottom, newest last.
- **Three depths, no more:** a tab's list, what a row opens (pushed), and a sheet over it. A
  sheet may push one screen inside itself (Waiting to an ask).

## Bars and materials

Glass is the system's and belongs to the layer you steer with, never to content
([Materials](https://developer.apple.com/design/human-interface-guidelines/materials)). The app
adds no glass of its own.

**The top bar** is the system's toolbar. No large title anywhere.

| Screen | Leading | Middle | Trailing |
|---|---|---|---|
| A tab's first screen | The factory's name with `chevron.down`: a menu of factories, then Settings | Nothing. On Board, the project's name; a menu when there are several | The Waiting mark |
| A pushed screen | The system's back button, symbol only | A chat: the bot's spark and name, or `number` and the channel. A list: its name. A card, a bot, a run: nothing, the page's own head says it | The Waiting mark |
| A sheet | One button: `xmark`, or `chevron.left` when it was pushed inside the sheet | The sheet's name when it's a list ("Waiting"). An ask has none | Nothing |
| A picture, whole | `xmark` | Nothing | `square.and.arrow.up` |

- **The Waiting mark** is `diamond.fill` and the count, in `accent`, on the system's glass
  button. It's on every screen that isn't a sheet or first run, and it opens the Waiting sheet.
  With nothing waiting, it isn't there. It's the only color in a bar.
- **The tab bar** is the system's `TabView` with three tabs. It's shown on a tab's first screen
  and hidden on everything pushed from it.
  [Apple's guidance](https://developer.apple.com/design/human-interface-guidelines/tab-bars) is
  to keep a tab bar in view. The app leaves it on a chat and a card because the message field
  takes the bottom there, and on the other pushed screens so that one rule holds: a pushed screen
  has a back button and no tabs.
- **The selected tab** is the system's own look. It isn't tinted amber.
- **A sheet** is the system's, with the grabber, on `panel`. It closes with its button or a
  swipe down. Never two sheets at once.
- **A sheet is as tall as what it holds:** never shorter than the system's medium detent, never
  taller than its large one, where it scrolls. So a short ask doesn't leave half a screen empty,
  its answers sit near the thumb, and the screen it came from shows above it, dimmed. The height
  follows the content when the content changes (an ask that changed, a larger text size). Built
  with `presentationDetents` on a measured height. **Unconfirmed:** that a measured height
  follows a change smoothly on iOS 27. If it doesn't, the sheet takes medium when everything fits
  in it and large otherwise, and nothing else changes.
- **A menu** is the system's `Menu`. **A confirmation** ("Stop ops's run?") is the system's
  `confirmationDialog`. The app has no alert for an error: an error stands where it happened.
- **Where content scrolls under a bar** it takes the system's scroll edge effect. The mockups
  fade it with `.edge-top`, `.edge-bottom` and `.edge-field`.

## Symbols

SF Symbols by name, in the text's weight and size (`Image(systemName:)` with the text style's
font), never a picture file. Each name was found in the SF Symbols list of this Mac's system on
2026-12-24. A mockup draws each as a mask in a class named after it: `.sym-chevron-left` stands
for `chevron.left`.

| Use | Symbol |
|---|---|
| Tab: Bots | `bubble.left.and.bubble.right.fill` |
| Tab: Board | `rectangle.split.3x1.fill` |
| Tab: Factory | `gearshape.2.fill` |
| The Waiting mark, an ask's head, "asks you", an ask's notice | `diamond.fill` |
| Working, queued | `circle.fill` |
| Quiet | `circle` |
| Done, the chosen factory, "answered" | `checkmark` |
| Failed, refused, not sent, closing a sheet or a picture, taking a picture off a message | `xmark` |
| Stopped, interrupted, paused, the Stop button | `stop.fill` |
| A warning in an ask, a factory with a problem | `exclamationmark` |
| Back | `chevron.left` |
| A row that opens something | `chevron.right` |
| A menu's button | `chevron.down` |
| A fold, closed and open | `chevron.right`, `chevron.down` |
| A channel | `number` |
| Send | `arrow.up` |
| To the newest message | `arrow.down` |
| Add a picture | `plus` |
| Photo Library, Take Photo, Paste (the pairing code) | `photo`, `camera`, `doc.on.clipboard` |
| A picture that's no longer kept | `photo` |
| Share a picture | `square.and.arrow.up` |
| An answer that's signed | `faceid`, or `touchid` on a phone with Touch ID |
| Answer on the Mac, answered on the Mac | `laptopcomputer` |
| The Mac isn't connected | `moon.fill` |
| The relay isn't answering | `network.slash` |
| This phone is offline | `wifi.slash` |
| Too much was sent at once | `clock` |
| Scan the code | `qrcode.viewfinder` |
| Encrypted | `lock.fill` |
| Settings | `gearshape` |
| Try again | `arrow.clockwise` |

- **Filled in the tab bar, as Apple asks.** Elsewhere the plain form, except the marks of a
  state, which are filled so they read at a small size.
- **There's no symbol named for a factory,** so Factory has the two gears.
- **A symbol never stands alone** where it carries meaning: a word is beside it. The exceptions
  are the system's own (back, close, share, send, add), each with a VoiceOver label.

### Sparks and avatars

A bot's spark is the terminal's: one of twelve characters, picked from the bot's id by the rule
in `crates/forge/src/tui/view/avatar.rs`, in the hue that rule gives it. The app works both out
as the Mac does (the spec's §8.8) and never picks its own. In the made-up factory of the
mockups: lead `✹` sky, developer `✢` lime, designer `❋` violet, reviewer `✽` orchid, qa `✺`
teal, ops `✷` rose.

**It's drawn as the terminal draws it: a bold character in a monospaced cell,** not as an icon.
The face is Menlo Bold (`--spark`), which has all twelve characters and `·`, `■` and `…` on a
Mac. **Unconfirmed:** that iOS 27 has Menlo with all of them. `ios-developer` checks on the
simulator; if one is missing, all are drawn as shapes from Menlo's outlines, never mixed with
another face.

There are two forms, the terminal's own (`mark` and `line_as`):

| Form | Class | What it is | Where |
|---|---|---|---|
| The spark | `.spark` | One cell: the bot's character, still, in its hue | Beside a bot's name in running text: a chat's title, over a message, a card's second line, a run's head, a chip, a bot's page (large) |
| The avatar | `.avatar` | Three cells, `lead` wide: the spark in the middle, a cell either side | The lead of a row or an item: Bots, Waiting, the Factory tab |

**The avatar's shape says what the bot does,** so it reads without color and without the words:

| Bot | Cells | |
|---|---|---|
| Idle, or asking you | ` ✹ ` | Still. Asking has no badge: the words beside it say so, in amber |
| Working | `·✶·` | A dot either side in the hue, regular weight. The middle spins |
| Queued | ` ✹…` | `…` in `muted` |
| Interrupted | ` ✹■` | `■` in `bad` |
| A bot the factory no longer has | ` · ` | In `muted` |

- **The spin** is the terminal's eight frames, `✢ ✶ ✻ ✽ ✻ ✶ ✢ ·`, one every 220 ms as there, so
  a turn takes 1.76 s. Each frame replaces the last with no fade. A mockup shows the frame `✶`.
- **Reduce Motion:** no spin. A working bot shows `·` its own character `·`, still.
- **The three cells never change width,** so names line up whatever the bots do. The
  middle cell is 26 of `lead`'s 48 at the default size and the other two are 11 each. The
  character is set at `--lead-size` and centered in the middle cell; its ink is about 23 wide,
  so it has more presence than the name beside it and never reaches a badge. The dots are set
  at three quarters of it. `--lead-size` is 40, 43, 53 and 61 at Large, xxxLarge, AX3 and AX5:
  it grows less than the text, so that names keep their room at the largest sizes.
- **A row's lead is centered on the row's first line** (`--line`), not on the row, so the
  avatar and the name read as one line, as in the terminal.
- **The spark beside a name** is 1.4 times the text's size, since Menlo draws these characters
  small in their cell. It's still: what the bot does is said by the status beside it. Over a
  reply that's being written in a channel, it spins (the terminal's `mark_writing`). No
  mockup shows that state.
- **Always beside the bot's name,** so the hue never carries who it is. VoiceOver skips the
  spark and reads the avatar's state as its word: "ops, working".

## Components

Each is named as its class. "Built on" is the system control it's made from.

### Row (`.row`)

A list's line. Built on a `List` row or a `Button` in a `LazyVStack`, with the row's own hairline.

- **Parts:** lead (`.row-lead`, `lead` wide and centered on the first line: an avatar, a symbol
  at 0.51 of `--lead-size` (20 points at the default size), or nothing with `.no-lead` for the whole list), main (`.row-title` in Body over `.row-sub` in Subheadline, muted), tail
  (`.row-tail`: a time, a count, an unread dot, `chevron.right`).
- **Size:** at least 60 high with two lines, at least `tap` with one (`.one-line`). `space-s`
  above and below.
- **A row is one button.** The whole row is tapped, and it has one job. A row never holds a
  second control.
- **`chevron.right`** only when the row opens a screen and nothing else on the row says so. A
  bot's and a channel's row have none: the whole Bots list opens chats.
- **Unread** is a 9 point dot in `text` at the trailing edge. It isn't amber: unread isn't "waits
  for you".
- **States:** pressed is the system's highlight. Not connected changes nothing in a row.
- **Largest sizes:** the tail goes under the text, and both lines wrap.

### Section label (`.section-label`) and column heading (`.column`)

Two levels, and they aren't mixed in one list.

- **A section label** names a kind of row inside a list ("Channels", "Runs", "Answered on your
  Mac"): Footnote, muted, sentence case, `space-2xl` above and `space-xs` below.
- **A list's heading** (`.column`) names a part the person looks for: a board's column, a group
  of the Factory tab ("Needs a look", "Now", "Next"). Title 3, with a column's count after it in
  muted regular, `space-3xl` above and `space-xs` below. It's larger than the rows under it, so
  the parts of a long list are found at a glance. A column with no cards is the heading alone,
  muted (`.column.none`), with no empty line under it.

### Status (`.status`)

A mark and a word, always both, in Subheadline. The pairs are the terminal's and the spec's
(§4.9).

| State | Mark | Word | Color |
|---|---|---|---|
| Asks you | `diamond.fill` | asks you | `accent` |
| Working | `circle.fill` | working | `good` |
| Queued | `circle.fill` | queued | `muted` |
| Done | `checkmark` | done | `muted` |
| Failed | `xmark` | failed | `bad` |
| Stopped, interrupted, paused, not started | `stop.fill` | the state's word | `bad` |
| Quiet | none | the bot's role in its place | `muted` |
| A word the app doesn't know | none | the word as sent | `muted` |

What follows a state on the same line is joined with " · " in muted: "asks you · to run a
command", "working · 2 min".

### Reach line (`.reach`)

Says the Mac can't be reached. First thing under the top bar, on every screen and sheet, above
the content, which stays as it stood. Built on a plain view, not a banner that slides.

- **Parts:** a symbol in the lead column (`moon.fill`, `network.slash`, `wifi.slash`, `clock`),
  the first words in Subheadline semibold `text`, the rest in Subheadline muted. A hairline under
  it across the screen.
- **Words:** the spec's §4.3, whole.
- **Nothing ever says "connected".** When the line is gone, the Mac is reached.
- **It isn't red.** Being away from the Mac is ordinary.

### Empty line (`.empty`), failure (`.failure`), skeleton (`.skeleton`)

- **Empty:** one sentence in Body, muted, where the list would start. No picture, no button
  unless the sentence can't be acted on without one.
- **Failure:** `xmark` in `bad`, the Mac's words in Subheadline `text`, and "Try again" as a
  text button at the trailing edge when trying again can help. It stands where the thing would
  be, above what's still shown. Never a dialog.
- **Skeleton:** three still rows of the list's own shape in `raised`, shown only when a first
  load takes over 400 ms. No shimmer.

### Text button (`.text-button`) and "show more" (`.show-more`)

A text button is Subheadline semibold in `text`, at least `tap` high: "Try again", "Send again",
"Delete". Stop is `stop.fill` and "Stop" in `bad` (`.text-button.stop`). "Show all 212 lines" is
Subheadline muted, at least `tap` high, and says the number.

### Chat (`.chat`)

Messages `space-xl` apart, the parts of one message `space-s` apart. Built on a `ScrollView`
with a `LazyVStack`, anchored at the bottom.

| Part | Class | Look |
|---|---|---|
| A day | `.day` | Footnote, muted, centered: "Today", "12 June" |
| Your message | `.mine` and `.bubble` | Body on `panel`, `r-bubble`, at the trailing edge, at most 80% wide |
| Under your message | `.under` | Footnote, muted: "Not sent yet". A refusal in `bad` with `xmark`, then "Send again" and "Delete" |
| A bot's message | `.says` | Body, full width, no bubble. In a channel `.who` over it: spark, name in the bot's hue (Subheadline semibold), time muted |
| What a bot did | `.fold` | 44 high to tap. `chevron.right`, "read 3 files, ran 1 command", the time at the trailing edge; Subheadline, muted. Open: `.steps`, one line each, a failed one with `xmark` in `bad` |
| Forge's line | `.forge-line` | Footnote, muted, no mark: "#58 done · developer" |
| A bot's Markdown | `.md-heading`, `code`, `a`, `ul`, `.table`, `.code-block` | The mark colors. A code block has an `edge` outline, its language in muted, and never scrolls sideways in a chat: it wraps or shows "Show all" |
| A reply being written | `.caret`, `.live` | A block caret after the last word. Under it the bot's status at the leading edge and Stop at the trailing edge |
| An ask where it arose | `.ask-notice` | A `panel` row, `r-box`, at least `control` high: `diamond.fill` in `accent`, the ask's head, `chevron.right`. It opens the ask's sheet |
| Pictures | `.pictures`, `.picture` | 132 by 96, `r-picture`, at most four. Yours at the trailing edge over your bubble, a bot's under its words |
| A picture's note | `.picture-note` | Footnote, muted: "from outside" |
| A picture not kept | `.picture.gone` | `photo` and "no longer kept" on `raised` |
| To the newest | `.to-newest` | A round glass button with `arrow.down`, centered over the field, only when you've scrolled up |

- **Your bubble is `panel`, not amber.** Amber is what you're about to send, not what you sent.
- **A bot's words are never in a bubble,** and yours never out of one.

### Message field (`.composer`, `.field`)

Built on `TextField(axis: .vertical)` in a shape of ours, in the system's glass, `space-m` from
the sides, above the keyboard or the home indicator.

- **Parts:** `plus` at the leading edge (the system's menu: Photo Library, Take Photo), the text, the send
  button at the trailing edge. Each button is `tap` by `tap`; the send button's disc is 32.
- **Placeholder** says where it goes: "Write to ops", "Write in #csv-export", "Comment on #62".
- **Send** is `raised` with a muted arrow when there's nothing to send, `accent-fill` with
  `on-accent` when there is (`.ready`).
- **Attached pictures** stand in the field above the text, 68 square, each with a remove button
  whose tap area is `tap` by `tap`.
- **In a channel,** a line above the field says what sending does (`.starts`): "Sending starts
  designer, on #62", or "Sending starts no bot. Name one with @." After "@", the bots that can be
  named stand above the field as chips (`.chip`, `tap` high).
- **It grows** to six lines, then scrolls inside.
- **Not connected:** it stays on. What you send is held and shown under your bubble as "Not
  sent yet".

### Ask (`.ask`)

A sheet on `panel`. Its parts in this order, `space-l` apart, in one scroll:

1. **Head** (`.ask-head`): `diamond.fill` in `accent` and the Mac's sentence in Title 3.
2. **Warning** (`.warning`), when there is one: `exclamationmark` in `bad` and the sentence in
   Subheadline `text`.
3. **Box** (`.box`): on `canvas`, `r-box`. Everything that isn't Forge's, and nothing that is but
   the names its parts stand under. A command is `.command`: Callout monospaced, wrapped at
   spaces, later lines set in by two characters. A bot's words are `.bot-words` in Body. A
   change is `.change`: Footnote monospaced, a removed line in `bad` with "−", an added one in
   `good` with "+". Inside the box, `in` and `reason` are facts (`.facts`).
4. **Facts** (`.facts`): the Mac's names in muted, the values in `text`, Subheadline, two
   columns. One column at the accessibility sizes.
5. **Answers** (`.answers`): see below.
6. **Under the answers** (`.under-answers`): Footnote, muted. A refusal is Subheadline in `bad`
   with `xmark` (`.refused`).

**The answers, by what the ask is:**

| Ask | Answers | Look |
|---|---|---|
| Signed (permission, budget, run's start, gate) | Two | Two `.button`s, one above the other, the "once" answer first. Both `raised` with `text`, both the same size and weight, **both with `faceid`** before the label. Neither is amber, neither is red |
| Question with choices | Each choice, then "Answer in words" | Each a `.choice`: `raised`, `r-box`, at least `control` high, the label at the leading edge, whole, wrapping. "Answer in words" is `.choice.in-words`: an `edge` outline, muted. Tapped, it's a text field with the send button (`.writing`) |
| Question without choices | The field at once | `.choice.writing` |
| Mention | "Seen", then a row that opens the chat | A `.button` without a symbol, and a `.row` with `chevron.right` |
| Answered on the Mac | None | `.on-mac`: `laptopcomputer`, "Answer this on your Mac" in semibold, the reason in muted |
| Already answered | None | `.answered`: `checkmark` and how it stands, muted: "Allowed once on your Mac at 10:45." |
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

A card, a bot and a run start with a head in the content, not in the bar: the thing's name in
Title 2 (a card's number before it in muted regular), then one muted line in Subheadline. Under
it, `.block`s `space-l` apart: an ask's notice if one waits, the description (`.md`), `.facts`,
then lists under section labels. The Factory tab is `.group`s of `.item`s under section labels
("Needs a look", "Now", "Next", "Done lately"), each item a lead, two lines and a time.

### First run (`.alone`)

One thing per screen, centered in the upper half, with the buttons at the foot (`.foot`): the
app's mark, one Title 1 line on the welcome screen (Title 2 on the others), one muted Body sentence. The six digits are Large Title monospaced
in two groups of three. The camera's finder is a square with `r-picture` corners. A failure
stands above the buttons as a `.failure`.

### App lock (`.lock`) and notifications

The lock is the canvas with the app's mark and one standard button, "Unlock", with `faceid`. It
shows nothing of the factory. A notification is the system's, with the app's icon and one of two
sentences: "A bot needs you", "A bot answered you".

## Motion

The system's motion, and little of ours. Nothing moves to draw the eye.

| What | How |
|---|---|
| Push, pop, sheet, menu, tab change, keyboard | The system's, untouched |
| A reply being written | Text appears as it comes. The view stays at the bottom unless you've scrolled up. No typing dots |
| A working bot's avatar | It spins: eight frames, one every 220 ms ([Sparks and avatars](#sparks-and-avatars)) |
| A fold opening | The system's default spring (`.snappy`), height only |
| A row arriving or leaving a list | Fade and move, 0.2 s. An ask leaving Waiting after you answered it: the same |
| An ask's content changing | Cross fade, 0.2 s, then the answers off for 2 s |
| A skeleton to its list | Cross fade, 0.2 s |
| The reach line arriving or leaving | Fade, 0.2 s; the content moves down with it |
| Progress | The system's `ProgressView`. No bar that fills by itself |

**Reduce Motion:** every move of ours becomes a fade of the same length, the fold opens
without a spring, and an avatar doesn't spin. **Nothing pulses, shimmers, bounces or loops** but
a working bot's avatar and the system's progress view.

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
- **A name isn't dressed:** `developer`, not "Developer Bot"; `#csv-export`, not "the csv-export
  channel".

## States every screen has

Draw and build each for every screen. A screen isn't done without them.

| State | What shows |
|---|---|
| First load | Nothing for 400 ms, then three skeleton rows. The bar and tabs are there at once |
| Empty | One muted sentence at the top that says what would be here and how it comes about |
| Long | Text over 4,000 characters or a block over 40 lines ends in "Show all 48,210 characters" or "Show all 212 lines". A list over its limit ends in "Show all 37". An ask shows everything |
| Failed | The Mac's words where the thing would be, with "Try again" when that can help. What was already shown stays |
| Mac away | The reach line. Content as it stood, counters that would go stale removed, answers off with "Connect to answer", the message field on |
| Not known | A state or a kind the app doesn't know is its word in muted with no mark. An ask it doesn't know says so and sends you to the Mac |
| Gone | One muted sentence: "Card #62 isn't there any more." |

## Accessibility

- **Dynamic Type:** every text is a text style. At the accessibility sizes a row's tail goes
  under its text, facts become one column, a command's words may break, buttons grow with their
  labels, and nothing is cut to one line. Fixed: a picture's thumbnail and the bars, which are
  the system's and show a large label on a long press.
- **VoiceOver:** a row is one element: its name, its state's word, what a tap does ("developer,
  asks you to run a command, button"). The Waiting mark reads "4 wait for you". A spark is
  hidden; the name says who. A status reads its word once, not its mark. An ask reads in its
  order: head, warning, box, facts, answers; a command is read as it's written, with the marks
  for hidden characters; a signed answer reads "Allow once, asks for Face ID". A picture reads
  who sent it and when.
- **Contrast:** the table under [Color](#color). No text is set at less than 4.5 to 1 but a
  control that's off.
- **Color is never alone:** a state has a mark and a word, a change has "+" and "−", a link is
  underlined, a refusal has `xmark` and words.
- **Tap areas:** at least 44 by 44, with at least 8 between two. Where a mark is smaller (the
  send disc, a picture's remove button) the area around it is still 44.
- **Reduce Motion, Reduce Transparency:** fades for moves; the system swaps its glass for a
  solid ground, and the message field takes `panel`.
- **One hand:** what you tap most (send, an answer, the tabs) is in the lower half where the
  content allows. An ask's answers follow its content, which comes first for safety.

**At the accessibility sizes** what stood side by side stacks: a row's tail and a time go
under its text, the facts' names go over their values, "Stop" goes under the status. A first-run
screen drops its mark and scrolls, with its buttons after the words and no longer pinned. A
command breaks inside a word when a word is longer than the line; nothing is cut.

## Do's and don'ts

**Do**

- Use a role's name, a text style and a space from this file. Add one here before using a new
  one.
- Put the thing that needs the person first on the screen.
- Keep a list's left edge on one line.
- Show an ask whole, in its order, in the Mac's words.
- Draw every state before calling a screen done.
- Take the system's control when there is one.

**Don't**

- Don't use amber for anything but what waits for you and what you send.
- Don't make one answer of an ask bigger, brighter, nearer or earlier than it has to be, and
  never give it the accent or a swipe.
- Don't put a bot's words outside the box of an ask, or Forge's inside it.
- Don't repeat on a screen what it already says: a title that names the tab, a count over a
  list, a label before a value that explains itself.
- Don't box rows into cards, draw a border around a group, or put a color stripe at a side.
- Don't use a gradient, a glow, a shadow under content or glass of our own.
- Don't use a large title, a centered paragraph outside first run, or all capitals.
- Don't show an error in an alert, or progress that isn't real.
- Don't cut a command, a path, a question or a choice, at any text size.
- Don't write a size, a color value or a safe-area number in code.

## Not settled

| What | Stands now | Who decides |
|---|---|---|
| The app's icon | Settled by Onur: the amber diamond on `canvas`, nothing else (the mockups' mark has it on `panel`). Not a starburst, which would read as another company's mark. Not drawn yet | The designer, on its own card |
| Increase Contrast | Not designed | The designer, on its own card |
| The sparks' face on iOS | Unconfirmed, see [Sparks and avatars](#sparks-and-avatars) | `ios-developer` checks, the designer decides |
| The safe area's numbers, a sheet's corner radius, the tab bar's size | Mockup guesses. The system's own in the app | Nobody: never copied |
| Whether iOS 27 runs on a 375 wide phone | The spec says yes (its §8.1). The mockups hold at 375 either way | |
| The Claude app's message field, tab bar and dark look | Not seen. Nothing here depends on them | |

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
| `bots`, `bots-light` | The first bot that asks you, in amber | State is a mark and a word. One left edge for names. No count over the list |
| `bots-states` | The avatars | Each state has its own shape: dots, `…`, `■`, or none. The names stay on one line |
| `bots-mac-away`, `bots-relay-away`, `bots-offline` | The reach line | Nothing says "connected". "working" stands without its minutes |
| `bots-loading`, `bots-empty`, `bots-failed` | The skeleton, the sentence, the failure | The bar and tabs are there. What's known stays under a failure |
| `factories` | The chosen factory | A factory that isn't loaded says why under its name, and can still be chosen. Settings is last |
| `chat`, `chat-light` | The newest words, at the bottom | Yours in a bubble, the bot's without. Stop is red and at the trailing edge, away from send |
| `chat-held` | "Not sent yet" under your message | A held message looks sent to nobody: it says so |
| `chat-empty` | The one sentence | The field is on |
| `chat-ask` | The ask's notice | The notice is the Mac's line for the ask and opens it: no answer is given from the chat |
| `chat-long` | The text, then "Show all 212 lines" | Nothing scrolls sideways. The count is said |
| `chat-failed` | The refusal under your message | The Mac's words, then "Send again" and "Delete" |
| `channel` | The message being written | The line over the field says which bot sending starts |
| `channel-pictures` | The pictures | "from outside" stands under a picture that is. A picture not kept says so |
| `channel-mention` | The bots that can be named | Each chip is 44 high. The line says sending starts no bot yet |
| `picture`, `picture-outside` | The picture, whole | The line under it says a bot made it, and that Forge never asks anything inside one |
| `waiting`, `waiting-empty`, `waiting-mac-away` | The first thing you can answer | What you can answer here comes first; "Answered on your Mac" is its own group. No count in the title |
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
| `ask-mention` | What the bot wrote | "Seen" and "Dismiss it" have no Face ID symbol. The row under them opens the chat |
| `ask-on-mac` | The change | Shown as fully as a signed ask, with no answers |
| `ask-unknown` | "Something new waits for you" | Never a guess at what it is, never an answer |
| `board`, `board-empty`, `board-long` | The first column's heading | One list. A card's number is muted, its title isn't. "Show all 37" at Done's end. An empty column is its heading alone |
| `card`, `card-gone` | The title | An ask that waits stands right under the head. The field comments, it doesn't edit |
| `factory`, `factory-end`, `factory-empty` | "Needs a look", when there is one | What failed is first. No meters, no charts |
| `bot` | The spark and name | Runs under it, newest first, each with its state |
| `routines`, `routine` | The names | "off after failing" is red with `xmark`. No switch: a phone doesn't turn one on |
| `runs`, `run`, `run-failed` | The state | Stop only while it runs. A failure's words are the Mac's |
| `settings`, `settings-forget` | This Mac's name | Nothing says "connected". "Forget this Mac" is last, red, and asks first |
| `update` | "Update Forge on your Mac" or "Update Forge on this phone" | Says which side is older. Nothing kept shows behind it |
| `not-let-in`, `not-your-mac` | The sentence | Says what happened and that nothing was sent. Three ways on: try, pair again, forget |
