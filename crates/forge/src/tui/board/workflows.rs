//! A card's workflow on the board (spec §9.3, §10.1): `space` pauses the
//! workflow run a card started and lets one you paused go on; `/workflow`
//! names the workflow a card starts in Ready. Nothing here starts work: a
//! card starts its workflow when it comes into Ready, and a workflow run a
//! step paused, which asks you, goes on only when you say so in words.

use super::{Awaiting, Board, BoardCall, boxes};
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
            Ok((run, WorkflowStatus::Paused)) => super::Notice {
                text: format!("workflow run #{run} paused: it starts no step more"),
                refused: false,
            },
            Ok((run, WorkflowStatus::Running)) => super::Notice {
                text: format!("workflow run #{run} goes on: its steps get their attempts again"),
                refused: false,
            },
            Ok((run, status)) => super::Notice {
                text: format!("workflow run #{run} {status}"),
                refused: false,
            },
            Err(why) => super::Notice {
                text: clean(&why),
                refused: true,
            },
        });
    }
}

impl App {
    /// `space` on a card: pause its workflow run, or let one you paused go
    /// on; anything else is said on the board.
    pub(crate) fn hold_card(&mut self) -> Vec<Effect> {
        match self.board.hold() {
            Ok(call) => {
                self.board.awaiting = Some(Awaiting::Move);
                vec![Effect::Request(Request::Board(call))]
            }
            Err(why) => {
                self.board.notice = Some(super::Notice {
                    text: why,
                    refused: true,
                });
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
        let number = super::commands::number(card).ok_or(Refusal::Words)?;
        let to = match *workflow {
            "none" => Set::Clear,
            name => Set::To(name.to_string()),
        };
        let call = self.board.seen(number).map(|card| {
            BoardCall::Edit(CardEditParams {
                workflow: Some(to),
                ..boxes::unchanged(number, card.version)
            })
        });
        // Said on the board it opens, as its keys' answers are.
        let send = self.ask_board(call?, Awaiting::Move)?;
        let mut effects = self.open_card(number);
        effects.push(send);
        Ok(effects)
    }
}

/// What `/workflow` takes: a card not yet done, then a workflow for cards,
/// or `none`.
pub fn words(app: &App, before: &[&str]) -> Vec<Item> {
    match before {
        [] => super::commands::cards(app, |c| c.column != CardColumn::Done),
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
