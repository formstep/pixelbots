# Pair an iPhone or another Mac

You only need this setup to use Pixelbots away from your main Mac.
[Set up the Mac](installing.md#install) first and keep it awake while you work.

1. Run a relay in your own Cloudflare account.
2. Build the app for your iPhone or second Mac.
3. Pair the devices.

Your bots run on the main Mac. Both devices connect to the relay and encrypt
messages end to end. The relay has no key to read them.

## 1. The relay, once

It's a small program on your own Cloudflare account. The free plan is enough for one person: it allows
[100,000 requests a day](https://developers.cloudflare.com/durable-objects/platform/pricing/), and past that
the relay refuses until 00:00 UTC instead of costing something.

From the `pixelbots` folder on your main Mac, with Node 24 and pnpm installed, run

```sh
cd relay &&
pnpm install --frozen-lockfile
```

Then log in. The browser opens and asks you:

```sh
pnpm exec wrangler login
```

Put the relay on your account. The first time, Cloudflare asks which name your account's addresses should
have; anyone may see it, so it needn't be yours. At the end it prints the relay's address, such as
`relay.example.com`:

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
| `wrangler deploy` | A Worker in your Cloudflare account at the address Wrangler prints | `pnpm exec wrangler delete` |
| `wrangler secret put PASSES` | Who may use it | The same command with another hash. A Mac with the pass before isn't let in the next time it connects |

`wrangler delete` takes the relay away for good: every paired device is cut off until there's a relay again.
Your factory, your chats and your code aren't touched by any of these.

## 2. The app

**On an iPhone.** Connect the phone to your Mac. From `relay/`, run `cd ..`
to return to the `pixelbots` folder. Create `apps/ios/Config/Local.xcconfig`
with your own bundle ID and Apple team ID. If you already have this file, keep your existing settings so your paired phone keeps its identity. Git ignores this file.

```text
PIXELBOTS_BUNDLE_ID = com.yours.pixelbots
DEVELOPMENT_TEAM = ABCDE12345
```

Find your team in Xcode under **Settings** and **Accounts**. To build the app, run

```sh
rustup target add aarch64-apple-ios aarch64-apple-ios-sim &&
bash apps/ios/scripts/build-phone.sh &&
cd apps/ios && xcodegen generate && open Pixelbots.xcodeproj
```

In Xcode, choose your phone and press **Run**. Enable Developer Mode if prompted.
With a free Apple Account, rebuild the app after seven days.

**On another Mac.** Build the Mac app there with `bash apps/mac/scripts/build.sh`, or copy `Pixelbots.app` to it.
On its first screen choose **On another Mac**.

## 3. Pair them

On the Mac that runs Pixelbots, open **Settings**, and under **Phones and other Macs** press **Pair…**. The first time
it asks for the relay's address and for the pass.

- **iPhone:** scan the code that shows.
- **Another Mac:** press **Copy the code**, and paste it there.

The code is good for two minutes. Both sides then show six digits. **Say yes only if they're the same:** that's
what makes sure that nobody stands between the two.

The same without the app, in a terminal:

```sh
pixelbots phone pair --relay relay.example.com
```

## What it may do

Read your projects, chats, cards and what waits for you; write; stop a run; answer. A command, a budget, and
what starts a bot need your face or finger on that device each time. The rest is answered on the Mac that runs
Pixelbots: whether a card is done, a changed file that decides what bots may do, a new bot or project.

To take only answers without a face or finger from there:

```sh
pixelbots phone answers off
```

## When it's lost, or goes wrong

- **A phone is lost:** press **Remove…** beside it in Settings, or the command under this list. It's shut out at
  once, also while the relay can't be reached.
- **"Your Mac isn't connected":** it's asleep or offline, or Pixelbots doesn't run there. Runs stop while a Mac
  sleeps, and go on when it's awake.
- **"That code is used up or wrong":** it was there for longer than two minutes, or was used. Make a new one.

```sh
pixelbots phone list
```

```sh
pixelbots phone remove 1
```

Nothing tells you yet that a bot waits while the app is closed. That needs Apple's notifications, and those a
paid membership in the Apple Developer Program.
