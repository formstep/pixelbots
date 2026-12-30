//! How many of a factory's bots work at once on this Mac (spec §14.1): the
//! number you set in Settings, kept in the factory's `local.toml`, or else
//! what its `forge.toml` says. A bot can't change yours: `forge.toml` may be
//! changed by one with your yes, and `local.toml` by none.
//!
//! The runs' places themselves are [`FactorySlots`](crate::runs::slots)'.

use crate::daemon::GLOBAL_RUN_LIMIT;
use crate::local::Local;
use crate::runs::slots::FactorySlots;
use forge_core::config::Budgets;
use forge_core::text::in_a_line;
use serde::{Deserialize, Serialize};

/// The most a factory may have: all that forged runs in total.
pub const MOST: usize = GLOBAL_RUN_LIMIT;

/// A number of runs that may work at once: 1 to [`MOST`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "usize", into = "usize")]
pub struct AtOnce(usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("it has to be 1 to {MOST}")]
pub struct OutOfRange;

impl AtOnce {
    pub fn get(self) -> usize {
        self.0
    }
}

impl TryFrom<usize> for AtOnce {
    type Error = OutOfRange;

    fn try_from(runs: usize) -> Result<Self, OutOfRange> {
        if (1..=MOST).contains(&runs) {
            Ok(Self(runs))
        } else {
            Err(OutOfRange)
        }
    }
}

impl From<AtOnce> for usize {
    fn from(runs: AtOnce) -> Self {
        runs.0
    }
}

/// What `local.toml` has for it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Kept {
    Set(AtOnce),
    /// Someone wrote what can't be. It's no number, and stays in the file
    /// as it is until you set one.
    Unfit(toml::Value),
}

impl Kept {
    pub fn number(&self) -> Option<AtOnce> {
        match self {
            Self::Set(runs) => Some(*runs),
            Self::Unfit(_) => None,
        }
    }

    /// Why it's no number, for you to read.
    pub fn problem(&self) -> Option<String> {
        match self {
            Self::Set(_) => None,
            Self::Unfit(said) => {
                let said = in_a_line(&said.to_string());
                Some(format!("local.toml says {said}; {OutOfRange}"))
            }
        }
    }
}

/// Let as many runs of a factory with `budgets` work at once from now on as
/// `local` says, or else they.
pub fn follow(slots: &FactorySlots, local: &Local, budgets: &Budgets) {
    slots.set_limit(|| limit(local, budgets));
}

/// Keep `runs` as your number, and let as many work at once from now on.
pub fn keep(slots: &FactorySlots, local: &Local, runs: AtOnce) -> anyhow::Result<()> {
    local.set_at_once(runs)?;
    // With yours there, no budget has a say.
    follow(slots, local, &Budgets::default());
    Ok(())
}

/// As many as `local` says, or else `budgets`. They may say more than forged
/// runs in total, which is then as many as there can be.
pub fn limit(local: &Local, budgets: &Budgets) -> usize {
    let says = || usize::try_from(budgets.max_concurrent_runs).unwrap_or(MOST);
    local
        .at_once()
        .map_or_else(|| says().min(MOST), AtOnce::get)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::daemon::Daemon;
    use crate::host::FactoryHost;
    use crate::local::FILE;
    use crate::runs::RunControl;
    use crate::runs::slots::{self, Line, Slots};

    /// The places `host`'s runs could take now.
    async fn free(daemon: &Daemon, host: &FactoryHost) -> usize {
        let control = RunControl::default();
        let mut taken: Vec<Slots> = Vec::new();
        loop {
            let slot = tokio::select! {
                biased;
                slot = slots::acquire(daemon, host, Line::Ordinary, &control) => slot,
                () = std::future::ready(()) => None,
            };
            match slot {
                Some(slot) => taken.push(slot),
                None => return taken.len(),
            }
        }
    }

    fn forge_toml(runs: usize) -> String {
        let toml = forge_testkit::FORGE_TOML;
        format!("{toml}\n[budgets]\nmax_concurrent_runs = {runs}\n")
    }

    /// A factory forged couldn't read as it started is held to its own
    /// number once it loads, not to the one a factory that says none has.
    #[tokio::test]
    async fn a_factory_runs_as_many_at_once_as_the_config_it_loaded_says() {
        let (home, daemon) = crate::testing::forged().await;
        let factory = home.path().join("acme");
        forge_testkit::write_factory(&factory);
        forge_testkit::write(&factory, "forge.toml", &forge_toml(2));
        // A bot without its instructions: the factory can't be used yet.
        let qa = "[bot]\nid = \"qa\"\nname = \"QA\"\n";
        forge_testkit::write(&factory, "bots/qa/bot.toml", qa);
        let host = daemon
            .register("test-factory", &factory)
            .await
            .expect("registered");
        host.loaded().expect_err("degraded");

        forge_testkit::write(&factory, "bots/qa/system.md", "Test it.");
        host.reload(&daemon).await.expect("it loads now");
        assert_eq!(free(&daemon, &host).await, 2);
        assert_eq!(host.slots.at_once(), 2);
    }

    /// Settings shows what there can be.
    #[tokio::test]
    async fn a_factory_that_says_more_than_forged_runs_has_as_many_as_that() {
        let (home, daemon) = crate::testing::forged().await;
        let factory = home.path().join("acme");
        forge_testkit::write_factory(&factory);
        forge_testkit::write(&factory, "forge.toml", &forge_toml(8));
        let host = daemon.register("test-factory", &factory).await;
        let host = host.expect("registered");
        host.loaded().expect("it loads");
        assert_eq!(host.slots.at_once(), MOST);
    }

    #[tokio::test]
    async fn a_number_in_local_toml_that_cant_be_is_said_and_forge_tomls_holds() {
        for (kept, says) in [
            ("0", "local.toml says 0; it has to be 1 to 6"),
            ("7", "local.toml says 7; it has to be 1 to 6"),
            ("-1", "local.toml says -1; it has to be 1 to 6"),
            ("2.5", "local.toml says 2.5; it has to be 1 to 6"),
            ("\"two\"", "local.toml says \"two\"; it has to be 1 to 6"),
        ] {
            let (home, daemon) = crate::testing::forged().await;
            let factory = home.path().join("acme");
            forge_testkit::write_factory(&factory);
            forge_testkit::write(&factory, "forge.toml", &forge_toml(3));
            let data = daemon.factory_dir("test-factory");
            forge_testkit::write(&data, FILE, &format!("bots_at_once = {kept}\n"));
            let host = daemon.register("test-factory", &factory).await;
            let host = host.expect("registered");
            host.loaded().expect("it loads");
            assert_eq!(host.slots.at_once(), 3, "{kept}");
            assert_eq!(host.local.at_once_problem().as_deref(), Some(says));

            // What else is kept there leaves it as you wrote it.
            host.local.rewrite().expect("written");
            let text = std::fs::read_to_string(data.join(FILE)).expect("it's there");
            assert!(text.contains(&format!("bots_at_once = {kept}\n")), "{text}");

            let two = AtOnce::try_from(2).expect("a number");
            host.local.set_at_once(two).expect("written");
            assert_eq!(host.local.at_once_problem(), None);
        }
    }
}
