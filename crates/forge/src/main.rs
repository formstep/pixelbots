//! `forge`: the full-screen TUI (no arguments) and the command line. Both
//! start forged when needed and talk to it over its socket.

mod tui;

// Its `println!` is the one of the modules below it.
#[macro_use]
mod out;

mod cmd;
mod launch;
mod render;
mod replies;

use clap::{Parser, Subcommand};
use cmd::chrome_extension::ChromeExtensionCommand;

#[derive(Parser)]
#[command(
    version,
    about = "A team of AI bots that builds, tests, reviews and repairs software"
)]
struct Cli {
    /// Which factory, when more than one is registered.
    #[arg(long, global = true, env = "FORGE_FACTORY")]
    factory: Option<String>,

    /// Without a command, the full-screen TUI opens.
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Show the daemon and its factories.
    Status,
    /// Check the setup and say what to fix.
    Doctor,
    /// Your handle on this Mac: bots mention you by it, and by @you.
    Me {
        /// The handle to set: lowercase letters, digits and `-`.
        handle: Option<String>,
        /// Forget your handle; bots then mention you only by @you.
        #[arg(long, conflicts_with = "handle")]
        clear: bool,
    },
    /// Post one message, in a channel, a bot's chat or on a card, and print
    /// the replies.
    Say {
        #[arg(short, long, default_value = "all")]
        channel: String,
        /// Write it on this card of the board, e.g. `80`.
        #[arg(long, conflicts_with = "channel", value_parser = card_number)]
        card: Option<u64>,
        #[arg(required = true, trailing_var_arg = true)]
        text: Vec<String>,
    },
    /// Print events and model output as they happen.
    Watch {
        /// Replay stored events after this sequence number first.
        #[arg(long)]
        since: Option<i64>,
    },
    /// The factory's channels: make one, or take one out.
    #[command(subcommand)]
    Channel(cmd::channels::ChannelCommand),
    /// List recent runs, and older ones that haven't ended.
    Runs {
        #[arg(long, default_value_t = 20)]
        limit: u32,
    },
    /// Look at or act on one run.
    #[command(subcommand)]
    Run(cmd::runs::RunCommand),
    /// The board's cards: make, change, move and find them; `forge say
    /// --card` writes on one.
    #[command(subcommand)]
    Card(cmd::cards::CardCommand),
    /// What waits on you: permission asks and other approvals.
    #[command(subcommand)]
    Approval(cmd::approvals::ApprovalCommand),
    /// A bot's memories: see, search, write, edit and delete them.
    #[command(subcommand)]
    Memory(cmd::memory::MemoryCommand),
    /// Snapshots saved before bots' destructive git commands, and restoring them.
    #[command(subcommand)]
    Git(cmd::git::GitCommand),
    /// The factory's projects, each with its board, its bots and the folder
    /// they work in: list, make and change them.
    #[command(subcommand)]
    Project(cmd::projects::ProjectCommand),
    /// Where the folders that projects work in are on this Mac.
    #[command(subcommand)]
    Folder(cmd::folders::FolderCommand),
    /// Create, register and check factories.
    #[command(subcommand)]
    Factory(cmd::admin::FactoryCommand),
    /// The secrets bots' commands are given: set, list and delete this
    /// Mac's values (never shown).
    #[command(subcommand)]
    Secret(cmd::admin::SecretCommand),
    /// The factory's MCP servers: whether each runs, and its tools.
    #[command(subcommand)]
    Mcp(cmd::mcp::McpCommand),
    /// Forge's own Chrome extension, which reads pages for bots on the
    /// sites you let it, and clicks and types on the ones you switch on.
    // `reader` was its name before 2026-12-24: servers of factories still use it.
    #[command(subcommand, alias = "reader")]
    ChromeExtension(ChromeExtensionCommand),
    /// Connect a folder to its repository on GitHub (spec §9).
    #[command(subcommand)]
    Github(cmd::github::GithubCommand),
    /// What starts bots without you typing: see it, switch it on and off
    /// on this Mac, and pause it all.
    #[command(subcommand)]
    Routine(cmd::routines::RoutineCommand),
    /// The factory's workflows and their runs: start, pause, resume and
    /// cancel one.
    #[command(subcommand)]
    Workflow(cmd::workflows::WorkflowCommand),
    /// Templates: see all one would write, install it, list those installed.
    #[command(subcommand)]
    Template(cmd::templates::TemplateCommand),
    /// Bots' setups: which have one and where each is, start one bot's,
    /// which interviews you in its chat, or put its open setup off.
    Setup {
        /// The bot whose setup to start; without it, list them.
        bot: Option<String>,
        /// `later`: put the bot's open setup off, until you start it again.
        #[arg(value_enum, requires = "bot")]
        when: Option<cmd::setups::When>,
    },
    /// Start, stop and install the daemon.
    #[command(subcommand)]
    Daemon(cmd::admin::DaemonCommand),
}

fn main() -> std::process::ExitCode {
    let cli = Cli::parse();
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("forge: can't start: {e}");
            return std::process::ExitCode::FAILURE;
        }
    };
    let done = runtime.block_on(run(cli));
    // Everything the command needed is done; what may still sit on a
    // blocking thread (a `!` completion listing a folder on a share that
    // no longer answers) isn't waited for.
    runtime.shutdown_background();
    match done {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{}", failed(&e));
            std::process::ExitCode::FAILURE
        }
    }
}

/// A card's number as you'd write it: `80` or `#80`.
fn card_number(typed: &str) -> Result<u64, String> {
    forge::text::number(typed).ok_or_else(|| "write a card's number, like 80".into())
}

/// What a command that failed says. forged's errors can carry what an MCP
/// server or a bot wrote: they're cleaned of terminal escapes (spec §16.8).
fn failed(e: &anyhow::Error) -> String {
    forge::text::clean(&format!("forge: {e:#}"))
}

async fn run(cli: Cli) -> anyhow::Result<()> {
    let factory = cli.factory;
    match cli.command {
        None => tui::run(factory).await,
        Some(Command::Daemon(c)) => cmd::admin::daemon(c).await,
        Some(Command::ChromeExtension(c)) => cmd::chrome_extension::run(c).await,
        Some(command) => {
            let client = launch::connect().await?;
            match command {
                Command::Status => cmd::admin::status(&client).await,
                Command::Doctor => cmd::admin::doctor(&client).await,
                Command::Me { handle, clear } => cmd::admin::me(&client, handle, clear).await,
                Command::Say {
                    channel,
                    card,
                    text,
                } => {
                    let place = card.map_or(channel, |number| format!("#{number}"));
                    cmd::chat::say(client, factory, place, text.join(" ")).await
                }
                Command::Watch { since } => cmd::chat::watch(client, factory, since).await,
                Command::Channel(c) => cmd::channels::channel(&client, factory, c).await,
                Command::Runs { limit } => cmd::runs::list(&client, factory, limit).await,
                Command::Run(c) => cmd::runs::run(&client, factory, c).await,
                Command::Card(c) => cmd::cards::card(&client, factory, c).await,
                Command::Approval(c) => cmd::approvals::approval(client, factory, c).await,
                Command::Git(c) => cmd::git::git(&client, factory, c).await,
                Command::Memory(c) => cmd::memory::memory(&client, factory, c).await,
                Command::Factory(c) => cmd::admin::factory(&client, factory, c).await,
                Command::Project(c) => cmd::projects::project(&client, factory, c).await,
                Command::Folder(c) => cmd::folders::folder(&client, factory, c).await,
                Command::Secret(c) => cmd::admin::secret(&client, factory, c).await,
                Command::Mcp(c) => cmd::mcp::mcp(&client, factory, c).await,
                Command::Github(c) => cmd::github::github(&client, factory, c).await,
                Command::Routine(c) => cmd::routines::routine(&client, factory, c).await,
                Command::Workflow(c) => cmd::workflows::workflow(&client, factory, c).await,
                Command::Template(c) => cmd::templates::template(&client, factory, c).await,
                Command::Setup { bot, when } => {
                    cmd::setups::setup(&client, factory, bot, when).await
                }
                Command::Daemon(_) | Command::ChromeExtension(_) => unreachable!("handled above"),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_failure_is_said_without_escapes() {
        let e = anyhow::anyhow!("github doesn't work: \u{1b}[2J\u{1b}]0;pwned\u{7}it crashed");
        assert_eq!(super::failed(&e), "forge: github doesn't work: it crashed");
    }

    #[test]
    fn say_writes_on_a_card_or_in_a_channel_never_both() {
        use super::{Cli, Command};
        use clap::Parser;
        let read = |line: &str| Cli::try_parse_from(line.split(' '));
        for line in ["forge say --card 80 hi", "forge say --card #80 hi"] {
            let said = read(line).expect(line).command;
            assert!(matches!(said, Some(Command::Say { card: Some(80), .. })));
        }
        for line in [
            "forge say --card 80 -c all hi",
            "forge say --card 80x hi",
            "forge say --card 80",
            "forge card comment 80 hi",
        ] {
            assert!(read(line).is_err(), "{line}");
        }
    }

    /// Servers of factories were written with the extension's old name.
    #[test]
    fn the_extension_still_reads_by_its_old_name() {
        use super::{ChromeExtensionCommand, Cli, Command};
        use clap::Parser;
        for name in ["chrome-extension", "reader"] {
            let line = ["forge", name, "read", "--json", "https://example.com/"];
            let read = Cli::try_parse_from(line).expect(name).command;
            assert!(
                matches!(
                    read,
                    Some(Command::ChromeExtension(ChromeExtensionCommand::Read { ref addresses, json: true, .. }))
                        if addresses[..] == ["https://example.com/"]
                ),
                "{name}"
            );
        }
    }

    #[test]
    fn channel_create_takes_a_name_its_bots_in_order_and_what_it_is_for() {
        use super::{Cli, Command, cmd::channels::ChannelCommand};
        use clap::Parser;
        let cli = Cli::try_parse_from([
            "forge",
            "channel",
            "create",
            "ops",
            "qa",
            "developer",
            "--about",
            "release checks",
        ])
        .expect("a name, bots and --about parse");
        let Some(Command::Channel(made)) = cli.command else {
            panic!("not a channel command");
        };
        assert_eq!(
            made,
            ChannelCommand::Create {
                name: "ops".into(),
                bots: vec!["qa".into(), "developer".into()],
                about: Some("release checks".into()),
            }
        );
        let no_bots = Cli::try_parse_from(["forge", "channel", "create", "ops"]);
        assert!(no_bots.is_err(), "a channel needs one bot at least");
    }

    #[test]
    fn channel_remove_takes_one_name() {
        use super::{Cli, Command, cmd::channels::ChannelCommand};
        use clap::Parser;
        let cli = Cli::try_parse_from(["forge", "channel", "remove", "#ops"]).expect("a name");
        let Some(Command::Channel(removed)) = cli.command else {
            panic!("not a channel command");
        };
        assert_eq!(
            removed,
            ChannelCommand::Remove {
                name: "#ops".into()
            }
        );
        for words in [
            &["forge", "channel", "remove"][..],
            &["forge", "channel", "remove", "ops", "qa"],
        ] {
            assert!(Cli::try_parse_from(words).is_err(), "{words:?}");
        }
    }

    /// Every `forge …` command a `sh` block of the user guide shows is one
    /// this program has, with options it knows: clap parses its words, and
    /// nothing runs (docs/guide).
    #[test]
    fn every_forge_command_in_the_guide_parses() {
        use super::Cli;
        use clap::Parser;
        use clap::error::ErrorKind;
        let mut seen = 0;
        for block in forge_testkit::guide::blocks() {
            if block.lang() != "sh" {
                continue;
            }
            for (n, line) in block.text.lines().enumerate() {
                for words in commands(line) {
                    if words.first().map(String::as_str) != Some("forge") {
                        continue;
                    }
                    seen += 1;
                    if let Err(e) = Cli::try_parse_from(&words)
                        && !matches!(e.kind(), ErrorKind::DisplayHelp | ErrorKind::DisplayVersion)
                    {
                        let at = format!("docs/guide/{}:{}", block.page, block.line + n + 1);
                        panic!("{at}: `{}` isn't a command forge takes:\n{e}", line.trim());
                    }
                }
            }
        }
        assert!(seen > 0, "the guide's forge commands weren't found");
    }

    /// The commands of a shell line, each as its words: split at `|`, `&&`,
    /// `||` and `;`, quotes taken off, a `#` comment and leading `NAME=value`
    /// words left out.
    fn commands(line: &str) -> Vec<Vec<String>> {
        fn end(word: &mut Option<String>, all: &mut [Vec<String>]) {
            if let Some(w) = word.take() {
                all.last_mut().expect("one at least").push(w);
            }
        }
        let mut all = vec![Vec::new()];
        let mut word: Option<String> = None;
        let mut chars = line.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '\'' | '"' => {
                    let quoted = word.get_or_insert_with(String::new);
                    for q in chars.by_ref() {
                        if q == c {
                            break;
                        }
                        quoted.push(q);
                    }
                }
                '#' if word.is_none() => break,
                ' ' | '\t' => end(&mut word, &mut all),
                '|' | '&' | ';' => {
                    end(&mut word, &mut all);
                    if chars.peek() == Some(&c) {
                        chars.next();
                    }
                    all.push(Vec::new());
                }
                _ => word.get_or_insert_with(String::new).push(c),
            }
        }
        end(&mut word, &mut all);
        for words in &mut all {
            let set = words
                .iter()
                .take_while(|w| w.split_once('=').is_some_and(|(name, _)| is_name(name)))
                .count();
            words.drain(..set);
        }
        all.retain(|words| !words.is_empty());
        all
    }

    fn is_name(word: &str) -> bool {
        !word.is_empty() && word.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    }

    #[test]
    fn a_shell_line_is_read_as_its_commands() {
        let line = r#"FORGE_NO_LAUNCHD=1 forge say -c all "@qa run it" && op read x | forge secret set K   # a comment"#;
        assert_eq!(
            commands(line),
            [
                vec!["forge", "say", "-c", "all", "@qa run it"],
                vec!["op", "read", "x"],
                vec!["forge", "secret", "set", "K"],
            ]
        );
        assert_eq!(commands("# only a comment"), Vec::<Vec<String>>::new());
    }
}
