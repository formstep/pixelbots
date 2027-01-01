# Install Pixelbots on Mac

## Requirements

- Apple silicon, macOS 27 or later, Xcode with the macOS 27 SDK, [XcodeGen](https://github.com/yonaskolb/XcodeGen) and [Rust](https://rustup.rs).
- For real work, sign in to [Claude Code](https://code.claude.com) or run `codex login` with ChatGPT. Put the chosen CLI on your login `PATH`. Bots may send the material they read to that provider.

## Install

[Build and open the Mac app](../../README.md#try-the-demo). For your own projects, also run
these commands from the repository root.

```sh
scripts/install.sh
export PATH="$HOME/.local/bin:$PATH"
forge doctor
```

The script installs `forge` and `forged` in `~/.local/bin` (override with `FORGE_BIN`)
and starts the service at login. Add the export to `~/.zprofile`. Run `forge --help`
for command-line options.

If you’re in the demo, open the factory menu in the sidebar and choose **Another factory…**.
Choose **On this Mac**. Select your project folder, name the factory and
choose where to store its definitions. **Using Codex?** Follow [first conversation](bots.md#your-first-conversation)
before answering the lead.

## Installation details

Pixelbots finds commands and MCP servers on your login `PATH`. With zsh, put paths
in `~/.zprofile`. Paths set only in `~/.zshrc` may be missing. Run `forge doctor` after edits.

To try Forge apart from the one you use, give it a home and a folder of its own, and no login
item:

```sh
export FORGE_HOME=/tmp/forge-try FORGE_BIN=/tmp/forge-try/bin FORGE_NO_LAUNCHD=1
scripts/install.sh
```

To work on Forge itself with Forge's own bots, run `forge dogfood` in your clone of the repository.
It keeps another Forge there, in `.dogfood/`, with a build, a data folder and a checkout of its own;
the first time takes some minutes, since it builds one. `forge dogfood install` builds what the bots
have brought in since, and any other command goes to that Forge: `forge dogfood status`. Git ignores
the folder, so `git clean -x` deletes it, with that Forge's board and chats.

**The Keychain.** macOS keeps a secret for the program that stored it, and to macOS each build
you make yourself is another program. After an upgrade it may ask whether `forged` may use what's
stored under `forge`: "Always Allow" keeps it quiet until the next build. If you have a code
signing identity (`security find-identity -v -p codesigning` lists yours), sign with it and it
asks only once:

```sh
FORGE_SIGN_AS="Apple Development: …" scripts/install.sh
```

## Upgrade

```sh
git pull
scripts/install.sh
```

Running runs are suspended at the end of their step and go on by themselves on the new build. The
builds you had stay beside the new ones, as `forge.previous` and `forged.previous`.

A new build may change how Forge's database is laid out. It does that the first time it opens
each factory, after copying the database as it was to `backups/before-schema-<n>.db` in that
factory's folder (see [where Forge keeps things](trouble.md#where-forge-keeps-things)).

Until the new forged runs, `forge status` and `forge doctor` say that another build does.
`forge daemon install` starts the one that belongs to your `forge`.

The app reconnects to the new forged. If their protocol versions no longer agree, rebuild the app
with the same checkout as the daemon and open it again.

## Go back

```sh
scripts/install.sh --back
```

This puts the build you had before in place and starts it; the same command again undoes that.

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

## Remove

```sh
forge daemon uninstall
rm ~/.local/bin/{forge,forged,forge.previous,forged.previous}
```

Your chats, board and settings stay in `~/Library/Application Support/forge/`, and secrets in the
Keychain under `forge`, for when you install Forge again.
