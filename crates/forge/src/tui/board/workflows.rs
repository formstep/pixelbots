//! A card's workflow on the board (spec §9.3, §10.1): `space` pauses the
//! workflow run a card started and lets one you paused go on; `/workflow`
//! names the workflow a card starts in Ready. Nothing here starts work: a
//! card starts its workflow when it comes into Ready, and a workflow run a
//! step paused, which asks you, goes on only when you say so in words.

use super::{Awaiting, Board, BoardCall, form};
use crate::tui::app::{App, Effect, Request};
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
    pub(crate) fn name_workflow(&mut self, args: &[&str]) -> Option<Vec<Effect>> {
        let [card, workflow] = args else {
            return None;
        };
        let number: u64 = card.trim_start_matches('#').parse().ok()?;
        let Some(version) = self.board.card(number).map(|c| c.version) else {
            self.note(&format!("there's no card #{number} on the board"));
            return Some(Vec::new());
        };
        let to = match *workflow {
            "none" => Set::Clear,
            name => Set::To(name.to_string()),
        };
        let edit = CardEditParams {
            workflow: Some(to),
            ..form::unchanged(number, version)
        };
        let mut effects = self.open_card(number);
        self.board.awaiting = Some(Awaiting::Move);
        effects.push(Effect::Request(Request::Board(BoardCall::Edit(edit))));
        Some(effects)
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
