//! Forge's own notices in chat, made compact (mockup `Main`: one muted line
//! each). The stored text is the daemon's and says everything, for the CLI
//! and for bots; the TUI shortens what it shows and leaves out what a card
//! on screen already says. A notice it can't read is shown as it is.

use super::app::{App, Author, Entry};

/// A notice, as far as the TUI reads it.
#[derive(Debug, PartialEq, Eq)]
enum Notice<'a> {
    /// Something waits for your answer: the ask's id and what it asks,
    /// e.g. ``developer asks to run `cargo test` ``.
    Asked {
        id: u64,
        what: &'a str,
    },
    /// Your answer to an ask.
    Answered(&'a str),
    Other,
}

/// How the daemon ends the notice of an ask, before the ask's id.
const WAITS: &str = ". It waits for your answer: in the TUI, or `forge approval resolve ";

fn read(text: &str) -> Notice<'_> {
    if let Some((what, rest)) = text.rsplit_once(WAITS) {
        let digits = rest.split(' ').next().unwrap_or_default();
        if let Ok(id) = digits.parse() {
            // The reason is on the card; the line says only what is asked.
            let what = match what.rsplit_once(" (reason: ") {
                Some((before, _)) if what.ends_with(')') => before,
                _ => what,
            };
            return Notice::Asked { id, what };
        }
    }
    // A budget or trust ask ends with its id: `… (approval 7).`
    if let Some((what, rest)) = text.rsplit_once(" (approval ")
        && let Some(Ok(id)) = rest.strip_suffix(").").map(str::parse)
    {
        return Notice::Asked { id, what };
    }
    if text.starts_with("You allowed ") || text.starts_with("You denied ") {
        return Notice::Answered(text.strip_suffix('.').unwrap_or(text));
    }
    Notice::Other
}

impl App {
    /// What the chat shows for the entry at `index` of the open channel if
    /// it is a notice: its text, shortened, or `None` for nothing, when a
    /// card on screen or the answer below says it already.
    pub fn notice(&self, index: usize) -> Option<String> {
        let entries = self.entries();
        let entry = entries.get(index)?;
        if entry.kind != Author::Forge {
            return Some(entry.text.clone());
        }
        match read(&entry.text) {
            Notice::Asked { id, what } => {
                // Its card is on screen, or you just answered on it.
                if self.card().is_some_and(|card| card.id == id) || self.answering.contains(&id) {
                    None
                } else if self.asks.iter().any(|a| a.id == id) {
                    Some(format!("{what} · waits for you · /asks shows it"))
                } else if answered(entry, &entries[index + 1..]) {
                    None
                } else {
                    Some(what.to_string())
                }
            }
            Notice::Answered(text) => {
                let mut chars = text.chars();
                let first = chars.next().map(|c| c.to_ascii_lowercase());
                Some(first.into_iter().chain(chars).collect())
            }
            Notice::Other => Some(entry.text.clone()),
        }
    }
}

/// Whether your answer to the ask of `asked` is among the entries after
/// it: the same run's next notice is the answer, not another ask.
fn answered(asked: &Entry, later: &[Entry]) -> bool {
    later
        .iter()
        .filter(|e| e.kind == Author::Forge && e.run_id == asked.run_id)
        .map(|e| read(&e.text))
        .find(|n| *n != Notice::Other)
        .is_some_and(|n| matches!(n, Notice::Answered(_)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::app::Msg;
    use crate::tui::app::tests::{message, posted};
    use crate::tui::keys::asks::tests::{ask, show};

    const ASKED: &str = "developer asks to run `cargo test` (reason: check my fix). It waits for \
                         your answer: in the TUI, or `forge approval resolve 7 \
                         once|run|mac|team|deny`.";

    fn notice(app: &mut App, seq: i64, text: &str) {
        let mut m = message(seq, "all", "forge", "forge", text);
        m.run_id = Some("run-1".into());
        app.update(posted(seq, &m));
    }

    #[test]
    fn an_ask_on_a_card_isnt_said_twice() {
        let mut app = App::default();
        notice(&mut app, 1, ASKED);
        show(&mut app, vec![ask(7, "all", "cargo test", &["cargo test"])]);
        assert_eq!(app.notice(0), None, "the card says it");
    }

    #[test]
    fn an_ask_you_just_answered_doesnt_come_back_as_waiting() {
        let mut app = App::default();
        notice(&mut app, 1, ASKED);
        show(&mut app, vec![ask(7, "all", "cargo test", &["cargo test"])]);
        app.answering.insert(7);
        assert!(app.card().is_none(), "the card went with the answer");
        assert_eq!(app.notice(0), None, "forged's reply is on its way");
    }

    #[test]
    fn budget_and_trust_asks_on_a_card_arent_said_twice_either() {
        use crate::tui::keys::asks::tests::budget_ask;
        let mut app = App::default();
        let reached = "Run #1 of @developer reached its tool-call budget (2 calls). Continue \
                       with 2 more tool calls, or stop it (approval 5).";
        notice(&mut app, 1, reached);
        show(&mut app, vec![budget_ask(5, "all")]);
        assert_eq!(app.notice(0), None, "the card says it");
        app.later.insert(5);
        assert_eq!(
            app.notice(0).as_deref(),
            Some(
                "Run #1 of @developer reached its tool-call budget (2 calls). Continue with 2 \
                 more tool calls, or stop it · waits for you · /asks shows it"
            )
        );
    }

    #[test]
    fn an_ask_put_off_keeps_a_line_that_says_how_to_get_it_back() {
        let mut app = App::default();
        notice(&mut app, 1, ASKED);
        show(&mut app, vec![ask(7, "all", "cargo test", &["cargo test"])]);
        app.later.insert(7);
        assert_eq!(
            app.notice(0).as_deref(),
            Some("developer asks to run `cargo test` · waits for you · /asks shows it")
        );
    }

    #[test]
    fn an_answered_ask_is_one_line_with_the_answer() {
        let mut app = App::default();
        notice(&mut app, 1, ASKED);
        notice(
            &mut app,
            2,
            "You allowed `cargo test` for the rest of this run.",
        );
        app.update(Msg::Asks(Vec::new()));
        assert_eq!(app.notice(0), None, "the answer below says what was asked");
        assert_eq!(
            app.notice(1).as_deref(),
            Some("you allowed `cargo test` for the rest of this run")
        );
    }

    #[test]
    fn an_ask_that_ended_without_your_answer_still_shows() {
        let mut app = App::default();
        notice(&mut app, 1, ASKED);
        notice(&mut app, 2, "run #1 was cancelled");
        assert_eq!(
            app.notice(0).as_deref(),
            Some("developer asks to run `cargo test`")
        );
    }

    #[test]
    fn a_notice_the_tui_cant_read_is_shown_whole() {
        let mut app = App::default();
        let odd = "It waits for your answer: in the TUI, or `forge approval resolve x`.";
        notice(&mut app, 1, odd);
        notice(&mut app, 2, "developer reached its time limit (1 minute).");
        assert_eq!(app.notice(0).as_deref(), Some(odd));
        assert_eq!(
            app.notice(1).as_deref(),
            Some("developer reached its time limit (1 minute).")
        );
    }
}
