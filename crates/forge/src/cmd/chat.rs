//! `forge say` and `forge watch`: chat for scripts and logs. People use the TUI.

use crate::render::{Printer, Seen};
use forge::Client;
use forge_proto::{PostParams, PostResult, SubscribeParams, SubscribeResult, method};
use std::collections::HashSet;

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
    report_unknown(&result, &mut printer);

    let mut open: HashSet<u64> = result.runs.iter().map(|r| r.number).collect();
    while !open.is_empty() {
        let Some(note) = notes.recv().await else {
            anyhow::bail!("forged went away");
        };
        if let Seen::Event(e) = printer.notification(note)
            && (ends_a_run(&e.kind) || waits_for_you(&e))
            && let Some(n) = e.data["run"].as_u64()
        {
            open.remove(&n);
        }
    }
    printer.finish();
    Ok(())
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
    printer.note(&format!(
        "watching {} from event {}",
        sub.factory,
        since.unwrap_or(sub.last_seq)
    ));
    while let Some(note) = notes.recv().await {
        if let Seen::Event(e) = printer.notification(note)
            && e.kind != "message.posted"
        {
            printer.note(&format!("[{}] {} {}", e.seq, e.kind, e.subject));
        }
    }
    Ok(())
}

fn report_unknown(result: &PostResult, printer: &mut Printer) {
    if !result.unknown_mentions.is_empty() {
        printer.note(&format!(
            "forge: no bot called {}",
            result
                .unknown_mentions
                .iter()
                .map(|m| format!("@{m}"))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    if result.runs.is_empty() {
        printer.note("forge: nobody was asked; mention a bot with @");
    }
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
    use forge_proto::EventRecord;
    use serde_json::json;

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
    fn say_stops_at_an_ask_but_not_at_a_provider_wait() {
        assert!(waits_for_you(&event("run.waiting", Some("permission"))));
        assert!(!waits_for_you(&event("run.waiting", Some("provider"))));
        assert!(!waits_for_you(&event("run.running", None)));
        assert!(ends_a_run("run.completed") && !ends_a_run("run.waiting"));
    }
}
