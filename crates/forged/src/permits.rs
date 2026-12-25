//! The permission rules in force for a run (spec §8.3, §8.5): the factory's
//! (team rules and policies), your personal grants on this Mac, and the
//! run's own grants; for a run a routine or a workflow started, what those may do
//! instead of what you granted on this Mac (§9.1). They are gathered again for every call, so a grant
//! given while the run waits applies to its next call.

use crate::host::FactoryHost;
use crate::tools::command::Given;
use forge_core::Slug;
use forge_core::command::CommandLine;
use forge_core::config::Factory;
use forge_core::permissions::{Grant, Mode, RuleSet, RuleSource};
use forge_core::run::WorkspaceKind;
use forge_core::secret::SecretGrants;
use forge_store::runs::Run;
use forge_store::{StoreError, card_copies, run_grants};

/// The rules in force for `run` now.
pub async fn for_run(
    host: &FactoryHost,
    factory: &Factory,
    run: &Run,
) -> Result<RuleSet, StoreError> {
    let bot = bot_of(&run.bot)?;
    let (run_id, path) = (run.id.clone(), run.workspace_path.clone());
    let (stored, copy) = host
        .store
        .read(move |c| {
            let copy = path.map(|path| card_copies::at(c, &path)).transpose()?;
            Ok((run_grants::list(c, &run_id)?, copy.flatten()))
        })
        .await?;
    let mut rules = factory
        .rules_for(&bot)
        .map_err(|e| StoreError::Conflict(format!("the bot's rules can't be used: {e}")))?;
    // In a card's copy its Git commands write that card's branch alone.
    rules.own_branch = copy.map(|copy| copy.branch);
    let personal = host.local.grants(&bot);
    if run.unattended() {
        automated(rules, &personal, &stored, run.workspace)
    } else {
        in_force(rules, &personal, &stored)
    }
}

/// The rules in force for a run a routine started: the team said what
/// its routines may do, and you didn't when you let your own runs do
/// more on this Mac. What you never allow stays so.
fn automated(
    rules: RuleSet,
    personal: &[Grant],
    granted: &[Grant],
    workspace: WorkspaceKind,
) -> Result<RuleSet, StoreError> {
    let personal: Vec<Grant> = personal
        .iter()
        .filter(|grant| grant.mode() != Mode::Always)
        .cloned()
        .collect();
    let mut rules = in_force(rules, &personal, granted)?;
    rules.extend(RuleSet::automated(workspace));
    Ok(rules)
}

/// The secrets a live run's commands are given (spec §16.2).
#[derive(Debug, Clone)]
pub struct RunSecrets {
    /// The grants its bot had when it started and still has. One taken back
    /// meanwhile is gone at once: an answer to another run's ask is checked
    /// against what's granted now, and it may be kept for this one too.
    pub grants: SecretGrants,
    /// Why Forge can't tell what the bot still has, if it can't: `grants`
    /// are the ones it started with.
    unsure: Option<String>,
}

impl RunSecrets {
    /// For a run of `bot` that started with `started`.
    pub fn now(host: &FactoryHost, started: &Factory, bot: &str) -> Result<Self, StoreError> {
        let had = secrets_for(started, bot)?;
        let now = match host.loaded() {
            Ok(now) => now,
            Err(why) => {
                return Ok(Self {
                    grants: had,
                    unsure: Some(why),
                });
            }
        };
        let grants = if now.factory.bots.contains_key(&bot_of(bot)?) {
            had.both(&secrets_for(&now.factory, bot)?)
        } else {
            SecretGrants::default()
        };
        Ok(Self {
            grants,
            unsure: None,
        })
    }

    /// What the commands of `line` are given, if they run: see
    /// [`Self::sure`].
    pub fn given(&self, line: &CommandLine) -> Given {
        Given::new(&self.grants, line)
    }

    /// Whether the bot still has all that's `given`, or what it's told if
    /// Forge can't tell.
    pub fn sure(&self, given: &Given) -> Result<(), String> {
        match &self.unsure {
            Some(why) if !given.is_empty() => Err(format!(
                "Nothing was run: this command is given a secret, and Forge can't tell whether \
                 this bot may still have it, since the factory can't be loaded ({why}). Ask for \
                 the factory's files to be put right."
            )),
            _ => Ok(()),
        }
    }
}

/// The secrets `factory` grants `bot`'s commands. Like its rules, grants
/// that can't be read are an error, never none.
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
    use forge_core::permissions::Verdict;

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

    const KEY: &str =
        "[permissions]\nsecrets = [{ name = \"KEY\", commands = [\"printenv …\", \"npm test\"] }]";

    /// QA's `bot.toml`, with `granted`.
    fn qa(factory: &std::path::Path, granted: &str) {
        let toml = format!("[bot]\nid = \"qa\"\nname = \"QA\"\n\n{granted}\n");
        forge_testkit::write(factory, "bots/qa/bot.toml", &toml);
    }

    /// The secrets the commands of a run of QA are given once the factory's
    /// files are changed as `change` does, with the key granted when it
    /// started.
    async fn after(change: impl FnOnce(&std::path::Path)) -> RunSecrets {
        let (home, daemon) = crate::testing::forged().await;
        let factory = home.path().join("test-factory");
        forge_testkit::write_factory(&factory);
        forge_testkit::write(&factory, "bots/qa/system.md", "Test it.");
        qa(&factory, KEY);
        let started = forge_core::config::load_factory(&factory).expect("it loads");
        change(&factory);
        let host = daemon
            .register("test-factory", &factory)
            .await
            .expect("registered");
        RunSecrets::now(&host, &started, "qa").expect("its secrets")
    }

    #[tokio::test]
    async fn a_run_keeps_only_the_secrets_its_bot_still_has() {
        let given = |secrets: &RunSecrets, line: &str| -> Vec<String> {
            let given = secrets.given(&parse(line).unwrap());
            secrets.sure(&given).expect("the factory loads");
            given.names().iter().map(ToString::to_string).collect()
        };
        let same = after(|_| {}).await;
        for line in ["printenv", "printenv HOME", "npm test"] {
            assert_eq!(given(&same, line), ["KEY"], "{line}");
        }
        let narrowed = "[permissions]\nsecrets = [\
                        { name = \"KEY\", commands = [\"printenv\"] }, \
                        { name = \"NEW\", commands = [\"npm test\"] }]";
        let narrowed = after(|f| {
            qa(f, narrowed);
        })
        .await;
        assert_eq!(given(&narrowed, "printenv"), ["KEY"]);
        for line in ["printenv HOME", "npm test"] {
            assert!(given(&narrowed, line).is_empty(), "{line}");
        }
        let taken = after(|f| {
            qa(f, "");
        })
        .await;
        assert!(given(&taken, "printenv").is_empty());
        let left = after(|f| std::fs::remove_dir_all(f.join("bots/qa")).unwrap()).await;
        assert!(given(&left, "printenv").is_empty());
    }

    /// While the factory can't be loaded nobody knows what the bot still
    /// has: a command that would be given a secret isn't run, and the rest
    /// go on.
    #[tokio::test]
    async fn no_secret_is_given_while_the_factory_cant_be_loaded() {
        let unsure = after(|f| qa(f, "nonsense")).await;
        let told = unsure
            .sure(&unsure.given(&parse("printenv").unwrap()))
            .expect_err("unsure");
        assert!(
            told.contains("Forge can't tell whether this bot may still have it"),
            "{told}"
        );
        let none = unsure.given(&parse("ls").unwrap());
        assert!(none.is_empty());
        unsure.sure(&none).expect("no secret");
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

    /// An automated run is given none of what you let your own runs do on
    /// this Mac, and is refused all you never allow there, wherever it
    /// works.
    #[test]
    fn an_automated_run_keeps_your_never_and_not_your_always() {
        let personal = [command("rm …", Mode::Never), command("ls", Mode::Always)];
        for workspace in [
            WorkspaceKind::Checkout,
            WorkspaceKind::Snapshot,
            WorkspaceKind::Branch,
        ] {
            let rules = automated(RuleSet::default(), &personal, &[], workspace).unwrap();
            let verdict = |cmd: &str| rules.decide_command(&parse(cmd).unwrap()).verdict;
            assert_eq!(verdict("rm -rf x"), Verdict::Deny, "{workspace:?}");
            assert_eq!(verdict("ls"), Verdict::Ask, "{workspace:?}");
        }
        let ran = [command("rm …", Mode::Always)];
        let rules = automated(RuleSet::default(), &personal, &ran, WorkspaceKind::Checkout);
        let verdict = rules
            .unwrap()
            .decide_command(&parse("rm x").unwrap())
            .verdict;
        assert_eq!(
            verdict,
            Verdict::Deny,
            "a grant for the run doesn't beat it"
        );
    }
}
