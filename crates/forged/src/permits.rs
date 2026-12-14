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

/// The rules in force for `run` now. A grant that can't be read is an
/// error: leaving it out could drop a `never`.
pub async fn for_run(
    host: &FactoryHost,
    factory: &Factory,
    run: &Run,
) -> Result<RuleSet, StoreError> {
    let Ok(bot) = Slug::new(&run.bot) else {
        return Ok(RuleSet::default());
    };
    let mut rules = factory.rules_for(&bot);
    rules.extend(
        RuleSet::from_grants(&host.local.grants(&bot), RuleSource::PersonalGrant)
            .map_err(|e| StoreError::Conflict(format!("a personal grant is bad: {e}")))?,
    );
    let run_id = run.id.clone();
    let stored = host
        .store
        .read(move |c| run_grants::list(c, &run_id))
        .await?;
    let granted = stored
        .iter()
        .map(|json| serde_json::from_str::<Grant>(json))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| StoreError::Conflict(format!("a run grant can't be read: {e}")))?;
    rules.extend(
        RuleSet::from_grants(&granted, RuleSource::RunGrant)
            .map_err(|e| StoreError::Conflict(format!("a run grant is bad: {e}")))?,
    );
    Ok(rules)
}
