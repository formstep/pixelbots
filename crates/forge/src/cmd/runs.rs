//! `forge runs` and `forge run <show|resume|cancel|discard> <n>`.

use clap::Subcommand;
use forge::Client;
use forge::text::{clean, place};
use forge_proto::{RunDetail, RunListParams, RunParams, RunStatus, RunSummary, method};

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

/// One run on one line: number, status, bot, channel, tokens.
pub fn line(r: &RunSummary) -> String {
    let error = r
        .error
        .as_deref()
        .map(|e| format!(" · {}", clean(e)))
        .unwrap_or_default();
    let channel = place(&r.channel);
    format!(
        "#{:<5} {:<12} {:<16} {channel:<13} {} in / {} out{error}",
        r.number,
        status(r),
        r.bot,
        r.tokens_in,
        r.tokens_out
    )
}

fn status(r: &RunSummary) -> String {
    // A glyph and a word, never color alone (spec §17.1).
    format!("{} {}", forge::glyphs::run(r.status).glyph, r.status)
}

fn show(d: &RunDetail) {
    println!("{}", line(&d.run));
    println!(
        "  authorization {} · mode {} · config {}",
        d.run.authorization,
        d.run.mode,
        &d.config_snapshot[..12.min(d.config_snapshot.len())]
    );
    for s in &d.steps {
        let summary = clean(s.summary.as_deref().unwrap_or_default());
        println!("  step {} {:<11} {:<8} {summary}", s.n, s.kind, s.status);
    }
    if d.run.status == RunStatus::Interrupted {
        println!("  resume with `forge run resume {}`", d.run.number);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A run's error can quote a model or a command: it prints cleaned.
    #[test]
    fn a_runs_line_prints_its_error_cleaned() {
        let r = RunSummary {
            number: 4,
            id: "r4".into(),
            bot: "developer".into(),
            channel: "all".into(),
            status: RunStatus::Failed,
            wait_reason: None,
            authorization: "you_confirmed".into(),
            mode: "interactive".into(),
            created_at_ms: 0,
            updated_at_ms: 0,
            error: Some("model said \u{1b}]0;pwned\u{7}\u{1b}[2Jno".into()),
            tokens_in: 0,
            tokens_out: 0,
            project: None,
            card: None,
            tainted: false,
            taint_sources: Vec::new(),
        };
        let shown = line(&r);
        assert!(shown.ends_with(" · model said no"), "{shown}");
        assert!(!shown.contains('\u{1b}'), "{shown}");
    }
}
