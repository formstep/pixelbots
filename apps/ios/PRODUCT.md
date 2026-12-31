# Product: Forge for iPhone

Who the iPhone app is for and what it must do, for whoever designs or builds its screens. It adds
to [PRODUCT.md](../../PRODUCT.md) at the repository's root, which holds for all of Forge: its
positioning, personality, anti-references and design principles apply here and aren't said again.
What each screen does is in [docs/spec-ios.md](../../docs/spec-ios.md), and what a phone may see
and do is in [docs/spec-relay.md](../../docs/spec-relay.md) and
[ADR 42](../../forge/knowledge/adr/0042-a-phone-reaches-forge-through-a-relay-that-cant-read-it.md).
Where this file and they differ, they decide. How the app looks is in [DESIGN.md](DESIGN.md).

Everything here was decided by Onur or follows from those files. What isn't decided is under
[Open](#open).

## Who it's for

Anyone who runs Forge on a Mac and has an iPhone. They're away from the Mac, or it's in another
room, and the bots go on working. The phone is in one hand, often for less than a minute, often
because a notification said a bot needs them.

They paired the phone once, by scanning a code their Mac showed. They have no account, and
they installed nothing but the app.

## The jobs, in order of care

1. **Answer.** A bot waits. The person reads what it asks, whole, and answers with one tap, or
   with one tap and a look at the phone.
2. **Talk.** They write to the lead, or to any other bot, in the factory's chat, in a project or on a
   card, with pictures, and read the reply as it's written.
3. **See.** What each bot is on, how each project's cards stand, what goes on in the factory, and how
   much of their Claude limits is used.

Job to be done: "When a bot needs me and I'm not at my Mac, show me exactly what it asks, let me
answer in a moment, and let me put the phone away."

## What the app must do

- Have three tabs at the bottom: **Waiting**, **Projects**, **Bots** (ADR 58). Waiting has how many wait,
  on every screen. A project is one page, its chat and then its cards. The factory's activity, what was
  used and the settings stand behind the factory's name.
- Give each project one Files list for the texts its bots keep there and the images/files delivered in its chat or on its cards. Source-code changes stay on the card. Each file says who made it and when; from a delivered item you can return to its message and back.
- Show Knowledge, shared by every project, from the factory's menu, and a project's routines and use from that project's page. All are read-only; changes are asked for in the prompt.
- Show everything that waits for the person whole on a page of its own, in Forge's words, one tap away
  from every screen. A bot never puts an ask in its own words.
- Show the bots as they are in the terminal, each with its pixel face, and send what's written on a
  bot's page to the factory's chat with that bot addressed. There's no chat with a single bot.
- Show the limits of the person's Claude subscription by name, percent and reset time, and never whose
  account it is.
- Be simple and polished, and at home on an iPhone. Onur named the Claude app as the example:
  quiet screens, your own words in a bubble, a bot's words as plain text, few controls.
- Show an ask as carefully as the terminal does: the exact command, where it runs, what the answer
  covers, all of it, with a bot's words kept apart from Forge's.
- Send and show pictures in a chat.
- Tell the person when a bot needs them or answered them, in a notification that names no bot and
  quotes nothing.
- Say plainly when the Mac can't be reached, and go on showing how things stood.
- Say a thing once on a screen. No summary stands over a list that already says it.

## What it must not do

- No voice, no payment, no account, no sign-in.
- No screen that sets anything up or changes the factory, except choosing the default provider and model for the current factory from Settings. That change takes effect on the next start or resume; active sessions stay unchanged. Other changes are requested from a bot or made on the Mac.
- No answer that keeps a rule, and no edited command. Those are the Mac's.
- No answer that's easier to tap than the other one, and no answer from a notification or a swipe.
- Nothing of the factory's content in a notification, on the lock screen or in the app switcher.

## Limits

Project texts exist on the Mac, but their methods aren't yet allowed to phones. Bot image posting and general file delivery aren't built. Files drawings describe the intended screen, not an ability to fetch workspace files from a phone.

- iPhone only, upright only, iOS 27.0 and later. The Mac runs macOS.
- Made for the latest iPhone (today the iPhone 18 Pro, 402 points wide) at the normal text size.
  Older phones, other widths and larger text aren't designed for or tested (Onur, 2026-12-30).
- English. Every word is in a string catalog.
- A phone reaches one Mac. That Mac may have several factories.
- What a phone may answer: a question and a mention freely; a permission, a budget, a run's start
  and a gate with "once" or "deny", after Face ID, while the Mac allows it. Every other ask is
  shown and answered on the Mac.

## Voice

The root file's voice, on a smaller screen: calm, plain, exact. Besides that:

- **The Mac's words for the Mac's things.** A state, a fact's name, an ask's sentence and a
  refusal read as they do in the terminal, so the two can be compared.
- **One sentence where the terminal has a footer.** The phone has no key hints. What you can do
  next is a button that says it.
- **A reason with every "no".** "Connect to answer", "Answer this on your Mac", and why.
- **No greeting, no praise, no exclamation mark, no "oops".**

## Accessibility needs

The person may use VoiceOver, Reduce Motion, Increase Contrast, or one thumb. So:

- Nothing an ask shows is ever cut. Text stays in the system's styles, so it grows with the
  person's setting; how that looks isn't worked on.
- A state is a mark and a word, never color alone. On the Mac "working" is its moving mark alone in the
  sidebar and on a board's cards, where VoiceOver and the tooltip say the word.
- Everything that's tapped measures at least 44 by 44 points.
- VoiceOver reads a row as one thing: its name, its state, what a tap does. A command is read as
  it's written.
- Text on its ground has a contrast of at least 4.5 to 1, in dark and in light.
- With Reduce Motion nothing slides or grows; it fades.

How each of these is met is in [DESIGN.md](DESIGN.md#accessibility).

## Open

- **Who the App Store listing speaks to.** Onur decides. Not written yet.
