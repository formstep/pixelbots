# The checks, one by one

How to see each in a Simulator picture. Open the app's picture and the mockup's in the same step
with `read_file`. A picture from an iPhone 15 Pro is 1179 by 2556 pixels: 3 pixels are 1 point. A
mockup's picture from `render.sh` is 2 pixels to the point. Compare in points.

The numbers here are for the default text size, unless a line says otherwise.

## Color

| Check | How to see it |
|---|---|
| The accent only where it's the person's | Find every thing in the accent. Each is the field of what waits for you, the count on its tab, a send button that's ready or the one forward button of first run. In the Mac app also a chosen row's symbol, the first answer of an ask and a switch that's on. An accent word, tab, cursor or link is a finding |
| Color in the mark only | In a status the field is in the accent, the tiles of "working" green, the broken block of "failed" the soft red (`bad-soft`), the square red. "needs you", "failed", "interrupted" and "Stop" are `text`; "working", "queued" and "done" are `muted` |
| No accent answer | In every ask picture, both answers are the neutral raised fill |
| A bot's hue | On its face, and on its name over a message or a card's text. Its words are `text` |
| Black | The ground is black in the dark and white in the light. Only the Mac app's sidebar has a shade of blue |
| Roles, not values | In light, look for anything still dark-only: a gray box that didn't turn, white text on a light ground |
| Contrast | For text that looks faint, take the two colors from the picture and compute. Text under 4.5 to 1 is a finding, unless the control is off |

## Type

| Check | How to see it |
|---|---|
| The style per line | Against DESIGN.md's Type table. A page's name 22 bold, a section label 17 muted, a row's first line 17, its second 15, an ask's head 20 semibold |
| Weights | Regular, semibold, and bold for Title 1, Title 2 and the pairing digits. A name in a list is regular. A bot you name with @ is semibold |
| Monospaced | A command, a path, a branch, code, a change, the pairing digits. Nothing else |
| Case | Labels and buttons in sentence case. Bot names, states, fact names lower case |
| Digits | Times in a column line up |

## Space and alignment

| Check | How to see it |
|---|---|
| One left edge | Draw a line down the picture at 20 points. The page's name, the labels and the faces start on it. An icon is narrower than a face and stands in the middle of the same column |
| The rows' text | A second line at 64 (`margin`, `lead`, `space-m`), at 72 in the list of bots. Both lines of every row with a lead start on it |
| What stands further out | Only the dock and the top bar's buttons, at 16 from the screen's sides |
| Gaps | Between messages 24, between the parts of a reply 12, between an ask's parts 16. A section label has 24 over it besides the 12 of the row before. A gap that's 2 or 3 off is a finding by eye; say "by eye" |
| Nothing touches | No text against an edge, a symbol or other text |

## Lists and rows

| Check | How to see it |
|---|---|
| One row on all three tabs | Open Waiting, Projects and Bots together. The text starts at the same place, and a row with two lines of text is 70 high, one with a single line 46 |
| No lines, no cards | Nothing under a row, between groups or around them. No fill and no shadow |
| Arrow | Only where DESIGN.md's Row section has one. None on a bot, a project, a card or a run |
| Time | On the second line, after " · ". Never in a column of its own |
| First line | A bot's name is one line. A card's title wraps whole |
| Face | The bot's own shape and hue, with its mouth and its light (DESIGN.md, Faces), every pixel sharp. No dot or badge on it. It begins 4 under the row's top line and never touches the words beside it |
| Working | A face may be caught with its eyes shut or aside, or its mouth open. No state changes its shape or color |
| Card without a bot | `circle-dashed`, and "no bot yet" on its second line |
| Unread | An 8 point dot in `text`, not in the accent |
| Page's name | In the page, over the list, on each tab's first screen |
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
| The hint | Whole, and it says where the message goes: "Write to lead · @ another bot" on a tab, "Write to shop · @ a bot" in a project |
| Send | A muted arrow on `raised` with nothing to send. `accent-fill` as soon as there is something |
| The tabs | Three symbols, centered, 12 under the prompt, each 64 by 44 and 16 apart. No word, badge, line or bar around them |
| The chosen tab | Filled, in `text`, on a capsule of `raised`. The others are outlines in `muted`. Filled and outline are the same shape |

### With the keyboard up

| Check | How to see it |
|---|---|
| The tabs | Gone. The prompt stands 8 over the keyboard, with nothing between them |
| Who gets it | A line over the prompt whenever there's text: the face, "Sending starts" in `muted`, the bot's name in `text`. In the factory's chat only when the message names another bot, or one nobody knows |
| The right bot | The name and the face over the prompt are those of the bot named in the text |
| After "@" | The bots that can be named stand over the prompt, each at least 44 high |
| Growing | Up to six lines, or until it's 8 under the top bar. Then the text scrolls inside |
| After sending from a tab | The keyboard is gone and the tabs are back. The line says who has it and where the answer comes, with `chevron.right` |

## States

| Check | How to see it |
|---|---|
| Mark and word | Every state has both, in the pair DESIGN.md's Status table gives |
| First load | The bar, the page's name and the dock are there at once. Then three still rows as high as real ones. Ask app-developer whether they wait 400 ms |
| Empty | One muted sentence, the spec's, under the page's name |
| Failed | The Mac's words under the page's name after `warning-circle` in `bad-soft`, over the rows still shown. No alert |
| Mac away | The reach line first under the bar, over the page's name, with the spec's words. The minutes after "working" gone. Every face still. Answers and Stop off. The prompt on |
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
| What waits | A count in the accent on the Waiting tab, and nothing of it in the bar. It isn't there when nothing waits |
| Asks in another factory | A small `tray` in `muted` after the factory's name. Not a dot, not in the accent |
| Sheet | The system's, with its grabber; one button at the leading edge; as tall as what it holds, between the medium and the large detent |
| Menu, confirmation, progress, keyboard | The system's |

## Tap areas

Measure what's tapped: at least 132 by 132 pixels on a 3x picture. For a small mark (the prompt's
two discs, a picture's remove button) ask app-developer for the frame
it hit-tests, since a picture shows only the mark.

## What a picture can't show

Ask app-developer, and look for a UI test that covers it:

- What VoiceOver reads for each row and control, against DESIGN.md's Accessibility section. A
  page's name and a section label are headings.
- **The tabs' traits:** VoiceOver reads them as a tab bar, "Bots, selected, tab, 3 of 3".
- **The tabs' large labels:** at an accessibility size, a long press shows the large symbol with
  its word. Ask for a picture of one.
- **A tap on the chosen tab** goes to the tab's first screen, and there to its top. Each tab keeps
  its place while you're in another.
- **The keyboard:** the prompt moves with it, the tabs fade, and dragging the list down closes it
  with your words still there.
- That "Sending starts developer" is read when it changes, not at every letter.
- That the capsule doesn't slide when the tab changes.
- That every move of ours is a fade with Reduce Motion, and every face stands still.
- Which haptic plays, against DESIGN.md's Haptics table.
- That the answers are off for 2 seconds after an ask changed.
