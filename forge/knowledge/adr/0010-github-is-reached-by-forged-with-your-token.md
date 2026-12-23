# 10. GitHub is reached by forged with your token, bound to GitHub's address

Date: 2026-12-18 · Status: accepted for 0.x, may change (Onur, 2026-12-22, with `candidate/0.1`)

## Context

The spec has forged use GitHub's API directly for what gates a merge or starts a workflow
(§9.1, §13): opening pull requests, reading required checks, merging with a pinned SHA, and
the `pull_request` trigger. It doesn't say how a project is tied to its repository, where
the token lives, how often forged looks, or how it merges.

## Decision

- **`forge github connect [owner/name]`** ties a project to a repository, by default the one
  its `origin` names, and takes a token (typed hidden, or from stdin). forged checks it
  against the repository before keeping it; a token GitHub refuses, or one too short to be a
  token, isn't kept, and isn't said back. `forge github disconnect` forgets the tie.
- **One token a factory, on this Mac:** the secrets store keeps it as
  `<factory>/github-token`, with the API address it was given for. It's sent to that
  address only, over https or to this Mac, and never through a redirect to another origin.
  Bots' secrets can't be named this (their names are capitals, digits and `_`, so none has
  a `-`, which matters where the store doesn't tell case apart, as the files store on APFS
  doesn't), and bots never see it: forged makes every call.
- **forged looks about once a minute** at each connected repository an automation watches,
  newest change first, by GitHub's tag for the first page (an unchanged answer doesn't
  count against the rate limit) and the newest change it saw. Its first look only writes
  down what is. A pull request opened before it was there all along, also one that look
  didn't read (it reads the newest 1000): when it's first seen, only its merge or close is
  told, if that came after the first look; a push or review before then isn't. One look
  reads the reviews of at most 20 pull requests and leaves the rest to the next, which
  goes on from the last it read. A review is new if it was given (GitHub's
  `submitted_at`, not its number, which a review gets when it's begun) after the last one
  read, or, if none was read, after the pull request was last seen to change; each review
  is its own event, even of the same commit.
- **A pull request's commit is fetched from GitHub with your token** (`refs/pull/<n>/head`)
  for the run it starts (Onur's decision, 2026-12-18), so a private repository works over
  https. forged's git fetches from the address forged makes from the API address and the
  connected repository, not from `origin`, which a bot could write: `github.com` for
  `api.github.com`, a GitHub Enterprise's host for its `/api/v3`. The token is written to
  git's file 3 alone, through a shell that moves its stdin there: it's in no variable or
  argument a process list shows. The only credential helper git has is forged's, which holds
  no secret and hands on what's on file 3 only when git asks for that protocol, host and
  repository; git follows no redirect, and starts no `gc`, maintenance or alternates
  program while it has the token. forged's git is found on `PATH` in folders named from `/`
  only. A project whose own config (`.git/config`, a worktree's, or a file either includes)
  sets another address for an address (`url.*.insteadOf`, `remote.<url>.url`), any `http.*`
  setting, a remote's proxy or helper, an include or a credential setting isn't given the
  token, and its fetch fails. Your own global settings, a proxy say, are kept.
- **A merge is a squash merge pinned to the commit that was checked;** if the branch moved,
  GitHub refuses it and forged says so.
- **A pull request's title and who opened it are untrusted:** fenced as such for the bot,
  and the run is tainted.

## Consequences

- A token in the secrets store is readable by anyone who can read your Keychain, as other
  secrets are (ADR 8).
- A renamed repository's address redirects, which forged's git doesn't follow: its pull
  requests' commits aren't fetched until the project is connected to the new name.
- What git and the programs it starts are given on file 3 they can read, as they can read
  your git credentials; a bot's commands are never given it.
- Squash is the only merge method; a repository that allows only merge commits or rebases
  refuses forged's merge until one is chosen per project.
