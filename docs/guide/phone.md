# Your iPhone, and a Forge on another Mac

Follow your bots and answer them from your iPhone, or from the Mac app on another Mac. Three things are
needed, in this order: a relay of your own, the app on the other device, and one minute to pair the two.

Forge runs on one Mac, and only there: that's where your code and your bots are. The other device and that
Mac each connect out to the relay, which passes bytes between them. They're encrypted from one end to the
other, and the relay has no key to read them.

## 1. The relay, once

It's a small program on your own Cloudflare account. The free plan is enough for one person: it allows
[100,000 requests a day](https://developers.cloudflare.com/durable-objects/platform/pricing/), and past that
the relay refuses until 00:00 UTC instead of costing something.

In the repository, on the Mac that runs Forge, with Node 24 and pnpm:

```sh
cd relay
```

```sh
pnpm install --frozen-lockfile
```

Then log in. The browser opens and asks you:

```sh
pnpm exec wrangler login
```

Put the relay on your account. The first time, Cloudflare asks which name your account's addresses should
have; anyone may see it, so it needn't be yours. At the end it prints the relay's address, such as
`forge-relay.example.workers.dev`:

```sh
pnpm exec wrangler deploy
```

Nobody can use it yet: it lets in only a Mac with a pass. This prints a new one, and under it the pass's hash.
Neither is written down anywhere, so keep the pass in your password manager:

```sh
pnpm run pass
```

Give the relay the hash. It asks for the value; paste **the hash**, not the pass:

```sh
pnpm exec wrangler secret put PASSES
```

**What each step changes, and how to take it back**

| Step | What it changes | To take it back |
|---|---|---|
| `wrangler login` | A login of yours is kept on this Mac | `pnpm exec wrangler logout` |
| `wrangler deploy` | A program called `forge-relay` on your account, with an address on the internet | `pnpm exec wrangler delete` |
| `wrangler secret put PASSES` | Who may use it | The same command with another hash. A Mac with the pass before isn't let in the next time it connects |

`wrangler delete` takes the relay away for good: every paired device is cut off until there's a relay again.
Your factory, your chats and your code aren't touched by any of these.

## 2. The app

**On an iPhone.** The app isn't in the App Store yet, so you build it. Connect the phone with a cable. Your
team and an id for the app go into a file that Git ignores, `apps/ios/Config/Local.xcconfig`:

```text
FORGE_BUNDLE_ID = com.yours.forge
DEVELOPMENT_TEAM = ABCDE12345
```

The team is in Xcode's settings, under Accounts. A free Apple Account works too; an app it puts on a phone stops
opening after 7 days, and is then built again. Then:

```sh
bash apps/ios/scripts/build-phone.sh
```

```sh
cd apps/ios && xcodegen generate && open Forge.xcodeproj
```

In Xcode, choose your phone at the top and press Run.

**On another Mac.** Build the Mac app there with `bash apps/mac/scripts/build.sh`, or copy `Forge.app` to it.
On its first screen choose **On another Mac**.

## 3. Pair them

On the Mac that runs Forge, open **Settings**, and under **Phones and other Macs** press **Pair…**. The first time
it asks for the relay's address and for the pass.

- **iPhone:** scan the code that shows.
- **Another Mac:** press **Copy the code**, and paste it there.

The code is good for two minutes. Both sides then show six digits. **Say yes only if they're the same:** that's
what makes sure that nobody stands between the two.

The same without the app, in a terminal:

```sh
forge phone pair --relay forge-relay.example.workers.dev
```

## What it may do

Read your projects, chats, cards and what waits for you; write; stop a run; answer. A command, a budget, and
what starts a bot need your face or finger on that device each time. The rest is answered on the Mac that runs
Forge: whether a card is done, a changed file that decides what bots may do, a new bot or project.

To take only answers without a face or finger from there:

```sh
forge phone answers off
```

## When it's lost, or goes wrong

- **A phone is lost:** press **Remove…** beside it in Settings, or the command under this list. It's shut out at
  once, also while the relay can't be reached.
- **"Your Mac isn't connected":** it's asleep or offline, or Forge doesn't run there. Runs stop while a Mac
  sleeps, and go on when it's awake.
- **"That code is used up or wrong":** it was there for longer than two minutes, or was used. Make a new one.

```sh
forge phone list
```

```sh
forge phone remove 1
```

Nothing tells you yet that a bot waits while the app is closed. That needs Apple's notifications, and those a
paid membership in the Apple Developer Program.
