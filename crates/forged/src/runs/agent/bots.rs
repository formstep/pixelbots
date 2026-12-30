//! A run's calls about bots (ADR 51): reading what one is told, a new one, or
//! new instructions for one there is. They're only for a bot whose `bot.toml`
//! says `bots = "ask"`, in a run your own typed message started; and nothing
//! is proposed once that run read something from outside. A proposal is the
//! ask itself, as a project's is ([`super::projects`]).

use super::{Agent, Decided, Ready};
use crate::new_bots;
use crate::retold;
use crate::tools::BotsCall;
use crate::tools::bots::{self, BotArgs, NO_RULE, NOT_ASKED, RetoldArgs, TAINTED};
use crate::tools::command::Check;
use crate::tools::projects::{Asking, ToAsk};
use forge_core::Slug;
use forge_core::approval::{BotChangeAsk, NewBotAsk, Was};
use forge_core::permissions::{BotsRule, Capability, RuleSet};
use forge_core::redact::Redactor;
use forge_store::StoreError;

impl Agent {
    /// Whether this run is offered the calls about bots: by its bot's rule,
    /// and as your own request.
    pub(super) async fn bots_are_open(&self, rules: &RuleSet) -> Result<bool, StoreError> {
        Ok(rules.bots == BotsRule::Ask && self.you_asked().await?)
    }

    /// Why this run proposes no bot, if it doesn't: without the rule, in a
    /// run that isn't your own request, and after reading from outside.
    pub(super) async fn no_bot_from_here(
        &self,
        rules: &RuleSet,
    ) -> Result<Option<&'static str>, StoreError> {
        Ok(if rules.bots != BotsRule::Ask {
            Some(NO_RULE)
        } else if !self.you_asked().await? {
            Some(NOT_ASKED)
        } else if self.tainted().await? {
            Some(TAINTED)
        } else {
            None
        })
    }

    /// Decide a call about bots: refused before anything of it is read, or
    /// worked out. The inner error is what the model is told.
    pub(super) async fn decide_bots(
        &self,
        call: &BotsCall,
        rules: &RuleSet,
    ) -> Result<Result<Decided, String>, StoreError> {
        let decided = |check, ready| Decided {
            stops: None,
            check,
            capability: Capability::Bots,
            target: call.target().to_string(),
            rule: None,
            source: None,
            ready,
        };
        if let BotsCall::Read(_) = call
            && self.bots_are_open(rules).await?
        {
            // Your own factory's words, which taint nothing and widen nothing.
            let told = retold::told(&self.host, call.target()).await;
            let secrets = self.factory_secrets().await;
            let shown = |text: String| Ready::Told(secrets.redact(&text).into_owned());
            return Ok(told
                .map(|(_, text)| decided(Check::Allow, shown(text)))
                .map_err(|why| format!("Nothing was read: {why}.")));
        }
        if let Some(why) = self.no_bot_from_here(rules).await? {
            return Ok(Ok(decided(Check::Deny(why.into()), Ready::Projects(None))));
        }
        let secrets = self.factory_secrets().await;
        let what = match call {
            BotsCall::Propose(args) => self.a_new_bot(args, &secrets),
            BotsCall::Change(args) => self.told_anew(args, &secrets).await,
            BotsCall::Read(_) => Err("it's only read".into()),
        };
        Ok(what
            .map(|what| {
                let asks = ToAsk {
                    what,
                    by: self.proposer(),
                };
                decided(Check::Allow, Ready::Projects(Some(Box::new(asks))))
            })
            .map_err(|why| format!("Nothing was proposed: {why}.")))
    }

    fn a_new_bot(&self, args: &BotArgs, secrets: &Redactor) -> Result<Asking, String> {
        let bot = bots::new(args, secrets)?;
        let loaded = crate::plans::in_use(&self.host)?;
        new_bots::joined(
            &self.daemon,
            &self.host,
            &loaded,
            std::slice::from_ref(&bot),
        )?;
        Ok(Asking::NewBot(NewBotAsk {
            by: self.run.bot.clone(),
            bot,
        }))
    }

    async fn told_anew(&self, args: &RetoldArgs, secrets: &Redactor) -> Result<Asking, String> {
        let now = bots::retold(&args.instructions, secrets)?;
        let bot = bots::named(&args.bot);
        let (file, was) = retold::told(&self.host, bot).await?;
        let instructions = Was { was, now };
        retold::shows_whole(&instructions, secrets)?;
        Ok(Asking::BotChange(BotChangeAsk {
            by: self.run.bot.clone(),
            bot: Slug::new(bot).map_err(|e| e.to_string())?,
            file,
            instructions,
            again: false,
        }))
    }
}
