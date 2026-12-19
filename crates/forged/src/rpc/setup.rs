//! Setup runs (spec §6.3, ADR 23): `setup.list` says which bots have a
//! setup and where each is; `setup.start` starts one bot's setup run in its
//! chat. Only you call them: a bot's session calls its tools and nothing
//! else (`server`), and nothing else starts a setup.

use super::{Failure, host, loaded, run_summary, wire};
use crate::daemon::Daemon;
use crate::setups::{self, Starting};
use crate::{redaction, runs};
use forge_proto::{
    SetupInfo, SetupLaterParams, SetupList, SetupListParams, SetupStartParams, SetupStarted,
    SetupState, code,
};
use forge_store::setups::State;
use std::collections::HashMap;
use std::sync::Arc;

/// `setup.list`: the bots that have a setup, those this Mac recorded first,
/// in the order they were added, then the rest in the factory's.
pub async fn list(daemon: &Daemon, p: SetupListParams) -> Result<SetupList, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let have = setups::with_setup(&loaded(&host)?.factory);
    let skills: HashMap<String, String> = have.iter().cloned().collect();
    let (stored, numbers) = host
        .store
        .read(move |c| {
            let stored = setups::stored(c, &have)?;
            let mut numbers = HashMap::new();
            for id in stored.iter().filter_map(|s| s.run_id.as_deref()) {
                if let Some(run) = forge_store::runs::get(c, id)? {
                    numbers.insert(id.to_string(), run.number);
                }
            }
            Ok((stored, numbers))
        })
        .await?;
    // `stored` holds only bots with a setup; one without is passed over.
    let mut list: Vec<SetupInfo> = stored
        .iter()
        .filter_map(|s| Some((s, skills.get(&s.bot)?)))
        .map(|(s, skill)| SetupInfo {
            bot: s.bot.clone(),
            skill: skill.clone(),
            state: match s.state {
                State::Waiting => SetupState::Waiting,
                State::Started => SetupState::Started,
                State::Done => SetupState::Done,
            },
            run: s
                .run_id
                .as_ref()
                .and_then(|id| numbers.get(id))
                .map(|&n| wire(n)),
        })
        .collect();
    for (bot, skill) in setups::with_setup(&loaded(&host)?.factory) {
        if stored.iter().all(|s| s.bot != bot) {
            list.push(SetupInfo {
                bot,
                skill,
                state: SetupState::Never,
                run: None,
            });
        }
    }
    Ok(SetupList { setups: list })
}

/// `setup.start`: `bot`'s setup run, in its chat, unless another bot's is
/// under way.
pub async fn start(daemon: &Arc<Daemon>, p: SetupStartParams) -> Result<SetupStarted, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let loaded = loaded(&host)?;
    let Some((bot, found)) = loaded.factory.bots.get_key_value(p.bot.as_str()) else {
        return Err(Failure::new(
            code::NOT_FOUND,
            format!(
                "the factory has no bot `{}`",
                forge_core::launch::shown(&p.bot)
            ),
        ));
    };
    let Some(setup) = &found.config.setup else {
        return Err(Failure::new(
            code::CONFLICT,
            format!("{bot} has no setup: its bot.toml has no [setup]"),
        ));
    };
    let starting = Starting {
        bot: bot.clone(),
        skill: setup.skill.clone(),
        run_id: daemon.ids.new_uuid().to_string(),
        notice_id: daemon.ids.new_uuid().to_string(),
        project: host.local.default_project(),
        you: daemon.me.handle(),
        secrets: redaction::for_factory(daemon, &host).await,
        loaded: Arc::clone(&loaded),
    };
    let run = host
        .write(daemon.now_ms(), move |tx| starting.start_in(tx))
        .await?;
    let summary = run_summary(&run);
    runs::spawn(Arc::clone(daemon), Arc::clone(&host), run);
    Ok(SetupStarted { run: summary })
}

/// `setup.later`: `bot`'s open setup put off; every setup, as they stand
/// now.
pub async fn later(daemon: &Daemon, p: SetupLaterParams) -> Result<SetupList, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let have = setups::with_setup(&loaded(&host)?.factory);
    let bot = p.bot.trim_start_matches('@').to_string();
    let notice = daemon.ids.new_uuid().to_string();
    host.write(daemon.now_ms(), move |tx| {
        setups::put_off(tx, &bot, &have, &notice)
    })
    .await?;
    list(daemon, SetupListParams { factory: p.factory }).await
}
