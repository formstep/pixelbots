# The checks, one by one

How to see each in a Simulator picture. Open the app's picture and the mockup's in the same step
with `read_file`. A picture from an iPhone 15 Pro is 1179 by 2556 pixels: 3 pixels are 1 point. A
mockup's picture from `render.sh` is 2 pixels to the point. Compare in points.

The numbers here are for the default text size, unless a line says otherwise.

## Color

| Check | How to see it |
|---|---|
| The accent only where it's the person's | Find every thing in the accent. Each is `diamond.fill`, a send button that's ready, the one forward button of first run, or a switch that's on. An accent word, tab, cursor or link is a finding |
| Color in the mark only | In a status the diamond is in the accent, the dot green, the xmark and the square red. "asks you", "failed", "interrupted" and "Stop" are `text`; "working", "queued" and "done" are `muted` |
| No accent answer | In every ask picture, both answers are the neutral raised fill |
| A bot's hue | On its spark, and on its name over a message in a channel. Its words are `text` |
| Neutral greys | The ground and the fills have no blue in them |
| Roles, not values | In light, look for anything still dark-only: a gray box that didn't turn, white text on a light ground |
| Contrast | For text that looks faint, take the two colors from the picture and compute. Text under 4.5 to 1 is a finding, unless the control is off |

## Type

| Check | How to see it |
|---|---|
| The style per line | Against DESIGN.md's Type table. A page's name 22 bold, a section label 17 muted, a row's first line 17, its second 15, an ask's head 20 semibold |
| Weights | Regular, semibold, and bold for Title 1, Title 2 and the pairing digits. A name in a list is regular. A bot you name with @ is semibold |
| Monospaced | A command, a path, a branch, code, a change, the pairing digits. Besides those only the sparks and a channel's `#` |
| Case | Labels and buttons in sentence case. Bot names, channels, states, fact names lower case |
| Digits | Times in a column line up |

## Space and alignment

| Check | How to see it |
|---|---|
| One left edge | Draw a line down the picture at 20 points. The page's name, the labels and the column of the sparks start on it. A spark's ink is narrower than its column, so it may start 1 or 2 further in, and a `#` about 5 |
| The rows' text | A second line at 52 (`margin`, `lead`, `space-m`). Both lines of every row with a lead start on it |
| What stands further out | Only the dock and the top bar's buttons, at 16 from the screen's sides |
| Gaps | Between messages 24, between the parts of a reply 12, between an ask's parts 16. A section label has 24 over it besides the 12 of the row before. A gap that's 2 or 3 off is a finding by eye; say "by eye" |
| Nothing touches | No text against an edge, a symbol or other text |

## Lists and rows

| Check | How to see it |
|---|---|
| One row on all three tabs | Open Bots, Board and Factory together. The text starts at the same place, and a row with two lines of text is 70 high, one with a single line 46 |
| No lines, no cards | Nothing under a row, between groups or around them. No fill and no shadow |
| Arrow | `chevron.right` only where rows that open something are mixed with one that doesn't, as Routines and Runs beside Tokens today. None on a bot, a channel, a card or a run |
| Time | On the second line, after " · ". Never in a column of its own |
| First line | A bot's name is one line. A card's title wraps whole. A line of the Factory tab ends after two lines |
| Spark | One cell, the terminal's character for that bot, bold, in its hue. No dots or badges beside it. Its middle is on the middle of the row's first line |
| Working | The spark spins, so the picture may show any of `✢ ✶ ✻ ✽ ✻ ✶ ✢ ·`. Queued, interrupted and asking don't change it |
| Channel | `#` in `muted`, regular, no louder than the name. Who is in it stands after the name |
| Card without a bot | `circle.dashed`, and "no bot yet" on its second line |
| Unread | An 8 point dot in `text`, not in the accent |
| Page's name | In the page, over the list, on each tab's first screen. On Board the project follows it, muted |
| No summary | Nothing above a list counts or names what the list shows. A board's column keeps its count |

## Under the bar and over the dock

Look at a picture scrolled part of the way, one at the list's end, and a chat. Do it in light too,
where a leftover shows most.

| Check | How to see it |
|---|---|
| Behind the title | Nothing shows through behind a chat's title, or between the bar's buttons |
| Just over the prompt | No readable half line and no hard cut at the prompt's edge. A line that fades out before it is right |
| Beside and under the dock | Only the canvas: nothing beside the prompt, between it and the tabs, or under the tabs |
| A tall prompt | The same holds with six lines in the prompt and with a line over it |
| The list's end | The last line can be scrolled 24 clear of the dock |
| Reduce Transparency | Both fades are solid. Ask for one picture |

## The dock

| Check | How to see it |
|---|---|
| Where it is | On every tab, and on every screen pushed from one. Not on a sheet, first run, the lock or a whole picture. A factory with no bots has the tabs without the prompt |
| The prompt | Solid `field` with a thin outline, no glass, no shadow. 56 high with one line. Its two discs are 36 across and 10 from its ends. A card's prompt has no `plus` |
| The hint | Whole, and it says where the message goes: "Ask lead · @ another bot" on a tab, "Write to ops" in a chat |
| Send | A muted arrow on `raised` with nothing to send. `accent-fill` as soon as there is something |
| The tabs | Three symbols, centered, 12 under the prompt, each 64 by 44 and 16 apart. No word, badge, line or bar around them |
| The chosen tab | Filled, in `text`, on a capsule of `raised`. The others are outlines in `muted`. Filled and outline are the same shape |

### With the keyboard up

| Check | How to see it |
|---|---|
| The tabs | Gone. The prompt stands 8 over the keyboard, with nothing between them |
| Who gets it | On a tab and in a channel, a line over the prompt whenever there's text: the spark, "Sending starts" in `muted`, the bot's name in `text`. On a tab also when it's lead. In a bot's own chat only when the message names a card, or a bot nobody knows |
| The right bot | The name and the spark over the prompt are those of the bot named in the text |
| After "@" | The bots that can be named stand over the prompt, each at least 44 high |
| Growing | Up to six lines, or until it's 8 under the top bar. Then the text scrolls inside |
| After sending from a tab | The keyboard is gone and the tabs are back. The line says who has it and where the answer comes, with `chevron.right` |

## States

| Check | How to see it |
|---|---|
| Mark and word | Every state has both, in the pair DESIGN.md's Status table gives |
| First load | The bar, the page's name and the dock are there at once. Then three still rows as high as real ones. Ask ios-developer whether they wait 400 ms |
| Empty | One muted sentence, the spec's, under the page's name |
| Failed | The Mac's words under the page's name with a red `xmark`, over the rows still shown. No alert |
| Mac away | The reach line first under the bar, over the page's name, with the spec's words. The minutes after "working" gone. Every spark still, as the bot's own character. Answers and Stop off. The prompt on |
| Not known | The word in muted, no mark |

## An ask

| Check | How to see it |
|---|---|
| Order | Head, warning, box, facts, answers, the line under them |
| The box | On the canvas color, inside the panel. Only the bot's or the command's text and the names `in` and `reason` in it |
| Whole | Compare the command with the fixture, character for character. No "…", no fold, no sideways scroll. Later lines set in by two characters. Hidden characters marked |
| Text as it is | No Markdown, no link, nothing iOS made tappable (a number, an address) |
| Answers alike | Same width, height, fill, weight. Measure both |
| Face ID symbol | On both answers of a signed ask. On none of a question's or a mention's |
| After the content | Scroll position at the top: for a long command the answers are below the fold, not pinned over it |
| Off | 40%, with the reason under them |
| Elsewhere | Answered: no answers, how it stands. Mac only: no answers, "Answer this on your Mac" and why |

## System parts

| Check | How to see it |
|---|---|
| Top bar | The system's buttons on its glass. No large title. On a tab the middle is empty. Back is a symbol only |
| The Waiting mark | An accent diamond and a count in `text`. It's the only accent in the bar, and isn't there when nothing waits |
| Asks in another factory | A small dot in `text` after the factory's name. Not a diamond, not in the accent |
| Sheet | The system's, with its grabber; one button at the leading edge; as tall as what it holds, between the medium and the large detent |
| Menu, confirmation, progress, keyboard | The system's |

## Large text (AX3)

| Check | How to see it |
|---|---|
| Rows | The trailing part is under the text. Every line wraps. Who is in a channel stands under its name |
| The prompt | It grows with its text. The hint on a tab is "Ask lead", whole. Once you write, the text stands over the two buttons |
| The line over the prompt | It wraps, with the bot's name whole and the spark on its first line |
| The tabs and the top bar | They don't grow. A long press shows the large label |
| Reach line | It scrolls with the list |
| A chat | Code wraps, set in by two characters where a line goes on. "Stop" is under the status |
| Facts | One column: name over value |
| Buttons | The label is whole, the button taller |
| An ask | Still whole. A command's words may break inside a word; nothing is lost |
| Overlap | Nothing over anything |

## Tap areas

Measure what's tapped: at least 132 by 132 pixels on a 3x picture. For a small mark (the prompt's
two discs, a picture's remove button, the project's name on Board) ask ios-developer for the frame
it hit-tests, since a picture shows only the mark.

## What a picture can't show

Ask ios-developer, and look for a UI test that covers it:

- What VoiceOver reads for each row and control, against DESIGN.md's Accessibility section. A
  page's name and a section label are headings.
- **The tabs' traits:** VoiceOver reads them as a tab bar, "Bots, selected, tab, 1 of 3".
- **The tabs' large labels:** at an accessibility size, a long press shows the large symbol with
  its word. Ask for a picture of one.
- **A tap on the chosen tab** goes to the tab's first screen, and there to its top. Each tab keeps
  its place while you're in another.
- **The keyboard:** the prompt moves with it, the tabs fade, and dragging the list down closes it
  with your words still there.
- That "Sending starts developer" is read when it changes, not at every letter.
- That the capsule doesn't slide when the tab changes.
- That every move of ours is a fade with Reduce Motion, and a working bot's spark stands still.
- Which haptic plays, against DESIGN.md's Haptics table.
- That the answers are off for 2 seconds after an ask changed.
