//! What a bot proposes for the factory's knowledge (spec §5.4, ADR 19,
//! ADR 24): a brief ([`super::briefs`]), a glossary term ([`terms`]) or a
//! decision record ([`decisions`]). Each waits for you as a proposal
//! ([`super::proposals`]): you see what it would write, and nothing is
//! written until you accept it (`rpc/approvals/proposed.rs`); the run goes
//! on meanwhile. The tool for each is offered only by the bot's own rule
//! for it, which decides it as a board call's does (`runs/agent/board.rs`),
//! and the proposal is itself the ask. Looking knowledge up is
//! [`reading`]'s, and every run may.

pub mod decisions;
pub mod reading;
pub mod terms;

use super::Outcome;
use super::briefs::{self, Brief, ProposeBriefArgs};
use super::proposals::Proposer;
use forge_core::approval::brief_file;
use forge_core::board::BoardAction;
use forge_core::redact::Redactor;
use std::path::Path;

/// A call that proposes knowledge, as the model made it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Args {
    Brief(ProposeBriefArgs),
    Term(terms::ProposeTermArgs),
    Decision(decisions::ProposeAdrArgs),
}

impl Args {
    /// Why, in the bot's words, as it gave it.
    pub fn reason(&self) -> &str {
        match self {
            Self::Brief(b) | Self::Decision(b) => &b.reason,
            Self::Term(t) => &t.reason,
        }
    }

    /// What it would write, as the call's summary says it.
    pub fn target(&self) -> String {
        match self {
            Self::Brief(b) => brief_file(b.name.trim()),
            Self::Term(t) => terms::target(t.term.trim()),
            Self::Decision(d) => decisions::target(d.name.trim()),
        }
    }

    /// Check it before it's decided: what the model is told if it's
    /// refused.
    pub fn check(&self, secrets: &Redactor) -> Result<Knowledge, String> {
        Ok(match self {
            Self::Brief(args) => Knowledge::Brief(briefs::check(args, secrets)?),
            Self::Term(args) => Knowledge::Term(terms::check(args, secrets)?),
            Self::Decision(args) => Knowledge::Decision(decisions::check(args, secrets)?),
        })
    }
}

/// Knowledge a bot proposes, checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Knowledge {
    Brief(Brief),
    Term(terms::Term),
    Decision(decisions::Decision),
}

impl Knowledge {
    /// The board action whose rule decides it.
    pub fn action(&self) -> BoardAction {
        match self {
            Self::Brief(_) => BoardAction::ProposeBrief,
            Self::Term(_) => BoardAction::ProposeGlossaryTerm,
            Self::Decision(_) => BoardAction::ProposeAdr,
        }
    }

    /// What it would write, from the factory folder.
    pub fn target(&self) -> String {
        match self {
            Self::Brief(b) => b.file(),
            Self::Term(t) => terms::target(&t.entry.term),
            Self::Decision(d) => decisions::target(d.name.as_str()),
        }
    }

    /// Propose it to the factory at `root`, as `by`: refused if the
    /// factory's knowledge can't take it as it is now. Blocking: file
    /// system work.
    pub fn propose(self, root: &Path, by: Proposer) -> Outcome {
        match self {
            Self::Brief(b) => briefs::propose(root, b, by),
            Self::Term(t) => terms::propose(root, t, by),
            Self::Decision(d) => decisions::propose(root, d, by),
        }
    }
}
