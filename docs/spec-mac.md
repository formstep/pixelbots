# Pixelbots for the Mac: specification

Status: proposed, 2026-12-31. Built on `operator/mac-app`, not in `main`. It stands under
[ADR 69](../forge/knowledge/adr/0069-the-mac-app-takes-the-terminal-screens-place.md), beside
[docs/spec.md](spec.md) (Pixelbots itself; a number such as §10.5 without a link points there),
[docs/spec-ios.md](spec-ios.md) (the screens it shares with the iPhone app; I§5.3 below) and
[docs/spec-relay.md](spec-relay.md) (how one Mac reaches another; R§5.4).

This file says what the Mac app does that the iPhone app doesn't, or does otherwise. What isn't here
is as I§ has it. How it looks is in [apps/ios/DESIGN.md](../apps/ios/DESIGN.md).

## 1. What it is for

One window in which somebody who may never have opened a terminal makes a factory, talks to its lead,
answers what the bots ask and sees what came of the work. It takes the place of the terminal's
screens. The `forge` command stays, for scripts and for what §9 lists.

## 2. Which Pixelbots

The first time, the window asks where your Pixelbots is, and remembers the answer:

- **On this Mac.** The app talks to `forged` over its socket (in `FORGE_HOME`, else in `~/Library/Application Support/forge`) and may
  call the local command-line client's methods.
- **On another Mac.** This Mac is paired with that one as an iPhone is (§8).
- **Just look around.** A made-up factory. Nothing is connected to, and it isn't remembered.

"Settings" has the way back to the question. Without `forged` running the window says so and has one
button that starts it, also over a page that was open when it stopped, if the app has a Pixelbots inside: `pixelbots daemon start`, which makes `forged` a login
item as in the command-line client.

## 3. From nothing to a factory

Without a factory the window asks for three things and no more: the folder with your code, if there is
one; the factory's name; where it goes. `factory.init` checks them, and what's wrong stands at the field
it's about. Then the window is the factory's chat, with the lead as its only bot (§13.1 of the
[spec](spec.md)). It begins as a bot's page does, with the lead's face, its name and one line on what it's for.
With code in the folder, Pixelbots asks under it whether the lead may read it: "Yes" or "Not now", and either
starts the lead. Without code the head stands alone, and your first message starts it. The first bots come as asks from the lead, like any other.

`/install` adds bots that somebody shares in a Git repository (`template.preview`, `template.install`).
The sheet asks where they are, then shows all that would be written: each bot with what it may do, and with
what you allowed a bot of its name before; the skills, routines and services; every file. Words from the
repository stand on a ground of their own, with a mark for what's hidden in them. "Add it" works once the end
was seen, and adds that commit as it was shown. A bot can do less from the start here too, and then all of it
is shown again. Its routines stay off until you switch them on. A Pixelbots on another Mac offers none of this.

## 4. The window

The chosen design is [the simpler apps](design/simple/README.md), with its `mac-*.png` drawings. It takes
precedence over earlier screen descriptions. The iPhone changes are separate from this Mac implementation.

- **The translucent sidebar** has Bots above Projects, with the lead first, always large and fixed while the rest scrolls.
  In dark mode the sidebar has a subtle blue gradient beside a pure black canvas.
  The lead’s present name and face open the one Chat (also ⌘1); its white waiting count stands alone, never beside a
  second needs-you mark. There is no Chat or Results row and no duplicate lead. `+` beside Projects and Bots
  begins the corresponding sentence in Chat. Quiet projects unfold in place. Bots itself opens everyone's timeline.
- **The bots that matter now are large:** the open project's bots, any at work, and any needing you or stuck,
  with their names and what they do. The others are small named-on-hover faces, wrapping without a cutoff or fade.
  Clicking a bot preserves that sizing context, so nothing jumps under the pointer. In Chat no project is open.
- **The factory's name** opens Pause all work (Resume work while paused), Used today, Settings,
  and other factories when there are any. An older Pixelbots without factory pause has no switch.
  There is no confirmation. Directly over Chat's prompt, or the question replacing it, stands
  “Paused since 14:05” (“Paused since 31 December, 14:05” if not today), with Resume at its right.
  Other prompt notices stand above this line. Writing and answering remain available while paused.
- **The marks** are `PixelMark`: the empty field when a bot needs you, ahead of moving tiles while it works;
  the broken block for work that got stuck. A sidebar mark stands alone with a tooltip and VoiceOver name.
- **A project** is its name, linked faces of its bots and the first sentence of its `about` (operator, #327),
  then Now, Done, Next and Files. Empty parts are absent. Done shows the three newest accepted results beside
  each other: the whole after picture, sentence, card number and day. Without a picture, the sentence takes its place. Its
  All link opens that project's comparisons. Next shows three, with All n at the end of the heading to unfold
  the rest. Files is one heading with All n, counting kept files and project documents together, each once.
  It includes the main project's PRODUCT.md and DESIGN.md and newly accepted specs with recorded project
  ownership (§10.2). The combined list shows the title, source card number, author and time when known.
  A file row links to its newest version's card just before the file name. The reader and version menu
  link to each version's own source card. List pinned documents first, then the newest writes or commits,
  with undated documents last. A document opens in place in the existing document reader.
  Only kept files have versions or a prompt attachment. Factory documents (glossary,
  decisions, specs without a project) stay in Knowledge, never duplicated in Files. Older specs stay in
  Knowledge; a deleted project's disk documents return there without moving on disk. These are display
  groupings only: bot and phone permissions are unchanged. Part names are small and muted.
- **A bot** is its face, name, one line on what it is for, then Now and its timeline by day. On that bot's
  page the work rows have no repeated face. Questions are rows under Now; clicking one opens that question in Chat.
- **One work row** is the bot's face, the work's name and underneath how it stands. Project rows show
  the underlined card number immediately after the title in Now and Next, including expanded lists.
  Clicking a number on a work row, result, file or work page opens the original card, with its title,
  column, assignee, priority, blocking cards and full request. Omit runs and steps.
- **All results of a project**, not a global page, has accepted finished work newest first: its sentence,
  underlined number at the end of the sentence, day underneath, and before and after beside each other,
  332 points wide. The same day says “Today” in both apps; standalone dates begin with a capital. The app asks `result.list` with
  the project and a limit of 200. Done's All n uses the reply's true total, not the bounded factory window.
  Show more reads `next` as `before` in the next request, retaining earlier results and their scroll position.
  Failure on a later page says why and offers a retry without making the project look empty.
- **Pictures** on a work page, in a Done question and among a project's comparisons share one large viewer:
  Before or After above it, arrows to change, Escape or a click beside it to close. The page or question stays
  behind it. Clicking a project's Done thumbnail opens the work page instead.
- **One piece of work** is the same page from Chat, Projects, Bots or a link. The number after its title opens the
  original card. The metadata links to the project and bot. The sidebar marks the project. Back names the origin (including the lead's
  present name), and Back, ⌘[ or Escape returns to the same position and draft. Unfinished work shows its status and title,
  then Now or Latest update with the bot's name, time and last words, followed by Details.
  The same labeled chips as on iPhone include one Blocked by link per prerequisite. The description precedes its credit.
  Active work includes Stop. Stop first confirms the named work and lists every active run on that card by its bot, not merely the bot whose last words are shown. “Keep working” is the default and Escape's safe choice. If those runs change while the confirmation is open, replace it with the new list before Stop is available again; an old callback cannot confirm the new scope. “Bots they asked for help stop too.” stands after the list: this sentence represents the question-started helpers that `run.cancel` also ends, whose identities the current app contract does not expose. It does not narrow or redefine backend cancellation, and Stop remains available without a new protocol. Finished, its result sentence is the title,
  followed by pictures, What was tried and Details. The unfinished layout is `iphone-work.png` in
  the column of `mac-work-finished.png` (operator, #327). The card chat, inspector and facts are gone.
- **Settings** keeps the existing controls and groups Knowledge, services and keys, phones and other Macs,
  what bots may do (including instructions, skills and model), memory, routines and usage. These no longer
  have sidebar destinations. Activity is the bots' timeline, not a separate page; routines have switches,
  not a history page.
  Usage shares the iPhone's linear indicators. Show the selected provider first when known.
  Each window shows its name, reported percentage, a bar and any status and reset information.
  Stack the percentage under the name if the two won't fit side by side.
- **Only what a phone may see** is there for a factory on another Mac: no results, knowledge, files,
  memories, secrets or routine switches. A local Mac view never grants another Mac an extra call.

## 5. Talking

**A project, a card and a bot have a prompt of their own, as on the iPhone (Onur, 2027-01-01; I§5.4).** It knows
the page: “skip this” on #83 reaches the lead's chat as “#83 skip this”, words on a project as “About shop: …”,
words on a bot's page go to that bot. The draft stays with its page, and sending leaves you there. Chat's own
prompt is addressed to the lead. Usage and Settings have none, nor has what's gone. Only a file's reader keeps
Talk about shop, which opens Chat with the file carried along.

**After sending** uses the shared receipt of I§5.4, never another prompt. It follows a
message sent in Chat to the factory's other pages and never appears in Chat itself.
On a page with a prompt it is a tab on that prompt while it's empty. Elsewhere it is a standalone `panel`
pill with the prompt's hairline edge, centered at the bottom of the page. That one is as wide as its words need,
up to the prompt's width. Reserve room after the page's end so nothing stays hidden
behind it. The header never changes. A question owning this place
takes precedence (placement decided by the operator). It says who you wait for, then the
newest answer without Markdown, or who needs you or got stuck, on one truncated line.
Only bots still awaited are named as waiting. Interrupted and suspended work uses Chat's
standing and mark (“can go on”, “waits for Claude”, or the Mac's standing), never working.
VoiceOver reads the same name and answer as the receipt. If the Mac has yet to report
what the run had read, the line says “**designer** answered” without showing the words.
Chat, work, results, files and memory omit routine outside-content notices, including in VoiceOver.
Keep provenance data, restrictions and every warning required to answer a question.
A click pushes Chat at that actual message's displayed reply row (`run_id/reply`), opening
its containing fold if necessary (yours until it answers); Back returns to the same page.
There is no close button. It lasts across pages while waiting, then about 15 visible seconds
after all bots answer, end, need you or get stuck, including interrupted or suspended work.
Hidden, background, question, enlarged-picture and sheet time do not count. A sheet over
any child page in this window pauses the countdown too. Opening it or sending again dismisses it. VoiceOver
reads the whole line once per change. The shared grounded recipient/error line
remains above Chat's prompt, not on pages.

**Accepted work and names** ([the drawing](design/simple/mac-chat-result.png), #332). The shared ForgeUI
result bubble appears in the lead chat at `done_at_ms`, falling back to `at_ms` on an older factory, only
for a card known to be Done. It replaces the durable Done answer notice naming that card, and the local
acknowledgment yields. Today's forged emits no durable Done answer sentence, so a display-only row
occupies that time. Only a complete “You said #83 is done” notice can yield, never a card mentioned in
another answer. Older results wait for that history page. Consecutive results of one project show three at most, then “4 more in shop”
opening its paged Done. The number in the heading opens the original card.
The remaining bubble, including empty space, opens the work.
Without After only the picture is omitted. This is the same component on the phone, with no tab change.

Every reply and result identifies its bot, including the lead, beside a muted time. Your time appears
below your words. Chat shows decisions and lets you draft a replacement instruction as on the
[iPhone](spec-ios.md#56-what-waits). This never changes a recorded answer or permission.

Messages, including yours, link existing project names, card numbers with full titles, @bot names
including hyphens, and unambiguous kept-file names or document paths already listed for this Mac.
ForgeText finds names outside code, web addresses and Markdown links; hidden characters or unknown
numbers create no link. Generated destinations stay in the app. Phone-style connections have no file
links. A file opens its reader in the same navigation stack, never an external address. Back names the
origin; Back, ⌘[ and Escape retain that page's position and the chat's draft. The sidebar marks a work's
project while the work is open.

The prompt is the iPhone's (I§5.4), and it takes commands and names as you type:

- `/` lists what Pixelbots can do, each with a sentence on what comes of it: `/new-project`, `/new-bot`,
  `/install`, `/pause`, `/resume`, `/put-back`, `/about`, and the pages by name. Only what you type
  yourself at the start of a message is a command. A word Pixelbots doesn't know is refused with your text
  kept, and never sent to a bot.
- `@` lists the bots.
- `#` lists projects first, then cards newest first, in the same pop-up. Typing filters by project
  name, card number or title. Return or click inserts the reference; when it is the whole prompt,
  it opens the project or card instead of sending. Tab always inserts. A board card shows its
  number in muted Footnote before its title, on the same baseline.
- In an empty chat prompt, ↑ recalls your last message, then older ones; ↓ goes forward again,
  then back to empty. Editing ends recall. Nothing is sent, the cursor stands at the end, and an
  open pop-up gets the arrows first. Recall is in memory, scoped to that factory and chat.
- A loaded local project-file reader has no prompt. Talk about shop opens Chat with that project's name
  begun and the selected file carried along. Chat shows `With export.md · Version 3  ×` above its prompt,
  keeping the recipient preview. Sending appends exactly `from projects · file 7`, using only its stable
  number, never its name, version or selected lines. × leaves it out of this message. No loaded file means
  no attachment; Knowledge, a phone and a Mac paired like one never supply it. Changing factory clears it.
- **Hold to talk:** while the button is held, Apple's recognizer turns what you say into text in the
  prompt, on this Mac. Nothing is sent until you send it (I§5.4).

There are no shell commands (`!`) in the app.

## 6. Answering

Questions stand over the lead chat's prompt, in its place, using the shared question component in ForgeKit
([the simpler design](design/simple/README.md), Onur's choice of 2026-12-31). There is no Mac Waiting page.
The lead's sidebar row carries the count, including work that needs a look without an ask. Items are oldest
first; one is shown at a time with “2 of 3”, Previous question, Next question and Later (with one alone, only Later). The bot's face,
canonical head, warnings, literal box, facts and notes stay together. A bot's reason stays in the box in
quotation marks. A long ask scrolls inside its panel; long choices or a growing answer may scroll too,
never crowding out the last readable line of what they cover. Answers remain off until its exact contents have been seen to the end and its arrival rest has ended.
Question and answers share one scrolling panel, including at the 760-point minimum window width; answers never occupy a separate pinned scroll. Every ask follows who and what → complete question/change → what a yes covers → answers → details (such as when it was asked). Approval-relevant facts, changes and tool input schemas stay before answers, never in optional details. This Mac shows the actual complete content it has; incomplete or unavailable changes or tool definitions explain what is missing and offer no approval, kept rule or proposal edit. A truncation notice, an input-argument-name list or “Your Mac shows them” is not read proof. If the current contract cannot supply the complete content, approval stays unavailable rather than substituting a file read or a placeholder.

A changed ask loses its read proof immediately, says “This ask changed. Read it again.” and rests again.
Unknown or incomplete content never gains an answer by moving into the prompt.

Later restores the prompt and leaves a neutral accent button with PixelMark's empty field and “1 question
waits” (or “2 questions wait”). It lasts for this window's session in that factory; new questions do not undo
it. A new item comes up automatically only on arrival with an empty, unfocused prompt. Neither arrival nor
an explicit question link deletes a draft. A bot/work's needs-you link, an old Waiting link or a notification
that names an ask opens Chat with that exact question selected, even if the ask list is still loading.

Left/right arrows move between questions only while the question's field is empty; Escape means Later.
Return never answers a permission, including a denial in words. The answers have the same neutral style.
On this Mac you can give the full set of local answers:

- **Allow once,** or **deny,** with words to the bot if you like.
- **What a yes can keep** is under a button of its own, each with the exact rule it writes: for this run,
  for this bot on this Mac, on every Mac that takes the factory from Git.
- **Another command** in place of the bot's: Pixelbots checks it again before it runs.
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
| A project's Done / All | What each card's work came to: before and after, beside each other, never so high that a result doesn't fit in the window (a click fills the window with one), and what was tried (§10.5) | `result.list`, `result.picture` |
| Knowledge | The glossary, documents, decisions and specs, to read and to look something up in. You can pin one. | `artifact.*` |
| A project's files | Its kept texts with older versions, and its disk documents without them (§10.2) | `file.*`, `artifact.*` |
| A bot | Its face and purpose, questions under Now opening Chat, then its work timeline | `bot.list`, `approval.list`, `board.*`, `run.list` |
| Settings: a bot's memory | What it remembers, for which project, and what it let go of in the last 30 days | `memory.list` |
| Settings: about a bot | What it's told, its skills, and in plain words what it does by itself, asks you about and never does, with what you allowed it on this Mac. To read: a bot is changed by asking one | `bot.about` |
| Settings | How many bots work at once, what happens at a usage limit, the model, routines on and off, all of them paused; services and secrets; phones and other Macs | `settings.*`, `routine.*`, `mcp.*`, `secret.*`, `phone.*` |
| `/put-back` | What a git command threw away and Pixelbots kept, to bring back | `git.snapshots`, `git.restore` |
| `/about` | Which Pixelbots this is, and what it finds when it looks itself over | `daemon.status`, `daemon.doctor` |

**Deleting a project** (§4.4, ADR 71). "Delete…" is in the context menu of the project's row in the side, and ⌘⌫ does
it for the project whose page or files are open. With work opened over it as a page,
the key does nothing, and in a prompt with something written it deletes that text, as everywhere on a Mac. Both ask
first, in the system's own dialog, "Delete shop?". It begins "This can't be undone." and says how many cards go, how
many of them are open, and how many files, as `project.deletion` counts them, and that Pixelbots’ older backups of the whole
factory go too. Cancel is the default button: Return and Esc delete nothing. If forged refuses, the dialog is "Can't
delete shop": it says why and what to do in the app, for the reason forged's error names (`in_the_way`), and only
closes. A reason the app doesn't know is said in forged's words. Then `project.delete` does it. If no answer to that
comes, the app doesn't say that it failed, as forged first commits what's in the cards' copies and may still be at it:
the dialog is "Not known yet", and the list is read again. Both calls are a `DeskMethod`: a Pixelbots on another Mac has
neither.

**Where it's shown when it goes,** here, in the shell or in another window: a window goes to the factory's chat. An
iPhone stays where it is and says "shop isn't there any more.", or that of its card (I§4.4). Both hear it by the event
`project.deleted`, or find it missing from the list when they're connected again, and let go of all they had read of it.

**Deleting a bot** (§5.6, ADR 71) uses the same dialog and code as deleting a project. "Delete…" is in its sidebar row's context menu, and ⌘⌫ asks about the bot whose page is open, unless a card is open or the prompt has text. `bot.deletion` counts its memories and open cards, and names its folder and the projects that go on without it. The question begins "This can't be undone." It says that its folder and memories go, that committed files stay in Git and uncommitted changes are lost, and that Pixelbots’ older backups go too if they hold its memories. Its open cards stay without a bot; what it said and did stays. Cancel is the default, and Return and Esc delete nothing. A refusal says what needs it or which work or ask must end first; every routine, workflow and policy that names the bot is listed. For several references, it asks "Ask a bot to change these so they no longer name reviewer:" and groups the whole names under Routine(s), Workflow(s) and Policy/Policies, omitting empty groups and wrapping as needed. Close is its only button. Then `bot.delete` does it. Both are local `DeskMethod`s, absent on another Mac. An unanswered delete is "Not known yet", as for a project.

When it goes here or elsewhere on this Mac, its page returns to the factory's chat. Clients read the team again on `bot.deleted` or reconnect, and keep historical authors' names and faces from `factory.list` even though they're no longer in the sidebar.

**A secret** is typed into a field that never shows it, goes to the Keychain, and isn't shown again. **A
service** that needs a sign-in opens its own page in your browser.

But for deleting a project or a bot, changes to a card, bot or project are asked for in Chat (ADR 38).
The work page has no workflow picker or other card facts.

## 8. A Pixelbots on another Mac

**Letting one in.** Settings, "Phones and other Macs", shows a code. The other device reads it, both show
six digits, and you say on this Mac whether they're the same. This is R§4.5, using the app's confirmation.

**Being let in.** The app takes the code by paste, shows the digits, and keeps its keys in this Mac's
Secure Enclave, which never gives them out (R§4.1). What it may do is what R§5.4 gives a phone, by the same
list on the other Mac: this app being a Mac opens nothing more. Removed over there, it says so and goes back
to the first question.

**What it does there** is what the iPhone does: it writes, stops a run and answers what a phone may (I§6), with
Touch ID where the iPhone asks for Face ID. What you wrote and the other Mac doesn't have yet is kept on this
one's disk and goes by the same rules (I§10.2). There's no app lock on a Mac.

Both need a relay. There's none for everybody yet (R§3.9).

## 9. The removal and what must come first

[tui-to-mac.md](tui-to-mac.md) preserves designer's inventory and Onur's answer of 2026-12-31.
The eight small leftovers and the searchable event log go without replacements. Shell commands
run in Terminal; paste what bots should read into the chat. `pixelbots watch` prints new events.

The prerequisites have been settled in `dogfood-run` (operator, card #255):

- **#296:** `#` finds cards and Up recalls your messages. In the simpler app, Talk about a loaded
  kept file carries it into Chat (§5); documents have no prompt attachment. The claim about
  slash commands and `!` working on the Mac is gone.
- **#297 and #298:** dropped for the simpler app (#327), not missing work to recreate. The chosen
  project, work and question pages in §4–6 take precedence over the inventory's earlier About,
  board-action and Waiting proposals.

Updating an installed template remains a command: `pixelbots template update`.

## 10. How it's built

`apps/mac` holds the window and the engine that starts `forged`. Its screens are in
`apps/ios/Packages/ForgeKit`: those both apps have, told apart by `isDesk`, and the Mac's own in
`ForgeUI/Desk/`. What only this Mac's `forged` answers is in `DeskMethod`, and only a `DeskLink` can carry
it. The link to another Mac isn't one, so such a call can't be written for it, and `forged` would refuse it
too.

`apps/mac/scripts/build.sh` makes the app with `forge` and `forged` inside. `live.sh` tries it against a
throwaway `forged`. Both are for this Mac alone until there's a signing team.
