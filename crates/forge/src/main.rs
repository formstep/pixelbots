//! `forge`: the full-screen TUI (no arguments) and the command line. Both
//! start forged when needed and talk to it over its socket.

mod cmd;
mod launch;
mod render;
mod replies;
mod tui;

use clap::{Parser, Subcommand};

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
    /// Post one message and print the replies.
    Say {
        #[arg(short, long, default_value = "all")]
        channel: String,
        #[arg(required = true, trailing_var_arg = true)]
        text: Vec<String>,
    },
    /// Print events and model output as they happen.
    Watch {
        /// Replay stored events after this sequence number first.
        #[arg(long)]
        since: Option<i64>,
    },
    /// The factory's channels: make one.
    #[command(subcommand)]
    Channel(cmd::channels::ChannelCommand),
    /// List recent runs.
    Runs {
        #[arg(long, default_value_t = 20)]
        limit: u32,
    },
    /// Look at or act on one run.
    #[command(subcommand)]
    Run(cmd::runs::RunCommand),
    /// The board's cards: make, change, move, comment on and find them.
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
    /// Link the codebases bots work on to folders on this Mac.
    #[command(subcommand)]
    Project(cmd::projects::ProjectCommand),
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
    /// Connect a project to its repository on GitHub (spec §9).
    #[command(subcommand)]
    Github(cmd::github::GithubCommand),
    /// What starts bots without you typing: see it, switch it on and off
    /// on this Mac, and pause it all.
    #[command(subcommand)]
    Automation(cmd::automations::AutomationCommand),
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
        Some(command) => {
            let client = launch::connect().await?;
            match command {
                Command::Status => cmd::admin::status(&client).await,
                Command::Doctor => cmd::admin::doctor(&client).await,
                Command::Me { handle, clear } => cmd::admin::me(&client, handle, clear).await,
                Command::Say { channel, text } => {
                    cmd::chat::say(client, factory, channel, text.join(" ")).await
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
                Command::Secret(c) => cmd::admin::secret(&client, factory, c).await,
                Command::Mcp(c) => cmd::mcp::mcp(&client, factory, c).await,
                Command::Github(c) => cmd::github::github(&client, factory, c).await,
                Command::Automation(c) => cmd::automations::automation(&client, factory, c).await,
                Command::Workflow(c) => cmd::workflows::workflow(&client, factory, c).await,
                Command::Template(c) => cmd::templates::template(&client, factory, c).await,
                Command::Setup { bot, when } => {
                    cmd::setups::setup(&client, factory, bot, when).await
                }
                Command::Daemon(_) => unreachable!("handled above"),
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
}
