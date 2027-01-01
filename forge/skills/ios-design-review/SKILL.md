---
name: ios-design-review
description: How to check a built Pixelbots iPhone or Mac screen from screenshots against its design and spec, and report exact findings. Use whenever app-developer reports a screen as built or changed.
license: MIT
metadata:
  owner: forge-dev
  applies_to: "apps/ios/**"
---

# Checking Pixelbots' app screens

The measure is [DESIGN.md](../../../apps/ios/DESIGN.md), the appropriate app spec
([phone](../../../docs/spec-ios.md), [Mac](../../../docs/spec-mac.md)) and any current
[phone mockup](../../../docs/design/ios/README.md). DESIGN.md wins over historical mockups.
These are minimum requirements; anything that bothers the person using the app is a finding too.

The Mac has no HTML mockup. Use “The Mac app” in DESIGN.md and the `ios-design` skill.
Inspect the whole window at 1,180 points and its narrowest width, in dark and light, including
hovered, selected and hovered-selected rows. Omit phone-only safe areas, hit-target sizes and
Simulator requirements.

## Require evidence first

Ask app-developer for missing evidence before checking:

- The commit and the touched screens and states.
- Simulator pictures of every touched phone screen at iPhone 18 Pro, 402 points, normal text,
  in dark and light, scrolled partway and to the end.
- Chat with keyboard up and a partial draft, then after sending.
- First load, empty, long, failed and Mac-away states; asks with answers off, changed,
  answered, refused and Mac-only states.
- Chat, Projects and Bots together when shared rows, navigation or page heads change.
- Corresponding current mockup pictures at the same width and appearance.
- Descriptions and UI tests for motion, haptics and VoiceOver behavior pictures cannot prove.

Do not request other phone sizes or larger text; faults confined to those are not findings
(Onur, 2026-12-30). Store pictures under ignored `apps/ios/build/`. Never copy or commit
pictures of personal sessions. A browser mockup does not prove the native app works.

## Inspect in order

Open the app and reference pictures yourself with `read_file`, side by side for each variant.
Do not review from code, descriptions or memory. Name every picture inspected.
Look at the whole picture, then stop at the first failing level:

1. Confirm the screen, made-up data and state.
2. Name where the eye lands and compare it with DESIGN.md's intended first thing.
3. Compare structure, order, containers and navigation.
4. Compare words and case with the spec, exactly.
5. Apply [references/checks.md](references/checks.md).
6. Repeat for other variants.
7. Inspect the small details below.

## Required checks

- Use current typography and Fluent icons, not historical serif or Phosphor assumptions.
- Use DESIGN.md's named measures rather than a second numeric table. Keep one left edge,
  consistent row shapes, sharp faces and enough room around them.
- Use accent only where documented. Phone answers are equally styled; the Mac follows its
  first-answer rule. A status has a mark and a word, with color in the mark, not the word.
- Only Chat has a prompt. Talk preserves the draft, begins relevant words and sends nothing.
  Chat carries the question count. Projects and Bots have their specified titles; Chat has
  its lead head rather than an invented page title.
- Use system scroll-edge treatment and solid ground behind controls. Readable content never
  crosses a title, recipient preview, prompt or question panel. Test long drafts too.
- A writing preview identifies the actual recipient and does not imply a message was sent.
- Show failure, unavailable and Mac-away states plainly; never claim “connected”.
- Show asks whole and in order, with exact text, visible hidden characters and correct authors.
  Keep answers after required content. Signed answers have the Face ID symbol; unsigned ones do not.
  Answers remain bound to the same identity when the queue changes.
- Native navigation, sheets, menus, confirmation, keyboard and progress controls remain native.
- Custom tabs retain VoiceOver traits, long-press labels, remembered positions and return-to-top
  behavior. Phone hit targets remain at least 44 by 44 points.
- Verify VoiceOver, Reduce Motion, contrast, notification privacy and dark/light appearance.
  The mockup measurement script proves only the mockup, not the app.

## Small details

Onur, 2027-01-01: “Be picky about UI issues like this. Small details add up.” Ask at every element:

- Can it be read at a glance, including with content scrolling behind it?
- Does it say who it concerns, what happens next and whether the person must act?
- Does waiting turn into its result in the same place, without stale or disappearing content?
- Does a tap reach the thing itself, with Back restoring the prior scroll position?
- Is a step or dismissal unnecessary?
- Do edges, gaps, corners and centered symbols fit, without jumps on arrival?
- Is the same thing consistent across screens and both apps?

A recipient line over scrolling text and useless “1 of 1” navigation are examples of findings,
not optional aesthetic improvements.

## Report findings

Answer “looks right” or give findings, each naming the screen, variant and part, observed
problem, expected design or spec rule, and whether measured or judged by eye.
Order them by harm: wrong asks, wrong recipients, wrong words or states, clipping or overlap,
color, then spacing. If there are more than ten, name the worst three and request another pass.
Only give measurements taken from the picture, in both pixels and points. Describe the screen's
required behavior, not how app-developer should code it.

A native control differing from a mockup stand-in is not a finding. Neither are a blink,
safe-area size, minor font-width differences without clipping, or system scroll-edge geometry.
What the edge hides still matters. Put alternative designs under “Ideas”, at most three,
for the lead to consider. Hard-to-read or unclear behavior is a finding, not an idea.

Resolve unsettled design explicitly with exact DESIGN.md text. If the native build is right
and a mockup wrong, give the mockup correction. Keep the design, mockup and app in step.
Unrelated defects go under “Seen on the way” rather than blocking the card, except wrong asks.

## Always a finding

- An ask cuts, folds or sideways-scrolls a command, path, question or choice.
- Answers become reachable before required content, are pinned over it, have unequal phone
  styling, or use the wrong platform's accent rule.
- A signed answer lacks its Face ID symbol, or an unsigned answer has one.
- A bot's words appear outside their ask box or pass for Pixelbots' words.
- Chat's recipient preview is missing where required or names the wrong bot.
- Queue changes can retarget an answer already being read or pressed.
- A state is conveyed by color alone.
- Factory content appears on the lock screen, in a notification, behind app lock or in the app switcher.
