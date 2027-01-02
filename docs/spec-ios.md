# Pixelbots for iPhone: specification

Status: accepted, 2026-12-24. It stands under
[ADR 42](../forge/knowledge/adr/0042-a-phone-reaches-forge-through-a-relay-that-cant-read-it.md),
beside [docs/spec-relay.md](spec-relay.md) (the relay, pairing, notifications, and all that changes
in Pixelbots on the Mac; "the relay's spec" below, its sections written as R§5.4) and
[docs/spec.md](spec.md) (Pixelbots itself; a number such as §16.8 without a link points there).

This file says **what the app does**: each screen's contents, states and words, what each control
calls, the connection, the keys, what's kept, notifications, pictures, tests, the build and the
milestones. **How it looks** (color, type, spacing, components, motion, haptics, icons) is the
designer's: [apps/ios/DESIGN.md](../apps/ios/DESIGN.md), beside
[apps/ios/PRODUCT.md](../apps/ios/PRODUCT.md) (who the app is for), and the mockups of
[docs/design/ios/](design/ios/), listed in [§7](#7-the-design-and-the-mockups). Where they and
this file differ on a word or on what a control does, this file holds; on a look, they do.

The ADR's names, methods and limits are kept, and so are the relay's spec's: its shapes, fields,
limits and what it says the app must do (R§14, point 9) are pointed to here and not said again.
Where a screen needs more than they give, it's designed with what's there and the need is listed
in [§16](#16-what-was-asked-of-adr-42-and-the-relays-spec). What couldn't be confirmed is marked
**Unconfirmed** where it stands and listed with how to find out in
[§17](#17-what-couldnt-be-confirmed).

Nothing here is built yet. "Today" means the code on `main` at `9d880efa`. "You" is the person who
owns the Mac and the phone.

---

## 1. What the app is for

**Talk to your bots, answer them, and see how the work goes, from an iPhone.** Three things, in
this order of care:

1. **Answer.** A bot that waits for you is the reason to take the phone out. What it asks is shown
   whole and exactly, and answered with one tap, or one tap and a look at the phone
   ([§6](#6-asks)).
2. **Talk.** Write to the lead, in a project or on a card, with pictures, and read what comes back
   as it's written.
3. **See.** Each project's cards, what each bot works on, and what goes on in the factory (ADR 41).

The app shows, and bots make the changes (ADR 38). It has no screen that sets anything up: what
you'd change, you ask a bot for, in the prompt on Chats, in a chat or on a bot's page.

**Left out of the first version**, and where each goes instead:

| Left out | Instead |
|---|---|
| Payment, replies read aloud, other systems than iOS, several people (ADR 42) | |
| Making or changing a factory, a bot, a routine, a project, a secret, a permission | Ask a bot, or do it on the Mac |
| An answer that keeps a rule, an edited command, and every ask that changes the factory's files or what bots may do | Shown whole; answered on the Mac ([§6.6](#66-an-ask-answered-on-the-mac)) |
| Moving, making or editing a card | Ask a bot. A phone may write on a card |
| Switching a routine, starting one now, resuming or discarding a run | The Mac. A phone may stop a run (`run.cancel`) |
| Files, git, memory, the event log, connections, slash commands, the `!` shell | The Mac |
| Searching cards (`card.search`) and Knowledge (`artifact.list`, `artifact.get`) | The Mac. A phone may not call them: each joins its list with the card that shows it (R§5.4). A project's cards are one short list |
| An iPad layout, landscape, widgets, a share extension, a watch | Later. The app is for iPhone, upright |
| Other languages than English | Every word the app says is in a string catalog, so it can be translated later |

## 2. How it's laid out

[The simpler apps](design/simple/README.md), chosen by Onur on 2026-12-31, is the phone's layout. It opens in the lead's chat and has three tabs: **Chat, Projects, Bots**. The question count is on
Chat on every screen. Each tab keeps its own stack; choosing the open tab returns to its root,
then to its top. Projects lists the active projects and one row of quiet ones, opening project
pages rather than project conversations. Bots has a row of faces (lead first), a filter
that toggles off on a second tap, and one timeline; questions are under Now, not in its history.

The top-right **…** menu opens **Pause all work** (**Resume work** while paused), **Usage & limits**
and **Settings**. Other factories and pairing again remain available when applicable. An older Mac
without factory pause shows no switch. Pausing and resuming need no confirmation. Immediately over
Chat's prompt, including when a question replaces it, stands “Paused since 14:05”, or
“Paused since 31 December, 14:05” when not today, and **Resume** at the right. Other prompt notices
stand above it. Writing and answering remain available while paused. The paired phone already has
permission to pause and resume. The shared
question tray replaces the prompt: one exact question, oldest first, with Later, previous and next.
Later restores the same draft and a question-count button. A new question never replaces a focused
prompt or a saved draft. All existing read-to-end, revision, cooldown, Mac-away and signing
protections remain. A saved draft behind an explicitly opened question isn't active writing;
focused fields and an enlarged picture block button and held-action dispatch through the shared
answer-interaction rule. There is no Waiting, Results, Activity or Used tab. Demo openings are `chat`, `projects`, `bots`, `project:shop`, `card:83`,
`ask:41`, `used`, `settings`.

Projects now opens a project's **Now** and **Next**. Next has the first three cards; **All 14**
opens its complete list. Each small bot face has its own 44-point target and opens that bot.
A phone has **no Files part**, not even an unavailable state, and no About row. Project instructions
aren't a standing sentence: until the Mac supplies one, the project's head doesn't invent progress.

A card now opens one work page within the current tab, not a card conversation. Under its name
are links to the project and pixelbot. The request keeps its author.
Now shows the bot's last words and Stop, only while work can be stopped and after confirmation.
With the Mac away Stop is off. Every page has a prompt that says what the page shows (§5.4).
The source stack is retained. A bot link opens the same timeline with that bot selected, within the
current tab; it never opens a second kind of bot page. The bot strip has 48-point faces and 68 by 92 choices; other names and marks don't dim.

Chat has a 52-point prompt at rest. The microphone and Send move below the draft while writing.
Its hint is “Message lead · @ a bot”, using the actual lead's name. It grows to six lines,
keeps the draft and recipient preview, and hides the tabs while writing. Empty or oversized
words still cannot be sent. The Mac uses the same layout and keeps Return to send.

Done now reads #329's authorized results, shows up to three accepted results of that project
sideways with whole pictures, and opens the work from the whole tile. All N uses the
project-scoped reply's total and opens that project's paged results in this tab.
A finished work page uses the result sentence as its title, project and bot links, Before and
After, What was tried and the original attributed request under Details. Unaccepted work never gets
this finished presentation. Picture buttons there and in project results open a full-screen
black stage: Before/After, horizontal paging, downward dismissal, Close and VoiceOver adjustment.
The originating page, question and draft stay behind it. Unknown/failed picture reads never
show a partial image. The old sliding comparison is removed from the phone.

**Project results:** `result.list { factory, project, limit, before? }` returns `results`, `total`
and `next`, at most 200 per page. Show more reads the next cursor; a failed page keeps the earlier
ones. The global newest window remains for Chat and the existing work reader. No new method or
file access is granted.

Chat, Projects and Bots name their tabs at the top left. A pushed page keeps its short name
centered next to Back as the content scrolls. Project, Next and Done show the project name below.
A work page says Card or Result according to the content shown. Opening the original always says Card.
Chat has no face in its title and has a single
chat symbol on its tab. What scrolls runs to both edges behind the head and the foot, blurred and shaded
(Onur, 2027-01-01).
The standalone Waiting list and answer page are removed; old ask links return to Chat at that
question while retaining the other tab's stack. Work that waits without an ask also comes into
the question panel with its bot, work, explanation and the existing Mac-only instruction. A phone
still cannot resume or discard it; Stop remains confirmed and off while away. Accepted results
replace their Done answer notices in Chat (§5.3), with shared result bubbles and in-app name links.
No old component or screen description below reintroduces a removed destination.

The system supplies Back and edge-swipe navigation; each destination opens inside its source
tab. Settings and pairing tasks are sheets. Tabs remain on pushed pages and disappear while
the keyboard is up. Projects and Bots have their title level with **…**; Chat has the lead's
face above its name. Bot names are the Mac's ids; the main project's `answers` names the lead.

Runs, steps, routines, tokens and model choices have no place on the phone. Their underlying
methods remain limited by R§5.4; removing a screen grants no additional phone access.

## 3. What it leans on

The relay's spec lists what the app needs from it (R§2) and what the app must do for forged's
rules to hold (R§14, point 9). Where each is used here:

| From the relay's spec | Used in |
|---|---|
| The relay's address, path, headers and close codes; when to ping and to connect again (R§3.3, R§3.4, R§3.6) | [§10.1](#101-the-connections-life) |
| The keys and where iOS keeps them (R§4.1); the Swift API of `forge-phone` (R§4.3) | [§8.5](#85-the-rust-package), [§9.1](#91-keys) |
| The pairing code and pairing (R§4.4, R§4.5); removing a phone (R§4.6); another relay address (R§4.8) | [§5.1](#51-first-run), [§5.16](#516-not-let-in), [§10.1](#101-the-connections-life) |
| `session.hello` on a phone, versions (R§5.3) | [§10.1](#101-the-connections-life), [§4.7](#47-something-new) |
| The methods, `request_id`, the limits for a phone (R§5.4, R§5.5, R§5.7) | every screen; [§10.2](#102-what-you-send) |
| The events a phone is sent (R§5.6) | [§8.4](#84-state-and-how-events-change-it) |
| What a phone may answer, `shown`, the signature (R§6) | [§6](#6-asks) |
| `ask_you`, `question.answer` (R§7) | [§6.2](#62-a-question) |
| `image.put`, `image.get`, `pictures` on a message (R§8) | [§5.4](#54-the-message-field), [§5.5](#55-a-picture) |
| `phone.push`, what a notification holds and when one is sent (R§9) | [§11](#11-notifications) |

**The methods the app calls** are the phone's list, `forge_proto::phone` (R§5.4): `session.hello`,
`session.subscribe`, `session.ping`, `factory.list`, `bot.list`, `project.list`, `channel.history`,
`channel.preview`, `board.list`, `board.show`, `card.show`, `run.list`, `run.get`, `routine.list`,
`routine.history`, `usage.summary`, `usage.limits`, `settings.get`, `approval.list`, `approval.get`,
`result.list`, `result.picture`; and
the writes `channel.post`, `run.cancel`, `approval.resolve`, `question.answer`. `image.get`,
`image.put` and `phone.push` join it with the step that builds each.
`channel.history`, `.post` and `.preview` kept their names and take any place to write: a project's
name, a card as `#62`, `all` for the factory's chat. A test reads every method name out of the app's sources and
fails on one that isn't on the list ([§12.1](#121-what-runs-where)).

**Results and the Done preview** (card #329, [the simpler apps](design/simple/README.md)).
`result.list { factory, limit }` reads only completed runs' results on cards in Done, without a
pending Done ask. `result.picture { factory, card, side, offset, sha256? }` also permits a preview
for a current pending Done ask. Neither accepts a path or an attachment id. Both require the
shown factory explicitly. Pictures arrive in pieces of 192 KiB at most, 2 MiB in all; each says
`mime_type`, `offset`, `total`, `sha256` and base64 `data` (R§5.4). `ForgeWire` reads those shapes;
`ResultPictures` joins only contiguous pieces with the same total, MIME type and hash, bounds
its allocation, and checks the whole hash before handing a `PictureData` to the caller. A changed
result, unavailable side, or lost connection fails the read without showing a partial picture.
The Mac's socket keeps its whole-image reply. No `result.shown` events reach the phone. Card,
run and approval events invalidate Results and its known previews (all previews when the event
names no card), including reads in flight. Results and previews also expire after a minute,
so replacements with no phone-visible event are read again on revisiting or while on screen.
This card adds no screens; their arrangement is the picked simpler design.

---

## 4. Rules every screen follows

Said here once. [§5](#5-the-screens) names only what a screen does differently.

### 4.1 First load

A screen draws at once from what the phone kept ([§9.2](#92-your-factorys-content)) and replaces
it when the answer comes. With nothing kept, the list's place stays empty for 400 ms, then shows
three muted rows of the list's own shape (no spinner over a blank screen). They never show over
content. Mockups: [waiting-loading.html](design/ios/waiting-loading.html),
[projects-loading.html](design/ios/projects-loading.html),
[project-loading.html](design/ios/project-loading.html),
[bots-loading.html](design/ios/bots-loading.html).

### 4.2 Empty

One muted sentence where the list would be, that says what would be there and, where there is
one, the way to it. No picture. Each screen's sentence is in [§5](#5-the-screens). Mockups:
[waiting-empty.html](design/ios/waiting-empty.html),
[project-empty.html](design/ios/project-empty.html),
[project-chat-empty.html](design/ios/project-chat-empty.html),
[factory-chat-empty.html](design/ios/factory-chat-empty.html),
[activity-empty.html](design/ios/activity-empty.html).

### 4.3 Not connected

A **reach line** under the bar, on every screen and inside every sheet, when the Mac hasn't been
reached for 2 seconds. It has a glyph, a line that says what's wrong and a muted line that says
how old the screen is. At the accessibility text sizes a chat shows only the first line, and a tap
opens the rest. Mockups: [projects-mac-away.html](design/ios/projects-mac-away.html),
[project-mac-away.html](design/ios/project-mac-away.html),
[chat-held.html](design/ios/chat-held.html),
[waiting-mac-away.html](design/ios/waiting-mac-away.html),
[bots-mac-away.html](design/ios/bots-mac-away.html),
[card-mac-away.html](design/ios/card-mac-away.html),
[ask-command-away.html](design/ios/ask-command-away.html).

| When ([§10.1](#101-the-connections-life)) | It says |
|---|---|
| The relay closes with 4404, or the Mac doesn't answer a handshake or a ping within 10 seconds | **Your Mac isn't connected** · It may be asleep or off, or Pixelbots isn't running. This is how things stood at 10:47. |
| The relay can't be reached while the phone has a network | **The relay isn't answering** · This is how things stood at 10:47. |
| The phone has no network | **This phone is offline** · This is how things stood at 10:47. |
| The relay closes with 4429 | **Too much was sent at once** · Trying again at 10:48. |

While it shows:

- Lists stay as they were. A time that would count up (`working · 2 min`) is taken off, since it
  would count wrongly; the state's word stays.
- The message field stays usable; what's written is held ([§10.2](#102-what-you-send)).
- Every answer's button is off, with "Connect to answer." under them
  ([§10.3](#103-what-you-answer)). Stop is off too.
- Pulling a list down tries to connect now.
- Under "Your Mac isn't connected" alone, the factory menu ends with **Pair again**, which takes a new
  code. A Mac that removed its last phone has left the relay, and looks the same as one that sleeps.

The line leaves when the connection is back and the screen has loaded again. Nothing on a screen
says that it's connected: that's the state nobody needs told.

### 4.4 An error

- **A read that fails** (forged answers with an error, or 15 seconds pass) leaves what's on screen
  and puts one line over what it couldn't read: forged's own message, and "Try again". A screen with
  nothing kept shows that line where the list would be. Mockups:
  [waiting-failed.html](design/ios/waiting-failed.html),
  [projects-failed.html](design/ios/projects-failed.html),
  [bots-failed.html](design/ios/bots-failed.html),
  [project-failed.html](design/ios/project-failed.html).
- **A write that's refused** says forged's message where the thing was written: under the message,
  under the ask's buttons. Never a dialog over the screen, and never an error's code alone.
- **`NOT_FOUND`** for what a screen was opened on (a project, a card, a run, an ask) replaces the
  screen with one sentence: "Card #62 isn't there any more.", "csv-export isn't there any more." The
  prompt stays, and writes to the factory's chat. Mockup: [card-gone.html](design/ios/card-gone.html).
- **`TOO_MANY`** (R§5.7) is shown as forged says it, "too many requests; wait a minute", and the
  app sends no write for 60 seconds.

### 4.5 Very long text

Mockups: [chat-long.html](design/ios/chat-long.html),
[ask-command-long.html](design/ios/ask-command-long.html).

- **What you're asked to OK is never cut and never scrolls sideways**
  ([§6.1](#61-what-every-ask-keeps)).
- **A message, a description** is shown whole up to 12,000 characters; past that it
  ends with a row "Show all 48,210 characters", which opens it on a screen of its own. In your
  bubble that row stands under the words, and on the screen they stay yours: Body on `panel`. A code
  block longer than 40 lines shows 40 and "Show all 212 lines". Code wraps inside its
  block, and where a line goes on it's set in by two characters. Nothing in a chat scrolls
  sideways but a table wider than the screen.
- **A row of a list** shows one line for a name and two for text, ending in `…`. A card's title,
  what waits and a file's path wrap to as many lines as they need.
- **Text can be selected** in messages, cards and asks, and a long press on a message offers Copy.

### 4.6 Very many items

- **A chat** loads its newest 50 messages (`channel.history { channel, limit: 50 }`) and 50 older
  ones (`before`: the oldest `seq` on screen) each time you reach the top. They
  come in once the chat is still, not while a finger drags it or while it runs on, and what you read
  stays in its place. forged refuses an answer over 6 MiB with `TOO_LONG` (10, R§5.4); the app then
  asks again with half the `limit`, down to 1.
- **Lists are lazy** (rows are made as they come on screen). What waits, runs and a routine's history
  ask for 50 (`limit`) and show "Show more" at the end while forged gave as many as were asked
  for; it asks for 50 more than before.
- **A project's page** folds its backlog to the first five cards and a column that acts as done to its
  newest five ([§5.7](#57-a-project), [project-long.html](design/ios/project-long.html),
  [project-end.html](design/ios/project-end.html)).

### 4.7 Something new

The app and the Pixelbots on the Mac update apart (R§5.3). What the app doesn't know never makes it
fail:

- **A field it doesn't know** is ignored, except inside an ask
  ([§6.7](#67-an-ask-the-app-doesnt-know)).
- **A word it doesn't know** where it expects one of a list (a status, a kind, a trust label) is
  kept as that word and shown as it is, in muted text, with no mark.
- **A kind of event it doesn't know** is ignored. A kind of ask or of ask target it doesn't know
  is shown as [§6.7](#67-an-ask-the-app-doesnt-know) says.
- **`VERSION_MISMATCH`** at the hello replaces the app's screens with one, from the error's
  `data.update` (R§5.3): "Update Pixelbots on this phone", with a button to the app's page in the App
  Store, or "Update Pixelbots on your Mac"; forged's sentence stands under it, and **Try again**.
  Nothing kept is shown behind it, as it might be read wrongly. Mockup:
  [update.html](design/ios/update.html).

### 4.8 Whose words they are

- **Pixelbots’ words** are the app's: labels, heads, states, buttons.
- **A bot's words** stand in a message under the bot's face and name, or inside an ask's box.
  Nowhere else, and never in a bar, a button, a notification or a system dialog. How its message
  begins may stand, muted, on the row that opens it, and on its bot's page under the card it's about. The other exception is the few words a bot gives an ask for lists (`about`, at most 60 characters), which stand
  after "asks" in Pixelbots’ sentence, as on the Mac (R§7.5).
- **Markdown is drawn in messages, cards' texts, a project's instructions and what a bot is for,**
  whoever wrote them ([§8.6](#86-markdown)). Where a line or two of them stand, they lose their marks.
  In an ask, and in a title, words are shown as they are.
- **Every text a bot wrote goes through `marked`** ([§8.7](#87-text-that-hides)) before it's
  drawn, so a character that would show as nothing, or turn the text round, shows as its mark.

### 4.9 States

A state is always a mark and a word, never a color alone. The apps share the words and marks
in `apps/ios/Packages/ForgeKit/Sources/ForgeText/Standing.swift`. Which symbol the app draws
for each, and its color, is in
[DESIGN.md](../apps/ios/DESIGN.md).

| What | On the wire | Mark and word |
|---|---|---|
| A bot, a run, a card (`standing`) | none | none: a bot's description stands there, and a card's column says it |
| | `queued`, `working` | `●` queued, `●` working |
| | `asks_you` | `◆` needs you |
| | `can_go_on` (your limit has reset, and you say whether it goes on) | `◆` can go on |
| | `waits_for_claude` | waits for Claude, without a mark: there's nothing you could do |
| | `not_starting` | `×` Claude Code doesn't start |
| | `finished` | a run: `✓` done. A card: `◆` finished |
| | `failed` | `×` failed, and a run's `error` |
| | `stopped`, `not_started` | `■` stopped, `■` not started |
| | `paused`, `interrupted` | `■` paused, `■` interrupted |
| A card alone (`standing`) | `coming_in` | `●` comes in, or "comes in after #81" (`coming.now.after`) |
| | `didnt_come_in` | `◆` didn't come in |
| | `on_no_branch` (your checkout is on none) | `!` can't start |
| | `waits_for_cards`, `needs_a_bot` | none: "waits for #83" and "no bot yet" say it |
| A routine (`switch`) | `on`, `off`, `tripped` | on · off · `×` off after failing |
| A factory (`state`) | `ok`, `degraded` | none · `!` and its `problem` |
| A limit of your Claude subscription (its percent) | under 90, from 90, from 100 | none · `!` nearly used · `!` reached. Once its reset has gone by: "its reset has passed", without a percent |

**How something stands comes from forged** as one word, `standing`, and the app never works it out from a
status, a column or an ask. The mark, the color and the words beside it are the app's. A word it doesn't
know shows as it is, without a mark.

A time follows a state after ` · `: how long for one that goes on (`2 min`), when for one that's
over (`10:46`, `yesterday 15:20`, `Tuesday 11:05`, `12 December`). None follows "comes in" and "can't
start": the one the app has is the last run's.

---

## 5. The screens

Each screen: its mockup, its parts, the data behind each part (method and fields), and what it
does differently from [§4](#4-rules-every-screen-follows). The made-up factory of the mockups is
`acme`, whose lead is `lead` and whose main project is `shop`, at 10:44 on Thursday 24 December.
Every request names the shown factory in `factory`; it's left out of the tables.

### 5.1 First run

Four screens, each with one thing to do. Mockups: [welcome.html](design/ios/welcome.html),
[welcome-failed.html](design/ios/welcome-failed.html),
[pair-scan.html](design/ios/pair-scan.html),
[pair-camera-off.html](design/ios/pair-camera-off.html),
[pair-camera-missing.html](design/ios/pair-camera-missing.html),
[pair-paste.html](design/ios/pair-paste.html),
[pair-confirm.html](design/ios/pair-confirm.html),
[pair-wrong-mac.html](design/ios/pair-wrong-mac.html),
[notifications-ask.html](design/ios/notifications-ask.html).

**Welcome.** The app's mark, "Your bots, from your phone", "On your Mac, open Settings in
Pixelbots and press Pair. Then scan the code it shows.", **Scan the code**, **Paste the code**, and a line with a lock:
"Encrypted between this phone and your Mac. The relay that carries it can't read it." It's what
the app shows whenever it holds no pairing. A pairing that failed puts its sentence (below) over
the buttons.

**Scanning.** It covers the screen that asked for it: Welcome, or any "Pair again". The camera in a
frame, "Point the camera at the code on your Mac.", and "Paste the code instead", which opens
the paste sheet over it. Apple's `DataScannerViewController` reads QR codes. A code that
`parsePairingCode` (R§4.3) takes is paired with at once. Any other is ignored, and after 2 seconds of
one in view a line says "That isn't a Pixelbots pairing code." until it has been out of view for a
second. A code whose number after `FORGE` isn't `1` is said at once: "This code is from a newer Pixelbots.
Update the app." iOS asks for the camera the first time, with the app's reason: "Pixelbots uses the
camera to read the pairing code on your Mac and to take pictures you send to your bots." If you
say no, the frame holds "Pixelbots may not use the camera. Paste the code, or allow the camera in
Settings." and a button that opens the app's page in Settings. If there's no camera
that scans, or it's restricted, it says "Pixelbots can't use the camera." without that button. A camera
that doesn't start, or stops, is started again by itself, each time with a new scanner, for 3 seconds
in which nothing is said. Then "Pixelbots can't use the camera." stands there with **Try again**, which
tries for 3 seconds more; it's off meanwhile. A camera that stops again before it was on for
3 seconds only has what's left of the 3, not counting the time it was on. The app also tries again when it comes back to the
front. The code just tried isn't taken again by itself: it has to be out of view for a second first.

**Pasting.** A sheet with one field in the monospaced face (no autocorrection, no capitals),
Apple's Paste button (`PasteButton`, which asks nothing), and **Pair**, which is off until
`parsePairingCode` (R§4.3) takes the text. A code it refuses: "That isn't a Pixelbots pairing code."
A code whose number after `FORGE` isn't `1`: "This code is from a newer Pixelbots. Update the app."

**Confirming on the Mac.** As soon as a code is read, the app does its part of R§4.5: it makes its
two keys ([§9.1](#91-keys)), comes in by the pairing door, makes the TLS connection and sends the
hello with `pair`. The `name` it sends is the phone's model ("iPhone 15 Pro"), from a table of
Apple's model identifiers in the app, or "iPhone" for one the table doesn't know. Then the
screen. At once it says "Connecting to your Mac", with **Cancel**; once the hello is sent: "Is this
the number on your Mac?", the six digits from `pairingDigits` in two groups, "Your Mac shows a
number too. If they're the same, say yes there. If not, say no and pair again.", "Waiting for
your Mac", and **Cancel**. The phone has no yes of its own: the Mac's yes is the confirmation, and a
second one here would teach people to tap through it. The phone doesn't lock by itself while it
pairs.

| What happens | The app |
|---|---|
| The hello is answered with `paired` | keeps the pairing ([§9.1](#91-keys)), connects by its own door and shows Waiting |
| `FORBIDDEN` with `data.why` `bad_code` (R§4.5) | Welcome, with "That code is used up or wrong. Get a new code on your Mac." |
| `FORBIDDEN` with `data.why` `refused` or `not_confirmed` | Welcome, with "Pairing was refused on your Mac." or "Nobody confirmed on your Mac in time." |
| Any error that has no row here, as `FORBIDDEN` without a `why` or with one the app doesn't know | Welcome, with forged's sentence |
| `PhoneError.wrongKey` in the handshake | "This isn't the Mac that showed the code", "Nothing was sent.", and **Pair again** |
| The relay closes with 4403 or 4404, or 130 seconds pass | Welcome, with "The code ran out, or your Mac went away. Get a new code on your Mac." |
| The relay can't be reached | Welcome, with "The relay at `relay.example.org` isn't answering." |
| The relay closes with 4429, or refuses with 429 | Welcome, with "The relay had too many tries. Wait a minute, then get a new code on your Mac." |
| The phone has no network | Welcome, with "This phone is offline. Connect it, then pair again." |
| The Mac doesn't answer the handshake | Welcome, with "Your Mac didn't answer. Get a new code on your Mac." |
| An answer the app can't read | Welcome, with "This app can't read what your Mac answered. Get a new code on your Mac." |
| Face ID is turned off for Pixelbots ([§9.1](#91-keys)) | Welcome, with "Face ID is off for Pixelbots on this phone. Turn it on in Settings, then pair again." and **Open Settings**, which opens the app's page there |
| iOS doesn't make the keys, or doesn't keep the pairing | Welcome, with "This phone couldn't save the pairing. Get a new code on your Mac." |
| `VERSION_MISMATCH` | the screen of [§4.7](#47-something-new), with **Pair again** in place of **Try again**, and no App Store button until the app has a page there |
| **Cancel** | closes the connection and shows Welcome |
| The app leaves the foreground | closes the connection and shows Welcome, with "Pairing stopped because you left the app. Get a new code on your Mac." |

A pairing begun from another screen than Welcome goes back to that one, with the same sentence. The
factory has no place for it, so there the scanner opens again and has it over its button.
Every way out but the first deletes the two keys just made (R§14, point 9).

**A phone with no Face ID or Touch ID set up** can't make the answer key
(`.biometryCurrentSet` needs one). It pairs all the same, leaves `answer_key` out (R§4.5), and keeps
"no answer key" with the pairing. The signed asks then say so ([§6.3](#63-a-signed-ask)).

**Notifications** are asked for later, when there's a reason ([§11.1](#111-asking)).

### 5.2 Projects

Drawing: [iphone-projects.png](design/simple/iphone-projects.png). `project.list` supplies the
active projects, main first then newest. A row opens its project, never a conversation. It has
its name and the most important state mark from the existing board/ask data. A standing sentence
is omitted until the Mac supplies one; instructions are not substituted for progress.

Quiet projects have one row with a chevron, "4 quiet projects", opening the existing quiet list.
No projects says "No projects yet. Ask the lead for one in Chat." Failed reads retain known
projects and an in-place retry; being away retains the reach line. When Now, Next and results are all empty after successful reads,
explain that there is no current work, even if completed cards without results exist. Quiet projects
use the same board icon in muted grey.

### 5.3 A chat

Drawing: [iphone-chat.png](design/simple/iphone-chat.png). The single conversation with the lead
opens at its newest line and follows a reply until the person scrolls away. The round newest
button jumps there immediately and stays available until the end is measured. A short drag away from the
bottom stays where released. If momentum interrupts the jump, retry when the swipe stops.
Both jump controls have a 44-point tap area around a smaller visible surface.
Paging older messages and jumping to your previous message preserve the
draft and the text being read. Tapping Chat at the top left opens the lead’s page. Every bot reply and result
shows its author's face, name and clock time, including replies from the lead. The main project's `answers` identifies the lead;
its wire channel is `all` (ADR 50). A factory without one asks for a bot with @.

Project and work pages have a prompt that writes here, not conversations of their own. Question links select
the exact shared question in Chat (§5.6).

Accepted work comes into the lead chat at `done_at_ms`, or `at_ms` on an older factory, only after
its card is known to be Done. Its bubble replaces the durable answer notice naming that card;
a session-only acknowledgment yields too. Today's forged emits no durable Done answer sentence, so
an in-memory row occupies that time. Only a complete “You said #83 is done” notice can yield, never a
card mentioned in another answer. Older results wait for the corresponding history page. Consecutive results
of one project show at most three, then “4 more in shop” opening its results. The shared bubble shows
the whole After picture when present, a heading with the project, full title and linked card number,
then the sentence. The number opens the original card. “See details” and the rest of the bubble open the work page. A result without After omits only the picture.

Existing project names, card numbers with the complete title and @bot names (hyphens included)
are semibold underlined links in messages, including yours. Only known destinations in the current
factory link. ForgeText reads them outside code, Markdown links and web addresses; unknown numbers
and hidden characters never create a link. The phone has no file links. Navigation pushes in the
current tab; Back preserves the chat's position and draft.

Messages left unsent in a project's or card's former conversation stand in Chat, under
“To project shop” or “To card #84”, with their original words and refusal. **Send again**
and **Delete** act on that original outbox, never on the lead's conversation. The recipient
and request id stay unchanged (apart from the existing explicit `CONFLICT` retry rule).
Reading a work page reads its history only: it never opens an outgoing conversation or
sends one of these messages on reconnect. These retained messages always wait for an explicit retry.

| Part | Data |
|---|---|
| The messages, oldest at the top, with a line for each day | `channel.history { channel, before, limit }` → `seq`, `id`, `author`, `author_kind`, `text`, `ts_ms`, `run_id`, `reply`, `approval`, `pictures` (R§8.3) |
| **Your message** (`author_kind` `you`): a bubble at the trailing edge, its pictures above it, drawn as Markdown ([§8.6](#86-markdown)). It's as wide as the page if it holds code or a table. The time stands under the last bubble and stays on the long press menu with Copy | |
| **A bot's reply** (`bot`): leading bubbles, drawn as Markdown ([§8.6](#86-markdown)) | |
| A reply's head, in every chat: the bot's face, name and time, and under them the folded line of what it did | the fold: `run.get { run }` → `steps` of kind `tool_call` that finished between the run's message before and this one, worded by `words` ([§8.8](#88-what-the-app-works-out-as-the-mac-does)): "read 3 files, ran 1 command" |
| The fold, opened by a tap: one line for each call, its verb and what it acted on; a failed one starts with `×` | `steps[]`: `tool`, `summary`, `status` |
| **Pixelbots’ own line** (`forge`): muted and small, as `#58 done · developer` | |
| **Your shell's output** (`shell`): not shown. It's yours on the Mac (`visibility` `humans`) | |
| **A notice of an ask** (`approval` is `asks`): while that ask waits, a row with `◆`, what it asks ("qa asks to run `cargo test`", else the ask's head) and a chevron, which opens the ask ([§6](#6-asks)). Once it's answered, the notice is Pixelbots’ muted line | `approval.id`, `approval.what`, and whether `approval.list` still has that id |
| A message's pictures, at most four in a row | `pictures[]`: `id`, `width`, `height`, `trust`, `gone`; each from `image.get { id, size: "small" }` |
| **A reply being written:** its text as it comes | `run.delta` → `run_id`, `reply`, `text`, for this `channel`. When the message with that `run_id` and `reply` is posted, it takes the draft's place |
| **The live line,** one for each run of this chat that goes on, under its run's newest words, or at the chat's end while it has none: its state ([§4.9](#49-states)) and `■ Stop`. Under one that can go on: "Let this run go on from your Mac." | `run.list`: runs whose `channel` is this one and whose `status` is `queued`, `running` or `waiting` |
| A run that ended otherwise than by finishing: a muted line under its last message: `■ stopped · 10:46`, `× failed · cargo test exited 101`, `■ interrupted · resume it on your Mac` | `run.list`: `status`, `updated_at_ms`, `error`. A run this phone stopped reads `■ stopped · you stopped it at 10:46` |

**Stop** asks first, in Apple's confirmation dialog: "Stop ops's run?", **Stop run**, **Keep
going**. Then `run.cancel { run, request_id }`.

**A reply being written** is read from its start each time it grows (as ADR 28 has it), so a
half-written `**` shows as it is until its other half comes. The app asks for `run.get` when a
chat with a going run opens, at the first piece of each reply, when a message of the run is
posted and when the run ends: that's when the fold can have changed. A phone isn't sent
`tool.called` (R§5.6), so there's no timer and nothing between.

- **Empty:** "Nothing here yet." In the factory's chat: the lead as on its page, its face and its name, with
  "Say what you want, and it proposes the work and the bots for it." in its description's place.
- **Not connected:** a message written now shows "Not sent yet" under its bubble
  ([§10.2](#102-what-you-send)).
- **A picture that's gone** (`gone`): a box of its shape that says "no longer kept".

### 5.4 The message field

Chat alone has the prompt, as described in §2 and drawn in
[iphone-chat.png](design/simple/iphone-chat.png). The microphone and Send sit at the trailing edge and move below the words when focused. The resting prompt is 52 points high and grows to six lines; then its words scroll.
Its hint is “Message lead · @ a bot”, with the actual lead's name. The question tray takes
its place, restoring the exact draft on Later. Sending pictures is not built.

| Part | What it does |
|---|---|
| `+`, from milestone I5 on | Apple's menu: **Photo Library** (`PhotosPicker`, which needs no permission) and **Take Photo** (the camera) |
| The microphone | Hold to talk, below |
| The text | Grows to six lines, then scrolls. The placeholder says who gets it: "Write to lead · @ another bot" in the factory's chat, "Write to shop · @ a bot" in a project, "Write to developer" on a card. The keyboard's dictation works here |
| The pictures you added, above the text, each with `×` | At most four (R§8.3). A fifth isn't taken, and a line says "A message carries up to 4 pictures." |
| The send button | On when there's text or a picture |
| A line above the field: what sending starts | `channel.preview { channel, text }` → `runs[]` (`bot`, `card`), `unknown_mentions`. "Sending starts designer, on #62"; "Sending starts no bot. Name one with @."; "No bot is called @desinger." Asked 300 ms after you stop typing. In the factory's chat it shows only when you name another bot or one nobody knows, as the rest goes without saying |
| Bots' names, in a row above the field, while the word you type starts with `@` | `bot.list` |

- **Hold to talk:** while you hold the microphone, Apple's recognizer turns what you say into text in the
  field, on this phone: nothing you say leaves it. Your words go after what's there, and nothing is sent
  until you send it. An empty field says "Listening…" meanwhile. It ends when you let go, when a call comes
  and when the app goes to the back. Once you change or send the text, what's still heard goes nowhere.
  - The microphone is asked for at the first hold, not before. After a no it says "Pixelbots can't hear you.
    Allow the microphone in Settings.", with a button that opens them.
  - A tap says "Hold the button while you talk." With VoiceOver it's on and off.
  - Where the phone can't turn your language into text by itself, there's no button. The simulator can't.
- **A picture is made ready on the phone** before it's sent, as R§8.2 asks: at most 2,048 on its
  longer side, sRGB, turned upright, and written anew without its place, camera and other data
  (`CGImageSource` to `CGImageDestination`, copying no properties). A screenshot stays a PNG; a
  photo becomes a JPEG at quality 0.85. One still over 3,750,000 bytes is written at quality 0.7,
  then 0.5, then at three quarters of its size, until it fits.
- **Sending:** `image.put { kind, data, request_id }` for each picture, two at a time (R§5.7),
  then `channel.post { channel, text, pictures, request_id }`. The bubble is there at once; each
  picture has a ring until its `image.put` is answered.
- **What you wrote and didn't send** is kept for each chat, so leaving a chat loses nothing.
- **Text that starts with `/` or `!`** is sent as text (R§5.4), with the ordinary recipient preview
  and no special notice.
- **`#`** offers projects and cards in the existing horizontal chips, without faces. Typing filters
  project names and card numbers or titles. A tap inserts the reference; it never sends or opens it.
  Only the phone's existing project/board calls supply the list.
- **Over 100,000 characters** the send button is off and the line says "A message is at most
  100,000 characters."

**After sending** (#341; placement decided by the operator). Writing stays in Chat. On another page of this factory, the last sent
message has one quiet receipt: the bot's face, “Waiting for answer from **designer**”,
and the moving working mark at the end. A busy bot says “**designer** answers when its
run ends”. Once a message from that run arrives it shows the face, **designer** and the
start of the answer, without Markdown. A bot asking says “**designer** needs you”, with
its needs-you mark; a failed bot says “**designer** got stuck”, with the failure mark.
One that ended without answering says “**designer** finished without an answer” or “**designer** was
stopped”, unless another bot is still at work on it.
Several bots begin with “Waiting for answers from **designer** and **developer**”, naming
only those still awaited, then show the newest answer. Interrupted or suspended work uses
Chat's standing (“**designer** can go on”, “**designer** waits for Claude”, or the standing
sent by the Mac), with its mark; it is not still working and does not hold the receipt forever.
VoiceOver reads the same name and answer as the receipt. If the Mac has yet to report
what the run had read, the line says “**designer** answered” without showing the words.

On another page the receipt stands above its empty prompt, a slightly narrower solid `panel` tab
with rounded top corners and the prompt's hairline edge, joined without a gap. It goes while
you write there. Without a prompt it is a standalone pill on the same ground and
edge, just above the tabs. A question occupying this place wins: the
receipt waits. It never shows in Chat, where the message itself is read. Recipient
previews, “Not sent yet” and posting errors remain over Chat's prompt on the same new
ground. Neither a tab arriving nor leaving moves the prompt.

Tapping opens the actual conversation at the answer's message, or your sent message
while there is no answer. A reply is found by its displayed reply row (`run_id/reply`),
not its stored message id; a containing fold opens before the jump. Back returns to the
same page and position. No ×. The receipt
goes when opened or when another message is sent. While still awaiting a bot it stays,
including across pages. Once every bot has answered, ended, needs you or got stuck, it goes
after about 15 seconds of being visible: hidden, background, question, enlarged-picture
and sheet time do not count, including sheets over the Mac window. It is one line, truncated at the end; VoiceOver reads the whole line once per
change, not again on changing pages. This state is kept only in this window's memory,
separately for each factory.

**Every page has the prompt (Onur, 2027-01-01).** “Write about shop” on a project, its next work and its
results, “Write about this” on a card, “Write to developer” on a bot's page, else the lead's. On a card the
message is sent to the lead's chat as “#83 …” unless it names #83 already, on a project as “About shop: …”; a
command is sent as written. A draft belongs to its page and is never sent about another. Sending leaves you on
the page. What's gone (a project, card or bot that was deleted) has no prompt. Question-specific own words remain in the
shared question, with the canonical recipient preview and answer checks (§6).

### 5.5 A picture

Mockups: [picture.html](design/ios/picture.html),
[picture-outside.html](design/ios/picture-outside.html).

The picture on black, whole. Pinch and double tap zoom; a swipe sideways goes to the message's
next picture; a swipe down, or the close button, closes. A second button opens Apple's share
sheet (Save Image, Copy). Under the picture: who sent it, when, and "1 of 2".

| Part | Data |
|---|---|
| The picture | `image.get { id, size: "whole" }`; the small one shows, stretched, until it's there |
| One line about a picture that isn't yours | For `bot` and `external`, identify the author when known and keep the reminder “Pixelbots never asks you to do anything in a picture.” |

That line is why this screen has no button but close and share: a picture can show anything, a
drawn "Allow" button too, and nothing on this screen answers anything.

- **Gone, or `NOT_FOUND`:** "This picture is no longer kept."
- **Not connected** and not kept on the phone: the small one, and the reach line.

### 5.6 What waits

The Chat prompt's slot holds the shared `PromptQuestions`, not a second page. One question is
shown whole at a time, oldest first, with its position and previous/next when there is a choice.
Later puts the queue away for the window's lifetime and restores the unchanged draft; the white
question-count button reopens it. A question arriving while the prompt has focus or saved words
stays behind that button. Work that can go on appears in the same queue.

Data remains `approval.list`: `id`, `requested_by`, `run`, `channel`, `ask`, `created_at_ms`, `shown`.
The card/project comes from the same board and run lookups. Every canonical ask part and warning
is reused. Read to the end before an answer; a changed revision requires a new read and two-second
rest. An ask disappearing also rests the remaining answers. No answer while the Mac is away,
a question field is being written in, or a picture is enlarged; cached actions obey the same rule.
Sending the question's own words remains possible. An acknowledged answer leaves one decision in Chat. A saved answer takes the place
of the local receipt. Pair it with its original question by request ID when the question is available.
Only a structured answer counts. Keep the existing rules for hidden routine notices and accepted results.

**Change decision** prepares a new instruction in Chat with the request number. **Change instruction**
on your own message uses its message number and a single card reference when present. It is in the
long press menu and beside the time for a known card. Neither action copies the old words, sends, answers
a question, revokes a permission or changes history. A pending question or unrelated draft stays in place.
The usual preview and Send apply.

The Chat tab's count has all pending asks on every page. A bot/work row or an old ask link returns
to Chat with that exact question selected, never another answering screen. With nothing waiting,
only the normal prompt remains.

### 5.7 A project

Drawing: [iphone-project.png](design/simple/iphone-project.png). One page in the tab it was
opened from: its name and 16 × 14 bot faces, then **Now**, **Done**, **Next**. Each face has a
separate 44-point target. Parts with nothing in them are absent. There is no Files or About
part. A missing standing sentence is omitted, not inferred from instructions.

`board.show` supplies the work. Now keeps every card needing the person even if its column
acts as Done or Next, and conservatively keeps unknown columns. Next has the first three
ready/backlog cards not waiting for the person; **All N** opens the complete existing list.
In Now and Next, including the full list, put the underlined number immediately after the last word of the title.
The number opens the original card. The title and state open the work or its pending question.
The state uses PixelMark:
moving tiles, empty field for needs you, broken block for got stuck. Cards cannot be moved here.

Done has up to three accepted results from the project's `result.list` page, newest first.
The row has 16-point side margins and 12 points between cards. One card fills the row.
With several, each takes 85% of the available width up to 320 points, leaving the next card in view.
Keep the whole picture, sentence, underlined card number and day together. Here, in scrolling bot rows and in prompt choices,
fade only the edges with more content beyond them. Tapping the number opens the original card.
The entire remaining tile, including the picture, date and blank space, opens the result. **All N** uses the reply's true total (§2), and appears when
more than three exist. No factory-wide results page exists.
Chat, Done, results and work pages omit routine outside-content notices, including in VoiceOver.
Keep provenance data, restrictions and every warning required to answer a question.

A missing project says so and cannot write. Failed reads retain known content and a retry;
being away retains the reach line. The prompt writes about the project (§5.4).

**The list of projects** has those you pinned first, then the others, each with its mark and when it was last
used. A long press offers Pin or Unpin, Move up and Move down, and a row can be dragged to any place. This is kept
on the phone alone and changes nothing on the Mac. **New project** begins a message to the lead and sends nothing.

### 5.8 A card

One work page opens within its source tab, with Back to the source. `card.show` supplies the
name, project and bot links, original request and author. Unknown authorship remains unknown.
The request is never a second conversation. Beyond 12,000 characters it ends with **Show all N
characters**, opening the whole attributed request in this tab. No card number replaces its name.

The underlined number at the end of the title opens the original card from any work page.
Show the card's number, title, column, assignee, project, priority, blocking cards and full attributed
request when available. Keep the draft for that card. Back returns to the previous
page. The open card’s own number ends its heading. Omit the list of cards that follow it. Other card numbers in its request link
only when known (§5.4).

Below the title, put a label above each chip’s value. Cards show Project, Status with its
mark and Assigned to. Results show Project and Completed by. Use the pixelbot’s own face
alongside its name, space chips evenly without separators and tint failures red.
Show each update directly on the page before the original request, with the pixelbot’s name
and time above its words. Use **Latest update** for finished work. Under way, **Now** has the bot's last words from the existing card history, its failure reason
when known, and **Stop** after confirmation, disabled while the Mac is away. An accepted result changes the head to its result
sentence, with an inline card link, project and bot, whole Before and After pictures and **What was tried** before
the original request under **Details**. Place the visible author credit below the description.
VoiceOver announces the author before the text. A merely finished or unaccepted card never receives this
accepted presentation. Missing work says “This work isn't here any more.” and cannot write.

The prompt writes about this work (§5.4). “Not yet” on its question opens Chat with `#83 ` begun,
preserving the draft, and sends nothing. A pending “Is it
done?” is in the shared question tray: signed Yes after Face ID, or the canonical unsigned
Not yet/own-words route. Nothing on the work page answers it by itself. Steps, activity and
other run machinery aren't shown.

### 5.9 Results, Activity and Used

Results belong to a project (§5.7). Its list pages `result.list` by that project and cursor,
newest first, with an inline number after the sentence and the date underneath (“Today” for the same day, a capital for a
standalone date) and whole Before/After pictures from `result.picture`. Show more reads the next
page without replacing those already read. A tap on a picture enlarges it; the result opens its
work page. Failed or unavailable reads say so, never “empty”; unaccepted work isn't shown as Done.
There is no factory-wide results destination.

Activity has no page or tab: the Bots timeline (§5.10) takes its place, without routines, run
numbers or steps. Removing Activity grants no connections, files or Knowledge calls.

**Usage & limits** opens a sheet from **…** with no prompt. The phone reads limits while this sheet
or the usage page is open. The toolbar shows no combined percentage. Group every reported window under
its provider. Show the selected provider first when the factory's read-only `:model` preview identifies one.
Keep all providers in the supplied order if unavailable. Show Claude's session as five hours. For Codex
use the duration it reports. A missing window makes no claim about the allowance.

**Used.** Mockups: [used.html](design/ios/used.html),
[used-near.html](design/ios/used-near.html),
[used-reached.html](design/ios/used-reached.html),
[used-unread.html](design/ios/used-unread.html),
[used-old.html](design/ios/used-old.html),
[used-loading.html](design/ios/used-loading.html),
[used-mac-away.html](design/ios/used-mac-away.html).

| Part | Data |
|---|---|
| **Each provider’s limits** by name, when it resets, and how much of it is used in percent. From 90% "nearly used", at 100% "reached" ([§4.9](#49-states)) | `usage.limits` → `providers[]`: `name`, `read` (`at_ms`, `limits[]`: `name`, `percent`, `resets_at_ms`), `unread` |
| Under a reached Claude limit while runs wait for Claude, show "Run #152 goes on by itself once the limit resets.", or "Pixelbots asks you about run #152 once the limit resets." | `run.list` (`standing` `waits_for_claude`), and the Mac's setting `go_on_after_limit` (`settings.get`). While that isn't known, nothing is said |
| **Used in this factory:** today's tokens of the day's, then each day before it back to Monday | `usage.summary` → `today.tokens`, `daily_tokens`, `week[]` |
| `needed you`: how often today, and how fast you answered | `asks`, `answered_in_ms` |
| `went wrong`: how many of today's runs failed | `failed` |

- **`usage.limits` and `settings.get` are on the phone's list for this page** (R§5.4). `settings.get` gives
  `go_on_after_limit` and nothing else; a phone can't set it.
- **The limits are the whole Mac's,** not the factory's. The account, its address and its plan never show.
- **They have a time** in their label ("as of 10:02") once they're over 10 minutes old, when the last try to
  read them failed, and while the Mac is away. A limit whose reset has gone by since has no percent.
- **They can't be read:** "can't be read: " and `unread`, or "can't be read now: " under older numbers.
  Pulling down asks again. While the Mac is at its first read, the app asks again every 2 seconds.
- **Numbers of a day that's over** (the Mac went away before midnight) aren't called today's: that day has its
  weekday's name, and the two facts are left out.

### 5.10 The bots, and a bot

Drawings: `iphone-bots*.png` in [the simpler apps](design/simple/README.md). One page: a horizontal
strip of 48 × 42 faces, each in a 68 × 92 choice with name and state mark, then one timeline.
The lead is first, followed by the other bots in factory order. A tap selects that bot and
shows its purpose from `bot.list.description`; another tap clears the selection. Unselected
faces dim, but their names and marks remain readable. A bot link from a project or work page
opens this same page with that bot selected, in the current tab, with Back unchanged.

The timeline uses existing `run.list`, `approval.list` and board data: **Now**, **Today**,
**Yesterday**, omitting empty history days. Questions are rows under Now, not history; a tap
selects that exact question in Chat. Work awaiting acceptance never also appears as finished.
Work rows have an author face unless one bot is selected, and open the same work page.
When the connected factory reports no current work or questions, keep Now and show “No bots are working right now.”
A filter names the selected bot instead. Suppress idle text on incomplete or failed reads and while disconnected.
A missing selected bot says it is gone and offers
no prompt or invented timeline. Known data stays while the Mac is away.

The prompt writes to the chosen bot, or to the lead while none is. There is no separate list of a bot's cards, old bot chat, or instructions/model/memory
page on the phone.

### 5.11 Routines

*This section still describes the screen as it was before 2026-12-31; [§2](#2-how-its-laid-out) holds where they differ.*

Mockups: [routines.html](design/ios/routines.html), [routine.html](design/ios/routine.html).

**The list,** from Activity: `routine.list` → `routines[]`, `here`, `host`, `paused_at_ms`. A row:
the routine's name; under it its switch ([§4.9](#49-states)), what it starts, and when it's due
next. Above the list, when it applies: "Routines are paused on your Mac since 09:12." or "This
Mac doesn't run this factory's routines. `studio-mac` does."

**A routine,** from its row in the list:

| Part | Data |
|---|---|
| Its name and its switch | `name`, `switch` |
| `when` | `when` |
| `starts` | `action` (the bot or the workflow) and `project`: "ops, in shop" |
| `tells it` | `instruction` |
| `limit` | `guards`, joined with commas |
| **History:** each time it fired, newest first: what came of it and when | `routine.history { name, limit: 50 }` → `outcome`, `run.status`, `fired_at_ms`. For `started`, the run's state, and for a run that failed its `error` when `run.list` has that run; else the outcome's words: "over its budget", "too deep", "the factory's budget is used", "no project", "refused" |
| **Ask lead about it,** with the lead's id | goes to the factory's chat, with "About the routine `heal-incident`: " in the field |

There's no switch and no "run now" on a phone: it changes no routine, and you tell a bot. The Mac app
has both, on the same page.

- **Empty list:** "This factory has no routines. Ask a bot for one."

### 5.12 Runs

*This section still describes the screen as it was before 2026-12-31; [§2](#2-how-its-laid-out) holds where they differ.*

Mockups: [runs.html](design/ios/runs.html), [run.html](design/ios/run.html),
[run-failed.html](design/ios/run-failed.html).

**The list,** from Activity: `run.list { limit: 50 }`, newest first: the bot's face, what the run was for,
and under it the bot, its state and when.

**A run:** `run.get { run }` → `run`, `steps`.

| Part | Data |
|---|---|
| The bot's face and id, `run #152` | `run.bot`, `run.number` |
| Its state and, while it hasn't ended, `■ Stop` (as in a chat). Under "can go on": "Let this run go on from your Mac." | `run.standing`, `run.status`, `run.created_at_ms`; `run.cancel` |
| A row while an ask of this run waits, which opens it | `approval.list`, by `run` |
| `asked` | `run.asked` |
| `in`, a row that opens that chat | `run.channel`: "the factory's chat" or "csv-export" |
| `routine`, `card`, each only if there is one | `run.routine`, `run.card` |
| `tokens` | `run.tokens_in`, `run.tokens_out`: "18k in, 2k out" |
| `error`, for a run that failed | `run.error` |
| **Steps,** newest first: a verb and what it acted on, and "failed" after one that did. A call of the model isn't one | `steps[]`: `n`, `kind`, `tool`, `summary`, `status` |

### 5.13 Settings

*This section still describes the screen as it was before 2026-12-31; [§2](#2-how-its-laid-out) holds where they differ.*

Mockups: [settings.html](design/ios/settings.html),
[settings-forget.html](design/ios/settings-forget.html). A sheet, from the factory menu.

| Group | Row | Data and what it does |
|---|---|---|
| **Your Mac** | `studio-mac` · paired 12 December | the hello's `mac`, and the day of pairing, both kept on the phone. When it isn't connected, the reach line stands in this sheet as in every other |
| | Relay · `relay.example.org` | the address in use ([§10.1](#101-the-connections-life)) |
| **This phone** | Called on your Mac · phone 1 · iPhone 15 Pro | the hello's `number`, and the name sent at pairing |
| | Allowing from here · on, with Face ID | the hello's `signed_answers`. Off: "off on your Mac". No answer key: "not on this phone" ([§6.3](#63-a-signed-ask)). "Touch ID" on a phone that has that |
| | Face ID to open Pixelbots, a switch | [§5.15](#515-the-app-lock) |
| **Notifications** | When a bot needs you or answers, a switch | [§11](#11-notifications). One switch, since the Mac holds a token or none (R§9.4) |
| | **Forget this Mac** | asks "Forget studio-mac? This phone's keys for it are deleted, and the chats kept here. Your Mac lists this phone until you remove it in Pixelbots’ Settings there.", **Forget**, **Cancel**. Then [§9.4](#94-when-its-deleted), and Welcome |
| | Pixelbots 0.1 (14) | the app's version and build |

### 5.14 Several factories

Mockup: [factories.html](design/ios/factories.html).

The menu under the factory's name, in three parts: **Activity**, with how many need a look, and **Used**
([§5.9](#59-results-activity-and-used)); the factories; **Settings**. The factories are `factory.list` → `id`, `name`,
`state`, `problem`.

- **A row:** the factory's name and, when asks wait there, "4 wait for you" under it (`approval.list`
  of that factory). The shown one has a check.
- **A factory whose `state` is `degraded`** shows its `problem` under its name ("not loaded:
  forge.toml is missing"). It can be chosen; what it can't give then shows as an error's line
  ([§4.4](#44-an-error)).
- **Choosing one** shows it on all three tabs, each at its first screen. Which one was shown is
  kept.
- **The factory's name in the bar carries a small grey tray** when asks wait in a factory that isn't shown,
  so one that waits elsewhere isn't missed: the Mac sends no notification while the app is in front. The
  count on the Waiting tab is this factory's alone. VoiceOver reads "asks wait in another factory".
- **A limit that's nearly used** isn't said in the menu: the Mac reads the limits only when somebody looks.

The app is subscribed to every loaded factory ([§8.4](#84-state-and-how-events-change-it)), so the
counts are true while it's connected.

### 5.15 The app lock

Mockup: [locked.html](design/ios/locked.html).

"Face ID to open Pixelbots" is on from the first pairing ([§18](#18-questions)). While it's on,
the app asks for Face ID (`LAContext`, `.deviceOwnerAuthentication`, so the phone's passcode works
when Face ID doesn't) at a cold start and when it comes back after more than 60 seconds away.
Until then it shows the app's mark and **Unlock**, and nothing of your factory. It connects only
once it's unlocked. A notification that was tapped opens its place after the unlock.

- **A phone with no passcode** can't lock: the switch is off and reads "Set a passcode on this
  phone to use this."
- **The app switcher** never shows your factory, lock or no lock
  ([§9.3](#93-how-its-protected)).

The lock is for someone who picks up your unlocked phone. It's apart from the Face ID of a signed
answer, which is asked for every time whatever this switch says.

### 5.16 Not let in

Mockup: [not-let-in.html](design/ios/not-let-in.html).

When the relay closes with 4403 (R§3.4, R§3.6), the app stops trying and shows one screen in
place of the others: "**This phone isn't let in** · It was probably removed on studio-mac. If you
didn't remove it, try again first."

| Button | What it does |
|---|---|
| **Try again** | connects once more |
| **Pair again** | Welcome's scanning, for a new code from the Mac. When the new pairing succeeds, the old one is deleted |
| **Forget this Mac** | asks first: "Forget studio-mac? This phone's keys for it are deleted. If your Mac still lists this phone, remove it in Pixelbots’ Settings there.", **Forget**, **Cancel**. Then [§9.4](#94-when-its-deleted), and Welcome. From I10 the question also names the chats kept here |

The phone can't be sure that it was removed: a relay may lie about a door (R§3.6), and a Mac
restored from an older backup may not know this phone. So this screen covers everything, and of
what's kept only the copy that can be loaded again is deleted when it first shows: the lists, the
messages, the pictures. The keys, the outbox and what you wrote and didn't send stay, and are
there again after a "Try again" that gets in. They go with **Forget this Mac**, or when a new
pairing has succeeded ([§9.4](#94-when-its-deleted)).

---

## 6. Asks

**#331:** asks use the shared read-to-end panel in Chat (§5.6), with canonical answer checks.
For Done, “Yes, done” uses #329's signed `once` only with a whole signed snapshot, an available
signing key and the Mac's switch on. “Not yet” signs nothing: it returns to Chat with `#83 ` begun
before the existing draft, and sends nothing. There is no unsigned Done denial.
Pending Before/After previews use `result.picture` for the ask's card, not `result.list`, which
only lists accepted results. Each side is read independently; an unavailable side keeps the
Mac's refusal and is never replaced by the other. Answers wait until both reads settle and the
whole content has been seen. Enlargement blocks answer controls and held actions until dismissal.

An ask is the most careful thing the app shows (spec §16.8, PRODUCT.md): a tap here lets a bot
act as you on your Mac. Each part below names its mockups.

What a phone may answer is R§6.1, settled by Onur on 2026-12-24: a `mention` and a `question`
freely; a `permission`, a `budget`, a `run_start` and a `gate` with `once` or `deny`, signed after
Face ID, while the Mac's switch is on. Card #329 adds `done` with a signed `once` under that same
switch; a no is still a message in the card's chat. Every other kind is shown and answered on the Mac.

### 6.1 What every ask keeps

An ask stands whole in Chat's question panel ([§5.6](#56-what-waits)). Its data is the ask in
`approval.list`; navigation never creates a separate answering page or sheet.

**Its parts, in this order:**

1. **The head:** the face of the bot that asks, one sentence in Pixelbots’ words, the one the Mac's card has
   ([§8.8](#88-what-the-app-works-out-as-the-mac-does)), "developer wants to run a command", and under it
   the card it's on: "shop · Export endpoint #61". An ask of Pixelbots’ own or a workflow's has `◆` in the
   face's place. The question a bot asks is never the head.
2. **The box:** what isn't Pixelbots’. The command, the path, the bot's reason, the bot's question.
   Inside it, each part stands under its name (`in`, `reason`).
3. **The facts and scope,** in Pixelbots’ words, each beside its name: as whom it runs and what the answer covers. Approval-relevant notes follow them, including “A yes covers the code of later projects too.” The card isn't a fact: the head has it. Scope is never an answer footer or optional detail.
4. **The answers,** after all of that in the same scroll, so they can't be reached without passing
   what they cover. They aren't pinned over the content.
5. **The details,** such as `asked`, when it came, after the answers. Both apps use this order for every supported ask, including Mac-only asks shown on a phone. Tool input schemas are part of the question, not a placeholder saying the Mac shows them.

**Rules:**

- **Nothing is cut, folded or scrolled sideways.** A command is set in the monospaced face and
  wrapped by the app's own rule: at spaces only, each further line set in by two characters; a
  word longer than a line breaks at the line's end. The command's own line breaks and tabs show
  as `␊` and `␉`, and a new line starts after `␊`
  ([ask-command-long.html](design/ios/ask-command-long.html)).
- **Text in an ask is drawn as it is:** no Markdown, no links, nothing iOS would make tappable (a
  phone number, an address), always left to right, and through `marked`
  ([§8.7](#87-text-that-hides)).
- **What the answer covers is said** in a fact, `covers`: "this one call".
- **No answer is made easier than the other:** the two have the same size and weight, none is
  chosen in advance, and neither has the accent. No swipe answers, and no notification does.
- **A bot's words never leave the box,** and Pixelbots’ never enter it.
- **When what's shown changes while the sheet is open** (an `approval.` event for this ask, then
  `approval.get`), the new content takes its place under the line "This ask changed. Read it
  again.", and the answers are off for 2 seconds, so a tap meant for the old one can't land on the
  new.
- **When it was answered meanwhile,** here or on the Mac, the answers give way to how it stands:
  "You allowed it once, at 10:45." (`status`, `answer`;
  [ask-answered.html](design/ios/ask-answered.html)).
- **Not connected:** the answers are off, and "Connect to answer." stands under them
  ([ask-command-away.html](design/ios/ask-command-away.html)).

### 6.2 A question

A bot asked with `ask_you` (R§7). No Face ID: it allows nothing. Mockups:
[ask-question.html](design/ios/ask-question.html),
[ask-question-words.html](design/ios/ask-question-words.html).

| Part | Data (`ask`, R§7.2) |
|---|---|
| The head: "designer asks which mock to build" | `requested_by`, `about` |
| In the box: the question, as it is | `question` |
| `holds`: "#62 Export button, until you answer", or "qa's run #153, until you answer" | the run, and its `card` |
| Under the head, when its run has read content from outside: "This run has read content from outside. Don't answer with a secret." | `tainted` |
| The choices, one button each, whole | `choices[]`; a tap sends `question.answer { id, choice, request_id }`, `choice` counted from 1 |
| **Answer in words** | opens a field under it; **Send** sends `question.answer { id, text, request_id }`. At most 4,000 characters (R§7.4); the count shows from 3,500 |

A question without choices shows the field at once. A question has no "deny". What forged refuses
(R§7.3) is said under the answers in its words.

### 6.3 A signed ask

A `permission`, a `budget`, a `run_start`, a `gate`, or a Done yes (below). Mockups:
[ask-command.html](design/ios/ask-command.html),
[ask-command-light.html](design/ios/ask-command-light.html),
[ask-command-mac-only.html](design/ios/ask-command-mac-only.html),
[ask-command-refused.html](design/ios/ask-command-refused.html). Two answers, `once` and `deny`,
in the Mac's words for that kind (`forge::asks::answers`):

| Kind | `once` | `deny` |
|---|---|---|
| `permission` | Allow once | Deny |
| `budget` | Go on with 150 more tool calls (`more`) | Stop the run |
| `run_start` | Start it | Start nothing |
| `gate` | Pass it | Stop it there |

The iPhone gives signed answers equal widths and heights on one row when they fit.
With larger text or long choices they stack. A command shows its folder and quoted reason
inside the box. When the complete scope is one call as the Mac owner, the prompt says
“Runs once as you on your Mac.” Any additional scope keeps the full list of facts.

**Either answer asks for Face ID** (Touch ID on a phone that has that), as R§6.2 has it: the
answer is signed by the answer key, which iOS lets sign only after it. Under the answers of a
permission stands "Edit the command or save a rule on your Mac.", or "Keeping a
rule is done on your Mac." for what isn't a command.

**The answers aren't offered,** "Answer this on your Mac" stands in their place with one of
these lines, when:

| When | The line |
|---|---|
| The Mac's switch is off (the hello's `signed_answers`) | "Allowing from a phone is off on studio-mac." |
| The phone made no answer key ([§5.1](#51-first-run)) | "This phone has no Face ID, so it can't answer this." |
| The answer key is gone: a face or a finger was added or removed since pairing (R§4.1) | "Face ID changed since this phone was paired. Pair it again to answer from here." |
| forged sent the ask without `shown`, as it isn't whole: a change with lines left out, or a long card's text or comment of which only the start came (R§6.2) | "12 more changed lines aren't shown here. Your Mac shows the whole change." (`more`), or "This text goes on. Your Mac says more about it." |
| The ask holds something this app can't show ([§6.7](#67-an-ask-the-app-doesnt-know)) | "This version of the app can't show all of it. Updating the app may." |

The app learns that the key is gone when iOS refuses to find it, or refuses to use it while the faces
or fingers set up are others than those it was made for; it then keeps "the answer key is gone" with
the pairing. A cancel, a locked phone or too many wrong faces never count as that.

### 6.4 What each signed kind shows

Mockups: [ask-command.html](design/ios/ask-command.html),
[ask-file.html](design/ios/ask-file.html), [ask-budget.html](design/ios/ask-budget.html),
[ask-run-start.html](design/ios/ask-run-start.html), [ask-gate.html](design/ios/ask-gate.html).

**A permission** (`PermissionAsk`: `tool`, `target`, `reason`):

| Target | Head | In the box | Facts |
|---|---|---|---|
| `command` | developer wants to run a command | the command (`line`); `in` (`cwd`); `reason` | `as`: you, on your Mac · `asking`: the commands in it that aren't allowed yet, when the line holds others too · `gives`: each command that would be given a secret, and the secret's name (`given`) · `covers`: this one call |
| `file` | developer wants to write a file (`op`) | the path; for a write, the change: each line of `write.diff` with its number and `+` or `−`, a gap as "⋯ 14 unchanged lines"; `reason` | `in`: the project · `write`: "a new file of 12 lines", "adds 3 lines, takes away 1" (`write`) · `covers` |
| `card` | developer wants to create a card; "…, which starts work" with `ready` | its title, description and labels; `reason` | `in`: Backlog (or Ready) of the shop board · `for`: the bot it's for, with `ready` · `as`: the bot |
| `comment` | developer wants to comment on card #62 | the comment (`text`); `reason` | `as`: the bot |
| `move`, `edit` | the Mac's sentence for it | what it changes; `reason` | the Mac's facts for it |
| `tool` | developer wants to call the MCP tool `send` | the arguments, whole (`arguments`); `reason` | `on`: gmail, as you connected it · `covers` |

A long description of a card, and a long comment, come from forged as their start with a line
on how long the whole is (`rpc/approvals.rs`), on the Mac as on a phone. The app shows them as sent.
Such an ask has no `shown` and is answered on the Mac ([§6.3](#63-a-signed-ask)).

**A budget** (`BudgetAsk`): the head "developer reached its tool-call budget (150 calls) · run
#148" (`reached`, the ask's `run`), as on the Mac; no box.

**A run's start** (`RunStartAsk`): the head "developer asks reviewer for work in csv-export"
(`by`, `bot`, `channel`). In the box, what it asks (`text`). Facts, as on the Mac:

- `starts`: "reviewer on sonnet in csv-export, for web" (`bot`, `model` when one is sent, `channel`,
  `project` when it's known).
- `in`: "your checkout of shop" (`folder`); "the folder shop" when that isn't linked on the Mac; "no
  folder: web has none" without one. It isn't there while the project isn't known.
- `reads it`: "as developer's words, not yours".

Under the head stand its warnings: when `tainted`, "developer had read content from outside: reviewer would
count as having read it too"; without a `project`, "Pixelbots can't read which project this is for."; with a
folder that isn't linked, "It can't start: the folder shop isn't linked on your Mac."

**A gate** (`GateAsk`): the head is the Mac's whole line, ``workflow `feature` #3 waits for your
OK at `approve-mock`, its branch at 1a2b3c4`` (`workflow`, `run`, `step`, the first seven characters of
`commit`), and the card stands under it, so `asked` is its only fact; under the answers the Mac's line
"Stopped there, it waits for you, and resuming it asks again."

### 6.5 A mention

Mockup: [ask-mention.html](design/ios/ask-mention.html).

A bot wrote `@you` (`MentionAsk`: `bot`, `channel`, `text`, `tainted`). The message as it stands
in its chat, and under it Pixelbots’ line "lead mentioned you in csv-export". Two answers, in the Mac's
words: **Seen** and **Dismiss it** (`approval.resolve { id, answer, request_id }` with `once` or
`deny`, unsigned). Either clears it and does nothing else. Under them the row **Open csv-export** opens
the chat where the message stands (`written`, `channel`).

### 6.6 An ask answered on the Mac

Mockup: [ask-on-mac.html](design/ios/ask-on-mac.html).

A `trust`, a `proposal`, a `skill_change`, an `mcp_tools`, a `brief`, a `term` or a `decision`.
The app shows it as fully as the signed kinds: the head in the Mac's words
(`bots/developer/bot.toml changed outside Pixelbots`; "developer proposes a rule for the team"), what
it would change (a `diff` as in a file's write, with "12 more changed lines aren't shown here"
when `more` is over 0), and the Mac's line on why it matters. In place of answers:

> **Answer this on your Mac**
> What your bots may do is never decided from a phone.

**A finished card** (`done`; card #329, [the simpler apps](design/simple/README.md)) now takes a
signed `once` after Face ID, as the other signed kinds do. `PhoneAnswers` uses the ask's `shown`,
not a locally made hash, and the same switch, key, stale-ask, retry and request-id rules. It
never sends `deny` or words with this resolve: what's missing goes through the existing card
chat (`channel.post`), which answers not-done and has the bot work on. No bot to work on means
there is nobody to receive that follow-up.

Before a yes the phone must show what the Mac shows: what the bot said, `tainted` if a run read
outside content, changed files, what starts, `missed` (including repeated work that didn't come
in), and `branch.comes_in` (checks, where the work goes, your files and anything in the way).
The hash binds all of it. A branch not brought in by pull request and without `comes_in` gets
no `shown`, so no phone yes is possible. A card without a branch may still take a signed yes:
it brings in no files but can start work. A gone branch or unlinked folder still cannot take a
yes. Before/after come from the result-picture preview, not from a file read. This backend card
adds no ask screens; the picked simpler design governs those and preserves these warnings.

### 6.7 An ask the app doesn't know

- **A kind it doesn't know:** the head "Something new waits for you", and "Answer this on your
  Mac" with the line "This version of the app can't show it. Updating the app may."
  ([ask-unknown.html](design/ios/ask-unknown.html)).
- **A project a bot proposes** (`plan`) and **a change to one** (`project_change`): shown whole, with
  each card, its bot and what starts, and each bot a plan makes with what it may do and is told.
  A phone has no answer to them: "Answer this on your Mac". The same goes for **a bot a bot
  proposes** (`new_bot`), **new instructions for one** (`bot_change`) and **whether a new factory's lead
  may read your code** (`read_code`), which names the folder.
- **A target it doesn't know,** or **a field it doesn't know inside an ask of a kind it knows:**
  what it does know is shown, and the answers give way to the last row of
  [§6.3](#63-a-signed-ask). The app never signs for what it can't show: the wire types of an ask
  are read strictly, and a field without a place on the screen is a field it doesn't know.

### 6.8 Answering

1. A tap on an answer turns both off and marks the tapped one as going.
2. For a signed ask the app takes `shown` from the ask as it's on screen, gets the bytes from
   `answerMessage` (R§4.3, R§6.2) with a new `request_id`, and signs them with the answer key
   ([§9.1](#91-keys)). That's the moment iOS asks for Face ID; its dialog says "Confirm your
   answer", in the app's words and nobody else's.
3. It sends `approval.resolve { id, answer, request_id, signed: { shown, signature } }`, or the
   unsigned request of [§6.2](#62-a-question) or [§6.5](#65-a-mention).
4. On the result a sheet goes back to where it was opened from. The ask is gone from Waiting, whose other
   answers are off for 2 seconds, and its notice in a chat is Pixelbots’ line.

A mention and a question need no signature, so a phone without the key answers them too. The made-up
factory takes every answer, signed by a key in memory. "Not yet" works everywhere: it only opens the card
to write on.

**While you answer in words** the dock is out of the way, and the answers of every other ask are off.

| What comes instead | The app |
|---|---|
| Face ID is cancelled or fails | sends nothing; the answers are on again |
| iOS doesn't let the key sign for another reason, such as too many wrong faces | sends nothing: "Your answer wasn't signed, so nothing was sent. Try again, or answer on your Mac." |
| `CONFLICT`, "approval 812 is already approved" | reads the ask again and shows how it stands ([§6.1](#61-what-every-ask-keeps)) |
| `CONFLICT`, "the ask changed since it was shown; look again" | reads it again and shows it as changed ([§6.1](#61-what-every-ask-keeps)) |
| `FORBIDDEN`, "this Mac takes that answer on the Mac only" | takes the switch as off ([§6.3](#63-a-signed-ask)) |
| `FORBIDDEN`, "the answer's signature doesn't match" | "Your Mac didn't accept this phone's answer. Answer on your Mac, or pair this phone again." |
| Any other refusal | forged's words, under the answers ([ask-command-refused.html](design/ios/ask-command-refused.html)) |
| No result: the connection dropped | [§10.3](#103-what-you-answer) |

---

## 7. The design and the mockups

How the app looks is `ios-designer`'s: [apps/ios/PRODUCT.md](../apps/ios/PRODUCT.md) says who the
app is for, and [apps/ios/DESIGN.md](../apps/ios/DESIGN.md) has the colors in light and dark, the
type with Dynamic Type, spacing, components, motion, haptics, icons, the bots' faces, the app's icon,
and what's Apple's own and what's drawn. This file doesn't repeat them.

**What the look must keep,** because what the app does depends on it:

- A state is a mark and a word ([§4.9](#49-states)); color only adds to them.
- The accent means "yours": what waits for you and what you're about to send. An answer of an ask
  never has it ([§6.1](#61-what-every-ask-keeps)).
- Whose words they are is seen at a glance ([§4.8](#48-whose-words-they-are)): a bot's words in a
  message or in an ask's box, Pixelbots’ outside.
- **One size is drawn, built and tested: the latest iPhone at the normal text size** (Onur, 26 and 30
  December 2026). Today that's the iPhone 18 Pro, 402 points wide. Nothing is tuned, drawn or tested
  for older phones, other widths or larger text. What adapts by itself today stays, and a fault seen
  only there holds nothing up. Onur's own iPhone 15 Pro is 9 points narrower: what looks wrong on it is
  mended when it's seen.
- Every screen works with VoiceOver (each row is one element that reads its name, its state's word
  and what a tap does; the first tab reads "Waiting, 4"; a command is read as it's written,
  marks included) and with Reduce Motion.
- Upright only. Nothing has a fixed width, so other iPhones get the same layout, unchecked.

**The mockups** are HTML pages over one stylesheet, one for each screen and state, showing the
same made-up factory. The folder's `render.sh` draws any of them with headless Chrome in
dark or light, 402 points wide. They're a browser's pictures: Apple's own parts (the top bar's buttons, sheets, menus, the keyboard, the lock screen) and
the SF Symbols are imitated in them.

| Screen | Mockups | Section |
|---|---|---|
| First run | [welcome](design/ios/welcome.html), [welcome-failed](design/ios/welcome-failed.html), [pair-scan](design/ios/pair-scan.html), [pair-camera-off](design/ios/pair-camera-off.html), [pair-camera-missing](design/ios/pair-camera-missing.html), [pair-paste](design/ios/pair-paste.html), [pair-confirm](design/ios/pair-confirm.html), [pair-wrong-mac](design/ios/pair-wrong-mac.html), [notifications-ask](design/ios/notifications-ask.html) | [§5.1](#51-first-run), [§11.1](#111-asking) |
| Waiting | [waiting](design/ios/waiting.html), [waiting-end](design/ios/waiting-end.html), [waiting-long](design/ios/waiting-long.html), [waiting-mac-only](design/ios/waiting-mac-only.html), [waiting-writing](design/ios/waiting-writing.html), [waiting-mac-away](design/ios/waiting-mac-away.html), [waiting-loading](design/ios/waiting-loading.html), [waiting-failed](design/ios/waiting-failed.html), [waiting-empty](design/ios/waiting-empty.html) | [§5.6](#56-what-waits), [§6](#6-asks) |
| Projects | [projects](design/ios/projects.html), [projects-new](design/ios/projects-new.html), [projects-quiet](design/ios/projects-quiet.html), [projects-writing](design/ios/projects-writing.html), [projects-mac-away](design/ios/projects-mac-away.html), [projects-loading](design/ios/projects-loading.html), [projects-failed](design/ios/projects-failed.html) | [§5.2](#52-projects), [§4](#4-rules-every-screen-follows) |
| A project | [project](design/ios/project.html), [project-long](design/ios/project-long.html), [project-end](design/ios/project-end.html), [project-empty](design/ios/project-empty.html), [project-loading](design/ios/project-loading.html), [project-failed](design/ios/project-failed.html), [project-mac-away](design/ios/project-mac-away.html), [project-sent](design/ios/project-sent.html), [project-about](design/ios/project-about.html) | [§5.7](#57-a-project), [§5.4](#54-the-message-field) |
| A project's chat, the message field | [project-chat](design/ios/project-chat.html), [project-lines](design/ios/project-lines.html), [project-chat-empty](design/ios/project-chat-empty.html), [project-mention](design/ios/project-mention.html), [project-writing](design/ios/project-writing.html), [project-pictures](design/ios/project-pictures.html) | [§5.3](#53-a-chat), [§5.4](#54-the-message-field) |
| The factory's chat | [factory-chat](design/ios/factory-chat.html), [factory-chat-empty](design/ios/factory-chat-empty.html), [factory-chat-loading](design/ios/factory-chat-loading.html), [factory-chat-failed](design/ios/factory-chat-failed.html), [chat](design/ios/chat.html) | [§5.3](#53-a-chat) |
| What any chat may hold | [chat-held](design/ios/chat-held.html), [chat-ask](design/ios/chat-ask.html), [chat-long](design/ios/chat-long.html), [chat-failed](design/ios/chat-failed.html) | [§5.3](#53-a-chat), [§10.2](#102-what-you-send) |
| A picture | [picture](design/ios/picture.html), [picture-outside](design/ios/picture-outside.html) | [§5.5](#55-a-picture) |
| A question | [ask-question](design/ios/ask-question.html), [ask-question-words](design/ios/ask-question-words.html) | [§6.2](#62-a-question) |
| A signed ask | [ask-command](design/ios/ask-command.html), [ask-command-light](design/ios/ask-command-light.html), [ask-command-long](design/ios/ask-command-long.html), [ask-command-away](design/ios/ask-command-away.html), [ask-command-mac-only](design/ios/ask-command-mac-only.html), [ask-command-refused](design/ios/ask-command-refused.html), [ask-answered](design/ios/ask-answered.html), [ask-file](design/ios/ask-file.html), [ask-file-more](design/ios/ask-file-more.html), [ask-card](design/ios/ask-card.html), [ask-tool](design/ios/ask-tool.html), [ask-budget](design/ios/ask-budget.html), [ask-run-start](design/ios/ask-run-start.html), [ask-gate](design/ios/ask-gate.html) | [§6.3](#63-a-signed-ask), [§6.4](#64-what-each-signed-kind-shows), [§6.8](#68-answering) |
| The other asks | [ask-mention](design/ios/ask-mention.html), [ask-done](design/ios/ask-done.html), [ask-on-mac](design/ios/ask-on-mac.html), [ask-unknown](design/ios/ask-unknown.html) | [§6.5](#65-a-mention), [§6.6](#66-an-ask-answered-on-the-mac), [§6.7](#67-an-ask-the-app-doesnt-know) |
| A card | [card](design/ios/card.html), [card-asks](design/ios/card-asks.html), [card-waiting](design/ios/card-waiting.html), [card-text-yours](design/ios/card-text-yours.html), [card-text-outside](design/ios/card-text-outside.html), [card-text-someone](design/ios/card-text-someone.html), [card-text-long](design/ios/card-text-long.html), [card-finished](design/ios/card-finished.html), [card-not-done](design/ios/card-not-done.html), [card-failed](design/ios/card-failed.html), [card-mac-away](design/ios/card-mac-away.html), [card-loading](design/ios/card-loading.html), [card-gone](design/ios/card-gone.html) | [§5.8](#58-a-card) |
| Bots, a bot | [bots](design/ios/bots.html), [bots-new](design/ios/bots-new.html), [bots-states](design/ios/bots-states.html), [bots-mac-away](design/ios/bots-mac-away.html), [bots-loading](design/ios/bots-loading.html), [bots-failed](design/ios/bots-failed.html), [bot](design/ios/bot.html), [bot-end](design/ios/bot-end.html), [bot-empty](design/ios/bot-empty.html), [bot-writing](design/ios/bot-writing.html), [bot-sent](design/ios/bot-sent.html) | [§5.10](#510-the-bots-and-a-bot) |
| The menu, Activity, Used | [factories](design/ios/factories.html), [activity](design/ios/activity.html), [activity-end](design/ios/activity-end.html), [activity-empty](design/ios/activity-empty.html), [used](design/ios/used.html), [used-near](design/ios/used-near.html), [used-reached](design/ios/used-reached.html), [used-unread](design/ios/used-unread.html), [used-old](design/ios/used-old.html), [used-loading](design/ios/used-loading.html), [used-mac-away](design/ios/used-mac-away.html) | [§5.14](#514-several-factories), [§5.9](#59-results-activity-and-used) |
| Routines, runs | [routines](design/ios/routines.html), [routine](design/ios/routine.html), [runs](design/ios/runs.html), [run](design/ios/run.html), [run-failed](design/ios/run-failed.html) | [§5.11](#511-routines), [§5.12](#512-runs) |
| Settings | [settings](design/ios/settings.html), [settings-forget](design/ios/settings-forget.html) | [§5.13](#513-settings) |
| The app lock, not let in, another Mac, an update | [locked](design/ios/locked.html), [not-let-in](design/ios/not-let-in.html), [not-your-mac](design/ios/not-your-mac.html), [update](design/ios/update.html) | [§5.15](#515-the-app-lock), [§5.16](#516-not-let-in), [§10.1](#101-the-connections-life), [§4.7](#47-something-new) |
| Notifications | [lock-screen](design/ios/lock-screen.html) | [§11](#11-notifications) |

Where a mockup's words and this file's differ, this file holds.

**Not drawn,** and described by a component of [DESIGN.md](../apps/ios/DESIGN.md) instead: the
reach line for too much sent, a comment, a move or an edit a bot wants to make (an ask like
[ask-card](design/ios/ask-card.html)), and the asks of [§6.6](#66-an-ask-answered-on-the-mac)
other than a file's trust.

---

## 8. How it's built

### 8.1 iOS and phones

- **SwiftUI, in Swift 6's language mode,** built with Xcode 27.3. UIKit only where SwiftUI has no
  part: the code scanner and the camera.
- **iOS 27.0 is the oldest it runs on.** It's what Onur's iPhone 15 Pro has, and Apple's list for
  iOS 27 (read 2026-12-24) names the same oldest phones as iOS 26 did, the iPhone 11 and the
  iPhone SE of the second generation, so no phone is left out, only a system that wasn't updated.
  It's also the only version the app is ever run on (that phone, and the iOS 27.3 simulator), and
  the compiler refuses an API newer than the target, so 27.0 is checked by building. Going lower
  later means an older simulator in the checks and a look at every API used.
- **iPhone only, upright only.** No iPad, no Mac build of the app.
- **English,** with every word in a string catalog (`Localizable.xcstrings`).

### 8.2 The folder

```text
apps/ios/
  DESIGN.md             how it looks (the designer's)
  project.yml           the Xcode project, as text (§8.11)
  Config/               Pixelbots.xcconfig; Local.xcconfig for your team and bundle id, not committed
  App/                  PixelbotsApp.swift (the entry), Assets.xcassets, Localizable.xcstrings,
                        Pixelbots.entitlements, PrivacyInfo.xcprivacy
  Packages/
    ForgeKit/           everything that needs no iPhone: pure Swift, built and tested on a Mac
    ForgePhone/         the Rust package for Swift, the connection through the relay, the keys
  phone/                the crate forge-phone-swift (R§4.3)
  UITests/              tests that drive the app in the simulator, on the made-up factory
  scripts/              build-phone.sh, test.sh, shots.sh
```

Two Swift packages and not one, so that `swift test` of ForgeKit needs neither Rust nor a built
framework: a package with a binary target that isn't there doesn't resolve, not even to build a
target that doesn't use it (tried, [§17](#17-what-couldnt-be-confirmed)).

### 8.3 Modules

| Package | Module | Holds | May use |
|---|---|---|---|
| ForgeKit | `ForgeWire` | the wire's types as `Codable` structs, the method names, the error codes | Foundation |
| | `ForgeText` | `marked`, the wrap of a command, the Markdown reader and code colors, and the words the app works out as the Mac does ([§8.8](#88-what-the-app-works-out-as-the-mac-does)) | `ForgeWire` |
| | `ForgeLink` | the `Link` protocol, JSON-RPC over lines, when to connect again, `request_id`s, and what the app asks of the phone: its keys (`MacKeeper`) and its owner (`OwnerCheck`) | `ForgeWire` |
| | `ForgeStore` | what the app knows, as observable stores, and how events change it ([§8.4](#84-state-and-how-events-change-it)); what's kept on disk, the outbox ([§10](#10-sending-and-coming-back)); the app lock | `ForgeLink`, `ForgeText` |
| | `ForgeDemo` | `DemoLink`: the made-up factory of the mockups behind the `Link` protocol, with bots that answer by script | `ForgeLink` |
| | `ForgeUI` | every screen and component, the tokens of DESIGN.md | `ForgeStore`, `ForgeText` |
| ForgePhone | `ForgePhoneFFI` | the binary framework built from `apps/ios/phone` | |
| | `ForgePhone` | UniFFI's generated Swift, `RelayConnector` (one connection over `URLSessionWebSocketTask` and `PhoneChannel`), `EnclaveSigner`, pairing | `ForgePhoneFFI`, `ForgeLink` |

The app target holds the entry and nothing else: it makes a `LastingLink`, or a `DemoLink` when
started with `-demo` (UI tests, App Review, a look without a Mac), and hands it to `ForgeUI`.

```swift
public protocol Link: Sendable {
    var states: AsyncStream<LinkState> { get }   // .connecting, .open(Hello), .closed(Why)
    var notes: AsyncStream<Note> { get }         // .event(EventRecord), .delta(RunDelta)
    var writesOnce: Bool { get }                 // by its request_id: LastingLink alone
    var answerMeans: AnswerMeans { get }         // which asks it answers, and with what key
    func call(_ method: Method, _ params: Data) async throws -> Data
    func connect()
    func close()
}
```

A call that didn't work says which it was: refused in forged's words, no answer in time, the connection
gone before the answer (`cut`: it may have been done), never sent (`notConnected`), or too long to send.
Only a write that may have been done is "not confirmed" ([§10.2](#102-what-you-send)). Lines go in the
order they were asked in, and a connection that doesn't take one is ended, unless the line was only too long.

A link carries the JSON and doesn't look into it. An extension over `call` takes params and gives a result
of `ForgeWire`'s types, and says so when the app can't read one.

`Why` is one of: `macAway`, `relayAway`, `offline`, `tooMany`, `notLetIn`, `wrongMac`,
`update(app | mac, words)`, `left` (the app closed it), `unknown` (not known yet, and it's tried
again).

`LastingLink` is the `Link` that comes back by itself, by the table of
[§10.1](#101-the-connections-life). It makes one connection at a time through a `Connector`, whose
`Ending` says what the table needs, such as whether the relay was reached. A `connect()` while a
`close()` is still ending makes a new connection once the old one has ended.

### 8.4 State, and how events change it

- **Stores** are `@Observable` classes on the main actor: `Session` (the pairing, the link's
  state, the hello, and the limits of your subscriptions, which are the whole Mac's), one `FactoryStore` for each factory (bots, projects, runs, asks, boards,
  routines, usage, and a `ChatStore` for each chat opened), a `FactoryWork` beside each factory
  for its factory-wide pause, and the `Outbox`. Views read stores
  and call their methods; no view calls the link.
- **A screen says what it needs** when it appears (`store.need(.board(project))`), and the store
  fetches it unless it's fresh, at most one request of a kind at a time, with one more after it
  if something changed meanwhile.
- **An event says what changed; the store asks for that again.** It never builds state from an
  event's `data`, which is forged's log format and not a contract (`events.rs`):

  | Event's kind starts with | The store asks again for |
  |---|---|
  | `message.` | the newest page of that chat (`channel.history`), if it's open; else it marks the chat as having something new. `project.list`, if it's a quiet project's: it's one no more |
  | `run.` | `bot.list` and `run.list`; `run.get` if that run is on screen or its chat is ([§5.3](#53-a-chat)); `board.show` and `card.show` of what's on screen, which may stand otherwise. Any other board or card is asked for again once it's shown |
  | `approval.` | `approval.list` and `project.list`, whose `waits` it changes; `board.show` and `card.show` as for `run.`: "didn't come in" ends with such an event alone |
  | `card.` | `board.show` of that card's project; `project.list`, whose `open` it changes; `run.list`, whose `card_title` it may change; `card.show` if that card is on screen |
  | `project.` | `project.list` and `board.list`. A phone is sent `project.made`, `project.changed` and `project.deleted` (R§5.6) |
  | `routine.` | `routine.list` |
  | `artifact.` | nothing yet |
  | `factory.loaded` | `factory.list`, and everything for that factory |
  | `factory.paused`, `factory.resumed` | `factory.work_state` for that factory |
  | any other | nothing |

- **`run.delta`** grows a draft keyed by `run_id` and `reply`. As §14.2 has it: the draft ends when
  its message arrives, later pieces for that reply are dropped, and a run's drafts are forgotten
  when the run stops running.
- **On every connection:** the hello; `factory.list`; for each loaded factory
  `session.subscribe { factory, since_seq, deltas }`, `factory.work_state` and `approval.list`;
  then, for the shown factory, `bot.list`, `project.list`, `run.list` and what the screen in front needs.
  `deltas` is true for the shown factory only, and choosing another factory subscribes again.
- **`since_seq`** is the last `seq` the phone saw of that factory, when it last connected less
  than 7 days ago; else it's left out. The replayed events only mark what's new: the lists were
  just loaded fresh.

`FactoryWork` confirms the pause state before enabling a change. Pause and resume carry a fresh
`request_id` and the factory id, never queue or retry, and never change the displayed state before
the Mac answers. A lost or refused write is reconciled by a read, not a repeated write. Disconnects
invalidate pending replies and disable changes until the state is read on reconnection. A Mac
that doesn't know `factory.work_state` supplies no switch. This controller is shared with the Mac
app.

### 8.5 The Rust package

`forge-phone` (R§4.3) is the TLS end, the pairing code, the digits and the bytes of an answer.
The app uses its Swift API as the relay's spec gives it. It adds one thing in Rust: the binary
`uniffi-bindgen-swift` in `apps/ios/phone/src/bin/`, whose `main` is
`uniffi::uniffi_bindgen_swift()`, as UniFFI's page has it. The binary needs UniFFI's `cli`, which the
app doesn't: a feature `bindgen = ["uniffi/cli"]`, which the binary requires, keeps it out of the
library.

**`apps/ios/scripts/build-phone.sh`** makes the framework and the Swift file, neither committed:

```sh
cd apps/ios/phone
export IPHONEOS_DEPLOYMENT_TARGET=27.0 MACOSX_DEPLOYMENT_TARGET=27.0
for t in aarch64-apple-ios aarch64-apple-ios-sim aarch64-apple-darwin; do
  cargo build --release --locked --target $t
done
lib=target/aarch64-apple-darwin/release/libforge_phone_swift.a
bindgen="cargo run --locked --features bindgen --bin uniffi-bindgen-swift --"
$bindgen $lib ../build/phone/swift --swift-sources
$bindgen $lib ../build/phone/headers --headers --modulemap \
  --module-name forge_phone_swiftFFI --modulemap-filename module.modulemap
rm -rf ../Packages/ForgePhone/ForgePhoneFFI.xcframework
headers=../build/phone/headers
xcodebuild -create-xcframework \
  -library target/aarch64-apple-ios/release/libforge_phone_swift.a      -headers $headers \
  -library target/aarch64-apple-ios-sim/release/libforge_phone_swift.a  -headers $headers \
  -library target/aarch64-apple-darwin/release/libforge_phone_swift.a   -headers $headers \
  -output ../Packages/ForgePhone/ForgePhoneFFI.xcframework
mkdir -p ../Packages/ForgePhone/Sources/ForgePhone/Generated
cp ../build/phone/swift/*.swift ../Packages/ForgePhone/Sources/ForgePhone/Generated/
```

The Mac's slice is there so the package's tests run on a Mac. There's no slice for an Intel
Mac's simulator. The two iOS targets are added once with `rustup target add`
([§15](#15-lines-for-other-files)). `build-phone.sh mac` builds the Mac's slice alone, which is
enough for the package's tests. Two of the flags are easy to lose:

- **`--module-name`** is the crate's name with `FFI`: the generated Swift imports that module, and
  without the flag the module map names it after the crate alone and nothing of it is found.
- **The deployment targets.** Without them AWS-LC's C files are built for the SDK's version, 27.3,
  and the linker warns once for each.

**`EnclaveSigner`** is the `PhoneSigner` of R§4.3 over a Secure Enclave key: `publicKey()` gives
the key's SubjectPublicKeyInfo in DER (the 26 bytes of P-256's header before the 65 bytes
`SecKeyCopyExternalRepresentation` gives), and `sign` is `SecKeyCreateSignature` with
`.ecdsaSignatureMessageX962SHA256`. A phone without a Secure Enclave doesn't pair. The simulator has
one too, so a signer with keys in software exists only in the packages' tests on a Mac. But the
simulator makes no key that asks for a face, so pairing is tried there without Face ID enrolled:
with it, the pairing stops, as on any phone whose answer key can't be made ([§9.1](#91-keys)). The
app doesn't ask whether it runs in a simulator.
`Pairings` decides what's kept and deleted when ([§9.1](#91-keys), [§9.4](#94-when-its-deleted)), over
a `Vault`: `EnclaveVault` on iOS, and one in memory in the tests on a Mac.

**`RelayConnector`** runs the loop of R§4.3 over one `URLSessionWebSocketTask`: each binary message
goes to `received`, lines are taken with `nextLine` until there's none, and every `toSend` is sent
as one binary message. Lines are JSON-RPC; requests are matched to answers by `id`.

### 8.6 Markdown

Messages, cards' texts, a project's instructions and a bot's description are read by the app's own line reader, a port of
the Mac's (`crates/forge-text/src/markup.rs` and `markup/`, ADR 28), and never by
`AttributedString(markdown:)` or another CommonMark reader: the same text must read the same on
the phone and on the Mac. So lines never join, four spaces of indent stay text, `---` makes no
heading, tags and `&amp;` show as written, and `__init__` is a name.

- The reader gives blocks (a paragraph, a heading, a list item, a quote, a code block with its
  language, a table, a rule), each a SwiftUI view. Code and tables stand in the quote they're in, and
  code under the words of its list item. A table wider than the screen scrolls sideways inside its block.
- **Yours is read as a bot's is,** in your bubble. What's sent and what Copy copies is what you wrote.
- **In a line or two** the marks go, but for `~~`: without it struck words would say the opposite.
  Tables, code blocks and where a link points are passed over. How a message begins, and what came of a
  run, is its first sentence, as on the Mac. A sentence goes on over a line's end, and one of a single
  word ("Yes.") stays with the one after it. On a bot's page the text goes on from that sentence for two
  lines, without a heading that stands over it.
- **A message that's all code, or a table,** has no first sentence. On a Chat row and on a bot's page it
  begins with the first line of that. Under Done lately the run's line says what it was for, as on the Mac.
- Code is colored by a port of `crates/forge-text/src/syntax.rs`, for the languages it knows.
- **A link** shows its address beside its text, as on the Mac, and an address that stands for itself is
  one too, 44 points high to tap on a line of its own. In a paragraph what's added to it never covers
  another line. A tap asks first, with the whole
  address: "Open https://example.org/docs/export?", **Open in Safari**, **Cancel**.
- **The app loads nothing a message names:** no picture from an address, no preview of a link. A
  picture is the word "picture", its words and its address, which asks first as a link does.
  Pictures come only through `image.get`.

### 8.7 Text that hides

`ForgeText.marked` is a port of `forge_core::text::marked` and `hides`: a control character shows
as its picture (`␛`, `␊`), U+007F as `␡`, and every other character that hides or turns text
(zero-width, bidirectional controls, tags) as `⟨U+202E⟩`; a variation selector after an emoji
stays. It's a port and not an export of the Rust, because `forge-phone` depends on no crate of
Pixelbots (R§4.3) and the first milestones run without Rust. Fixtures keep the two the same
([§8.9](#89-fixtures)).

### 8.8 What the app works out as the Mac does

forged sends shapes, and how a bot, a run and a card stands ([§4.9](#49-states)); the words are the
client's. The Mac and iPhone apps share `ForgeText` in ForgeKit, rather than porting a terminal
screen. The remaining Rust counterparts are checked against fixtures (§8.9):

| In `ForgeText` | Rust counterpart |
|---|---|
| `marked` | `forge_core::text` |
| The Markdown reader, a text's words in a line and its first sentence | `crates/forge-text/src/markup.rs`, `markup/` |
| Code colors | `crates/forge-text/src/syntax.rs` |
| What each step did | `crates/forge-text/src/steps.rs` (`words`) |

The apps share their other words directly: `Steps.swift` folds a reply, `AskPage.swift` and
`AskPermission.swift` describe asks, `Answering.swift` names answers, `Standing.swift` describes
states, `Overview.swift` groups activity, `UsedPage.swift` describes usage, and `Times.swift`
formats times. These live in `apps/ios/Packages/ForgeKit/Sources/ForgeText/`; they no longer
have terminal-screen counterparts. Each app turns those shared words into its own layout.

### 8.9 Fixtures

Three sets, each written by Rust tests and read by Swift tests, so the two can't drift unseen:

| Set | Where | Written by | The Swift test |
|---|---|---|---|
| The wire | `crates/forge-proto/tests/phone/v1/` (R§5.3) | `forge-proto`'s tests | decodes every file into `ForgeWire`'s types and encodes every params file to the same JSON value; fails on a file it has no type for |
| The package | `crates/forge-phone/tests/vectors.json` (R§11) | `forge-phone`'s tests | pairing codes, digits and answer bytes come out the same |
| The words | `crates/forge-core/tests/phone/marked.json`; `crates/forge/tests/phone/` with `markup.json`, `markup-review.json`, `first-sentences.json`, `recipients.json`, `steps.json`, `syntax.json` | tests of the corresponding Rust functions (`forge-text` owns the step and syntax producers): they compare output with the unchanged files, and write them anew when `FORGE_WRITE_FIXTURES=1` | gives each input to its port and compares the output |

The fixtures decide the wire's shape, not this file: where a field's name here differs from a
fixture, the fixture is right. `ForgeWire`'s types are written by hand. They're lenient: an unknown field is skipped, and an
enum has a case `other(String)` for a word it doesn't know. An ask alone is read strictly
([§6.7](#67-an-ask-the-app-doesnt-know)): a test lists every field of every ask in the fixtures
and fails unless the ask's screen shows it.

### 8.10 Packages from outside

**None in Swift.** Apple's frameworks do the rest: SwiftUI, Observation, Foundation, Security,
LocalAuthentication, CryptoKit (software keys in the simulator and in tests), VisionKit (the code
scanner), PhotosUI, ImageIO, Network (`NWPathMonitor`), UserNotifications, UIKit (the camera).

**In Rust,** only what `apps/ios/phone` brings (rustls, aws-lc-rs, UniFFI), which is the relay's
spec's to justify (R§4.2, R§4.3, R§16 question 5).

**One tool:** XcodeGen, from Homebrew, to make the Xcode project. It's no part of the app.

### 8.11 The project file

`apps/ios/project.yml` is the whole description of the Xcode project: one app target producing `Pixelbots.app`, one
UI test target, the two local packages, the build settings, the Info.plist's keys. `xcodegen
generate` writes `Pixelbots.xcodeproj`, which is ignored by git. A bot edits and reviews `project.yml`
as it does any text, and nobody merges an `.xcodeproj`.

- Deployment target 27.0; device family iPhone; upright only; Swift 6.
- The bundle id and the team come from `Config/Local.xcconfig` (`FORGE_BUNDLE_ID`,
  `DEVELOPMENT_TEAM`), which isn't committed; `Config/Pixelbots.xcconfig` has a placeholder that
  builds for the simulator without signing.
- Info.plist: `NSCameraUsageDescription` ([§5.1](#51-first-run)); `NSFaceIDUsageDescription`,
  "Pixelbots asks for Face ID before it sends your answer to a bot, and to open the app.";
  `ForgePushEnvironment`, `sandbox` in Debug and `production` in Release (R§9.4).
- Entitlements: `aps-environment`, from the milestone that brings notifications.
- `PrivacyInfo.xcprivacy`: no tracking, no data collected; the reasons for the APIs Apple asks
  about (`UserDefaults`, file timestamps).

---

## 9. What's kept on the phone

### 9.1 Keys

A phone holds one pairing: one Mac. Pairing with another asks to forget the first. The pairing is
one Keychain item with the same account for every Mac, so a new one replaces it in one step, also
one the app can't read.

| What | Where | How |
|---|---|---|
| The connection key (R§4.1) | the Secure Enclave | P-256, `kSecAttrTokenIDSecureEnclave`, `kSecAttrAccessibleWhenUnlockedThisDeviceOnly`, no Face ID. Tag `forge.phone.<place>.connection` |
| The answer key (R§4.1) | the Secure Enclave | the same, with `.privateKeyUsage` and `.biometryCurrentSet`: every signature asks for Face ID or Touch ID, and the key is gone once a face or finger is added or removed. Tag `forge.phone.<place>.answer` |
| The pairing: the relay's address, the place id, this phone's door, the hash of the Mac's key, the Mac's name, this phone's number and name on the Mac, the day of pairing, which connection key is its own and which answer key, if there is one, and what stood for the faces that one was made for | the Keychain, one item | a generic password, service `forge`, account `pairing`, `kSecAttrAccessibleWhenUnlockedThisDeviceOnly`, not synchronized |
| Small settings: the shown factory, the lock switch, whether notifications were asked for | `UserDefaults` | nothing of your factory's content |

No key can be exported, none is in a backup or in iCloud Keychain, and nothing in the Keychain is
looser than "while unlocked, this device only".

- **Which key is whose.** Pairing again with the same Mac makes keys with the same tags beside the old
  ones, which stay until the new pairing succeeds. So the pairing names its keys by the label the
  Keychain gives each (`kSecAttrApplicationLabel`), and a try that fails deletes its own two alone.
  A pairing is only written while each key it names is still there.
- **An answer key that can't be made** stops the pairing, unless the reason is that no Face ID or
  Touch ID is set up. Only then is the phone paired without one. Face ID turned off for Pixelbots in iOS's
  Settings isn't that reason: `.biometryNotAvailable` counts as "none" only where the context's
  `biometryType` is `.none`, and stops the pairing otherwise.
- **A pairing the app can't read,** or a phone that's locked, isn't a phone without a pairing: the app
  says so and deletes nothing.
  - iOS doesn't open the Keychain ([keys-closed.html](design/ios/keys-closed.html)): "**Pixelbots can't open
    its keys** · iOS didn't let it read them on this phone. Try again, and restart the phone if that
    doesn't help.", with **Try again**. The app also tries by itself when it comes back to the front.
  - It can't read the pairing, or its key is gone
    ([pairing-unreadable.html](design/ios/pairing-unreadable.html)): "**Pixelbots can't read this phone's
    pairing** · A newer version of the app may have written it. Update the app, or pair again. Nothing
    was deleted.", with **Pair again**.

### 9.2 Your factory's content

So that a screen draws at once and the reach line has something under it, the app keeps, for
each factory:

- the lists as they last came: bots, projects, runs, asks, boards, routines, usage;
- the newest 200 messages of each chat opened in the last 30 days;
- the last `seq` seen, and for each chat the last `seq` you had on screen;
- what you wrote and didn't send, and the outbox with its pictures
  ([§10.2](#102-what-you-send));
- small pictures, up to 200 MB, the least lately seen going first, and the last 20 whole ones.

It's a copy to show while the Mac is away, never the truth: everything is loaded again on each
connection. It's kept as JSON files and picture files under
`Application Support/Forge/<pairing>/<factory>/`; whole pictures are in `Caches`. The pairing's folder is
named by its connection key, not by the Mac's place: paired again, the same Mac knows the phone by another
number, and would do what waited from before a second time.

### 9.3 How it's protected

- **Files** are written with `FileProtectionType.complete`: iOS keeps them encrypted with a key
  that's gone while the phone is locked. The app only runs in front, so it never needs them then.
- **No backup holds them:** the folder is marked `isExcludedFromBackup`, and the app uses no
  iCloud.
- **The app switcher shows a cover:** whenever the scene isn't active, the app's mark on the
  canvas color stands in place of its screens, so iOS's snapshot holds nothing of your factory.
  Only while Face ID asks about an answer, which makes the scene inactive too, does the ask stay in sight:
  you see what you say yes to. The cover comes as soon as you leave the app.
- **The app lock** ([§5.15](#515-the-app-lock)).
- **Logs carry no content:** `os.Logger` with ids, kinds and counts; anything from a factory is
  marked private. No analytics, no crash reporter from outside, no request to anything but the
  relay.
- **The pasteboard** gets something only when you choose Copy.

### 9.4 When it's deleted

| When | What goes |
|---|---|
| **Forget this Mac** ([§5.13](#513-settings)) | everything of that Mac: both keys, the Keychain item, every kept file, the outbox. If it's connected, the app first sends `phone.push { token: null }` |
| The relay closes with 4403 ([§5.16](#516-not-let-in)), which is all a phone sees when it was removed on the Mac (R§4.6) | the copy of your factory's content that can be loaded again. Not the keys, the Keychain item, the outbox or what you wrote: the same close can come from a relay that lies, or from a Mac restored from an older backup |
| A new pairing succeeded | everything of the pairing before it, once the new one is written |
| A pairing that didn't come through ([§5.1](#51-first-run)) | the two keys just made. If iOS ended the app meanwhile, they go at the next start that finds a pairing, or with the next try |
| The app is started for the first time after it was installed | any pairing found in the Keychain, and every key: iOS keeps Keychain items when an app is deleted, and a new install starts clean. An empty file, `Application Support/Forge/installed`, in no backup, says that the app was started before. If not all can be deleted, or the app can't tell, it doesn't go on, and the next start tries again |
| iOS deletes the app | its files, by iOS |

The Mac lists the phone until you remove it there, in Settings or with `pixelbots phone remove <number>` (R§4.6); Forget says so.

Today's contract gives a phone no way to know from the Mac that it was removed: its key is
dropped there, so no handshake completes, and what's left is the relay's word. A removed phone
therefore keeps its keys, which open nothing any more, until its owner forgets the Mac. What
would change that is in [§16](#16-what-was-asked-of-adr-42-and-the-relays-spec).

---

## 10. Sending and coming back

Two rules hold throughout: **nothing is done twice**, as every write carries a `request_id` that
forged does once (R§5.5), and **nothing is lost without a word**, as every write that didn't get
its result stays on screen saying so.

### 10.1 The connection's life

The app is connected only while it's in front and unlocked. The one exception is a phone's first
connection after pairing: the Mac forgets a phone that isn't back within 30 seconds (R§4.5), so
leaving the app doesn't end that one yet. While the app is away it's closed once it has opened,
once it ends in one of the stops below, or after those 30 seconds, whichever comes first.

1. `URLSessionWebSocketTask` to `wss://<relay>/v1/phone` with the headers of R§3.3
   (`Forge-Place`, `Forge-Door`, `User-Agent: forge-ios/<version>`). `ws` only for `localhost`
   and `127.0.0.1`.
2. `PhoneChannel(mac:signer:)` with the hash of the Mac's key and the connection key; the TLS
   handshake, at most 10 seconds.
3. `session.hello { client, phone: 1 }`, at most 10 seconds. From its answer (R§5.3): `relay`, if
   it differs from the address in use, is kept and used from the next connection on (R§4.8);
   `number` and `signed_answers` are kept; `push` decides whether `phone.push` is sent
   ([§11](#11-notifications)).
4. The loading of [§8.4](#84-state-and-how-events-change-it), then the outbox
   ([§10.2](#102-what-you-send)).

**While it's open** the app sends `session.ping` every 20 seconds and ends the connection when
one isn't answered within 10 (R§3.4, R§5.7). At most 12 requests wait for an answer at a time
(forged reads no further past 16); the others queue. A read gets 15 seconds, a write 30,
`image.put` and `image.get` 120.

**When it ends:**

| How | The app |
|---|---|
| Close 4410 (`again`) | connects again at once. A second one in a row, before a connection has lasted 60 seconds, waits like a 4404 |
| Close 4404 (`no_mac`); a handshake or a ping not answered in 10 seconds | reach line "Your Mac isn't connected"; tries again after 1, 2, 4 … 30 seconds |
| The relay can't be reached; any other close or failure (4408, 4409, 1001, 1006, 1012) | the same waits; the reach line says the relay isn't answering once two tries in a row never reached it. An open connection that's lost says nothing yet: the next try tells what's gone. One the relay ends before it opened counts as the Mac's |
| No network (`NWPathMonitor`) | reach line "This phone is offline"; connects when a network is back, and anew when the network changes |
| Close 4429 (`too_many`) | reach line; tries again after 60 seconds |
| Close 4400 or 4413 | a bug: logs it, and goes on as after a failure |
| Close 4403 (`door`) | stops ([§5.16](#516-not-let-in)) |
| `PhoneError.wrongKey` | stops, with one screen: "**This isn't your Mac** · The Mac that answered isn't the one this phone was paired with, and nothing was sent to it. If you removed every phone on your Mac and paired one again, pair this phone again." **Try again**, **Pair again**, **Forget this Mac**, as in [§5.16](#516-not-let-in) |
| `VERSION_MISMATCH` | stops ([§4.7](#47-something-new)) |

The waits start over once a connection has lasted 60 seconds. Nothing a relay says changes what
the phone trusts (R§3.6).

### 10.2 What you send

A message gets its `request_id` and is written to the outbox on disk before
anything is sent. Its bubble is in the chat at once. Under the bubble stands how it's doing,
while that's anything but "sent". The automatic retry rules below apply to the lead's
conversation, not to retained project/card outboxes (§5.3), which never send themselves:

| State | Under the bubble | What happens |
|---|---|---|
| **Held:** written while not connected | Not sent yet | If its chat is on screen when the connection is back, it's sent. Otherwise it stays, with **Send** and **Delete**: a message starts a bot, and one that goes hours later, unseen, would surprise |
| **Going:** sent, no result yet | a quiet mark | The result makes it a message of the chat (`PostResult.message`); the runs it started are kept for [§11.2](#112-what-each-opens) |
| **Not confirmed:** the connection ended before its result | Not confirmed | Within 10 minutes of its first try it's sent again with the same `request_id` when the connection is back: forged does it once and gives the same result. Later it stays, with **Send again** (the same id) and **Delete** |
| **Refused** | forged's words | **Send again** (the same id) and **Delete**. A long press copies its text ([chat-failed.html](design/ios/chat-failed.html)) |
| `CONFLICT`, "Pixelbots stopped or failed while it did this; look whether it was done before you send it again" | those words | **Send again** makes a new `request_id`, as you've looked; **Delete** |

- **Pictures** go first, each `image.put` with its own `request_id`, two at a time; their ids are
  kept with the message. A put that's older than 24 hours when the message goes is made again,
  as forged drops a picture no message names within a day (R§8.1).
- **Messages of one chat go in the order you wrote them:** a later one waits for the earlier
  one's result.
- **An id is used for at most 6 days** from its first try; forged keeps results for 7 (R§5.5). An older
  item offers only Delete: "Not confirmed, and too old to send again. Look on your Mac whether it arrived."
  The phone's clock may have been set back, so a first try that far ahead counts as old too.
- **What's for a deleted project goes from the disk too** (ADR 71), with what's for its cards: when
  `project.deleted` comes, and when `project.list` or `board.list` was read and doesn't have it any
  more. A list that couldn't be read removes nothing. Kept, it would go to a new project of the same name.
- **What can't be written to disk isn't sent:** "This couldn't be saved here, so it wasn't sent.", with
  **Send again** and **Delete**.

### 10.3 What you answer

An answer, and Stop, are **never held** beyond the 2 minutes below: an "allow" that lands late lands
on something else than what you saw.

- While not connected, the answers and Stop are off.
- **No result:** if the connection is back within 2 minutes, the same request goes again, with
  the same `request_id` and, for a signed answer, the same signature. No second Face ID.
- **The Mac went while Face ID asked:** the answer is signed but was never sent. It counts as one
  without a result, and goes if the Mac is back within the same 2 minutes. It was signed over what you
  saw, so forged refuses it if the ask changed meanwhile.
- **After 2 minutes** the app drops it and reads the ask again. One that still waits shows "Your
  answer didn't reach your Mac. Answer again."; one that doesn't shows how it stands.
- forged's own checks (R§6.2) hold whatever the app does: an ask that changed or was answered
  meanwhile refuses the late answer.

### 10.4 Leaving and coming back

- **Leaving the foreground:** the app sends nothing new, waits for the results of the writes
  already sent, for at most 3 seconds (a background task), then closes the TLS connection
  (`close()`, `close_notify`) and the socket. With no write under way it closes at once. R§3.4
  has the same 3 seconds. Without them, a message sent just
  before the phone is pocketed would come back "Not confirmed" every time.
- **In the background the app does nothing:** no connection, no fetch, no upload. A picture that
  was going up continues when you're back.
- **Coming back:** the lock if it's due, then a new connection from the start (the TLS has no
  resumption), the loading, the outbox by the rules above.
- **iOS ended the app meanwhile:** the outbox and what you were writing are on disk and are there
  again.
- **The Mac is asleep:** the relay closes with 4404 and the reach line says so. The app goes on
  trying while it's in front. What you write is held; what waits for an answer waits. Whether
  forged keeps the Mac awake for an ask is the relay's spec's question (R§16, 2).

---

## 11. Notifications

What a notification holds and when forged sends one is R§9: two fixed sentences, "A bot needs
you" and "A bot answered you", under the app's name, with nothing of your factory in them.
Mockup: [lock-screen.html](design/ios/lock-screen.html).

### 11.1 Asking

The app asks once, at the first moment a notification would have helped: after your first
message or your first answer from the phone. Its own sheet comes first
([notifications-ask.html](design/ios/notifications-ask.html)): "Know when a bot needs you", "A
notification says only “A bot needs you” or “A bot answered you”. What your bots write never
passes through Apple.", **Turn on notifications**, **Not now**. Only the first brings iOS's own
question. "Not now" leaves the switch in Settings off, and the app doesn't ask again.

When iOS says yes, the app registers with Apple and sends the token it gets:
`phone.push { request_id, token, environment }` (R§9.4), with `environment` from the build
([§8.11](#811-the-project-file)). It sends it again whenever the hello's `push` is false and it
holds a token, and whenever iOS gives another.

### 11.2 What each opens

A notification carries its kind and nothing else, so the app works out where to go once it's
unlocked, connected and loaded:

| Kind | Opens |
|---|---|
| `needs` | the one ask this phone can answer, if exactly one waits across your factories: Waiting, in that factory, with that ask in view. With several, Waiting with the newest in view, in the factory whose newest such ask is the newest. If nothing waits any more (you answered on the Mac), the app opens where it was |
| `answered` | the chat of the run that a message from this phone started and that has ended since the app was last in front (the app keeps the runs its messages started, `PostResult.runs`). With several, the Projects tab, where the dots say which, or the Bots tab if one is the factory's chat |

### 11.3 The badge, the locked screen, and off

- **No badge.** The notification carries no number (R§9.1), and the phone can't count what waits
  while it isn't connected. The app sets its badge to 0 when it starts.
- **On a locked screen** there's only the fixed sentence, so there's nothing to hide and no
  setting for it. No notification has buttons: nothing is answered from outside the app.
- **While the app is in front** it shows no banner; forged sends none anyway (R§9.3).
- **Coming to the front** takes the app's notifications out of Notification Center.
- **The switch in Settings, off:** `phone.push { token: null }`.
- **Turned off in iOS's Settings:** the app sees it each time it comes to the front
  (`getNotificationSettings`), sends `phone.push { token: null }` if the Mac still holds a token,
  and the row in Settings reads "Off in iOS Settings", with a button that opens them.
- **Nothing runs in the background:** no silent notification, no background fetch, no extension.

---

## 12. Tests and dogfooding

### 12.1 What runs where

| Where | What | How |
|---|---|---|
| **A Mac, no simulator, no Rust** | `ForgeKit`: the wire's types against the fixtures; every port of [§8.8](#88-what-the-app-works-out-as-the-mac-does) against its fixtures; when to connect again and every row of [§10](#10-sending-and-coming-back), with a made-up transport and clock; the stores on `DemoLink` (an event leads to the right request, what's new, what waits); which asks offer answers, one test for each row of [§6.3](#63-a-signed-ask) and [§6.7](#67-an-ask-the-app-doesnt-know); the wrap of a command; a prepared picture holds no place or camera data and fits the limits; every method the sources name is on the phone's list (R§5.4); the contrast of DESIGN.md's colors as the code has them | `swift test --package-path apps/ios/Packages/ForgeKit` |
| **A Mac, with the Rust built** | `ForgePhone`: the vectors; a software signer through `PhoneChannel` | `apps/ios/scripts/build-phone.sh`, then `swift test --package-path apps/ios/Packages/ForgePhone` |
| **A Mac, a throwaway forged** | pairing, reading a chat, writing, and answering asks, signed ones too: `scripts/live.mjs` starts a forged with `FORGE_HOME`, `FORGE_NO_LAUNCHD` and the fake `claude` and the relay in workerd, in a folder of their own, and takes them down after the test | `cargo build --workspace --bins`, `pnpm install --frozen-lockfile` in `relay/`, then `apps/ios/scripts/test.sh live`. `test.sh hand` keeps the same Mac up for you to pair the app in the simulator with |
| **The simulator** | the app on the made-up factory (`-demo`): each screen of [§5](#5-the-screens) is reached; a message is written; a question is answered; a command's ask up to Face ID; light and dark. `scripts/shots.sh` saves a picture of each screen, to put beside its mockup | `apps/ios/scripts/test.sh ui` (`xcodebuild test`, iOS 27.3) |
| **The simulator** | the connection key and the Keychain as iOS has them, and that a pairing stops where the answer key can't be made, in an app with an id of its own ([ForgePhone/Keys](../apps/ios/Packages/ForgePhone/Keys/README.md)) | `apps/ios/scripts/build-phone.sh`, then `apps/ios/scripts/test.sh keys <simulator's id>`, once with Face ID enrolled and once without |
| **A real iPhone only** | the Secure Enclave's keys; that the answer key is made, and with the protection of [§9.1](#91-keys); Face ID on an answer, and the key gone after a face is added; that pairing stops with Face ID turned off for Pixelbots; what the Keychain says while the phone is locked; the camera on a real terminal; notifications; Wi-Fi to cellular; the lock and the cover; that a backup holds nothing; the files unreadable while locked; the relay for real | by hand, on Onur's phone, at the milestone that brings each |

Pictures drawn on a Mac (`ImageRenderer` in `ForgeUI`'s tests) are for looking, not compared:
macOS sets type in other sizes than iOS, so they show a layout's shape and not its truth. The
simulator's pictures are the truth.

### 12.2 What Pixelbots’ bots can do themselves

The app has two bots of its own in the factory (`forge/bots/`):

- **`ios-designer`** decides how a screen looks and works. It works from
  [apps/ios/PRODUCT.md](../apps/ios/PRODUCT.md), [apps/ios/DESIGN.md](../apps/ios/DESIGN.md), the
  mockups and this file, with two skills written for the app, `ios-design` (to design or change a
  screen) and `ios-design-review` (to check one that's built). It doesn't use `impeccable`, which
  is the terminal's designer's. It never edits a file: it hands `ios-developer` the mockup's HTML
  and the rules behind it, and checks what was built against the mockup.
- **`ios-developer`** builds the app in `apps/ios` from this file and the mockups, runs the tests
  of [§12.1](#121-what-runs-where), takes the simulator's pictures in dark and light,
  and ends its report by asking `ios-designer` to look. The relay,
  `crates/forge-phone` and forged's side are `developer`'s.

What a bot can do depends on how its run was started, as only an automated run's commands are
sandboxed (§8.6, `crates/forged/src/platform/sandbox.rs`):

| | A routine's or a card's run (sandboxed) | A run in your chat, in your checkout |
|---|---|---|
| Edit Swift, `project.yml`, fixtures | yes | yes |
| `swift test` of ForgeKit | yes, as `swift test --disable-sandbox --cache-path .build/cache --config-path .build/config --security-path .build/security`: SwiftPM's own sandbox can't start inside forged's, and its caches must be in the workspace | yes |
| Look at pictures of screens | the Mac-drawn ones | the simulator's, from `scripts/shots.sh` |
| Build the Rust and the framework | **Unconfirmed** | yes |
| `xcodebuild`, the simulator | no: `xcrun simctl` fails there ("CoreSimulatorService connection became invalid"); `xcodebuild build` **Unconfirmed** | yes, each command asked for as the bot's rules say |
| Install on a phone, Face ID, the camera, notifications | no | no: only Onur, with their Apple account |

The left column was found with a copy of forged's sandbox policy made by hand, not in a run of
forged; it's to be seen again in a real routine's run ([§17](#17-what-couldnt-be-confirmed)).

A bot shows what it built with `show_picture` (R§8.5): a simulator's picture in the chat, on the
Mac and, once the app runs, on the phone it's a picture of.

### 12.3 What `scripts/check.sh` gets

| Step | Runs | When something's missing |
|---|---|---|
| `ios package` | `swift test --package-path apps/ios/Packages/ForgeKit` | fails with "ios: Swift isn't installed; see docs/ios-setup.md" |
| `ios app` | `apps/ios/scripts/build-phone.sh`; `swift test` of ForgePhone; `xcodegen generate`; `xcodebuild build` of the app for the simulator, without signing | fails with the tool's name: Xcode, XcodeGen, or a Rust target |

The simulator's tests aren't in `check.sh`: they need a started simulator and minutes. They run
before a build goes to a phone. The relay's spec's `phone package` step builds the crate for the
Mac (R§11.4); building it for a device is `ios app`'s. How long the two steps take is
**Unconfirmed**.

---

## 13. App Store

**Now,** while only Onur uses it:

- **The app's id** ([§18](#18-questions)). It's also the gateway's `APNS_TOPIC` (R§13.4), and
  a later change makes a new app that pairs anew.
- **Without the Apple Developer Program** a build from Xcode runs on Onur's phone for 7 days and
  then must be installed again, and it can't have notifications. Everything but I11 and I12
  works so.
- **The reasons iOS shows** for the camera and Face ID ([§8.11](#811-the-project-file)), and the
  privacy manifest.

**Before others use it:**

- The Developer Program, and TestFlight for the first people.
- **A way in for App Review,** which has no Mac with Pixelbots: a row on Welcome, "Look around
  without a Mac", that opens the made-up factory (`-demo`).
- **The name.** An app called "Pixelbots Remote" is in the store; whether "Pixelbots" can be had is to be
  looked up in App Store Connect.
- **Export compliance:** the app brings its own TLS (rustls with aws-lc). Which answer that needs
  is **Unconfirmed**.
- The privacy label ("Data Not Collected", if the hosted relay's logs stay as R§3.7 says), a
  privacy page, a support address.
- VoiceOver gone through on a phone, screen by screen.

---

## 14. Milestones

In the order they're built, each small enough to review as one change; the numbers are names, given
before the order was changed. After the chats the app goes straight to the real factory, read only,
then writes to it, and only then gets the rest (Onur, 2026-12-25). Where two steps can't be used
apart, they're one: R10 with I6, R5 with I7, R9 with I9, R11 with I11. The relay's steps (R1 to R12)
are in R§12. No time is given.

| | What | Needs | Usable when |
|---|---|---|---|
| **I1** | The folder, `project.yml`, ForgeKit with `DemoLink`, the tokens of `apps/ios/DESIGN.md`, the three tabs with the projects, a project's page, the bots and Activity, the prompt over them (sending comes with I2), the factory menu, the count of what waits | DESIGN.md | The app runs in the simulator and on Onur's phone and shows the made-up factory's three tabs in light and dark. `swift test` passes, and `check.sh` has `ios package` |
| **I2** | A chat: the Markdown reader, `marked`, the fold, a reply as it's written, the message field, the prompt on the other screens, what you wrote and didn't send; the fixtures of the words | | You write to a made-up bot and its scripted reply comes in piece by piece with code and a fold. The Rust and Swift tests read the same fixtures |
| **I6** with R10 | The Rust package and pairing: `build-phone.sh`, ForgePhone, the keys, scanning, pasting, the digits, `LastingLink`, the hello, every read, events; "not let in" and pairing again ([§5.16](#516-not-let-in)), and a clean start after a new install, so that a phone removed on the Mac isn't stuck. | R2, R3; R4 to leave the desk | Onur's phone pairs with their Mac and shows their real factory, read only, changing as the bots work. Removed on the Mac, it can be paired again. `check.sh` has `ios app` |
| **I7** with R5 | Writes: messages, Stop, dismissing a mention; the outbox, its files protected as [§9.3](#93-how-its-protected) says; the app lock ([§5.15](#515-the-app-lock)) and the cover | I6 | Onur writes to the lead from anywhere: a message from the phone starts a bot and its reply streams in. In flight mode and back, each row of §10.2 is seen once. After a minute away the app asks for Face ID |
| **I3** | Asks, on the made-up factory: what waits, a question, each signed kind with a software key, the asks answered on the Mac, an unknown one | | In the simulator a question is answered and a command allowed. Each row of §6.3 and §6.7 has its test |
| **I9** with R9 | Signed answers: `shown`, the answer key, Face ID, the Mac's switch (`pixelbots phone answers`). After it, a question's answer, with R6 | I3, I7; R6 for the question | A command is allowed once from the phone with Face ID. With the switch off on the Mac, the answers aren't offered. A bot's `ask_you` is answered from the phone |
| **I11** with R11 | Notifications | I9, and the Apple Developer Program | "A bot needs you" arrives on the locked phone and opens the ask |
| **I10** | The rest of what's kept: the lists, the messages and their protection; Forget | I6 | In flight mode the app shows how things stood. Removing the phone on the Mac empties what was kept |
| **I5** | Pictures on the made-up factory: the library, the camera, making one ready, small and whole | | A photo taken on the phone shows in a made-up chat. A test proves a prepared picture holds no place |
| **I8** | Pictures for real | I5, R8 | A screenshot sent from the phone is seen by a bot, and a bot's picture shows on the phone |
| **I4** | The other screens, those the steps before didn't bring: a bot, routines, runs, Settings, several factories; empty and error states, driven by `DemoLink` | | Every screen of §5 is reached in the simulator and is beside its mockup in `shots.sh`'s pictures. The UI tests walk them |
| **I12** | Before others use it ([§13](#13-app-store)). From here on the 12 months of R§5.3 are promised | R4; R12 for those who host | Someone else with a Mac installs it from TestFlight, pairs, and answers a bot |

Until R3 brings the wire's fixtures, `DemoLink`'s data is JSON in the wire's shape, written by
hand from `forge-proto`'s types as they serialize (a column, for one, is a bare word or
`{ id, name, as }`), so I1 and I2 already read what forged will send. When the fixtures come, the
demo's data is checked against them and gives way where it differs.

---

## 15. Lines for other files

Not written by this file's change. Each goes in with the milestone that makes it true.

**docs/design/README.md** gets a section:

> **iOS.** The mockups of Pixelbots for iPhone are in `ios/`: one HTML page for each screen and
> state over one stylesheet, drawn by `ios/render.sh` at an iPhone's size. They're `ios-designer`'s.
> How the app looks is in `apps/ios/DESIGN.md`; what it does, in `docs/spec-ios.md`.

**forge/knowledge/GLOSSARY.md**, beside the relay's spec's words (R§13.2):

| Term | Meaning |
|---|---|
| **Reach line** | The line under the bar of the iPhone app that says the Mac can't be reached, and how old the screen is. |
| **App lock** | Face ID before the iPhone app shows anything. Apart from the Face ID of a signed answer. |
| **Outbox** | What you sent from the phone that has no result yet, kept on the phone until it has. |
| **Made-up factory** | The factory the iPhone app shows without a Mac (`-demo`): for tests, pictures and App Review. |

**docs/spec.md**, where its clients are named (§14, with the relay's spec's lines, R§13.1):

> Pixelbots for iPhone ([spec-ios.md](spec-ios.md)) is a client through the relay. It shows the
> factory, sends messages and pictures, and answers what a phone may answer. It sets nothing up.

**docs/ios-setup.md** gets, under what to install:

> - **XcodeGen:** `brew install xcodegen`. It makes the Xcode project from `apps/ios/project.yml`.
> - **Rust for iPhone:** `rustup target add aarch64-apple-ios aarch64-apple-ios-sim`.
> - **Your team and the app's id:** `apps/ios/Config/Local.xcconfig`, which isn't committed.

**AGENTS.md:** the layout gets `apps/ios/` ("the iPhone app: SwiftUI, two Swift packages, the
crate that exports `forge-phone` to Swift; PRODUCT.md and DESIGN.md are `ios-designer`'s") and,
under `docs/`, this file; the commands get `apps/ios/scripts/test.sh`; the skills named under
Rules get `ios-design` and `ios-design-review`, for whoever changes a screen of the app. The code
that decides what bots may do gets, beside the relay's spec's paths (R§13.3): the app's ask
screens, `marked` and the wrap of a command in `ForgeText`, its pairing
(`ForgeStore/Entry.swift` and `ForgeUI/Entry/`), and all of `ForgePhone`. They change only with a
test, and are never merged automatically.

**.gitignore:** `apps/ios/Pixelbots.xcodeproj/`, `apps/ios/build/`,
`apps/ios/Packages/ForgePhone/ForgePhoneFFI.xcframework/`,
`apps/ios/Packages/ForgePhone/Sources/ForgePhone/Generated/`, `apps/ios/Config/Local.xcconfig`.

**scripts/check.sh:** the two steps of [§12.3](#123-what-scriptschecksh-gets).

---

## 16. What was asked of ADR 42 and the relay's spec

**Taken into them** on 2026-12-24: 3 seconds to finish what's being sent when the app leaves the
foreground, with forged looking again at asks it held back (R§3.4, R§9.3); a phone without Face ID
leaves its answer key out (R§4.5); an ask that isn't sent whole can't be answered from a phone, which
forged checks and not only the app (R§6.2).

**Left for later,** as the first version works and is safe without them:

1. **A file's change, whole, for a phone.** `approval.get` would give a phone a write's `diff` uncut,
   up to the line's 6 MiB, so that a long write could be answered from it.
2. **`mcp.servers` on the read list,** names and whether each is connected, so Activity can
   say that a connection is broken, as the Mac's does ([§5.9](#59-results-activity-and-used)). It would show a
   phone more of the Mac than the first version needs.
3. **Whether a write was done, without doing it:** a read such as `request.get { request_id }`, so
   the app could settle a "Not confirmed" message by itself after any time
   ([§10.2](#102-what-you-send)).
4. **A removal the phone can believe.** forged would keep a removed phone's key for some days, only
   to tell it that it was removed. Today a removed phone's key is accepted nowhere from the moment
   it's removed, and that's worth more than the message ([§9.4](#94-when-its-deleted)).

Nothing in the relay's spec was found to contradict itself or a screen. Two things a reader might
trip on: R§4.5's example sends the name "iPhone 15", where the app sends the model's own name;
and R§9.3 takes a connected phone as one that sees an ask, which holds because the count on
the Waiting tab is on every screen that has tabs.

---

## 17. What couldn't be confirmed

| What | How to find out |
|---|---|
| That iOS takes `.privateKeyUsage` with `.biometryCurrentSet` and "while unlocked, this device only" for one key, and which error a key gives after a face was added. The simulator can't show it (below) | I9, on Onur's phone; that the key is made at all, already at I6, as a phone with Face ID doesn't pair without it |
| That iOS says `.biometryNotAvailable` with the phone's own `biometryType` when Face ID is turned off for Pixelbots in Settings, so that pairing stops ([§9.1](#91-keys)) | I6, on Onur's phone: turn it off, pair |
| What the Keychain answers while the phone is locked: a refusal (-25308), as the app takes it, or no item. With no item the app would show a phone that isn't paired; its keys stay either way | I6, on Onur's phone: read the pairing a while after locking it |
| That the Rust package runs on an iPhone itself, and with a Secure Enclave key there. It's linked for one (below), not run on one | I6, on Onur's phone |
| `xcodebuild build` and the Rust build under forged's sandbox; and everything in [§12.2](#122-what-forges-bots-can-do-themselves)'s left column, found with a hand copy of the policy | a routine's run of `ios-developer`, once I1 is in |
| An iPhone 15 Pro's 393×852 points: from Apple's tech specs (2556×1179 pixels at 3×); the HIG's table didn't load | `UIScreen.main.bounds` on Onur's phone, at I1 |
| Whether a UI test can pass Face ID in the simulator | I9; if not, the UI test ends before the signature and the package's test covers the rest |
| That the code scanner reads the Mac's QR code at arm's length | I6. If not, the code needs larger modules on the Mac (R§4.4) |
| That iOS still keeps Keychain items when an app is deleted | I10: delete, install, look |
| That 3 seconds of background time are always given | I7; Apple's pages promise none |
| How long the two steps add to `check.sh` | measure at I1 and I6 |
| The export-compliance answer for an app with its own TLS | App Store Connect's questions, before the first TestFlight build |
| Claude's iPhone app, which the look is inspired by: its App Store pictures, and two of Onur's own of a list and a session, in dark. A permission prompt, the light look and the keyboard up weren't seen | a phone with the app, for the designer |

**Tried on 2026-12-26** (card #181), with a throwaway crate and package: rustls 0.23.49, aws-lc-rs
1.20.0, UniFFI 0.33.0, Rust 1.97.0, Xcode 27.3, on a Mac without CMake.

- It builds for `aarch64-apple-ios`, `aarch64-apple-ios-sim` and the Mac with nothing installed but
  the two Rust targets. **`ring` isn't needed.**
- Called from Swift in the iOS 27.3 simulator and on the Mac, both ends of R§4.2's connection shook
  hands in memory: TLS 1.3, raw P-256 keys both ways, the phone's key held and signed with by Swift
  through a trait UniFFI exports. Each end read the other's line. Another Mac's key and a signer that
  refuses each came back to Swift as the right error.
- In the simulator `SecureEnclave.isAvailable` is true, and a key made there with
  `kSecAttrTokenIDSecureEnclave` and `.privateKeyUsage`, without Face ID, signed the handshake.
  `swift test` on the Mac can't make such a key (-25308), so the software signer stays.
- A test bundle with it links for an iPhone, unsigned, with iOS 27.0 as its oldest. It wasn't run on
  one.
- A package whose binary framework isn't there fails to resolve, so ForgeKit and ForgePhone stay two.
- The flags of [§8.5](#85-the-rust-package), corrected there.

**Tried on 2026-12-30** (card #273), in the iOS 27.3 simulator:

- It makes no Enclave key with `.biometryCurrentSet`, `.biometryAny` or `.userPresence`, with Face ID
  enrolled or not: -25293, and under it `com.apple.LocalAuthentication` -1020, "This call is not
  supported on iOS Simulator." One with `.privateKeyUsage` alone is made and signs.
- `SecItemCopyMatching` gives an Enclave key's item an access control that says nothing about the
  key. `SecKeyCopyAttributes` of a key just made lists the entries it was asked for. Of a key that's
  found again it doesn't: there `SecKeyCopyAttributes` says as little as the item.

Checked on 2026-12-24: Apple's page on Secure Enclave keys (P-256 only, `.privateKeyUsage`, no
export); `biometryCurrentSet`'s page (the item is invalidated when a finger is added or removed or
Face ID is enrolled again); Apple's iOS 27 page (iPhone 11 and later, iPhone SE of the second
generation and later); UniFFI's page on `uniffi-bindgen-swift`; on this Mac: Xcode 27.3, Swift
6.4.4, the iOS 27.3 simulators, `swift test` of a package under a hand copy of the sandbox.

---

## 18. Questions

**Settled** by Onur on 2026-12-24 (ADR 42, "Settled"):

1. **"Face ID to open Pixelbots" is on from the start,** with the switch in Settings. It costs a glance
   each time you come back after a minute, and keeps your chats from whoever picks up your
   unlocked phone.
2. **One Mac for a phone, for now.** Pairing with a second asks to forget the first. Several Macs
   need a place in the factory menu and can come when someone has two.

**Still Onur's to give,** the app's id by I6 and the Program by I11:

3. **The app's id.** It's the gateway's topic too, chosen once and kept. **Recommended:** an id
   under a domain you own, ending in `.forge`; "Pixelbots" as the name on the phone; the store's name
   decided at I12, when it's known whether "Pixelbots" is free there.
4. **The Apple Developer Program.** Notifications (I11) need it, and until then the app must be
   installed again every 7 days. **Recommended: at I6,** when the app first shows your real factory
   and you'll want to keep it on the phone.
