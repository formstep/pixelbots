# 69. The Mac app takes the terminal screens' place

Date: 2026-12-31 · Status: accepted (Onur, 2026-12-31). What decides who reaches your bots waits for Onur's yes
before `main`: answers, secrets, trust, the first launch, pairing with another Mac.

## Context

Forge's screens were a terminal's. Onur wants a product that anybody can use, with pictures of what the bots made, and
"to get rid of the TUI". The iPhone app had the chat, the board, the asks and the design in SwiftUI already. Onur also
wants the daemon on one Mac and the app on another, as the iPhone app does it.

## Decision

1. The Mac app is SwiftUI and shares the iPhone app's packages. What only the Mac has stands beside them in the same
   package, not in a copy.
2. It talks to `forged` as the terminal does, over the socket and the same methods. `forged` learns nothing of windows.
3. A Forge on another Mac is reached as a phone reaches it: the same pairing, the same relay, the same list of methods.
   A Mac gets nothing more for being a Mac.
4. `/` and `@` in the prompt work as in Claude Code, and each command says what it does as you type it.
5. The look is one for both apps: black, neutral, no accent hue, glass only where you write.
6. The terminal's screens (`crates/forge/src/tui*`) go once the app does what they do. The `forge` command stays.

## Alternatives

- **A web page served by `forged`.** Another way into the daemon to guard, and no Keychain, Enclave or microphone.
- **Tauri or Electron.** A second set of screens beside the iPhone's.
- **An own protocol between two Macs.** The relay's was reviewed and gives what's needed.

## Consequences

- Forge's screens need macOS 27. Another system has the command and nothing else.
- From another Mac you can't see results, files or knowledge, or change settings, until a phone may.
- Onur's app has to be signed by a team before it's given to anybody.
