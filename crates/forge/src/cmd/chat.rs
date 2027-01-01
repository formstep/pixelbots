//! `forge say` and `forge watch`: chat in a shell, for scripts and logs.
//!
//! Output that goes to a closed pipe (`forge watch | head -n 3`) ends the
//! command, quietly; any other write error is the command's.

use crate::render::{Printer, Seen};
use anyhow::Context;
use forge::Client;
use forge::runs::MAY_GO_ON;
use forge_proto::{
    ApprovalNotice, EventRecord, MessageInfo, Notification, PostParams, PostResult, RunChanged,
    RunStatus, SubscribeParams, SubscribeResult, WaitReason, method,
};
use std::collections::HashSet;
use std::io::{self, Write};
use tokio::sync::mpsc::UnboundedReceiver;

/// Whether the background service stayed until there was nothing more to print.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Forged {
    Stayed,
    Left,
}

/// Post one message, print the replies from where it went (one that starts
/// or continues a card's work goes to the card), return when every run it
/// started ends or waits for your answer, once the notice of what it asks
/// (and how to answer) is printed.
pub async fn say(
    mut client: Client,
    factory: Option<String>,
    // The lead's chat as `all`, a project, or a card as `#80`.
    place: String,
    text: String,
) -> anyhow::Result<()> {
    let mut notes = subscribed(&mut client, factory.clone()).await?;
    let result: PostResult = client
        .call(method::CHANNEL_POST, post(factory, &place, &text))
        .await?;
    let mut printer = Printer::default().only(&result.message.channel);
    printer.posted(&text);
    let started = result.runs.iter().map(|r| r.id.clone());
    let said = match report(&result, &place, &mut printer) {
        Ok(()) => replies(&mut printer, &mut notes, started).await,
        Err(e) => Err(e),
    };
    gone(printed(said)?)
}

/// Subscribe `client` to what happens from now on, before acting, so
/// nothing a run does in answer is missed.
pub async fn subscribed(client: &mut Client, factory: Option<String>) -> anyhow::Result<Notes> {
    let notes = client.notifications();
    let _: SubscribeResult = client
        .call(method::SUBSCRIBE, subscribe(factory, None))
        .await?;
    Ok(notes)
}

/// Print what run `id` says from `notes`, until it ends or waits for you
/// again, as `say` does: after you answered what it asked.
pub async fn follow(
    notes: &mut Notes,
    printer: &mut Printer<impl Write>,
    id: String,
) -> anyhow::Result<()> {
    gone(printed(replies(printer, notes, [id]).await)?)
}

/// What `say` and `follow` saw of the background service, as their result.
fn gone(forged: Option<Forged>) -> anyhow::Result<()> {
    match forged {
        Some(Forged::Left) => anyhow::bail!("forged went away"),
        Some(Forged::Stayed) | None => Ok(()),
    }
}

/// A subscription's notifications.
pub type Notes = UnboundedReceiver<Notification>;

/// Print what `runs` say until each ends or waits for you, or the background service goes
/// away; the last line ends either way.
async fn replies(
    printer: &mut Printer<impl Write>,
    notes: &mut Notes,
    runs: impl IntoIterator<Item = String>,
) -> io::Result<Forged> {
    let mut following = Following::new(runs);
    let mut forged = Forged::Stayed;
    while !following.done() {
        let Some(note) = notes.recv().await else {
            forged = Forged::Left;
            break;
        };
        if let Seen::Event(e) = printer.notification(note)?
            && let Some(run) = following.seen(&e)
        {
            printer.note(&format!(
                "pixelbots: {MAY_GO_ON} pixelbots run resume {run} · pixelbots run cancel {run}"
            ))?;
        }
    }
    printer.finish()?;
    Ok(forged)
}

/// The runs `say` follows, by id, until each ends or the notice of what it
/// asks you comes. the background service writes a run's wait for you and that notice in
/// one transaction, the notice last, so the notice is the run's last word
/// until you answer; a wait for something else (a provider) isn't. Whether a
/// run may go on after your limit is asked with no notice: its wait says it.
#[derive(Debug, Default)]
struct Following {
    open: HashSet<String>,
}

impl Following {
    fn new(runs: impl IntoIterator<Item = String>) -> Self {
        Self {
            open: runs.into_iter().collect(),
        }
    }

    fn done(&self) -> bool {
        self.open.is_empty()
    }

    /// Take in `e`. One of the runs may ask whether it goes on after your
    /// limit, which no notice says: that one, by its number.
    fn seen(&mut self, e: &EventRecord) -> Option<u64> {
        if e.kind == "message.posted" {
            if let Ok(m) = serde_json::from_value::<MessageInfo>(e.data.clone())
                && let (Some(ApprovalNotice::Asks { .. }), Some(run)) = (m.approval, m.run_id)
            {
                self.open.remove(&run);
            }
        } else if let Ok(run) = serde_json::from_value::<RunChanged>(e.data.clone()) {
            let asks =
                run.status == RunStatus::Waiting && run.wait_reason == Some(WaitReason::GoOn);
            let stops = asks || stops_writing(run.status);
            if stops && self.open.remove(&run.id) && asks {
                return Some(run.run);
            }
        }
        None
    }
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

/// Print `heading`, then every notification until the background service goes away; the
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

/// Print what came of a message written in `place` besides its runs.
fn report(result: &PostResult, place: &str, printer: &mut Printer<impl Write>) -> io::Result<()> {
    if result.message.channel != place {
        let to = forge::text::place(&result.message.channel);
        printer.note(&format!("pixelbots: sent to {to}"))?;
    }
    // Only on a card is `@all` nobody's name.
    let (all, unknown): (Vec<&String>, Vec<&String>) =
        result.unknown_mentions.iter().partition(|m| *m == "all");
    if !unknown.is_empty() {
        let names: Vec<String> = unknown.iter().map(|m| format!("@{m}")).collect();
        printer.note(&format!("pixelbots: no bot called {}", names.join(", ")))?;
    }
    if !all.is_empty() {
        printer.note("pixelbots: @all asks nobody on a card")?;
    }
    if let Some(note) = &result.note {
        printer.note(&format!("pixelbots: {note}"))?;
    } else if result.runs.is_empty() {
        printer.note("pixelbots: nobody was asked; mention a bot with @")?;
    }
    Ok(())
}

/// A run that won't write more while `say` waits: it's over, or it stopped
/// with the background service. Not [`forge::cards::ended`], which a run that stopped with
/// the background service isn't: it goes on when the background service starts.
fn stops_writing(status: RunStatus) -> bool {
    matches!(
        status,
        RunStatus::Completed
            | RunStatus::Failed
            | RunStatus::Cancelled
            | RunStatus::Rejected
            | RunStatus::Suspended
            | RunStatus::Interrupted
    )
}

fn subscribe(factory: Option<String>, since_seq: Option<i64>) -> SubscribeParams {
    SubscribeParams {
        factory,
        since_seq,
        deltas: true,
    }
}

fn post(factory: Option<String>, place: &str, text: &str) -> PostParams {
    PostParams {
        factory,
        channel: place.to_string(),
        text: text.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::replies::tests::{piece, reply};
    use forge_proto::notify;
    use serde_json::json;
    use tokio::sync::mpsc;

    /// the background service sends `notes`, then goes away.
    fn going_away(notes: Vec<Notification>) -> UnboundedReceiver<Notification> {
        let (tx, rx) = mpsc::unbounded_channel();
        for n in notes {
            tx.send(n).expect("the receiver is here");
        }
        rx
    }

    fn event(kind: &str, data: serde_json::Value) -> Notification {
        let record = EventRecord {
            seq: 1,
            factory: "acme".into(),
            ts_ms: 0,
            kind: kind.into(),
            subject: "run:1".into(),
            data,
        };
        Notification::new(notify::EVENT, record)
    }

    /// Run #1 becomes `status`, for `reason`.
    fn run(status: &str, reason: Option<&str>) -> Notification {
        event(
            &format!("run.{status}"),
            json!({ "run": 1, "id": "run-1", "bot": "developer", "channel": "all",
                "status": status, "wait_reason": reason, "authorization": "you_confirmed" }),
        )
    }

    /// the background service's notice that run #1 asks to run `pwd`.
    fn ask() -> Notification {
        let notice = MessageInfo {
            author: "forge".into(),
            author_kind: "forge".into(),
            approval: Some(ApprovalNotice::Asks {
                id: 2,
                what: "developer asks to run `pwd`".into(),
            }),
            ..reply("run-1", None, "developer asks to run `pwd`; answer it")
        };
        event(
            "message.posted",
            serde_json::to_value(notice).expect("json"),
        )
    }

    /// What `say` prints from `notes`, and whether the background service stayed until
    /// there was nothing more to print.
    async fn said(notes: Vec<Notification>) -> (String, Forged) {
        let mut out = Vec::new();
        let forged = replies(
            &mut Printer::to(&mut out),
            &mut going_away(notes),
            ["run-1".to_string()],
        )
        .await
        .expect("printed");
        (String::from_utf8(out).expect("text"), forged)
    }

    /// the background service stores a run's wait and its notice together, the notice
    /// second: `say` stops once the notice is printed.
    #[tokio::test]
    async fn say_prints_what_a_run_asks_before_it_stops() {
        let asked = "forge › developer asks to run `pwd`; answer it\n";
        let hi = || Notification::new(notify::RUN_DELTA, piece("run-1", 0, "Hi"));
        for notes in [
            vec![hi(), run("waiting", Some("permission")), ask()],
            vec![hi(), run("waiting", Some("budget")), ask()],
        ] {
            assert_eq!(
                said(notes).await,
                (format!("developer › Hi\n{asked}"), Forged::Stayed)
            );
        }
        // A wait you can't answer doesn't stop it; an end does.
        let provider = vec![run("waiting", Some("provider"))];
        assert_eq!(said(provider).await, (String::new(), Forged::Left));
        let ended = vec![run("waiting", Some("provider")), run("completed", None)];
        assert_eq!(said(ended).await, (String::new(), Forged::Stayed));
    }

    /// Your limit has reset and the switch has the run ask you: nothing more
    /// comes until you say so.
    #[tokio::test]
    async fn say_stops_at_a_run_that_may_go_on_and_says_how_to_let_it() {
        let waits = || run("waiting", Some("go_on"));
        let asks = "pixelbots: Claude's limit has reset: may it go on? \
                    pixelbots run resume 1 · pixelbots run cancel 1\n";
        let notes = vec![run("waiting", Some("provider")), waits(), waits()];
        assert_eq!(said(notes).await, (asks.into(), Forged::Stayed));
    }

    #[test]
    fn say_tells_where_a_message_went_and_what_no_run_says_of_it() {
        let told = |place: &str, to: &str, note: Option<&str>| {
            let message = MessageInfo {
                channel: to.into(),
                ..reply("run-1", None, "take #80")
            };
            let result = PostResult {
                message,
                runs: Vec::new(),
                note: note.map(String::from),
                unknown_mentions: Vec::new(),
            };
            let mut out = Vec::new();
            report(&result, place, &mut Printer::to(&mut out)).expect("printed");
            String::from_utf8(out).expect("text")
        };
        assert_eq!(
            told("all", "#80", Some("workflow `build` works on #80")),
            "pixelbots: sent to #80\npixelbots: workflow `build` works on #80\n"
        );
        assert_eq!(
            told("all", "all", None),
            "pixelbots: nobody was asked; mention a bot with @\n"
        );
        assert_eq!(
            told("@lead", "all", Some("read")),
            "pixelbots: sent to the factory's chat\npixelbots: read\n"
        );
    }

    #[tokio::test]
    async fn say_and_watch_end_the_last_line_when_forged_goes_away() {
        let half = || Notification::new(notify::RUN_DELTA, piece("run-1", 0, "Hel"));
        let mut out = Vec::new();
        let followed = replies(
            &mut Printer::to(&mut out),
            &mut going_away(vec![half()]),
            ["run-1".to_string()],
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

    #[test]
    fn a_closed_pipe_ends_the_command_quietly_and_other_errors_dont() {
        let closed = io::Error::from(io::ErrorKind::BrokenPipe);
        assert_eq!(printed::<Forged>(Err(closed)).unwrap(), None);
        let full = io::Error::from(io::ErrorKind::StorageFull);
        printed::<Forged>(Err(full)).expect_err("a full disk is the command's error");
        assert_eq!(printed(Ok(Forged::Left)).unwrap(), Some(Forged::Left));
    }
}
