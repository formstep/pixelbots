# Pixelbots

**Pixelbots is a Mac app for people who use Git to manage technical work.** Give a team
of AI bots a goal, like preparing a release. One bot can check the examples in your docs,
another can fix a failing import, and a third can draft release notes from the Git history.
Follow their work on a project board and answer questions from your Mac or iPhone.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/mac-project-dark.png">
  <img alt="The shop project in Pixelbots on Mac. The sidebar lists bots and projects. The board shows work in progress, finished refunds and gift cards, and what comes next." src="docs/screenshots/mac-project-light.png" width="100%">
</picture>

*The demo shop. The tester needs an answer, two bots are working, and the finished cards show what changed.*

## Why Git?

The instructions you give a bot can matter as much as the files it produces. If a
release note describes a feature that never shipped, you can fix that sentence today.
For the next release, you can also change the writer's instructions in
`bots/writer/system.md` to require a commit from the release range for every feature.

That change is a diff you can review. Commit it and a teammate can reuse the rule.
If the rule turns out to be too strict, you can see when it changed and revert it.

Pixelbots calls the team and its setup a **factory**. You can keep its
[definitions](docs/guide/bots.md) in Git, including roles, skills, permissions and
routines. Each person runs the factory on their own Mac. Sharing the definitions
leaves chats, run history and the project board in each Mac's local database.

## Getting started

### Try the demo

Build from this checkout on an Apple silicon Mac with macOS 27 or later, Xcode with the
macOS 27 SDK, [Rust](https://rustup.rs) and [XcodeGen](https://github.com/yonaskolb/XcodeGen).

```sh
bash apps/mac/scripts/build.sh
open apps/mac/build/Forge.app
```

Choose **Just look around**. Open **shop** to explore the board, then select a card
to see the original request and the bot's updates. The demo uses sample data and needs no
repository access or model sign-in.

### Connect your project

1. **Sign in to a provider.** Pixelbots defaults to [Claude Code](https://code.claude.com).
   For Codex, put `codex` on your login `PATH` and run `codex login` with ChatGPT.
   Bots use the selected provider's account and can send it the material they read.
2. **Install the background service and command-line tools.** From the repository root, run

   ```sh
   scripts/install.sh
   export PATH="$HOME/.local/bin:$PATH"
   forge doctor
   ```

   Add the `export` line to `~/.zprofile` to keep it across logins. The service starts
   when you log in. `forge doctor` checks your setup. Run `forge --help` to see the commands.
3. **Choose On this Mac.** To leave the demo, click the factory name in the sidebar
   and choose **Another factory…** first. Select your project folder, name your factory,
   and choose where to store its bot definitions and rules.
4. **If you use Codex, select it now.** Signing in leaves Claude Code as the default.
   Before answering the first question or sending a task, run this in Terminal for
   the new factory. With multiple factories, replace `forge say` with
   `forge --factory YOUR_FACTORY_ID say`.

   ```sh
   forge say ':model codex gpt-6.1-sol'
   ```

5. **Meet the lead.** Your factory starts with one bot, `lead`. If you selected a project
   folder, decide whether the lead may read it. Describe the outcome you want.
   The lead can propose other bots for you to approve.

## From a request to a result

Try asking the lead for a result you can check. For the shop above, you might write

> Compare the refund policy with the examples in our help center. Flag any differences,
> then draft a corrected example using a three-item order with one item refunded.
> Link each correction to the policy it follows.

- **Chat** with the lead or address a bot directly by name, like `@tester`. The line
  above the prompt shows who will receive your message. Use `#80` to refer to a card.
- **Review a question** when a bot needs permission. Check the command and folder
  before choosing **Allow once** or **Deny**. You can also tell the bot what to do instead.
- **Open the project** to see what needs you, what's running and what's next.
  When you accept the work, open the result in **Done** to see what the bot tried.

Closing the window leaves the bots running. Send `stop` to stop all runs in the current
chat, or `@tester stop` to stop just that bot. Type `/` for more commands.

## On your iPhone

Your Mac runs the bots. A paired iPhone lets you follow a conversation, answer a request
and see what the team is working on. [Set up the relay and pair your phone](docs/guide/phone.md).

<p align="center">
  <a href="docs/screenshots/iphone-chat.png"><img src="docs/screenshots/iphone-chat.png" width="32%" alt="The lead proposes a gift card project in chat"></a>
  <a href="docs/screenshots/iphone-approval.png"><img src="docs/screenshots/iphone-approval.png" width="32%" alt="The tester asks to run the workspace tests in the shop folder"></a>
  <a href="docs/screenshots/iphone-bots.png"><img src="docs/screenshots/iphone-bots.png" width="32%" alt="The Bots tab shows current work and items that need an answer"></a>
</p>

## Choosing a model

Use Chat on the Mac running the factory, or quote the command in Terminal as `forge say ':model'`.

| Chat message | Effect |
| --- | --- |
| `:model` | Show the factory's selection on this Mac. |
| `:model codex gpt-6.1-sol` | Use GPT-6.1 Sol through Codex. |
| `:model claude sonnet` | Use Sonnet through Claude Code. |
| `:model default` | Restore the factory and bot settings for Claude Code. |

The selection persists across restarts. It applies when a bot next starts or resumes.
Switching models starts no work and leaves active sessions alone. After switching to Codex,
use `forge run resume NUMBER` for each run paused at Claude's usage limit.
On iPhone, open **… → Usage & limits** to see the windows each provider reports.

## Learn more

- [User guide](docs/guide/README.md) · [Bots and models](docs/guide/bots.md) · [Permissions](docs/guide/asks.md)
- [Boards and routines](docs/guide/board-and-routines.md) · [Connections](docs/guide/connections.md)
- [Upgrade or uninstall](docs/guide/installing.md) · [Troubleshooting](docs/guide/trouble.md)
- [Current limitations](docs/guide/README.md#where-it-stands) · [Contributing](AGENTS.md)
