# 37. Bots read some sites in a Chrome of yours, through Forge's own extension

Date: 2026-12-23 · Status: accepted (Onur, 2026-12-23), the spec's words still to come

## Context

`forge browser` is a headless Chrome with an empty profile (ADR 7). Some sites show it nothing: they
want a sign-in or an everyday browser. Birddog, the factory that looks for Formstep's customers,
needs Google and Reddit, and Google's index can lag behind Reddit by hours.

Onur asked for "a custom forge extension that can be used similarly like the Claude extension, but
instead not have chat inside Chrome, but only allow Forge bots to use it", which "Forge can use on
any project", installed "on separate profile with read-only account for Reddit". "The goal is to just
let it read and not write anyways." Onur knew of Reddit's rules on automated reading and of the risk
to the account, and decided to have Reddit too, as Stepradar already reads it.

Other ways weighed:

- **`claude --chrome`** drives the Chrome you use, and its extension refuses Reddit. ADR 7 still
  rules it out for bots.
- **A profile that `forge browser` keeps.** The bot could click and type where you're signed in, and
  a headless Chrome is what these sites turn away.
- **An open port or a debugging port on your Chrome.** Any program on the Mac could use it, and a
  debugging port does everything.

## Decision

- **Forge Reader is an extension that opens a page, reads its words and closes it.** It has no code
  that clicks, types or submits, and takes nothing from forged but an address. What it runs in a page
  is its own fixed function.
- **It asks, forged answers.** Chrome starts `forged reader` (native messaging, no port), which passes
  one kind of message each way: "this is what the last page said, which is next?" and an address.
  The extension can call nothing else in forged, as `forged reader` makes that one call itself.
- **You keep the list of sites, in Chrome.** The extension starts with none. You add one in its
  settings, and Chrome asks you to allow it, so no bot, factory or template can add one. The tab a
  page is read in opens nothing but `https` pages of those sites: a rule in Chrome itself blocks the
  rest, wherever a page sends it. forged refuses such an address too, before anything opens.
- **It keeps nothing.** A download that starts while a page is read, or in the minute after, is
  cancelled and its file removed, whoever started it: the profile is the bots'. A page can start one
  that its site is slow to give, so that it comes when the page is closed.
- **It follows a page that goes on to another by itself**, as one that says "One moment" does, up to
  three times, and gives the last. It does nothing to get past one that waits for a person.
- **One Chrome profile at a time.** Install it in a profile of its own, signed in only to what bots may
  read. While one profile is the reader, another is refused.
- **Bots read with `forge browser read <address>…`**, ruled, asked about, journaled and redacted like
  any `forge browser` line. One line names up to ten `https` addresses.
- **The taint rule stays whole** (spec §16.1). A page read this way taints the run, and a tainted run
  asks before its next `read`. So a bot names all its addresses at once, before it has read any.
  A scout that has to search first and then open what it found does it in one call of its factory's
  own MCP server, which you wrote or trusted, with `forge reader read`.
- **It behaves.** One page at a time, eight seconds between two of the same site. After a 429, or two
  403s in a row, forged leaves the site alone for half an hour and says so. Nothing hides that a
  program reads.
- **`forge reader install`** writes the extension and Chrome's note of where `forged reader` is. You
  load the extension yourself.

## Consequences

- A bot can read what the profile's accounts can see on the sites you listed. That's why it's a
  profile of its own.
- Opening an address is a request in your name. Forge can't tell an address that only shows a page
  from one that does something when it's opened (a sign-out link). The account being one for reading,
  and the short list of sites, are what limits that.
- There is no Forge proxy in that Chrome: a page there loads whatever it loads for you.
- The extension asks for more of Chrome than reading alone needs: `declarativeNetRequest` for that
  rule, `webRequest` to see what a site answered (it can't change a request), `downloads` to cancel
  them.
- An address can carry words a bot chose to the sites on the list, but to no other. As with `goto`, a run that has read
  untrusted content asks first.
- What needs a key press isn't read: ChatGPT answers only after Return.
- Spec §11 says bots never use your Chrome profile. The words that change are proposed in
  `docs/PROGRESS.md`, under "Needs you".

## Changed on 2026-12-24: it acts too, and has another name

Forge Reader is the Forge extension now, set up and used with `forge chrome-extension`. On the sites
you switch on, bots click and type (ADR 43). What's above holds for the sites you only list.
