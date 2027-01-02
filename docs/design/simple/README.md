# The simpler apps

Onur picked this design on 2026-12-31, for the Mac app and the iPhone app. The pictures beside this file are the
drawings; where words here and a picture differ, the words count. It takes the place of the windows and screens in
[spec-mac.md](../../spec-mac.md) §4 to §6 and [spec-ios.md](../../spec-ios.md) §2, §5 and §6 wherever they say otherwise. What isn't
named here stays: pairing, first run, the lock, what a phone may do, "Your Mac can't be reached".

The factory runs by itself under its lead. A person comes to talk to the lead, to answer it, and to see what came of the work.

## Rules

1. **Answer in Chat.** A project, a bot and a piece of work have their own prompt. Messages reach Chat
   with the project, bot or card already named. Each draft stays with its page and factory.
2. **One kind of row for work:** the bot's face, the work's name, and under it how it stands. Where the page is one bot's, no face.
3. **Each reply identifies its author.** The bot's face, name and muted time stand together, including for
   the lead. Your own time stands below your words.
4. **Keep a card's number** in Chat, on both work pages and in project rows and results. Underline the number immediately after the last word of the title. A click or tap on it opens the card details.
5. **The marks are the ones Onur chose** (`PixelMark`, [DESIGN.md](../../../apps/ios/DESIGN.md#marks)): the moving tiles for a bot at work, the blue pixel dot
   for "needs you", the broken block for "got stuck". The same ones under a face, in the sidebar, in a row and in the white button over the prompt.

## Where things are

| | iPhone | Mac |
|---|---|---|
| Places | Three tabs: Chat, Projects, Bots | The sidebar: the bots, the lead first, then the projects |
| Pause all work, usage and settings | "…" at the top right of the three tabs | The factory's name at the top of the sidebar |
| How many questions wait | A white count on the Chat tab, on every screen | The same count beside the lead |

**In the Mac's sidebar the bots stand over the projects, and the lead is the first of them** (Onur, 2026-12-31). There's no row "Chat": the lead's row opens the talk with it, and has its face, its present name, a bot's
marks and the count of what waits. It's always large and stays in sight at the top while everything under it scrolls. There's no chat of the whole factory beside it: `@developer` is answered
by developer in the same talk, and everybody's results and questions come there. The iPhone's first tab keeps its chat icon, as the Bots tab is a face already; tapping Chat in the top bar opens the lead’s page.
 `+` beside Projects and Bots on the Mac begins the sentence in the chat, as today.

## Chat

- **What waits for you comes up over the prompt** (`iphone-chat-question`, `-done`, `-permission`, `mac-chat-question`): one question at a time, the oldest first,
  with "2 of 3", back and forward, and "Later". On top the face of the bot that asks and the question; the answers as buttons that look alike; a field for your own words.
  It takes the prompt's place while it's up.
- **"Later"** puts all of them away for as long as the app is open. Then the prompt is back, and a white button over it, "1 question waits", brings them up again.
  A new question comes up by itself only when nothing is written in the prompt.
- **A permission is shown whole:** the command, where it runs, what the yes covers, and the bot's reason in quotation marks as the bot's own words.
  A long one scrolls inside its box, and the answers work once the end was seen. What makes an ask safe today stays as it is: the warnings, the marks for hidden
  characters, the check of what was shown, two answers that look alike, Face ID on the iPhone. The Mac keeps "More" with what a yes can keep.
- **"Is it done?"** has before and after when the work has a result.
- **An answer leaves one quiet line** in the chat: "You said yes to the project gift cards".
- What a person must see to but isn't a question, such as a run that can go on, comes up in the same place, with its buttons.

## The way around

The chat is home: whatever a bot names or finishes there opens with one click, and one step back leads to where you were.

- **What's finished comes into the chat** (`mac-chat-result`, `iphone-chat`) as a bubble under the face of the bot that did it: a small picture of how it is now, whole and never cut, the sentence on what
  a person can do now, the project and title followed by the card number. The number opens the original card. The rest opens the work, including the picture and blank space. Without a picture it's the sentence alone. It comes once the work is accepted, in the place
  of the line "You said … is done", so nothing is said twice. Several at once stand one under the other, at most three, then "4 more in shop", which opens the project's Done.
- **Names in a message are links.** Use `@` and `#` in the text. Faces belong above the bubbles.
  A reference like `#83` keeps its number and shows the full card title. A bot's name after `@` opens its page.
  Only what exists is a link, and a link goes to a page of the app, never out of it. What you wrote yourself reads the same way.
- **Decisions stay in the conversation.** Change decision starts a new instruction. Change instruction
  does the same on your own message. You can edit it before sending. The earlier answer stays in the record.
- **Back names the page you came from** ("‹ lead", "‹ shop"), and it's as you left it: the chat at the same message with your words still in the prompt, the project as far down as you were.
  Escape or ⌘[ on the Mac and a swipe from the edge on the iPhone do the same. On the iPhone the page opens within the tab you're in, so its tab stays lit.
- **The Mac's sidebar marks where the page belongs:** a result opened from the chat has its project marked.
- **A page's second line leads on:** a piece of work names its project and its bot, both links.
- **Two steps at most** from the chat to anything a message names.

The iPhone's **…** menu opens **Usage & limits** in a sheet. Each provider has its own windows,
percentages used and reset times. A full week on one provider says nothing about another.

## Projects

A project is one page with everything of it, the same on both apps (`mac-project`, `iphone-project`), from top to bottom:

1. Its name, the faces of its bots (each opens its bot), and one sentence on where it stands.
2. **Now:** what's going on, what needs you, what got stuck.
3. **Done:** the three newest results beside each other, each with its picture as it is now, its sentence, card number and day; one without a picture has the sentence in the picture's place. "All 23" at the end of the
   line opens every result of the project, the newest first, with before and after side by side (332 wide each on the Mac).
4. **Next:** the first two or three, and "All 14" at the end of the line.
5. **Files:** one line with "All 6". The project's documents, such as a spec or a design, are among them; what holds for the whole factory, such as the glossary, stays in Knowledge.

A part with nothing in it isn't there. On the iPhone the tab lists the projects (`iphone-projects`): name, that sentence, and the mark of what matters most in it; the results in Done are pushed sideways.
Projects nothing goes on in are one row, "4 quiet projects". There's no page of all results: the chat tells what's new.

## Bots

On the iPhone the lead comes first in the row of faces, each with its mark, then one timeline: Now, Today, Yesterday. A tap on a face leaves only that bot's work and says in one line what the bot is for; a second tap brings all back.
On the Mac the sidebar's faces are that row: a bot's page has its face, its name, that line and its timeline; a click on the word "Bots" shows everybody's.
**The Mac's sidebar shows every bot, and the ones that matter now large.** Large, with its name and what it does: the open project's bots, any bot at work, and any that needs you or got stuck.
The others are small faces next to each other under them, on as many lines as it takes. A small face shows its name when the pointer is on it, has it for VoiceOver, and opens the bot's page with a click.
In Chat no project is open, so only the bots at work, needing you or stuck are large. Opening a bot's page changes nothing in the list, so nothing jumps under the pointer.
A bot grows or shrinks in place with a short movement, none with Reduce Motion.

A question from a bot isn't in the timeline: it's a row under Now with "needs you", and a tap opens the chat with that question up.

## Pictures

**A click or tap on a picture shows it large,** wherever it stands: on a piece of work, in "Is it done?" and among all results of a project. In a bubble of the chat and in a project's Done a click opens the page instead. Before and After are then one step apart:
arrow keys on the Mac, a swipe on the iPhone, with the word "Before" or "After" over it. Escape, a click beside it or a swipe down closes it, and you're where you were. A question stays open behind it.

## A piece of work

One page for a card, whether it's under way or finished, and the same one from the chat, a project and a bot.
Show the latest update before the request. Active work has Stop. Finished: the sentence of its result as its title, before and after, what was tried, what was asked.

## What goes from view

The Waiting page and tab, a chat for each project and for each card, the list of chats, the board in columns, Activity as a page of its own, a card's facts, runs and their steps, "Try again",
and routine history.

Routines opens from the factory menu on Mac and More on iPhone. Only the Mac hosting routines can change them. iPhone switches show the saved state and are disabled.
The Mac factory menu also opens Used today, local Knowledge and Settings. Shared controls, services and keys,
and paired devices live in Settings. The ellipsis beside each pixelbot on the local Mac opens Memory and About & permissions.
Nothing goes from forged or from the `forge` command.
