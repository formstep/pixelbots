//! The permission rules in force for a run (spec §8.3, §8.5): the factory's
//! (team rules and policies), your personal grants on this Mac, and the
//! run's own grants. They are gathered again for every call, so a grant
//! given while the run waits applies to its next call.

use crate::host::FactoryHost;
use forge_core::Slug;
use forge_core::config::Factory;
use forge_core::permissions::{Grant, RuleSet, RuleSource};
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
    in_force(factory.rules_for(&bot), &host.local.grants(&bot), &stored)
}

/// The run's bot. A name that isn't a bot id is an error, never "no rules":
/// that would drop the factory's `never`s and policy caps.
fn bot_of(name: &str) -> Result<Slug, StoreError> {
    Slug::new(name).map_err(|e| StoreError::Corrupt(format!("the run's bot `{name}`: {e}")))
}

/// The factory's rules for a bot, plus your personal grants and the run's
/// stored grants. A grant that can't be read or used is an error: leaving
/// it out could drop a `never`.
fn in_force(
    mut rules: RuleSet,
    personal: &[Grant],
    stored: &[String],
) -> Result<RuleSet, StoreError> {
    rules.extend(
        RuleSet::from_grants(personal, RuleSource::PersonalGrant)
            .map_err(|e| StoreError::Corrupt(format!("a personal grant is bad: {e}")))?,
    );
    let granted = stored
        .iter()
        .map(|json| serde_json::from_str::<Grant>(json))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| StoreError::Corrupt(format!("a run grant can't be read: {e}")))?;
    rules.extend(
        RuleSet::from_grants(&granted, RuleSource::RunGrant)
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

    fn json(grant: &Grant) -> String {
        serde_json::to_string(grant).unwrap()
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
            (vec![], vec![json(&bad)], "a run grant with no rule"),
            (
                vec![],
                vec!["{not json".to_string()],
                "a run grant that can't be read",
            ),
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
        let stored = [
            json(&command("rm …", Mode::Always)),
            json(&command("ls", Mode::Always)),
        ];
        let rules = in_force(RuleSet::default(), &personal, &stored).unwrap();
        let verdict = |cmd: &str| rules.decide_command(&parse(cmd).unwrap()).verdict;
        assert_eq!(verdict("rm -rf x"), Verdict::Deny);
        assert_eq!(verdict("ls"), Verdict::Allow);
    }
}
