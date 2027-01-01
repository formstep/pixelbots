# Install Pixelbots on Mac

## Requirements

First, [build and open the Mac app](../../README.md#try-the-demo). Stop there for the demo.

## Install

To work with your own files, install **one** command-line tool on your Mac.

| Existing account | Tool | Sign in from Terminal |
| --- | --- | --- |
| Claude | [Claude Code](https://code.claude.com/docs/en/quickstart) | Run `claude` and follow the prompts. |
| ChatGPT | [Codex CLI](https://developers.openai.com/codex/cli/) | Run `codex login` and choose ChatGPT. |

The provider may receive files a bot reads. Your plan’s usage limits apply.

1. Choose **On this Mac**. If you’re in the demo, click the name at the top of the sidebar and select **Another factory…** first.
2. If prompted, click **Start Pixelbots**. This starts the background service and sets it to start at login.
3. Under **Your code**, choose your project folder. Check where the team’s instructions will go and click **Make it**.
4. **Using Codex?** Before answering the lead or sending a task, click the factory name, open **Settings**, and choose a Codex model under **Model**. Claude Code is the default.
5. [Review the lead’s first question](bots.md#your-first-conversation). Try asking, “Summarize the README and flag any missing setup steps. Don’t change files.”

Pixelbots calls your team, projects and rules a *factory*. [Pair an iPhone](phone.md) for remote access.

## Optional Terminal tools

The Mac app includes its own service. To use the `pixelbots` commands in this guide
from Terminal, run `scripts/install.sh --files` in the `pixelbots` checkout.
It lists the command, service and backup paths without changing anything.
Check that none belongs to another program. Then run

```sh
scripts/install.sh &&
export PATH="$HOME/.local/bin:$PATH" &&
pixelbots doctor
```

This adds the `pixelbots` command to `~/.local/bin` and starts the background
service at login. Add `export PATH="$HOME/.local/bin:$PATH"` to `~/.zprofile` for
future sessions. If Pixelbots can’t find a provider, check the
[troubleshooting guide](trouble.md). The login environment may omit paths
set only in `~/.zshrc`.

## Upgrade

Back up your work and quit Pixelbots. In the `pixelbots` checkout, run

```sh
git pull --ff-only &&
bash apps/mac/scripts/build.sh
```

Before reopening the app, update the service you use.

| Setup | What to do |
| --- | --- |
| Demo only | Skip this step. |
| **On this Mac** with the bundled service | Run `apps/mac/build/Pixelbots.app/Contents/Helpers/pixelbots daemon install`. |
| Separate Terminal tools | Run `scripts/install.sh`. |

Then run `open apps/mac/build/Pixelbots.app`.

The installer keeps the previous command and service for rollback. If a database
upgrade is needed, Pixelbots saves a copy in the factory’s `backups` folder
before opening the new version. Use `pixelbots doctor` to check the installation.

## Go back

If you installed the Terminal tools, run

```sh
scripts/install.sh --back
```

Older versions may lack the `pixelbots` command. Run the same script again to switch forward. If the previous version reports a newer
database, return to the newer build. Restoring a backup can lose messages,
runs and decisions made after that backup. Stop the service and save a
copy of your current data before attempting a restore. The app and service
should come from the same checkout.

## Remove

Quit the app. If you use the bundled service, run this from the checkout
before removing `Pixelbots.app`.

```sh
apps/mac/build/Pixelbots.app/Contents/Helpers/pixelbots daemon uninstall
```

For the Terminal installation, run `pixelbots daemon uninstall` and remove
only the installed files listed by `scripts/install.sh --files`. Your conversations,
board and settings stay on your Mac. The Keychain retains your credentials.
