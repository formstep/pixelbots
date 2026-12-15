//! `forge say` and `forge watch`: chat for scripts and logs. People use the TUI.
//!
//! Output that goes to a closed pipe (`forge watch | head -n 3`) ends the
//! command, quietly; any other write error is the command's.

use crate::render::{Printer, Seen};
use anyhow::Context;
use forge::Client;
use forge_proto::{Notification, PostParams, PostResult, SubscribeParams, SubscribeResult, method};
use std::collections::HashSet;
use std::io::{self, Write};
use tokio::sync::mpsc::UnboundedReceiver;

/// Whether forged stayed until there was nothing more to print.
#[derive(Debug, PartialEq, Eq)]
enum Forged {
    Stayed,
    Left,
}

/// Post one message, print the replies, return when every run it started
/// ends or waits for your answer (the notice says how to give it).
pub async fn say(
    mut client: Client,
    factory: Option<String>,
    channel: String,
    text: String,
) -> anyhow::Result<()> {
    let mut notes = client.notifications();
    let _: SubscribeResult = client
        .call(method::SUBSCRIBE, subscribe(factory.clone(), None))
        .await?;
    let mut printer = Printer::for_channel(&channel);
    printer.posted(&text);
    let result: PostResult = client
        .call(method::CHANNEL_POST, post(factory, &channel, &text))
        .await?;
    match printed(replies(&mut printer, &mut notes, &result).await)? {
        Some(Forged::Left) => anyhow::bail!("forged went away"),
        Some(Forged::Stayed) | None => Ok(()),
    }
}

/// Print what the runs `result` started say until each ends or waits for
/// you, or forged goes away; the last line ends either way.
async fn replies(
    printer: &mut Printer<impl Write>,
    notes: &mut UnboundedReceiver<Notification>,
    result: &PostResult,
) -> io::Result<Forged> {
    report_unknown(result, printer)?;
    let mut open: HashSet<u64> = result.runs.iter().map(|r| r.number).collect();
    let mut forged = Forged::Stayed;
    while !open.is_empty() {
        let Some(note) = notes.recv().await else {
            forged = Forged::Left;
            break;
        };
        if let Seen::Event(e) = printer.notification(note)?
            && (ends_a_run(&e.kind) || waits_for_you(&e))
            && let Some(n) = e.data["run"].as_u64()
        {
            open.remove(&n);
        }
    }
    printer.finish()?;
    Ok(forged)
}

/// Print everything that happens: stored events and live model output.
pub async fn watch(
    mut client: Client,
    factory: Option<String>,
    since: Option<i64>,
) -> anyhow::Result<()> {
    let mut notes = client.notifications();
    let sub: SubscribeResult = client
        .call(method::SUBSCRIBE, subscribe(factory, since))
        .await?;
    let mut printer = Printer::default();
    let from = since.unwrap_or(sub.last_seq);
    let heading = format!("watching {} from event {from}", sub.factory);
    // Watching ends when forged goes away, and that's no error.
    printed(everything(&mut printer, &mut notes, &heading).await)?;
    Ok(())
}

/// Print `heading`, then every notification until forged goes away; the
/// last line ends then.
async fn everything(
    printer: &mut Printer<impl Write>,
    notes: &mut UnboundedReceiver<Notification>,
    heading: &str,
) -> io::Result<()> {
    printer.note(heading)?;
    while let Some(note) = notes.recv().await {
        if let Seen::Event(e) = printer.notification(note)?
            && e.kind != "message.posted"
        {
            printer.note(&format!("[{}] {} {}", e.seq, e.kind, e.subject))?;
        }
    }
    printer.finish()
}

/// Printing came to `result`. A closed pipe means nobody reads anymore,
/// which ends the command without an error, and with nothing (`None`).
fn printed<T>(result: io::Result<T>) -> anyhow::Result<Option<T>> {
    match result {
        Err(e) if e.kind() == io::ErrorKind::BrokenPipe => Ok(None),
        result => result.map(Some).context("can't print"),
    }
}

fn report_unknown(result: &PostResult, printer: &mut Printer<impl Write>) -> io::Result<()> {
    if !result.unknown_mentions.is_empty() {
        printer.note(&format!(
            "forge: no bot called {}",
            result
                .unknown_mentions
                .iter()
                .map(|m| format!("@{m}"))
                .collect::<Vec<_>>()
                .join(", ")
        ))?;
    }
    if result.runs.is_empty() {
        printer.note("forge: nobody was asked; mention a bot with @")?;
    }
    Ok(())
}

fn ends_a_run(kind: &str) -> bool {
    matches!(
        kind,
        "run.completed" | "run.failed" | "run.cancelled" | "run.suspended" | "run.interrupted"
    )
}

/// A run that waits for your answer, which a script can't give here.
fn waits_for_you(e: &forge_proto::EventRecord) -> bool {
    e.kind == "run.waiting"
        && matches!(
            e.data["wait_reason"].as_str(),
            Some("permission" | "budget")
        )
}

fn subscribe(factory: Option<String>, since_seq: Option<i64>) -> SubscribeParams {
    SubscribeParams {
        factory,
        since_seq,
        deltas: true,
    }
}

fn post(factory: Option<String>, channel: &str, text: &str) -> PostParams {
    PostParams {
        factory,
        channel: channel.to_string(),
        text: text.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::replies::tests::{piece, reply};
    use forge_proto::{EventRecord, notify};
    use serde_json::json;
    use tokio::sync::mpsc;

    /// forged sends `notes`, then goes away.
    fn going_away(notes: Vec<Notification>) -> UnboundedReceiver<Notification> {
        let (tx, rx) = mpsc::unbounded_channel();
        for n in notes {
            tx.send(n).expect("the receiver is here");
        }
        rx
    }

    #[tokio::test]
    async fn say_and_watch_end_the_last_line_when_forged_goes_away() {
        let half = || Notification::new(notify::RUN_DELTA, piece("run-1", 0, "Hel"));
        let posted = PostResult {
            message: reply("you", None, "@developer hi"),
            runs: vec![
                serde_json::from_value(json!({ "number": 1, "id": "run-1",
                    "bot": "developer", "channel": "all", "status": "running",
                    "authorization": "you_confirmed", "mode": "interactive",
                    "created_at_ms": 0, "updated_at_ms": 0, "tokens_in": 0, "tokens_out": 0 }))
                .expect("a run"),
            ],
            unknown_mentions: Vec::new(),
        };
        let mut out = Vec::new();
        let followed = replies(
            &mut Printer::to(&mut out),
            &mut going_away(vec![half()]),
            &posted,
        )
        .await;
        assert_eq!(followed.unwrap(), Forged::Left);
        assert_eq!(String::from_utf8(out).unwrap(), "developer › Hel\n");

        let mut out = Vec::new();
        everything(
            &mut Printer::to(&mut out),
            &mut going_away(vec![half()]),
            "watching acme",
        )
        .await
        .unwrap();
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "watching acme\ndeveloper › Hel\n"
        );
    }

    fn event(kind: &str, reason: Option<&str>) -> EventRecord {
        EventRecord {
            seq: 1,
            factory: "acme".into(),
            ts_ms: 0,
            kind: kind.into(),
            subject: "run:1".into(),
            data: json!({ "run": 1, "wait_reason": reason }),
        }
    }

    #[test]
    fn a_closed_pipe_ends_the_command_quietly_and_other_errors_dont() {
        let closed = io::Error::from(io::ErrorKind::BrokenPipe);
        assert_eq!(printed::<Forged>(Err(closed)).unwrap(), None);
        let full = io::Error::from(io::ErrorKind::StorageFull);
        printed::<Forged>(Err(full)).expect_err("a full disk is the command's error");
        assert_eq!(printed(Ok(Forged::Left)).unwrap(), Some(Forged::Left));
    }

    #[test]
    fn say_stops_at_an_ask_but_not_at_a_provider_wait() {
        assert!(waits_for_you(&event("run.waiting", Some("permission"))));
        assert!(!waits_for_you(&event("run.waiting", Some("provider"))));
        assert!(!waits_for_you(&event("run.running", None)));
        assert!(ends_a_run("run.completed") && !ends_a_run("run.waiting"));
    }
}
