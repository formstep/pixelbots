//! `secret.*` (spec §16.2): the secrets a factory's files name, and this
//! Mac's values for them, set and removed here. Values come in and never
//! go out: no reply says one.

use super::{Failure, host, loaded};
use crate::daemon::Daemon;
use crate::tools::command::given;
use forge_core::redact::MIN_LITERAL;
use forge_core::secret::SecretName;
use forge_proto::{FactoryParams, SecretInfo, SecretNameParams, SecretSetParams, SecretUse, code};
use forge_store::steps;

fn refused(e: impl std::fmt::Display) -> Failure {
    Failure::new(code::INVALID_PARAMS, e.to_string())
}

/// Every secret the factory's bots are granted, where each is used,
/// whether it's set on this Mac and when a command was last given it.
pub async fn list(daemon: &Daemon, p: FactoryParams) -> Result<Vec<SecretInfo>, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let loaded = loaded(&host)?;
    let factory = &loaded.factory;
    let used = host.store.read(steps::secrets_last_used).await?;
    let store = &daemon.cfg.secrets;
    factory
        .secrets_named()
        .into_iter()
        .map(|(name, uses)| {
            let set = store
                .get(&given::account(factory.id(), name))
                .map_err(refused)?
                .is_some();
            Ok(SecretInfo {
                name: name.to_string(),
                set,
                store: store.as_str().into(),
                used_by: uses
                    .into_iter()
                    .map(|(bot, commands)| SecretUse {
                        bot: bot.to_string(),
                        commands: commands.to_vec(),
                    })
                    .collect(),
                last_used_ms: used.get(name.as_str()).copied(),
            })
        })
        .collect()
}

/// A secret the factory's files name: one they don't is refused, so what
/// is set here is always listed.
fn named(
    daemon: &Daemon,
    factory: Option<&str>,
    name: &str,
) -> Result<(String, SecretName), Failure> {
    let host = host(daemon, factory)?;
    let loaded = loaded(&host)?;
    let name = SecretName::new(name).map_err(refused)?;
    if !loaded.factory.secrets_named().contains_key(&name) {
        return Err(Failure::new(
            code::NOT_FOUND,
            format!("no bot of this factory is granted `{name}`; grant it in a bot.toml first"),
        ));
    }
    Ok((given::account(loaded.factory.id(), &name), name))
}

pub fn set(daemon: &Daemon, p: &SecretSetParams) -> Result<(), Failure> {
    let (account, name) = named(daemon, p.factory.as_deref(), &p.name)?;
    // A shorter value couldn't be told from other text, so it couldn't be
    // kept out of what a command prints (spec §16.2).
    let length = p.value.trim().chars().count();
    if (1..MIN_LITERAL).contains(&length) {
        return Err(Failure::new(
            code::INVALID_PARAMS,
            format!(
                "a secret's value is at least {MIN_LITERAL} characters: Forge couldn't tell a \
                 shorter one from other text, to keep it out of what bots and you see"
            ),
        ));
    }
    let store = &daemon.cfg.secrets;
    store.set(&account, &p.value).map_err(refused)?;
    tracing::info!(%name, store = store.as_str(), "secret set");
    Ok(())
}

pub fn delete(daemon: &Daemon, p: &SecretNameParams) -> Result<(), Failure> {
    let (account, name) = named(daemon, p.factory.as_deref(), &p.name)?;
    daemon.cfg.secrets.delete(&account).map_err(refused)?;
    tracing::info!(%name, "secret deleted");
    Ok(())
}
