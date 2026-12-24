# 43. Bots act on the sites you switch on, through the Forge extension

Date: 2026-12-24 · Status: accepted (Onur, 2026-12-24), the spec's words still to come

## Context

ADR 37 gave bots a reader: Forge's own Chrome extension opens an address on a site its person
listed, gives the page's words and closes it. It could not click, type or send, by Onur's own words
then ("just let it read and not write anyways").

On 2026-12-24 Onur decided otherwise: "I want to move everything and make the forge reader a general
purpose extension that can take instructions from the bot, similar to claude extension", so that a
factory needs no Claude extension. Asked whether bots should act without asking on a site switched on
for it, after they have read a page that could try to trick them, Onur chose "Act without asking"
over an ask for each run and site, and over an ask for each action.

Tried on 2026-12-24, signed out: Google's results and ChatGPT's answers can be read by opening an
address alone. ChatGPT sends the question that its address holds by itself, and takes some seconds
over the answer. Google wraps a result's address in one of its own, which answers with a redirect.
So Birddog needs no acting; it needs a read that waits longer, and to be told where a redirect leads.

## Decision

- **Reading stays as ADR 37 has it.** A site you list is read only, until you say more.
- **A switch for each site, in the extension's settings: "Bots may click and type here."** It's off
  as a site is added, it's kept in Chrome, and no bot, factory, template or forged can turn it on.
  The switch is the permission: there, a run acts without asking, also once it has read untrusted
  content (an exception to spec §16.1). Its bot's rules still come first, and `never` still refuses.
  Of two listed sites where one is under the other, the nearer one counts: `mail.example.com` can be
  read only while `example.com` is switched on.
- **`forge browser chrome <command>`** steers a tab of the run's own in that Chrome: `goto`,
  `snapshot`, `click`, `fill`, `press` and `close`, spelled as for a run's own browser (ADR 7). Its
  refs come from the same script. `goto` and `snapshot` read, so they work on every listed site.
  In a tainted run, a `goto` to one that isn't switched on asks first, as `read` does. "Always"
  for one of these commands is for that one only: a yes to snapshots is none to clicks.
- **A page can't lead a tainted run where the run would have to ask.** Without your yes to that very
  step, Chrome keeps its tab to the sites you switched on, whatever a click or a page's own script
  opens, and the bot is told to `goto` the other one, which asks. Your yes to a step covers where
  its page leads by itself, on your list, until the next step.
- **A form is posted only to a site you switched on.** On the ones you only listed, Chrome opens
  addresses in a steered tab and posts nothing. A form that only opens an address, as a search does,
  goes where a link may.
- **The site is checked where the act happens.** The function that clicks or types looks at the
  address of the very page it runs in, in one go with the act, so a page can't move on to another
  site between the check and the click. forged refuses such a step too, before it's sent. As you
  change a switch or the list, Chrome's rules for the open tabs change with it.
- **It asks Chrome for nothing more.** Steps are done by a script in the page
  (`chrome.scripting`), so Chrome itself still refuses the extension every site you didn't list.
  The other way, `chrome.debugger`, sends real input, but works on every page of every tab: what
  you listed would then be kept by Forge's code alone.
- **It never fills in a password, a one-time code or a payment card, and picks no file.** A field
  counts as one by its type, by what it tells the browser to fill in (`autocomplete`), or by its
  name; one that says none of these can't be told apart. What fields hold is shown only on a site you
  switched on, and never of these: elsewhere someone may have typed it there.
- **One tab.** A link or form that would open another one opens in the same tab, which Chrome keeps
  to your sites. One that a page opens anyway is closed.
- **It's shown in its window while it's used**, and so is a page read with `--settle`: some pages
  write their words only while they're in view (ChatGPT holds its answer back). The window isn't
  brought forward. Chrome counts one that other windows cover as out of view unless it was started
  with `--disable-backgrounding-occluded-windows`, and a minimized one always. No page is told that
  it's in view when it isn't.
- **A tab ends with its run**, after ten minutes without a step, when forged goes, and when you load
  the extension anew.
- **Only opening an address waits** for the eight seconds that Forge leaves between two pages of a
  site. A click doesn't, also one that loads a page: a bot takes its time between two by itself.
- **It's called Forge in Chrome, "the Forge extension" elsewhere, and `forge chrome-extension` on
  the command line**, as Onur chose on 2026-12-24: it was Forge Reader (ADR 37), and doesn't only
  read any more. `forge reader` still works, unlisted, for the factories whose servers call it.
  Its key stays, and with it its id and your list of sites, and so do the folder it's installed to
  and the names inside Forge: `forged reader` is what Chrome starts, and one from before looks for
  it as `local.forge.reader`.
- **No `eval`, `console`, `viewport` or `screenshot` there.** The first runs a bot's code where you're
  signed in; the others need `chrome.debugger`.
- **`forge chrome-extension steer`** takes the same commands from you, or from a factory's own
  server, a line each, under the same switch. `forge chrome-extension read` gets `--settle
  <seconds>`, how long a page's words must stay the same before it's read, and with `--json` says
  where a page sent Chrome on to (`sent_on`). A bot is told only that site's name, as an address may
  carry a sign-in.

## Consequences

- On a site you switch on, a page's words may talk a bot into something, and it does it as the
  account that's signed in, without you. Switch on only where that account has nothing to lose, and
  stay signed out where you can.
- What a run read elsewhere can end up in what it types on a site you switched on.
- A page can tell a scripted click from a person's (`isTrusted`), and some ignore one. If a site that
  matters does, `chrome.debugger` is weighed again, as a decision of its own.
- An extension from before this one goes on reading. Asked to act, forged says to install it again.
- Birddog drops the Claude extension (its ADR 3).
- Spec §11 and §16.1 change. The words are proposed in `docs/PROGRESS.md`, under "Needs you".
