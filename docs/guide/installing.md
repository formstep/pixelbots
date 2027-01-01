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
2. If prompted, click **Start Forge**. This starts the background service and sets it to start at login.
3. Under **Your code**, choose your project folder. Check where the team’s instructions will go and click **Make it**.
4. **Using Codex?** Before answering the lead or sending a task, click the factory name, open **Settings**, and choose a Codex model under **Model**. Claude Code is the default.
5. [Review the lead’s first question](bots.md#your-first-conversation). Try asking, “Summarize the README and flag any missing setup steps. Don’t change files.”

Pixelbots calls your team, projects and rules a *factory*. [Pair an iPhone](phone.md) for remote access.

## Optional Terminal tools

The Mac app includes its own service. To use the `forge` commands in this guide
from Terminal, run these in the `pixelbots` checkout.

```sh
scripts/install.sh
export PATH="$HOME/.local/bin:$PATH"
forge doctor
```

This installs `forge` and `forged` in `~/.local/bin` and starts the service at
login. Add `export PATH="$HOME/.local/bin:$PATH"` to `~/.zprofile` for future sessions. Check the
[troubleshooting guide](trouble.md) if Pixelbots can’t find your provider.

Pixelbots uses your login `PATH`. Paths set only in `~/.zshrc` may be missing.

<details>
<summary>Separate development installs and code signing</summary>

For an isolated test installation, use separate data and binary folders and disable the login item.

```sh
export FORGE_HOME=/tmp/forge-try FORGE_BIN=/tmp/forge-try/bin FORGE_NO_LAUNCHD=1
scripts/install.sh
```

For development, `forge dogfood` creates a separate build, checkout and data folder
in `.dogfood/`. Use `forge dogfood status` to inspect it and `forge dogfood install`
to rebuild. **Never run `git clean -x` here.** It deletes that folder, board and chats.

After a rebuild, macOS may ask whether `forged` can read existing Keychain
items. To keep a consistent signing identity, set `FORGE_SIGN_AS` when running
`scripts/install.sh`. Use `FORGE_BIN` to choose a different installation folder.

</details>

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
| **On this Mac** with the bundled service | Run `apps/mac/build/Forge.app/Contents/Helpers/forge daemon install`. |
| Separate Terminal tools | Run `scripts/install.sh`. |

Then run `open apps/mac/build/Forge.app`.

<details>
<summary>Background service and database upgrades</summary>

Active runs pause after their current step and resume on the new build.
The Terminal installer saves the old binaries as `forge.previous` and `forged.previous`.

A new build may change how Forge's database is laid out. It does that the first time it opens
each factory, after copying the database as it was to `backups/before-schema-<n>.db` in that
factory's folder (see [where Forge keeps things](trouble.md#where-forge-keeps-things)).

Until the new forged runs, `forge status` and `forge doctor` say that another build does.
`forge daemon install` starts the one that belongs to your `forge`.

The app reconnects to the new forged. If their protocol versions no longer agree, rebuild the app
with the same checkout as the daemon and open it again.

</details>

## Go back

For the Terminal tools installed with `scripts/install.sh`, run

```sh
scripts/install.sh --back
```

This starts the previous build. Run it again to switch back.

<details>
<summary>If the older build cannot open a newer database</summary>

If the newer build changed the database, the older forged refuses to open it and says that it's
"newer than this build". Nothing is lost: go forward again with `--back`, or go on with the copy
from before the upgrade. **That copy doesn't have what you did since the upgrade**: messages, runs,
cards and memories from after it stay in the newer database, which you keep aside. If you deleted a
project since the upgrade, that copy is gone too, so that nothing of the project is left. For each
factory it names, here `acme` with a copy from before schema 38:

```sh
forge daemon stop
cd ~/Library/Application\ Support/forge/factories/acme
mkdir newer && mv forge.db* newer/
mv backups/before-schema-38.db forge.db
forge daemon start
```

An older forged can also stop at `local.toml`, saying it has the unknown field `once_linked`: the
newer one wrote there a folder you unlinked. Take that line out of the file it names, and start
forged again. Without the line, it no longer asks about what bots committed from that folder.

The same goes for `bots_at_once`, which is there once you've set `bots at once` in the factory's
`settings`. Without it, as many bots work at once as `forge.toml` says.

One from before schema 41 stops there at `folders`. Write `projects` for `folders` in each heading,
as in `[projects.shop]`, and put `default_project = "shop"` on the first line if there are several.

Your factory's own files, your code and your secrets aren't in the database, and stay as they are.

</details>

## Remove

Quit the Mac app. To stop its login service, run
`apps/mac/build/Forge.app/Contents/Helpers/forge daemon uninstall` from the checkout
before removing `apps/mac/build/Forge.app`. If you installed the Terminal tools,
you can use the following commands instead.

```sh
forge daemon uninstall
rm ~/.local/bin/{forge,forged,forge.previous,forged.previous}
```

Your chats, board and settings stay in `~/Library/Application Support/forge/`, and secrets in the
Keychain under `forge`, for when you install Pixelbots again.
