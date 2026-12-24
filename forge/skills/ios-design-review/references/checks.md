# The checks, one by one

How to see each in a Simulator picture. A picture from an iPhone 15 Pro is 1179 by 2556 pixels:
3 pixels are 1 point. A mockup's picture from `render.sh` is 2 pixels to the point. Compare in
points.

## Color

| Check | How to see it |
|---|---|
| Amber only where it's the person's | Find every amber thing. Each is `diamond.fill`, "asks you", the Waiting mark, a send button that's ready, or the one forward button of first run. Anything else is a finding |
| No amber answer | In every ask picture, both answers are the neutral raised fill |
| A bot's hue | Spark and name over a message only. Its words are `text` |
| Roles, not values | In light, look for anything still dark-only: a gray box that didn't turn, white text on a light ground |
| Contrast | For text that looks faint, take the two colors from the picture and compute. Text under 4.5 to 1 is a finding, unless the control is off |

## Type

| Check | How to see it |
|---|---|
| The style per line | Against DESIGN.md's Type table. At default size: a row's first line 17, second 15, a section label 13, an ask's head 20 semibold |
| Monospaced | A command, a path, a branch, code, a change, the pairing digits. Nothing else |
| Case | Labels and buttons in sentence case. Bot names, channels, states, fact names lower case |
| Weights | Regular, semibold, and bold only for Title 2 and the digits |
| Digits | Times in a column line up |

## Space and alignment

| Check | How to see it |
|---|---|
| One left edge | Draw a line down the picture at the first text's left side. Every start of a text on the canvas is on it, or on the row-text line `lead + space-m` further in |
| Margin | 20 points from each side of the screen and of a sheet |
| Rows alike | Same height for same content, same gap between first and second line |
| Gaps | Between an ask's parts 16; between messages 20; before a section label 24. A gap that's 2 or 3 off is a finding by eye; say "by eye" |
| Nothing touches | No text against an edge, a symbol or other text. No text under a floating bar without the fade |

## Lists and rows

| Check | How to see it |
|---|---|
| Avatar | Three cells of the same width in every row, the character bold and monospaced, in the bot's hue. Working: a dot either side. Queued: `…`. Interrupted: `■`. Its middle is on the middle of the row's first line |
| Names line up | A line down the names' left side touches every name, whatever the avatars show |
| Hairline | Starts under the text, runs to the screen's edge, absent under a group's last row |
| No cards | Rows sit on the canvas. No fill, border or shadow around a row or a group |
| Chevron | Only on rows where DESIGN.md's component says so |
| Unread | A dot in `text`, not amber |
| No summary | Nothing above a list counts or names what the list shows |

## States

| Check | How to see it |
|---|---|
| Mark and word | Every state has both, in the pair DESIGN.md's Status table gives |
| First load | Three still rows, the bar and tabs present. Ask ios-developer whether it waits 400 ms |
| Empty | One muted sentence, the spec's, at the top |
| Failed | The Mac's words in place, what was shown still shown, no alert |
| Mac away | The reach line first under the bar, with the spec's words; counters gone; answers off with "Connect to answer"; the message field on |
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
| Tab bar | The system's, three tabs with the symbols of DESIGN.md, hidden on pushed screens. The selected one isn't amber |
| Top bar | No large title. Back is a symbol only. The Waiting mark is the only color |
| Sheet | The system's, with its grabber; one button at the leading edge; as tall as what it holds, between the medium and the large detent |
| Menu, confirmation, progress | The system's |

## Large text (AX3)

| Check | How to see it |
|---|---|
| Rows | The trailing part is under the text. Both lines wrap |
| Facts | One column: name over value |
| Buttons | The label is whole, the button taller |
| An ask | Still whole. A command's words may break inside a word; nothing is lost |
| Overlap | Nothing over anything. The bars' own text stays small: that's the system's |

## Tap areas

Measure what's tapped: at least 132 by 132 pixels on a 3x picture. For a small mark (the send
disc, a picture's remove button) ask ios-developer for the frame it hit-tests, since a picture
shows only the mark.

## What a picture can't show

Ask ios-developer, and look for a UI test that covers it:

- What VoiceOver reads for each row and control, against DESIGN.md's Accessibility section.
- That every move of ours is a fade with Reduce Motion.
- Which haptic plays, against DESIGN.md's Haptics table.
- That the answers are off for 2 seconds after an ask changed.
