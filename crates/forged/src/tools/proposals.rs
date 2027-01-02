//! A text a bot proposes for a factory file: a change to one of its skills
//! (spec §5.2, [`super::skills`]), or knowledge ([`super::knowledge`]): a
//! new brief (ADR 19), a glossary term or a decision record (ADR 24). It
//! waits for you as a proposal, with a notice where the
//! run writes, and nothing is written until you accept it (the accept is
//! `rpc/approvals/proposed.rs`). The run goes on meanwhile.

use crate::host::post_approval_notice;
use forge_core::approval::{
    ApprovalKind, ApprovalStatus, Ask, BriefAsk, DecisionAsk, Notice, SkillChangeAsk, TermAsk,
};
use forge_core::redact::Redactor;
use forge_core::text::{Lines, unseen};
use forge_store::approvals::{self, NewApproval};
use forge_store::proposals::{self, NewProposal};
use forge_store::{Connection, StoreError, Tx, runs};

/// The run that proposes, as a proposal records it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proposer {
    pub bot: String,
    pub run_id: String,
    pub channel: String,
    pub notice_id: String,
}

/// What's proposed, as you're asked about it: it says which file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Proposing {
    Skill(SkillChangeAsk),
    Brief(BriefAsk),
    /// Its text is the term's meaning.
    Term(TermAsk),
    Decision(DecisionAsk),
}

/// A proposal, checked and ready to put in Waiting with the call's result,
/// in one transaction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proposed {
    pub asking: Proposing,
    pub content: String,
    /// The SHA-256 of the file it was made to, in hex; empty for a new one.
    pub base_sha256: String,
    pub run_id: String,
    pub channel: String,
    pub notice_id: String,
}

impl Proposed {
    pub fn new(asking: Proposing, content: String, base_sha256: String, by: Proposer) -> Self {
        Self {
            asking,
            content,
            base_sha256,
            run_id: by.run_id,
            channel: by.channel,
            notice_id: by.notice_id,
        }
    }
}

impl Proposing {
    /// The factory file it would write.
    pub fn file(&self) -> String {
        match self {
            Self::Skill(a) => a.file(),
            Self::Brief(a) => a.file(),
            Self::Term(a) => a.file(),
            Self::Decision(a) => a.file(),
        }
    }

    fn bot(&self) -> &str {
        match self {
            Self::Skill(a) => &a.bot,
            Self::Brief(a) => &a.bot,
            Self::Term(a) => &a.bot,
            Self::Decision(a) => &a.bot,
        }
    }

    fn kind(&self) -> &'static str {
        match self {
            Self::Skill(_) => "skill",
            Self::Brief(_) => "brief",
            Self::Term(_) => "term",
            Self::Decision(_) => "decision",
        }
    }

    /// As the run is now: marked if it has read content from outside by
    /// now (spec §16.1).
    fn ask(&self, tainted: bool) -> Ask {
        match self.clone() {
            Self::Skill(a) => Ask::SkillChange(SkillChangeAsk { tainted, ..a }),
            Self::Brief(a) => Ask::Brief(BriefAsk { tainted, ..a }),
            Self::Term(a) => Ask::Term(TermAsk { tainted, ..a }),
            Self::Decision(a) => Ask::Decision(DecisionAsk { tainted, ..a }),
        }
    }

    /// Why it isn't proposed, if one of its file waits: a run proposes one
    /// change per skill at a time, and one brief, term or decision of a
    /// name waits at a time, from any run. Terms share their file: each
    /// is told apart by its own name, whatever its case.
    fn waits(&self, conn: &Connection, run_id: &str) -> Result<Option<String>, StoreError> {
        let file = self.file();
        Ok(match self {
            Self::Skill(a) if a.create => proposals::waiting_for(conn, &file)?.then(|| {
                format!(
                    "Nothing was proposed. A proposal for skill {} already waits for review.",
                    a.skill
                )
            }),
            Self::Skill(a) => proposals::waiting_from(conn, run_id, &file)?.then(|| {
                format!(
                    "Nothing was proposed: your change to `{}` still waits for the person; it \
                     can be proposed again once they answer it.",
                    a.skill
                )
            }),
            Self::Brief(a) => proposals::waiting_for(conn, &file)?.then(|| {
                format!(
                    "Nothing was proposed: a brief `{}` already waits for the person; propose \
                     this one under another name.",
                    a.name
                )
            }),
            Self::Term(a) => term_waits(conn, &a.term)?.then(|| {
                format!(
                    "Nothing was proposed: the term `{}` already waits for the person; it can \
                     be proposed again once they answer it.",
                    a.term
                )
            }),
            Self::Decision(a) => proposals::waiting_for(conn, &file)?.then(|| {
                format!(
                    "Nothing was proposed: a decision `{}` already waits for the person; \
                     propose this one under another name.",
                    a.name
                )
            }),
        })
    }

    /// The notice's first words: `qa proposes the brief csv-export`.
    fn what(&self) -> String {
        match self {
            Self::Skill(a) if a.create => format!("{} proposes the new skill {}", a.bot, a.skill),
            Self::Skill(a) => format!("{} proposes a change to the skill {}", a.bot, a.skill),
            Self::Brief(a) => format!("{} proposes the brief {}", a.bot, a.name),
            Self::Term(a) => format!("{} proposes the glossary term `{}`", a.bot, a.term),
            Self::Decision(a) => format!("{} proposes the decision {}", a.bot, a.name),
        }
    }

    /// What the notice says waits on your answer.
    fn until(&self) -> String {
        match self {
            Self::Skill(_) => {
                "Skills are shared with the team: nothing changes until you accept it.".into()
            }
            Self::Brief(a) => format!("Nothing is written to {} until you accept it.", a.file()),
            Self::Term(a) => format!("Nothing is written to {} until you accept it.", a.file()),
            Self::Decision(_) => format!(
                "Nothing is written to {}/ until you accept it.",
                forge_core::approval::decisions()
            ),
        }
    }

    /// What the model is told once it's proposed as approval `id`.
    fn told(&self, id: i64) -> String {
        match self {
            Self::Skill(a) => format!(
                "Proposed the change to `{}` (approval {id}). Nothing changes until the person \
                 accepts it; go on with your work.",
                a.skill
            ),
            Self::Brief(a) => format!(
                "Proposed the brief `{}` (approval {id}). Nothing is written until the person \
                 accepts it; go on with your work.",
                a.name
            ),
            Self::Term(a) => format!(
                "Proposed the term `{}` (approval {id}). Nothing is written until the person \
                 accepts it; go on with your work.",
                a.term
            ),
            Self::Decision(a) => format!(
                "Proposed the decision `{}` (approval {id}). Nothing is written until the \
                 person accepts it, and it's numbered then; go on with your work.",
                a.name
            ),
        }
    }
}

/// Whether a proposal of `term`, whatever its case, waits for an answer.
fn term_waits(conn: &Connection, term: &str) -> Result<bool, StoreError> {
    let waiting = approvals::of_kind(conn, ApprovalKind::Term, ApprovalStatus::Pending)?;
    Ok(waiting
        .iter()
        .any(|a| matches!(&a.ask, Ask::Term(t) if t.term.eq_ignore_ascii_case(term))))
}

/// Put a checked proposal in Waiting, in the caller's transaction, with a
/// notice where the run writes: what the model is told, and whether it was
/// proposed.
pub fn put(tx: &mut Tx<'_>, p: &Proposed) -> Result<(String, bool), StoreError> {
    if let Some(why) = p.asking.waits(tx.conn(), &p.run_id)? {
        return Ok((why, false));
    }
    let tainted = runs::tainted(tx.conn(), &p.run_id)?;
    let ask = p.asking.ask(tainted);
    let approval = approvals::ask(
        tx,
        NewApproval {
            ask: &ask,
            run_id: Some(&p.run_id),
            call_key: None,
            requested_by: p.asking.bot(),
            channel: Some(&p.channel),
        },
    )?;
    let id = approval.id;
    proposals::add(
        tx,
        NewProposal {
            approval_id: id,
            kind: p.asking.kind(),
            target_path: &p.asking.file(),
            origin_run_id: Some(&p.run_id),
            tainted,
            base_sha256: &p.base_sha256,
            content: &p.content,
        },
    )?;
    let what = p.asking.what();
    let text = format!(
        "{what}; it's in Waiting (approval {id}). {}",
        p.asking.until()
    );
    let about = Notice::Asks { id, what };
    post_approval_notice(
        tx,
        &p.notice_id,
        &p.channel,
        &text,
        Some(&p.run_id),
        "factory",
        &about,
    )?;
    Ok((p.asking.told(id), true))
}

/// A proposal's reason, trimmed: refused, for the model, if it's missing,
/// more than a line, hides anything or holds a secret.
pub fn reason(reason: &str, secrets: &Redactor) -> Result<String, String> {
    let reason = reason.trim();
    if reason.is_empty() {
        return Err("Nothing was proposed: say why, in `reason`.".into());
    }
    if unseen(reason, Lines::One).is_some() || secrets.holds_secret(reason) {
        return Err(
            "Nothing was proposed: say why in plain words, on one line, with nothing hidden \
             and no secret."
                .into(),
        );
    }
    Ok(reason.to_string())
}

/// Why a text proposed for a factory file can't be kept, if it can't:
/// empty, more than `max` bytes, characters a diff wouldn't show you
/// (control characters but tabs and line ends, zero-width and direction
/// ones), or what looks like a secret, which `shared` says goes where.
pub fn plain_text(text: &str, max: usize, shared: &str, secrets: &Redactor) -> Result<(), String> {
    if text.trim().is_empty() {
        return Err("the text is empty".into());
    }
    if text.len() > max {
        return Err(format!("the text is larger than {} KB", max / 1024));
    }
    // A line end is `\n` or `\r\n`: a `\r` alone sends the cursor back
    // over what the line said ([`Lines::Many`]).
    if let Some(c) = unseen(text, Lines::Many) {
        return Err(format!(
            "the text holds a character a diff wouldn't show (U+{:04X})",
            u32::from(c)
        ));
    }
    if secrets.holds_secret(text) {
        return Err(format!("the text holds what looks like a secret; {shared}"));
    }
    Ok(())
}
