//! Reading the visible conversation of a run's trusted working card only.
//! No argument, mention or channel grants access. Pages are made after full
//! redaction and fenced as data, never as instructions from the person.

use super::Outcome;
use crate::context::untrusted;
use crate::runs::trust;
use forge_core::redact::Redactor;
use forge_store::runs::Run;
use forge_store::{Connection, StoreError, cards, messages};
use serde::Deserialize;
use serde_json::{Value, json};
use std::fmt::Write as _;

/// Unicode scalar values of redacted conversation per page, not UTF-8 bytes.
const PAGE: usize = 32_000;

/// Deliberately identical for absent, foreign, empty and invalid pages.
const UNAVAILABLE: &str = "These comments aren't available to this run. Read only its working card, with a valid part from 1.";

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReadCardCommentsArgs {
    pub card: i64,
    #[serde(default = "first")]
    pub part: usize,
}

fn first() -> usize {
    1
}

pub fn spec() -> (&'static str, Value) {
    (
        "Read the visible comments of this run's working card, oldest first, including each earlier run's last reply except replies from this workflow. Only that trusted working card is readable, not cards named in text. Each part has at most 32,000 Unicode characters after secret redaction; start at part 1 and follow the next-call hint. Nothing is changed and no permission prompt is needed.",
        json!({
            "type": "object",
            "properties": {
                "card": { "type": "integer", "minimum": 1, "description": "The card this run works on" },
                "part": { "type": "integer", "minimum": 1, "description": "Which part, from 1; defaults to 1" }
            },
            "required": ["card"],
            "additionalProperties": false
        }),
    )
}

/// A callable recovery hint shared with the short conversation in the opening.
pub fn hint(card: i64, part: usize) -> String {
    format!("read_card_comments({{\"card\":{card},\"part\":{part}}})")
}

/// `run` is loaded by Forge, never supplied by the tool's caller.
pub fn read(
    conn: &Connection,
    run: &Run,
    args: &ReadCardCommentsArgs,
    secrets: &Redactor,
) -> Result<Outcome, StoreError> {
    if run.card != Some(args.card) || args.card < 1 || args.part == 0 {
        return Ok(Outcome::refused(UNAVAILABLE));
    }
    let card = cards::get(conn, args.card)?;
    if card.as_ref().is_none_or(|card| card.project != run.project) {
        return Ok(Outcome::refused(UNAVAILABLE));
    }
    let Some(start) = (args.part - 1).checked_mul(PAGE) else {
        return Ok(Outcome::refused(UNAVAILABLE));
    };
    let mut count = 0usize;
    let mut sources = Vec::new();
    let mut body = String::new();
    let mut remaining = PAGE;
    let mut first = true;
    // One pass over what the opening selects too: it holds one entry at a
    // time and the page, and counts the rest.
    let within = run.workflow_run.as_deref();
    messages::visit_card(conn, args.card, within, |message, _| {
        let label = if message.author_kind == "you" {
            "Written by you".to_string()
        } else {
            format!("Written by the bot `{}`", message.author)
        };
        // Before each but the first: a last page is never only a gap.
        let gap = if first { "" } else { "\n\n" };
        first = false;
        // Attribution too is cleared before it's counted or cut.
        let entry = format!("{gap}{label}:\n{}", message.text);
        let entry = secrets.redact(&entry);
        let mut included = false;
        for ch in entry.chars() {
            if count >= start && remaining > 0 {
                body.push(ch);
                remaining -= 1;
                included = true;
            }
            count += 1;
        }
        if included {
            sources.extend(trust::of_messages([&message]));
        }
        Ok(())
    })?;
    let parts = count.div_ceil(PAGE);
    if args.part > parts {
        return Ok(Outcome::refused(UNAVAILABLE));
    }
    let mut text = format!(
        "Card #{} comments, part {} of {parts}, oldest first. {}",
        args.card,
        args.part,
        untrusted(&body)
    );
    if args.part < parts {
        let _ = write!(
            text,
            "\n\nRead the next part with {}.",
            hint(args.card, args.part + 1)
        );
    }
    let mut outcome = Outcome::done(text, None);
    outcome.taints = sources;
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{FACTORY, forged_with_factory, new_run};
    use crate::tools::{Access, Call, OwnCall, Tool};
    use forge_core::board::{Column, Priority, Who};
    use forge_store::cards::NewCard;
    use forge_store::runs::{self, StartedBy};

    fn card(tx: &mut forge_store::Tx<'_>) -> Result<forge_store::cards::Card, StoreError> {
        forge_store::snapshots::put(tx, "snap", "{}")?;
        cards::create(
            tx,
            &NewCard {
                project: FACTORY,
                column: Column::Backlog,
                column_id: None,
                title: "Work",
                description: "",
                priority: Priority::Normal,
                labels: &[],
                assignee: None,
                due: None,
                blocked_by: &[],
                run: None,
            },
            &Who::You,
        )
    }

    fn workflow(
        tx: &mut forge_store::Tx<'_>,
        card: i64,
    ) -> Result<forge_store::workflow_runs::WorkflowRun, StoreError> {
        forge_store::workflow_runs::insert(
            tx,
            forge_store::workflow_runs::NewWorkflowRun {
                id: "own-workflow",
                number: 1,
                workflow: "feature",
                version: 1,
                config_snapshot: "snap",
                inputs: &json!({}),
                channel: "#1",
                project: FACTORY,
                card: Some(card),
                worktree: None,
                authorization: forge_core::authz::Authorization::YouConfirmed,
                chain: None,
                budget_tokens: 1000,
                routine: None,
            },
        )
    }

    #[test]
    fn registration_is_read_only_current_card_and_arguments_are_strict() {
        assert_eq!(Tool::ReadCardComments.access(), Access::CurrentCard);
        assert!(!Tool::ReadCardComments.side_effect());
        let parsed = Call::parse("read_card_comments", r#"{"card":1}"#).expect("default part");
        assert_eq!(
            parsed,
            Call::Own(OwnCall::CardComments(ReadCardCommentsArgs {
                card: 1,
                part: 1
            }))
        );
        assert_eq!(parsed.tool(), Some(Tool::ReadCardComments));
        for bad in [
            "{}",
            r#"{"card":1,"part":-1}"#,
            r#"{"card":1,"part":1.5}"#,
            r#"{"card":"1"}"#,
            r#"{"card":1,"project":"other"}"#,
        ] {
            assert!(Call::parse("read_card_comments", bad).is_err(), "{bad}");
        }
    }

    #[tokio::test]
    async fn same_workflow_replies_change_neither_pages_nor_trust() {
        let (_dir, _daemon, host) = forged_with_factory().await;
        host.store
            .write(0, |tx| {
                let card = card(tx)?;
                let workflow = workflow(tx, card.number)?;
                let reader = runs::insert(
                    tx,
                    forge_store::runs::NewRun {
                        started_by: StartedBy::Step(&workflow),
                        ..new_run("reader", "developer", "#1")
                    },
                )?;
                messages::insert(
                    tx,
                    messages::NewMessage {
                        id: "visible",
                        channel: "#1",
                        author: "you",
                        author_kind: "you",
                        trust: "you",
                        text: "VISIBLE",
                        run_id: None,
                        reply: None,
                        visibility: forge_core::chat::Visibility::All,
                        approval: None,
                    },
                )?;
                let args = ReadCardCommentsArgs { card: 1, part: 1 };
                let secrets = Redactor::default();
                let before = read(tx.conn(), &reader, &args, &secrets)?;
                assert!(before.ok);
                for id in ["same-first", "same-later"] {
                    runs::insert(
                        tx,
                        forge_store::runs::NewRun {
                            started_by: StartedBy::Step(&workflow),
                            ..new_run(id, "qa", "#1")
                        },
                    )?;
                    let text = format!("SAME-WORKFLOW-PRIVATE{}END-PRIVATE", "界".repeat(70_000));
                    messages::insert(
                        tx,
                        messages::NewMessage {
                            id,
                            channel: "#1",
                            author: "qa",
                            author_kind: "bot",
                            trust: "bot",
                            text: &text,
                            run_id: Some(id),
                            reply: Some(1),
                            visibility: forge_core::chat::Visibility::All,
                            approval: None,
                        },
                    )?;
                    tx.conn()
                        .execute("UPDATE messages SET tainted = 1 WHERE id = ?1", [id])?;
                }
                let after = read(tx.conn(), &reader, &args, &secrets)?;
                assert_eq!(
                    after, before,
                    "no text, length, continuation hint or taint from this workflow"
                );
                let next = read(
                    tx.conn(),
                    &reader,
                    &ReadCardCommentsArgs { card: 1, part: 2 },
                    &secrets,
                )?;
                assert!(
                    !next.ok,
                    "no extra pages reveal the excluded replies' length"
                );
                assert!(next.taints.is_empty());
                // An ordinary run does see the same reports: this must not
                // accidentally exclude every workflow, or every bot's reply.
                let mut ordinary = reader.clone();
                ordinary.workflow_run = None;
                let outside = read(tx.conn(), &ordinary, &args, &secrets)?;
                assert!(outside.ok);
                assert!(outside.text.contains("SAME-WORKFLOW-PRIVATE"));
                assert!(outside.text.contains("Read the next part"));
                assert_eq!(
                    outside.taints,
                    ["qa's message on card #1, written after reading untrusted content"]
                );
                Ok(())
            })
            .await
            .expect("workflow visibility");
    }

    /// A page is made on the store's one thread, so it looks up no run for
    /// each reply: one whose record doesn't read takes no page away.
    #[tokio::test]
    async fn a_page_looks_up_no_run_for_each_reply() {
        let (_dir, _daemon, host) = forged_with_factory().await;
        host.store
            .write(0, |tx| {
                let number = card(tx)?.number;
                let on_it = StartedBy::Card {
                    number,
                    message: None,
                    by: None,
                };
                let started = |id| forge_store::runs::NewRun {
                    started_by: on_it,
                    ..new_run(id, "developer", "#1")
                };
                let reader = runs::insert(tx, started("reader"))?;
                runs::insert(tx, started("earlier"))?;
                messages::insert(
                    tx,
                    messages::NewMessage {
                        id: "reply",
                        channel: "#1",
                        author: "developer",
                        author_kind: "bot",
                        trust: "bot",
                        text: "EARLIER-REPLY",
                        run_id: Some("earlier"),
                        reply: Some(0),
                        visibility: forge_core::chat::Visibility::All,
                        approval: None,
                    },
                )?;
                let unread = "UPDATE runs SET authorization = 'unknown' WHERE id = 'earlier'";
                tx.conn().execute(unread, [])?;
                runs::get(tx.conn(), "earlier").expect_err("it doesn't read");
                let args = ReadCardCommentsArgs { card: 1, part: 1 };
                let page = read(tx.conn(), &reader, &args, &Redactor::default())?;
                assert!(page.ok && page.text.contains("EARLIER-REPLY"));
                Ok(())
            })
            .await
            .expect("a page");
    }

    #[tokio::test]
    async fn missing_or_wrong_project_identity_never_discloses_a_page() {
        let (_dir, _daemon, host) = forged_with_factory().await;
        let (run, _) = host
            .store
            .write(0, |tx| {
                let card = card(tx)?;
                messages::insert(
                    tx,
                    messages::NewMessage {
                        id: "comment",
                        channel: &format!("#{}", card.number),
                        author: "qa",
                        author_kind: "bot",
                        trust: "bot",
                        text: "CARD-ONLY",
                        run_id: None,
                        reply: None,
                        visibility: forge_core::chat::Visibility::All,
                        approval: None,
                    },
                )?;
                runs::insert(
                    tx,
                    forge_store::runs::NewRun {
                        started_by: StartedBy::Card {
                            number: card.number,
                            message: None,
                            by: None,
                        },
                        ..new_run("reader", "developer", "#1")
                    },
                )
            })
            .await
            .expect("isolated working card");
        host.store
            .read(move |conn| {
                let secrets = Redactor::default();
                let args = ReadCardCommentsArgs { card: 1, part: 1 };
                assert!(read(conn, &run, &args, &secrets)?.ok);
                let mut not_working = run.clone();
                not_working.card = None;
                // The channel still says #1; it is not an authority.
                assert_eq!(not_working.channel, "#1");
                let mut wrong_project = run.clone();
                wrong_project.project = "another-project".into();
                for refused in [not_working, wrong_project] {
                    let outcome = read(conn, &refused, &args, &secrets)?;
                    assert!(!outcome.ok);
                    assert_eq!(outcome.text, UNAVAILABLE);
                    assert!(outcome.taints.is_empty());
                }
                for number in [-1, 0, 999] {
                    let mut missing = run.clone();
                    missing.card = Some(number);
                    let args = ReadCardCommentsArgs {
                        card: number,
                        part: 1,
                    };
                    let outcome = read(conn, &missing, &args, &secrets)?;
                    assert!(!outcome.ok);
                    assert_eq!(outcome.text, UNAVAILABLE);
                }
                Ok(())
            })
            .await
            .expect("refusals");
    }
}
