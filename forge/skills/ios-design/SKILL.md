---
name: ios-design
description: How to design or change a screen of Pixelbots' iPhone or Mac app, from the question it answers to an exact handoff app-developer can build without guessing. Use for a new screen, state, or change to how either app looks or reads.
license: MIT
metadata:
  owner: forge-dev
  applies_to: "apps/ios/DESIGN.md, apps/ios/PRODUCT.md, docs/design/ios/**"
---

# Designing Pixelbots' app screens

These steps govern app design. [DESIGN.md](../../../apps/ios/DESIGN.md) owns the look;
this skill owns the path from a card to a design. Read linked Apple guidance when in doubt.
You do not edit files: give exact replacement text for app-developer to write and render.

## 1. Read and look first

Read the card and its links, root [PRODUCT.md](../../../PRODUCT.md), the appropriate app's
product and spec ([phone](../../../docs/spec-ios.md), [Mac](../../../docs/spec-mac.md)),
then [DESIGN.md](../../../apps/ios/DESIGN.md), whole on the first pass.
The words are the spec's. If words or behavior are missing, use what exists and propose the
change with a reason; never edit a spec.

For the phone, read the nearest [HTML mockups](../../../docs/design/ios/README.md).
Open pictures of the current screen and supplied comparisons with `read_file` before designing.
Ask for a picture if none exists. Never copy, commit or describe a person's session pictures
beyond what the design needs.

## 2. State the question

Begin the handoff with three full sentences:

- **The question** says the one thing the person wants to know or do.
- **First** names the one thing the eye must land on.
- **Must not go wrong** names the costly mistake, such as a cut command or wrong recipient.

If these cannot be stated, ask the lead what the card is for. Separate unrelated questions.

## 3. Reuse before inventing

Start from the nearest list, page, sheet, row, fact or ask. A new component is a last resort;
if necessary, define its parts, sizes, states and system control in DESIGN.md's Components
section. A new color, text style or distance changes DESIGN.md first, never one page alone.

Use the system's navigation stack, back button, sheets, menus, confirmation dialogs,
Dynamic Type, materials, color roles and accessibility behavior. Apple's guidance is linked in
DESIGN.md. Use SF Symbols for system controls and the current Fluent mapping in DESIGN.md
and `Symbol.swift` for app icons. Historical Phosphor mockups are not implementation guidance.
Never draw a replacement back button, sheet, switch, menu, alert, progress ring or keyboard;
mockup versions are stand-ins.

DESIGN.md names the justified departures from iOS, including custom tabs and the prompt.
For any new departure, document what the person gains without losing system behavior.
Custom tabs retain VoiceOver names and traits, long-press labels, 44-point hit targets and
return-to-top behavior on reselection.

## 4. Lay out the work

Put First at the top, or at the bottom of a chat. Order an ask as head, warning, box, facts,
answers and the line under them. Give each line a named style and color role and each gap a
named space. Keep a common left edge and consistent row shapes. Remove repeated words unless
they are the Mac's own required line.

The phone's Chat, Projects and Bots tabs remain on supported pages. Only Chat has a prompt;
Talk preserves its draft and returns there with words begun, sending nothing. Check the space
above controls. Use DESIGN.md's current measures, not copied historical numbers.
Phone hit targets are at least 44 by 44 points, with 8 points between adjacent targets.
The neutral accent marks what needs the person, Chat's question count and a ready send button.
Phone answers are equally styled; the Mac's first-answer treatment follows its own rules.

## 5. Cover every state

Draw or explicitly rule out first load, empty, long, failed, Mac away, not known and gone.
An ask also needs answers off, changed while open, answered elsewhere, refused and Mac-only.
Chat needs writing and the state after sending. State what VoiceOver reads and what Reduce
Motion does for every row and control. Preserve exact asks, visible hidden characters,
author separation, answer identity and the signed/unsigned Face ID distinction.

## 6. Write and inspect the mockup

Follow [references/mockups.md](references/mockups.md). Use one file per phone screen or state,
keeping names linked by the spec. Use stylesheet classes and variables only: no inline styles,
color values or numbers in a page. Add missing named components to `ios.css` and DESIGN.md.
Use the documented made-up factory consistently; fixture ids are not the current team's ids.
Faces and hues come from the Mac, never from a new choice in the app. Use current phone and
Mac typography; neither requires the old serif treatment. Update the mockup README and
DESIGN.md's screen table.

Render the phone at 402 points, normal text (`large`), in dark and light, using
`docs/design/ios/render.sh`. Do not design or render older phones, other widths or larger text
(Onur, 2026-12-30). Open every picture yourself. Check First, left edges, gaps, touching or cut
text, scroll edges, marks and words, and accent use. Fix and render until nothing fails.
Name the pictures inspected; call an unrendered page “not rendered”.

Run `python3 forge/skills/ios-design/references/measure.py docs/design/ios 402 large`;
it must find nothing. If colors change, run
`python3 forge/skills/ios-design/references/contrast.py docs/design/ios/ios.css` and update
DESIGN.md's contrast table. Text needs 4.5 to 1 in both appearances.

## 7. Hand over

Give the three sentences from step 2, exact file changes, system controls, motion, haptics and
VoiceOver behavior, then the states drawn or ruled out and omissions with reasons.
Name any needed spec change. App-developer must not have to choose the design.

## Mac differences

The Mac has no HTML mockup: inspect the built window in dark and light using the made-up
factory (`-demo -open <place> -picture <file>`), at 1,180 points and at its narrowest width.
Use “The Mac app” in DESIGN.md and spec-mac.md.

- Write for someone who may never have opened a terminal; prefer “work”, “when”, “from outside”
  and “used” to machinery such as runs, triggers, taint and tokens.
- Inspect pointer hover, selection and both together; text must not jump or become unreadable.
- Use space and type rather than panels, except for asks. The prompt and search have glass;
  the sidebar has the blue shade.
- Follow the Mac's accent first-answer rule rather than the phone's equal-answer styling.
- Keep motion short and meaningful; nothing moves by itself except a bot's eyes.

## Recurring failures

Check particularly for a bar louder than its page, too much bold or color, duplicate summaries,
blurred or crowded faces, light hues on a black picture stage, “connected” notices, content
crossing controls and copied safe-area numbers. A stand-in is never proof of the native control.
A dark-only check is incomplete. Whole asks and correct authorship are never optional.
