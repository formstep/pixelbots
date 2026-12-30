# Before building the relay and the iOS app: Onur's checklist

What only Onur can do before work on [the relay](spec-relay.md) and [the app](spec-ios.md) starts.
Checked on Onur's Mac on 2026-12-24: macOS 27.2.1, Xcode 27.3 with the iOS 27.3 simulator, Node 24,
pnpm, Rust, `gh` and Chrome are there.

## Start today, because it can take days

- [ ] **Join the Apple Developer Program** (99 USD a year) as an individual, on
      [developer.apple.com/programs/enroll](https://developer.apple.com/programs/enroll/) or in the
      Apple Developer app. Needs two-factor authentication on the Apple Account and your legal name;
      Apple may ask for a photo of an ID. A free account can't send notifications, and an
      app put on a phone with one stops opening after 7 days.

## On the Mac

- [x] **Install Xcode** from the App Store (27.3 or newer), open it once and let it install the iOS
      parts.
- [x] **Make it the one the command line uses.** It asks for your password:

      ```sh
      sudo xcode-select -s /Applications/Xcode.app/Contents/Developer
      ```

      ```sh
      sudo xcodebuild -license accept
      ```

- [x] **Add your Apple Account** in Xcode › Settings › Accounts.
- [ ] **XcodeGen:** `brew install xcodegen`. It makes the Xcode project from
      `apps/ios/project.yml`.
- [x] **Rust for iPhone:** `rustup target add aarch64-apple-ios aarch64-apple-ios-sim`.
- [ ] **Your team and the app's id:** `apps/ios/Config/Local.xcconfig`, which isn't committed.

## On the iPhone

- [x] **Its model and iOS version:** an iPhone 15 Pro on iOS 27.0, read from the Mac. The oldest iOS
      the app supports has to include it.
- [x] **Connect it to the Mac with a cable** and tap Trust.
- [x] **Turn on Developer Mode:** Settings › Privacy & Security › Developer Mode, which shows once
      you started pairing the phone with the Mac in Xcode. The phone restarts; then swipe up, tap
      Enable and enter its passcode.

## Cloudflare

- [x] **An account** on [dash.cloudflare.com](https://dash.cloudflare.com), with two-factor
      authentication on. The free plan is enough for one person: 100,000 requests a day.
- [ ] **Log in from the Mac,** once the relay's code is there. [The relay's spec](spec-relay.md) names
      the command; the browser opens and asks you.

## Once Apple has approved the membership

- [ ] **Make the key for notifications** in Certificates, Identifiers & Profiles › Keys: `+`, a name,
      Apple Push Notifications service. The `.p8` file can be downloaded once only. Keep it in your
      password manager. Never put it in this repository or in a chat: it goes to Cloudflare as a
      secret, put there by you.
- [ ] **Note the Key ID and the Team ID.** They're no secret, and the build needs them.

## To decide

- [ ] **The app's id**, such as `com.example.forge`, from a domain you own. It can't change once the
      app is on the App Store.
- [x] **What a phone may answer:** commands too, with Face ID
      ([ADR 42](../forge/knowledge/adr/0042-a-phone-reaches-forge-through-a-relay-that-cant-read-it.md),
      "Settled").

## Not needed now

A domain for the relay (it starts on a free `workers.dev` address), a paid Cloudflare plan, a
D-U-N-S number, Tailscale, and a voice service: the iPhone keyboard's dictation works in the message
field.
