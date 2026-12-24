---
name: ios-design
description: How to design or change a screen of Forge's iPhone app, from the question the screen answers to a mockup ios-developer can build without guessing. Use whenever a card asks for a new screen, a new state, or a change to how the app looks or reads.
license: MIT
metadata:
  owner: forge-dev
  applies_to: "apps/ios/DESIGN.md, apps/ios/PRODUCT.md, docs/design/ios/**"
---

# Designing a screen of Forge for iPhone

These steps are binding for every design of the iPhone app. They're short on purpose. What the
app looks like is in [apps/ios/DESIGN.md](../../../apps/ios/DESIGN.md); this file is how you get
from a card to a mockup that agrees with it. Where a rule comes from Apple, its page is linked:
read the page when the rule is in doubt, not from memory.

You don't edit files. Your answer holds the exact text of every file that changes, and
ios-developer writes it and renders it.

## 1. Read, in this order

1. The card, and what it links.
2. [apps/ios/PRODUCT.md](../../../apps/ios/PRODUCT.md): who holds the phone and why.
3. The screen's section of [docs/spec-ios.md](../../../docs/spec-ios.md): what it shows, its
   states, its sentences, what each control calls. **The words are the spec's.** If a design
   needs a word or a behavior the spec doesn't have, design with what's there and say what should
   change and why. Never edit a spec.
4. [apps/ios/DESIGN.md](../../../apps/ios/DESIGN.md), whole the first time on a card.
5. The mockups nearest to yours in [docs/design/ios/](../../../docs/design/ios/README.md), as
   HTML, and their pictures if the card has them.

## 2. Say what the screen answers

Before any layout, write three lines. They go at the top of your answer.

- **The question:** the one thing the person wants to know or do here, as they'd say it. "Which
  bot needs me?" "May it run this?"
- **First:** what the eye lands on first. There's exactly one.
- **Must not go wrong:** the mistake that would cost the person something: a cut command, an
  answer that's too easy, a state read wrong.

If you can't write them, ask the lead what the card is for. A screen that answers two questions is
two screens, or one question and a row that opens the other.

## 3. Start from what's there

- **A new screen is nearly always a list, a page or a sheet** that exists: rows under section
  labels, a page head with blocks, an ask. Find the mockup with the same shape and change its
  content.
- **A new component is a last resort.** First ask whether a row, a fact, a status, a text button
  or an empty line says it. If none does, design the component once, with its parts, sizes,
  states and the system control it's built on, and give the text for DESIGN.md's Components
  section in the same answer.
- **A new color, text style or distance is a change to DESIGN.md first.** Never a one-off in a
  page.

## 4. What iOS decides

Take the system's part without changing it:

| For | Use | Apple's page |
|---|---|---|
| Moving between the three areas | The tab bar | [Tab bars](https://developer.apple.com/design/human-interface-guidelines/tab-bars) |
| Going into a thing and back | The navigation stack, its back button and swipe | [Toolbars](https://developer.apple.com/design/human-interface-guidelines/toolbars) |
| A task over the screen: Waiting, an ask, pasting the code | A sheet, large or medium | [Sheets](https://developer.apple.com/design/human-interface-guidelines/sheets) |
| A short list of choices from a button | A menu | [Menus](https://developer.apple.com/design/human-interface-guidelines/menus) |
| "Are you sure" before something that can't be undone | A confirmation dialog | [Action sheets](https://developer.apple.com/design/human-interface-guidelines/action-sheets) |
| Every size of text | The text styles and Dynamic Type | [Typography](https://developer.apple.com/design/human-interface-guidelines/typography) |
| Every icon | SF Symbols | [SF Symbols](https://developer.apple.com/design/human-interface-guidelines/sf-symbols) |
| Glass, blur, what floats | The system's materials, on bars and controls only | [Materials](https://developer.apple.com/design/human-interface-guidelines/materials) |
| Light and dark, contrast | Color roles in both appearances | [Color](https://developer.apple.com/design/human-interface-guidelines/color), [Accessibility](https://developer.apple.com/design/human-interface-guidelines/accessibility) |

**Where the app leaves iOS, and may:** DESIGN.md names each place and why (the tab bar hidden on
pushed screens, no large titles, the message field's shape, an ask's answers stacked and alike,
errors in place and never in an alert, lower case for the Mac's own words). **Leave it anywhere
else only** when you can finish the sentence "the person gains … and loses nothing iOS gave
them", and write that sentence in DESIGN.md.

**Never draw your own** tab bar, back button, sheet, switch, menu, alert, progress ring or
keyboard bar. In a mockup they're stand-ins from the stylesheet.

## 5. Lay it out

1. Put **First** at the top of the content, or at the bottom in a chat.
2. Order the rest as the person reads it. In an ask the order is fixed: head, warning, box,
   facts, answers, what's under them.
3. Give every line a text style and a color role from DESIGN.md, and every gap a named space.
4. Keep one left edge. Keep each list's rows the same shape.
5. Strike what's said twice. Read the screen aloud: a word heard twice goes, unless it's the
   Mac's own line.
6. Check each thing that's tapped is 44 by 44, and that two of them have 8 between.
7. Give amber to what waits for the person or what they're about to send, and to nothing else.

## 6. Draw every state

A screen isn't designed until each of these is drawn or ruled out in a sentence: **first load,
empty, long, failed, Mac away, not known, gone.** DESIGN.md's "States every screen has" says
what each shows. An ask also has: answers off, changed while open, answered elsewhere, refused,
answered on the Mac only.

Then say what **VoiceOver** reads for each row and control, and what the screen does at the
**largest text size** and with **Reduce Motion**.

## 7. Write the mockup

How the pages and the stylesheet work, with a page to copy from:
[references/mockups.md](references/mockups.md). The rules that are checked:

- One file per screen or state in `docs/design/ios/`, named `<screen>` or `<screen>-<state>`.
  Keep a name the spec links.
- **Only the stylesheet's classes and variables.** No `style` attribute, no number, no color
  value in a page. What's missing is added to `ios.css` under the name DESIGN.md gives it.
- The made-up factory is the same on every page: acme, the project shop, the six bots with their
  sparks and hues, cards #58 to #72, the time 10:44.
- A symbol is `<i class="sym sym-…">` named after its SF Symbol. A new one needs its name checked
  in Apple's SF Symbols app first, and a line in DESIGN.md's Symbols table.
- Add the file to `docs/design/ios/README.md` and to DESIGN.md's table of screens.

## 8. Look at it

A mockup that wasn't looked at isn't done. Ask ios-developer to run
`docs/design/ios/render.sh` and name the pictures, then open each one:

| Pass | Command's arguments | Look for |
|---|---|---|
| 1 | `402 dark large` | Hierarchy, rhythm, one left edge, what's said twice |
| 2 | `393 dark large`, `375 dark large` and `440 dark large` | Lines that now wrap or cut, and what stretches thin at 440. On 375: no island, a short screen, the last button still reachable |
| 3 | `402 light large` | Every color role still reads. Run `contrast.py` if a color changed |
| 4 | `393 dark ax3`, and `xxxl` for a dense screen | Rows stack, nothing is cut, buttons grow, an ask is still whole |

For each picture, check in this order: the first thing the eye lands on is **First**; the left
edges; the gaps between parts; text that touches, overlaps or is cut; each state's mark and word;
amber. Fix and render again until a pass finds nothing. Say in your answer which passes you
looked at.

Measure the pages: `python3 forge/skills/ios-design/references/measure.py docs/design/ios 402
large`, and again at 375, 440 and `ax5`. It must find nothing.

If a color changed: `python3 forge/skills/ios-design/references/contrast.py
docs/design/ios/ios.css`, and put the new numbers in DESIGN.md's table. Text needs 4.5 to 1.

## 9. Hand over

Your answer, in this order:

1. The three lines of step 2.
2. Each file with its whole new text, or the exact change: the mockup, `ios.css` if it grew,
   DESIGN.md, the README.
3. For ios-developer: the system control each part is built on, what moves and how, the haptic,
   what VoiceOver says.
4. The states you drew and the ones you ruled out.
5. What you left out and why, and what a spec should change.

## Mistakes this app has made or nearly made

- **Amber on "Allow once".** No answer of an ask has the accent, ever.
- **Face ID's symbol on one of two signed answers.** Both are signed, so both carry it.
- **A summary over a list** ("4 waiting" above four rows), or a title that names the tab.
- **A bot's sentence outside an ask's box,** or Forge's inside.
- **A command cut with "…", folded, or scrolled sideways.**
- **Rows boxed into cards,** which makes a list read as a web page.
- **A spark with a hue that doesn't match the terminal.** The hue comes from the bot's id.
- **A spark drawn as an icon,** in a symbol face at regular weight. It's a bold character in a
  monospaced cell, and in a list it's the three-cell avatar whose shape says what the bot does.
- **A heading smaller than the rows under it.** A board's column is Title 3 over Body rows.
- **A state as a colored dot alone.**
- **"Connected" said anywhere.** Only being away is said.
- **A layout checked only at 393, dark, default text.**
- **A size, a color value or a safe-area number copied from a mockup into the app.**
- **A stand-in mistaken for a design:** the mockup's tab bar, glass and sheet are imitations.
