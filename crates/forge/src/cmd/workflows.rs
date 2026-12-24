//! `forge workflow`: the factory's workflows (spec §9.2), their runs, and
//! starting, pausing, resuming and cancelling one.

use clap::Subcommand;
use forge::Client;
use forge::routines::near;
use forge::text::{clean, short};
use forge_proto::{
    FactoryParams, WorkflowAttempt, WorkflowInfo, WorkflowRunInfo, WorkflowRunParams,
    WorkflowRunsParams, WorkflowStartParams, method,
};
use std::fmt::Write as _;

#[derive(Subcommand)]
pub enum WorkflowCommand {
    /// The workflows in `workflows/`, as the files you trust say.
    List,
    /// The newest workflow runs.
    Runs {
        #[arg(long, default_value_t = 20)]
        limit: u32,
    },
    /// One workflow run: where it is, and each attempt at each step.
    Show { number: u64 },
    /// Start a run of a workflow.
    Start {
        workflow: String,
        /// The linked project it works on; its card's if none.
        #[arg(long)]
        project: Option<String>,
        /// The commit its branch starts from; the project's newest if none.
        #[arg(long)]
        commit: Option<String>,
        /// The card it works on.
        #[arg(long)]
        card: Option<u64>,
        /// Where it tells and asks you; `all` if none.
        #[arg(long)]
        channel: Option<String>,
    },
    /// Pause a running workflow run; its step's run goes on.
    Pause { number: u64 },
    /// Let a paused one go on: its steps get their attempts again.
    Resume { number: u64 },
    /// Cancel one, and the run of its step.
    Cancel { number: u64 },
}

pub async fn workflow(
    client: &Client,
    factory: Option<String>,
    command: WorkflowCommand,
) -> anyhow::Result<()> {
    let run = |number| WorkflowRunParams {
        factory: factory.clone(),
        number,
    };
    let now = jiff::Timestamp::now().as_millisecond();
    match command {
        WorkflowCommand::List => {
            let all: Vec<WorkflowInfo> = client
                .call(method::WORKFLOW_LIST, FactoryParams { factory })
                .await?;
            if all.is_empty() {
                println!("No workflows: each is a file in workflows/.");
            }
            for w in &all {
                println!("{}", line(w));
            }
        }
        WorkflowCommand::Runs { limit } => {
            let params = WorkflowRunsParams { factory, limit };
            let runs: Vec<WorkflowRunInfo> = client.call(method::WORKFLOW_RUNS, params).await?;
            if runs.is_empty() {
                println!("No workflow runs yet.");
            }
            for r in &runs {
                println!("{}", run_line(r, now));
            }
        }
        WorkflowCommand::Show { number } => {
            let r: WorkflowRunInfo = client.call(method::WORKFLOW_GET_RUN, run(number)).await?;
            println!("{}", shown(&r, now));
        }
        WorkflowCommand::Start {
            workflow,
            project,
            commit,
            card,
            channel,
        } => {
            let project = match (project, card) {
                // The card says which project it's on.
                (None, Some(number)) => {
                    let detail = super::cards::show(client, factory.clone(), number).await?;
                    detail.card.project
                }
                (project, _) => project,
            };
            let params = WorkflowStartParams {
                factory,
                workflow,
                project,
                commit,
                channel,
                card,
            };
            let r: WorkflowRunInfo = client.call(method::WORKFLOW_START, params).await?;
            println!("{}", started_line(&r));
        }
        WorkflowCommand::Pause { number } => {
            change(client, method::WORKFLOW_PAUSE, run(number)).await?;
        }
        WorkflowCommand::Resume { number } => {
            change(client, method::WORKFLOW_RESUME, run(number)).await?;
        }
        WorkflowCommand::Cancel { number } => {
            change(client, method::WORKFLOW_CANCEL, run(number)).await?;
        }
    }
    Ok(())
}

/// Pause a workflow run, let it go on or cancel it, as `how` names, and
/// say what it is now.
async fn change(client: &Client, how: &str, run: WorkflowRunParams) -> anyhow::Result<()> {
    let r: WorkflowRunInfo = client.call(how, run).await?;
    println!("workflow run #{} is {}", r.number, r.status.as_str());
    Ok(())
}

/// What starting a workflow came to.
fn started_line(r: &WorkflowRunInfo) -> String {
    format!(
        "{} started as workflow run #{}",
        clean(&r.workflow),
        r.number
    )
}

/// `build-feature  v1  card · branch  plan → build → test`
fn line(w: &WorkflowInfo) -> String {
    format!(
        "{:<20} v{:<3} {} · {:<8} {}",
        clean(&w.id),
        w.version,
        clean(&w.input),
        clean(&w.workspace),
        clean(&w.steps.join(" → "))
    )
}

/// `#4  build-feature  paused  card #61 · started 11:17`
fn run_line(r: &WorkflowRunInfo, now_ms: i64) -> String {
    let mut text = format!(
        "#{:<4} {:<20} {:<9}",
        r.number,
        clean(&r.workflow),
        r.status.as_str()
    );
    if let Some(card) = r.card {
        let _ = write!(text, " card #{card} ·");
    }
    let _ = write!(text, " started {}", near(r.started_at_ms, now_ms));
    text
}

/// A workflow run and its attempts, as `forge workflow show` prints it.
fn shown(r: &WorkflowRunInfo, now_ms: i64) -> String {
    let mut text = format!(
        "workflow run #{} · {} v{} · {}",
        r.number,
        clean(&r.workflow),
        r.version,
        r.status.as_str()
    );
    if let Some(why) = &r.error {
        let _ = write!(text, "\n  why     {}", clean(why));
    }
    let _ = write!(text, "\n  in      #{}", clean(&r.channel));
    if let Some(project) = &r.project {
        let _ = write!(text, "\n  project {}", clean(project));
    }
    if let Some(card) = r.card {
        let _ = write!(text, "\n  card    #{card}");
    }
    if let Some(branch) = &r.branch {
        let base = r.base_sha.as_deref().map(clean);
        let from = base.as_deref().map_or("…", short);
        let _ = write!(text, "\n  branch  {} from {from}", clean(branch));
    }
    let _ = write!(text, "\n  tokens  {} of {}", r.tokens_used, r.budget_tokens);
    let _ = write!(text, "\n  started {}", near(r.started_at_ms, now_ms));
    for a in &r.attempts {
        let _ = write!(text, "\n  {}", attempt(a));
    }
    text
}

/// `build  attempt 2  failed  run #7: the tests failed`
fn attempt(a: &WorkflowAttempt) -> String {
    let mut text = format!(
        "{:<12} attempt {}  {:<7}",
        clean(&a.step),
        a.attempt,
        a.status.as_str()
    );
    if let Some(run) = a.run {
        let _ = write!(text, " run #{run}");
    }
    if let Some(why) = &a.error {
        let _ = write!(text, ": {}", clean(why).replace('\n', " "));
    }
    text.trim_end().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::fake_forged::{self, ok};
    use forge_proto::{AttemptStatus, WorkflowStatus};
    use serde_json::json;

    /// The project `forge workflow start feature` asks forged for, with
    /// these options and card #41 on `board`, and the methods it called.
    async fn started(
        project: Option<&str>,
        card: Option<u64>,
        board: Option<&'static str>,
    ) -> (Option<String>, Vec<String>) {
        let (client, forged) = fake_forged::start(move |call| match call.method.as_str() {
            method::CARD_SHOW => {
                assert_eq!(call.params["number"], 41);
                let card = json!({ "number": 41, "project": board, "column": "backlog",
                    "title": "Export", "description": "", "priority": "normal", "labels": [],
                    "assignee": null, "due": null, "blocked_by": [], "version": 1,
                    "created_by": "you", "created_at_ms": 0, "updated_at_ms": 0 });
                ok(
                    call,
                    json!({ "card": card, "description_by": "you", "comments": [], "activity": [] }),
                )
            }
            method::WORKFLOW_START => ok(call, run()),
            other => panic!("not expected: {other}"),
        })
        .await;
        let start = WorkflowCommand::Start {
            workflow: "feature".into(),
            project: project.map(String::from),
            commit: None,
            card,
            channel: None,
        };
        workflow(&client, None, start).await.expect("started");
        drop(client);
        let calls = forged.calls().await;
        let asked: WorkflowStartParams =
            serde_json::from_value(calls.last().expect("a call").params.clone()).expect("params");
        assert_eq!(asked.card, card);
        let methods = calls.into_iter().skip(1).map(|c| c.method).collect();
        (asked.project, methods)
    }

    /// Card #58: without `--project`, a card on a linked project's board was
    /// refused as not on the factory's own.
    #[tokio::test]
    async fn a_start_without_a_project_works_on_its_cards() {
        let (project, _) = started(None, Some(41), Some("shop")).await;
        assert_eq!(project.as_deref(), Some("shop"));
        let (project, _) = started(None, Some(41), None).await;
        assert_eq!(project, None, "a card on the factory's own board");
    }

    /// forged decides whether the card is on the project you named.
    #[tokio::test]
    async fn a_start_with_a_project_or_no_card_asks_as_you_said() {
        for (project, card) in [(Some("web"), Some(41)), (Some("web"), None), (None, None)] {
            let (asked, methods) = started(project, card, Some("shop")).await;
            assert_eq!(asked.as_deref(), project);
            assert_eq!(methods, [method::WORKFLOW_START]);
        }
    }

    fn run() -> WorkflowRunInfo {
        WorkflowRunInfo {
            number: 4,
            workflow: "build-feature".into(),
            version: 1,
            status: WorkflowStatus::Paused,
            error: Some("step `test` failed its 3 attempts\u{1b}[2J".into()),
            channel: "all".into(),
            project: Some("shop".into()),
            card: Some(61),
            branch: Some("forge/build-feature-4".into()),
            base_sha: Some("0123456789abcdef0123".into()),
            round: 1,
            budget_tokens: 2_000_000,
            tokens_used: 12_000,
            started_at_ms: 0,
            ended_at_ms: None,
            attempts: vec![WorkflowAttempt {
                step: "test".into(),
                attempt: 3,
                round: 1,
                status: AttemptStatus::Failed,
                run: None,
                error: Some("`cargo test` failed:\nboom".into()),
            }],
        }
    }

    #[test]
    fn a_run_shows_where_it_is_and_each_attempt_cleaned() {
        let text = shown(&run(), 0);
        assert!(
            text.starts_with("workflow run #4 · build-feature v1 · paused"),
            "{text}"
        );
        assert!(
            text.contains("branch  forge/build-feature-4 from 0123456789ab"),
            "{text}"
        );
        assert!(
            text.ends_with("\n  test         attempt 3  failed : `cargo test` failed: boom"),
            "{text}"
        );
        assert!(!text.contains('\u{1b}'), "escapes never show: {text}");
        assert!(run_line(&run(), 0).contains("card #61"));
    }

    /// A workflow's and its steps' names are from its file, and a branch's
    /// from the workflow's too: none is printed with an escape in it, and
    /// a commit is cut by characters.
    #[test]
    fn what_forged_names_is_printed_without_escapes() {
        let odd = |word: &str| format!("{word}\u{1b}[2J");
        let w = WorkflowInfo {
            id: odd("build"),
            version: 2,
            input: odd("card"),
            workspace: odd("branch"),
            steps: vec![odd("plan"), odd("build")],
        };
        assert_eq!(
            line(&w),
            "build                v2   card · branch   plan → build"
        );
        let mut r = WorkflowRunInfo {
            workflow: odd("build"),
            channel: odd("all"),
            project: Some(odd("shop")),
            branch: Some(odd("forge/build-4")),
            base_sha: Some("aééééééé".into()),
            ..run()
        };
        r.attempts[0].step = odd("test");
        let text = shown(&r, 0);
        assert!(
            text.contains("\n  in      #all\n  project shop\n"),
            "{text}"
        );
        assert!(
            text.contains("\n  branch  forge/build-4 from aééééééé\n"),
            "{text}"
        );
        assert!(
            text.contains("\n  test         attempt 3  failed "),
            "{text}"
        );
        assert!(run_line(&r, 0).starts_with("#4    build                paused"));
        assert_eq!(started_line(&r), "build started as workflow run #4");
        assert!(!text.contains('\u{1b}'), "{text}");
    }

    #[test]
    fn a_workflow_is_one_line() {
        let w = WorkflowInfo {
            id: "build-feature".into(),
            version: 2,
            input: "card".into(),
            workspace: "branch".into(),
            steps: vec!["plan".into(), "build".into()],
        };
        assert_eq!(
            line(&w),
            "build-feature        v2   card · branch   plan → build"
        );
    }
}
