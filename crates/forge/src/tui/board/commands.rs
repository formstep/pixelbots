//! The board's slash commands (spec §6.4): `/new-card`, `/move` and
//! `/assign` do from the chat what the Board screen's `a`, `<`/`>` and `@`
//! do, through the same calls, and the chat says forged's answer as the
//! board's title line does. A card is named from the board the TUI has,
//! with the version it saw there, so a card changed since is refused as it
//! is on the board. They don't open the board; `/workflow`, which does,
//! is with the workflows.

use super::{Awaiting, Board, BoardCall, COLUMNS, Choice};
use crate::tui::app::{App, Effect, Request};
use crate::tui::commands::{Ran, Refusal};
use crate::tui::completion::{Item, Kind};
use forge::cards::at_work;
use forge::text::{all_of, clean, number};
use forge_proto::{Actor, CardColumn, CardInfo};

/// A column as `/move` takes it, as `forge card move` does: `in-progress`.
fn word(column: CardColumn) -> &'static str {
    match column {
        CardColumn::InProgress => "in-progress",
        other => other.as_str(),
    }
}

/// The column `typed` names: as `/move` takes it, or as on the wire.
fn column(typed: &str) -> Option<CardColumn> {
    let typed = typed.to_lowercase();
    COLUMNS
        .iter()
        .copied()
        .find(|c| word(*c) == typed || c.as_str() == typed)
}

/// What `/move` says to a column that isn't one.
fn no_column(typed: &str) -> String {
    let all: Vec<&str> = COLUMNS.iter().map(|c| word(*c)).collect();
    format!(
        "there's no column `{}`; the columns are {}",
        clean(typed),
        all.join(", ")
    )
}

impl App {
    /// `/new-card <title>`: a card in Backlog.
    pub(crate) fn new_card(&mut self, args: &[&str]) -> Ran {
        if args.is_empty() {
            return Err(Refusal::Words);
        }
        let call = BoardCall::Create {
            project: self.board.picked.clone(),
            column: CardColumn::Backlog,
            title: args.join(" "),
        };
        Ok(vec![self.ask_board(call, Awaiting::Chat)?])
    }

    /// `/move <card> <column>`: into Ready, the card starts its bot, as a
    /// move on the board does.
    pub(crate) fn move_card_to(&mut self, args: &[&str]) -> Ran {
        let [card, to] = args else {
            return Err(Refusal::Words);
        };
        let number = number(card).ok_or(Refusal::Words)?;
        let call = column(to).ok_or_else(|| no_column(to)).and_then(|column| {
            let card = self.board.seen(number)?;
            if card.column == column {
                let now = forge::cards::column(column);
                return Err(format!("#{number} is already in {now}"));
            }
            Ok(BoardCall::Move {
                number,
                version: card.version,
                column,
            })
        });
        Ok(vec![self.ask_board(call?, Awaiting::Chat)?])
    }

    /// `/assign <card> <who>`: a bot, `you` or `nobody`. forged says if
    /// there's no such bot.
    pub(crate) fn assign_card(&mut self, args: &[&str]) -> Ran {
        let [card, who] = args else {
            return Err(Refusal::Words);
        };
        let number = number(card).ok_or(Refusal::Words)?;
        let choice = Choice::from(who.trim_start_matches('@'));
        let call = self
            .board
            .seen(number)
            .map(|card| BoardCall::Edit(Board::assign(number, card.version, &choice)));
        Ok(vec![self.ask_board(call?, Awaiting::Chat)?])
    }

    /// A change a slash command asks for: sent, waiting as `awaiting`
    /// says; or why not. One change at a time, as on the board, so no
    /// answer is taken for another's.
    pub(in crate::tui) fn ask_board(
        &mut self,
        call: BoardCall,
        awaiting: Awaiting,
    ) -> Result<Effect, String> {
        if self.board.awaiting.is_some() {
            let waits = "the board waits for forged's answer to a change; try again once it's in";
            return Err(waits.into());
        }
        self.board.awaiting = Some(awaiting);
        Ok(Effect::Request(Request::Board(call)))
    }
}

/// What a move into Ready does, for a list of columns and a form's last
/// line.
pub const STARTS: &str = "starts its bot or workflow";

/// The board's cards that `keep` keeps, in its order: `12`, shown `#12`.
pub(super) fn cards(app: &App, keep: impl Fn(&CardInfo) -> bool) -> Vec<Item> {
    app.board
        .info
        .iter()
        .flat_map(|b| &b.cards)
        .filter(|c| keep(c))
        .map(|c| Item {
            from: 0,
            insert: format!("{} ", c.number),
            label: format!("#{}", c.number),
            about: clean(&c.title),
            kind: Kind::Word,
        })
        .collect()
}

/// What `/move` takes: a card, then a column it isn't in.
pub fn move_words(app: &App, before: &[&str]) -> Vec<Item> {
    match before {
        [] => cards(app, |_| true),
        [card] => {
            let now = number(card)
                .and_then(|n| app.board.card(n))
                .map(|c| c.column);
            COLUMNS
                .iter()
                .filter(|c| Some(**c) != now)
                .map(|c| Item {
                    from: 0,
                    insert: word(*c).to_string(),
                    label: word(*c).to_string(),
                    about: match c {
                        CardColumn::Ready => STARTS.into(),
                        _ => String::new(),
                    },
                    kind: Kind::Word,
                })
                .collect()
        }
        _ => Vec::new(),
    }
}

/// What `/assign` takes: a card, then one of the factory's bots, you or
/// nobody.
pub fn assign_words(app: &App, before: &[&str]) -> Vec<Item> {
    match before {
        [] => cards(app, |_| true),
        [_] => {
            let item = |name: &str, about: String, kind| Item {
                from: 0,
                insert: name.to_string(),
                label: name.to_string(),
                about,
                kind,
            };
            let bots = app
                .bots
                .iter()
                .map(|b| item(&b.id, clean(&b.description), Kind::Bot));
            let others = [
                (Choice::You, "yourself; starts nothing"),
                (Choice::Nobody, "nobody's card"),
            ]
            .map(|(choice, about)| item(choice.name(), about.into(), Kind::Word));
            bots.chain(others).collect()
        }
        _ => Vec::new(),
    }
}

/// Who has the card, by the word that picks them.
pub(super) fn held_by(card: &CardInfo) -> &str {
    let assignee = card.assignee.as_ref();
    assignee.map_or(Choice::Nobody.name(), Actor::name)
}

/// What the last line of a form says when `who` has the card `number`
/// already, so that giving it to them changes nothing.
pub fn has_it(app: &App, number: &str, who: &str) -> Option<String> {
    let card = app.board.card(number.parse().ok()?)?;
    keeps(number, held_by(card), who)
}

/// The same for a card that `had` had.
pub(super) fn keeps(number: &str, had: &str, who: &str) -> Option<String> {
    let has = if who == Choice::You.name() {
        "have"
    } else {
        "has"
    };
    (had == who).then(|| format!("assign #{number} · {who} {has} it"))
}

/// What giving the card `number` to `who` does, for a form's last line:
/// `assign #63 to lead`, and whether that starts work now or later (spec
/// §10.1: in Ready another bot starts it, unless what it started goes on).
pub fn assigning(app: &App, number: &str, who: &str) -> String {
    let card = number.parse().ok().and_then(|n| app.board.card(n));
    let to_bot = app.bots.iter().any(|bot| bot.id == who);
    let starts = card.filter(|c| to_bot && c.column == CardColumn::Ready && !at_work(c));
    let also = match starts.map(|c| c.waits_for.as_slice()) {
        None => String::new(),
        Some([]) => format!(" · {STARTS}"),
        Some(waits) => format!(" · starts {}", starts_when(waits)),
    };
    format!("assign #{number} to {who}{also}")
}

/// When a card that `waits` for these starts: `when #61 is done`.
pub(super) fn starts_when(waits: &[u64]) -> String {
    let cards: Vec<String> = waits.iter().map(|n| format!("#{n}")).collect();
    let are = if waits.len() == 1 { "is" } else { "are" };
    format!("when {} {are} done", all_of(&cards))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::app::{Msg, Screen};
    use crate::tui::board::BoardMsg;
    use crate::tui::board::tests::{board, card, running};
    use crate::tui::keys::KeyMode;
    use crate::tui::keys::tests::{press, type_text, with_bots};
    use crate::tui::view::tests::{flat, screen};
    use forge_proto::{CardWorkflowRun, RunStatus, Set, WorkflowStatus};
    use ratatui::crossterm::event::KeyCode;

    /// In the chat, with the canvas's board loaded.
    fn in_chat() -> App {
        let mut app = with_bots();
        app.update(Msg::Board(BoardMsg::Loaded(board())));
        app
    }

    /// Type `typed` in the composer and press ⏎.
    fn enter(app: &mut App, typed: &str) -> Vec<Effect> {
        app.composer = typed.into();
        press(app, KeyCode::Enter)
    }

    fn sent(effects: &[Effect]) -> Option<&BoardCall> {
        match effects {
            [Effect::Request(Request::Board(call))] => Some(call),
            _ => None,
        }
    }

    fn last_note(app: &App) -> String {
        app.entries()
            .last()
            .map(|e| e.text.clone())
            .unwrap_or_default()
    }

    fn labels(app: &App) -> Vec<String> {
        app.completion()
            .map(|l| l.items.into_iter().map(|i| i.label).collect())
            .unwrap_or_default()
    }

    #[test]
    fn new_card_goes_on_the_board_you_stepped_to() {
        let mut app = in_chat();
        app.board.picked = Some("web".into());
        let made = enter(&mut app, "/new-card Fix the header");
        assert_eq!(
            sent(&made),
            Some(&BoardCall::Create {
                project: Some("web".into()),
                column: CardColumn::Backlog,
                title: "Fix the header".into()
            })
        );
    }

    #[test]
    fn new_card_makes_one_in_backlog_and_the_chat_says_what_came_of_it() {
        let mut app = in_chat();
        let made = enter(&mut app, "/new-card Rotate the  API keys");
        assert_eq!(
            sent(&made),
            Some(&BoardCall::Create {
                project: None,
                column: CardColumn::Backlog,
                title: "Rotate the API keys".into()
            })
        );
        assert_eq!(app.screen, Screen::Chat, "the board doesn't open");
        assert!(
            enter(&mut app, "/new-card Another").is_empty(),
            "one change at a time"
        );
        assert!(last_note(&app).starts_with("the board waits"));
        let answer = card(66, CardColumn::Backlog, "Rotate the API keys");
        app.update(Msg::Board(BoardMsg::Changed(Ok(Box::new(answer)))));
        assert_eq!(last_note(&app), "#66 · backlog");
        assert_eq!(app.board.awaiting, None);

        assert!(crate::tui::commands::run(&mut app, "new-card").is_empty());
        assert_eq!(app.key_mode(), KeyMode::Form, "it asks for the title");
    }

    #[test]
    fn move_names_the_version_seen_and_ready_says_the_run_it_started() {
        let mut app = in_chat();
        let moved = enter(&mut app, "/move #64 ready");
        assert_eq!(
            sent(&moved),
            Some(&BoardCall::Move {
                number: 64,
                version: 1,
                column: CardColumn::Ready
            })
        );
        let started = running(
            card(64, CardColumn::InProgress, "Keys"),
            153,
            RunStatus::Queued,
        );
        app.update(Msg::Board(BoardMsg::Changed(Ok(Box::new(started)))));
        assert_eq!(last_note(&app), "#64 · in progress · ● run #153 queued");

        let moved = enter(&mut app, "/move 65 In_Progress");
        assert!(
            matches!(
                sent(&moved),
                Some(BoardCall::Move {
                    column: CardColumn::InProgress,
                    ..
                })
            ),
            "{moved:?}"
        );
        // forged refused: its words, in the chat as on the board.
        let why = "card #65 changed since you saw it; look again";
        app.update(Msg::Board(BoardMsg::Changed(Err(why.into()))));
        assert_eq!(last_note(&app), why);
        assert!(app.board.notice.as_ref().is_some_and(|n| n.refused));
    }

    /// A bot's text that reads as one of these is only text: only your own
    /// typing reaches a command.
    #[test]
    fn a_bots_text_that_reads_as_a_command_changes_nothing() {
        use crate::tui::app::tests::{message, posted};
        let mut app = in_chat();
        for (seq, text) in [
            (1, "/move 64 done"),
            (2, "/assign 64 you"),
            (3, "/new-card x"),
        ] {
            let said = message(seq, "all", "developer", "bot", text);
            assert_eq!(app.update(posted(seq, &said)), [], "{text}");
            assert_eq!(last_note(&app), text, "shown as it was said");
        }
        assert_eq!(app.board.awaiting, None, "nothing was sent");
    }

    #[test]
    fn move_refuses_a_card_or_a_column_that_isnt_one_and_sends_nothing() {
        let mut app = in_chat();
        assert!(enter(&mut app, "/move 99 ready").is_empty());
        assert_eq!(last_note(&app), "there's no card #99 on the board");
        assert!(enter(&mut app, "/move 64 doing").is_empty());
        assert_eq!(
            last_note(&app),
            "there's no column `doing`; the columns are backlog, ready, in-progress, review, done"
        );
        assert_eq!(app.board.awaiting, None, "nothing waits");
        for typed in ["/move 64", "/move x ready", "/move 64 ready now"] {
            assert!(enter(&mut app, typed).is_empty(), "{typed}");
            assert_eq!(app.key_mode(), KeyMode::Form, "{typed}");
            press(&mut app, KeyCode::Esc);
        }
    }

    #[test]
    fn assign_gives_a_card_to_a_bot_you_or_nobody_and_forged_judges_the_bot() {
        let mut app = in_chat();
        let cases = [
            (
                "/assign 61 @developer",
                Set::To(Actor::Bot("developer".into())),
            ),
            ("/assign #61 you", Set::To(Actor::You)),
            ("/assign 61 nobody", Set::Clear),
        ];
        for (typed, to) in cases {
            let Some(BoardCall::Edit(edit)) = sent(&enter(&mut app, typed)).cloned() else {
                panic!("{typed}: no edit");
            };
            assert_eq!(
                (edit.number, edit.version, edit.assignee, edit.title),
                (61, 1, Some(to), None),
                "{typed}"
            );
            let answer = card(61, CardColumn::InProgress, "Export");
            app.update(Msg::Board(BoardMsg::Changed(Ok(Box::new(answer)))));
        }
        assert!(sent(&enter(&mut app, "/assign 61 ghost")).is_some());
        app.update(Msg::Board(BoardMsg::Changed(Err(
            "there's no bot `ghost`".into()
        ))));
        assert_eq!(last_note(&app), "there's no bot `ghost`");
        assert!(enter(&mut app, "/assign 99 you").is_empty());
        assert_eq!(last_note(&app), "there's no card #99 on the board");
        assert!(enter(&mut app, "/assign 61").is_empty());
        assert_eq!(app.key_mode(), KeyMode::Form, "it asks who");
    }

    /// The `⏎` that starts work says so, and one that doesn't, doesn't.
    #[test]
    fn assigning_says_when_it_starts_work() {
        let mut app = in_chat();
        let mut board = board();
        let ready = |number| card(number, CardColumn::Ready, "Ready");
        let mut two = ready(72);
        two.waits_for = vec![61, 63];
        let mut flow = ready(74);
        flow.workflow_run = Some(CardWorkflowRun {
            number: 3,
            workflow: "feature".into(),
            status: WorkflowStatus::WaitingGate,
            you_paused: false,
        });
        board.cards.extend([
            ready(71),
            two,
            running(ready(73), 160, RunStatus::Waiting),
            flow,
            running(ready(75), 161, RunStatus::Failed),
        ]);
        app.update(Msg::Board(BoardMsg::Loaded(board)));
        for (number, who, says) in [
            (
                "71",
                "lead",
                "assign #71 to lead · starts its bot or workflow",
            ),
            (
                "75",
                "lead",
                "assign #75 to lead · starts its bot or workflow",
            ),
            ("63", "lead", "assign #63 to lead · starts when #61 is done"),
            (
                "72",
                "lead",
                "assign #72 to lead · starts when #61 and #63 are done",
            ),
            // Its run or its workflow still goes.
            ("73", "lead", "assign #73 to lead"),
            ("74", "lead", "assign #74 to lead"),
            // Neither of these is a bot, and backlog starts nothing.
            ("71", "you", "assign #71 to you"),
            ("71", "nobody", "assign #71 to nobody"),
            ("64", "lead", "assign #64 to lead"),
        ] {
            assert_eq!(assigning(&app, number, who), says);
            assert_eq!(has_it(&app, number, who), None, "{says}");
        }
        for (number, who, says) in [
            ("63", "developer", "assign #63 · developer has it"),
            ("64", "you", "assign #64 · you have it"),
            ("65", "nobody", "assign #65 · nobody has it"),
        ] {
            assert_eq!(has_it(&app, number, who).as_deref(), Some(says));
        }
    }

    #[test]
    fn move_to_the_column_a_card_is_in_sends_nothing() {
        let mut app = in_chat();
        assert!(enter(&mut app, "/move 64 backlog").is_empty());
        assert_eq!(last_note(&app), "#64 is already in backlog");
        assert_eq!(app.board.awaiting, None, "nothing waits");
    }

    #[test]
    fn workflow_waits_its_turn_behind_a_chat_change_whose_answer_is_still_said() {
        let mut app = in_chat();
        assert!(sent(&enter(&mut app, "/move 64 ready")).is_some());
        assert!(
            enter(&mut app, "/workflow 61 feature").is_empty(),
            "one change at a time"
        );
        assert!(last_note(&app).starts_with("the board waits"));
        assert_eq!(
            (app.screen, app.board.awaiting),
            (Screen::Chat, Some(Awaiting::Chat)),
            "the board doesn't open, and the move's answer is still the chat's"
        );
        let started = running(
            card(64, CardColumn::InProgress, "Keys"),
            153,
            RunStatus::Queued,
        );
        app.update(Msg::Board(BoardMsg::Changed(Ok(Box::new(started)))));
        assert_eq!(last_note(&app), "#64 · in progress · ● run #153 queued");
        assert!(
            enter(&mut app, "/workflow 61 feature")
                .iter()
                .any(|e| matches!(e, Effect::Request(Request::Board(BoardCall::Edit(_))))),
            "once it's in, it goes"
        );
        assert_eq!(app.board.awaiting, Some(Awaiting::Move));
    }

    #[test]
    fn an_answer_to_the_boards_own_keys_isnt_said_in_the_chat() {
        let mut app = in_chat();
        app.board.awaiting = Some(Awaiting::Move);
        let before = app.entries().len();
        let answer = card(64, CardColumn::Ready, "Keys");
        app.update(Msg::Board(BoardMsg::Changed(Ok(Box::new(answer)))));
        assert_eq!(app.entries().len(), before);
        assert!(app.board.notice.is_some(), "the board says it");
    }

    #[test]
    fn their_arguments_complete_from_the_board_and_the_team() {
        let mut app = in_chat();
        type_text(&mut app, "/move ");
        assert_eq!(labels(&app), ["#64", "#65", "#63", "#61", "#58"]);
        type_text(&mut app, "64 ");
        assert_eq!(
            labels(&app),
            ["ready", "in-progress", "review", "done"],
            "not the column it's in"
        );
        type_text(&mut app, "in");
        press(&mut app, KeyCode::Tab);
        assert_eq!(app.composer.text(), "/move 64 in-progress");

        app.composer = "/assign #6".into();
        assert_eq!(labels(&app), ["#64", "#65", "#63", "#61"]);
        app.composer = "/assign 64 ".into();
        assert_eq!(labels(&app), ["lead", "developer", "you", "nobody"]);
        app.composer = "/assign 64 @d".into();
        assert_eq!(labels(&app), ["developer"]);
        app.composer = "/assign 64 you ".into();
        assert!(
            labels(&app).iter().all(|l| l.starts_with('/')),
            "nothing more"
        );
        app.composer = "/new-card ".into();
        assert!(
            labels(&app).iter().all(|l| l.starts_with('/')),
            "a title is yours"
        );
    }

    #[test]
    fn what_they_add_fits_at_80x24_and_wide() {
        for (width, height) in [(80, 24), (164, 40)] {
            let mut app = in_chat();
            type_text(&mut app, "/");
            let text = screen(&app, width, height);
            for want in ["/new-card title", "/move card column", "/assign card who"] {
                assert!(
                    text.contains(want),
                    "no {want:?} at {width}x{height}:\n{text}"
                );
            }
            assert!(text.contains("add one to Backlog"), "whole: {text}");
            if width > 80 {
                // At 80 the sidebar leaves the words a few columns, cut as
                // every command's are; wide, they're whole.
                for want in [
                    "move a card; Ready starts its bot",
                    "give it to a bot, you or nobody",
                ] {
                    assert!(text.contains(want), "no {want:?}:\n{text}");
                }
            }

            app.composer = "/move 64 ".into();
            let text = screen(&app, width, height);
            let ready = text
                .lines()
                .find(|l| l.contains("starts its bot or workflow"));
            assert!(ready.is_some_and(|l| l.contains("ready")), "{text}");

            enter(&mut app, "/move 64 ready");
            let started = running(
                card(64, CardColumn::InProgress, "Keys"),
                153,
                RunStatus::Queued,
            );
            app.update(Msg::Board(BoardMsg::Changed(Ok(Box::new(started)))));
            let text = screen(&app, width, height);
            assert!(
                flat(&text).contains("#64 · in progress · ● run #153 queued"),
                "{width}x{height}:\n{text}"
            );
        }
    }
}
