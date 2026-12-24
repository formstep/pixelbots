---
name: ios-design-review
description: How to check a built screen of Forge's iPhone app from its Simulator screenshots against the mockup and apps/ios/DESIGN.md, in what order to look, what exactly to check, and how to say what's off. Use whenever ios-developer reports a screen as built or changed.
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

## What you need before you look

Ask ios-developer for whatever of this its report doesn't name. Don't check without it.

- The commit (`git show <sha>`), to see which screens and states it touches.
- **Screenshots from the Simulator**, named by screen and variant, for each touched screen:

  | Variant | Why |
  |---|---|
  | iPhone 15 Pro, dark, default text | The base |
  | The same, light | Every color role |
  | The same, dark, text at Accessibility 3 (AX3) | Reflow |
  | The narrowest simulator the app runs on, dark | Wrapping |
  | Each state the screen has: first load, empty, long, failed, Mac away | They're where screens break |
  | For an ask: answers off, changed, answered, refused, Mac only | The same |

- The mockup's picture for each, from `docs/design/ios/render.sh` at the same width and
  appearance.
- For a change to motion, haptics or VoiceOver, which a picture can't show: ios-developer's own
  words on what it does, and the UI test that covers it.

A mockup drawn in a browser is no proof of the app. Only the Simulator's picture is.

## The order to look in

Look at each picture whole before any detail. Then go down this list and stop at the first level
that fails: what's under it will change anyway.

1. **Is it the right screen in the right state?** The data is the made-up factory, the state is
   the one named.
2. **Where does the eye land?** Cover the mockup, look at the build for a second, and name the
   first thing you saw. It must be the one in DESIGN.md's table of screens.
3. **Structure:** the same parts, in the same order, in the same system containers (tab bar or
   not, back or close, sheet or pushed).
4. **Words:** every sentence against the spec, letter for letter. Case too.
5. **The exact checks** below.
6. **The other variants,** each against its own mockup.

## The exact checks

[references/checks.md](references/checks.md) has each with how to see it in a picture. In short:

- **Color:** amber only on what waits for the person and what they send. No answer of an ask is
  amber. A bot's hue on its spark and name only. Green and red always beside a mark and a word.
- **Type:** each line in the text style DESIGN.md gives it; three weights; sentence case; the
  Mac's own words lower case; a command monospaced.
- **Space:** one left edge; a list's rows alike; the gaps from the scale; nothing touching.
- **Measured, not judged by eye:** `forge/skills/ios-design/references/measure.py` lists tap
  targets, margins, hairlines and cut text. Zero findings at 375, 402, 440 and `ax5`.
- **Avatars:** the terminal's character, bold, in three fixed cells, with the shape of the
  bot's state; centered on the row's first line.
- **Rows:** hairline from under the text to the trailing edge, none under the last; `chevron`
  only where DESIGN.md has one.
- **States:** a mark and a word. The reach line when away, nothing that says "connected".
- **An ask:** whole, in order, box on the canvas color inside the panel, answers after the
  content, alike, both signed answers with the Face ID symbol, nothing pinned.
- **System parts are the system's:** the tab bar, back button, sheet, menu, switch and progress
  view look like iOS's own in the picture, not like the mockup's stand-ins.
- **Tap areas:** nothing tapped is under 44 by 44 points (88 pixels at 2x, 132 at 3x).
- **Large text:** rows stacked, facts in one column, nothing cut, nothing overlapping, every
  button's label whole.
- **Light:** every text readable, no dark-only color left, pictures and boxes still set apart.
- **Said once:** nothing on the screen twice.

## How to say what's off

Answer "looks right", or a list. One finding is one line with four parts:

> **Where** (screen, variant, part) · **what it is** · **what it should be** (DESIGN.md's or the
> stylesheet's name, or the spec's section) · **how sure** (measured, or by eye)

- "Bots, dark, developer's row: 'asks you' is `text`. It should be `accent` with `diamond.fill`
  (DESIGN.md, Status). Measured."
- "Ask (command), AX3: 'Allow once' is cut to 'Allow o…'. A button's label wraps and the button
  grows (DESIGN.md, Buttons). Measured."
- "Chat, light: the fold's line sits about 4 points left of the bot's words. One left edge
  (`margin`). By eye."

Order the list by harm: an ask shown wrong first, then a wrong word or state, then what's cut or
overlapping, then color, then space. Name the worst three if there are more than ten, and say
the screen should come back after those.

Give a number only when you measured it in the picture, and say in pixels and points. Never
tell ios-developer how to write the code. Say what the screen should show.

## What isn't a finding

- **A difference between a stand-in and the system's own part:** the tab bar's size, glass, a
  sheet's corners, the status bar, a switch, the keyboard. The app's is right.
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
- An answer of an ask that's amber, bigger than the other, pinned, or reachable before its
  content.
- A signed answer without the Face ID symbol, or an unsigned one with it.
- A bot's words outside an ask's box, or styled as Forge's.
- A state shown by color alone.
- Anything of the factory on the lock screen, in a notification or behind the app lock.
