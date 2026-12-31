# Forge for the Mac: specification

Status: proposed, 2026-12-31. Built on `operator/mac-app`, not in `main`. It stands under
[ADR 69](../forge/knowledge/adr/0069-the-mac-app-takes-the-terminal-screens-place.md), beside
[docs/spec.md](spec.md) (Forge itself; a number such as §10.5 without a link points there),
[docs/spec-ios.md](spec-ios.md) (the screens it shares with the iPhone app; I§5.3 below) and
[docs/spec-relay.md](spec-relay.md) (how one Mac reaches another; R§5.4).

This file says what the Mac app does that the iPhone app doesn't, or does otherwise. What isn't here
is as I§ has it. How it looks is in [apps/ios/DESIGN.md](../apps/ios/DESIGN.md).

## 1. What it is for

One window in which somebody who may never have opened a terminal makes a factory, talks to its lead,
answers what the bots ask and sees what came of the work. It takes the place of the terminal's
screens. The `forge` command stays, for scripts and for what §9 lists.

## 2. Which Forge

The first time, the window asks where your Forge is, and remembers the answer:

- **On this Mac.** The app talks to `forged` over its socket (in `FORGE_HOME`, else in `~/Library/Application Support/forge`) and may
  call everything the terminal may.
- **On another Mac.** This Mac is paired with that one as an iPhone is (§8).
- **Just look around.** A made-up factory. Nothing is connected to, and it isn't remembered.

"Settings" has the way back to the question. Without `forged` running the window says so and has one
button that starts it, also over a page that was open when it stopped, if the app has a Forge inside: `forge daemon start`, which makes `forged` a login
item as in the terminal.

## 3. From nothing to a factory

Without a factory the window asks for three things and no more: the folder with your code, if there is
one; the factory's name; where it goes. `factory.init` checks them, and what's wrong stands at the field
it's about. Then the window is the factory's chat, with the lead as its only bot (§13.1 of the
[spec](spec.md)). It begins as a bot's page does, with the lead's face, its name and one line on what it's for.
With code in the folder, Forge asks under it whether the lead may read it: "Yes" or "Not now", and either
starts the lead. Without code the head stands alone, and your first message starts it. The first bots come as asks from the lead, like any other.

`/install` adds bots that somebody shares in a Git repository (`template.preview`, `template.install`).
The sheet asks where they are, then shows all that would be written: each bot with what it may do, and with
what you allowed a bot of its name before; the skills, routines and services; every file. Words from the
repository stand on a ground of their own, with a mark for what's hidden in them. "Add it" works once the end
was seen, and adds that commit as it was shown. A bot can do less from the start here too, and then all of it
is shown again. Its routines stay off until you switch them on. A Forge on another Mac offers none of this.

## 4. The window

- **The side** has the factory's name (and the others, to change to), then its chat with how many questions
  wait, results, activity, knowledge and what's used; the projects, each with how many cards are left;
  the bots (those at something in rows, the others as faces side by side; with four bots or fewer each has a
  row with its name); and the settings at its foot. `+` beside "Projects" and "Bots" opens the factory's chat with
  the command begun. Projects nothing goes on in are one row that opens in place.
- **How something stands** is a mark and a word, "needs you" or "failed". While a bot works, the side and a board's
  cards show the mark alone, five small tiles that move, and the word is its tooltip
  ([DESIGN.md](../apps/ios/DESIGN.md#marks)).
- **A page** has its own head with its name and the way back. A card opened from a board stands beside
  it, and can be opened as a page.
- **Only what a phone may see** is there for a Forge on another Mac: no results, knowledge, files,
  memories, secrets or routine switches.

## 5. Talking

The prompt is the iPhone's (I§5.4), and it takes commands and names as you type:

- `/` lists what Forge can do, each with a sentence on what comes of it: `/new-project`, `/new-bot`,
  `/install`, `/pause`, `/resume`, `/put-back`, `/about`, and the pages by name. Only what you type
  yourself at the start of a message is a command. A word Forge doesn't know is refused with your text
  kept, and never sent to a bot.
- `@` lists the bots.
- **Hold to talk:** while the button is held, Apple's recognizer turns what you say into text in the
  prompt, on this Mac. Nothing is sent until you send it (I§5.4).

There are no shell commands (`!`) in the app.

## 6. Answering

Questions stand over the lead chat's prompt, in its place, using the shared question component in ForgeKit
([the simpler design](design/simple/README.md), Onur's choice of 2026-12-31). There is no Mac Waiting page.
The Chat sidebar row carries the count, including work that needs a look without an ask. Items are oldest
first; one is shown at a time with “2 of 3”, Previous question, Next question and Later. The bot's face,
canonical head, warnings, literal box, facts and notes stay together. A bot's reason stays in the box in
quotation marks. A long ask scrolls inside its panel; long choices or a growing answer may scroll too,
never crowding out the last readable line of what they cover. Answers remain off until its exact contents have been seen to the end and its arrival rest has ended.
A changed ask loses its read proof immediately, says “This ask changed. Read it again.” and rests again.
Unknown or incomplete content never gains an answer by moving into the prompt.

Later restores the prompt and leaves a neutral accent button with PixelMark's empty field and “1 question
waits” (or “2 questions wait”). It lasts for this window's session in that factory; new questions do not undo
it. A new item comes up automatically only on arrival with an empty, unfocused prompt. Neither arrival nor
an explicit question link deletes a draft. A bot/work's needs-you link, an old Waiting link or a notification
that names an ask opens Chat with that exact question selected, even if the ask list is still loading.

Left/right arrows move between questions only while the question's field is empty; Escape means Later.
Return never answers a permission, including a denial in words. The answers have the same neutral style.
On this Mac you can give every answer the terminal has:

- **Allow once,** or **deny,** with words to the bot if you like.
- **What a yes can keep** is under a button of its own, each with the exact rule it writes: for this run,
  for this bot on this Mac, on every Mac that takes the factory from Git.
- **Another command** in place of the bot's: Forge checks it again before it runs.
- **A proposal's text** (a skill, a term, a decision, a brief, a bot's instructions) can be changed before
  the yes.
- **"Done?"** has what the card's work changed, what its bot shows you of it (§10.5) as that bot's word, and a
  no with words.

Work that waits without an ask uses the same queue and prompt slot: one that Pixelbots stopped under,
one your plan's limit stopped once that has reset, and one whose Claude Code says nothing. Each says why
it stands still and keeps its existing Go on/Give it up controls. A paired Mac keeps the phone's eligibility
and Touch ID signing; moving its controls does not grant local-Mac abilities.

A field for your own words is present only where the canonical ask accepts them: questions, permission
denials and unfinished work. Other kinds omit it (Onur, 2026-12-31). It never turns a message into a yes.
A successful answer leaves one quiet line in this window's lead chat; a refusal remains in the Mac's words
under the same ask, without a success line. An ask removed elsewhere loses its controls rather than letting
an old click answer the next one. The existing backend chat history remains authoritative across launches.

Nothing an ask covers is cut, and no permission is answered by a key alone. No shortcut or already-open
More popover bypasses connectivity, the arrival rest, reading the end, or the latest exact ask check.

## 7. What only this Mac has

| Page | What it does | Calls |
|---|---|---|
| Results | What each card's work came to: before and after, beside each other, never so high that a result doesn't fit in the window (a click fills the window with one), and what was tried (§10.5) | `result.list`, `result.picture` |
| Knowledge | The glossary, documents, decisions and specs, to read and to look something up in. You can pin one. | `artifact.*` |
| A project's files | The texts its bots keep, with their older versions (§10.2) | `file.*` |
| A bot | What it waits for you with, first, and a click opens Chat with that question up; then its cards: now, next, done | `bot.list`, `approval.list`, `board.*` |
| A bot's memory | What it remembers, for which project, and what it let go of in the last 30 days | `memory.list` |
| About a bot | What it's told, its skills, and in plain words what it does by itself, asks you about and never does, with what you allowed it on this Mac. To read: a bot is changed by asking one | `bot.about` |
| Settings | How many bots work at once, what happens at a usage limit, the model, routines on and off, all of them paused; services and secrets; phones and other Macs | `settings.*`, `routine.*`, `mcp.*`, `secret.*`, `phone.*` |
| `/put-back` | What a git command threw away and Forge kept, to bring back | `git.snapshots`, `git.restore` |
| `/about` | Which Forge this is, and what it finds when it looks itself over | `daemon.status`, `daemon.doctor` |

**Deleting a project** (§4.4, ADR 71). "Delete…" is in the context menu of the project's row in the side, and ⌘⌫ does
it for the project whose chat, board or files are open. With a card opened over it as a page, or beside its board,
the key does nothing, and in a prompt with something written it deletes that text, as everywhere on a Mac. Both ask
first, in the system's own dialog, "Delete shop?". It begins "This can't be undone." and says how many cards go, how
many of them are open, and how many files, as `project.deletion` counts them, and that Forge's older backups of the whole
factory go too. Cancel is the default button: Return and Esc delete nothing. If forged refuses, the dialog is "Can't
delete shop": it says why and what to do in the app, for the reason forged's error names (`in_the_way`), and only
closes. A reason the app doesn't know is said in forged's words. Then `project.delete` does it. If no answer to that
comes, the app doesn't say that it failed, as forged first commits what's in the cards' copies and may still be at it:
the dialog is "Not known yet", and the list is read again. Both calls are a `DeskMethod`: a Forge on another Mac has
neither.

**Where it's shown when it goes,** here, in the shell or in another window: a window goes to the factory's chat. An
iPhone stays where it is and says "shop isn't there any more.", or that of its card (I§4.4). Both hear it by the event
`project.deleted`, or find it missing from the list when they're connected again, and let go of all they had read of it.

**Deleting a bot** (§5.6, ADR 71) uses the same dialog and code as deleting a project. "Delete…" is in its sidebar row's context menu, and ⌘⌫ asks about the bot whose page is open, unless a card is open or the prompt has text. `bot.deletion` counts its memories and open cards, and names its folder and the projects that go on without it. The question begins "This can't be undone." It says that its folder and memories go, that committed files stay in Git and uncommitted changes are lost, and that Forge's older backups go too if they hold its memories. Its open cards stay without a bot; what it said and did stays. Cancel is the default, and Return and Esc delete nothing. A refusal says what needs it or which work or ask must end first; every routine, workflow and policy that names the bot is listed. For several references, it asks "Ask a bot to change these so they no longer name reviewer:" and groups the whole names under Routine(s), Workflow(s) and Policy/Policies, omitting empty groups and wrapping as needed. Close is its only button. Then `bot.delete` does it. Both are local `DeskMethod`s, absent on another Mac. An unanswered delete is "Not known yet", as for a project.

When it goes here or elsewhere on this Mac, its page returns to the factory's chat. Clients read the team again on `bot.deleted` or reconnect, and keep historical authors' names and faces from `factory.list` even though they're no longer in the sidebar.

**A secret** is typed into a field that never shows it, goes to the Keychain, and isn't shown again. **A
service** that needs a sign-in opens its own page in your browser.

A card's workflow can be chosen on its page, until work on it has started. But for deleting a project or a bot,
everything else about a card, a bot or a project is changed by asking a bot (ADR 38).

## 8. A Forge on another Mac

**Letting one in.** Settings, "Phones and other Macs", shows a code. The other device reads it, both show
six digits, and you say on this Mac whether they're the same. This is R§4.5, with the window in the place
of the terminal.

**Being let in.** The app takes the code by paste, shows the digits, and keeps its keys in this Mac's
Secure Enclave, which never gives them out (R§4.1). What it may do is what R§5.4 gives a phone, by the same
list on the other Mac: this app being a Mac opens nothing more. Removed over there, it says so and goes back
to the first question.

**What it does there** is what the iPhone does: it writes, stops a run and answers what a phone may (I§6), with
Touch ID where the iPhone asks for Face ID. What you wrote and the other Mac doesn't have yet is kept on this
one's disk and goes by the same rules (I§10.2). There's no app lock on a Mac.

Both need a relay. There's none for everybody yet (R§3.9).

## 9. What the terminal has and the app doesn't

- `!` and what a shell printed, shared with a chat.
- The event log. No `forge` command shows it either, so it needs one, or a decision to let it go, before the
  terminal's screens do.
- Updating a template that's installed (`forge template update`): the terminal's screens never had it.

## 10. How it's built

`apps/mac` holds the window and the engine that starts `forged`. Its screens are in
`apps/ios/Packages/ForgeKit`: those both apps have, told apart by `isDesk`, and the Mac's own in
`ForgeUI/Desk/`. What only this Mac's `forged` answers is in `DeskMethod`, and only a `DeskLink` can carry
it. The link to another Mac isn't one, so such a call can't be written for it, and `forged` would refuse it
too.

`apps/mac/scripts/build.sh` makes the app with `forge` and `forged` inside. `live.sh` tries it against a
throwaway `forged`. Both are for this Mac alone until there's a signing team.
