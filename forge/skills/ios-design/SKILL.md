---
name: ios-design
description: How to design or change a screen of Forge's iPhone app or Mac app, from the question the screen answers to a mockup ios-developer can build without guessing. Use whenever a card asks for a new screen, a new state, or a change to how the app looks or reads.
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

## 1. Read, and look, in this order

1. The card, and what it links.
2. [apps/ios/PRODUCT.md](../../../apps/ios/PRODUCT.md): who holds the phone and why.
3. The screen's section of [docs/spec-ios.md](../../../docs/spec-ios.md): what it shows, its
   states, its sentences, what each control calls. **The words are the spec's.** If a design
   needs a word or a behavior the spec doesn't have, design with what's there and say what should
   change and why. Never edit a spec.
4. [apps/ios/DESIGN.md](../../../apps/ios/DESIGN.md), whole the first time on a card.
5. The mockups nearest to yours in [docs/design/ios/](../../../docs/design/ios/README.md), as
   HTML.
6. **The pictures.** `read_file` shows a PNG or a JPEG as a picture. Before you write a line, open
   the screen as it is now, from the Simulator or a render, and whatever the card gives to compare
   it with. If there's no picture, ask for one first. Pictures of a person's own sessions are
   never copied, committed or described beyond what the design needs.

## 2. Say what the screen answers

Before any layout, write three lines. They go at the top of your answer.

- **The question:** the one thing the person wants to know or do here, as they'd say it. "Which
  bot needs me?" "May it run this?"
- **First:** what the eye lands on first. There's exactly one.
- **Must not go wrong:** the mistake that would cost the person something: a cut command, an
  answer that's too easy, a message to the wrong bot, a state read wrong.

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
| Going into a thing and back | The navigation stack, its back button and swipe | [Toolbars](https://developer.apple.com/design/human-interface-guidelines/toolbars) |
| A task over the screen: an ask opened from a chat, Settings, pasting the code | A sheet, large or medium | [Sheets](https://developer.apple.com/design/human-interface-guidelines/sheets) |
| A short list of choices from a button | A menu | [Menus](https://developer.apple.com/design/human-interface-guidelines/menus) |
| "Are you sure" before something that can't be undone | A confirmation dialog | [Action sheets](https://developer.apple.com/design/human-interface-guidelines/action-sheets) |
| Every size of text | The text styles and Dynamic Type | [Typography](https://developer.apple.com/design/human-interface-guidelines/typography) |
| An icon the system draws: back, a sheet's close button, a menu's rows, Face ID | SF Symbols. The app's own icons are Fluent System Icons, regular and filled (DESIGN.md, Symbols) | [SF Symbols](https://developer.apple.com/design/human-interface-guidelines/sf-symbols) |
| Glass, blur, what floats | The system's materials, on the top bar's buttons, sheets and menus only | [Materials](https://developer.apple.com/design/human-interface-guidelines/materials) |
| Light and dark, contrast | Color roles in both appearances | [Color](https://developer.apple.com/design/human-interface-guidelines/color), [Accessibility](https://developer.apple.com/design/human-interface-guidelines/accessibility) |

**Where the app leaves iOS, and may:** DESIGN.md names each place and why: the dock (a prompt over
three tabs of our own), a page's name in the page in Title 2, an ask's answers stacked and alike,
errors in place and never in an alert, lower case for the Mac's own words. **Leave it anywhere
else only** when you can finish the sentence "the person gains … and loses nothing iOS gave
them", and write that sentence in DESIGN.md. What Apple's control gave is then built too: for the
tabs that's [a name for VoiceOver, the large label on a long press, 44 to tap, and a tap on the
chosen one that goes to its top](https://developer.apple.com/design/human-interface-guidelines/tab-bars).

**Never draw your own** back button, sheet, switch, menu, alert, progress ring or keyboard. In a
mockup they're stand-ins from the stylesheet. The dock is drawn: it's ours, and its look is in
DESIGN.md.

## 5. Lay it out

1. Put **First** at the top of the content, or at the bottom in a chat.
2. Order the rest as the person reads it. In an ask the order is fixed: head, warning, box,
   facts, answers, what's under them.
3. Give every line a text style and a color role from DESIGN.md, and every gap a named space.
4. Keep one left edge. Keep each list's rows the same shape.
5. At the foot of every screen but a sheet, first run, the lock and a whole picture stands the
   dock. Check what the page shows just above it.
6. Strike what's said twice. Read the screen aloud: a word heard twice goes, unless it's the
   Mac's own line.
7. Check each thing that's tapped is 44 by 44, and that two of them have 8 between.
8. Give the accent, which is white in dark and near black in light, to the mark of what waits for the person, to its count on the Waiting tab and to the
   send button when it's ready, and to nothing else.

## 6. Draw every state

A screen isn't designed until each of these is drawn or ruled out in a sentence: **first load,
empty, long, failed, Mac away, not known, gone.** DESIGN.md's "States every screen has" says
what each shows. An ask also has: answers off, changed while open, answered elsewhere, refused,
answered on the Mac only. A screen with a prompt also has: writing, and what's said after sending.

Then say what **VoiceOver** reads for each row and control, and what the screen does with
**Reduce Motion**.

## 7. Write the mockup

How the pages and the stylesheet work, with a page to copy from:
[references/mockups.md](references/mockups.md). The rules that are checked:

- One file per screen or state in `docs/design/ios/`, named `<screen>` or `<screen>-<state>`.
  Keep a name the spec links.
- **Only the stylesheet's classes and variables.** No `style` attribute, no number, no color
  value in a page. What's missing is added to `ios.css` under the name DESIGN.md gives it.
- The made-up factory is the same on every page: acme, the projects shop, checkout and mobile
  till, the bots lead, developer, mobile, qa, reviewer and designer with their faces and hues, the
  time 10:44. No time on a page is later than that. The README has the rest.
- An icon is `<i class="sym ph-…">`, with Phosphor's name. A new one needs a line in DESIGN.md's
  table of symbols, and its character in `ios.css` and `Symbol.swift`, from Phosphor's own
  `style.css`. A stand-in for one of the system's own symbols is `<i class="sym sf-…">`.
- A face is `<span class="face f-developer bot-lime">`. Where it stands decides its size.
- Add the file to `docs/design/ios/README.md` and to DESIGN.md's table of screens.

## 8. Look at it

A mockup that wasn't looked at isn't done. Draw it with `docs/design/ios/render.sh`, or ask
ios-developer to, then open each picture yourself with `read_file`, the picture you started from
first:

| Pass | Command's arguments | Look for |
|---|---|---|
| 1 | `402 dark large` | Hierarchy, rhythm, one left edge, what's said twice |
| 2 | `402 light large` | Every color role still reads. Run `contrast.py` if a color changed |

Only this size: the latest iPhone at the normal text size (Onur, 2026-12-30). Draw nothing for older
phones, other widths or larger text.

For each picture, check in this order: the first thing the eye lands on is **First**; the left
edges; the gaps between parts; text that touches, overlaps or is cut; what shows through at the
top bar and over the dock; each state's mark and word; the accent. Fix and render again until a pass
finds nothing. Say in your answer which pictures you looked at, and call a page that nobody has
rendered yet "not rendered".

Measure the pages: `python3 forge/skills/ios-design/references/measure.py docs/design/ios 402
large`, which takes minutes. It must find nothing.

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

## A screen of the Mac app

The Mac app shares the package, the paint and the type; what each page does is in
[docs/spec-mac.md](../../../docs/spec-mac.md), and how it looks is under "The Mac app" in DESIGN.md. Everything
above holds, but for this:

- **Read who it's for first:** somebody who may never have opened a terminal. No word of the machinery: no
  run, trigger, taint or token where "work", "when", "from outside" or "used" says it.
- **The window has a width, not a size.** Design for 1,180 points, then look at the narrowest the window goes to.
- **Everything answers the pointer.** A thing you can click gets lighter under it, never darker or outlined
  so that the text jumps, and what's chosen stays readable when the pointer is over it.
- **No boxes.** A panel is for an ask alone. Elsewhere space and type hold things together.
- **Glass is the prompt's and the search field's.** The light blue shade is the sidebar's.
- **The first answer of an ask has the accent here.** A click is aimed, a tap at a glance isn't, so the phone's
  rule stays the phone's.
- **Motion is short and says something:** where a thing went, or that it opened. Nothing moves by itself but a
  bot's eyes.
- **Look at the window, not at a drawing.** There are no HTML mockups of it: build it, and take its picture in
  dark and in light with the made-up factory (`-demo -open <place> -picture <file>`).

## Mistakes this app has made or nearly made

- **Designing unseen.** The first look was drawn without opening one picture, and Onur called it
  awful.
- **A bar louder than the page.** Three filled symbols with three words on glass outweighed
  everything they led to.
- **Too much bold or colored at once:** semibold names, colored words in several rows, two accent
  marks in one bar. The color is in the mark, and the word is grey or near white.
- **The accent on "Allow once".** No answer of an ask has the accent, ever.
- **Face ID's symbol on one of two signed answers.** Both are signed, so both carry it.
- **A summary over a list** ("4 waiting" above four rows).
- **A bot's sentence outside an ask's box,** or Forge's inside.
- **A bot's question as the head of its ask.** The head is Forge's sentence, always.
- **Forge's line in the serif.** The serif is for what a bot wrote; "failed" and "stopped" in the
  same message are Forge's.
- **A command cut with "…", folded, or scrolled sideways.**
- **Rows boxed into cards,** which makes a list read as a web page.
- **A face or a hue the app picked itself.** Both come from the Mac.
- **A face whose pixel isn't a whole one of the screen,** which blurs its edges, or one that's wider than its
  room, so that it stands on the words beside it: an iPhone has three pixels a point, Onur's Mac has one.
- **A bot's light hue on the black stage.** The ground behind a whole picture is black in light
  too, so a hue there always has its dark value. Render `picture` and `picture-outside` in light
  when a bot's hue changes.
- **A state as a colored dot alone.**
- **"Connected" said anywhere.** Only being away is said.
- **Half a line showing at the prompt's edge or behind a bar's title.**
- **A layout checked only in dark.**
- **A size, a color value or a safe-area number copied from a mockup into the app.**
- **A stand-in mistaken for a design:** the mockup's glass, sheet, menu and keyboard are
  imitations.
