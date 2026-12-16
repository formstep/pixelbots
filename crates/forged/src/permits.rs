//! The permission rules in force for a run (spec §8.3, §8.5): the factory's
//! (team rules and policies), your personal grants on this Mac, and the
//! run's own grants. They are gathered again for every call, so a grant
//! given while the run waits applies to its next call.

use crate::host::FactoryHost;
use forge_core::Slug;
use forge_core::config::Factory;
use forge_core::permissions::{Grant, RuleSet, RuleSource};
use forge_core::secret::SecretGrants;
use forge_store::runs::Run;
use forge_store::{StoreError, run_grants};

/// The rules in force for `run` now.
pub async fn for_run(
    host: &FactoryHost,
    factory: &Factory,
    run: &Run,
) -> Result<RuleSet, StoreError> {
    let bot = bot_of(&run.bot)?;
    let run_id = run.id.clone();
    let stored = host
        .store
        .read(move |c| run_grants::list(c, &run_id))
        .await?;
    let rules = factory
        .rules_for(&bot)
        .map_err(|e| StoreError::Conflict(format!("the bot's rules can't be used: {e}")))?;
    in_force(rules, &host.local.grants(&bot), &stored)
}

/// The secrets a run's `bot`'s commands are given (spec §16.2). Like its
/// rules, grants that can't be read are an error, never none.
pub fn secrets_for(factory: &Factory, bot: &str) -> Result<SecretGrants, StoreError> {
    factory
        .secret_grants(&bot_of(bot)?)
        .map_err(|e| StoreError::Conflict(format!("the bot's secrets can't be used: {e}")))
}

/// The run's bot. A name that isn't a bot id is an error, never "no rules":
/// that would drop the factory's `never`s and policy caps.
fn bot_of(name: &str) -> Result<Slug, StoreError> {
    Slug::new(name).map_err(|e| StoreError::Corrupt(format!("the run's bot `{name}`: {e}")))
}

/// The factory's rules for a bot, plus your personal grants and the run's
/// stored grants. A grant that can't be used is an error: leaving it out
/// could drop a `never`. (One that can't be read is the store's error.)
fn in_force(
    mut rules: RuleSet,
    personal: &[Grant],
    granted: &[Grant],
) -> Result<RuleSet, StoreError> {
    rules.extend(
        RuleSet::from_grants(personal, RuleSource::PersonalGrant)
            .map_err(|e| StoreError::Corrupt(format!("a personal grant is bad: {e}")))?,
    );
    rules.extend(
        RuleSet::from_grants(granted, RuleSource::RunGrant)
            .map_err(|e| StoreError::Corrupt(format!("a run grant is bad: {e}")))?,
    );
    Ok(rules)
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_core::command::parse;
    use forge_core::permissions::{Mode, Verdict};

    fn command(rule: &str, mode: Mode) -> Grant {
        Grant::Command {
            rule: rule.into(),
            mode,
        }
    }

    #[test]
    fn a_bot_whose_secrets_cant_be_read_is_given_an_error_not_none() {
        let dir = tempfile::tempdir().expect("a factory");
        forge_testkit::write_factory(dir.path());
        let factory = forge_core::config::load_factory(dir.path()).expect("it loads");
        secrets_for(&factory, "developer").expect("a bot's grants");
        for bot in ["gone", "../developer"] {
            let refused = secrets_for(&factory, bot).expect_err(bot);
            assert!(
                matches!(refused, StoreError::Conflict(_) | StoreError::Corrupt(_)),
                "{bot}: {refused}"
            );
        }
    }

    #[test]
    fn a_run_whose_bot_isnt_a_bot_id_has_no_rules_at_all() {
        let refused = bot_of("../developer").expect_err("not a bot id");
        assert!(matches!(refused, StoreError::Corrupt(_)), "{refused}");
    }

    #[test]
    fn a_grant_that_cant_be_used_is_an_error_not_left_out() {
        let bad = command("", Mode::Always);
        for (personal, stored, why) in [
            (vec![bad.clone()], vec![], "a personal grant with no rule"),
            (vec![], vec![bad.clone()], "a run grant with no rule"),
        ] {
            let refused = in_force(RuleSet::default(), &personal, &stored).expect_err(why);
            assert!(
                matches!(refused, StoreError::Corrupt(_)),
                "{why}: {refused}"
            );
        }
    }

    #[test]
    fn every_source_adds_up_and_a_never_from_any_of_them_wins() {
        let personal = [command("rm …", Mode::Never)];
        let stored = [command("rm …", Mode::Always), command("ls", Mode::Always)];
        let rules = in_force(RuleSet::default(), &personal, &stored).unwrap();
        let verdict = |cmd: &str| rules.decide_command(&parse(cmd).unwrap()).verdict;
        assert_eq!(verdict("rm -rf x"), Verdict::Deny);
        assert_eq!(verdict("ls"), Verdict::Allow);
    }
}
