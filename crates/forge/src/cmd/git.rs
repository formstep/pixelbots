//! `forge git <snapshots|restore>`: the snapshots Forge saved before bots'
//! destructive git commands, and putting one back (spec §8.6).

use clap::Subcommand;
use forge::Client;
use forge::text::clean;
use forge_proto::{GitRestoreParams, GitSnapshotsParams, RestoreResult, SnapshotInfo, method};

#[derive(Subcommand)]
pub enum GitCommand {
    /// List the snapshots saved before destructive git commands.
    Snapshots {
        #[arg(long, default_value_t = 20)]
        limit: u32,
    },
    /// Put a snapshot back: its branch, commit, files and refs. What is
    /// there now is saved first, so this can be undone the same way.
    Restore { id: u64 },
}

pub async fn git(
    client: &Client,
    factory: Option<String>,
    command: GitCommand,
) -> anyhow::Result<()> {
    match command {
        GitCommand::Snapshots { limit } => {
            let found: Vec<SnapshotInfo> = client
                .call(method::GIT_SNAPSHOTS, GitSnapshotsParams { factory, limit })
                .await?;
            if found.is_empty() {
                println!("{NONE}");
            }
            for s in &found {
                println!("{}", line(s));
            }
        }
        GitCommand::Restore { id } => {
            let done: RestoreResult = client
                .call(method::GIT_RESTORE, GitRestoreParams { factory, id })
                .await?;
            println!("{}", restored(&done));
        }
    }
    Ok(())
}

/// What's said where there's no snapshot to list.
pub const NONE: &str = "no snapshots yet";

/// One line per snapshot: id, what it was saved before, where.
pub fn line(s: &SnapshotInfo) -> String {
    let run = s.run.map(|n| format!(" run #{n}")).unwrap_or_default();
    let branch = s
        .branch
        .as_deref()
        .map(|b| format!(" on {b}"))
        .unwrap_or_default();
    let restored = if s.restored { " · restored" } else { "" };
    clean(&format!(
        "{:>4}  before `{}`{run} in {}{branch}{restored}",
        s.id, s.command, s.repo
    ))
}

/// What a restore did, and how to undo it.
pub fn restored(r: &RestoreResult) -> String {
    clean(&format!(
        "restored snapshot {} in {}; what was there is snapshot {} (`pixelbots git restore {}` undoes this)",
        r.restored.id, r.restored.repo, r.before.id, r.before.id
    ))
}
