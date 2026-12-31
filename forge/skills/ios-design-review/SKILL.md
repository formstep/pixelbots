---
name: ios-design-review
description: How to check a built screen of Forge's iPhone app or Mac app from its screenshots against the mockup and apps/ios/DESIGN.md, in what order to look, what exactly to check, and how to say what's off. Use whenever ios-developer reports a screen as built or changed.
license: MIT
metadata:
  owner: forge-dev
  applies_to: "apps/ios/**"
---

# Checking a built screen of Forge for iPhone

These steps are binding for every check of a built screen. The measure is the mockup in
[docs/design/ios/](../../../docs/design/ios/README.md) and
[apps/ios/DESIGN.md](../../../apps/ios/DESIGN.md), and the words in
[docs/spec-ios.md](../../../docs/spec-ios.md). Not your taste on the day.

The mockups' README names the pages still in the old look. Where such a page and DESIGN.md
differ, DESIGN.md holds.

**A page of the Mac app** has no mockup. Its measure is "The Mac app" in DESIGN.md, [docs/spec-mac.md](../../../docs/spec-mac.md)
and "A screen of the Mac app" in the `ios-design` skill. Look at the whole window at 1,180 points and at its narrowest,
in dark and in light, and at a row with the pointer on it, chosen, and both. Then check as below, leaving out what only
a phone has: the dock, the safe areas, 44 points and the Simulator.

## What you need before you look

Ask ios-developer for whatever of this its report doesn't name. Don't check without it.

- The commit (`git show <sha>`), to see which screens and states it touches.
- **Screenshots from the Simulator**, named by screen and variant, for each touched screen:

  | Variant | Why |
  |---|---|
  | iPhone 18 Pro, dark, default text | The base |
  | The same, light | Every color role |
  | Scrolled part of the way, and to the end | What shows under the top bar and over the dock |
  | With a prompt: the keyboard up and a message half written, then just sent | The tabs gone, the line that says who gets it |
  | Each state the screen has: first load, empty, long, failed, Mac away | They're where screens break |
  | For an ask: answers off, changed, answered, refused, Mac only | The same |

  No other phones, widths or text sizes: the app is made for the latest iPhone at the normal text
  size (docs/spec-ios.md §7). A fault seen only elsewhere isn't a finding.
- For a change to the row, the dock or a page's name: all three tabs, since they share them.
- The mockup's picture for each, from `docs/design/ios/render.sh` at the same width (402) and
  appearance.
- For a change to motion, haptics or VoiceOver, which a picture can't show: ios-developer's own
  words on what it does, and the UI test that covers it.

Both sets of pictures belong in a folder under `apps/ios/build/`, which git ignores and
`read_file` can open. Pictures of a person's own sessions are never copied or committed.

A mockup drawn in a browser is no proof of the app. Only the Simulator's picture is.

## The order to look in

**Open the pictures yourself.** `read_file` shows a PNG as a picture. For each variant, open the
app's picture and the mockup's in the same step, so that you see them side by side. Never check
from a description, from the code, or from memory of the mockup. Your answer names the pictures
you opened.

Look at each picture whole before any detail. Then go down this list and stop at the first level
that fails: what's under it will change anyway.

1. **Is it the right screen in the right state?** The data is the made-up factory, the state is
   the one named.
2. **Where does the eye land?** Look at the app's picture first, and name the first thing you
   saw. It must be the one in DESIGN.md's table of screens.
3. **Structure:** the same parts, in the same order, in the same containers (the dock or not,
   back or close, sheet or pushed).
4. **Words:** every sentence against the spec, letter for letter. Case too.
5. **The exact checks** below.
6. **The other variants,** each against its own mockup.

## The exact checks

[references/checks.md](references/checks.md) has each with how to see it in a picture. In short:

- **Color:** the accent only on the field of what waits for the person, its count and the send button when
  it's ready, never on a word or a tab's symbol. In a status only the mark has a color. No answer of an
  ask has it on the iPhone. A bot's hue on its face and name only.
- **Type:** each line in the text style DESIGN.md gives it; three weights, with names in a list
  regular; sentence case; the Mac's own words lower case; a command monospaced.
- **Space:** one left edge; the gaps from the scale; nothing touching.
- **Rows:** the same row on all three tabs. No line under it, no card, and an arrow only where
  DESIGN.md has one.
- **Faces:** the bot's own, every pixel sharp, with room to the row's edge and to the words. The
  second line says the state, not the face.
- **The dock:** the prompt over three symbols, on tabs and on pushed screens. The chosen tab is
  filled, on a capsule.
- **Under the bar and over the dock:** what scrolls has faded out before the bar's title and
  before the prompt. No half line at either edge.
- **Writing:** with the keyboard up the tabs are gone, the prompt stands on the keyboard, and the
  line over it names the bot that sending starts.
- **States:** a mark and a word. The reach line when away, nothing that says "connected".
- **An ask:** whole, in order, box on the canvas color inside the panel, answers after the
  content, alike, both signed answers with the Face ID symbol, nothing pinned.
- **System parts are the system's:** the top bar's buttons, back, sheet, menu, switch, keyboard
  and progress view look like iOS's own in the picture, not like the mockup's stand-ins. The
  prompt and the tabs are ours, and look as drawn.
- **What Apple's tab bar gave is built:** VoiceOver's traits, the large label on a long press, a
  tap on the chosen tab that goes to its top.
- **Tap areas:** nothing tapped is under 44 by 44 points (88 pixels at 2x, 132 at 3x).
- **Light:** every text readable, no dark-only color left, pictures and boxes still set apart.
- **Said once:** nothing on the screen twice.

`forge/skills/ios-design/references/measure.py` measures the mockups, not the app. Zero findings
there say the page you compare with is sound. In the app you measure the picture.

## How to say what's off

Answer "looks right", or a list. One finding is one line with four parts:

> **Where** (screen, variant, part) · **what it is** · **what it should be** (DESIGN.md's or the
> stylesheet's name, or the spec's section) · **how sure** (measured, or by eye)

- "Bots, dark, developer's row: 'needs you' is in the accent. The word should be `text`, with only
  `field` in `accent-fill` (DESIGN.md, Status). By eye."
- "Activity, dark, scrolled: the top half of 'nightly-e2e' shows at the prompt's edge. What
  scrolls is gone before the prompt begins (DESIGN.md, Bars and materials). By eye."
- "Ask (command), dark: 'Allow once' is cut to 'Allow o…'. A button's label wraps and the button
  grows (DESIGN.md, Buttons). By eye."
- "A project, dark: a row's text starts at 210 pixels, 70 points. It should be 64 (`margin`, `lead`
  and `space-m`), as on Activity. Measured."

Order the list by harm: an ask shown wrong first, then a message that could go to the wrong bot,
then a wrong word or state, then what's cut or overlapping, then color, then space. Name the
worst three if there are more than ten, and say the screen should come back after those.

Give a number only when you measured it in the picture, and say in pixels and points. Never
tell ios-developer how to write the code. Say what the screen should show.

## What isn't a finding

- **A difference between a stand-in and the system's own part:** the top bar's glass, a sheet's
  corners, the status bar, a switch, the keyboard and its height. The app's is right. The prompt
  and the tabs aren't stand-ins: their sizes and colors count.
- **The height and curve of a fade.** They're iOS's. What it must hide isn't.
- **A line that fades** as it nears the bar or the dock. That's where the list happens to stand.
- **A face caught in a blink,** or looking aside: the mockup's stands still.
- **Text that renders a point wider or narrower** than the browser drew it, and wraps one word
  differently, when nothing is cut.
- **The safe area's size.**
- **A better idea you had since.** That's a new card. Ask only for what the mockup, DESIGN.md
  or the spec says.
- **What the mockup and DESIGN.md don't settle.** Say it's unsettled, decide it, and give the
  text for DESIGN.md, so the next check has it.
- **Something the commit didn't touch,** unless it's an ask shown wrong. Note it for a card.

When the build is right and the mockup is wrong (iOS does it better, or the mockup broke a rule
of DESIGN.md), say so and give the mockup's new text. The three stay in step: mockup, DESIGN.md,
app.

## Always a finding, whatever else is right

- A command, a path, a question or a choice that's cut, folded or scrolled sideways in an ask.
- An answer of an ask in the accent, bigger than the other, pinned, or reachable before its
  content.
- A signed answer without the Face ID symbol, or an unsigned one with it.
- A bot's words outside an ask's box, or styled as Forge's.
- A message written on a tab with no line that says which bot sending starts, or with the wrong
  bot in it.
- A state shown by color alone.
- Anything of the factory on the lock screen, in a notification or behind the app lock.
