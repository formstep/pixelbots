# 8. Secrets reach the commands granted them, never the bots

Date: 2026-12-16 · Status: accepted (Onur)

## Context

The spec kept secrets in the Keychain and used them only in forged: for pushes, pull
requests and merges, and for MCP servers' tokens. A bot's commands got none. `bot.toml`
refuses an `env` name that looks like a credential, so tokens never come from your shell.
That leaves a common need unmet: a `npm test` that needs a test API key or a
`DATABASE_URL`.

Orca keeps secrets per project, encrypted with the OS keychain, and can read them from
1Password or AWS Secrets Manager through your own CLI. It puts the values into the
environment of agents and terminals. Its docs don't say the values are kept from the
model. In Forge, anything in a model's context can be leaked by injected instructions
(§16), so that part isn't followed.

## Decision

- **Bots see names, never values.**
- **`bot.toml` grants a secret to command rules:**
  `secrets = [{ name = "STRIPE_TEST_KEY", commands = ["npm test", "npx playwright test …"] }]`.
  - When forged runs a matching command, after that command's own permission check, it puts
    the value in that command's environment under the secret's name.
  - The rest of the bot's commands never get it.
  - A bot can't ask for a secret: only you grant one, in `bot.toml`, a protected path
    (§8.6), or on the Secrets page.
- **A tainted run asks before a command of its gets a secret**, as it asks before sending
  anything outside (§16.1).
- **An answer gives only the secrets its ask named, each to the command it was named for.** A
  secret granted while the ask waited, or to the command as you edited it, isn't given, even
  if the ask named it for another command of the line: the line isn't run, and the bot's next
  ask names it.
- **A kept rule gives no secret its ask didn't name.** The rule an answer keeps may cover
  more than the command asked about (`npm test …` for `npm test --watch`), so it's compared
  with the bot's grants: if a command it covers would be given a secret the ask didn't name
  for each command the rule is kept for, only once or deny is offered. (That `npm test` in a
  line gets one says nothing of `npm test --watch` after it, though the second's rule covers
  both.) A rule proposed for the team is compared again when you accept it. Afterwards the
  rules in force decide: a secret you then grant to a command you already always allow is
  given without another ask, because you granted it.
- **A grant you take back is gone at once.** A live run's other rules stay as they were when
  it started; a secret it's given has to be granted both then and now. Otherwise a rule you
  keep for a new run, whose ask rightly names no secret, would give an older run one
  unasked. While the factory can't be loaded, Forge can't tell what's still granted, so a
  command that would be given a secret isn't run. A command line that has already started
  keeps what it was given: revoke the key itself where you made it if it must stop at once.
- **A grant you add reaches runs that start after it.** A run that goes on after forged
  restarted counts as one: it reads the factory again, like the rest of its rules.
- **A secret that isn't set on this Mac** stops the command. The bot is told the name, and
  the Secrets page shows it missing.
- **Per-factory names:** a secret is kept in the Keychain under the factory's name
  (`acme/STRIPE_TEST_KEY`). Factory files name secrets; each teammate sets their own values.
- **The Secrets page** (`/secrets`) lists every name with where it is used (bots, commands,
  MCP servers), whether it is set here, and when it was last used. Values can be set,
  replaced or deleted there, never shown.
- **The journal records the secret names** each command was given. Redaction already
  removes every value forged has read from what reaches the model, the chat and the log.
- Built in M3, next to `/connect`, which keeps MCP tokens in the same Keychain.

## Consequences

- **A granted secret reaches any code its command runs.** That includes code the bot just
  wrote, and the sandbox doesn't cut the network (§8.6, §21.2), so redaction can't stop that
  code sending it. This is an accepted risk (§16.9): grant bots only test or staging keys
  you can revoke.
  - When the proposal was made, it said such commands would run in a network sandbox. They
    can't: Seatbelt allows the network or doesn't, and a test key for a web service needs
    it. The sandbox stays the §21.2 open decision.
- Reading values from 1Password (`op://…`) is left for later.
