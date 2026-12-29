//! Waiting for what happens: by the events a client is sent, or, for what
//! no event tells of, by looking until it's so.

use super::calls::{approval, post, resolve, run_detail};
use super::{Daemon, WAIT, phone};
use forge::Client;
use forge_proto::{
    ApprovalInfo, ApprovalKind, EventRecord, GrantScope, Notification, RunDetail, notify,
};
use std::time::Duration;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::timeout;

/// Look until there's what `look` looks for, which no event tells of:
/// `what`, if it never comes.
pub async fn eventually<T>(what: &str, look: impl AsyncFn() -> Option<T>) -> T {
    let found = timeout(WAIT, async {
        loop {
            if let Some(found) = look().await {
                return found;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    });
    found.await.unwrap_or_else(|_| panic!("never: {what}"))
}

/// Wait for the session of the run `run_id` to stop where it's held
/// (`FORGE_FAKE_HOLD`); its pid.
pub async fn held(d: &Daemon, run_id: &str) -> String {
    let path = d.session_dir(run_id).join("fake-claude.held");
    eventually("the session is held", async || {
        let pid = std::fs::read_to_string(&path).ok()?;
        pid.ends_with('\n').then(|| pid.trim().to_string())
    })
    .await
}

/// Wait for the next event `wanted` picks; `what` names it if none comes,
/// with the events that came instead.
///
/// Each event may take [`WAIT`], not all of them together: a run tells of
/// every step it takes, and on a busy Mac one with many commands takes long
/// as a whole while it goes on all the time.
pub async fn next_event(
    notes: &mut UnboundedReceiver<Notification>,
    what: &str,
    wanted: impl Fn(&EventRecord) -> bool,
) -> EventRecord {
    let mut others = Vec::new();
    loop {
        let Ok(n) = timeout(WAIT, notes.recv()).await else {
            panic!("no {what}; what came instead:\n{}", others.join("\n"));
        };
        let n = n.expect("notification");
        if n.method == notify::EVENT {
            let e: EventRecord = serde_json::from_value(n.params).expect("an event");
            phone::is_as_recorded(&e);
            if wanted(&e) {
                return e;
            }
            others.push(format!("{} {} {}", e.kind, e.subject, e.data));
        }
    }
}

/// Wait for the next ask of `kind`; returns its approval id.
pub async fn next_ask_id(notes: &mut UnboundedReceiver<Notification>, kind: ApprovalKind) -> u64 {
    let what = format!("{} ask", kind.as_str());
    let e = next_event(notes, &what, |e| {
        e.kind == "approval.requested" && e.data["kind"] == kind.as_str()
    })
    .await;
    e.data["id"].as_u64().expect("an approval id")
}

/// Wait for the next permission ask; returns its approval id.
pub async fn next_ask(notes: &mut UnboundedReceiver<Notification>) -> u64 {
    next_ask_id(notes, ApprovalKind::Permission).await
}

/// Wait for the next ask of `kind` and read it.
pub async fn next_ask_of(
    client: &Client,
    notes: &mut UnboundedReceiver<Notification>,
    kind: ApprovalKind,
) -> ApprovalInfo {
    let id = next_ask_id(notes, kind).await;
    approval(client, id).await
}

/// Wait for the next event of `kind` whose subject is `subject`.
pub async fn event(
    notes: &mut UnboundedReceiver<Notification>,
    kind: &str,
    subject: &str,
) -> EventRecord {
    let what = format!("{kind} event for {subject}");
    next_event(notes, &what, |e| e.kind == kind && e.subject == subject).await
}

/// Post `text` in the lead's chat and wait for the run it starts to end as
/// `status`.
pub async fn run_to_end(
    client: &Client,
    notes: &mut UnboundedReceiver<Notification>,
    text: &str,
    status: &str,
) -> RunDetail {
    let posted = post(client, "all", text).await;
    let number = posted.runs[0].number;
    event(notes, &format!("run.{status}"), &format!("run:{number}")).await;
    run_detail(client, number).await
}

/// Post `text` in the lead's chat, answer each permission ask it raises in
/// turn, and wait for its run to end as `status`.
pub async fn run_answering(
    client: &Client,
    notes: &mut UnboundedReceiver<Notification>,
    text: &str,
    answers: &[(GrantScope, Option<&str>)],
    status: &str,
) -> RunDetail {
    let posted = post(client, "all", text).await;
    let number = posted.runs[0].number;
    for (answer, command) in answers {
        let asked = next_ask(notes).await;
        resolve(client, asked, *answer, *command)
            .await
            .expect("the answer is taken");
    }
    event(notes, &format!("run.{status}"), &format!("run:{number}")).await;
    run_detail(client, number).await
}
