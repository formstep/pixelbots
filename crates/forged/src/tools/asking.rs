//! What a bot proposes about projects and bots (spec §8.4, ADR 50, ADR 51),
//! put in Waiting as an ask: a plan, a new bot, or a change to a project or
//! to what a bot is told. Nothing is made until you say yes (that is
//! `rpc/approvals`).
//!
//! What a call says is read and checked elsewhere ([`super::projects`],
//! [`super::bots`]), and the gate decides first whether its run may propose
//! at all (`runs/agent`). [`put`] looks at that run again as the ask is
//! written.

use super::board::requester;
use super::proposals::Proposer;
use crate::host::post_approval_notice;
use crate::new_bots;
use forge_core::Slug;
use forge_core::approval::plan::{Pace, Then};
use forge_core::approval::{
    ApprovalKind, ApprovalStatus, Ask, BotChangeAsk, NewBotAsk, Notice, PlanAsk, ProjectChangeAsk,
};
use forge_core::new_bot::NewBot;
use forge_core::text::listed;
use forge_store::approvals::{self, NewApproval};
use forge_store::{Connection, StoreError, Tx, runs};

/// What a call about a project is told that isn't your own request.
pub const PROJECT_NOT_ASKED: &str = "Only a run the person started with their own message proposes \
    or changes a project. Say in your reply what you'd propose. Nothing was proposed.";

/// What a proposal about a bot is told that isn't your own request.
pub const BOT_NOT_ASKED: &str = "Only a run the person started with their own message proposes or \
    changes a bot. Say in your reply what you'd propose. Nothing was proposed.";

/// What a run is told that has read something from outside: what it read
/// would speak through a bot from then on.
pub const BOT_TAINTED: &str = "This run read something from outside, and such a run proposes no \
    bot and no new instructions for one. Say in your reply what you'd propose, and that the person \
    can ask for it in a new message. Nothing was proposed.";

/// The end of a notice that something about a project or a bot would change.
pub const CHANGES_NOTHING_YET: &str = "Nothing changes until you say yes.";

/// What the model is told of a proposal that can't be made.
pub fn not_proposed(why: impl std::fmt::Display) -> String {
    format!("Nothing was proposed: {why}.")
}

/// A proposal, checked and worked out, to put in Waiting with the call's
/// result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToAsk {
    pub what: Asking,
    pub by: Proposer,
}

/// What's proposed, as you're asked about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Asking {
    Plan(PlanAsk),
    Change(ProjectChangeAsk),
    NewBot(NewBotAsk),
    BotChange(BotChangeAsk),
}

impl Asking {
    /// Whether its run had read something from outside; one that had
    /// proposes no bot.
    fn tainted(&self) -> bool {
        match self {
            Self::Plan(ask) => ask.tainted,
            Self::Change(ask) => ask.tainted,
            Self::NewBot(_) | Self::BotChange(_) => false,
        }
    }

    /// The bots a yes would make.
    fn new_bots(&self) -> &[NewBot] {
        match self {
            Self::Plan(ask) => &ask.new_bots,
            Self::NewBot(ask) => std::slice::from_ref(&ask.bot),
            Self::Change(_) | Self::BotChange(_) => &[],
        }
    }

    /// Whether it makes a bot, or has one told something else.
    fn is_about_a_bot(&self) -> bool {
        matches!(self, Self::BotChange(_)) || !self.new_bots().is_empty()
    }

    /// What it's told in a run that isn't your own request.
    fn not_asked(&self) -> &'static str {
        if self.is_about_a_bot() {
            BOT_NOT_ASKED
        } else {
            PROJECT_NOT_ASKED
        }
    }

    /// Why it isn't proposed, if one like it waits for you: two plans for
    /// one name, two bots of one, or two changes to one project or bot
    /// can't both be made.
    fn waits(&self, conn: &Connection) -> Result<Option<String>, StoreError> {
        let waiting = |kind| approvals::of_kind(conn, kind, ApprovalStatus::Pending);
        let same = match self {
            Self::Plan(new) => waiting(ApprovalKind::Plan)?
                .iter()
                .any(|a| matches!(&a.ask, Ask::Plan(ask) if ask.project == new.project))
                .then(|| {
                    format!(
                        "a plan for a project called `{}` already waits for the person; take \
                         another name, or wait for their answer",
                        new.project
                    )
                }),
            Self::Change(new) => waiting(ApprovalKind::ProjectChange)?
                .iter()
                .any(|a| matches!(&a.ask, Ask::ProjectChange(ask) if ask.project == new.project))
                .then(|| changes_wait(&new.project)),
            Self::BotChange(new) => waiting(ApprovalKind::BotChange)?
                .iter()
                .any(|a| matches!(&a.ask, Ask::BotChange(ask) if ask.bot == new.bot))
                .then(|| changes_wait(&new.bot)),
            Self::NewBot(_) => None,
        };
        if same.is_some() || self.new_bots().is_empty() {
            return Ok(same.map(not_proposed));
        }
        let asked = new_bots::waiting(conn)?;
        let mut new = self.new_bots().iter();
        let same = new.find(|bot| asked.iter().any(|other| other.is_called_as(bot)));
        Ok(same.map(|bot| {
            not_proposed(format!(
                "a new bot called `{}` already waits for the person; take another name, or wait \
                 for their answer",
                bot.id
            ))
        }))
    }

    /// What the model is told once it's in Waiting as approval `id`.
    fn told(&self, id: i64) -> String {
        match self {
            Self::Plan(ask) => format!(
                "Proposed the project `{}` (approval {id}). Nothing is made until the person says \
                 yes to all of it; go on with your work. {}",
                ask.project,
                what_yes_does(ask)
            ),
            Self::Change(ask) => format!(
                "Proposed the change to the project `{}` (approval {id}). Nothing changes until \
                 the person says yes; go on with your work.",
                ask.project
            ),
            Self::NewBot(ask) => format!(
                "Proposed the new bot `{}` (approval {id}). Nothing is made until the person says \
                 yes, and a yes starts nothing; go on with your work.",
                ask.bot.id
            ),
            Self::BotChange(ask) => format!(
                "Proposed the new instructions for `{}` (approval {id}). Nothing changes until the \
                 person says yes; go on with your work.",
                ask.bot
            ),
        }
    }
}

/// Why a second change to the project or bot `name` isn't proposed.
fn changes_wait(name: &Slug) -> String {
    format!(
        "a change to `{name}` already waits for the person; it can be proposed again once they \
         answer it"
    )
}

/// What your yes to `ask` would start, for the bot that proposed it: so it
/// tells you no other.
fn what_yes_does(ask: &PlanAsk) -> String {
    if ask.cards.is_empty() {
        return "It has no cards, so a yes starts nothing.".into();
    }
    let routines = ask.sets_off.iter().map(|set| {
        let numbers: Vec<String> = set.cards.iter().map(ToString::to_string).collect();
        let (routine, starts) = (&set.routine, &set.starts);
        format!(
            " The person's routine `{routine}` starts {starts} on: {}.",
            listed(&numbers)
        )
    });
    let routines: String = routines.collect();
    if ask.tainted {
        return format!(
            "This run read something from outside, so a yes starts none of the cards' bots: the \
             cards go to Backlog, marked.{routines}"
        );
    }
    let cards = |then: Then| {
        let numbered = ask.cards.iter().enumerate();
        let these = numbered.filter(|(_, card)| card.then == then);
        let numbers: Vec<String> = these.map(|(at, _)| (at + 1).to_string()).collect();
        listed(&numbers)
    };
    let mut said = vec![match cards(Then::Starts) {
        starts if starts.is_empty() => "A yes starts none of the cards' bots yet".to_string(),
        starts => format!("A yes starts at once: {starts}"),
    }];
    for (then, words) in [
        (Then::Waits, "waiting for the cards before them"),
        (Then::Backlog, "in Backlog"),
    ] {
        let these = cards(then);
        if !these.is_empty() {
            said.push(format!("{words}: {these}"));
        }
    }
    let how = match (ask.pace, &ask.folder) {
        (Pace::SideBySide, Some(_)) => {
            "Its cards work side by side, each in its own copy of the repository."
        }
        (Pace::SideBySide, None) => "Its cards work side by side, without files.",
        (Pace::OneByOne, _) => {
            "Its folder has no copies for cards, so they come one after another, each once the one \
             before it is done."
        }
    };
    format!("{}. {how}{routines}", said.join("; "))
}

/// Put a proposal in Waiting, in the caller's transaction, with a notice
/// where the run writes: what the model is told, and whether it was
/// proposed. Whose request the run is and what it has read are looked at
/// again here.
pub fn put(tx: &mut Tx<'_>, w: &ToAsk) -> Result<(String, bool), StoreError> {
    let run_id = w.by.run_id.as_str();
    let run = runs::get(tx.conn(), run_id)?
        .ok_or_else(|| StoreError::NotFound(format!("there's no run {run_id}")))?;
    if !requester(tx.conn(), &run)?.you_asked() {
        return Ok((w.what.not_asked().into(), false));
    }
    if run.tainted && w.what.is_about_a_bot() {
        return Ok((BOT_TAINTED.into(), false));
    }
    if run.tainted != w.what.tainted() {
        let again = "this run read something from outside meanwhile; propose it again";
        return Ok((not_proposed(again), false));
    }
    if let Some(why) = w.what.waits(tx.conn())? {
        return Ok((why, false));
    }
    let (ask, what) = match w.what.clone() {
        Asking::Plan(plan) => {
            let what = plan.what();
            (Ask::Plan(Box::new(plan)), what)
        }
        Asking::Change(change) => {
            let what = change.what();
            (Ask::ProjectChange(Box::new(change)), what)
        }
        Asking::NewBot(new) => {
            let what = new.what();
            (Ask::NewBot(Box::new(new)), what)
        }
        Asking::BotChange(change) => {
            let what = change.what();
            (Ask::BotChange(Box::new(change)), what)
        }
    };
    let new = NewApproval {
        ask: &ask,
        run_id: Some(run_id),
        call_key: None,
        requested_by: &w.by.bot,
        channel: Some(&w.by.channel),
    };
    let id = approvals::ask(tx, new)?.id;
    let until = match &w.what {
        Asking::Plan(_) | Asking::NewBot(_) => "Nothing is made until you say yes.",
        Asking::Change(_) | Asking::BotChange(_) => CHANGES_NOTHING_YET,
    };
    let text = format!("{what}; it's in Waiting (approval {id}). {until}");
    let about = Notice::Asks { id, what };
    let (notice, channel) = (&w.by.notice_id, &w.by.channel);
    post_approval_notice(tx, notice, channel, &text, Some(run_id), "bot", &about)?;
    Ok((w.what.told(id), true))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::bots::{self, BotArgs};
    use forge_core::approval::Was;
    use forge_core::redact::Redactor;

    /// As it's written the run is read again: one that isn't your own request
    /// now, or that read something from outside meanwhile, proposes no bot, by
    /// itself or in a plan, and no new instructions. This is behind the gate,
    /// which refuses the call first.
    #[tokio::test]
    async fn a_bot_is_put_in_waiting_only_for_your_request_as_it_is_now() {
        let docs = BotArgs {
            id: "docs".into(),
            name: "Docs".into(),
            job: "Writes the documentation".into(),
            instructions: "Step by step.".into(),
            like: "qa".into(),
        };
        let docs = bots::new(&docs, &Redactor::default()).expect("a bot");
        let slug = |id: &str| Slug::new(id).expect("an id");
        let by = || "lead".to_string();
        let plan = |tainted| {
            Asking::Plan(PlanAsk {
                by: by(),
                project: slug("handbook"),
                instructions: "The handbook.".into(),
                new_bots: vec![docs.clone()],
                bots: vec![slug("docs")],
                folder: None,
                cards: Vec::new(),
                pace: Pace::SideBySide,
                sets_off: Vec::new(),
                tainted,
            })
        };
        let asks = [
            Asking::NewBot(NewBotAsk {
                by: by(),
                bot: docs.clone(),
            }),
            Asking::BotChange(BotChangeAsk {
                by: by(),
                bot: slug("qa"),
                file: "bots/qa/system.md".into(),
                instructions: Was {
                    was: "Test.\n".into(),
                    now: "Test it all.\n".into(),
                },
                again: false,
            }),
            plan(false),
            // As the gate would have worked it out after that.
            plan(true),
        ];
        let changes = [
            ("UPDATE runs SET tainted = 1 WHERE id = 'r'", BOT_TAINTED),
            (
                "UPDATE runs SET trigger_message = 's' WHERE id = 'r'",
                BOT_NOT_ASKED,
            ),
        ];
        for what in asks {
            for (change, told) in changes {
                let (_dir, store) = crate::tools::board::tests::store().await;
                let w = ToAsk {
                    what: what.clone(),
                    by: Proposer {
                        bot: by(),
                        run_id: "r".into(),
                        channel: "all".into(),
                        notice_id: "n".into(),
                    },
                };
                let written = store.write(1, move |tx| {
                    tx.conn().execute_batch(change)?;
                    put(tx, &w)
                });
                let (written, _) = written.await.expect("told");
                assert_eq!(written, (told.to_string(), false), "{what:?}");
            }
        }
    }
}
