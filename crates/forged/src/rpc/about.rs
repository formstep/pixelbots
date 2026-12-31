//! `bot.about`: what a bot is told and what it may do, for you to read (spec
//! §5.1). Yours alone, on this Mac. Nothing here changes a bot: that's done by
//! asking one (ADR 38).

use super::factory_edit::blocking;
use super::{Failure, host};
use crate::daemon::Daemon;
use crate::redaction;
use crate::tools::skills;
use forge_core::config::{after_front_matter, grant_said, said};
use forge_core::permissions::Mode;
use forge_proto::{BotAbout, BotAboutParams, RuleAbout, RuleMode, SkillAbout};

pub async fn bot(daemon: &Daemon, p: BotAboutParams) -> Result<BotAbout, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let loaded = host.loaded().map_err(Failure::conflict)?;
    let bots = &loaded.factory.bots;
    let bot = bots
        .get(p.bot.as_str())
        .ok_or_else(|| Failure::not_found(format!("there's no bot `{}`", p.bot)))?;
    let secrets = redaction::for_factory(daemon, &host).await;
    let without = |text: &str| secrets.redact(text).into_owned();
    let (root, its) = (host.path.clone(), bot.skills.clone());
    let texts = blocking("a skill", move || {
        Ok(its
            .iter()
            .map(|skill| skills::whole(&root, skill))
            .collect::<Vec<_>>())
    })
    .await?;
    let skills = bot
        .skills
        .iter()
        .zip(texts)
        .map(|(skill, text)| SkillAbout {
            id: skill.id.to_string(),
            description: without(&skill.description),
            text: text.map(|text| without(after_front_matter(&text))),
        });
    let config = &bot.config;
    let rules = said(&config.permissions).into_iter().map(|s| (s, false));
    let yours = host.local.grants(&config.bot.id);
    let rules = rules.chain(yours.iter().map(|grant| (grant_said(grant), true)));
    let policies = loaded.factory.policies.iter();
    let policies = policies.filter(|(_, p)| p.bots.is_empty() || p.bots.contains(&config.bot.id));
    Ok(BotAbout {
        told: without(&bot.system_prompt),
        model: config.model.model.clone(),
        skills: skills.collect(),
        rules: rules
            .map(|(said, by_you)| RuleAbout {
                mode: match said.mode {
                    Mode::Always => RuleMode::Always,
                    Mode::Ask => RuleMode::Ask,
                    Mode::Never => RuleMode::Never,
                },
                what: without(&said.what),
                is_command: said.is_command,
                by_you,
            })
            .collect(),
        policies: policies
            .map(|(name, policy)| match policy.description.trim() {
                "" => name.clone(),
                says => without(says),
            })
            .collect(),
    })
}
