# Product: Pixelbots for iPhone

<!-- impeccable:product-schema 1 -->

## Platform

ios

## Product Purpose

Check work running on the Mac, answer a waiting question and talk to the team from a paired iPhone.

## Positioning

The iPhone connects to the same factory that runs on the Mac. A person can answer a
question while away and find the decision in the same Chat when they return.
The [shared product principles](../../PRODUCT.md#product-principles) apply here.

What each screen does is in [docs/spec-ios.md](../../docs/spec-ios.md), and what a phone may see
and do is in [docs/spec-relay.md](../../docs/spec-relay.md) and
[ADR 42](../../forge/knowledge/adr/0042-a-phone-reaches-forge-through-a-relay-that-cant-read-it.md).
Where this file and they differ, they decide. How the app looks is in [DESIGN.md](DESIGN.md).

Everything here was decided by Onur or follows from those files. What isn't decided is under
[Open](#open).

## Users

Anyone who runs Pixelbots on a Mac and has an iPhone. They're away from the Mac, or it's in another
room, and the bots go on working. The phone is in one hand, often for less than a minute, often
because a notification said a bot needs them.

## Operating Context

The person pairs the phone with a code from their Mac. The iPhone app needs no separate
Pixelbots account.

## Evidence on Hand

Use the [demo screens](DESIGN.md#the-places) for visual review and the
[SwiftUI tests](Packages/ForgeKit/Tests/ForgeUITests) for interaction and layout checks.
The guide distinguishes current app captures from older mockups.

## Product Principles

### The jobs, in order of care

1. **Answer.** A bot waits. The person reads what it asks, whole, and answers with one tap, or
   with one tap and a look at the phone.
2. **Talk.** They write to the lead, or address another bot in that same chat, and read the reply
   as it's written. A project's or a piece of work's button begins the words there.
3. **See.** What the bots finished, what each is doing, what went on, and how much of their
   supported subscription limits is used.

Job to be done: "When a bot needs me and I'm not at my Mac, show me exactly what it asks, let me
answer in a moment, and let me put the phone away."

## Capabilities and Constraints

### What the app must do

- **Be simple enough that anyone understands it** (Onur, 2026-12-31). Whoever holds the phone may
  never have written code. A bot "is working", "is finished", "got stuck" or "needs you". How it
  works stays on the Mac: no run, step, script, command, tool call, token, session or model on a
  screen, but for an ask.
- **Open in the chat with the lead.** This is the one place to write and answer. Address
  another bot with @ in that same chat. The lead passes on what's meant for a piece of work.
- **Have three places at the foot: Chat, Projects, Bots.** The symbols have no words under
  them. The chosen one is filled. Chat carries the number of questions that wait, wherever
  you are. Each place remembers where you were.
- **Put what waits over the prompt.** One question at a time, the oldest first. You can read
  another, answer in your own words or put them away until later. Nothing answers by itself.
- **Show an ask as carefully as the Mac does.** The exact command, where it runs, what the
  answer covers and every warning are whole. A bot's words are kept apart from Pixelbots'
  and yours. This is the one place where nothing is made simpler.
- **Show what came of the work.** Accepted results come into Chat. A project has its work
  now, its newest results and what comes next. Its results belong to that project; there's
  no page of everybody's results. Before and After can be seen whole and large.
- **Show the bots together.** Their faces stand over one timeline. Choose a face to see
  just that bot's work; choose it again to see everyone.
- **Make talking one step away.** “Talk to developer”, “Talk about shop” and “Talk about
  this” return to Chat with the words begun. They preserve what you wrote and send nothing.
- **Keep the rest under …** Used today and Settings are there. Pause all work joins them
  when the Mac supports it. Other factories and pairing again remain in reach when needed.
- Show supported subscription limits by name, percent and reset time, without account details.
- Tell the person when a bot needs them or answered them, in a notification that names no bot and
  quotes nothing.
- Say plainly when the Mac can't be reached, and go on showing how things stood.
- Say a thing once on a screen. No summary stands over a list that already says it.

## What it must not do

- No payment, no account, no sign-in. Nothing is read aloud.
- The phone cannot edit factory definitions or set up a factory. Supported human-only controls
  may pause or resume work. Choosing a model remains on the Mac.
- No page of runs, routines, steps or tokens. They're the Mac's.
- No answer that keeps a rule, and no edited command. Those are the Mac's.
- No answer that's easier to tap than the other one, and no answer from a notification or a swipe.
- Nothing of the factory's content in a notification, on the lock screen or in the app switcher.

## Limits

A phone can't read a project's Files or the factory's Knowledge. Neither has a place on
the phone. A result and its pictures are read as results, never as files. An older Mac
that can't supply results says so. Sending pictures isn't built.

- iPhone only, upright only, iOS 27.0 and later. The Mac runs macOS.
- Made for the latest iPhone (today the iPhone 18 Pro, 402 points wide) at the normal text size.
  Older phones, other widths and larger text aren't designed for or tested (Onur, 2026-12-30).
- English. Every word is in a string catalog.
- A phone reaches one Mac. That Mac may have several factories.
- A phone may answer a question and a mention freely. While the Mac allows signed answers,
  it may answer a permission, a budget, a run's start and a gate with once or deny after
  Face ID. A yes to “Is it done?” is signed too. Saying what's missing is a message,
  not a signed denial. An ask the phone can't show whole or isn't allowed to answer is
  answered on the Mac.

## Voice

The root file's voice, on a smaller screen: calm, plain, exact. Besides that:

- **Use the Mac's words.** States, facts, asks and refusals follow the Mac app and shared domain rules.
- **Buttons say what happens next.** The phone has no keyboard hints.
- **A reason with every "no".** "Connect to answer", "Answer this on your Mac", and why.
- **No greeting, no praise, no exclamation mark, no "oops".**

## Accessibility needs

The person may use VoiceOver, Reduce Motion, Increase Contrast, or one thumb. So:

- Nothing an ask shows is ever cut. Text stays in the system's styles, so it grows with the
  person's setting; how that looks isn't worked on.
- A state has a distinct mark and a word, never color alone. In the small space under a
  face or at the end of a project's row, the mark stands for the word and VoiceOver reads it.
- Everything that's tapped measures at least 44 by 44 points.
- VoiceOver reads a row as one thing: its name, its state, what a tap does. A command is read as
  it's written.
- Text on its ground has a contrast of at least 4.5 to 1, in dark and in light.
- With Reduce Motion nothing slides or grows; it fades.

How each of these is met is in [DESIGN.md](DESIGN.md#accessibility).

## Open

- **Who the App Store listing speaks to.** Onur decides. Not written yet.
