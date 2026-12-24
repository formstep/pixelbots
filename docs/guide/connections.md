# Connections

## Projects

A project is the code bots work on. Its name is shared through the factory; where its checkout
is belongs to your Mac alone, so each teammate links their own:

```sh
forge project link shop ~/code/shop
forge project list
forge project default shop
```

In the app, `/link-project ~/code/shop` does the same, with the folder's name as the project's.

The first project you link is the default on this Mac: the board shows its cards, and work that
names no project goes to it. Change it with `forge project default`, or on the Settings screen.
Runs already started and cards already made keep their project.

When you no longer need a project here, `forge project unlink shop` takes its board off the
Board screen. Its folder, cards and runs stay, and linking it again under the same name brings the
board back. Its connection to GitHub goes: make it again with `forge github connect`. Routines
start only for what's committed after you link a project, the first time or again.

Forge refuses while one of its runs or workflow runs hasn't ended, and unlinks the default project
only as the last one: make another the default first.

A bot asked in chat works in your checkout, in the files you have open: commit or stash your
own work first if you want it kept apart. Each project has its own board. Don't link the
factory's folder: bots never change files there.

## GitHub

Connect a project to its repository on GitHub with a token that can read it. The token is typed
hidden and kept on this Mac, one for the factory:

```sh
forge github connect acme/shop --project shop
forge github disconnect
```

Without `acme/shop`, Forge takes the repository the checkout's `origin` names. `disconnect`
forgets the token and every project's repository. Forge then looks
at the repository about once a minute, so routines on `pull_request` start (see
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
your login shell ([your PATH](installing.md#install)). If it's in none of its folders,
`forge mcp test` says which those are; name the program with its folder, or add the folder to PATH
in `~/.zprofile` and run `forge doctor`. What the server starts in its turn is found on the same
PATH.

```sh
forge mcp connect github
forge mcp test github
forge mcp tools linear
```

Before a bot sees a server's tools, they wait in Waiting for you, each in the server's own
words; a tool that changes what it says asks again. A bot uses them as its `mcp` rules say, as
in the `bot.toml` below. If Forge can't list the tools of a server you OK'd, it tells you in
`#all`, and `forge mcp test` says why; once that works, it asks you about them.

## Secrets

A bot never sees a secret. You grant it by name to some of a bot's commands, and Forge puts the
value in those commands' environment only, after their rules allow them:

```toml
# bots/qa/bot.toml
[bot]
id = "qa"
name = "QA"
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
forge secret set STRIPE_TEST_KEY
op read op://dev/stripe/test-key | forge secret set STRIPE_TEST_KEY
forge secret list
forge secret delete STRIPE_TEST_KEY
```

A value is typed hidden and never shown again; `/secrets` in the TUI does the same. If a secret
isn't set, the command doesn't run and the bot is told the secret's name. Anything that looks
like a secret value in what bots and you see becomes `[redacted]`.

## The browser

Bots check web pages with `forge browser`, which they run like any command:

```text
forge browser goto http://localhost:3000
forge browser snapshot
forge browser click @e3
forge browser screenshot shots/home.png
```

Each run gets its own headless Chrome with an empty profile, closed when the run ends. Install
Google Chrome first; `forge doctor` says whether Forge finds it. A page from outside your Mac
marks the run: from then on it reaches only your Mac, and every ask it raises is answered once
or denied.

### Sites that need a sign-in

Some sites show an empty browser nothing. The Forge extension, a Chrome extension of Forge's own,
reads their pages for bots in a Chrome profile you set up for that. It opens a page, reads its words
and closes it. It reads only the sites you list in it, and clicks and types only on the ones among
them where you switch that on.

```sh
forge chrome-extension install
```

This writes the extension and says how to load it. Make a new Chrome profile for it, and sign in
there only to what bots may read: they see what that profile sees. Then click the extension's icon
and add each site; Chrome asks you to allow it. Keep a window of that profile open, and use another
one for your own browsing: a download that starts there while a bot's page is read, or in the
minute after, is cancelled.

```sh
forge chrome-extension status
forge chrome-extension read https://example.com/
```

Bots use `forge browser read <address> …`, up to ten `https` addresses at once. It asks you each
time, unless a rule in the bot's `commands` allows it:
`{ rule = "forge browser read …", mode = "always" }`.

A page read this way marks the run too, so its next `read` asks you. Forge opens one page at a
time and waits eight seconds between two of a site. When a site turns it away, it leaves that site
alone for half an hour. Whether a site allows programs to read it is for you to check: the account
in that profile is the one at risk.

A page is read once its words have stayed the same for two seconds. For one that takes its time,
say how many seconds with `--settle`, from 1 to 20.

Some pages write their words only while they're in view, so a page read with `--settle` is shown in
its window, which stays where it is. Don't minimize that window. To have it count as in view while
other windows cover it, give the bots a Chrome of their own, started like this:

```sh
open -na "Google Chrome" --args --user-data-dir="$HOME/Library/Application Support/Forge Reader Chrome" --disable-backgrounding-occluded-windows
```

Set the extension up for that Chrome by naming its folder:

```sh
forge chrome-extension install --chrome-data "$HOME/Library/Application Support/Forge Reader Chrome"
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

Bots use `forge browser chrome <command>`, with the commands of their own browser: `goto`,
`snapshot`, `click`, `fill`, `press` and `close`. To allow them all, add this to the bot's
`commands`: `{ rule = "forge browser chrome …", mode = "always" }`. The tab they use is closed with
the run, or ten minutes after its last step.

Whatever you switch on, the Forge extension:

- never fills in a password, a one-time code or a payment card, and picks no file. It knows such a
  field by its type or its name, so it can miss one that a site names oddly.
- posts a form only to a site you switched on, and says what's typed in a field only there. A form
  that only opens an address, as a search does, counts as opening that page.
- keeps a bot that has read pages from outside to the sites you switched on, wherever a page or a
  link leads. To open another one of your list, the bot asks you.

Try it yourself, a line for each step:

```sh
forge chrome-extension steer
```

After an update of Forge, run `forge chrome-extension install` again and click the extension's
reload button on `chrome://extensions`. An older extension goes on reading, but can't click or type.
