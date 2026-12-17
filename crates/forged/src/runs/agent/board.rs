//! A run's board calls (spec §8.1, §10.1): decided by the bot's rule for
//! the action, checked against the run's board before any ask, and written
//! as the bot on that board: its project's, or the factory's own.

use super::{Agent, Decided, Ready};
use crate::asks;
use crate::tools::board::{self as tool, BoardCall, BoardWrite};
use crate::tools::command::Check;
use crate::tools::{Outcome, Write};
use forge_core::Slug;
use forge_core::approval::AskTarget;
use forge_core::board::BoardAction;
use forge_core::chat::Asked;
use forge_core::permissions::{Action, Capability, RuleSet, RuleSource, Verdict};
use forge_core::redact::Redactor;
use forge_store::StoreError;

impl Agent {
    /// Decide a board call: a `never` refuses it first; then what it would
    /// write is checked against the run's board, and a call that can't be
    /// written is refused before any ask (the inner error, for the model);
    /// then the rule allows it or asks.
    pub(super) async fn decide_board(
        &self,
        call: &BoardCall,
        rules: &RuleSet,
    ) -> Result<Result<Decided, String>, StoreError> {
        let action = call.action();
        let decision = rules.decide(Action::Board(action));
        let check = match decision.verdict {
            Verdict::Deny => Check::Deny(format!(
                "This bot may never {} (set in {}).",
                doing(action),
                decision.source.map_or("its rules", RuleSource::place)
            )),
            verdict => {
                let (checking, board) = (call.clone(), self.run.project.clone());
                let secrets = self.secrets().await;
                let checked = self
                    .host
                    .store
                    .read(move |c| tool::check(c, &checking, board.as_deref(), &secrets))
                    .await?;
                if let Err(why) = checked {
                    return Ok(Err(why));
                }
                if verdict == Verdict::Allow {
                    Check::Allow
                } else {
                    Check::Ask(vec![call.target()])
                }
            }
        };
        Ok(Ok(Decided {
            check,
            capability: Capability::Board(action),
            target: call.target(),
            rule: None,
            source: decision.source,
            ready: Ready::Board(call.clone()),
        }))
    }

    /// An allowed board call, to write with its result: as the run's bot,
    /// on the run's board.
    pub(super) fn board_write(&self, call: BoardCall) -> Outcome {
        match Slug::new(&self.run.bot) {
            Ok(by) => {
                let asks = match &call {
                    BoardCall::Comment(a) => self.asks(&a.text),
                    BoardCall::CreateCard(_) => Asked::default(),
                };
                Outcome::writing(Write::Board(Box::new(BoardWrite {
                    call,
                    by,
                    run_id: self.run.id.clone(),
                    board: self.run.project.clone(),
                    asks,
                })))
            }
            // Never as anyone else: a run whose bot isn't a bot id writes nothing.
            Err(e) => Outcome::refused(format!("This run's bot can't write on the board: {e}.")),
        }
    }
}

/// What a board call asks you: the card and its board, or the comment and
/// its card, without secrets, as they would be written (of a long text, its
/// start); stored so too.
pub(super) fn ask_target(call: &BoardCall, project: Option<&str>, secrets: &Redactor) -> AskTarget {
    let prose = |text: &str| asks::shown(&secrets.redact(text.trim()), asks::MAX_PROSE);
    match call {
        BoardCall::CreateCard(a) => AskTarget::Card {
            project: project.map(String::from),
            title: secrets.redact(a.title.trim()).into_owned(),
            description: prose(&a.description),
            labels: a
                .labels
                .iter()
                .map(|l| secrets.redact(l.trim()).into_owned())
                .collect(),
            priority: a.priority,
        },
        BoardCall::Comment(a) => AskTarget::Comment {
            card: i64::try_from(a.card).unwrap_or(i64::MAX),
            text: prose(&a.text),
        },
    }
}

/// An action as a refusal says it: `create cards`.
fn doing(action: BoardAction) -> &'static str {
    match action {
        BoardAction::CreateCard => "create cards",
        BoardAction::Comment => "comment on cards",
    }
}
