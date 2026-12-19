//! `forge runs` and `forge run <show|resume|cancel|discard> <n>`.

use clap::Subcommand;
use forge::Client;
use forge::runs::{line, shown};
use forge_proto::{RunDetail, RunListParams, RunParams, RunSummary, method};

#[derive(Subcommand)]
pub enum RunCommand {
    /// Show a run and its journal.
    Show { run: u64 },
    /// Continue an interrupted or suspended run.
    Resume { run: u64 },
    /// Stop a run.
    Cancel { run: u64 },
    /// Give up on an interrupted or suspended run.
    Discard { run: u64 },
}

pub async fn fetch(
    client: &Client,
    factory: Option<String>,
    limit: u32,
) -> anyhow::Result<Vec<RunSummary>> {
    Ok(client
        .call(method::RUN_LIST, RunListParams { factory, limit })
        .await?)
}

pub async fn list(client: &Client, factory: Option<String>, limit: u32) -> anyhow::Result<()> {
    let runs = fetch(client, factory, limit).await?;
    if runs.is_empty() {
        println!("no runs yet; ask a bot something in `forge`, or with `forge say`");
    }
    for r in runs {
        println!("{}", line(&r));
    }
    Ok(())
}

pub async fn run(
    client: &Client,
    factory: Option<String>,
    command: RunCommand,
) -> anyhow::Result<()> {
    let (name, run) = match command {
        RunCommand::Show { run } => {
            let detail: RunDetail = client
                .call(method::RUN_GET, RunParams { factory, run })
                .await?;
            show(&detail);
            return Ok(());
        }
        RunCommand::Resume { run } => (method::RUN_RESUME, run),
        RunCommand::Cancel { run } => (method::RUN_CANCEL, run),
        RunCommand::Discard { run } => (method::RUN_DISCARD, run),
    };
    let r: RunSummary = client.call(name, RunParams { factory, run }).await?;
    println!("run #{} is {}", r.number, r.status);
    Ok(())
}

fn show(d: &RunDetail) {
    for line in shown(d) {
        println!("{line}");
    }
}
