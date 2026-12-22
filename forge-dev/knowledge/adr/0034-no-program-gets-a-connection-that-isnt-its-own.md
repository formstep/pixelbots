# 34. No program gets a connection that isn't its own

Date: 2026-12-20 · Status: accepted for 0.x, may change (Onur, 2026-12-22, with `candidate/0.1`)

## Context

A program inherits every descriptor of forged's that isn't marked close-on-exec. On Linux a
connection is accepted with that mark (`accept4`). macOS has no such call, so mio accepts and
marks it in a second one, and a program another thread starts in between keeps a copy for as
long as it lives. It's the same for a socket forged opens itself, and for pipes.

What a program could do with a copy, read from the code and not tried:

- **The `forge` client's connection** (`server.rs`): it would hold forged's end. It could read what
  you send, a secret's value from `forge secret set` included, and write answers that aren't
  forged's, such as a false list of asks. It couldn't send requests as you: that takes your end.
- **A page's connection to the browser's proxy:** the same, for plain HTTP.
- **Connections forged opens** to GitHub, Sentry or an MCP server: over TLS it can only break or
  hold them. To an MCP server on plain HTTP it could read and write.

In every case the connection stays open after forged closes it. That is the likely cause of a
proxy test that once waited 5 s for a hang-up, in `check.sh`'s first run on `main`.

Counted with a probe on this Mac (tokio 1.54.2, two threads, one connection open at a time, a new
one as soon as the last is closed, some 70,000 a second):

| | programs that had a socket of someone else's |
|---|---|
| accepting beside starting programs | 54 of 6,000 |
| the same, a lock around each | 0 of 6,000 |
| accepting and connecting in one process | 266 of 4,000 |
| the same, the lock around accepting alone | 18 of 4,000 |

The gap is about a tenth of a microsecond per connection, and forged accepts a few a minute, so
in real use it's rare. A bot can't widen it: its sandboxed commands can't connect to forged.

## Decision

- **One lock** for the whole process, `forge_core::descriptors`: it's in `forge-core` because
  both crates that start programs, `forged` and `forge-mcp`, reach it there, and a lock of each
  crate's own would protect nothing between them. `unshared(|| …)` does one call under it;
  `polled(…)` makes each try of a listener's `poll_accept` one such call. Neither can hold it
  across an `.await`, and a step must not wait in it.
- **Under it:** starting a program (`platform::process::{spawn, output, output_blocking}`, and
  `forge-mcp`'s MCP servers), with the pipes to it, which are made as it starts, so the GitHub
  token's pipe to `git` too; accepting a connection; making a listener; the command runner's
  pipes between commands; and the browser proxy's own connections.
- **Left:** what a library makes itself, such as the HTTP client's connections to GitHub,
  Sentry or an MCP server, and the system's name lookups. Over TLS a copy can only break or hold
  them.
- **Tests:** `forged/tests/descriptors.rs` reads the source of both crates and fails on a start,
  accept, listener, pipe or connection made outside the lock, or on a second lock; and starts
  800 programs while connections come from another program as fast as they go, then while pipes
  are made, and fails if one has a socket or a pipe it wasn't given. With one side outside the
  lock, 7 to 16 of the 800 got an accepted connection and over a hundred a pipe.

The other way covers everything: `POSIX_SPAWN_CLOEXEC_DEFAULT`, with which a program gets only
what it's given. The standard library doesn't offer it and the workspace forbids `unsafe`, so it
needs a crate that wraps it, or one of our own with that rule lifted. Better later, if such a
crate proves itself.

## Consequences

- It changes the command runner, `server.rs`, `runs/claude.rs` and git's start: Onur reviews it.
- Programs start one at a time. Starting one holds the lock for about 0.1 ms (200 starts each of
  `true`, `sh`, `git` and `sandbox-exec`; the longest 0.29 ms; a program never started before,
  0.2 ms), so nobody should notice. A start that hung inside the system would hold up accepting
  too, where before it held up one thread.
