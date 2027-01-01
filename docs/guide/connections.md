# Connections

## Projects

A project is something your bots work on, with a board of its own. It has a name, what it's about,
its bots, and the folder they work in. Several projects may work in one folder, as when you build
two features of one app at the same time.

**Tell the lead what you want.** Type `/new-project customers want their orders as CSV`, or just
write it in the factory's chat. The `+` in the Mac app's sidebar puts the command in the prompt;
it sends nothing until you do. The lead may ask you a
question or two, then proposes the project: what its bots are told, its bots, its folder and its
first cards. The ask is in Waiting and shows all of it, and what your yes starts at once, what waits
for another card and what goes to Backlog. If one of your routines starts on the new cards, the
ask names it. Read a long proposal to its end before accepting it. Yes makes the project with
all its cards; no makes nothing.

If the lead had read something from outside, the ask says so at its top, and no card starts its bot:
the cards go to Backlog. If something changed while the ask waited, such as a bot that's gone or a
folder that's linked somewhere else, yes makes nothing and says why.

The lead can also propose another set of bots for a project that's there, or other instructions. You
see both as they were and as they'd be.

This takes a line in `bots/lead/bot.toml`, under `[permissions]`: `projects = "ask"`. The lead Pixelbots
suggests has it. There's no `always`: you say yes to each project.

If nobody you have can do a part of it, the proposal may bring a new bot. It comes first in the ask,
and the same yes makes it: see [Let the lead add one](bots.md#let-the-lead-add-one).

**Or make one yourself,** from a shell:

```sh
pixelbots project new csv-export --about "Orders as a CSV file" --bots backend-developer,tester --folder shop
pixelbots project change csv-export --about "Orders and returns as CSV files"
pixelbots project list
```

`change` takes the same options as `new`, and leaves what you don't name as it was. Both take
`--columns` for [a board with columns of its own](board-and-routines.md#columns-of-your-own).

**To delete one:**

```sh
pixelbots project delete csv-export
```

It says how many cards and files go and asks first. **Nothing brings them back**: the board, the chat, the
files and what the bots remembered of that project are erased, and Pixelbots’ older copies of its database
with them, so [going back to an older day or build](installing.md#go-back) isn't possible from those. Your
folder, its branches and the bots stay. While something still works or asks there, while a card has
work that can't be committed, or for the main project, Pixelbots says why it won't. No bot can delete a project, and nor can a phone.

**The main project** is made with the factory, and named after the folder with your code. What you
ask in the factory's chat, or on a bot's page, is for the main project; work for a card is for the
project its card is in. Work already started keeps its project.

A bot asked in chat works in your checkout, in the files you have open: commit or stash your
own work first if you want it kept apart. A card's bot works in a copy. A project without a folder is fine too: its bots work
without files.

## Folders

Where a folder is belongs to your Mac alone, so each teammate links their own under the same name.
Link it first, then name it for a project:

```sh
pixelbots folder link shop ~/code/shop
pixelbots project change csv-export --folder shop
pixelbots folder list
```

Linking `shop` again with another path says that it has moved. Don't link the factory's folder:
bots never change files there.

Work on a card happens in [a copy of its own](board-and-routines.md#where-a-cards-work-is). To
include files that Git ignores, name the ones the bot needs with `--bring`.

```sh
pixelbots folder change shop --bring node_modules,.env
```

Keep copies on for automatic backlog picks. With copies off, cards you start manually can
work in your checkout at the same time. They share files and staged changes. Finish one
before starting another. Cards that already have a copy keep using it.

```sh
pixelbots folder change shop --copies off
```

Before a finished card's work [comes into your branch](board-and-routines.md#your-yes-brings-the-work-in),
Pixelbots can test it. Name each command that has to pass, in one line, as it takes the place of the ones
before:

```sh
pixelbots folder change shop --check "cargo test" --check "cargo clippy"
```

Only you can set these. `--bring none` brings nothing again, `--check none` tests nothing, and
`--copies on` switches copies back on.

`pixelbots folder unlink shop` makes Pixelbots forget the folder and its connection to GitHub. What's in
it stays. Pixelbots refuses while a project works in it: give each of those another folder first, or
none (`--folder none`). A project can't get another folder while one of its runs or workflow runs
hasn't ended.

Routines start only for what's committed after a folder's first project began to work in it. A
commit there starts a routine once, however many projects share the folder.

## GitHub

Connect a folder to its repository on GitHub with a token that can read it. The token is typed
hidden and kept on this Mac, one for the factory:

```sh
pixelbots github connect acme/shop --folder shop
pixelbots github disconnect
```

Without `acme/shop`, Pixelbots takes the repository the checkout's `origin` names; without `--folder`,
the main project's folder. `disconnect` forgets the token and every folder's repository. Pixelbots
looks at the repository about once a minute, so routines on `pull_request` start (see
[board-and-routines.md](board-and-routines.md)). Opening and merging pull requests isn't
built yet: workflows stop before it.

## MCP servers

An MCP server gives bots more tools. List the servers once for the factory, with no secrets in
the file: a local one by the command that starts it, a remote one by its address.

```toml
# mcp/servers.toml
[[server]]
id = "github"
command = ["github-mcp-server", "stdio"]
secrets = ["GITHUB_PERSONAL_ACCESS_TOKEN"]

[[server]]
id = "linear"
url = "https://mcp.linear.app/mcp"
auth = "oauth"
```

`secrets` are the variables a local server is given, with values you type on each Mac. A remote
server's `auth` is `"none"`, `"token"` or `"oauth"` (you sign in, in your browser). A server
that keeps state between calls can have one instance per run: `instances = "per-run"`.

A program named without its folder, as `github-mcp-server` is here, is looked up on the PATH of
your login shell ([your PATH](installing.md#optional-terminal-tools)). If it's in none of its folders,
`pixelbots mcp test` says which those are; name the program with its folder, or add the folder to PATH
in `~/.zprofile` and run `pixelbots doctor`. What the server starts in its turn is found on the same
PATH.

```sh
pixelbots mcp connect github
pixelbots mcp test github
pixelbots mcp tools linear
```

Before a bot sees a server's tools, they wait in Waiting for you, each in the server's own
words; a tool that changes what it says asks again. A bot uses them as its `mcp` rules say, as
in the `bot.toml` below. If Pixelbots can't list the tools of a server you OK'd, it tells you in
the main project's chat, and `pixelbots mcp test` says why; once that works, it asks you about them.

## Secrets

A bot never sees a secret. You grant it by name to some of a bot's commands, and Pixelbots puts the
value in those commands' environment only, after their rules allow them:

```toml
# bots/tester/bot.toml
[bot]
id = "tester"
name = "Tester"
description = "Tests the product and reports what breaks"

[permissions]
files = { read = "always", write = "ask", delete = "never" }
commands = [
  { rule = "npm test …", mode = "always" },
  { rule = "npx playwright test …", mode = "ask" },
]
secrets = [{ name = "STRIPE_TEST_KEY", commands = ["npm test …", "npx playwright test …"] }]
mcp = [
  { server = "github", tools = ["get_issue", "list_issues"], mode = "always" },
  { server = "github", tools = ["create_issue"], mode = "ask" },
]
```

Each person sets the values on their own Mac, in the Keychain:

```sh
pixelbots secret set STRIPE_TEST_KEY
op read op://dev/stripe/test-key | pixelbots secret set STRIPE_TEST_KEY
pixelbots secret list
pixelbots secret delete STRIPE_TEST_KEY
```

A value is typed hidden and never shown again; Settings in the Mac app has the same controls. If a secret
isn't set, the command doesn't run and the bot is told the secret's name. Anything that looks
like a secret value in what bots and you see becomes `[redacted]`.

## The browser

Bots check web pages with `pixelbots browser`, which they run like any command:

```text
pixelbots browser goto http://localhost:3000
pixelbots browser snapshot
pixelbots browser click @e3
pixelbots browser screenshot shots/home.png
```

Each run gets its own headless Chrome with an empty profile, closed when the run ends. Install
Google Chrome first; `pixelbots doctor` says whether Pixelbots finds it. A page from outside your Mac
marks the run: from then on it reaches only your Mac, and every ask it raises is answered once
or denied.

### Sites that need a sign-in

Some sites show an empty browser nothing. The Pixelbots extension, a Chrome extension of Pixelbots’ own,
reads their pages for bots in a Chrome profile you set up for that. It opens a page, reads its words
and closes it. It reads only the sites you list in it, and clicks and types only on the ones among
them where you switch that on.

```sh
pixelbots chrome-extension install
```

This writes the extension and says how to load it. Make a new Chrome profile for it, and sign in
there only to what bots may read: they see what that profile sees. Then click the extension's icon
and add each site; Chrome asks you to allow it. Keep a window of that profile open, and use another
one for your own browsing: a download that starts there while a bot's page is read, or in the
minute after, is cancelled.

```sh
pixelbots chrome-extension status
pixelbots chrome-extension read https://example.com/
```

Bots use `pixelbots browser read <address> …`, up to ten `https` addresses at once. It asks you each
time, unless a rule in the bot's `commands` allows it:
`{ rule = "pixelbots browser read …", mode = "always" }`.

A page read this way marks the run too, so its next `read` asks you. Pixelbots opens one page at a
time and waits eight seconds between two of a site. When a site turns it away, it leaves that site
alone for half an hour. Whether a site allows programs to read it is for you to check: the account
in that profile is the one at risk.

A page is read once its words have stayed the same for two seconds. For one that takes its time,
say how many seconds with `--settle`, from 1 to 20.

Some pages write their words only while they're in view, so a page read with `--settle` is shown in
its window, which stays where it is. Don't minimize that window. To have it count as in view while
other windows cover it, give the bots a Chrome of their own, started like this:

```sh
open -na "Google Chrome" --args --user-data-dir="$HOME/Library/Application Support/Pixelbots Reader Chrome" --disable-backgrounding-occluded-windows
```

Set the extension up for that Chrome by naming its folder:

```sh
pixelbots chrome-extension install --chrome-data "$HOME/Library/Application Support/Pixelbots Reader Chrome"
```

#### Let bots click and type on a site

In the extension's settings, each site has a switch, **Click and type**. It's off as you add a site.
To have bots only read a part of a site they may use, like `mail.example.com`, add that one too and
leave its switch off. When you remove `example.com`, Chrome removes the ones under it as well.

**On a site you switch on, bots act without asking you, as the account that's signed in there.**
That's so for a bot that has read pages from outside too, and a page can try to talk a bot into
something. Switch it on only where that account has nothing to lose, and stay signed out where you
can. The bot's own rules still come first: without one that allows it, it asks you, and `never`
refuses.

Bots use `pixelbots browser chrome <command>`, with the commands of their own browser: `goto`,
`snapshot`, `click`, `fill`, `press` and `close`. To allow them all, add this to the bot's
`commands`: `{ rule = "pixelbots browser chrome …", mode = "always" }`. The tab they use is closed with
the run, or ten minutes after its last step.

Whatever you switch on, the Pixelbots extension:

- never fills in a password, a one-time code or a payment card, and picks no file. It knows such a
  field by its type or its name, so it can miss one that a site names oddly.
- posts a form only to a site you switched on, and says what's typed in a field only there. A form
  that only opens an address, as a search does, counts as opening that page.
- keeps a bot that has read pages from outside to the sites you switched on, wherever a page or a
  link leads. To open another one of your list, the bot asks you.

Try it yourself, a line for each step:

```sh
pixelbots chrome-extension steer
```

After an update of Pixelbots, run `pixelbots chrome-extension install` again and click the extension's
reload button on `chrome://extensions`. An older extension goes on reading, but can't click or type.
