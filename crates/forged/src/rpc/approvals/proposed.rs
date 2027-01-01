//! Answering a text a bot proposed for a factory file: a change to one of
//! its skills (spec §5.2, [`super::skill`]), a new brief (ADR 19,
//! [`super::brief`]), a glossary term's meaning ([`super::term`]) or a
//! decision record ([`super::decision`], ADR 24). Before you answer, you
//! may replace the text with your
//! own ([`edit`]), checked as the bot's was. Accepting writes the text,
//! checked again as it's written (no secret the run's project knows now),
//! and rejecting changes nothing. What Forge writes is left uncommitted,
//! for you to commit, like any change to the factory's Git repo.

use super::super::factory_edit::{self, Answering};
use super::super::{Failure, admitting, grant_scope, host};
use super::shown::described;
use super::{find, info, redactor_for};
use crate::daemon::Daemon;
use crate::host::FactoryHost;
use crate::rpc::wire;
use crate::tools::knowledge::{decisions, terms};
use crate::tools::{briefs, skills};
use forge_core::Slug;
use forge_core::approval::{
    ApprovalStatus, Ask, AskTarget, BriefAsk, DecisionAsk, GrantScope, Resolution, SkillChangeAsk,
    TermAsk, YesNo,
};
use forge_core::glossary::entry::Entry;
use forge_core::redact::Redactor;
use forge_proto::{ApprovalInfo, ApprovalResolveParams, ProposalEditParams, ProposalText, code};
use forge_store::approvals::Approval;
use forge_store::proposals::{self, Proposal};
use std::sync::Arc;

/// The factory file a proposed text is for, as its ask names it.
pub(super) enum File {
    /// The skill's `SKILL.md`, the factory's or an installed template's,
    /// which must be the version the change was made to.
    Skill {
        template: Option<Slug>,
        id: Slug,
    },
    NewSkill(Slug),
    /// `knowledge/briefs/<name>.md`, which no file may have yet.
    Brief(Slug),
    /// The term's row in `knowledge/GLOSSARY.md`: the text is its meaning.
    Term {
        term: String,
        avoid: Vec<String>,
    },
    /// `knowledge/adr/<number>-<name>.md`, numbered when it's made, which
    /// no decision may have the name of yet.
    Decision(Slug),
}

impl File {
    pub(super) fn skill(ask: &SkillChangeAsk) -> Result<Self, Failure> {
        let named = |e| Failure::new(code::INTERNAL, format!("the proposal's skill: {e}"));
        // Each a name, never a path of its own.
        let template = ask.template.as_deref().map(Slug::new).transpose();
        if ask.create {
            if ask.template.is_some() {
                return Err(Failure::internal("a new skill cannot target a template"));
            }
            return Slug::new(&ask.skill).map(Self::NewSkill).map_err(named);
        }
        Ok(Self::Skill {
            template: template.map_err(named)?,
            id: Slug::new(&ask.skill).map_err(named)?,
        })
    }

    pub(super) fn brief(ask: &BriefAsk) -> Result<Self, Failure> {
        Slug::new(&ask.name)
            .map(Self::Brief)
            .map_err(|e| Failure::new(code::INTERNAL, format!("the proposal's name: {e}")))
    }

    pub(super) fn term(ask: &TermAsk) -> Self {
        Self::Term {
            term: ask.term.clone(),
            avoid: ask.avoid.clone(),
        }
    }

    pub(super) fn decision(ask: &DecisionAsk) -> Result<Self, Failure> {
        Slug::new(&ask.name)
            .map(Self::Decision)
            .map_err(|e| Failure::new(code::INTERNAL, format!("the proposal's name: {e}")))
    }

    /// The file approval `id` would write, if it's a proposed text.
    fn of(ask: &Ask, id: u64) -> Result<Self, Failure> {
        match ask {
            Ask::SkillChange(a) => Self::skill(a),
            Ask::Brief(a) => Self::brief(a),
            Ask::Term(a) => Ok(Self::term(a)),
            Ask::Decision(a) => Self::decision(a),
            _ => Err(Failure::new(
                code::CONFLICT,
                format!(
                    "approval {id} isn't a skill change, a brief, a term or a decision; only a \
                     proposed text can be edited"
                ),
            )),
        }
    }

    fn noun(&self) -> &'static str {
        match self {
            Self::Skill { .. } => "a skill change",
            Self::NewSkill(_) => "a new skill",
            Self::Brief(_) => "a brief",
            Self::Term { .. } => "a glossary term",
            Self::Decision(_) => "a decision",
        }
    }

    /// Why `text` can't be kept for it, if it can't.
    fn check(&self, text: &str, secrets: &Redactor) -> Result<(), String> {
        match self {
            Self::NewSkill(id) => skills::creation::check(id, text, secrets),
            Self::Skill { id, .. } => skills::check_text(id, text, secrets),
            Self::Brief(_) => briefs::check_text(text, secrets),
            Self::Term { .. } => self
                .entry(text)
                .and_then(|e| terms::secret_free(&e, secrets)),
            Self::Decision(_) => decisions::check_text(text, secrets),
        }
    }

    /// A term's row with `meaning`, checked as the bot's was.
    fn entry(&self, meaning: &str) -> Result<Entry, String> {
        match self {
            Self::Term { term, avoid } => Entry::new(term, meaning, avoid),
            _ => Err(format!("{} has no glossary row", self.noun())),
        }
    }

    /// Write `text`, answering `answering` in the same change: a skill's
    /// only while it's still the version of `base`, a brief only where no
    /// file is.
    async fn write(
        &self,
        daemon: &Daemon,
        host: &FactoryHost,
        base: &str,
        text: impl Future<Output = Result<String, Failure>>,
        answering: Answering,
    ) -> Result<(), Failure> {
        match self {
            Self::NewSkill(id) => factory_edit::make_skill(daemon, host, id, text, answering).await,
            // The skill's own file, whatever the row says.
            Self::Skill { template, id } => {
                let skill = (template.as_ref(), id);
                factory_edit::rewrite_skill(daemon, host, skill, base, text, answering)
                    .await
                    .map(drop)
            }
            Self::Brief(name) => {
                factory_edit::make_brief(daemon, host, name, text, answering).await
            }
            Self::Term { .. } => {
                let entry = async {
                    let meaning = text.await?;
                    self.entry(&meaning).map_err(|why| {
                        Failure::new(code::CONFLICT, format!("the row can't be written: {why}"))
                    })
                };
                factory_edit::write_term(daemon, host, entry, answering).await
            }
            Self::Decision(name) => {
                factory_edit::make_decision(daemon, host, name, text, answering).await
            }
        }
    }
}

/// Accept (`once`) or reject (`deny`) a proposed text: accepting writes it
/// as you last edited it.
pub(super) async fn answer(
    daemon: &Arc<Daemon>,
    host: &Arc<FactoryHost>,
    approval: &Approval,
    file: File,
    p: &ApprovalResolveParams,
) -> Result<ApprovalInfo, Failure> {
    let id = approval.id;
    if p.command.is_some() {
        return Err(Failure::new(
            code::INVALID_PARAMS,
            format!(
                "{} has no command; change its text with `proposal.edit`",
                file.noun()
            ),
        ));
    }
    let answer = match grant_scope(p.answer) {
        GrantScope::Once => YesNo::Yes,
        GrantScope::Deny => YesNo::No,
        GrantScope::Run | GrantScope::Mac | GrantScope::Team => {
            return Err(Failure::new(
                code::CONFLICT,
                "a proposal is answered `once` (accept it) or `deny` (reject it)",
            ));
        }
    };
    let (_, run) = find(host, wire(id)).await?;
    let secrets = redactor_for(daemon, run.as_ref()).await;
    let resolution = Resolution::yes_no(answer);
    if answer == YesNo::No {
        let answered = factory_edit::answer(daemon, host, id, resolution).await?;
        return Ok(info(&answered, None, &secrets));
    }
    let base = stored(host, id).await?.base_sha256;
    // Read under the lock: the text as you last edited it.
    let text = async {
        let now = stored(host, id).await?;
        file.check(&now.content, &secrets).map_err(|why| {
            Failure::new(code::CONFLICT, format!("the text can't be written: {why}"))
        })?;
        Ok(now.content)
    };
    file.write(daemon, host, &base, text, Answering { id, resolution })
        .await?;
    // No run waits on it: the answer names none, so nothing follows one.
    let (answered, _) = find(host, wire(id)).await?;
    Ok(info(&answered, None, &secrets))
}

/// `proposal.get`: the text a skill change or a brief would write, to edit
/// it, or the one of a file or a card's description a bot asks to write, to
/// read it whole.
pub async fn text(
    daemon: &Daemon,
    p: forge_proto::ApprovalParams,
) -> Result<ProposalText, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let (approval, run) = find(&host, p.id).await?;
    let none = || {
        Failure::new(
            code::CONFLICT,
            format!("approval {} asks to write no text", p.id),
        )
    };
    let (file, content) = match &approval.ask {
        Ask::SkillChange(ask) => (ask.file(), stored(&host, approval.id).await?.content),
        Ask::Brief(ask) => (ask.file(), stored(&host, approval.id).await?.content),
        Ask::Term(ask) => (ask.file(), stored(&host, approval.id).await?.content),
        Ask::Decision(ask) => (ask.file(), stored(&host, approval.id).await?.content),
        Ask::Permission(ask) => asked_text(&ask.target).ok_or_else(none)?,
        _ => return Err(none()),
    };
    let secrets = redactor_for(daemon, run.as_ref()).await;
    Ok(ProposalText {
        id: p.id,
        file: secrets.name(&file).into_owned(),
        content: secrets.redact(&content).into_owned(),
    })
}

/// The text a permission ask would write, whole, and where: a file, or a
/// card's description.
fn asked_text(target: &AskTarget) -> Option<(String, String)> {
    let (place, write) = match target {
        AskTarget::File { path, write, .. } => (path.clone(), write.as_ref()),
        AskTarget::Edit(asked) => (
            format!("card #{}", asked.number),
            asked.description.as_ref(),
        ),
        _ => return None,
    };
    write.map(|write| (place, write.text.clone()))
}

/// `proposal.edit`: replace the text a skill change or a brief would
/// write with yours, checked as the bot's was; it still waits for your
/// answer.
pub async fn edit(daemon: &Arc<Daemon>, p: ProposalEditParams) -> Result<ApprovalInfo, Failure> {
    admitting(daemon)?;
    let host = host(daemon, p.factory.as_deref())?;
    let (approval, run) = find(&host, p.id).await?;
    let file = File::of(&approval.ask, p.id)?;
    if approval.status != ApprovalStatus::Pending {
        return Err(Failure::new(
            code::CONFLICT,
            format!("approval {} is already {}", p.id, approval.status),
        ));
    }
    let secrets = redactor_for(daemon, run.as_ref()).await;
    file.check(&p.content, &secrets).map_err(|why| {
        Failure::new(
            code::INVALID_PARAMS,
            format!("the text can't be kept: {why}"),
        )
    })?;
    let (id, content) = (approval.id, p.content);
    factory_edit::while_pending(daemon, &host, id, move |tx| {
        proposals::set_content(tx, id, &content)
    })
    .await?;
    let (edited, run) = find(&host, p.id).await?;
    Ok(described((daemon, &host), &edited, run.as_ref(), &secrets).await)
}

/// The text approval `id` proposes, as you last edited it.
pub(super) async fn stored(host: &FactoryHost, id: i64) -> Result<Proposal, Failure> {
    host.store
        .read(move |c| proposals::by_approval(c, id))
        .await?
        .ok_or_else(|| {
            Failure::new(
                code::INTERNAL,
                format!("approval {id} is a proposal with no text stored"),
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stored skill change names its skill and template, each a name:
    /// one that isn't writes nothing, wherever it would lead.
    #[test]
    fn a_skill_change_names_its_file_by_names_alone() {
        let ask = |template: Option<&str>, skill: &str| SkillChangeAsk {
            template: template.map(String::from),
            ..SkillChangeAsk::new("retro-bot", skill, "Better.", false)
        };
        let mut bad = ask(Some("template"), "new");
        bad.create = true;
        assert!(File::skill(&bad).is_err());
        let Ok(File::Skill { template, id }) = File::skill(&ask(Some("retro"), "retro")) else {
            panic!("a template's skill");
        };
        assert_eq!(
            (template.as_ref().map(Slug::as_str), id.as_str()),
            (Some("retro"), "retro")
        );
        for (template, skill) in [
            (Some("../bots"), "retro"),
            (Some("retro/skills"), "retro"),
            (None, "../bots/x"),
            (Some("retro"), "a/b"),
        ] {
            let Err(refused) = File::skill(&ask(template, skill)) else {
                panic!("{template:?} {skill}");
            };
            assert_eq!(
                refused.into_rpc().code,
                code::INTERNAL,
                "{template:?} {skill}"
            );
        }
    }
}
