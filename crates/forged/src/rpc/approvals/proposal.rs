//! Answering rules proposed for the team (spec §8.4, "always, shared with
//! the team"): accepting writes them into the bot's `bot.toml`, trusted as
//! yours, and rejecting changes nothing. A proposal is taken as it is, like
//! the kept answer that made it: the rules written are the ones its card
//! showed, for what the permission ask that proposed them was about, and
//! only while no factory policy asks each time for them, nothing says never
//! for them, and none holds a secret now. The file is changed the one way
//! Forge changes factory files ([`factory_edit::change`]), which answers the
//! proposal in the transaction that trusts the file.

use super::super::factory_edit::{self, Answering};
use super::super::{Failure, grant_scope};
use super::{find, info, permission, redactor_for};
use crate::daemon::Daemon;
use crate::host::FactoryHost;
use forge_core::Slug;
use forge_core::approval::{Ask, GrantScope, ProposalAsk, Resolution, YesNo};
use forge_core::config::{GrantError, grant_in_bot_toml};
use forge_core::permissions::Grant;
use forge_core::redact::Redactor;
use forge_proto::{ApprovalInfo, ApprovalResolveParams, code};
use forge_store::approvals::Approval;
use std::sync::Arc;

pub(super) async fn answer(
    daemon: &Arc<Daemon>,
    host: &Arc<FactoryHost>,
    approval: &Approval,
    ask: &ProposalAsk,
    p: &ApprovalResolveParams,
) -> Result<ApprovalInfo, Failure> {
    let id = approval.id;
    if p.command.as_deref().is_some_and(|c| !c.trim().is_empty()) {
        return Err(Failure::new(
            code::INVALID_PARAMS,
            "a proposal is accepted as it is, or rejected; to keep another rule, edit \
             bot.toml by hand",
        ));
    }
    // Secrets as the run that proposed it knew them, its project's too.
    let (_, run) = find(host, u64::try_from(id).unwrap_or_default()).await?;
    let secrets = redactor_for(daemon, run.as_ref()).await;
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
    if answer == YesNo::No {
        let answered =
            factory_edit::answer(daemon, host, id, Resolution::yes_no(YesNo::No)).await?;
        return Ok(info(&answered, None, &secrets));
    }
    let bot = Slug::new(&ask.bot)
        .map_err(|e| Failure::new(code::INTERNAL, format!("the proposal's bot: {e}")))?;
    let grants = proposed(host, ask, &secrets).await?;
    // Where a bot's rules are, whatever the stored proposal says.
    let file = format!("bots/{bot}/bot.toml");
    let resolution = Resolution {
        rules: ask.rules.clone(),
        ..Resolution::yes_no(YesNo::Yes)
    };
    let answering = Answering { id, resolution };
    factory_edit::change(daemon, host, &file, Some(answering), |text, factory| {
        if !factory.bots.contains_key(&bot) {
            return Err(Failure::new(
                code::CONFLICT,
                format!("{bot} isn't one of the factory's bots anymore; reject approval {id}"),
            ));
        }
        let rules = factory.rules_for(&bot).map_err(|e| {
            Failure::new(code::CONFLICT, format!("{bot}'s rules can't be used: {e}"))
        })?;
        let mut text = text.to_string();
        for grant in &grants {
            if let Some(why) = rules.cant_keep(grant) {
                return Err(Failure::new(
                    code::CONFLICT,
                    secrets
                        .redact(&format!("{why}; reject approval {id}"))
                        .into_owned(),
                ));
            }
            text = grant_in_bot_toml(&text, grant).map_err(|e| refused(&e))?;
        }
        Ok((text, ()))
    })
    .await?;
    let (answered, _) = find(host, u64::try_from(id).unwrap_or_default()).await?;
    Ok(info(&answered, None, &secrets))
}

/// The grants a proposal keeps: its rules, for what the permission ask
/// that proposed it was about. A rule that holds a secret now is never
/// written: `bot.toml` is shared through Git.
async fn proposed(
    host: &FactoryHost,
    ask: &ProposalAsk,
    secrets: &Redactor,
) -> Result<Vec<Grant>, Failure> {
    let (from, _) = find(host, u64::try_from(ask.from_approval).unwrap_or_default()).await?;
    let Ask::Permission(asked) = &from.ask else {
        return Err(Failure::new(
            code::INTERNAL,
            format!("approval {} isn't a permission ask", ask.from_approval),
        ));
    };
    if let Some(rule) = ask.rules.iter().find(|r| secrets.redact(r) != **r) {
        return Err(Failure::new(
            code::CONFLICT,
            format!(
                "`{}` holds what looks like a secret; it can't be kept as a rule",
                secrets.redact(rule)
            ),
        ));
    }
    let resolution = Resolution {
        answer: GrantScope::Team,
        command: None,
        rules: ask.rules.clone(),
    };
    let grants = permission::grants(asked, &resolution);
    if grants.is_empty() {
        return Err(Failure::new(
            code::CONFLICT,
            "the proposal keeps no rule; reject it",
        ));
    }
    Ok(grants)
}

/// A grant `bot.toml` can't keep, said with the code a client acts on.
fn refused(e: &GrantError) -> Failure {
    Failure::new(code::CONFLICT, e.to_string())
}
