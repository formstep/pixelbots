//! A card's workflow on the board (spec §9.3, §10.1): `space` pauses the
//! workflow run a card started and lets one you paused go on; `/workflow`
//! names the workflow a card starts in Ready. It takes the card from the
//! board the TUI has, with the version it saw there, so a card changed
//! since is refused. Nothing here starts work: a card starts its workflow
//! when it comes into Ready, and a workflow run a step paused, which asks
//! you, goes on only when you say so in words.

use super::{Awaiting, Board, BoardCall, Notice};
use crate::tui::app::{App, Effect, Request};
use crate::tui::commands::{Ran, Refusal};
use crate::tui::completion::{Item, Kind};
use forge::text::clean;
use forge_proto::{CardColumn, CardEditParams, Set, WorkflowStatus};

/// What `space` does to a card's workflow run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hold {
    /// It starts no step more; the step under way goes on to its end.
    Pause,
    /// One you paused goes on, its steps given their attempts again.
    Resume,
}

impl Hold {
    /// As the key's hint says it.
    pub fn hint(self) -> &'static str {
        match self {
            Self::Pause => "pause",
            Self::Resume => "go on",
        }
    }
}

impl Board {
    /// What `space` does to the selected card: pause its workflow run, or
    /// let one you paused go on; else why it does nothing.
    pub fn hold(&self) -> Result<BoardCall, String> {
        let card = self.current().ok_or("there's no card here")?;
        if let Some(w) = &card.workflow_run {
            let run = w.number;
            match w.status {
                WorkflowStatus::Running => {
                    return Ok(BoardCall::Hold {
                        run,
                        hold: Hold::Pause,
                    });
                }
                WorkflowStatus::Paused if w.you_paused => {
                    return Ok(BoardCall::Hold {
                        run,
                        hold: Hold::Resume,
                    });
                }
                WorkflowStatus::WaitingGate => {
                    return Err(format!(
                        "workflow run #{run} waits for your OK at a gate: answer it in Waiting"
                    ));
                }
                WorkflowStatus::Paused => {
                    return Err(format!(
                        "workflow run #{run} asks you: `!forge workflow show {run}` says why, \
                         `!forge workflow resume {run}` gives its steps their attempts again"
                    ));
                }
                WorkflowStatus::Completed | WorkflowStatus::Failed | WorkflowStatus::Cancelled => {}
            }
        }
        Err(match self.live_run() {
            Some(n) => format!("only a workflow run pauses; ^c stops run #{n}"),
            None => format!("nothing goes on #{} to pause", card.number),
        })
    }

    /// What `space` would do on the selected card, for its hint.
    pub fn hold_hint(&self) -> Option<Hold> {
        match self.hold() {
            Ok(BoardCall::Hold { hold, .. }) => Some(hold),
            _ => None,
        }
    }

    /// forged's answer to `space`: what became of the workflow run, or why
    /// not. The events that follow load the card as it is now.
    pub fn held(&mut self, reply: Result<(u64, WorkflowStatus), String>) {
        self.awaiting = None;
        self.notice = Some(match reply {
            Ok((run, WorkflowStatus::Paused)) => Notice::news(format!(
                "workflow run #{run} paused: it starts no step more"
            )),
            Ok((run, WorkflowStatus::Running)) => Notice::news(format!(
                "workflow run #{run} goes on: its steps get their attempts again"
            )),
            Ok((run, status)) => Notice::news(format!("workflow run #{run} {status}")),
            Err(why) => Notice::refusal(clean(&why)),
        });
    }
}

impl App {
    /// `space` on a card: pause its workflow run, or let one you paused go
    /// on; anything else is said on the board.
    pub(crate) fn hold_card(&mut self) -> Vec<Effect> {
        match self.board.hold() {
            Ok(call) => {
                self.board.awaiting = Some(Awaiting::Change);
                vec![Effect::Request(Request::Board(call))]
            }
            Err(why) => {
                self.board.notice = Some(Notice::refusal(why));
                Vec::new()
            }
        }
    }

    /// `/workflow <card> <workflow>`: name the workflow the card starts in
    /// Ready, or `none` for the factory's. It starts nothing now. The card
    /// opens on the board, where forged's answer shows.
    pub(crate) fn name_workflow(&mut self, args: &[&str]) -> Ran {
        let [card, workflow] = args else {
            return Err(Refusal::Words);
        };
        let number = forge::text::number(card).ok_or(Refusal::Words)?;
        let to = match *workflow {
            "none" => Set::Clear,
            name => Set::To(name.to_string()),
        };
        let call = self.board.seen(number).map(|card| {
            BoardCall::Edit(CardEditParams {
                factory: None,
                number,
                version: card.version,
                title: None,
                description: None,
                priority: None,
                labels: None,
                assignee: None,
                due: None,
                blocked_by: None,
                workflow: Some(to),
            })
        })?;
        if self.board.awaiting.is_some() {
            let waits = "the board waits for forged's answer to a change; try again once it's in";
            return Err(Refusal::Why(waits.into()));
        }
        self.board.awaiting = Some(Awaiting::Change);
        let mut effects = self.open_card(number);
        effects.push(Effect::Request(Request::Board(call)));
        Ok(effects)
    }
}

/// What `/workflow` takes: a card not yet done, then a workflow for cards,
/// or `none`.
pub fn words(app: &App, before: &[&str]) -> Vec<Item> {
    match before {
        [] => app
            .board
            .info
            .iter()
            .flat_map(|b| &b.cards)
            .filter(|c| c.column != CardColumn::Done)
            .map(|c| Item {
                from: 0,
                insert: format!("{} ", c.number),
                label: format!("#{}", c.number),
                about: clean(&c.title),
                kind: Kind::Word,
            })
            .collect(),
        [_] => app
            .board
            .workflows
            .iter()
            .filter(|w| w.input == "card")
            .map(|w| Item {
                from: 0,
                insert: w.id.clone(),
                label: w.id.clone(),
                about: format!("its steps: {}", clean(&w.steps.join(", "))),
                kind: Kind::Word,
            })
            .chain(std::iter::once(Item {
                from: 0,
                insert: "none".into(),
                label: "none".into(),
                about: "the factory's workflow for cards".into(),
                kind: Kind::Word,
            }))
            .collect(),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::app::Msg;
    use crate::tui::board::BoardMsg;
    use crate::tui::board::tests::{board, workflows};
    use crate::tui::keys::tests::{press, type_text, with_bots};
    use ratatui::crossterm::event::KeyCode;

    #[test]
    fn what_slash_workflow_takes_completes_from_the_board() {
        let mut app = with_bots();
        app.update(Msg::Board(BoardMsg::Loaded(board())));
        app.update(Msg::Board(BoardMsg::Workflows(workflows())));
        let labels = |app: &App| -> Vec<String> {
            let list = app.completion().expect("a list");
            list.items.into_iter().map(|item| item.label).collect()
        };
        type_text(&mut app, "/workflow ");
        assert_eq!(labels(&app), ["#64", "#65", "#63", "#61"], "#58 is done");
        type_text(&mut app, "#61 ");
        assert_eq!(labels(&app), ["feature", "none"], "those for cards");
        type_text(&mut app, "f");
        press(&mut app, KeyCode::Tab);
        assert_eq!(app.composer.text(), "/workflow #61 feature");
    }
}
