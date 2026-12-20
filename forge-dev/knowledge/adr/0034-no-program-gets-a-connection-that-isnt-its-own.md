# 34. No program gets a connection that isn't its own

Date: 2026-12-20 · Status: proposed; Onur's to accept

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

- **One lock** in `forged/src/platform`: starting a program holds it, and so does accepting a
  connection, from the accept until the mark is set. Both are a single call that doesn't wait
  (`poll_accept`, `spawn`), so it's never held across an `.await`.
- **Every start of a program in forged goes through one function** that holds it: the command
  runner, git, Claude Code, Chrome, MCP servers, notifications. A test fails when one is started
  another way.
- **What's left is written down, not hidden:** sockets forged opens itself, whose making isn't
  ours to wrap (they're made inside the HTTP client), and pipes.

The other way covers everything: `POSIX_SPAWN_CLOEXEC_DEFAULT`, with which a program gets only
what it's given. The standard library doesn't offer it and the workspace forbids `unsafe`, so it
needs a crate that wraps it, or one of our own with that rule lifted. Better later, if such a
crate proves itself.

## Consequences

- It changes the command runner, `server.rs`, `runs/claude.rs` and git's start: Onur reviews it.
- Programs start one after another instead of at the same time. Starting one takes about a
  millisecond, so nobody should notice; to be measured when it's built.
- The probe becomes a test: many connections beside many programs, none of which sees a socket.
