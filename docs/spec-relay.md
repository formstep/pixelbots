# Forge Relay and the phone's way into Forge: specification

Status: accepted, 2026-12-24. It stands under
[ADR 42](../forge/knowledge/adr/0042-a-phone-reaches-forge-through-a-relay-that-cant-read-it.md),
beside [docs/spec-ios.md](spec-ios.md) (the app) and [docs/spec.md](spec.md) (Forge itself; a
number such as §14.2 without a link points there, one such as [§4.2](#42-the-connection) here).
The ADR's names, methods and limits are kept. Where this file needs more than the ADR gives,
[§14](#14-what-this-adds-to-adr-42) says so. What couldn't be confirmed on a maker's page is
marked **Unconfirmed** where it stands, and listed with how to find out in
[§15](#15-what-couldnt-be-confirmed).

Built so far: R1 and R2 of [§12](#12-milestones), the relay alone, deployed nowhere, and
`forge-phone` with a fake phone; and R3, a phone that's paired and reads, tried with the fake phone
and no iPhone. "Today" means the code on `main` at `9d880efa`.

---

## 1. What is built

```text
iPhone app ──WebSocket──▶ Forge Relay ◀──WebSocket── forged on the Mac
    │       (TLS to the relay)     (TLS to the relay)        │
    └───────── TLS 1.3, both keys pinned (forge-phone) ──────┘
                 JSON-RPC, one object per line (§14.2)
```

Mac and phone each connect out to the relay. Inside those two connections they make one TLS 1.3
connection with each other, which the relay carries as bytes it can't read. Over it the phone speaks
the protocol the TUI speaks, cut down to a list of methods.

| Part | Where | What it does |
|---|---|---|
| Forge Relay | `relay/` | passes bytes between a Mac and its phones; stores none; knows no key |
| The notification gateway | a route of the hosted relay, `relay/src/push.ts` | hands Apple a notification of fixed words |
| The connection's code | `crates/forge-phone` | TLS between phone and Mac, the pairing code, the relay's frames, the bytes an answer signs. The same code at both ends |
| Its way to Swift | `apps/ios/phone` (crate `forge-phone-swift`) | `forge-phone` exported to Swift and nothing else ([§4.3](#43-forge-phone)) |
| forged's side | `crates/forged/src/phone.rs`, `phone/` | connects out, serves paired phones, decides what they may call |
| New in Forge | `forge-proto`, `forged`, `forge` | `ask_you`, pictures in messages, the phone surface's version, `forge phone …`, a part of the settings page |

Words this file adds (for the glossary, [§13.2](#132-forgeknowledgeglossarymd)):

- **Place:** where one Mac is reached on a relay. Its id is 16 bytes.
- **Door:** 16 random bytes that let one phone in at a place. The Mac tells the relay which doors
  are open.
- **Relay pass:** the string that lets a Mac open a place on a relay.
- **Pairing code:** the text in the QR code, which can be pasted instead.
- **Phone surface:** the methods, events and shapes a phone gets, with a version of its own.
- **Picture:** a PNG or JPEG forged keeps for a message.

## 2. What the app's spec leans on

Each is said once, in the section named. Neither spec changes one without the other.

| The app needs | Where |
|---|---|
| The relay's address, path, headers and close codes on the phone's side | [§3.3](#33-the-wire), [§3.6](#36-what-it-answers-when-somethings-wrong) |
| When to ping, when to close, when to connect again | [§3.4](#34-keepalive-reconnecting-and-two-connections-for-one-side), [§5.7](#57-limits-for-each-phone) |
| The pairing code, byte for byte | [§4.4](#44-the-pairing-code) |
| Its two keys, and where iOS keeps them | [§4.1](#41-keys) |
| The Swift API of the connection | [§4.3](#43-forge-phone) |
| `session.hello` on a phone: pairing, versions, what comes back | [§4.5](#45-pairing-step-by-step), [§5.3](#53-hello-and-versions) |
| The methods, and `request_id` on every write | [§5.4](#54-what-a-phone-may-call), [§5.5](#55-a-write-is-done-once) |
| The events it's sent | [§5.6](#56-events) |
| What it may answer, and what it signs after Face ID | [§6](#6-answers-from-a-phone) |
| A question's shape and `question.answer` | [§7](#7-ask_you) |
| `image.put`, `image.get`, the pictures on a message | [§8](#8-pictures) |
| `phone.push`, and what a notification holds | [§9](#9-notifications) |

---

## 3. The relay

### 3.1 Language and layout

**TypeScript, as one Cloudflare Worker with one Durable Object class.** A Durable Object whose
WebSockets hibernate is a JavaScript API, the same file runs on `workerd` for whoever hosts their
own, and the whole relay is a few hundred lines with nothing to depend on when it runs. It never
touches the TLS inside, so it shares no code with `forge-phone` that Rust would save.

```text
relay/
├── package.json          dev tools only: wrangler, typescript, vitest, @cloudflare/vitest-plugin
├── pnpm-lock.yaml
├── pnpm-workspace.yaml   no package runs a program of its own when it's installed
├── wrangler.jsonc        the hosted relay's settings (§3.7, §3.9)
├── tsconfig.json, vitest.config.ts
├── scripts/
│   ├── pass.ts           `pnpm run pass` (§3.8)
│   └── try.mjs           `pnpm run try`: a Mac and a phone pass bytes through `wrangler dev`
├── src/
│   ├── index.ts          the Worker: routes, the pass, the limit for each address; picks the place
│   ├── place.ts          the Durable Object `Place`: one Mac's socket, its phones' sockets, forwarding
│   ├── wire.ts           frames, control messages, close codes, sizes
│   ├── refusals.ts       every answer when something's wrong
│   └── push.ts           the gateway: Apple's token, one request to Apple
├── selfhost/
│   └── wrangler.json     the settings `workerd` reads (§3.13)
├── test/
│   ├── cases.json        the wire's cases, which the Rust relay of the tests passes too (§11.2)
│   └── *.test.ts
└── README.md             hosting your own, step by step
```

`wire.ts` and `crates/forge-phone/src/relay.rs` hold the same numbers and names; `cases.json` is what
keeps them the same.

`@cloudflare/vitest-plugin` is the new name of `@cloudflare/vitest-pool-workers`, which gets no more
updates. It brings the same `workerd` as the pinned `wrangler`, and the two are updated together.

**`wrangler`, not `cf`.** Cloudflare's pages now name a second CLI, [`cf`](https://developers.cloudflare.com/cf/),
which reads `cloudflare.config.ts`. Its pages show no command to set a secret and no
`code_update_strategy` ([§3.10](#310-updating-it-without-cutting-everyone-off)), and say that
[a Durable Object's migrations need manual work](https://developers.cloudflare.com/cf/wrangler/)
after `cf migrate`. The relay needs all three, and `wrangler` documents them. It's pinned in
`package.json` and run as `pnpm exec wrangler`, never from a global install. Moving to `cf` is a
later change of tools, not of the relay.

### 3.2 Places and doors

**A place.** The Mac makes a **place key**, 32 random bytes, at its first pairing
([§4.1](#41-keys)). The place's id is

```text
place id = the first 16 bytes of SHA-256("forge-relay place v1" ‖ 0x00 ‖ place key)
```

The Mac shows the relay the key and the relay works out the id, so a Mac can open only its own
place. A phone knows the id alone, from the pairing code, so a phone can't take the Mac's side of
the place. The relay keeps neither.

**One object for each place.** The Worker turns the id into a Durable Object with
`env.PLACE.jurisdiction("eu").idFromName(<id as 32 hex characters>)`
([§3.11](#311-keeping-it-in-the-eu)), and hands it the connection. The Mac's connection and every
connection of its phones so land in the same object, which holds their sockets and passes bytes
between them. It's how they find each other; there's no table of places.

**Doors.** A phone is let in by a door, 16 random bytes the Mac made for it when it was paired. Right
after it connects, and whenever the list changes, the Mac tells the relay which doors are open:
one for each paired phone, and one more while a pairing waits ([§4.5](#45-pairing-step-by-step)). The
relay keeps the list with the Mac's socket (its attachment, below) and forgets it when that socket
closes. A phone that names a door not on the list is turned away before the Mac hears of it. A door
says nothing of the phone's key, so the relay can't tell which key belongs to which door.

**Several phones for a Mac:** up to 8 paired phones, each with its door and its own TLS connection
to the Mac, all through the Mac's one socket. **Several Macs for a phone:** the app keeps one
pairing for each Mac (relay address, place id, door, its two keys, the Mac's key) and opens one
socket for each Mac it shows. Nothing at the relay ties them together, and the phone uses other
keys for each Mac.

**What the object remembers.** Nothing in storage. What must outlive
[hibernation](https://developers.cloudflare.com/durable-objects/best-practices/websockets/), when
the object's memory is thrown away while its sockets stay open, is kept in each socket's attachment
(`serializeAttachment`, at most 16,384 bytes):

| Socket | Tag | Attachment |
|---|---|---|
| The Mac's | `mac` | `{ "v": 1, "side": "mac", "doors": ["<hex>", …], "next": <the next channel number> }`; `doors` is `null` until the Mac's first `doors` message, and a phone that comes before it is told there's no Mac (4404) |
| A phone's | `ch:<number>` | `{ "v": 1, "side": "phone", "door": "<hex>", "ch": <number> }` |

Code reads sockets with `getWebSockets("mac")` and `getWebSockets("ch:7")`, never from a field of
the object, so it's right after a hibernation and after an update of the code.

### 3.3 The wire

Everything is under `/v1/`. A change that an older forged or app couldn't follow gets `/v2/`, and
the relay serves both for 12 months ([§5.3](#53-hello-and-versions) has the same promise, and as
there it starts when others use the app).

| Route | Who | What |
|---|---|---|
| `GET /v1/mac`, a WebSocket upgrade | forged | opens the place |
| `GET /v1/phone`, a WebSocket upgrade | the app | comes in by a door |
| `POST /v1/push` | forged | one notification ([§9](#9-notifications)) |
| `GET /v1/health` | anyone | `200 {"relay":1}`, so `forge phone` can tell a relay from a mistyped address |

**Headers of the upgrade.** Hex is lowercase.

| Route | Header | Value |
|---|---|---|
| `/v1/mac` | `Authorization` | `Bearer <relay pass>` ([§3.8](#38-who-may-use-it)) |
| `/v1/mac` | `Forge-Place-Key` | the place key, 64 hex characters |
| `/v1/phone` | `Forge-Place` | the place id, 32 hex characters |
| `/v1/phone` | `Forge-Door` | the door, 32 hex characters |
| both | `User-Agent` | `forged/<version>` or `forge-ios/<version>`; never a library's default, which a `workers.dev` address may [answer with error 1010](https://developers.cloudflare.com/workers/configuration/routing/workers-dev/) |

They're headers, not parts of the address, because a proxy in front of a relay someone hosts writes
addresses to its log, not these. The scheme is `wss`. Only for `localhost` and `127.0.0.1` is it
`ws`, which is how the tests reach a relay.

**After the upgrade** a WebSocket message is one of two things.

*Bytes (a binary message)* are a piece of the TLS connection between a phone and the Mac
([§4.2](#42-the-connection)):

```text
on a phone's socket:   ‖ up to 65,536 bytes of the TLS stream ‖
on the Mac's socket:   ‖ channel, 4 bytes, big-endian ‖ up to 65,536 bytes of the TLS stream ‖
```

The relay gives each phone's connection a **channel** number, counted up from 1 for as long as the
Mac's socket lives. It takes the 4 bytes off on the way to the phone and puts them on on the way to
the Mac. It forwards pieces in the order they came and never joins or splits them.

*Control (a text message)* is one JSON object of at most 4,096 bytes, and passes only between the
Mac and the relay. A phone's socket carries no text either way.

| From | Message | Meaning |
|---|---|---|
| Mac | `{"t":"doors","doors":["<hex>",…]}` | these doors are open now, 9 at most; the whole list each time. The relay closes the socket of a phone whose door is no longer on it (4403) |
| Mac | `{"t":"close","ch":7}` | close that phone's socket (4408) |
| relay | `{"t":"open","ch":7,"door":"<hex>"}` | a phone came in by that door; its bytes follow on channel 7 |
| relay | `{"t":"closed","ch":7}` | that phone's socket is gone, whoever closed it |

Bytes for a channel that isn't there are dropped, and the Mac is told `closed` for it once: when the
channel ended, or, for a number the relay never gave out, at the first bytes (and perhaps again
after a hibernation, which forgets that it was told). A `close` for a channel that isn't there does
nothing: the phone may have left just before.

### 3.4 Keepalive, reconnecting, and two connections for one side

**Keepalive is the WebSocket's own ping.** Each end sends a ping frame every 25 seconds and ends the
connection if no pong comes within 10. Cloudflare answers pings itself, without waking the object
and [without charge](https://developers.cloudflare.com/durable-objects/platform/pricing/), so a
Mac that waits all day for a phone costs nothing. The relay sends no pings and runs no timers.

**A connection that died without saying so** is found by the ends, not by the relay:

- forged ends a phone's channel after 60 seconds without a line from it
  ([§5.7](#57-limits-for-each-phone)), and tells the relay `close`.
- If the Mac went to sleep and its socket still looks open, a phone's bytes go nowhere, and the
  WebSocket's pongs still come, since Cloudflare sends them and not the Mac. So the app also
  watches the Mac itself: it gives a TLS handshake 10 seconds, and the answer to each
  `session.ping` 10 seconds. Past either it ends the connection, says that the Mac isn't
  answering, and tries again as below. When the Mac wakes and connects, the relay closes the stale
  socket (next point).

**Two connections for one side: the newer wins.**

- A second Mac connection for a place closes the first with 4409 and every phone's socket with 4410
  (the TLS they had was with the old connection).
- A Mac's socket that hasn't sent its first `doors` yet counts as no Mac: a phone that comes in
  before it is closed with 4404, not 4403, and so tries again a second later.
- A second phone connection by the same door closes the first with 4409; the Mac is told `closed`
  for the old channel and `open` for the new.

Two Macs that hold the same place key (a Mac restored from another's backup) would so throw each
other out without end. forged therefore waits at least 30 seconds before connecting again after a
4409, and says in its log and in `forge phone list` that another Mac uses this Mac's place.

**Connecting again.**

| Who | When | How |
|---|---|---|
| forged | its socket closed or failed, a pong didn't come, or a timer fired more than 10 seconds late by the wall clock (the Mac slept) | at once the first time, then after 1, 2, 4 … 60 seconds, each ±20%; the wait starts over once a connection has lasted 60 seconds |
| the app, while it's in front | close code 4410 | at once |
| the app, while it's in front | any other close, a failure, a handshake or a `session.ping` not answered within 10 seconds | after 1, 2, 4 … 30 seconds |
| the app | close code 4403 | not by itself: it says this phone isn't let in (removed on the Mac) and offers to try again or to pair again |

The app closes its socket when it leaves the foreground: at once, or, when a write it sent has no
answer yet, as soon as that comes and at most 3 seconds later. forged takes a connected phone as one
that's open ([§9.3](#93-when-one-is-sent)). Nothing is kept for an end that's away: a phone that
connects while the Mac is away is closed with 4404, and what it missed it gets from forged with
`session.subscribe { since_seq }` once both are there.

### 3.5 Limits

| What | Limit | Kept by | Past it |
|---|---|---|---|
| A binary message | 65,536 bytes of TLS, plus the Mac's 4 | the object | the sender's socket is closed, 4413 |
| A control message | 4,096 bytes | the object | 4400 |
| Binary messages on one channel, each way | 12,000 a minute, about 13 MB a second | the object, in memory (a flood keeps it awake, so the count holds when it matters) | that phone's socket is closed, 4429, and the Mac is told `closed`. The Mac's socket and its other phones stay |
| Control messages from a Mac | 600 a minute, and one more for each channel opened in it: the Mac may have to close that one, and how many phones come isn't up to it | the object | the Mac's socket is closed, 4429 |
| Doors open at a place | 9: 8 phones and a pairing | the object | the `doors` message is refused, 4400 |
| Phone sockets at a place | one for each open door | the object | the older one by that door is closed, 4409 |
| Upgrades and `push` requests from one IP address | 30 a minute | the Worker, with Cloudflare's [rate limit binding](https://developers.cloudflare.com/workers/runtime-apis/bindings/rate-limit/) | HTTP 429 |
| Notifications to one device token | 6 a minute | the same binding | HTTP 429 |
| Idle time | none: a silent socket sleeps and costs nothing | | |
| A line of the protocol, a picture, requests at once | not the relay's: [§5.7](#57-limits-for-each-phone) | forged | |

A phone counts what it gets itself, too. Apple's WebSocket always offers compression and workerd
takes it, which makes a full message of TLS a few bytes longer on the way, so the app's socket lets
1,024 bytes more through and then measures the message.

Cloudflare's own limits sit above these: a received WebSocket message may be
[32 MiB](https://developers.cloudflare.com/durable-objects/platform/limits/), an object may hold
[32,768 hibernating sockets](https://developers.cloudflare.com/durable-objects/api/state/), and the
free plan answers [100,000 requests a day](https://developers.cloudflare.com/workers/platform/limits/).
The rate limit binding counts for each Cloudflare location and only roughly; it slows a flood, it
isn't a wall ([§10](#10-threat-model)). Cloudflare advises against an IP address as its key because
many people can share one; 30 a minute leaves room for a household, and a person behind a busy
address who is refused waits a minute.

### 3.6 What it answers when something's wrong

Before the upgrade, an HTTP status with a body of one fixed word. The relay never sends back
anything it was sent.

| When | Answer |
|---|---|
| A path that isn't one of the four | `404 {"error":"not_found"}` |
| `/v1/mac` or `/v1/phone` without `Upgrade: websocket`, or not a `GET` | `426 {"error":"upgrade"}` |
| `Forge-Place-Key`, `Forge-Place` or `Forge-Door` missing, too long, or not hex of the right length | `400 {"error":"bad_request"}` |
| `/v1/mac` with no pass, or one the relay doesn't know, whatever its form | `401 {"error":"pass"}` |
| Too many requests from this address | `429 {"error":"slow_down"}` |
| The relay's own failure | `500 {"error":"relay"}` |

They're looked at in this order: the path, the upgrade, the address, the pass, the other headers.
So guessing a pass is slowed too, and a Mac without one learns nothing about its place key.

After the upgrade, a close code with the same kind of word as its reason:

| Code | Word | When | What the end does |
|---|---|---|---|
| 1011 | `relay` | the relay's own failure on a message; the other side is told as when this end leaves | connects again as after a failure |
| 4400 | `bad_frame` | text on a phone's socket, a control message that doesn't parse or is over its size, bytes without a channel, a tenth door | a bug: it logs it and connects again as after a failure |
| 4403 | `door` | the door isn't on the Mac's list | the app stops and says so ([§3.4](#34-keepalive-reconnecting-and-two-connections-for-one-side)) |
| 4408 | `closed` | the Mac ended this channel: the handshake failed or took too long, or it heard nothing for 60 seconds | the app connects again as after a failure |
| 4404 | `no_mac` | no Mac holds this place open, it just left, or it hasn't said yet which doors are open | the app says the Mac can't be reached (asleep, off, or Forge isn't running) and tries again |
| 4409 | `replaced` | a newer connection took this one's place | a phone connects again; forged waits 30 seconds first |
| 4410 | `again` | the Mac's connection is a new one | the app connects again at once |
| 4413 | `too_large` | a binary message over the size | a bug, as 4400 |
| 4429 | `too_many` | over 12,000 binary messages a minute on a channel, or 600 control messages | waits a minute |

Any other close (1001, 1006, 1012 when Cloudflare moves or updates the object) is a failure like a
lost network. From the moment the relay closes a socket, whatever still comes in on it is dropped,
also if its end never answers the close. A relay may lie with any of these, so none of them changes what an end trusts: a
phone told `door` still holds its pairing until the person deletes it, and forged removes a phone
only when you do.

### 3.7 What it logs and stores

**Nothing about anyone.** The code calls no `console` method (a test reads `src/` for the word),
catches every error and answers with a fixed word, and writes nothing to the object's storage.
`wrangler.jsonc` turns off what Cloudflare would write by itself. A new Worker has
[logs on unless told otherwise](https://developers.cloudflare.com/workers/observability/logs/workers-logs/),
and an invocation log holds the address asked for and the headers, which here are the pass, the
place key and the doors:

```jsonc
{
  "$schema": "node_modules/wrangler/config-schema.json",
  "name": "forge-relay",
  "main": "src/index.ts",
  "compatibility_date": "2026-12-01",
  "workers_dev": true,
  "preview_urls": false,
  "logpush": false,
  "send_metrics": false,
  "observability": {
    "enabled": false,
    "logs": { "enabled": false, "invocation_logs": false },
    "traces": { "enabled": false }
  },
  "durable_objects": {
    "bindings": [{ "name": "PLACE", "class_name": "Place" }],
    "code_update_strategy": { "mode": "deferred", "max_delay": 86400 }
  },
  "migrations": [{ "tag": "v1", "new_sqlite_classes": ["Place"] }],
  "ratelimits": [
    { "name": "EACH_ADDRESS", "namespace_id": "4201", "simple": { "limit": 30, "period": 60 } },
    { "name": "EACH_TOKEN", "namespace_id": "4202", "simple": { "limit": 6, "period": 60 } }
  ],
  "vars": {
    "JURISDICTION": "eu",
    "APNS_TOPIC": "",
    "APNS_TEAM_ID": "",
    "APNS_KEY_ID": "",
    "APNS_SANDBOX_KEY_ID": ""
  }
}
```

`compatibility_date` is never newer than the `workerd` of the tests takes, so what's tested is what's
deployed. `send_metrics` is about `wrangler`, not the relay: it
tells Cloudflare nothing of how it's used. `wrangler types` doesn't read it, and looks an address up
at Cloudflare as well, so `pnpm run types` turns both off in its environment.

A test reads this file and fails if `observability`, `logpush`, `preview_urls` or `send_metrics` say
anything else, or if the file names anyone else to get what the Worker writes.
**Unconfirmed:** Cloudflare's page names `invocation_logs: false` and `enabled: true`, but doesn't
say in so many words that `enabled: false` turns off every log. After the first deploy, open the
Worker's Observability page in the dashboard and check that it holds nothing
([§12](#12-milestones), R4).

**What the relay's operator can see all the same,** by watching it live (`wrangler tail`) or by
changing the code: the IP addresses of Mac and phone, the pass, the place key and id, the doors,
when each connects, and how many bytes pass. Never a key of the TLS inside, a name, a message or a
picture. Cloudflare sees the same, as it runs the Worker and ends the outer TLS.

The class is declared with `new_sqlite_classes` because
[the free plan offers no other kind](https://developers.cloudflare.com/durable-objects/platform/limits/);
the database stays empty.

### 3.8 Who may use it

**A Mac needs a relay pass to open a place.** There's no account. A pass is 32 random bytes written
as 64 hex characters. The relay's operator makes one with `pnpm run pass`, which prints the pass
and its SHA-256, gives the pass to the Mac's owner, and puts the hash into the relay's secret
`PASSES` (hashes with commas between). The hash is of the 64 characters, not of the 32 bytes. The
relay hashes the pass a Mac sends and looks for it in the list. With `PASSES` empty or missing, no Mac gets in: a relay nobody set up is closed, never
open.

- **The hosted relay has one pass at first, Onur's.** A stranger has none, so can open no place, and
  can come in at no place as a phone, since a door is on a list only while the Mac that owns it is
  connected. The only thing an end ever reaches through the relay is the other end of its own
  place: it's no proxy to anywhere.
- **On the Mac** the pass is typed once, when `forge phone pair` asks for it, and kept in the
  Keychain ([§4.1](#41-keys)).
- **Taking a pass back** is taking its hash out of `PASSES`. The Mac's next connection is refused
  with 401; one that's open stays until it next connects.
- **A paid plan later** hangs on the same pass: it's then given out when someone pays, and the
  relay looks it up in a table that also says until when it's paid, in place of the list in
  `PASSES`. forged and the app don't change. Counting the places a pass has open, which a plan
  would limit, needs an object for each pass; it isn't built now.

What isn't limited now: one pass opens any number of places. A pass that leaks lets strangers use
the relay until its hash is taken out.

Before anyone but Onur gets a pass for the hosted relay, the three things at the end of ADR 42's
consequences come first; [Cloudflare's terms](https://www.cloudflare.com/terms/) say, in 2.2.1(j),
that without its written word nobody may "use the Services to provide a virtual private network or
other similar proxy services".

### 3.9 Deploying

Onur does these once, on their Mac, in `relay/`. Node and pnpm are there
([docs/ios-setup.md](ios-setup.md)).

```sh
pnpm install --frozen-lockfile
pnpm exec wrangler login          # the browser opens and asks
pnpm exec wrangler deploy         # prints the address: forge-relay.<account's subdomain>.workers.dev
pnpm run pass                     # prints a pass and its hash
pnpm exec wrangler secret put PASSES     # asks for the value: paste the hash
```

[`wrangler login`](https://developers.cloudflare.com/workers/wrangler/commands/general/),
[`deploy` and `secret put`](https://developers.cloudflare.com/workers/wrangler/commands/workers/)
are Cloudflare's commands; `secret put` asks for the value, or reads it from a pipe, and puts a new
version of the Worker in place at once. The pass goes to the Mac when `forge phone pair` asks. For
notifications, once Apple's keys exist ([§9.2](#92-the-gateway)):

```sh
pnpm exec wrangler secret put APNS_KEY            # the production .p8, pasted whole
pnpm exec wrangler secret put APNS_SANDBOX_KEY    # the sandbox .p8
```

and `APNS_TOPIC` (the app's id), `APNS_TEAM_ID`, `APNS_KEY_ID` and `APNS_SANDBOX_KEY_ID`, which are
no secrets, go into `vars` in `wrangler.jsonc`, followed by `pnpm exec wrangler deploy`.

**The address.** The relay starts on its `workers.dev` address, which Cloudflare means for
["personal or hobby projects that aren't business-critical"](https://developers.cloudflare.com/workers/configuration/routing/workers-dev/).
That fits one person. Before others use it, it gets a domain of its own (a route in
`wrangler.jsonc`, and `workers_dev: false`), and Macs move to it without pairing again
([§4.8](#48-moving-to-another-relay-address)). Because the first address is Onur's account's own,
forged has no relay built in yet: the first `forge phone pair` is given it with `--relay`.

### 3.10 Updating it without cutting everyone off

- **Sockets outlive an update.** Sockets taken with the hibernation API
  ["remain connected when a Durable Object adopts new code after hibernating"](https://developers.cloudflare.com/durable-objects/best-practices/websockets/).
  An object adopts new code when it next sleeps, and an object here sleeps whenever no bytes pass.
  `code_update_strategy` is [`deferred`](https://developers.cloudflare.com/durable-objects/deployments/durable-objects-code-updates/)
  with the longest `max_delay`, 86,400 seconds, so an object that's busy (a picture going through)
  isn't reset for a day. Cloudflare calls the wait best effort.
- **New code must read what old code left:** the attachments of [§3.2](#32-places-and-doors), by
  their `v`. A change to their shape reads both shapes for as long as a socket made by the old code
  may live.
- **The wire stays** within `/v1/`: nothing is taken away or given another meaning.
- **When a socket is cut anyway,** both ends connect again by themselves within seconds
  ([§3.4](#34-keepalive-reconnecting-and-two-connections-for-one-side)). The phone makes a new TLS
  connection, asks for what it missed with `since_seq`, and sends again what wasn't answered; a
  write so sent twice is done once ([§5.5](#55-a-write-is-done-once)).

**Unconfirmed:** whether `wrangler secret put`, which deploys a version, follows
`code_update_strategy` too. If it doesn't, changing `PASSES` cuts every socket once, which the ends
ride out as above.

### 3.11 Keeping it in the EU

The object is made in Cloudflare's `eu`
[jurisdiction](https://developers.cloudflare.com/durable-objects/reference/data-location/), so it
runs in the EU and would store there if it stored anything. That's all the setting covers, in
Cloudflare's words: it "only controls where the Durable Object itself runs and persists data".

- The Worker in front runs wherever each end's connection reaches Cloudflare, anywhere in the
  world, and the outer TLS ends there. What passes is the inner TLS, which nobody there can read.
- Cloudflare writes the object's id outside the jurisdiction "for billing and debugging purposes".
  The id is made from the place id: the same for a Mac as long as its place lasts, and it names
  nobody.

Keeping the entry in the EU as well takes Cloudflare's Regional Services and a domain; that's for
when the relay has one. With `JURISDICTION` empty, as on `workerd`, the relay asks for none.

### 3.12 Cost

What Cloudflare counts: a WebSocket's upgrade is
[one request to the Worker](https://developers.cloudflare.com/workers/platform/pricing/) and one to
the object; 20 messages into the object count as one request, messages out as none, pings as none;
and the object is charged for the time it's awake, at 128 MB, which with hibernating sockets is the
few milliseconds each message takes
([Durable Objects pricing](https://developers.cloudflare.com/durable-objects/platform/pricing/)).

**One person,** on a busy day: the Mac connects 20 times and the phone 30; 2,000 messages go from
Mac to relay (replies as they stream, events) and 500 from the phone (five pictures among them, 60
messages each); 20 notifications.

| | A day | Free plan's day |
|---|---|---|
| Requests to the Worker (50 upgrades, 20 notifications) | 70 | 100,000 |
| Requests to the object (50 upgrades, 2,500 messages ÷ 20) | 175 | 100,000 |
| Time awake (2,500 messages × 10 ms × 0.128 GB) | 3.2 GB-s | 13,000 GB-s |

Free, some four hundred times over.

**A thousand people** like that, on the paid plan (5 USD a month, with 10 million Worker requests,
1 million object requests and 400,000 GB-s in it):

| A month | Used | Over | Price |
|---|---|---|---|
| Worker requests | 2.1 million | none | |
| Object requests | 5.25 million | 4.25 million at 0.15 USD a million | 0.64 USD |
| Time awake | 96,000 GB-s | none | |
| | | **with the plan** | **about 6 USD** |

If each of them streamed ten times as much, it would be about 23 USD a month (52.5 million object
requests, 960,000 GB-s, 21 million Worker requests). What drives the cost is the number of messages
from the Mac, which is why forged joins the pieces of a streaming reply before it sends them
([§5.6](#56-events)).

### 3.13 Hosting your own

The same code, two ways. Both end with an address and a pass to give your Mac.

**On your own Cloudflare account:** the five commands of [§3.9](#39-deploying), in a clone of this
repository. Leave the `APNS_` settings empty: notifications go through Forge's gateway
([§9.5](#95-a-relay-you-host-yourself)).

**On your own machine, with [`workerd`](https://github.com/cloudflare/workerd),** the runtime
Cloudflare runs Workers on, which serves Durable Objects by itself:

1. `pnpm install --frozen-lockfile`, then `pnpm run pass`.
2. Put the hash into `selfhost/wrangler.json`, as `vars.PASSES`. It's a hash, so the file holds
   nothing that lets anyone in. That file names only what `workerd` needs to serve the Worker and
   its `Place` objects, with `PASSES` and an empty `JURISDICTION`.
3. `pnpm exec workerd serve selfhost/wrangler.json`. It listens for HTTP on port 8787
   (`-s http=*:8080` changes that) and keeps the objects' state, which stays empty, in
   `.cloudflare/state/workerd/v1/`.
4. Put a web server that ends TLS in front of it and passes WebSockets through, such as Caddy with
   `reverse_proxy 127.0.0.1:8787`. forged and the app speak `wss` to everything but `localhost`.
   Turn off its access log, or know that it holds addresses and times.
5. On the Mac: `forge phone pair --relay relay.example.org` the first time, or
   `forge phone relay relay.example.org` to move ([§4.8](#48-moving-to-another-relay-address)). It
   asks for the pass.

Without the rate limit bindings, which `workerd` may not have, the relay skips the limits of
[§3.5](#35-limits) that the Worker keeps; the object's own stay. `workerd`'s makers say it
["is not a hardened sandbox"](https://github.com/cloudflare/workerd); the relay runs no code but its
own, so that doesn't matter here.

**Unconfirmed:** the exact fields of `selfhost/wrangler.json`. `workerd serve` refuses a field it
doesn't know. Its README declares a Durable Object under `exports`, not with wrangler's binding
and migration, and says it bundles `main` with esbuild unless `no_bundle` is set; whether it takes
`vars` and a TypeScript `main` as wrangler does isn't said there. `pnpm exec workerd serve -h`
lists the fields, and R12 writes the file from it. The relay's own tests run it
in `workerd` ([§11.2](#112-a-relay-for-cargo-test-and-the-real-one)), which proves the code there,
not this file.

---

## 4. Encryption and pairing

No cipher, handshake or key agreement is Forge's own. What's used: TLS 1.3 as
[rustls](https://docs.rs/rustls/0.23.49/rustls/) does it, ECDSA signatures on P-256 (aws-lc-rs on
the Mac, the Secure Enclave on the phone), and SHA-256. Outside TLS, SHA-256 only names things: a
place, the pairing door, the six digits, an ask as it was shown.

### 4.1 Keys

Every key is ECDSA on P-256: it's the only kind an iPhone's Secure Enclave makes, and one kind at
both ends is one thing to check. A key's **hash** is the SHA-256 of its public key as a
SubjectPublicKeyInfo in DER (91 bytes for P-256).

| Key | Held by | Kept where | Made | Gone |
|---|---|---|---|---|
| The Mac's key | forged | Keychain, service `forge`, account `phone/mac-key`, as PKCS#8 in base64 | at the first pairing | when the last phone is removed |
| The place key | forged | Keychain, account `phone/place-key` | with the Mac's key | with it |
| The relay pass | forged | Keychain, account `phone/relay-pass`, with the address it was typed for, as it's sent to no other relay (and `phone/relay-pass-before` during a move, [§4.8](#48-moving-to-another-relay-address)) | typed by you | typed anew |
| A phone's connection key, one for each Mac | the app | the Secure Enclave. It never leaves it, is in no backup, and signs only while the phone is unlocked (`kSecAttrAccessibleWhenUnlockedThisDeviceOnly`), without Face ID: the app connects only while it's in front | at pairing | when the pairing is deleted in the app |
| A phone's answer key, one for each Mac | the app | the Secure Enclave, with `.privateKeyUsage` and `.biometryCurrentSet`: every signature needs Face ID or Touch ID, and the key is useless once a face or finger is added or removed | at pairing | with the pairing, or when the phone's biometry changes |
| The pairing secret | forged | memory only | by `forge phone pair` | at its first use, or after 2 minutes |
| A phone's door | forged and the app | `phone.toml` ([§5.1](#51-files-and-modules)); the app's Keychain | at pairing | when the phone is removed |
| The paired phones' public keys | forged | `phone.toml` | at pairing | when the phone is removed |
| The hash of the Mac's key | the app | its Keychain | read from the pairing code | with the pairing |
| Apple's keys for notifications | the hosted relay | Cloudflare secrets ([§3.9](#39-deploying)) | by Onur, at Apple | revoked at Apple |
| A phone's device token | forged | `phone.toml` | by `phone.push` | replaced, turned off, or Apple says it's gone |

On the Mac the three secrets go through `platform::secrets::Store`, as every secret Forge holds:
the Keychain for the installed Forge, files only you can read under `FORGE_HOME/secrets/` for a
development daemon. Each name after `phone/` has a `-`, which no bot's secret can have, so none is
ever a secret of a bot in a factory called `phone`. The Mac's key is a Keychain item and not a
Secure Enclave key, since that asks for a signed app, which Forge isn't yet. `phone.toml` is in
forged's folder, which a sandboxed command can't read (`platform/sandbox.rs` gives it no access at
all).

### 4.2 The connection

The Mac is the TLS server and the phone the client, in rustls 0.23 with aws-lc-rs, both of which
forged already links through reqwest. The provider is named when a config is built, never taken
from the process's default.

- **TLS 1.3 only:** `builder_with_protocol_versions(&[&rustls::version::TLS13])`. A peer that
  offers less gets no handshake.
- **Raw public keys both ways** ([RFC 7250](https://www.rfc-editor.org/rfc/rfc7250)): no
  certificate, no authority, no name, no date that runs out. Each side sends its key with
  [`AlwaysResolvesServerRawPublicKeys`](https://docs.rs/rustls/0.23.49/rustls/server/struct.AlwaysResolvesServerRawPublicKeys.html)
  or its client twin, and checks the other's with a verifier of Forge's whose
  `requires_raw_public_keys()` is true. rustls's
  [`raw_key_openssl_interop`](https://github.com/rustls/rustls/tree/main/examples) example shows the
  wiring.
- **Each side accepts one key.** The verifier compares the hash of the key it's shown with the one
  it expects, in constant time, and then lets rustls check the handshake's signature with that key
  ([`verify_tls13_signature_with_raw_key`](https://docs.rs/rustls/0.23.49/rustls/crypto/fn.verify_tls13_signature_with_raw_key.html)).
  It offers `ECDSA_NISTP256_SHA256` alone, and its TLS 1.2 check always fails. The phone expects the
  hash from the pairing code. The Mac expects, on a channel that came in by a paired phone's door,
  that phone's key, and the client's key is mandatory. Only on the pairing door does it take any
  P-256 key, and remembers which ([§4.5](#45-pairing-step-by-step)).
- **Nothing carried over between connections:** no session tickets
  (`send_tls13_tickets = 0`), no resumption (`Resumption::disabled()`), no early data. Every
  connection proves both keys anew.
- **ALPN** is `forge-phone/1` on both sides. No server name is sent (`enable_sni = false`); the
  name rustls asks for is the fixed `phone.forge.invalid` and is never checked.
- **What the relay sees of it:** the two hellos, which name nobody, and from then on ciphertext. TLS
  1.3 sends both keys encrypted, so a relay that only watches learns neither.
- **Over it** go the protocol's lines: one JSON object, then `\n`, at most 6 MiB (6,291,456 bytes)
  in either direction. A longer line ends the connection.
- **Into WebSocket messages:** whatever TLS has to send when asked, cut into pieces of at most
  65,536 bytes. A piece is no unit of anything; the receiver feeds each to TLS as it comes.
- **The end** is TLS's `close_notify`, then the WebSocket's close. A stream that stops without it is
  a failure, never an end.
- **Time:** each end gives the handshake 10 seconds from the channel's opening, and forged gives
  `session.hello` 10 more.

The outer connection, from each end to the relay, is ordinary TLS to the relay's certificate,
checked against the system's roots as reqwest's are. Nothing rests on it but keeping the pass, the
place key and the doors from the network.

### 4.3 `forge-phone`

```text
crates/forge-phone/src/
├── lib.rs        what callers use: Channel, PairingCode, the keys, the errors
├── keys.rs       PublicKey (a SubjectPublicKeyInfo), KeyHash, MacKey (PKCS#8), the Signs trait
├── tls.rs        the two rustls configs and their verifiers (§4.2)
├── channel.rs    Channel: bytes in, bytes out, lines in, lines out
├── pairing.rs    the pairing code's text, the pairing door, the six digits (§4.4, §4.5)
├── answer.rs     the bytes a phone signs for an answer (§6.2); `PublicKey::signed` checks them
├── relay.rs      routes, headers, frames, control messages, close codes, sizes (§3.3 to §3.6)
└── link.rs       feature `link`: the WebSocket to a relay with tokio, for forged and the fake phone
```

`link` has a `MacLink` with an `Outbox` that any task may send by, and a `PhoneLink` with its
`Channel` in it. Both ping, and end with a `LinkError` that says how: refused with an HTTP status,
closed with a code of [§3.6](#36-what-it-answers-when-somethings-wrong), silent, lost, or ended by
the TLS inside. When to connect again is the caller's.

**It does no I/O.** Without `link` the crate has no socket, clock or thread: bytes are handed in
and taken out. The app drives it with `URLSessionWebSocketTask` and forged with tokio, and a test
feeds one end's bytes to the other with no relay at all.

```rust
/// One TLS connection between a phone and a Mac, at either end.
pub struct Channel { /* a rustls connection and two buffers */ }

/// Whom the Mac expects on a channel.
pub enum Peer { Paired(PublicKey), Pairing }

impl Channel {
    /// The phone's end. `mac` is the hash from the pairing code.
    pub fn phone(mac: KeyHash, key: Arc<dyn Signs>) -> Result<Self, Error>;
    /// The Mac's end.
    pub fn mac(key: &MacKey, peer: Peer) -> Result<Self, Error>;
    /// The bytes of one WebSocket message from the relay.
    pub fn received(&mut self, bytes: &[u8]) -> Result<(), Error>;
    /// The next WebSocket message to send, at most 65,536 bytes; `None` when there is none.
    pub fn to_send(&mut self) -> Option<Vec<u8>>;
    /// Queue one line of the protocol. An error before the handshake is done, and `Full` when more
    /// than 16 MiB would wait to be sent with it.
    pub fn send_line(&mut self, line: &str) -> Result<(), Error>;
    /// The next whole line from the peer, without its newline. `Closed` once the peer has ended the
    /// connection as TLS does and every line was taken; while it's `None`, a socket that ends was cut.
    pub fn next_line(&mut self) -> Result<Option<String>, Error>;
    pub fn is_open(&self) -> bool;
    /// The peer's key once the handshake is done; on the pairing door, the key that asks.
    pub fn peer(&self) -> Option<PublicKey>;
    /// Start a clean end; `to_send` then gives the last bytes.
    pub fn close(&mut self);
}

/// A private key that signs without being handed over: the Secure Enclave's on a phone, a file's
/// in the tests.
pub trait Signs: Send + Sync + std::fmt::Debug {
    fn public_key(&self) -> PublicKey;
    /// An ECDSA P-256 signature over the SHA-256 of `message`, in DER.
    fn sign(&self, message: &[u8]) -> Result<Vec<u8>, SignError>;
}
```

`tls.rs` wraps a `Signs` as rustls's
[`SigningKey`](https://docs.rs/rustls/0.23.49/rustls/sign/trait.SigningKey.html), so rustls asks
the phone's Secure Enclave for the handshake's signature and the private key is never in the app's
memory. On iOS `sign` is `SecKeyCreateSignature` with `.ecdsaSignatureMessageX962SHA256`, which
hashes with SHA-256 and gives DER, the form TLS wants. `Error` has the cases a caller acts on:
`WrongKey`, `Handshake`, `NotOpen`, `LineTooLong`, `NotText`, `Full`, `Closed`, `Signing`. A line
that's `Full` wasn't taken, in whole or in part, and the channel goes on.

**Where it sits.** `forged` depends on it with `link`. The client `forge` doesn't: forged hands it
the pairing code's text, and the client only draws it. Its row in forge-rust-style's table:
`forge-phone` may depend on rustls, aws-lc-rs, sha2, serde, serde_json and thiserror, with `link`
also tokio, tokio-tungstenite, futures-util, tokio-rustls and rustls-platform-verifier (the last
two are reqwest's way of speaking TLS and of asking the system's roots), and on no crate of Forge.

**To Swift.** The app gets it through `apps/ios/phone`, a crate `forge-phone-swift` that holds only
[UniFFI](https://mozilla.github.io/uniffi-rs/latest/swift/overview.html) exports and decides
nothing. It's outside `crates/` and has a `[workspace]` of its own, because UniFFI writes `unsafe`
code and the workspace forbids it (`unsafe_code = "forbid"`, which no crate can lift for itself);
no `unsafe` is written there by hand (`unsafe_code = "deny"` there, which passes what UniFFI writes
and fails on ours). How the Swift package is built from it (sources, header and
module map from
[`uniffi-bindgen-swift`](https://mozilla.github.io/uniffi-rs/latest/swift/uniffi-bindgen-swift.html),
for the device and the simulator) is the app's spec's. What Swift sees:

```swift
final class PhoneChannel {                          // Channel::phone
    init(mac: Data, signer: PhoneSigner) throws     // mac: the 32 bytes of the Mac's key's hash
    func received(bytes: Data) throws
    func toSend() -> Data?
    func sendLine(line: String) throws
    func nextLine() throws -> String?
    func isOpen() -> Bool
    func macKey() -> Data?                          // the Mac's public key, once open
    func close()
}

protocol PhoneSigner: AnyObject, Sendable {         // Signs, which the app implements
    func publicKey() -> Data                        // SubjectPublicKeyInfo, DER
    func sign(message: Data) throws -> Data         // DER
}

struct PairingCode { var relay: String; var place: Data; var mac: Data; var secret: Data; var door: Data }
func parsePairingCode(text: String) throws -> PairingCode                                      // §4.4
func pairingDigits(mac: Data, connectionKey: Data, answerKey: Data?,
                   secret: Data) throws -> String                                              // §4.5
enum PhoneAnswer { case once, deny }
func answerMessage(mac: Data, factory: String, approval: UInt64, answer: PhoneAnswer,
                   shown: Data, requestId: String) throws -> Data                              // §6.2

enum PhoneError: Error {                            // UniFFI writes an error's cases with a capital
    case WrongKey, Handshake(String), NotOpen, LineTooLong, NotText, Full, Closed, Signing,
         BadCode(String), BadValue(String)
}

struct RelayWire { … }                              // §3.3, §3.4: phonePath, healthPath, placeHeader,
func relayWire() -> RelayWire                       // doorHeader, pingEvery, pongWithin, handshakeWithin,
                                                    // longestMessage
func closeReason(code: UInt16) -> CloseReason?      // §3.6: .door, .noMac, .again, …; nil for any other
func relayRefusal(status: UInt16) -> RelayRefusal?  // §3.6: .notFound, .slowDown, …
```

`BadValue` is a mistake of the app: a key that's none, a hash or a secret of another length, a
request's id that's no UUID. `PhoneSigner` is a
[trait Swift implements](https://mozilla.github.io/uniffi-rs/latest/foreign_traits.html); whatever
its `sign` throws is `Signing`. It's called while its channel works, so it doesn't call the channel
back. Every call returns at once, and a `PhoneChannel` may be called from any thread, one call at a time.
Nothing asynchronous crosses the border. The app's loop: on a binary message call `received`, then
take lines with `nextLine` until it gives none, then send every `toSend` as a binary message; after
`sendLine`, send every `toSend`.

### 4.4 The pairing code

The QR code holds a text, and the same text can be pasted in the app:

```text
FORGE1:<base32>
```

`1` is the code's format; the app tells you to update it when it meets another. The base32 is
RFC 4648's alphabet (`A` to `Z`, `2` to `7`), uppercase, without `=`, so the whole text is in a QR
code's alphanumeric set. It encodes these bytes and nothing after them:

| Offset | Length | What |
|---|---|---|
| 0 | 16 | the place id ([§3.2](#32-places-and-doors)) |
| 16 | 32 | the hash of the Mac's key |
| 48 | 16 | the pairing secret |
| 64 | 1 | N, the length of the relay's address: 4 to 100 |
| 65 | N | the relay's address in ASCII, lowercase: a host name, with `:port` when it isn't 443 (for `localhost` and `127.0.0.1`, which are reached by `ws`, when it's neither 443 nor 80) |

The door for pairing isn't in the code but made from the secret, which the relay never sees:

```text
pairing door = the first 16 bytes of SHA-256("forge-phone pairing door v1" ‖ 0x00 ‖ pairing secret)
```

With an address of 40 characters the text is 175 characters, a QR code of 41 modules a side at
error correction L. Drawn with half blocks, two modules to a line, and a margin, that's 23 lines
and 45 columns. The longest address makes it 49 modules: 27 lines and 53 columns.
[§5.10](#510-the-tui) says what happens in a smaller terminal.

`parsePairingCode` refuses, each with its own words: another prefix, a character outside the
alphabet, fewer bytes than 69, a length that isn't 65 + N, N outside 4 to 100, an address with
anything but small letters, digits, `-`, `.` and `:`, and an address that isn't a host name with at
most one port. One relay has one spelling, so a port that goes without saying (443), zeros in front
of a port and a dot at the end of the name are refused too.

### 4.5 Pairing, step by step

1. **You start it on the Mac:** `forge phone pair`, or `p` under Phones in the settings. The first
   time, forged makes the Mac's key and the place key, takes the relay's address (`--relay`) and
   asks for the pass, asks the relay's `/v1/health`, and connects. If the relay doesn't answer or
   refuses the pass, pairing stops there and says which. With 8 phones paired it stops too: "8
   phones are paired; remove one first".
2. **forged makes a pairing secret,** 16 random bytes, opens the pairing door at the relay, and
   gives the client the pairing code, which draws it. It's good for 120 seconds and one try. Starting
   again ends the one before.
3. **The app** reads or is given the code, makes its two keys for this Mac
   ([§4.1](#41-keys)), connects to the relay by the pairing door and makes the TLS connection. It
   accepts only the Mac whose key has the hash in the code.
4. **The app's first line** is the hello every connection starts with
   ([§5.3](#53-hello-and-versions)), with `pair`:

   ```json
   {"jsonrpc":"2.0","id":1,"method":"session.hello","params":{
     "client":"forge-ios/1.0.0","phone":1,
     "pair":{"secret":"<32 hex>","name":"iPhone 15","answer_key":"<the answer key's public key, base64 of its DER>"}}}
   ```

5. **forged checks the secret** in constant time. If it's wrong, used or late, the answer is
   `FORBIDDEN`, "this pairing code is used up or wrong; make a new one with forge phone pair", and
   that pairing is over. The channel and the door close as after a `y` (below). Which of the three it
   was isn't said.
6. **Both ends work out six digits** and show them:

   ```text
   the first 4 bytes of SHA-256("forge-phone pairing digits v1" ‖ 0x00 ‖ the Mac's key ‖
     the phone's connection key ‖ the phone's answer key ‖ pairing secret),
   as a big-endian number modulo 1,000,000, written with six digits: 483 921
   ```

   The keys are their public keys in DER, 91 bytes each. A phone with no Face ID or Touch ID set up
   has no answer key: it leaves `answer_key` out of `pair`, and nothing stands in its place here.
   The app shows the digits once its hello is sent. The Mac asks:
   `iPhone 15 asks to be paired. Does it show 483 921?   y pair   n refuse`.
7. **`y`.** forged writes the phone into `phone.toml` with a number, its name, its two public keys
   and a new door, opens that door beside the pairing door, and answers the hello:

   ```json
   {"jsonrpc":"2.0","id":1,"result":{
     "daemon_version":"0.1.0","phone":1,"min_phone":1,
     "mac":"studio","relay":"forge-relay.example.workers.dev","signed_answers":true,"number":1,
     "push":false,"paired":{"number":1,"door":"<32 hex>"}}}
   ```

   Then it ends the channel's TLS and closes the pairing door once the relay says the channel is
   closed, or after 2 seconds. Not before: with a door the relay closes the socket that came by it,
   and the answer would be lost on the way. The app connects again by its own door. forged waits up
   to 30 seconds for that first connection. If it doesn't come (the answer was lost on the way), forged
   removes the phone again and says "the phone didn't come back; start again", and the app, which
   got no answer, drops its keys and says the same. When the phone does come in, forged saves its
   `seen` in `phone.toml` before it says "paired" anywhere. So a phone without `seen` never came
   back, also when forged was restarted in those 30 seconds: at its start forged waits 30 seconds
   for each of those, counted from when its door is open, and then removes it. If removing a phone
   that didn't come back fails, forged tries again, and never reports it as done before it is.
   Only once the phone is back and saved is `forge phone pair` done:
   `Paired as phone 1.` The Mac shows a notification, "A phone was paired with Forge (phone 1)", whoever started the pairing. It holds
   the number and not the name, which is the phone's own words (`platform/notify.rs` shows no
   words from outside on a screen that may be locked).
8. **`n`, or 120 seconds without an answer:** `FORBIDDEN`, "pairing was refused on the Mac" or
   "nobody confirmed on the Mac in time", and everything about it is forgotten. The channel and the
   door close as after a `y`, so that the phone hears why. If no phone had come in by then, the door
   just closes.

**Why, for the app:** these refusals say it in the error's `data` too, so that no app has to read the
sentence.

| `data` | Message |
|---|---|
| `{"why":"bad_code"}` | "this pairing code is used up or wrong; make a new one with forge phone pair" |
| `{"why":"refused"}` | "pairing was refused on the Mac". Also when the pairing was ended there in another way |
| `{"why":"not_confirmed"}` | "nobody confirmed on the Mac in time" |

It never says more than the sentence. Any other `FORBIDDEN` at the pairing door, as for a line that's
no pairing hello, has no `data`. A word may be added, so an app shows the message for one it doesn't
know, and for an error without `data`.

**The pairing door lets one hello in.** From the first hello on, whatever the answer to it will be,
forged answers every new `open` by the pairing door with `close` and makes no `Channel` for it, also
while the door stays open for an answer to arrive. And once a hello was read, a new connection to
the relay doesn't open that door again: its `doors` holds the paired phones' doors alone.

Until step 7 the pairing channel may send that one hello and nothing else; any other line closes
it. If that channel closes before your `y`, for whatever reason (the phone lost its network, or
someone else came in by the pairing door and the relay closed the older socket), the pairing is
over: the Mac says "the phone left; start again", and a `y` after it does nothing.

**Why the first connection can be trusted.** The phone knows the Mac's key from the Mac's own
screen, so no relay can stand between them. The Mac knows the phone saw that screen, from the
secret. And the digits tie the keys the Mac is about to keep to the phone in your hand: someone who
photographed the code and was faster makes the Mac show digits your phone doesn't, since their keys
are other keys. The name is the phone's own claim, cut to 40 characters and shown without control
characters (§16.8); the digits are what you check.

### 4.6 Removing a phone

`forge phone remove <number>`, or `x` on its line in the settings and then `y`:

1. forged takes it out of `phone.toml` and writes the file. From here its keys are accepted
   nowhere.
2. forged drops its channel: the TLS state, its subscriptions, and what it was owed in answers.
3. forged sends the relay `doors` without its door, and the relay closes its socket (4403).

Steps 1 and 2 need no relay, so a relay that's away or dishonest can't keep a removed phone in. A
write the phone had sent and that forged had begun is finished; the phone doesn't hear of it. Nor
does it get the rest of a long answer that was going out. Only what the link had taken by then may
still reach it: the message it's sending, one that waits behind it, and what the WebSocket has not
written yet. That's 320 KiB at most, and beside it what the system keeps for a slow connection.

**What can't be finished is said,** by the removal itself and then by `forge phone list` until it's
done. The phone is shut out all the same:

- **The file can't be written.** The removal is refused with the reason, and forged tries again
  every second. If it restarts before that works, the file still has the phone and lets it in:
  remove it again.
- **The relay isn't connected.** It hears of it with the next `doors`. A connection may be dead for a
  while before it says so, so the relay counts as told only once the pong came of a ping that went
  out after that `doors`. That shows that `doors` reached the relay's end of the socket, not that the
  relay closed the door: Cloudflare answers pings without waking the object
  ([§3.4](#34-keepalive-reconnecting-and-two-connections-for-one-side)). While forged is connected
  this isn't said: the relay is being told.
- **The keys can't be deleted** when the last phone goes.

A number that isn't there is `NOT_FOUND`, "phone 7 isn't paired", and nothing changes.

When the last phone is removed, forged deletes the Mac's key and the place key and closes its
connection to the relay. A Forge with no paired phone connects to nothing. If the secret store
refuses, forged tries again every minute, and when it starts again: it knows by `phone.toml`, which
stays. Until a first phone was kept there is no such file. So the keys of a first pairing may be left
if forged was stopped or killed before a first phone was kept, or if deleting them failed and forged
started again before a later try worked. No phone it serves knows them, and the next first pairing
deletes them and makes new ones.

Deleting a pairing in the app deletes its keys there. The Mac lists the phone until you remove it,
with when it was last seen.

### 4.7 Changing the Mac's key

The Mac's key changes when every phone has been removed and one is paired again: a new key, a new
place key, a new place. There's no command for it, because a new key means every phone pairs again
anyway. It's what to do when the Mac or a backup of it may have been copied, and when
`forge phone list` says another Mac uses this Mac's place
([§3.4](#34-keepalive-reconnecting-and-two-connections-for-one-side)).

### 4.8 Moving to another relay address

`forge phone relay <address>` moves a Mac and its phones without pairing again. It's also how the
hosted relay leaves its `workers.dev` address.

1. forged asks for the new relay's pass, asks its `/v1/health`, and opens the same place there: the
   same place key gives the same place id, and the doors are the same. It keeps its connection to
   the old relay too. `phone.toml` gets `relay` (the new one) and `relay_before`.
2. Every answer to `session.hello` names `relay`, the address this Mac is reached at now. A phone
   that came in elsewhere keeps it and uses it from its next connection on. The Mac says it inside
   the TLS connection, so a relay can't send a phone anywhere.
3. forged leaves the old relay when every paired phone has come in through the new one, or after 30
   days. `forge phone list` names the phones that haven't moved; one that's too late pairs again.

---

## 5. forged's side

forged opens no port. It connects out to the relay, and what comes in over that connection is
served by code of its own, apart from the Unix socket's (`server.rs`), which stays as it is.

### 5.1 Files and modules

```text
crates/forged/src/
├── phone.rs            what the rest of forged calls: start, pair, remove, who's paired
└── phone/
    ├── paired.rs       phone.toml: the relay, the switch, the paired phones
    ├── keys.rs         `phone/mac-key` and `phone/place-key` in the secret store (§4.1)
    ├── leftover.rs     whether keys may be left there that no phone needs, and when to try again
    ├── pass.rs         `phone/relay-pass` there, with the relay it's for
    ├── link.rs         the connection out: its life, the doors, what goes to the relay
    ├── awake.rs        whether the Mac slept, seen from a timer that comes late by the clock
    ├── channels.rs     the open channels, each with a task that serves it (§5.2)
    ├── channels/task.rs  that task: it waits for the phone, its calls, its events and the relay
    ├── state.rs        the pairing and the paired phones behind one lock (§4.5)
    ├── state/errands.rs  what the secret store is asked, beside that lock
    ├── state/removal.rs  taking a phone out, and what goes with it (§4.6)
    ├── state/status.rs   what `phone.status` answers (§5.9)
    ├── starting.rs     a pairing that's asked for and not open yet, and why it won't start
    ├── away.rs         the phones that haven't come back yet, and those that are to be removed
    ├── here.rs         which phones are connected now
    ├── standing.rs     how this Mac stands with the relay: since when, another Mac, what's untold
    ├── tries.rs        how often connecting failed by each phone's door (§5.7)
    ├── serving.rs      one phone's channel: its TLS, its lines, how long it may take
    ├── calls.rs        the gate: hello, the list of methods, the limits on a phone's params, request ids
    ├── reads.rs        a call that was let through, handed to the handlers
    ├── writes.rs       a write done once, by its request id, and 60 a minute (§5.5, §5.7)
    ├── owed.rs         the open requests and what waits to be sent, with their limits (§5.7)
    ├── follows.rs      the subscriptions (§5.6)
    ├── pieces.rs       what bots are writing, joined to four lines a second (§5.6)
    ├── pairing.rs      an open pairing: the secret, the wait, the digits, your answer
    ├── answers.rs      what a phone may answer, an ask's `shown`, the signature's check
    ├── compat.rs       the phone surface's older versions (with R12)
    └── push.rs         when a phone is notified, and the request to the gateway
```

`phone.toml` sits in forged's folder beside `me.toml` (§14.4), mode `0600`, and is read and written
by forged alone:

```toml
relay = "forge-relay.example.workers.dev"
signed_answers = true          # §6.1
next = 3                       # the next phone's number; a number is never given twice

[[phone]]
number = 1
name = "iPhone 15"
key = "<the connection key's public key, base64 of its DER>"
answer_key = "<the answer key's public key, base64 of its DER>"    # absent: it can't sign
door = "<32 hex>"
paired = 2026-12-24T10:20:00Z
seen = 2026-12-24T18:02:11Z    # absent: it never came back after its pairing (§4.5, step 7)
push = { token = "<hex>", environment = "production" }    # absent: no notifications
```

During a move it also has `relay_before` and `moved` ([§4.8](#48-moving-to-another-relay-address)).
A file that doesn't read keeps forged from serving phones, and from nothing else; it says so in its
log and in `forge phone list`.

### 5.2 The connection out

- **One task owns the socket** to the relay (two during a move). The daemon's background set owns
  the task and its cancellation token ends it. It runs only while a phone is paired or a pairing is
  open.
- **It's made by `forge-phone`'s `link`,** tokio-tungstenite over rustls. Like reqwest's
  connections it's a socket a library opens itself, which the lock of ADR 34 leaves out.
- **On connecting** forged sends `doors`. For each `open` from the relay it makes a
  `Channel::mac`, expecting the key of the phone whose door it is, or any key on the pairing door,
  and a task that serves it (`channels.rs`). It ends with its channel, with its phone's removal, with
  the connection and with forged. Bytes for the relay go through one bounded queue, so a slow relay
  slows the phones' tasks and not forged. The queue holds one message, and the tasks get their turn
  in the order they came, so a long answer lets the others' in between. A phone's task puts all its
  channel has to send in that queue before it gives the channel the next line, so no more than one
  line waits there. If `send_line` is still `Full`, that's a bug: forged logs it, drops the channel
  and tells the relay `close`. It never leaves the line out and goes on, as the phone couldn't tell
  that an answer or an event is missing. The phone connects again and asks for what it missed.
- **What a phone sends while 16 of its requests are open** waits, up to 256 messages of the relay
  ([§5.7](#57-limits-for-each-phone)). Below that its calls are worked on side by side, and answers
  go out before events. The secret store is asked without holding what the phones
  share, so a Keychain that waits for you holds up only what needs its answer.
- **Sleep, a changed network, a restart.** A pong that doesn't come, or a timer that fires late,
  ends the connection, and forged connects again
  ([§3.4](#34-keepalive-reconnecting-and-two-connections-for-one-side)). After a restart forged
  connects as soon as it has read `phone.toml`. `daemon.restart { drain }` lets the old forged end
  each channel with `close_notify` and close its socket before the new one connects. It does so once
  the runs are done or their time is up, and phones can read until then. It gives the phones 2
  seconds for it and the whole 5; what isn't sent by then is cut. A phone you remove in that time is
  cut off as ever ([§4.6](#46-removing-a-phone)). A clock that's set forward by more
  than 10 seconds looks like sleep and costs a new connection.
- **Nothing of a channel outlives its connection.** Each new connection to the relay means a new
  TLS connection for every phone. An answer a phone was owed is lost with the old one: it asks
  again, events come back with `since_seq`, and a write sent twice is done once
  ([§5.5](#55-a-write-is-done-once)).
- **While no relay answers** forged keeps trying, and `forge phone list` says since when.
- **Power.** While a run waits on an ask a phone may answer and a phone is paired, forged holds
  the Mac awake with `caffeinate -s`, which holds only on mains power. Without it a notification
  would lead to a Mac that went to sleep meanwhile. On battery the Mac sleeps as before and the ask
  waits. §14.1 has such a rule for a run that works (`caffeinate -i`); no code holds either yet, so
  this is built with it, in `platform`. Onur said yes to it ([§16](#16-settled-questions)).
- **An `open` by a door forged doesn't know,** which only a relay that errs or lies sends, is
  answered with `close`.

### 5.3 Hello and versions

A phone's first line is `session.hello` with its own params: `client` (`forge-ios/<version>`),
`phone` (the phone surface's version the app speaks), and `pair` only when pairing
([§4.5](#45-pairing-step-by-step)). It has no `protocol`. One that names a bot's `session` is
refused with `FORBIDDEN`, "a phone can't be a bot's session". The answer:

| Field | |
|---|---|
| `daemon_version` | as today |
| `phone` | the version forged speaks on this connection: the app's |
| `min_phone` | the oldest version this forged serves |
| `mac` | the Mac's host name without `.local`, to show |
| `relay` | the address this Mac is reached at now ([§4.8](#48-moving-to-another-relay-address)) |
| `signed_answers` | whether this Mac takes the signed answers of [§6.1](#61-what-it-may-answer) |
| `number` | this phone's number on the Mac |
| `push` | whether forged holds a device token for this phone ([§9.4](#94-phonepush)) |
| `paired` | only at pairing: `{ number, door }` |

`forge_proto::phone` has these types, `PHONE_VERSION: u32 = 1` and `MIN_PHONE_VERSION: u32 = 1`.

**When they can't speak** the answer is `VERSION_MISMATCH` and says which of the two to update, in
`data` and in words the app shows:

| The app's `phone` | `data` | Message |
|---|---|---|
| below `MIN_PHONE_VERSION` | `{"update":"app","phone":<forged's>,"min_phone":<forged's>}` | "this app is too old for the Forge on your Mac; update the app" |
| above `PHONE_VERSION` | `{"update":"mac", …}` | "the Forge on your Mac is older than this app; update Forge on the Mac" |

**Until others use the app** (I12 of its spec) nothing is promised: one person builds both sides, so
forged serves one version, `MIN_PHONE_VERSION == PHONE_VERSION`, and refuses any other with the
words above. A change that can't be added makes both one more, with fixtures of its own in place of
the version's before. `phone/compat.rs` doesn't exist yet. Points 1, 2 and 5 below hold from the
first step that serves a phone, 3 and 4 from I12 on.

**How 12 months are kept,** from I12 on. Today a forged serves the last few protocol versions at most
(`MIN_PROTOCOL_VERSION` to `PROTOCOL_VERSION`), which works because the TUI ships with it. An app
doesn't, so:

1. **The phone surface is frozen within a version:** the params and results of the methods of
   [§5.4](#54-what-a-phone-may-call), the `event` and `run.delta` notifications, every shape inside
   them (an ask, a message, a run, a card), and the error codes. A field or a kind may be added;
   none is removed, renamed or given another meaning. These are `forge-proto`'s own types, which the
   TUI shares, so from the first release that serves phones the rule binds them, also when
   `PROTOCOL_VERSION` rises for the Mac's clients.
2. **Fixtures prove it.** `crates/forge-proto/tests/phone/v1/` holds one recorded params and one
   result for each method of the list, one of each event kind a phone is sent, one ask of each
   kind, and each error. A test (`tests/phone.rs`) reads every fixture with today's types, writes it
   again, and fails unless each field of the fixture is there again with the same value. It fails
   too on a file it has no type for, and on a method, a kind or an error without a file. An event's
   data has no type for most kinds, so forged's scenarios hold each event they're sent against the
   fixtures of its kind: one has the same fields, no more and no fewer, and what each field holds,
   null too, is in one of them. What a step adds to a line, as R9 did `signed` and `shown`, gets its
   fixtures with it. Fixtures are added and never edited.
3. **A change that can't be added** makes `PHONE_VERSION` one more. forged goes on serving the
   earlier ones: `phone/compat.rs` rewrites what leaves forged for a phone of an older version, and
   what comes from one, and that version's fixtures are run through it.
4. **`MIN_PHONE_VERSION` rises** no sooner than 12 months after the first Forge release that spoke
   the next version. `forge-proto/src/phone.rs` has the table of versions with those dates.
5. **The app** speaks one version and reads what it doesn't know as something new (its spec). So a
   kind of ask added within a version reaches an app that can't show it, and the app says to answer
   on the Mac.

`PROTOCOL_VERSION` stays the affair of the Mac's clients, and a phone never sends or sees it. It
and `MIN_PROTOCOL_VERSION` went to 33 with asks of kind `question` ([§7](#7-ask_you)), which an
older TUI can't read. How a run, a bot and a card stands (`standing`) made `PROTOCOL_VERSION` 34, and
whether a tainted run wrote a card (`tainted`) 35. Two things made it 36: `phone.pair.*`,
`phone.status` and `phone.remove`, which an older forged doesn't know, and how the ask a message is
about ended (`ended`, on the message in `channel.history` and in the ask's own last event). The setting for
how many bots work at once made it 37. Both went to 38 with asks of kind `plan` and `project_change`,
which an older TUI can't read. `phone.set` made `PROTOCOL_VERSION` 42, and asks of kind `read_code` made
both 44; what made those between is said beside it. A phone gets `ended` too, and one that doesn't know
it reads the message as before.

### 5.4 What a phone may call

**The list is `forge_proto::phone`,** `READS` and `WRITES`: the methods the app's spec names (its §3), and
for the page that shows your limits `usage.limits` and `settings.get`, which holds whether work goes on
by itself after one and nothing else. `image.get`, `image.put` and `phone.push` join it with the step
that builds each ([§12](#12-milestones)), and any other method with the card that shows it on the
phone. Whoever adds one adds it to the test beside the list too.

**Factory pause (card #330).** A paired phone or Mac may read `factory.work_state` and write
`factory.pause` or `factory.resume`, before the apps add their menu items. All three require an
explicit nonempty `factory`, refuse unknown fields, and return `{ paused_at_ms }` (null while
not paused). Writes take the usual `request_id`; retrying an old pause after a newer resume
returns its saved answer and never pauses again. No signed approval is needed: this is the
person's work switch, not an answer to a bot's ask. A bot's session is always refused. The
pause is durable, applies to every run-start path, and never discards a message (spec §7.3.1).

**Every line from a phone goes through `phone/calls.rs`, in this order:**

1. Before a hello was answered, only `session.hello` is read (`HELLO_REQUIRED` else, as today).
2. `forge_proto::phone::access` says whether the method reads or writes, or the answer is
   `FORBIDDEN`, "a phone can't call `<method>`". It knows the methods on the list and no others, so
   one added later is refused before anyone thinks of it. A test beside the list walks
   `forge_proto::method::ALL`, every method's name, and another asserts that each name not on the
   list is refused on a phone's channel.
3. The limits on that method's params for a phone (below, [§6](#6-answers-from-a-phone),
   [§8](#8-pictures)).
4. For a write, its `request_id` ([§5.5](#55-a-write-is-done-once)).
5. `rpc::handle`, which today has no notion of who calls, gets one:
   `enum Caller { Mac, Phone(u32) }`, with the phone's number. The Unix socket passes `Caller::Mac`.
   The handlers that record or limit by it take it: `chat::post`, a run's cancel,
   `approvals::resolve`, a question's answer, a picture's put. A comment on a card is
   `channel.post` in `#12`: `card.comment` is gone since ADR 46, and refused like any name that
   isn't on the list.

**Limits on params:**

- `channel.post`: the text as on the Mac (100,000 characters) and up to 4 pictures
  ([§8.3](#83-on-messages)). Text that starts with `/` or `!` is text. Slash commands and the `!`
  shell are the TUI's own, `rpc/chat.rs` gives such text no meaning today, and a test keeps it so
  for a phone. A line that begins with `:model` isn't text: it chooses what a bot or the factory
  runs with. From a phone it's `FORBIDDEN`, "a phone can't choose a model; do that on the Mac".
- An answer whose line would pass 6 MiB isn't sent; the phone gets `TOO_LONG` (10), "the answer is too
  long for a phone; ask for less", and asks for fewer (`channel.history`'s `limit`). Nothing else is
  answered with that code.
- Every factory registered on this Mac can be named; `factory.list` shows them.

**Results (card #329).** `result.list` takes `{ factory, limit? }`; `factory` is required, not
inferred from another open view. It returns the Mac's `ResultInfo` shape (redacted words, taint
mark, card/project/bot/run, time, tried, and which picture sides), never local paths. Filtering
precedes `limit` (at most 200): only a completed run's result on a card already in Done, without
a pending Done ask. Work still waiting for your yes is not in Results.

`result.picture` takes `{ factory, card, side, offset?, sha256? }`. It reads only that factory's
stored result picture, never a file or another kind of picture. It is available only from a
completed run, on a card in Done or one with a current pending Done ask (the before/after preview).
A missing or unavailable result/side is `NOT_FOUND`. Unknown fields (including paths and picture
ids), a missing factory, and invalid offsets are refused. Each reply is
`{ mime_type, offset, total, sha256, data }`: base64 of at most **192 KiB** of raw bytes, at most
**2 MiB** in all. Start at offset zero; later offsets are multiples of 196608 below `total`,
with the first reply's `sha256`. A missing continuation hash is `INVALID_PARAMS`; a different
hash is `CONFLICT`, "this result picture changed; read it again". This bounds every reply far
below 6 MiB without truncating an image. Every stored result already fits 2 MiB, so no reduced
copy is needed to fit the phone limit. The app joins only matching pieces and verifies the whole
hash before showing a picture. It discards partial reads on an error. No path from the original
file is returned, and `result.shown` is still not an event sent to a phone.

These are additions within phone version 1: an older phone keeps its existing calls and asks;
it doesn't gain a Done answer until its app knows that signed kind. Local socket result calls
are unchanged (whole `ToolImage` pictures); bots still cannot call either method.

**What that leaves out, plainly.** A phone can't change a bot, a permission, a routine, a secret, a
project or the trust in factory files; can't start a workflow; can't read a file, git, memory or
the event log; can't pair or remove a phone. It can write to a bot, and a message from a phone is
yours: the bot then does what it may do when you ask.

### 5.5 A write is done once

Each write carries `request_id` in its params: a UUID as 36 lowercase characters. That's
`factory.pause`, `factory.resume`, `channel.post`, `run.cancel`, `approval.resolve` and `question.answer` now, and `image.put` and
`phone.push` with the steps that build them. The app makes one for each thing a person does, and sends the same one when it sends that again.

- Without one, or with one that's no UUID, the answer is an error: "a phone's write needs a
  request_id".
- forged takes it out of the params before the handler reads them, as the handlers' types refuse
  fields they don't know.
- Before the handler runs, forged writes `(phone, request_id, digest, started)` into
  `phone_requests` in that factory's database, where `digest` is the SHA-256 of the method and the
  remaining params. After it, the result is kept in the row. A handler that refuses the write has
  stored nothing, and the row is removed. One that Forge fails at (`INTERNAL`) may be half done, a
  stop's message kept and its runs going on, say: the row stays without a result. So whatever fails
  after a handler's first commit is `INTERNAL`, never a refusal.
- **The same id again:** with the same digest and a kept result, the phone gets that result and
  nothing is done. While the first is still being done, the second waits for it. With another
  digest: `CONFLICT`, "this request_id was used for another request". With a row that has no
  result, because forged stopped in between or failed at it: `CONFLICT`, "Forge stopped or failed
  while it did this; look whether it was done before you send it again". The unknown outcome is
  shown, not guessed (§16.4).
- Rows are kept 7 days. `phone.push` has no factory and sets one value, so sending it twice
  changes nothing; its id is checked and not kept.

### 5.6 Events

`session.subscribe { factory, since_seq, deltas }` works as on the Mac: what was missed is
replayed, then events come as they happen. A phone is sent the `event` notifications whose kind
starts with `message.`, `run.`, `approval.`, `card.`, `channel.`, `routine.` or `artifact.`, and
`factory.loaded`, `factory.paused`, `factory.resumed`, `project.made`, `project.changed` and `project.deleted`: what the methods of the list let it read
anyway. It isn't sent `memory.`, `git.`, `mcp.`, `note.`, `setup.`, `workflow.`, `factory.trusted`, any
other kind of `project.`, or any kind outside those seven groups, a later one included. Each is as a
client on the Mac gets it. A second subscription to a factory takes the place of the first.

**Of a project** an event says its name, its folder's name and, when it's made, whether it's the main
one; when it's deleted, its name alone. All of that is in `project.list`, which has the rest too. The kinds are sent by their whole
names: a log from before 25 December 2026 has others, and `project.linked` holds a folder's path.

The next event is taken only when nothing waits to be sent, so a phone that reads slowly has its
events wait in the log, and gets each of them. A log that can't be read closes the channel.

With `deltas: true` a phone gets `run.delta` too. forged joins the pieces of one run and one reply
and sends at most four lines a second for a run: every line from the Mac is a message the relay is
paid for ([§3.12](#312-cost)), and nobody reads faster.

### 5.7 Limits for each phone

| What | Limit | Past it |
|---|---|---|
| A line, either way | 6 MiB | the connection ends |
| What waits to be sent in its channel | 16 MiB | the channel is closed ([§5.2](#52-the-connection-out)) |
| What it sent and forged hasn't read | 256 messages, 16 MiB at most | the channel is closed |
| Connections | one; the newer wins | the older channel is closed |
| Requests whose answer isn't with the link yet, refused ones too | 16 | forged reads no further line until one is answered |
| `image.put` and `image.get` being done | 2 | the others wait their turn |
| Writes | 60 a minute, of which `image.put` 20 | `TOO_MANY` (a new error code, 9): "too many requests; wait a minute" |
| `image.get` of a `whole` picture | 60 a minute | `TOO_MANY` |
| Subscriptions | one for each factory, and as far behind as a client on the Mac may be | as on the Mac's socket |
| Silence | 60 seconds without a line | the channel is closed (4408). The app sends `session.ping` every 20 seconds while it's in front, and forged answers each at once |
| The handshake, then the hello | 10 seconds each | the channel is closed |
| Handshakes that fail by one phone's door | none: the door stays open, so nobody who has it can lock its phone out | each is counted, and the log has a limit for them ([§5.8](#58-whats-written-down)); from 10 in 24 hours `forge phone list` says so |

**What counts as failed** is a channel by a paired phone's door that ends before the key is proven:
a wrong key, broken TLS, 10 seconds passed, the other end left, or a newer connection took its
place. forged stopping, the Mac's own connection lost or asleep, a removed phone and the pairing
door don't count. forged counts them by the hour, in memory alone, and a day is this hour and the
23 before it. The same at the pairing door, with any key, is counted apart, for the log's limit alone;
a pairing that ended meanwhile doesn't count there.

### 5.8 What's written down

**forged's log** gets, at `info`: a phone paired or removed (number, name), the relay connected or
lost (address, the close's word), a phone connected or left (number), a method refused (number,
method), a handshake that failed (number, or `pairing`), a notification sent or refused (number,
kind, the gateway's word). Never a key, a secret, a door, the pass, a device token, the pairing
code, the digits, or the text of a message, a question or an answer.

Handshakes that fail by one phone's door are logged one by one up to 10 in an hour, and then only
when their number has doubled, with the number: whoever has a copied door can't fill the log. Those at
the pairing door have the same limit and a count of their own, which goes on from one pairing to the
next. Any key counts as proven there, so a channel by it that breaks after its handshake (broken TLS,
10 seconds passed, too much sent) has that limit too, with a third count. A paired phone's channel
that breaks once its key is proven has a line each time: nobody else can prove it.

**A phone's acts are told from the Mac's** where one may want to know later. The events of a
phone's write (`message.posted`, `run.cancelled`, `approval.resolved`) carry
`"via": {"phone": <number>}` in their data; without it, it was done on the Mac, or by Forge: what
Forge says to it, or the runs that end with the one you stopped, have none. A message on a card
answers "not done" to an open ask whether that card is, from a phone as from the Mac (§8.4), and
that answer has `via` too. The log on the
factory page ends such a line with `· from iPhone 15`. An approval's row keeps `via` too, with the
signature where there is one ([§6.2](#62-the-signature)). A message in the chat isn't marked: one
from your phone is yours.

### 5.9 The CLI

```text
forge phone pair [--relay <address>]     pair a phone (§4.5)
forge phone list                         the relay, the switch, the paired phones
forge phone remove <number>              remove one (§4.6)
forge phone relay <address>              move to another relay (§4.8)
forge phone answers <on|off>             the switch of §6.1
```

The last two aren't in ADR 42 ([§14](#14-what-this-adds-to-adr-42)).

```text
$ forge phone pair
Scan this with the Forge app, or paste the line under it. Good for 2 minutes.

  <the QR code>

FORGE1:AEBAGBAFAYDQQCIKBMGA2DQPCAIREEYUCULBOGA…

Waiting for a phone…
iPhone 15 asks to be paired. Does it show 483 921? [y/N] y
Paired as phone 1.

$ forge phone list
relay    forge-relay.example.workers.dev · connected
answers  on · phones may answer permission, budget, run start and gate asks

  1  iPhone 15   paired dec 24   here now
  2  iPad        paired jan 2    seen jan 3 18:02

$ forge phone remove 2
Removed phone 2 (iPad).

$ forge phone answers off
Phones can't answer permission, budget, run start and gate asks.
They can still answer mentions and questions.

$ forge phone answers on
Phones may answer permission, budget, run start and gate asks, after Face ID.
```

`answers` is the switch of [§6.1](#61-what-it-may-answer); off, its line is `off · phones can't answer
permission, budget, run start and gate asks`. The command says the same when it was so already. It's kept
when the last phone goes. Before a first phone was paired there's nothing to switch: the list has no such
line, and the command is refused with "No phone is paired. Pair one with forge phone pair." A phone that's
connected is told of a change in its next hello, and forged goes by it at once.

`seen` is when a phone last came in. While the relay doesn't answer its line says since when, and
the row under it why. Under the phones the list says that another Mac uses this Mac's place, with
when that was last seen, and what a removal still has to do ([§4.6](#46-removing-a-phone)). That
another Mac was there is forgotten when the last phone goes and when forged restarts. From 10 failed
handshakes by one phone's door in 24 hours it says how many and when the last was, also after the
phone came in. These are forgotten when forged restarts.

```text
$ forge phone list
relay    forge-relay.example.workers.dev · connected
answers  on · phones may answer permission, budget, run start and gate asks

  1  iPhone 15   paired dec 24   here now
  2  iPad        paired jan 2    seen jan 3 18:02

Connecting as phone 2 failed 12 times in 24 hours, last tried yesterday 17:45.
This can be the phone's own network, or someone else, who can't get in without
the phone's key. If it goes on where the network is good, remove the phone and
pair it again: that closes the old way in.
```

Each phone gets its notifications there with the step that builds them.

When its output isn't a terminal, `pair` prints the code's line alone and reads the `y` from its
input, which is how the tests and the fake phone use it. With no relay kept and no `--relay`, it
says "no relay yet; name one with forge phone pair --relay <address>". The client draws the QR code with the
`qrcode` crate from the text forged gives it.

**The QR code is drawn only if the whole page fits,** as one whose top is out of view can't be
scanned. The page is the first sentence, the QR code, the code's text, `Waiting for a phone…`, the
three blank rows between them and the cursor's row, with the sentence and the text counted as they
wrap. With an address of 40 characters that's 32 rows at 80 columns. In a smaller window the text
stands alone, with the size that would do: the window's columns, or the QR code's if it's wider,
and the rows the page needs at that width. A terminal that doesn't say its size gets no such line.

```text
$ forge phone pair
Paste this in the Forge app. Good for 2 minutes.

FORGE1:AEBAGBAFAYDQQCIKBMGA2DQPCAIREEYUCULBOGA…

For a QR code, run it again in a window of 80×32 or more.

Waiting for a phone…
```

**The methods behind them** are a new group on the Mac's socket, yours alone:

| Method | |
|---|---|
| `phone.status` | `{ relay, connection, another_mac_ms, signed_answers, phones, unfinished }`: the relay and how the connection is, the switch, the phones, what a removal still has to do. No key and no door |
| `phone.pair.start { relay?, pass? }` | opens a pairing; gives `{ pairing, code, expires_ms }`. Without a kept pass it says that one is needed, and the client asks for it without showing it |
| `phone.pair.wait { pairing }` | answers when a phone has shown the secret: `{ name, digits }`; or that the time is up |
| `phone.pair.confirm { pairing, yes }` | your answer; gives `{ number }` |
| `phone.pair.cancel { pairing }` | ends the pairing |
| `phone.remove { number }` | gives `{ name, unfinished }`, once the keys went with the last phone or after 10 seconds |
| `phone.set { signed_answers }` | turns the switch. `relay` and `pass` join it with the step that moves a Mac to another relay ([§4.8](#48-moving-to-another-relay-address)) |

**`pairing` is the pairing's id:** 16 random bytes as hex, new at each start, and made neither of
the code nor of the digits. Without it your `y` would go to whichever phone asks at that moment. If
one terminal shows a phone's digits and another starts again, a second phone may ask by then, and
the `y` typed in the first terminal would pair it with nobody having compared its digits. The digits
can't be the id, as there are only a million: keys can be tried until they match. With an id that
isn't the open pairing's, `wait`, `confirm` and `cancel` change nothing and say only "this pairing
is over". Starting again takes no id: it ends the one before
([§4.5](#45-pairing-step-by-step)).

They're refused on a phone's channel (not on its list) and on a bot's session, which may call only
`tool.list` and `tool.call` (`server.rs`). A bot's command can't run `forge phone …` either: a line
that names `forge` is refused unless it's `forge browser …` (`forge_core::browser::is_forge`).
`phone.push` is the other way round: a phone's own, refused on the Mac's socket.

### 5.10 The TUI

Settings gets a part **Phones**. It shows, as every screen does (ADR 38); what it lets you do by a
key are acts of your own, like answering an ask or giving a secret its value: a bot must never be
able to do them, so they can't be asked of one from the prompt under the page.

```text
Phones
  relay      forge-relay.example.workers.dev · connected
  answers    a phone may say yes or no to permission, budget, run start and gate asks     on
  1          iPhone 15     paired dec 24     here now
  2          iPad          paired jan 2      seen jan 3 18:02
```

| Key | On | Does |
|---|---|---|
| `p` | any line of Phones | opens the pairing |
| `x`, then `y` | a phone's line | removes it |
| `⏎` | the answers line | switches it |

**The pairing** is a dialog over the page: the QR code, the code's text under it, and how long it's
still good. When a phone asks, the dialog shows its name and the six digits with `y pair` and
`n refuse`. A terminal with too few lines or columns for the QR code at the size this code needs
([§4.4](#44-the-pairing-code)), beside the dialog's own lines, shows the text alone, with a line saying that a taller window
shows the QR code; `c` copies the text. Without a kept pass the dialog asks for it first, hidden as
a secret's value is.

Settings never shows the pass, a door or a key.

---

## 6. Answers from a phone

### 6.1 What it may answer

Settled by Onur on 2026-12-24 (ADR 42). forged refuses the rest whatever the app sends.

| The ask's kind | From a phone |
|---|---|
| `mention` | `approval.resolve` with `once` or `deny` |
| `question` | `question.answer` ([§7.3](#73-answering)) |
| `permission`, `budget`, `run_start`, `gate` | `approval.resolve` with `once` or `deny`, signed after Face ID ([§6.2](#62-the-signature)), while the Mac's switch is on |
| `done` | `approval.resolve` with `once`, signed after Face ID while that same switch is on. A no goes in the card's chat (`channel.post`); `deny` here is `FORBIDDEN`, "say what's missing in the card's chat". |
| `trust`, `proposal`, `skill_change`, `mcp_tools`, `brief`, `term`, `decision`, `read_code`, and any kind added later | shown. `FORBIDDEN`, "answer this on the Mac" |

Refused for every kind:

- an answer that keeps a rule (`run`, `mac`, `team`): `FORBIDDEN`, "a phone answers once or deny;
  keep a rule on the Mac";
- an edited command (`command` in the params): `FORBIDDEN`, "a phone can't edit a command".

Refused for both signed rows: `words` with an answer, `FORBIDDEN`, "a phone's answer takes no words; say
why on the Mac". The bot would read them, and they aren't in what the phone signs.

**The switch** is `signed_answers` in `phone.toml`, on unless you turn it off with
`forge phone answers off` or in the settings. Off, both signed rows are answered like the Mac-only row:
`FORBIDDEN`, "this Mac takes that answer on the Mac only". The hello tells the app
([§5.3](#53-hello-and-versions)), so it shows those asks without the buttons.

`rpc/approvals.rs` already keeps some kinds to `once` and `deny` for everyone (`yes_no`). The
phone's limits are checked before it, in `phone/answers.rs`, and hold whatever the Mac's clients
are allowed.

### 6.2 The signature

forged can't see Face ID. What it can check is a signature by a key that iOS lets sign only after
Face ID: the phone's answer key ([§4.1](#41-keys)), whose public half forged got at pairing and
takes at no other time.

**What forged sends.** To a phone, each pending ask of the signed kinds in `approval.list` and
`approval.get` carries `shown`, 64 hex characters:

```text
shown = SHA-256("forge-phone ask v1" ‖ 0x00 ‖ the JSON of
        {"factory":…, "id":…, "run":…, "requested_by":…, "channel":…, "ask":…})
```

An ask that isn't sent whole has no `shown`, and so can't be answered from a phone: a write or a
card's changed description whose diff leaves lines out (`more` over 0), or a write whose diff isn't
there at all. A card's text and a comment are always sent whole. A `done` ask with a branch that
isn't brought in by pull request and lacks `comes_in` has no `shown` either: forged couldn't say
what a yes would bring in. The hash covers the same Done description the Mac gets, including
`tainted`, `missed`, and the branch's arrival description. What you approve on a phone is what
you could read there. After settling the card's copy, forged checks the verified hash against the
live description again. Folder/check settings and copy/arrival checkout changes are held
consistent through acceptance; any intervening store write refuses the answer before approval,
arrival or dependent work is recorded. Arrival still rechecks Git changes made outside forged.
`shown` is there while the switch is off too.

The JSON is forged's own writing of those six fields, in that order, as this phone's version gets
them and with what forged takes out of text as secrets at that moment. The app never works `shown`
out. It shows the ask it was sent and hands `shown` back.

**What the phone signs.** The bytes come from `forge-phone` (`answerMessage`), so both ends build
them with the same code:

```text
"forge-phone answer v1" ‖ 0x00
‖ the hash of the Mac's key            32 bytes
‖ the length of the factory's id       2 bytes, big-endian
‖ the factory's id                     UTF-8
‖ the approval's id                    8 bytes, big-endian
‖ the answer                           1 byte: 0x01 once, 0x00 deny
‖ shown                                32 bytes
‖ request_id                           16 bytes, the UUID
```

The signature is ECDSA on P-256 over the SHA-256 of those bytes, in DER: on iOS
`SecKeyCreateSignature` with `.ecdsaSignatureMessageX962SHA256` and the answer key, which is what
brings up Face ID. The request:

```json
{"jsonrpc":"2.0","id":41,"method":"approval.resolve","params":{
  "factory":"acme","id":812,"answer":"once","request_id":"0193e0c2-7d4b-7a10-9c3e-5b1f0a6d2e77",
  "signed":{"shown":"<64 hex>","signature":"<base64 of the DER>"}}}
```

`signed` is a phone's field: `rpc/approvals/to_phone.rs` takes it out of the params, as `request_id`
is taken out, before `rpc/approvals.rs` reads them, whose type refuses fields it doesn't know. On
the Mac's socket it stays unknown and refused.

**What forged checks,** in this order, each with a test of its refusal:

1. The kind's row in [§6.1](#61-what-it-may-answer), the answer, no edited command, the switch.
2. This phone has an answer key: else `FORBIDDEN`, "this phone has no answer key; answer on the
   Mac". And `signed` is there: else `FORBIDDEN`, "this answer needs Face ID on the phone".
3. The ask is pending: else today's `CONFLICT`, "approval 812 is already approved". And it's sent
   whole: else `FORBIDDEN`, "a phone isn't shown all of this ask; answer it on the Mac".
4. `shown`, worked out now for the ask as forged would send it to this phone now, equals the one
   in the request: else `CONFLICT`, "the ask changed since it was shown; look again".
5. The signature holds for the bytes forged builds from its own values (its key's hash, this
   factory, this id, the answer in the params, its `shown`, the `request_id`) under this phone's
   answer key in `phone.toml`: else `FORBIDDEN`, "the answer's signature doesn't match". Without its
   own key at hand forged can't tell: `CONFLICT`, "this Mac's keys aren't at hand; try again".
6. It resolves the ask as `once` or `deny` from the Mac would, in one transaction with the check of
   3, and keeps `via` on the approval: the phone's number, `shown` and the signature.

**A replay** does nothing. The same line again has the same `request_id` and gets the kept result
([§5.5](#55-a-write-is-done-once)). The signature put on another ask, factory, Mac or answer fails
at 5, since each is in the bytes. Once the ask is answered, 3 refuses. An approval's id is given
once in a factory's database.

**A changed ask** is refused at 4: a command edited on the Mac meanwhile (`approval.edited`), or a
secret forged learned since, which changes what's shown.

**What it doesn't prove:** that a person read the ask. It proves that this phone's Secure Enclave
signed these bytes after a face or finger it knows. If the phone's biometry changes, the key is
gone and the app says to answer on the Mac or pair again.

---

## 7. `ask_you`

Today a bot can ask another bot (`ask_bot`, `tools/questions.rs`) and can ask for a permission. It
has no way to ask a person something and wait for the answer.

### 7.1 The tool

What the model is given, in `tools/questions/you.rs`:

```json
{
  "name": "ask_you",
  "description": "Ask the person a question and wait for their answer. Use it for a decision that is theirs and that you can't go on without, not for what you can find out yourself or what another bot knows (ask_bot). Give up to four choices when the answer is one of a few; they can always answer in their own words instead. Your run waits until they answer, which can take hours.",
  "inputSchema": {
    "type": "object",
    "additionalProperties": false,
    "required": ["about", "question"],
    "properties": {
      "about": { "type": "string", "description": "What the question is about, in a few words for a list, such as \"which mock to build\". At most 60 characters." },
      "question": { "type": "string", "description": "The question, with what they need to know to decide. At most 2000 characters." },
      "choices": { "type": "array", "maxItems": 4, "items": { "type": "string" }, "description": "Up to four answers to pick from, each at most 80 characters. Leave it out for an open question." }
    }
  }
}
```

Every bot has it, as every bot has `ask_bot`. A run that answers another bot's question doesn't:
its tools stay `ANSWER_ONLY`. `Tool::ALL` grows from 21 to 24, with the two tools of
[§8.5](#85-bots-and-pictures).

### 7.2 The ask

- **On the wire** it's a new kind of `Ask`:
  `{"kind":"question","about":…,"question":…,"choices":[…],"tainted":false}`, with
  `ApprovalKind::Question` (`question`). An answered one carries the answer in a new field of
  `ApprovalInfo`, `said`: `{"choice":2}` or `{"text":"…"}`.
- **The run waits** as for any ask: its state is `waiting`, with a new reason `you`
  (`WaitReason::You`); `question` stays the reason for another bot's answer. The tool's call is
  held as a permission ask's is (`Settled::Asked`), and Forge's notice in the run's channel says
  that the bot asks, and later that you answered, as for other asks.
- **Its states** are an approval's: `pending`, then `approved` when you answer, or `expired` when
  the run stops first. There's no `deny`: not answering is cancelling the run, or saying so in
  words.
- **A tainted run may ask,** and its ask says so (`tainted`). A question changes nothing by itself,
  and a bot that read a web page must still be able to ask. But the question's words may then come
  from what it read, so the card and the app say above the choices: "This run has read content from
  outside. Don't answer with a secret."
- **A run a routine or a workflow started may ask** and waits like any other. It's among the asks
  the Mac's notifier tells of today (`notifier.rs`), and a phone is notified
  ([§9.3](#93-when-one-is-sent)). Nothing runs out: the run holds until you answer or cancel it.

### 7.3 Answering

`question.answer { factory, id, choice | text }` with exactly one of `choice` (1 to the number of
choices) and `text` (your words, at most 4,000 characters). It gives `{}`.

| When | Answer |
|---|---|
| Both, or neither | invalid: "answer with a choice or with words, not both" |
| A choice the question doesn't have | invalid: "question 812 has no choice 5" |
| Not a question | invalid: "approval 812 isn't a question; resolve it" |
| `approval.resolve` on a question, from anyone | invalid: "approval 812 is a question; answer it with forge approval answer 812" |
| Already answered, or its run stopped | `CONFLICT`: "question 812 is already answered" |
| No such ask | `NOT_FOUND` |

It's the same from the Mac and from a phone, which needs no Face ID for it: your answer is words
to a bot, as a message is. On the Mac it's the card's keys, or
`forge approval answer <id> --choice 2`, or `forge approval answer <id> "your words"`.

**What the bot is told,** as the result of its `ask_you`: for a choice, `They picked: B, in each
row's menu`; for words, `They answered:` and your words fenced as `ask_bot`'s answers are
(`context::fenced("answer", …)`). They're yours, so they don't taint the run.

### 7.4 Limits

Each is an error the bot is told, and a test:

| When | The bot is told |
|---|---|
| `about` over 60 characters, `question` over 2,000, a choice empty or over 80, more than 4, or two alike | which limit |
| A secret Forge knows in any of them | what `ask_bot` says of one |
| It asks while a question of this run waits | "you already asked; wait for the answer" |
| Its eleventh question in a run | "you've asked 10 questions in this run; decide yourself, or finish and say what's open" |

### 7.5 The card

As [docs/design/read-only/AskQuestion.html](design/read-only/AskQuestion.html) draws it. In
Waiting's list the row is the kind, `about`, the card when the run has one, who asks and when:

```text
question    which mock to build for #62                              designer · 10:20
```

and the card:

```text
◆ designer asks which mock to build

Two mocks for the export button are in Files › designs. A puts it in the toolbar, where
the filters are. B puts it in each row's menu. Which should developer build?

holds    #62 Export button, until you answer

1  A, in the toolbar
2  B, in each row's menu
e  answer in words
```

`1` to `4` answer with a choice at once; `e` opens the editor and `⏎` sends your words; `o` goes to
its message. `y` and `n` do nothing on a question. Without a card the `holds` line names the run.

---

## 8. Pictures

### 8.1 Where they're kept, and how long

Nothing in Forge stores a file of bytes today: §14.4 names `blobs/`, but no code writes there, and
`artifacts.blob_ref` is unused. Pictures get a folder of their own:

```text
~/Library/Application Support/forge/factories/<id>/pictures/
├── <picture id>            the picture, as forged wrote it again (§8.4)
└── <picture id>.small      at most 512 on its longer side, JPEG
```

and a row in a new table `pictures` (schema 40, [§13.1](#131-docsspecmd)): its id (a UUID), kind,
width, height, bytes, SHA-256, trust label, the phone or the run it came from, the message it's
on, and when it was made and deleted. The code is `crates/forged/src/pictures.rs` and `pictures/`
(the store, and the child of [§8.4](#84-checking-and-writing-them-again)).

- A picture no message names within 24 hours of its `image.put` is deleted.
- A picture on a message is kept 180 days, as long as events are (§15). Then its files go, and the
  message still says that a picture was there (`gone`).
- The folder is in Forge's data, which no sandboxed command can read. The daily backups of the
  database don't hold pictures.

### 8.2 `image.put` and `image.get`

```json
{"method":"image.put","params":{"factory":"acme","request_id":"…","kind":"jpeg","data":"<base64>"}}
{"result":{"id":"0193e0c2-…","kind":"jpeg","width":1170,"height":2532,"bytes":412331}}

{"method":"image.get","params":{"factory":"acme","id":"0193e0c2-…","size":"small"}}
{"result":{"id":"0193e0c2-…","kind":"jpeg","width":236,"height":512,"data":"<base64>"}}
```

`size` is `small` or `whole`. A small one is always a JPEG. `kind`, `width` and `height` in a
result describe the bytes in that result.

**The size.** A picture is at most 3,750,000 bytes: what a bot can be shown (`MAX_IMAGE` in
`tools/files/read.rs`, whose base64 stays under the 5 MB an image may be for the model). In base64
that's 5,000,000 characters, which is why a phone's line may be 6 MiB.

**`image.put` refuses,** each with a test:

| When | Answer |
|---|---|
| `data` isn't base64 | invalid: "the picture's data isn't base64" |
| Empty, or over 3,750,000 bytes | invalid: "a picture is at most 3,750,000 bytes" |
| The first bytes aren't a PNG's or a JPEG's, or aren't `kind`'s | invalid: "not a PNG or JPEG" |
| A side over 4,096, by its header | invalid: "a picture is at most 4096 on a side; make it smaller" |
| It doesn't decode | invalid: "the picture can't be read" |
| The twenty-first in a minute from a phone | `TOO_MANY` |

The type is read from the bytes, as `image_kind` does today, never from a name. **`image.get`
refuses** an id that isn't there or whose picture is gone (`NOT_FOUND`). Pictures are named by id
only; no method takes a path.

**On the Mac's socket** both methods exist too, bound by its line of 4 MiB. The TUI sends no
pictures in this version.

**The app's part** (ADR 42): before `image.put` it makes the picture at most 2,048 on its longer
side, in sRGB, and takes the place and camera data off. forged doesn't rely on that
([§8.4](#84-checking-and-writing-them-again)).

### 8.3 On messages

- `channel.post` gets `pictures`: up to 4 ids from `image.put`, in order. Each must be in this
  factory, on no message yet, and put by the same caller (this phone, or the Mac): else invalid,
  "no such picture to send". With a picture the text may be empty.
- A message (`MessageInfo`) gets `pictures`, empty for most:

  ```json
  "pictures":[{"id":"0193e0c2-…","kind":"jpeg","width":1170,"height":2532,"bytes":412331,"trust":"you","gone":false}]
  ```

- A picture you send is yours (`you`), as the message is, and the run it starts is told of it
  ([§8.5](#85-bots-and-pictures)).

### 8.4 Checking and writing them again

Every picture, from a phone or from a bot, is decoded and written again by forged before anything
else opens it. So bytes a bot or an outside page made never reach the phone's decoder or the
model's as they came, what was hidden in a file beside the pixels is gone, and a picture is what
its kind says.

- **In a child, not in forged.** `forged picture` (a hidden subcommand, as `forged mcp` is) reads
  one picture on its input and writes the two results on its output. forged starts it under
  Seatbelt with a profile of its own in `platform/sandbox`: it reads the system's libraries and
  nothing else, writes nowhere, and reaches no network. It gets 10 seconds and as much output as
  two pictures may be. A decoder's bug then costs that one picture.
- **What it does.** It decodes the whole picture (the first frame of an animated PNG), turns it as
  its EXIF orientation says, drops everything that isn't pixels (EXIF, text chunks, color
  profiles), and writes it again: a PNG as PNG, a JPEG as JPEG at quality 85. It writes the small
  one at 512 on the longer side, as a JPEG at quality 80, on white where the picture is
  see-through.
- **A bot's picture is shrunk, not refused** ([§8.5](#85-bots-and-pictures)): over 4,096 on a side
  it's scaled to that. A phone's picture over a limit of [§8.2](#82-imageput-and-imageget) is
  refused instead, since the app can do better with the original.
- **Written again, a picture can come out larger** than it went in. Whoever sent it, while it's
  over 3,750,000 bytes it's scaled by three quarters and written again, so what's kept always fits
  the limit.
- **With the `image` crate,** PNG and JPEG only, default features off. It's a new dependency
  ([§13.3](#133-agentsmd-never_paths-and-the-rules)).

### 8.5 Bots and pictures

**What a session can read.** A run's Claude Code session has its own tools off, runs in an empty
folder, and gets its first message as one string of text (`runs/claude.rs`). The only way a picture
reaches the model is as the result of one of Forge's tools, which `bridge.rs` already passes on as
an image (`read_file` on an image file does that today). A sandboxed command can't open Forge's
data folder, and a picture has an id, not a path a bot is given. So a picture you send reaches a
bot through a tool, by its id.

**Seeing one: `view_picture`.**

```json
{
  "name": "view_picture",
  "description": "Look at a picture from a message: one the person sent, or one a bot posted. Give the id from the message's line [picture <id> …].",
  "inputSchema": { "type": "object", "additionalProperties": false, "required": ["id"],
    "properties": { "id": { "type": "string", "description": "The picture's id." } } }
}
```

- Wherever forged gives a bot a message's text (a run's first message, the channel's history),
  each picture adds a line: `[picture 0193e0c2-… · 1170×2532 · JPEG · from you]`, or `from developer`,
  or `from outside` for one labelled `external`.
- The result is that line again and the picture (`ToolImage`), which the run's journal doesn't keep,
  as today.
- A bot can view a picture on a message it can read; any other id is "no such picture".
- Viewing an `external` picture taints the run, as reading outside text does. The others don't.

**Posting one: `show_picture`.**

```json
{
  "name": "show_picture",
  "description": "Post a picture in this run's channel, such as a screenshot you took with forge browser. Give the path of a PNG or JPEG file in your workspace, and a line that says what it shows.",
  "inputSchema": { "type": "object", "additionalProperties": false, "required": ["path"],
    "properties": {
      "path": { "type": "string", "description": "A PNG or JPEG file in your workspace." },
      "text": { "type": "string", "description": "What it shows. At most 2000 characters." } } }
}
```

- The file is read under the rule `read_file` reads under, and may be 20 MiB, what a browser's
  screenshot may be (`browser/page.rs`). It's checked and shrunk as in
  [§8.4](#84-checking-and-writing-them-again).
- It's posted as a message of the bot's in the run's channel, with `text` and the picture. It isn't
  one of the run's numbered replies, which are its streamed text.
- **Its trust label:** `external` when the run is tainted at that moment, else `bot`. forged can't
  tell what a picture shows, but a run that has loaded a page outside `localhost` is tainted
  already (`forge_core::browser`), so a screenshot of an outside page is `external`, and so is
  anything else a run posts after it read something from outside.
- Refused, each with a test: a path outside the workspace or one the bot may not read; a file
  that's no PNG or JPEG; `text` over 2,000 characters or with a secret Forge knows; the
  twenty-first picture of a run ("a run posts at most 20 pictures").

Not in this version: saving a picture you sent as a file in a bot's workspace, and a picture of
the Mac's own screen (ADR 42).

### 8.6 What forged can't do with a picture

- **It can't take a secret out of one.** Redaction (§16.2) works on text. A screenshot a bot posts
  may show a key that was on the page, and goes to your phone as it is; a picture you send and a
  bot views goes to Anthropic through Claude Code as it is. Both are accepted risks
  ([§13.1](#131-docsspecmd), §16.9).
- **The TUI doesn't draw them.** A message's picture is one line under its text,
  `▣ picture · 1170×2532 · JPEG · 412 kB`, and `gone` once it is.

---

## 9. Notifications

### 9.1 What one holds

Fixed words and a number, and nothing else, since Apple carries and can read it:

```json
{"aps":{"alert":{"body":"A bot needs you"},"sound":"default","thread-id":"needs"},"kind":"needs","n":"7203991845201938471"}
```

| `kind` | Words |
|---|---|
| `needs` | A bot needs you |
| `answered` | A bot answered you |

`n` is a random 64-bit number, new for each notification, written in decimal. It names the
notification and nothing in Forge: forged's log has it beside the phone's number and the kind, so a
notification that shouldn't have come can be traced, and the app drops one that Apple delivers
twice. There's no title, so iOS shows the app's name. Which Mac, bot, factory or ask it's about
isn't in it; the app connects and looks.

### 9.2 The gateway

`POST /v1/push` on the hosted relay, with a body of at most 1,024 bytes:

```json
{"token":"<the device token, hex>","environment":"production","kind":"needs","n":"7203991845201938471"}
```

| Answer | When |
|---|---|
| `204` | Apple took it |
| `400 {"error":"bad_request"}` | a field missing or malformed, another `kind` or `environment` |
| `410 {"error":"gone"}` | Apple says the token isn't this app's any more (its `410`, or `BadDeviceToken`, `DeviceTokenNotForTopic`). forged forgets the token |
| `429 {"error":"slow_down"}` | over 6 a minute for this token or 30 for this address, or Apple's `429` |
| `502 {"error":"apple"}` | Apple didn't take it for another reason |
| `503 {"error":"no_key"}` | the relay has no key for that environment |

**To Apple** it sends one request, as
[Apple describes it](https://developer.apple.com/documentation/usernotifications/sending-notification-requests-to-apns):
`POST https://api.push.apple.com/3/device/<token>`, or `api.sandbox.push.apple.com` for `sandbox`,
with the payload of [§9.1](#91-what-one-holds) and these headers:

| Header | Value |
|---|---|
| `authorization` | `bearer <provider token>` |
| `apns-topic` | `APNS_TOPIC`, the app's id |
| `apns-push-type` | `alert` |
| `apns-priority` | `10` |
| `apns-expiration` | now plus 12 hours: Apple keeps it that long for a phone that's off |
| `apns-collapse-id` | the `kind`, so a newer one of a kind takes the older one's place on the lock screen |

**The provider token** is a JWT signed with ES256 by Web Crypto from the `.p8` key: header
`{"alg":"ES256","kid":<the key's id>}`, claims `{"iss":<the team's id>,"iat":<now>}`
([Apple's page](https://developer.apple.com/documentation/usernotifications/establishing-a-token-based-connection-to-apns)).
The gateway keeps it in memory for 40 minutes: Apple wants it renewed no more than once in 20 and
takes none older than 60.

**Two keys.** Apple's page describes a team's key as good for either the sandbox or production, and
keeps serving older keys that are good for both. So the gateway has a key and a key id for each
environment (`APNS_KEY`, `APNS_KEY_ID`, `APNS_SANDBOX_KEY`, `APNS_SANDBOX_KEY_ID`); an older key
goes into both. [docs/ios-setup.md](ios-setup.md) speaks of one key and needs the line of
[§13.4](#134-docsios-setupmd).

**Who may call it:** whoever has a device token of the Forge app. It asks for no pass, since a Mac
on a relay someone hosts has none for Forge's. That's safe enough because the words are the
gateway's own, Apple refuses a token that isn't this app's, and both limits hold. The gateway keeps
nothing: no token, no count beyond the rate limit's minute, no log.

**Unconfirmed:** that a Worker's `fetch` reaches Apple, whose servers speak HTTP/2 only. Cloudflare's
pages don't say which HTTP version `fetch` speaks to a server. The project this was compared with
sends to Apple from a Worker this way. One notification to the sandbox from the deployed relay
settles it ([§12](#12-milestones), R11); if it fails, the gateway speaks HTTP/2 itself over
`connect()` from `cloudflare:sockets`.

### 9.3 When one is sent

`phone/push.rs` reads the event log with an offset of its own (`phone-push`), as `notifier.rs`
does with `notifier`. The Mac's own notifications don't change.

**`needs`:** an ask of kind `question`, `mention`, `permission`, `budget`, `run_start` or `gate`
has been pending for 20 seconds. Not for the kinds a phone can only look at. Whether the switch of
[§6.1](#61-what-it-may-answer) is on doesn't matter: a bot needs you all the same.

**`answered`:** a run that a message from this phone started has completed with a reply.

**Not sent when:**

- **the phone is open:** it's connected and forged had a line from it in the last 60 seconds. It
  sees the ask in the app. When its channel closes, forged looks again at the asks that were held
  back for this reason and still wait, and tells the phone of them, so one that came in just before
  the app was closed isn't missed.
- **the ask was answered meanwhile,** or its run stopped, within the 20 seconds.
- **one of that kind was sent to this phone and it hasn't connected since.** Ten asks in a row make
  one notification; the next comes after you've opened the app. For `needs` this also starts over
  when no ask of those kinds is pending any more.
- the phone has no token.

`needs` goes to every paired phone with a token; `answered` to the phone that asked. A
notification that was sent isn't taken back: if you answer on the Mac afterwards, the phone still
shows it, and the app then shows nothing waiting.

When the gateway can't be reached or answers `502` or `429`, forged tries again after 30 seconds
and after 2 minutes, then lets that one go. On `410` it forgets the token.

### 9.4 `phone.push`

```json
{"method":"phone.push","params":{"request_id":"…","token":"<hex>","environment":"production"}}
```

It gives `{}`. `token: null` turns notifications off for this phone. `environment` is `sandbox`
for an app run from Xcode and `production` for one from TestFlight or the App Store; the app knows
which it is. The hello's answer carries `push`, whether forged holds a token for this phone
([§5.3](#53-hello-and-versions)), and the app sends `phone.push` when that's false and it has one,
or when iOS gives it another.

### 9.5 A relay you host yourself

forged always sends to Forge's gateway, never to its own relay's, unless that is Forge's. The
gateway's address is built into forged once the hosted relay has its domain
([§3.9](#39-deploying)); until then it's the Mac's relay address. `gateway` in `phone.toml` names
another, and `gateway = ""` sends nothing. A relay you host needs no key from Apple and couldn't
use one: a key signs only for its own team's apps.

What Forge's gateway learns from such a Mac: its IP address, the phone's device token, the time
and the kind.

### 9.6 A stolen token

A device token is in `phone.toml`, at the gateway and at Apple while a notification passes, and
nowhere else; it travels inside the TLS between phone and Mac and over HTTPS to the gateway.
Someone who has it can make that phone show the two fixed sentences, at most 6 times a minute,
until iOS gives the app another token or you turn notifications off. They can't choose the words,
read anything, or reach the Mac.

---

## 10. Threat model

| Who | What they can do | What they can't, and what stops them |
|---|---|---|
| **Whoever runs the relay,** or breaks into it | See both IP addresses, when each end connects and how much passes; the pass, the place key and id, the doors; a device token while a notification passes. Cut, slow or refuse a connection, and lie with a close code. Take the Mac's side of a place or come in by a door, and then fail the handshake. With Apple's key, make a phone show one of the two sentences | Read or change a byte: the TLS inside has both keys pinned and the relay has neither. Learn a key by watching: TLS 1.3 sends them encrypted. Pair a phone: the pairing secret never reaches it, and you confirm on the Mac. Send a phone to another relay: only the Mac says where, inside the TLS. Keep a removed phone in: forged drops its key before it tells the relay |
| **Cloudflare** | The same, for every relay it runs, and at the entry also outside the EU ([§3.11](#311-keeping-it-in-the-eu)) | The same |
| **Someone on the network** between an end and Cloudflare | See that a device talks to Cloudflare, when and how much. Cut it | See the pass, the place or a door: the outer TLS. If that were broken (a root certificate put on the device), they'd be where the relay's operator is, no further |
| **Someone who photographs the QR code,** or reads the pasted code | Within its 2 minutes, and before your phone: ask to be paired. The Mac then shows their phone's name and digits, and your phone is told the code is used up. **If you press `y` without comparing the digits, their phone is paired.** After that, or after the 2 minutes: knock at the relay with the place id and be refused at the door | Pair without your `y`. Take the Mac's side of the place: that needs the place key, which isn't in the code. Read anything |
| **A stolen phone, locked** | See the two sentences on its lock screen | Use the app, or take the keys out: they're in the Secure Enclave and bound to the device |
| **A stolen phone, unlocked** and past the app's own lock | Read all a phone may read. Write to your bots as you, and they then do what they may when you ask. Answer mentions and questions, cancel runs | Answer a permission, a budget, a run's start or a gate: each needs your face for its signature, and a face they add kills the key. Keep a rule, edit a command, change a bot, a permission or a secret, pair another phone. **`forge phone remove` ends it at once,** with or without the relay |
| **A bot's command, sandboxed** | Reach the network, so knock at the relay like any stranger | Read `phone.toml`, the pictures or the Keychain, or reach forged's socket: Seatbelt (`platform/sandbox.rs` and its tests). Run `forge phone …`: such a line is refused. See the pairing code: the client draws it on your terminal |
| **A bot's command, not sandboxed** (interactive runs, §16.9) | It runs as you. It can speak to forged's socket as a client does: start a pairing, read the code, confirm it, and so pair a phone of its maker's. It can read `phone.toml`, and what it gets out of the Keychain lets it stand in for the Mac | **Nothing stops it,** as nothing on this Mac is kept from such a command. What shows it: the Mac's notification at every pairing, and the phone in `forge phone list` and the settings |
| **A bot itself** | Ask (`ask_you`, a permission) and post a picture, in its own words inside the app, marked when its run is tainted. Tell you to say yes | Put words on the lock screen: those are fixed. Make a phone answer, or change what was signed: the signature is over the ask as shown |
| **Another person's phone** | With the app and no pairing: nothing, it knows no place. Paired with another Mac on the same relay: nothing here, its place is another object. One you removed: nothing, its door is closed and its key accepted nowhere. One that has a copied door without the key: fail the handshake as often as it likes, and interrupt your phone each time, as the newer connection wins. `forge phone list` says so from 10 times in 24 hours. With more than 600 a minute that fail by a wrong key or broken TLS, which takes over 20 addresses, it has forged tell the relay `close` so often that the relay cuts the Mac off for a minute, and with it every phone | Get a line read by forged |
| **Someone with the relay pass** | Open places of their own on that relay until the pass is taken back | Touch your place, which needs your place key |
| **Someone with a copy of the Mac** (a backup with its Keychain) | Be the Mac: take its place, and your phone would trust them | Nothing stops it. What shows it: both Macs throw each other out and `forge phone list` says so. Remove every phone and pair again ([§4.7](#47-changing-the-macs-key)) |
| **A flood** | At the relay: each unknown place wakes an object for milliseconds; 30 requests a minute for each address are let through. Many addresses can use up the free plan's 100,000 requests a day, and then the relay answers nobody until midnight UTC. At the gateway: guess tokens, which Apple refuses | Reach a Mac: that needs an open door. Make one phone ring more than 6 times a minute |
| **Apple** | See each notification: the device token, the app, the time, one of two sentences, a random number | See anything of Forge's |

**What isn't protected, in one place:**

- Who talks to whom, when and how much, from the relay's operator and from Cloudflare.
- That the connection works: the relay, Cloudflare or the network can cut it, and a flood can use
  up a free plan's day.
- This Mac from a command that isn't sandboxed.
- A pairing from your own `y` without a look at the digits.
- What a phone may read, and messages to bots in your name, from whoever holds your unlocked phone,
  until you remove it.
- A secret that a picture shows ([§8.6](#86-what-forged-cant-do-with-a-picture)).
- That a person read what their face signed.

---

## 11. Tests

### 11.1 A test for each thing refused

`relay/`, `crates/forge-phone/**`, `apps/ios/phone/**`, `crates/forged/src/phone.rs` and
`phone/**` decide who reaches bots, so each case below has a test that fails if it's let through,
and none is ever removed or weakened.

| Where | Refused |
|---|---|
| The relay | every row of [§3.6](#36-what-it-answers-when-somethings-wrong) and every limit of [§3.5](#35-limits); a Mac with a wrong pass, with none, with `PASSES` empty; a phone by a door that's unknown, removed, or of another place; bytes for a channel that's gone; a `console` call in `src/`; a `wrangler.jsonc` with logs on |
| The gateway | every row of [§9.2](#92-the-gateway); a `kind` of its own words; a body over the size |
| `forge-phone`, TLS | a Mac with another key; a phone with another key; a phone with no key; TLS 1.2; a certificate in place of a raw key; another ALPN; a resumed session; a relay's certificate that nobody signed, or for another name; a line over 6 MiB; a line while 16 MiB wait to be sent; a line before the handshake; a stream cut without `close_notify` |
| `forge-phone`, the pairing code | every refusal of [§4.4](#44-the-pairing-code) |
| forged, pairing | a wrong secret; a second try; one after 120 seconds; `n`; any line but the hello on the pairing door; a paired phone's door with the pairing's key; a `y` after the pairing's channel closed; `y`, `n`, waiting and cancelling with the id of a pairing that isn't the open one, while another phone asks; another relay while a phone is paired; an `open` by the pairing door after the first hello, also while its answer is on the way (it gets `close`, and no `Channel` is made); the pairing door after a new connection to the relay, once a hello was read; a door closed before the refusal arrived, for a wrong secret, `n` and 120 seconds (the phone reads each one's words); a phone that doesn't come back by its own door within 30 seconds (it's removed again), also when forged was restarted meanwhile, and when removing it fails at first; a ninth phone |
| forged, a phone's channel (R3) | a handshake that isn't done 10 seconds after `open`, by a phone's door and by the pairing door: the channel is dropped and the relay told `close`; a hello that doesn't come within 10 seconds more; a channel that's `Full` ([§5.2](#52-the-connection-out)); more than 256 messages that wait to be read; an answer, or a next line, for a phone that was removed meanwhile; a channel whose number the relay gives out again |
| forged, the list | every method not on it (the walk of [§5.4](#54-what-a-phone-may-call)); a line before the hello; a hello with a `session`; a version too old and too new, each with its `update`; `phone.pair.start`, `phone.status`, `phone.remove` and `phone.set` on a phone's channel and on a bot's session; `phone.push` on the Mac's socket; `forge phone pair`, `forge phone list`, `forge phone remove 1` and `forge phone answers on` and `off` as a bot's command line |
| forged, writes | no `request_id`; one that's no UUID; one used again with other params; one whose first try forged didn't finish, or failed at after it had stored something; the 61st write in a minute; the 17th open request |
| forged, a removed phone | its next line; its next connection; the rest of an answer that's going out, but for what the link has taken already ([§4.6](#46-removing-a-phone)), and its events; all of it also while the file can't be written, and as forged stops; a write it had begun is finished and not answered |
| forged, answers | every kind against every answer of [§6.1](#61-what-it-may-answer); an edited command; `words` with a signed answer; the switch off; `:model` in `channel.post`; `approval.resolve` of a phone that isn't a write with a `request_id`; the six checks of [§6.2](#62-the-signature): a phone with no answer key, one that isn't paired, one that's removed, also while the file can't be written, no `signed`, an ask already answered, an ask that isn't sent whole (a cut diff, a write without one), a changed ask, the Mac's key not at hand, a signature by another key, one for another ask, factory, Mac, answer or `request_id`, the same line twice |
| forged, events | every kind outside the seven groups and the six whole names of [§5.6](#56-events), those near the three of `project.` too; a field of these three that `project.list` doesn't have |
| `ask_you`, `question.answer` | every row of [§7.3](#73-answering) and [§7.4](#74-limits); `ask_you` in an answer-only run |
| Pictures | every row of `image.put` in [§8.2](#82-imageput-and-imageget); a picture of another factory, of another caller, or already on a message in `channel.post`; a fifth picture; `view_picture` of one the bot can't read; every refusal of `show_picture`; the child opening a file in your home folder, and connecting out |
| Notifications | each "not sent when" of [§9.3](#93-when-one-is-sent) |

### 11.2 A relay for `cargo test`, and the real one

- **`forge_testkit::relay`** is the relay written again in Rust, about two hundred lines over
  tokio-tungstenite, on a loopback port the system picks, with the wire of `forge_phone::relay`. It
  needs neither Node nor the network, and it's what forged's scenario tests and the fake phone
  connect through.
- **`relay/test/cases.json`** holds the wire's cases as data: connect as a Mac or a phone with
  these headers, expect this status, send this text or these bytes, expect these at the other
  socket, expect this close code. It's run three ways:

  | By | Against | When |
  |---|---|---|
  | the Rust test `relay_cases` | `forge_testkit::relay` | every `cargo test` |
  | `relay/test/cases.test.ts`, with `@cloudflare/vitest-plugin` | the real code, inside `workerd` on this Mac, with no account and no network | `pnpm test`, and so `scripts/check.sh` |
  | the ignored Rust test `live_relay_cases` | the relay at `FORGE_RELAY_TEST`, with the pass in `FORGE_RELAY_TEST_PASS` | by hand after a deploy |

  A case one relay can't take is marked for which (the limit for each address exists only with
  Cloudflare's binding), so a mark is visible and not a silent skip.
- **The fake phone.** `forge-fake-phone` is a binary of `forge-testkit`, as `forge-fake-claude` is
  one of the tests' model: `pair <code>`, `call <method> [params]`, `post <channel> <text>`, `listen <params>`, and with the
  steps that build forged's side of them `put <file>` (R8) and `answer <id> once|deny` (R9). Its keys
  are files where a phone has the Secure Enclave, in `$FORGE_HOME/fake-phone`, and it doesn't run
  without `FORGE_HOME`. So it isn't in `forge-phone`, whose code the app and forged hold.
  `forge_testkit::fake_phone` is the same as a library. With it every milestone before the app can
  be tried by hand and by test. `forge_testkit::fake_mac` is a Mac's end that answers what a test
  tells it, for what needs no forged.
- **A fake gateway** (the mock HTTP server the GitHub tests use) stands in for `/v1/push` in
  forged's tests; the gateway's own tests mock Apple.

### 11.3 The other tests

- **Scenarios** (an in-process forged, the fake `claude`, `forge_testkit::relay`, the fake phone):
  pair; read a chat; post and see the reply stream; lose the connection in the middle of a write
  and send it again; forged restarts; the Mac "sleeps" (the relay stops answering pings); remove a
  phone that's connected; move to a second relay; a bot asks, the phone answers; a picture each
  way; a signed answer.
- **Chaos:** forged is killed between a write's row and its result; the same `request_id` then
  gets the "look whether it was done" answer and nothing is done twice.
- **The phone surface's fixtures** ([§5.3](#53-hello-and-versions)).
- **Vectors.** `crates/forge-phone/tests/vectors.json` has pairing codes with their fields, digits
  for given keys, and an answer's bytes for given values. The Rust tests and the Swift package's
  tests both read it.
- **Property tests** for the pairing code's parser, the frame parser and the line splitter: no
  input panics, and what's written reads back.
- **The picture child:** files that lie about their size, truncated ones, a PNG that unpacks to
  gigabytes; each ends in a refusal within its 10 seconds.

### 11.4 What `scripts/check.sh` gets

Two steps, after `test`:

```sh
relay() {
  command -v pnpm >/dev/null || { echo "pnpm isn't installed"; return 1; }
  (cd relay && pnpm install --frozen-lockfile && pnpm run check && pnpm test)
}

phone_package() {
  local at=(--manifest-path apps/ios/phone/Cargo.toml)
  cargo fmt "${at[@]}" --check &&
    cargo clippy "${at[@]}" --all-targets --all-features --locked -- -D warnings &&
    cargo test "${at[@]}" --locked --no-fail-fast
}

step "relay" relay
step "phone package" phone_package
```

`pnpm run check` is `wrangler types` (Cloudflare's types, which aren't committed), `tsc --noEmit` and
the tests that read files (`wrangler.jsonc`, `src/` for `console` and `storage`, `package.json` for
a dependency when it runs). The `dependencies` step also runs `cargo deny` on `apps/ios/phone/Cargo.toml`, with
that folder's own `deny.toml` ([§13.3](#133-agentsmd-never_paths-and-the-rules)), whether or not the
workspace's passed. The steps for a file's size and the oldest Rust cover that folder too. The
first `pnpm install` needs the network, as `rustup toolchain install` in the script does today.
Building the Swift package for a device is the app's spec's step, as it needs Xcode.

---

## 12. Milestones

In the order they're built, each small enough to review as one change; the numbers are names, given
before the order was changed (Onur, 2026-12-25). First the real factory on the phone, read only (R2,
R3, R4, R10), then writing to it, then asks and notifications. What isn't needed for that comes last.
Where a step of the app's (I1 to I12, its spec's §14) can't be used apart from one here, they're
built as one. R2 to R4 need neither the app nor Xcode: the fake phone stands in.

| | What | Usable when |
|---|---|---|
| **R1** | The relay alone: `relay/` with the wire, the pass, doors, limits and refusals; `cases.json`; `forge_testkit::relay` | `pnpm test` and `relay_cases` pass the same cases, and two test sockets pass bytes through `pnpm exec wrangler dev` on this Mac. `scripts/check.sh` has its `relay` step. Nothing is deployed |
| **R2** | `forge-phone`: keys, the two TLS ends, `Channel`, the pairing code, `link`, `forge-fake-phone`; `apps/ios/phone` with its exports | A fake phone and a test Mac end exchange lines through `forge_testkit::relay`, every TLS and pairing-code refusal has its test, and `scripts/check.sh` has its `phone package` step |
| **R3** | Pairing and reading: `phone.toml`, the keys (the phone's answer key is taken and kept from here on), the connection out, hello and versions, the list with its reads, events, `forge phone pair`, `list`, `remove` | In a throwaway forged with the fake `claude`, `forge phone pair` prints a code, `forge-fake-phone pair <code>` is paired after `y`, `forge-fake-phone call channel.history …` prints a chat, and `forge phone remove 1` cuts it off |
| **R4** | The hosted relay, deployed by Onur ([§3.9](#39-deploying)) | R3's steps work through the deployed relay from another network, `live_relay_cases` passes, and the dashboard shows no log |
| **R10** with I6 | The Swift package, with the app's spec: built for a device and the simulator, its tests on the vectors | A Swift test pairs with a throwaway forged and reads a chat, and Onur's phone shows their real factory, read only. The first step that needs Xcode |
| **R5** with I7 | Writes: `request_id`, `channel.post` (a card's comments too), `run.cancel`, `via`, and `approval.resolve` for a mention. Every other kind is "answer this on the Mac" until R9 | The fake phone posts `@developer hi` and prints the reply as it streams; a post sent twice is one message; a permission ask can't be answered from it |
| **R9** with I9 | Signed answers: `shown`, the bytes and their check, the switch and `forge phone answers` | The fake phone answers a permission ask with `once`, each of the six checks refuses in its test, and `forge phone answers off` turns the answers off |
| **R6** | `ask_you`, `question.answer`, the card, `forge approval answer` | A scripted bot asks; Waiting shows the card of the mockup; it's answered once from the TUI and once from the fake phone, and the bot gets the answer |
| **R11** with I11 | Notifications: the gateway, `phone.push`, `phone/push.rs` | With a fake gateway, each rule of [§9.3](#93-when-one-is-sent) has its test; with Apple's keys in the hosted relay and the app on an iPhone, "A bot needs you" arrives. The first step that needs the Apple Developer Program |
| **R8** with I8 | Pictures: the store, the child, `image.put` and `image.get`, `pictures` on messages, `view_picture`, `show_picture` | The fake phone sends a PNG and the bot's `view_picture` gets it; a bot's screenshot reaches the fake phone, labelled `external` |
| **R7** | The settings' Phones part and its pairing dialog. Until then the CLI does it | A phone is paired and removed, and the switch is turned, from the TUI |
| **R12** | For others: hosting your own (`selfhost/`, the README, `live_relay_cases` against `workerd`); moving to another relay (`forge phone relay`, [§4.8](#48-moving-to-another-relay-address)); `phone/compat.rs` and the 12 months ([§5.3](#53-hello-and-versions)), which are promised from I12 on | The steps of [§3.13](#313-hosting-your-own), followed on another machine, end in a paired phone, and a phone is moved to a second relay without pairing again |

**Until R12 a Mac that changes its relay pairs its phones again:** remove them, then pair with
`--relay`. That includes the hosted relay's leaving its `workers.dev` address, if it comes earlier.

---

## 13. Changes to other files

Listed for when this is built. None is made now.

### 13.1 docs/spec.md

- **§2, "In v1.0"**, after "`forged` under launchd with TUI and CLI clients;": "a paired iPhone
  that reaches forged through Forge Relay ([docs/spec-relay.md](spec-relay.md));". **"Known limit
  of v1"** gets: "A phone reaches forged only while the Mac is awake and the relay is up."
- **§3** gets two rows:
  `| **Paired phone** | An iPhone you paired with this Mac by a code on its screen. It may call a list of methods and nothing else. |`
  and
  `| **Forge Relay** | The service Mac and phone each connect out to. It passes their bytes and can't read them. |`
- **§5.5** gets a point: "**Asking you:** a bot may ask you a question during a run (`ask_you`):
  what it's about, the question, up to four choices. It goes to Waiting and the run waits until you
  answer, with a choice or in your own words, on the Mac or on a paired phone. At most 10 in a run,
  one at a time."
- **§7.2**, the line of states becomes
  `proposed → queued → running ⇄ waiting (permission · gate · budget · provider · you)`.
- **§8.4** gets: "A paired phone may answer a permission, a budget, a run's start and a gate with
  `once` or `deny`, signed after Face ID; never an answer that keeps a rule, never an edited
  command. `forge phone answers off` makes this Mac take those answers on the Mac only."
- **§14.1** gets a point: "**Phones:** while a phone is paired, forged holds one connection out to
  Forge Relay and serves paired phones over it ([docs/spec-relay.md](spec-relay.md)). It listens
  on nothing new." **Power** gets: "It also holds the Mac awake, on mains power only
  (`caffeinate -s`), while a run waits on an ask a paired phone may answer." (Neither `caffeinate`
  is in the code today.)
- **§14.2** gets, after the first paragraph: "A paired phone speaks the same protocol over TLS
  through Forge Relay, with a line of at most 6 MiB, a version of its own (`PHONE_VERSION`) and a
  list of methods; everything else is refused ([docs/spec-relay.md](spec-relay.md) §5)." The table
  gets three rows:
  `| phone | status, pair.start, pair.wait, pair.confirm, pair.cancel, remove, set (yours, on the Mac's socket only); push (a phone's own) |`,
  `| image | put, get |` and `| question | answer |`.
- **§14.3**: "Nine crates, not sixteen:", and a row
  `| forge-phone | the connection between a phone and a Mac: TLS 1.3 with both keys pinned, the pairing code, the relay's frames, the bytes an answer signs; the same code in the app | rustls; nothing in Forge |`.
  forged's row gets "the phones' side (the connection out to Forge Relay, what a phone may call),
  pictures" and `ask_you` among the tools. The dependencies get tokio-tungstenite, image, qrcode,
  and rustls and aws-lc-rs named directly.
- **§14.4**, the tree gets `phone.toml` ("the relay, the paired phones and their public keys")
  beside `daemon.toml`, and `pictures/` ("pictures on messages, kept 180 days") under
  `factories/<id>/`.
- **Appendix A:** `approvals.kind` gets `question`, and `approvals` gets `via`. New:
  `pictures(id, kind png|jpeg, width, height, bytes, sha256, trust, from_phone, from_run, message_id, position, created_at, gone_at)`
  and `phone_requests(phone, request_id, digest, result_json, created_at, PK(phone, request_id))`.
- **§16.1** gets: "A picture has a label too: `you` when you sent it, `bot` from a clean run,
  `external` from a tainted one. A run that views an `external` picture is tainted."
- **§16.2** gets: "Redaction works on text. Forge can't take a secret out of a picture."
- **§16.7** becomes "**The local socket, and the way in for a phone.** forged listens only on a
  Unix socket in your user's Application Support folder, permissions `0600`. Each client connection
  is checked against your user ID. No TCP listener in v1. A paired phone doesn't come in through a
  listener: forged connects out to Forge Relay and serves over that connection the phones whose
  keys it holds, inside TLS 1.3 that the relay can't read, limited to a list of methods
  ([docs/spec-relay.md](spec-relay.md))."
- **§16.9** gets three risks: "**Whoever runs the relay, and Cloudflare, see who connects, when
  and how much,** never what." "**A message from a paired phone is yours.** Whoever holds your
  unlocked phone can write to your bots until you remove it on the Mac." "**A picture may show a
  secret.** A screenshot a bot posts goes to your phone as it is, and a picture a bot views goes
  to Anthropic as it is."
- **§17.2**, settings, gets: "and **Phones**: the relay and whether it's connected, whether a
  phone may give signed answers (`⏎` switches), and each paired phone with when it was last seen.
  `p` pairs a phone, `x` removes the one on the line."
- **§18** gets: "**Phones:** a relay in Rust inside the tests and a fake phone, so every path a
  phone takes runs in `cargo test` without Node, a network or an iPhone; the same wire cases run
  against the real relay in `workerd`."
- **§22.2**, `never_paths`, gets the lines of [§13.3](#133-agentsmd-never_paths-and-the-rules).

### 13.2 forge/knowledge/GLOSSARY.md

| Term | Meaning | In code |
|---|---|---|
| Forge Relay | The service a Mac and its phones each connect out to. It passes their bytes, stores none and can't read them. Anyone may host one. | `relay/` |
| Place | Where one Mac is reached on a relay. Its id comes from a key only the Mac has. | `forge_phone::relay`, `relay/src/place.ts` |
| Door | 16 random bytes that let one paired phone in at a place. The Mac tells the relay which are open. | `phone.toml` `door` |
| Relay pass | The string that lets a Mac open a place on a relay. | Keychain `phone/relay-pass`, the relay's `PASSES` |
| Paired phone | An iPhone whose two keys this Mac holds, after you confirmed it on the Mac. | `phone.toml`, `forged::phone` |
| Pairing code | The text in the QR code `forge phone pair` shows: the place, the Mac's key's hash, a secret for one try, the relay's address. | `forge_phone::pairing` |
| Phone surface | The methods, events and shapes a paired phone gets, with a version of its own. | `forge_proto::phone`, `forged::phone::calls` |
| Signed answer | A phone's `once` or `deny` to a permission, budget, run start or gate, signed after Face ID over the ask as shown. | `forged::phone::answers`, `forge_phone::answer` |
| Question (to you) | An ask a bot makes with `ask_you`: what it's about, the question, up to four choices. You answer with a choice or in words. | `Ask::Question`, `question.answer` |
| Picture | A PNG or JPEG forged keeps for a message, written again by forged before anything opens it, with a trust label. | `pictures` table, `image.put`, `image.get` |

"Question (between bots)" stays as it is.

### 13.3 AGENTS.md, `never_paths` and the rules

- **AGENTS.md, Rules.** The sentence that lists the code that decides what bots may do gets, after
  `forge-proto`: "and what reaches forged from outside the Mac (`relay/`, `crates/forge-phone`,
  `apps/ios/phone`, `forged/src/phone.rs`, `phone/`)".
- **AGENTS.md, Layout** gets `forge-phone/    the connection between a paired phone and the Mac`
  under `crates/`, and at the top level
  `relay/            Forge Relay: a Cloudflare Worker (TypeScript), also run on workerd` and
  `apps/ios/         the iPhone app; apps/ios/phone is forge-phone for Swift`. `scripts/check.sh`'s
  line gets "the relay's tests".
- **AGENTS.md, Commands** gets:

  ```sh
  (cd relay && pnpm install --frozen-lockfile && pnpm run check && pnpm test)   # the relay, in workerd on this Mac
  cargo run -p forge-testkit --bin forge-fake-phone -- pair <code>   # a phone without an iPhone
  ```

  and "Never deploy the relay, change its secrets or send a notification without Onur's OK."
- **`forge/forge.toml` and §22.2,** `never_paths` gets:

  ```toml
    "relay/**",                                   # who may pass bytes to a Mac
    "crates/forge-phone/**", "apps/ios/phone/**", # the keys, the TLS, the pairing code
    "crates/forged/src/phone.rs", "crates/forged/src/phone/**",   # what a phone may call
    "crates/forged/src/pictures.rs", "crates/forged/src/pictures/**",  # bytes from outside, decoded
  ```

- **forge-rust-style,** the table of who may depend on what, gets
  `| forge-phone | rustls, aws-lc-rs, sha2, serde, serde_json, thiserror; with link: tokio, tokio-tungstenite, futures-util, tokio-rustls, rustls-platform-verifier. No crate of Forge; without link no clock and no I/O |`,
  `forged`'s "everything above" then includes it. `forge`'s row stays as it is: it draws the QR
  code from the text forged gives it, with `qrcode`, which is no crate of Forge.
  The rule on `unsafe` gets: "`apps/ios/phone` is outside the workspace because UniFFI writes
  `unsafe`; nobody writes any there by hand."
- **New dependencies,** each with its sentence in the commit that adds it, and each to pass
  `cargo deny` and Rust 1.89: `tokio-tungstenite` (the standard library has no WebSocket and
  reqwest doesn't speak it), `image` (decoding and encoding PNG and JPEG isn't something to write
  by hand), `qrcode` (the QR code in the terminal), `uniffi` (in `apps/ios/phone` only). `rustls`
  and `aws-lc-rs` are in `Cargo.lock` today through reqwest and get named.
- **`deny.toml`.** UniFFI's license is
  [MPL-2.0](https://github.com/mozilla/uniffi-rs/blob/main/uniffi/Cargo.toml), which the list in
  `deny.toml` doesn't allow. The workspace's list stays as it is. `apps/ios/phone/deny.toml` is a
  copy of it with `"MPL-2.0"` added and with `targets = ["aarch64-apple-ios",
  "aarch64-apple-ios-sim", "aarch64-apple-darwin"]`, and only that crate is checked against it. No
  crate of the workspace may depend on `uniffi`. Onur allowed it ([§16](#16-settled-questions)).

### 13.4 docs/ios-setup.md

- "**Log in from the Mac**" names the command: `pnpm exec wrangler login`, in `relay/`
  ([§3.9](#39-deploying)).
- "**Make the key for notifications**" becomes two keys where Apple asks for an environment: one
  for Sandbox and one for Production, each with its Key ID. If Apple offers one key for both, one
  is enough and goes into both secrets ([§9.2](#92-the-gateway)).
- "To decide" gets: the app's id is also the gateway's `APNS_TOPIC`.

---

## 14. What this adds to ADR 42

None goes against a name, a method or a limit of the ADR. Each adds what the ADR left open, and
the app's spec has to know all of them. The ADR says the ones that change its own words.

1. **Two more commands on the Mac:** `forge phone relay <address>` and
   `forge phone answers <on|off>`, and `--relay` on `forge phone pair`. The ADR names `pair`, `list`
   and `remove`; moving relays and the switch it asks for need a way in.
2. **The Swift package is built from `apps/ios/phone`** (crate `forge-phone-swift`), a wrapper
   around `crates/forge-phone`, because UniFFI's code is `unsafe` and the workspace forbids that.
   It joins the protected paths.
3. **Pairing rides in `session.hello`** (`pair`), so nothing is added to the list of methods. The
   hello's answer on a phone has `mac`, `relay`, `signed_answers`, `number`, `push` and, at
   pairing, `paired`. `answer_key` is left out by a phone that has no Face ID or Touch ID.
4. **"Each knowing the other's key from the QR code"** is, exactly: the phone knows the Mac's key
   from the code; the Mac learns the phone's two keys in the pairing that the code's secret lets
   in, and you confirm six digits.
5. **The id on a write is `request_id`,** a UUID in the params.
6. **Two tools beside `ask_you`:** `view_picture` and `show_picture`. A bot's picture is a message
   of its own in the run's channel, not part of its streamed reply. `ask_you` has `about` beside
   the question and the choices, for Waiting's list.
7. **Pictures:** at most 4,096 on a side, 4 on a message, kept 180 days. The app also sends sRGB
   and at most 2,048 on the longer side. `crates/forged/src/pictures/**` decodes bytes from
   outside and joins the protected paths.
8. **forged calls the gateway itself,** whichever relay it uses. The ADR says a relay someone
   hosts "sends through it"; here that relay has no part in notifications at all. The gateway asks
   for no pass and holds a key for each of Apple's two environments, and `phone.push` names the
   environment.
9. **What the app must do for forged's rules to hold:** close its socket when it leaves the
   foreground, at most 3 seconds after ([§3.4](#34-keepalive-reconnecting-and-two-connections-for-one-side)); send `session.ping` every 20 seconds while in front and end the connection when one
   isn't answered within 10; send its own `User-Agent`; follow the close codes of
   [§3.6](#36-what-it-answers-when-somethings-wrong), of which only 4403 stops it from trying
   again; drop its keys when a pairing's hello gets no answer.
10. **New words:** place, door, relay pass, pairing code, phone surface, signed answer.
11. **Two new error codes,** `TOO_MANY` (9) and `TOO_LONG` (10), and forged holding the Mac awake on mains
    power while an ask a phone may answer waits ([§16](#16-settled-questions)).

---

## 15. What couldn't be confirmed

| What | How to find out |
|---|---|
| That `observability.enabled: false` turns off every log of a Worker. Cloudflare's page documents turning logs on, and `invocation_logs: false` | After R4's deploy, open the Worker's Observability page; it must be empty after a pairing |
| That a Worker's `fetch` reaches Apple's servers, which speak HTTP/2 only | One notification to the sandbox from the deployed relay, in R11 |
| That `wrangler secret put` follows `code_update_strategy` | Put `PASSES` again while a fake phone is connected and see whether its socket is cut |
| Which `wrangler.json` fields `workerd serve` takes, how it takes TypeScript, and whether it has the rate limit binding | `pnpm exec workerd serve -h`, in R12 |
| That the rate limit binding and the `eu` jurisdiction work on the free plan. Their pages don't name a plan | R4's deploy fails or doesn't |
| That a `workers.dev` address doesn't answer forged's or the app's `User-Agent` with error 1010 | The first connection of R4, and the app's first |
| How long Cloudflare leaves a WebSocket open that only pings. Its pages give no time | Leave R4's forged connected for a day and count its reconnects in the log |
| What a `workers.dev` Worker answers once the free plan's day is used up | Cloudflare's limits page says error 1027; nothing to do but know it |
| That `tokio-tungstenite`, `image` and `qrcode` build with Rust 1.89 and pass `deny.toml` | `cargo +1.89 check` and `cargo deny check` when each is added; an older release of the crate otherwise |
| Apple's pages on notifications opened only as their data files, not as pages; the Secure Enclave's attributes in [§4.1](#41-keys) weren't opened today and are the app's spec's to check | [Apple's pages](https://developer.apple.com/documentation/usernotifications/sending-notification-requests-to-apns); the key's form at Apple shows whether it asks for an environment |
| Whether Cloudflare's terms allow a relay for other people | Only Cloudflare can say, in writing (ADR 42) |

Found out on 2026-12-26 with a throwaway crate (the app's spec, §17): aws-lc-rs 1.20.0 builds for
`aarch64-apple-ios` and the simulator with no tool but Rust's two targets and Xcode, so `ring` isn't
needed. In the simulator the handshake of [§4.2](#42-the-connection) ran with raw keys both ways and
the phone's key signed with by Swift; with the provider as it comes, the two ends agreed on their
keys by `X25519MLKEM768`. It hasn't run on an iPhone.

Found out in R1: `@cloudflare/vitest-plugin` runs hibernating WebSockets, and its
`evictDurableObject` makes an object hibernate in a test, so "the doors still hold after hibernation"
is one of the relay's own tests.

Checked on the makers' pages on 2026-12-24: hibernating sockets aren't charged while they sleep and
outlive a code update; pings aren't charged and don't wake an object; 20 incoming messages count
as one request; a received message may be 32 MiB; the free plan's 100,000 requests and 13,000 GB-s
a day; the `eu` jurisdiction and what it doesn't cover; `code_update_strategy`; `wrangler login`,
`deploy` and `secret put`; `workerd serve` with a `wrangler.json`; rustls 0.23.49's raw public keys
for both sides, `SigningKey` and `verify_tls13_signature_with_raw_key`; UniFFI's Swift types and
traits Swift implements; Apple's hosts, headers, 4,096-byte payload, token rules and answers.

---

## 16. Settled questions

Onur said yes to each on 2026-12-24 (ADR 42, "Settled").

1. **A picture may show a secret.** forged can't look into pictures. A screenshot a bot posts goes
   to your phone as it is, and a picture a bot views goes to Anthropic as it is. Accepted, as
   §16.9 accepts that a command's output goes to Anthropic.
2. **forged keeps the Mac awake for an ask,** on mains power only, while a run waits on an ask a
   phone may answer ([§5.2](#52-the-connection-out)). Without it, "A bot needs you" often leads to
   a Mac that fell asleep.
3. **Which asks ring the phone:** every question, mention, permission, budget, run start and gate
   that still waits after 20 seconds, whoever started the run. The Mac's own notifier tells only
   of runs a routine or a workflow started, so the phone also rings when you leave an ask of your
   own chat unanswered at the Mac. "One until you open the app" keeps it quiet.
4. **Pictures are kept 180 days,** as long as events.
5. **The app's Rust may depend on UniFFI,** whose license is MPL-2.0, for `apps/ios/phone` alone
   ([§13.3](#133-agentsmd-never_paths-and-the-rules)). It asks that UniFFI's own files stay open,
   which they are, and nothing of Forge's code.
