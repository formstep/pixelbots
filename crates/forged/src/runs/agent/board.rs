//! A run's board calls (spec §8.1, §10.1): decided by the bot's rule for
//! the action, checked against the run's board before any ask, and written
//! as the bot on that board: its project's, or the factory's own. A card in
//! Ready is made only for your own request, and asks what it starts
//! (ADR 15).

use super::gate::{Gate, Settle};
use super::{Agent, Decided, Ready};
use crate::board::Starter;
use crate::permits;
use crate::redaction;
use crate::tools::OwnCall;
use crate::tools::board::{self as tool, BoardCall, BoardWrite};
use crate::tools::briefs::ProposeBriefArgs;
use crate::tools::command::Check;
use crate::tools::{Outcome, Write};
use forge_core::Slug;
use forge_core::approval::brief_file;
use forge_core::approval::{AskTarget, ReadyAsk};
use forge_core::board::BoardAction;
use forge_core::chat::Asked;
use forge_core::permissions::DecidedBy;
use forge_core::permissions::{Action, Capability, RuleSet, RuleSource, Verdict};
use forge_core::redact::Redactor;
use forge_store::StoreError;
use forge_store::permission_decisions;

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
        let mut starts = None;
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
                if let BoardCall::ReadyCard(a) = call {
                    match self.starts(&a.assignee).await? {
                        Ok(text) => starts = Some(text),
                        Err(why) => return Ok(Err(why)),
                    }
                }
                if verdict == Verdict::Allow {
                    Check::Allow
                } else {
                    Check::Ask(vec![call.target()])
                }
            }
        };
        Ok(Ok(Decided {
            stops: None,
            check,
            capability: Capability::Board(action),
            target: call.target(),
            rule: None,
            source: decision.source,
            ready: Ready::Board(call.clone(), starts),
        }))
    }

    /// Decide a brief's proposal by its own rule (ADR 19), journaled as a
    /// board call's: no rule, or a `never`, refuses it; `ask` and `always`
    /// let the bot propose it, as the proposal waits for you anyway.
    pub(super) async fn decide_brief(
        &self,
        key: &str,
        args: ProposeBriefArgs,
    ) -> Result<Gate, StoreError> {
        let rules = permits::for_run(&self.host, &self.loaded.factory, &self.run).await?;
        let action = BoardAction::ProposeBrief;
        let by_rule = rules.decide(Action::Board(action));
        let secrets = self.secrets().await;
        let decision = permission_decisions::Decision {
            run_id: self.run.id.clone(),
            call_key: key.to_string(),
            capability: Capability::Board(action),
            target: secrets.redact(&brief_file(args.name.trim())).into_owned(),
            outcome: by_rule.verdict,
            matched_rule: None,
            source: by_rule.source.map(DecidedBy::Rule),
            approval_id: None,
        };
        if by_rule.verdict != Verdict::Deny {
            return Ok(Gate::now(Settle::Own(OwnCall::Brief(args), Some(decision))));
        }
        let why = by_rule.source.map_or_else(
            || "no rule lets this bot propose briefs".to_string(),
            |s| format!("this bot may never propose briefs (set in {})", s.place()),
        );
        Ok(Gate::now(Settle::Refuse {
            text: format!("Nothing was proposed: {why}; say the spec in the chat instead."),
            decision: Some(decision),
        }))
    }

    /// What a card in Ready for `assignee` would start, if this run is
    /// your own request now and it can start: what its ask shows. Else
    /// why not, for the model.
    async fn starts(&self, assignee: &str) -> Result<Result<String, String>, StoreError> {
        let run_id = self.run.id.clone();
        let request = self
            .host
            .store
            .read(move |c| tool::your_request(c, &run_id))
            .await?;
        if let Err(why) = request {
            return Ok(Err(why));
        }
        let Ok(bot) = Slug::new(assignee.trim()) else {
            return Ok(Err(format!(
                "`{assignee}` isn't a bot's id; nothing was written."
            )));
        };
        let starter = match self.starter().await {
            Ok(starter) => starter,
            Err(why) => return Ok(Err(why)),
        };
        Ok(starter
            .starts(self.run.project.as_deref(), &bot)
            .map_err(|why| format!("The card can't start: {why}. Nothing was written.")))
    }

    /// What starts the card `write` makes in Ready, if it makes one; with
    /// none, it isn't made.
    pub(super) async fn card_starter(&self, write: Option<&Write>) -> Option<Starter> {
        match write {
            Some(Write::Board(w)) if matches!(w.call, BoardCall::ReadyCard(_)) => {
                self.starter().await.ok()
            }
            _ => None,
        }
    }

    /// What starts a card this run's bot makes in Ready, in its chain; or
    /// why the factory can't, for the model.
    async fn starter(&self) -> Result<Starter, String> {
        let secrets = redaction::for_factory(&self.daemon, &self.host).await;
        Starter::new(&self.daemon, &self.host, secrets)
            .map(|s| s.for_run(self.run.clone()))
            .map_err(|why| format!("The factory can't be used ({why}); nothing was written."))
    }

    /// An allowed board call, to write with its result: as the run's bot,
    /// on the run's board; a card in Ready only if it `starts` that still.
    pub(super) fn board_write(&self, call: BoardCall, starts: Option<String>) -> Outcome {
        match Slug::new(&self.run.bot) {
            Ok(by) => {
                let asks = match &call {
                    BoardCall::Comment(a) => self.asks(&a.text),
                    BoardCall::CreateCard(_) | BoardCall::ReadyCard(_) => Asked::default(),
                };
                Outcome::writing(Write::Board(Box::new(BoardWrite {
                    call,
                    by,
                    run_id: self.run.id.clone(),
                    board: self.run.project.clone(),
                    asks,
                    starts,
                })))
            }
            // Never as anyone else: a run whose bot isn't a bot id writes nothing.
            Err(e) => Outcome::refused(format!("This run's bot can't write on the board: {e}.")),
        }
    }
}

/// What a board call asks you: the card and its board, or the comment and
/// its card, whole, without secrets, as they would be written; stored so
/// too. A card in Ready shows for whom and what it `starts`.
pub(super) fn ask_target(
    call: &BoardCall,
    project: Option<&str>,
    starts: Option<&str>,
    secrets: &Redactor,
) -> AskTarget {
    let shown = |text: &str| secrets.redact(text.trim()).into_owned();
    match call {
        BoardCall::CreateCard(a) => AskTarget::Card {
            project: project.map(String::from),
            title: shown(&a.title),
            description: shown(&a.description),
            labels: a.labels.iter().map(|l| shown(l)).collect(),
            priority: a.priority,
            ready: None,
        },
        BoardCall::ReadyCard(a) => AskTarget::Card {
            project: project.map(String::from),
            title: shown(&a.title),
            description: shown(&a.description),
            labels: a.labels.iter().map(|l| shown(l)).collect(),
            priority: a.priority,
            ready: Some(ReadyAsk {
                assignee: shown(&a.assignee),
                starts: starts.map_or_else(|| "its work".into(), shown),
            }),
        },
        BoardCall::Comment(a) => AskTarget::Comment {
            card: i64::try_from(a.card).unwrap_or(i64::MAX),
            text: shown(&a.text),
        },
    }
}

/// An action as a refusal says it: `create cards`.
fn doing(action: BoardAction) -> &'static str {
    match action {
        BoardAction::CreateCard => "create cards",
        BoardAction::ReadyCard => "make cards in Ready",
        BoardAction::Comment => "comment on cards",
        BoardAction::ProposeBrief => "propose briefs",
    }
}
