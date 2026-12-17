//! Answering rules proposed for the team (spec §8.4, "always, shared with
//! the team"): accepting writes them into the bot's `bot.toml`, trusted as
//! yours, and rejecting changes nothing. A proposal is taken as it is, like
//! the kept answer that made it: the rules written are the ones its card
//! showed, for what the permission ask that proposed them was about, and
//! only while no factory policy asks each time for them, nothing says never
//! for them, none holds a secret now, and none gives a command a secret that
//! ask didn't name. The file is changed the one way Forge changes factory
//! files ([`factory_edit::change`]), which answers the proposal in the
//! transaction that trusts the file.

use super::super::factory_edit::{self, Answering};
use super::super::{Failure, grant_scope};
use super::{find, info, permission, redactor_for};
use crate::asks::Gives;
use crate::daemon::Daemon;
use crate::host::FactoryHost;
use crate::permits;
use crate::rpc::wire;
use forge_core::Slug;
use forge_core::approval::{Ask, AskTarget, GrantScope, ProposalAsk, Resolution, YesNo};
use forge_core::command::{CommandLine, parse};
use forge_core::config::grant_in_bot_toml;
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
    let (_, run) = find(host, wire(id)).await?;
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
    let Proposed {
        grants,
        line,
        named,
    } = proposed(host, ask, &secrets).await?;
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
        let granted = permits::secrets_for(factory, bot.as_str())?;
        let gives = Gives {
            grants: &granted,
            named: &named,
        };
        let mut text = text.to_string();
        for grant in &grants {
            gives_no_other_secret(grant, &line, gives, id)?;
            text = grant_in_bot_toml(&text, grant, &rules).map_err(|e| {
                let why = format!("{e}; reject approval {id}");
                Failure::new(code::CONFLICT, secrets.redact(&why).into_owned())
            })?;
        }
        Ok((text, ()))
    })
    .await?;
    let (answered, _) = find(host, wire(id)).await?;
    Ok(info(&answered, None, &secrets))
}

/// A secret granted since the ask that made the proposal isn't one you were
/// told of: a rule that would give it to a command without asking isn't
/// written.
fn gives_no_other_secret(
    grant: &Grant,
    line: &CommandLine,
    gives: Gives<'_>,
    id: i64,
) -> Result<(), Failure> {
    let Grant::Command { rule, .. } = grant else {
        return Ok(());
    };
    let why = match gives.unnamed_under(line, rule) {
        Ok(None) => return Ok(()),
        Ok(Some(name)) => format!(
            "`{rule}` would now let commands run with the secret `{name}`, which you weren't \
             told when you allowed it"
        ),
        Err(e) => e.to_string(),
    };
    Err(Failure::new(
        code::CONFLICT,
        format!("{why}; reject approval {id}"),
    ))
}

/// What a proposal keeps.
struct Proposed {
    /// Its rules, for what the permission ask that made it was about.
    grants: Vec<Grant>,
    /// The command line that ask was about; an empty one if it was about
    /// something else, which names no secret and keeps no command rule.
    line: CommandLine,
    /// The secrets that ask named.
    named: Vec<String>,
}

/// What a proposal keeps, from the permission ask that made it. A rule that
/// holds a secret now is never written: `bot.toml` is shared through Git.
async fn proposed(
    host: &FactoryHost,
    ask: &ProposalAsk,
    secrets: &Redactor,
) -> Result<Proposed, Failure> {
    let (from, _) = find(host, wire(ask.from_approval)).await?;
    let Ask::Permission(asked) = &from.ask else {
        return Err(Failure::new(
            code::INTERNAL,
            format!("approval {} isn't a permission ask", ask.from_approval),
        ));
    };
    if let Some(rule) = ask.rules.iter().find(|r| secrets.holds_secret(r)) {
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
    let line = match &asked.target {
        AskTarget::Command { line, .. } => parse(line).map_err(|e| {
            Failure::new(
                code::INTERNAL,
                format!("the asked command can't be read: {e}"),
            )
        })?,
        AskTarget::File { .. }
        | AskTarget::Card { .. }
        | AskTarget::Comment { .. }
        | AskTarget::Tool { .. } => CommandLine::default(),
    };
    Ok(Proposed {
        grants,
        line,
        named: asked.target.given().to_vec(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_core::permissions::Mode;
    use forge_core::secret::SecretGrants;

    #[test]
    fn a_rule_that_cant_be_read_is_refused_not_taken_to_give_nothing() {
        let grants = SecretGrants::default();
        let gives = Gives {
            grants: &grants,
            named: &[],
        };
        let line = parse("ls").expect("a command");
        let check = |rule: &str| {
            let grant = Grant::Command {
                rule: rule.into(),
                mode: Mode::Always,
            };
            gives_no_other_secret(&grant, &line, gives, 7)
        };
        check("ls").expect("it gives none");
        let refused = check("ls; rm x").expect_err("two commands");
        assert_eq!(refused.0.code, code::CONFLICT);
        assert_eq!(
            refused.0.message,
            "rule `ls; rm x` must be one command, without operators or redirects; reject \
             approval 7"
        );
    }
}
