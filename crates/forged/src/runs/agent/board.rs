//! A run's board calls (spec §8.1, §10.1): decided by the bot's rule for
//! the action, checked against the run's board before any ask, and written
//! as the bot on that board: its project's, or the factory's own.

use super::{Agent, Decided, Ready};
use crate::asks;
use crate::requests::{Asked, CommentAsks};
use crate::tools::board::{self as tool, BoardCall, BoardWrite};
use crate::tools::command::Check;
use crate::tools::{Outcome, Write};
use forge_core::Slug;
use forge_core::approval::AskTarget;
use forge_core::board::BoardAction;
use forge_core::chat::mentions;
use forge_core::permissions::{Capability, RuleSet, RuleSource, Verdict};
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
        let decision = rules.decide_board(action);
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
                    BoardCall::Comment(a) => self.comment_asks(&a.text),
                    BoardCall::CreateCard(_) => CommentAsks::default(),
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

impl Agent {
    /// Who a comment would ask (spec §6.2): each bot of the factory it
    /// mentions but this run's own (`@all` isn't one: written by a bot, it
    /// asks nobody), and you.
    fn comment_asks(&self, text: &str) -> CommentAsks {
        let Ok(loaded) = self.host.loaded() else {
            return CommentAsks::default();
        };
        let is_bot = |m: &str| loaded.factory.bots.contains_key(m);
        let new_id = || self.daemon.ids.new_uuid().to_string();
        let mut asks = CommentAsks::default();
        for m in mentions(text) {
            if is_bot(&m) {
                if m != self.run.bot {
                    asks.bots.push(Asked {
                        bot: m,
                        message: new_id(),
                        notice: new_id(),
                    });
                }
            } else if asks.you.is_none() && self.daemon.me.is(&m, is_bot) {
                asks.you = Some(new_id());
            }
        }
        asks
    }
}

/// What a board call asks you: the card's title and its board, or the
/// comment (its start, if it's long) and its card, without secrets, as
/// they would be written; stored so too.
pub(super) fn ask_target(call: &BoardCall, project: Option<&str>, secrets: &Redactor) -> AskTarget {
    match call {
        BoardCall::CreateCard(a) => AskTarget::Card {
            project: project.map(String::from),
            title: secrets.redact(a.title.trim()).into_owned(),
        },
        BoardCall::Comment(a) => AskTarget::Comment {
            card: i64::try_from(a.card).unwrap_or(i64::MAX),
            text: asks::shown_comment(&secrets.redact(a.text.trim())),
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
