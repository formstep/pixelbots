use clap::Parser;
use std::path::PathBuf;

/// The Forge daemon. Normally started by launchd; `forge` installs and
/// starts it for you.
#[derive(Parser)]
#[command(version, about)]
struct Args {
    /// Where forged keeps its files. Default: `~/Library/Application Support/forge`
    /// on macOS, or `$FORGE_HOME`.
    #[arg(long, env = "FORGE_HOME")]
    data_dir: Option<PathBuf>,

    /// `claude`, or a stand-in such as `forge-fake-claude` to try Forge
    /// without a model. Default: `claude` on your login PATH.
    #[arg(long, env = "FORGE_CLAUDE")]
    claude: Option<PathBuf>,

    /// The Chrome runs' browsers use (`forge browser`). Default: Google
    /// Chrome where it's installed.
    #[arg(long, env = "FORGE_CHROME")]
    chrome: Option<PathBuf>,

    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(clap::Subcommand)]
enum Command {
    /// Forge's tools as an MCP server, for a bot's Claude Code session.
    /// Claude Code starts it; it isn't for running by hand.
    #[command(hide = true)]
    Mcp,
}

fn main() -> anyhow::Result<()> {
    let args = Args::parse();
    if let Some(Command::Mcp) = args.command {
        return tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?
            .block_on(forged::bridge::serve());
    }
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_env("FORGE_LOG")
                .unwrap_or_else(|_| "info".into()),
        )
        .with_writer(std::io::stderr)
        .with_ansi(false)
        .init();

    // Only your installed Forge, in its default home, uses the Keychain.
    let (data_dir, secrets) = if let Some(dir) = args.data_dir {
        let store = forged::SecretStore::files(&dir);
        (dir, store)
    } else {
        let dir = forge_proto::paths::data_dir();
        let store = forged::SecretStore::installed(&dir);
        (dir, store)
    };
    let cfg = forged::DaemonConfig {
        secrets,
        claude: args.claude,
        browser: forged::BrowserConfig {
            chrome: args.chrome,
            ..forged::BrowserConfig::default()
        },
        // The fake `claude`'s settings, for a development daemon.
        session_env: std::env::vars()
            .filter(|(name, _)| name.starts_with("FORGE_FAKE_"))
            .collect(),
        ..forged::DaemonConfig::in_dir(data_dir)
    };

    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .thread_name("forged")
        .build()?
        .block_on(forged::run(cfg))
}
