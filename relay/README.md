# Pixelbots Relay

A Mac that runs Pixelbots and the iPhone paired with it each connect out to this relay, and it passes
bytes between them. The bytes are a TLS 1.3 connection between the two, whose keys the relay
doesn't have. It stores nothing and logs nothing.

It's one Cloudflare Worker with one Durable Object class, and needs no package when it runs. The
wire, the limits and what it answers are in [docs/spec-relay.md](../docs/spec-relay.md) §3.

| File | What's in it |
|---|---|
| `src/index.ts` | the routes, the limit for each address, the headers and the pass |
| `src/place.ts` | one Mac's place: its socket, its phones' sockets, the bytes between them |
| `src/wire.ts` | the numbers and messages of the wire |
| `src/refusals.ts` | every answer when something's wrong |
| `test/cases.json` | the wire as cases, which the relay of Pixelbots’ Rust tests passes too |
| `wrangler.jsonc` | the hosted relay's settings, with every log off |

## Its tests

They run in `workerd`, Cloudflare's runtime, on your own machine: no account, and no request to
Cloudflare. You need Node 24 and pnpm.

```sh
pnpm install --frozen-lockfile
pnpm run check     # types, and what the files may not say
pnpm test          # the wire's cases, and the rest
pnpm run try       # start `wrangler dev` and pass bytes between a Mac and a phone through it
```

From the repository's root, `cargo test relay_cases` runs the same `cases.json` against
`forge_testkit::relay`, the relay written again in Rust. Change a case or a number here, and both
have to follow.

`pnpm run pass` prints a new pass for a Mac and its hash for the relay. It writes neither down.

Hosting your own comes later (milestone R12 of the spec).
