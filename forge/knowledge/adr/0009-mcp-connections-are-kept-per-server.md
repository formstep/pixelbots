# 9. An MCP server's connection is kept for it, bound to where it is

Date: 2026-12-16 · Status: proposed (accept or say otherwise; listed under "Needs you")

## Context

The spec lists servers in `mcp/servers.toml` without secrets and keeps "their credentials in
the macOS Keychain (`/connect <server>` signs in or stores its token)" (§11). It doesn't say
how a credential is tied to its server, or how a local server, started with a command, gets
the API key it reads from its environment (most published servers do this, such as
`GITHUB_PERSONAL_ACCESS_TOKEN`).

`mcp/servers.toml` is a factory file, shared through git and changeable by bots' proposals
(it's guarded: an edit waits for your OK). A credential that follows the server's *id*
would go wherever an edited entry points.

## Decision

- **What `/connect` gives a server is its own, not a named secret.** One Keychain item a
  server: `<factory>/mcp/<server>`. Bots' secrets (ADR 8) and servers' connections don't
  share values; a key both need is set twice.
- **An entry says what `/connect` asks for:**
  - `auth = "oauth"`: you sign in, in your browser. Forge registers itself with the server's
    authorization server when that allows it, the browser comes back to a one-use listener
    on `127.0.0.1`, and the tokens are kept and refreshed as they run out.
  - `auth = "token"`: you type a bearer token.
  - `secrets = ["GITHUB_PERSONAL_ACCESS_TOKEN"]` on a local server: you type each variable's
    value; the server gets them in its environment, with nothing else of yours but the
    basic variables and the ones `env` lists.
- **A connection is bound to where the server was when you gave it:** its address, or its
  command line. If the entry now says otherwise, forged sends nothing and says to connect
  again. Trusting an edit to `mcp/servers.toml` doesn't move a connection.
- **A token is never sent over plain http** to anything but this Mac: such an entry doesn't
  load. A sign-in page that isn't https (or http on this Mac) isn't opened, and a server that
  names such an address for the sign-in's code and tokens isn't signed in to.
- **A server on this Mac is reached directly**, never through the proxy your environment
  names: over plain http the proxy would read the token.
- **A sign-in is sent only to who gave it.** If the server names someone else by now, or
  nobody, it isn't refreshed there.
- **Each value is redacted** like any secret, from what reaches the model, the chat, the
  journal and forged's log, where the SDK writes what a server answered. The journal records
  `mcp.connected` and `mcp.disconnected`, never a value.
- **Connecting or disconnecting starts the server again**, so a running one never keeps a
  token you replaced or removed.
  - A stop returns once the server is stopped: nothing is sent to it after, even if the run
    whose failed call was closing it is gone. Connecting and closing a remote server are
    tasks of their own, which nobody's giving up cuts short. Every request goes through one
    gate, which is shut when the connection ends or its start fails: the SDK would otherwise
    go on with the next request.
  - A sign-in under way is known from its start, so connecting again or disconnecting gives
    it up even before there's a page to show.
- **A refresh is waited for.** A server may take a refresh token once, so whoever stops a
  server waits up to 40 s for a refresh under way to be kept, and one that was waiting for it
  isn't begun. launchd gives forged 120 s to stop for the same reason: its 20 s could cut a
  refresh short, and you'd sign in again.
- **A request is sent on only within the server's own address.** A redirect elsewhere would
  take what a bot wrote to an address you never connected; it fails, and says so.
- **A server can't fill or hold up forged.** A connection lasts as long as forged, so what a
  server may leave in it is bounded: 16 of its requests at once, 4 MB of tools on 100 pages, no
  event stream but for an answer Forge waits for, and one asked for again at most once a
  second. Forge speaks MCP up to 2025-11-25: at the next version the SDK keeps every tool a
  server ever listed for as long as it's connected, and a server that answers with that one is
  refused. When a server ends its session, the SDK would begin another by itself, where the
  server could answer with any version; it doesn't, and Forge connects again itself. A server
  that speaks nothing older needs a fix in the SDK first.

## Consequences

- Changing a server's version in its command line (`@1.2` to `@1.3`) needs `/connect`
  again. That is the price of the binding; a server whose command changes isn't the one
  you gave the key to.
- A server given a key can do anything that key allows, and its tools' results reach the
  model (untrusted input, §16). Give servers keys with the least scope that works.
- Instances of one server refresh its sign-in one at a time, so a server that hands out a
  new refresh token with each refresh doesn't sign the others out.
