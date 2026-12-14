use clap::Parser;
use std::path::PathBuf;
use std::time::Duration;

/// The Forge daemon. Normally started by launchd; `forge` installs and
/// starts it for you.
#[derive(Parser)]
#[command(version, about)]
struct Args {
    /// Where forged keeps its files. Default: `~/Library/Application Support/forge`
    /// on macOS, or `$FORGE_HOME`.
    #[arg(long, env = "FORGE_HOME")]
    data_dir: Option<PathBuf>,

    /// Delay between words from the fake provider, in milliseconds.
    #[arg(long, env = "FORGE_FAKE_DELAY_MS", default_value_t = 40)]
    fake_delay_ms: u64,
}

fn main() -> anyhow::Result<()> {
    let args = Args::parse();
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_env("FORGE_LOG")
                .unwrap_or_else(|_| "info".into()),
        )
        .with_writer(std::io::stderr)
        .with_ansi(false)
        .init();

    let data_dir = args.data_dir.unwrap_or_else(forge_proto::paths::data_dir);
    let cfg = forged::DaemonConfig {
        socket: data_dir.join(forge_proto::paths::SOCKET_FILE),
        data_dir,
        fake_delay: Duration::from_millis(args.fake_delay_ms),
    };

    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .thread_name("forged")
        .build()?
        .block_on(forged::run(cfg))
}
