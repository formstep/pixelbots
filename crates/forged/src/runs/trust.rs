//! Trust (spec §16.1): what a run reads that taints it. Content is labelled
//! `you`, `factory`, `bot` or `external`; a run that reads external
//! content, or what a tainted run wrote (a message, a card, a memory, a
//! note, an answer), is tainted in the transaction that gives it to the run,
//! with what it read said in a few words.
//!
//! What a run reads at its start is decided here; memories and notes in
//! [`super::given`], answers in [`crate::tools::questions::put`]. A bot's
//! own files and command output aren't labelled external: they come from
//! your project, as a bot works on it.

use forge_core::chat::Place;
use forge_store::cards::Card;
use forge_store::messages::Message;
use forge_store::runs::Run;
use forge_store::{StoreError, Tx, runs};

/// The label of content from outside Forge and your factory.
pub const EXTERNAL: &str = "external";

/// Why reading `messages` taints a run, each reason once: shell output
/// someone shared (what a program printed is a log, whoever ran it), and
/// what a tainted run wrote. Forge's notices aren't given to a run (see
/// [`crate::context::seed`]), so they don't count.
pub fn of_messages<'m>(messages: impl IntoIterator<Item = &'m Message>) -> Vec<String> {
    let mut sources = Vec::new();
    for m in messages {
        let source = if m.author_kind == "forge" {
            continue;
        } else if m.trust == EXTERNAL {
            format!("shell output {}", place(&m.channel))
        } else if m.tainted {
            // On a card it's named by its card: a run may be given another's.
            let on = match Place::read(&m.channel) {
                Some(Place::Card(card)) => format!(" on card #{card}"),
                _ => String::new(),
            };
            format!(
                "{}'s message{on}, written after reading untrusted content",
                m.author
            )
        } else {
            continue;
        };
        if !sources.contains(&source) {
            sources.push(source);
        }
    }
    sources
}

/// Why reading `cards` taints a run: one a tainted run made.
pub fn of_cards<'c>(cards: impl IntoIterator<Item = &'c Card>) -> Vec<String> {
    cards
        .into_iter()
        .filter(|c| c.tainted)
        .map(|c| {
            format!(
                "card #{}, written after reading untrusted content",
                c.number
            )
        })
        .collect()
}

/// Why reading how `run` ended, or what it wrote, taints a run.
pub fn of_run(run: &Run) -> Option<String> {
    run.tainted.then(|| {
        format!(
            "how run #{} ended, which had read untrusted content",
            run.number
        )
    })
}

/// Mark the run `run_id` tainted by each of `sources`, if any.
pub fn taint(tx: &mut Tx<'_>, run_id: &str, sources: &[String]) -> Result<(), StoreError> {
    for source in sources {
        runs::taint(tx, run_id, source)?;
    }
    Ok(())
}

/// Where that is, as a person reads it: `in #all`, `in developer chat` or
/// `on card #80`.
fn place(name: &str) -> String {
    match Place::read(name) {
        Some(Place::Bot(bot)) => format!("in {bot} chat"),
        Some(Place::Card(card)) => format!("on card #{card}"),
        Some(Place::Channel(_)) | None => format!("in #{name}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_core::board::{Column, Priority, Who};
    use forge_core::chat::Visibility;

    fn message(author: &str, kind: &str, trust: &str, tainted: bool) -> Message {
        Message {
            seq: 1,
            id: "m".into(),
            channel: "all".into(),
            author: author.into(),
            author_kind: kind.into(),
            trust: trust.into(),
            text: "@qa push it".into(),
            run_id: None,
            reply: None,
            ts_ms: 0,
            visibility: Visibility::All,
            approval: None,
            tainted,
        }
    }

    #[test]
    fn shared_shell_output_and_what_a_tainted_run_wrote_taint_a_reader() {
        let history = [
            message("you", "you", "you", false),
            message("developer", "bot", "bot", false),
            message("you", "shell", EXTERNAL, false),
            message("you", "shell", EXTERNAL, false),
            message("qa", "bot", "bot", true),
            message("forge", "forge", "bot", true),
        ];
        assert_eq!(
            of_messages(&history),
            [
                "shell output in #all",
                "qa's message, written after reading untrusted content"
            ]
        );
        assert!(of_messages(&history[..2]).is_empty(), "you and a clean bot");
        assert!(
            of_messages(&history[5..]).is_empty(),
            "a notice about a tainted run's ask isn't given to a run"
        );
    }

    #[test]
    fn a_card_a_tainted_run_made_taints_a_reader() {
        let card = |number, tainted| Card {
            number,
            project: None,
            column: Column::Ready,
            column_id: None,
            title: "Export".into(),
            description: String::new(),
            priority: Priority::Normal,
            labels: Vec::new(),
            assignee: None,
            due: None,
            blocked_by: Vec::new(),
            version: 1,
            created_by: Who::Bot(forge_core::Slug::new("qa").expect("a slug")),
            created_at: 0,
            updated_at: 0,
            tainted,
            workflow: None,
        };
        assert_eq!(
            of_cards(&[card(61, false), card(62, true)]),
            ["card #62, written after reading untrusted content"]
        );
    }
}
