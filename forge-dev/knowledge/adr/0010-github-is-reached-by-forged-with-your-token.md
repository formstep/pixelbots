# 10. GitHub is reached by forged with your token, bound to GitHub's address

Date: 2026-12-18 · Status: proposed (accept or say otherwise; listed under "Needs you")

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
  goes on from the last it read.
- **A pull request's commit is fetched from `origin`** (`refs/pull/<n>/head`) for the run it
  starts, by forged's git with its safety settings: no credential helper, no file remotes.
- **A merge is a squash merge pinned to the commit that was checked;** if the branch moved,
  GitHub refuses it and forged says so.
- **A pull request's title and who opened it are untrusted:** fenced as such for the bot,
  and the run is tainted.

## Consequences

- A token in the secrets store is readable by anyone who can read your Keychain, as other
  secrets are (ADR 8).
- A private repository whose `origin` is https can't have its pull requests' commits
  fetched: forged's git doesn't use your credential helper, so a run started by one fails
  where it can't find its commit. An ssh `origin` should work with your ssh agent, but
  isn't tested. Using the
  GitHub token for the fetch would need a way to hand it to git that a bot can't read; it
  waits for a decision (PROGRESS "Needs you").
- Squash is the only merge method; a repository that allows only merge commits or rebases
  refuses forged's merge until one is chosen per project.
