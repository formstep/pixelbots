# 42. A phone reaches Forge through a relay that can't read it

Date: 2026-12-24 · Status: accepted (Onur, 2026-12-24, with both specs and the app's design). The
points marked **Onur** are their words or their choice. Changes spec §16.7 as each part is built.

The two specs it stands over: [docs/spec-relay.md](../../../docs/spec-relay.md) (the relay, pairing,
notifications, and all that changes in Forge on the Mac) and
[docs/spec-ios.md](../../../docs/spec-ios.md) (the app and its design).

## Context

Onur wants to talk to their bots, and see the board and the factory, from an iPhone. forged listens
only on a Unix socket on the Mac (§16.7), and a Mac behind a home router can't be reached from
outside. The app is for anyone with a Mac: nothing more to install, no account, a QR code. What
matters most to Onur is that the connection is secure and leaks nothing.

A port on `127.0.0.1` isn't a way in that only a person has: a bot's sandboxed command may connect to
one (`platform/sandbox/tests.rs`), and an interactive one runs as you.

What was looked at and left:

- **Tailscale.** Every device joins a network an account owns. Its Rust library has no iOS support
  and says not to build production software with it. tailcat, its version without accounts, is Go
  and promises no stable wire format.
- **iroh.** Fits, but its connection can die silently after iOS suspends an app
  (n0-computer/iroh#4289), its free relays are for hobby use, and Onur would run or pay for a relay
  anyway.

## Decision

1. **Forge Relay (Onur).** A small service on Cloudflare that Mac and phone each connect out to, over
   a WebSocket. It passes bytes between the two and stores none of them. Its code is in this
   repository, and anyone may run their own (Onur).
2. **Encrypted from phone to Mac (Onur).** The relay carries TLS 1.3 made by the two ends, each
   accepting only the other's key: the phone has the Mac's from the QR code, and the Mac gets the
   phone's in the pairing, which you confirm by six digits both show. No cipher or handshake of our own. The same Rust code
   does it on both ends. A relay that's broken into can cut the connection, never read it or speak in
   it.
3. **forged decides what a phone may do.** A list of methods; everything else is refused, whatever
   the app asks. forged opens no port: it connects out.
4. **A phone is paired on the Mac,** by a code that works once and briefly, and confirmed there.
   Removing it cuts it off at once.
5. **The first version (Onur):** the connection, chat, the board, the factory, pictures both ways,
   questions from bots with their answers, and notifications. For Onur's own use, so nothing is
   paid for. Built in the order of 2026-12-25 ("Settled"): pictures come last.
6. **Not in the first version:** payment (Onur), speech (Onur; the iPhone keyboard's own dictation
   works in the message field), other systems than macOS and iOS (Onur), several people.
7. **The app is native SwiftUI,** inspired by Claude's app (Onur), in this repository so Forge's
   bots can work on it (Onur).

## What both specs share

Neither spec changes these names or shapes without the other.

| Thing | Name |
|---|---|
| The service | Forge Relay, in `relay/` |
| The connection's code, for both ends | crate `crates/forge-phone`; the app gets it as a Swift package built from it, through `apps/ios/phone` |
| forged's side: serving phones and what they may call | `crates/forged/src/phone.rs`, `phone/` |
| The app | `apps/ios/` |
| A phone that was paired | a **paired phone** |
| On the Mac | `forge phone pair`, `forge phone list`, `forge phone remove <number>`, `forge phone relay <address>`, `forge phone answers <on\|off>`; the same on a page of the TUI's settings |

**What goes over the connection:** the protocol clients speak today (§14.2), JSON-RPC, one object per
line, starting with `session.hello`. `session.subscribe { since_seq }` brings back what was missed. A
hello that names a bot's session is refused on a phone's connection. A line is at most 6 MiB there,
not 4, so that one picture fits.

**An app older or newer than the Mac's Forge.** App and Forge update apart, and today a forged serves
one protocol version only. What a phone may call is therefore versioned by itself: hello says the
phone surface's version, and forged serves this one and, once others use the app ("Settled",
2026-12-25), those of the last 12 months. Within a version, fields and kinds may be added, never taken away or given another meaning. The app reads what
it doesn't know as "something new" and says to update it or to answer on the Mac; it never fails on
it. When they can't speak, each says which of the two to update.

**What a phone may call:**

- *Read:* `session.*`, `factory.list`, `me.get`, `bot.list`, `channel.list`, `channel.history`,
  `channel.preview`, `board.list`, `board.show`, `card.show`, `card.search`,
  `card.comment_preview`, `run.list`, `run.get`, `routine.list`, `routine.get`, `routine.history`,
  `usage.summary`, `approval.list`, `approval.get`, `artifact.list`, `artifact.get`, `image.get`.
- *Write:* `channel.post`, `card.comment`, `image.put`, `question.answer`, `run.cancel`,
  `approval.resolve` within the limits below, `phone.push` (where to notify it). Each carries an
  id the app makes, so that one sent again after a lost connection is done once.
- Everything else is refused, a method added later too, until it's put on the list with a test.

**What a phone may answer** (`approval.resolve`), refused by forged and not only left out of the app:

- a mention: `once` or `deny`;
- a permission, a budget, a run's start, a gate: `once` or `deny`, never an answer that keeps a rule,
  never an edited command. Each is signed on the phone with a key that iOS opens only after Face ID,
  over the ask as it was shown; forged checks the signature, as it can't see Face ID itself. An ask
  of which a phone is sent only a part is answered on the Mac;
- everything that changes the factory's files or what bots may do (trust, proposals, skill changes,
  MCP tools, briefs, terms, decisions): shown, and answered on the Mac.
- A setting on the Mac turns the second group off.

**Questions.** Bots have no way to ask a person something and wait; `ask_bot` asks another bot. A new
tool `ask_you` puts an ask of kind `question` in Waiting: what it's about, a question, up to four
choices, and always an answer in words. The run waits as for any ask. Answered with `question.answer`, on the Mac too.

**Pictures.** `image.put` takes one picture (PNG or JPEG, at most 3,750,000 bytes, what a bot can be
shown) in one request and gives back its id; `channel.post` names the ids; a message carries its
pictures' ids, sizes and kinds; `image.get` gives one back, small or whole, under the same limit. The
app makes a picture smaller and takes its place and camera data off before it's sent, and forged
writes every picture again before anything opens it. A bot looks at one with a new tool
`view_picture` and posts one it made, such as a browser screenshot, with `show_picture`; it's labelled
as read from outside when the bot's run has read something from outside. A picture of the Mac's own screen isn't part of this.

**Notifications.** Sent through Apple, so they carry fixed words and a random number, never a name, a
question or a message: "A bot needs you", "A bot answered you". Only Forge's own gateway holds the key
Apple gives, and forged sends to it whichever relay it uses.

**Who specifies what.** The relay's spec: the relay, the gateway for notifications and what triggers
one, `crates/forge-phone`, forged's side, and everything new in Forge itself: `ask_you`, pictures in
messages, versions, the TUI's and the CLI's part, and the words that change in docs/spec.md. The
app's spec: the app, its design, what it keeps, how it's built, tested and worked on by bots.

## Consequences

- §16.7's "No TCP listener" stays true: forged still listens only on its Unix socket. It gets a second
  way in all the same, and §16, §2, §14.2 and §22.2 have to say so.
- Whoever runs the relay, and Cloudflare, see both addresses, when they connect and how much is sent.
- When the relay is down, or the Mac sleeps, no phone gets through. The relay keeps nothing for later.
- A message from a phone is yours, as one typed on the Mac is: it can ask bots for anything they may
  do when you ask. The list of methods limits the phone, not what you ask bots for. That's why the
  app can be locked with Face ID, and why a lost phone has to be removed on the Mac.
- forged can take secrets it knows out of text, not out of a picture. A screenshot a bot sends may
  show one, and goes to your own phone. An accepted risk (§16.9; "Settled").
- `relay/`, `crates/forge-phone/**` and `crates/forged/src/phone/**` decide who reaches bots: a test
  for every case they refuse, Onur's review, never auto-merged (AGENTS.md).
- Before other people use the hosted relay: Cloudflare's written word that its terms allow it (they
  forbid "a virtual private network or other similar proxy services", 2.2.1(j)), a signed Forge to
  download, and a check of the name Forge.

## Settled

A phone may answer a permission, a budget, a run's start and a gate, with `once` or `deny` and Face
ID, and a switch on the Mac turns it off (Onur, 2026-12-24). Else a bot that waits for a yes would
wait until they're home.

The app has two bots of its own, `app-designer` and `app-developer` (Onur, 2026-12-24): designer's
and developer's instructions are about a terminal and Rust. ios-designer decides how the app looks,
with two skills written for this app (`ios-design`, `ios-design-review`) and not impeccable, and
keeps `apps/ios/PRODUCT.md`, `apps/ios/DESIGN.md` and `docs/design/ios`. developer stays the one for
everything in Rust and the relay, so neither it nor designer gets another name.

Onur also said yes on 2026-12-24 to what both specs assumed:

- A picture may show a secret (above): it goes only to a phone you paired, and to Anthropic when a
  bot views it.
- While an ask a phone may answer waits, forged keeps the Mac awake, on mains power only.
- Every ask a phone may answer rings it once it has waited 20 seconds, whoever started the run. A
  notification never names the bot or says what it asks.
- Pictures are kept 180 days.
- Opening the app needs Face ID from the start; a switch in its settings turns that off.
- One Mac for a phone, for now.
- UniFFI (MPL-2.0) is allowed for `apps/ios/phone` alone.
- The app's icon is an amber diamond on the canvas color.
- `app-developer` asks before it runs Xcode, until the app has scripts of its own for it.

Onur accepted another order on 2026-12-25; nothing of the decision goes, some of it comes later:

- After the chats, the real factory, read only. Then writing to Travis and Stop, with the app's lock.
  Then asks, then notifications, then the rest.
- Last: pictures, phones in the terminal's settings (the CLI does it until then), other people's
  relays and moving to another relay.
- The 12 months start when others use the app (I12 of its spec). Until then forged serves one version
  and refuses another, saying which side to update.
- The cost: no pictures from or to the phone at first.

Still Onur's to give: the app's id, under a domain they own, by I6 of the app's spec, and the Apple
Developer Program by I11, for notifications.
