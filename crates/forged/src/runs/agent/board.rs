//! A run's board calls (spec §8.1, §10.1): decided by the bot's rule for
//! the action, checked against the run's board before any ask, and written
//! as the bot on that board: its project's, or any other for a bot with the
//! `projects` rule in your own request (ADR 50). Work on a card is started
//! only for your own request, by the bot's `ready_card` rule, and asks what
//! it starts (ADR 15): a card made in Ready, one moved there, or one moved to
//! Done (ADR 46). A proposal of
//! knowledge, a brief (ADR 19), a glossary term or a decision record (ADR
//! 24), is decided by its rule too.

use super::{Agent, Decided, Ready};
use crate::board::Starter;
use crate::redaction;
use crate::tools::board::changes::Against;
use crate::tools::board::elsewhere::{NO_RULE, NOT_ASKED, Reach, in_project};
use crate::tools::board::{self as tool, BoardCall, BoardWrite, CardArgs, Would};
use crate::tools::command::Check;
use crate::tools::knowledge;
use crate::tools::{Outcome, Write};
use forge_core::Slug;
use forge_core::approval::{AskTarget, ReadyAsk};
use forge_core::board::BoardAction;
use forge_core::board::request::{NotYours, Start};
use forge_core::chat::Asked;
use forge_core::ids::InvalidSlug;
use forge_core::permissions::{Action, Capability, ProjectsRule, RuleSet, RuleSource, Verdict};
use forge_core::redact::Redactor;
use forge_store::{Connection, StoreError};

impl Agent {
    /// Decide a board call on its run's board, or on that of the project it
    /// names, if it's done `elsewhere`: a `never` for its tool refuses it
    /// first; then what it would do is read from that board, and a call that
    /// can't be done is refused before any ask (the inner error, for the
    /// model); then the rule for what it does allows it, asks or refuses it.
    /// One that changes nothing needs no OK.
    pub(super) async fn decide_board(
        &self,
        call: &BoardCall,
        elsewhere: Option<&str>,
        rules: &RuleSet,
    ) -> Result<Result<Decided, String>, StoreError> {
        let own = rules.decide(Action::Board(call.action()));
        let target = |would: &Would| match elsewhere {
            Some(project) => in_project(&would.target(call), project),
            None => would.target(call),
        };
        let board = elsewhere.map_or(self.run.project.as_str(), str::trim);
        let decided = |check, action, source, would: Would| Decided {
            stops: None,
            check,
            capability: Capability::Board(action),
            target: target(&would),
            rule: None,
            source,
            ready: Ready::Board {
                call: call.clone(),
                board: board.to_string(),
                would,
            },
        };
        if own.verdict == Verdict::Deny {
            let check = Check::Deny(refused(call, &Would::Write, call.action(), own.source));
            return Ok(Ok(decided(check, call.action(), own.source, Would::Write)));
        }
        let reach = if self.projects_are_open(rules).await? {
            Reach::EveryBoard
        } else {
            Reach::OwnBoard
        };
        let leaves = elsewhere.is_some() || matches!(call, BoardCall::ToProject(_));
        if leaves && reach == Reach::OwnBoard {
            let why = match rules.projects {
                ProjectsRule::Never => NO_RULE,
                ProjectsRule::Ask => NOT_ASKED,
            };
            let check = Check::Deny(why.into());
            return Ok(Ok(decided(check, call.action(), None, Would::Write)));
        }
        if let Some(name) = elsewhere {
            let secrets = self.secrets().await;
            if let Err(why) = tool::elsewhere::project(&self.host.projects(), name, &secrets) {
                return Ok(Err(why));
            }
        }
        let would = match self.would(call, board, reach).await? {
            Ok(would) => would,
            Err(why) => return Ok(Err(why)),
        };
        let action = would.action(call);
        let decision = rules.decide(Action::Board(action));
        if decision.verdict == Verdict::Deny {
            let check = Check::Deny(refused(call, &would, action, decision.source));
            return Ok(Ok(decided(check, action, decision.source, would)));
        }
        // Whether only your yes to this very call will do, whatever the
        // rule: any you gave is read once it's decided.
        let mut yours_to_say = false;
        if let Some(start) = would.start() {
            let run_id = self.run.id.clone();
            let read = move |c: &Connection| tool::your_request(c, &run_id, start, None);
            match self.host.store.read(read).await? {
                Ok(_) => {}
                Err(NotYours::UntilYouSayYes) => yours_to_say = true,
                Err(NotYours::Refused(why)) => return Ok(Err(why)),
            }
        }
        if let Would::Stuck(_, why) = would {
            return Ok(Err(why));
        }
        // A policy that asks about every move asks about this one too.
        let capped = rules.capped(Action::Board(call.action()));
        let check = match decision.verdict {
            _ if matches!(would, Would::Nothing(_)) => Check::Allow,
            Verdict::Allow if !capped && !yours_to_say => Check::Allow,
            _ => Check::Ask(vec![target(&would)]),
        };
        Ok(Ok(decided(check, action, decision.source, would)))
    }

    /// What a board call would do on `board` now, or why it can't, for the
    /// model.
    async fn would(
        &self,
        call: &BoardCall,
        board: &str,
        reach: Reach,
    ) -> Result<Result<Would, String>, StoreError> {
        let by = match Slug::new(&self.run.bot) {
            Ok(by) => by,
            Err(e) => return Ok(Err(no_bot(&e))),
        };
        let starter = if call.needs_starter() {
            match self.starter().await {
                Ok(starter) => Some(starter),
                Err(why) => return Ok(Err(why)),
            }
        } else {
            None
        };
        let (call, board) = (call.clone(), board.to_string());
        let secrets = self.secrets().await;
        let read = move |c: &Connection| {
            let to = Against {
                by: &by,
                board: &board,
                secrets: &secrets,
                starter: starter.as_ref(),
                reach,
            };
            tool::would(c, &call, &to)
        };
        self.host.store.read(read).await
    }

    /// Decide a proposal of knowledge (ADR 19, ADR 24): what it proposes
    /// is checked first, and one that fails is refused before it's
    /// decided (the inner error, for the model); then its own rule
    /// decides, as a board call's: no rule or a `never` refuses it, and
    /// `ask` lets the bot propose it as `always` does, since the proposal
    /// waits for you: it is the ask.
    pub(super) async fn decide_knowledge(
        &self,
        args: &knowledge::Args,
        rules: &RuleSet,
    ) -> Result<Decided, String> {
        let proposed = args.check(&self.secrets().await)?;
        let action = proposed.action();
        let decision = rules.decide(Action::Board(action));
        let check = match decision.verdict {
            Verdict::Deny => Check::Deny(ruled_out(action, decision.source)),
            Verdict::Allow | Verdict::Ask => Check::Allow,
        };
        Ok(Decided {
            stops: None,
            check,
            capability: Capability::Board(action),
            target: proposed.target(),
            rule: None,
            source: decision.source,
            ready: Ready::Knowledge(proposed),
        })
    }

    /// What starts the cards `write` may start, and knows the columns of
    /// the board it writes on; with none, it starts none and isn't written
    /// if it would.
    pub(super) async fn card_starter(&self, write: Option<&Write>) -> Option<Starter> {
        match write {
            Some(Write::Board(w))
                if w.call.needs_starter() || matches!(w.call, BoardCall::CreateCard(_)) =>
            {
                self.starter().await.ok()
            }
            _ => None,
        }
    }

    /// What starts cards for this run's bot, in its chain; or why the
    /// factory can't, for the model.
    async fn starter(&self) -> Result<Starter, String> {
        let secrets = redaction::for_factory(&self.daemon, &self.host).await;
        Starter::new(&self.daemon, &self.host, secrets)
            .map(|s| s.for_run(self.run.clone()))
            .map_err(|why| format!("The factory can't be used ({why}); nothing was written."))
    }

    /// An allowed board call, to write with its result: as the run's bot,
    /// on the `board` it was decided for, and only if it does what it
    /// `would` still. `approval` is its ask, if it had one.
    pub(super) fn board_write(
        &self,
        call: BoardCall,
        board: String,
        would: Would,
        approval: Option<i64>,
    ) -> Outcome {
        match Slug::new(&self.run.bot) {
            Ok(by) => {
                let asks = match (&call, &would) {
                    // Your words, carried to the card: they start nobody.
                    (_, Would::Carry) => Asked::default(),
                    (BoardCall::Comment(a), _) => self.asks(&a.text),
                    _ => Asked::default(),
                };
                Outcome::writing(Write::Board(Box::new(BoardWrite {
                    call,
                    by,
                    run_id: self.run.id.clone(),
                    board,
                    asks,
                    would,
                    approval,
                })))
            }
            // Never as anyone else: a run whose bot isn't a bot id writes nothing.
            Err(e) => Outcome::refused(no_bot(&e)),
        }
    }
}

/// What a run whose bot isn't a bot id is told: it writes nothing.
fn no_bot(e: &InvalidSlug) -> String {
    format!("This run's bot can't write on the board: {e}.")
}

/// What a board call asks you: the card and its board, the comment and its
/// card, or the move or edit it `would` make, whole, without secrets, as
/// they would be written; stored so too. A card in Ready shows for whom and
/// what it starts.
pub(super) fn ask_target(
    call: &BoardCall,
    project: &str,
    would: &Would,
    secrets: &Redactor,
) -> Result<AskTarget, StoreError> {
    let shown = |text: &str| secrets.redact(text.trim()).into_owned();
    let card = |a: &CardArgs, ready| AskTarget::Card {
        project: project.to_string(),
        title: shown(&a.title),
        description: shown(&a.description),
        labels: a.labels.iter().map(|l| shown(l)).collect(),
        priority: a.priority,
        ready,
    };
    Ok(match (call, would) {
        (_, Would::Move(asked)) => AskTarget::Move(asked.clone()),
        (_, Would::Edit(asked)) => AskTarget::Edit(asked.clone()),
        (BoardCall::CreateCard(a), _) => card(a, None),
        (BoardCall::ReadyCard(a), Would::Start(work)) => {
            let ready = ReadyAsk {
                assignee: shown(&a.assignee),
                starts: shown(work),
            };
            card(&a.as_card(), Some(ready))
        }
        (BoardCall::Comment(a), _) => AskTarget::Comment {
            card: i64::try_from(a.card).unwrap_or(i64::MAX),
            text: shown(&a.text),
        },
        // One that says nothing of what it would do isn't asked about.
        (
            BoardCall::ReadyCard(_)
            | BoardCall::Move(_)
            | BoardCall::Edit(_)
            | BoardCall::ToProject(_),
            _,
        ) => {
            return Err(StoreError::Corrupt(format!(
                "what `{}` would do isn't known, so it can't be asked about",
                call.target()
            )));
        }
    })
}

/// Why the rule for `action` refuses a board call: as [`ruled_out`] says,
/// and for one that `would` change a card, that a move is starting work, if
/// that's what is refused, and that nothing was written.
fn refused(
    call: &BoardCall,
    would: &Would,
    action: BoardAction,
    source: Option<RuleSource>,
) -> String {
    let why = ruled_out(action, source);
    match call {
        BoardCall::Move(_) if action == BoardAction::ReadyCard => {
            let does = match would.start() {
                Some(Start::Done) => {
                    "says that it's done, which is the person's to say and starts the cards that \
                     wait for it"
                }
                Some(Start::Ready | Start::NewCard) | None => {
                    "is starting work, as a card in Ready starts its bot"
                }
            };
            format!(
                "{why} Moving card {} {does}: the bot's `ready_card` rule decides that. Nothing \
                 was written.",
                would.target(call)
            )
        }
        BoardCall::Move(_) | BoardCall::Edit(_) | BoardCall::ToProject(_) => {
            format!("{why} Nothing was written.")
        }
        BoardCall::CreateCard(_) | BoardCall::ReadyCard(_) | BoardCall::Comment(_) => why,
    }
}

/// Why a board action is refused by the rules: a `never`, where it's set;
/// with no rule, an action only its own rule allows.
fn ruled_out(action: BoardAction, source: Option<RuleSource>) -> String {
    match source {
        Some(source) => format!(
            "This bot may never {} (set in {}).",
            doing(action),
            source.place()
        ),
        None => format!("No rule lets this bot {}.", doing(action)),
    }
}

/// An action as a refusal says it: `create cards`.
fn doing(action: BoardAction) -> &'static str {
    match action {
        BoardAction::CreateCard => "create cards",
        BoardAction::ReadyCard => "start work on cards",
        BoardAction::MoveCard => "move cards",
        BoardAction::EditCard => "edit cards",
        BoardAction::Comment => "comment on cards",
        BoardAction::ProposeBrief => "propose briefs",
        BoardAction::ProposeGlossaryTerm => "propose glossary terms",
        BoardAction::ProposeAdr => "propose decision records",
    }
}
