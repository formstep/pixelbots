//! A run's calls about bots (ADR 51): reading what one is told, a new one, or
//! new instructions for one there is. They're only for a bot whose `bot.toml`
//! says `bots = "ask"`, in a run your own typed message started; and nothing
//! is proposed once that run read something from outside. A proposal is the
//! ask itself, as a project's is ([`super::projects`]).

use super::{Agent, Decided, Ready};
use crate::new_bots;
use crate::retold;
use crate::tools::asking::{Asking, BOT_NOT_ASKED, BOT_TAINTED, ToAsk, not_proposed};
use crate::tools::bots::{
    self, BotArgs, NO_RULE, NO_RULE_TO_READ, NOT_ASKED_TO_READ, ReadBotArgs, RetoldArgs,
};
use crate::tools::command::Check;
use crate::tools::{BotProposal, BotsCall};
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
            Some(BOT_NOT_ASKED)
        } else if self.tainted().await? {
            Some(BOT_TAINTED)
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
        let ready = match call {
            BotsCall::Read(args) => self.decide_read(args, rules).await?,
            BotsCall::Propose(proposal) => self.decide_proposal(proposal, rules).await?,
        };
        Ok(ready.map(|(check, ready)| Decided {
            stops: None,
            check,
            capability: Capability::Bots,
            target: call.target().to_string(),
            rule: None,
            source: None,
            ready,
        }))
    }

    /// Your own factory's words, which taint nothing and widen nothing: a
    /// run that read something from outside may read them too.
    async fn decide_read(
        &self,
        args: &ReadBotArgs,
        rules: &RuleSet,
    ) -> Result<Result<(Check, Ready), String>, StoreError> {
        if rules.bots != BotsRule::Ask {
            return Ok(Ok(refused(NO_RULE_TO_READ)));
        }
        if !self.you_asked().await? {
            return Ok(Ok(refused(NOT_ASKED_TO_READ)));
        }
        let told = retold::told(&self.host, bots::named(&args.bot)).await;
        let secrets = self.factory_secrets().await;
        let shown = |text: String| Ready::Told(secrets.redact(&text).into_owned());
        Ok(told
            .map(|(_, text)| (Check::Allow, shown(text)))
            .map_err(|why| format!("Nothing was read: {why}.")))
    }

    async fn decide_proposal(
        &self,
        proposal: &BotProposal,
        rules: &RuleSet,
    ) -> Result<Result<(Check, Ready), String>, StoreError> {
        if let Some(why) = self.no_bot_from_here(rules).await? {
            return Ok(Ok(refused(why)));
        }
        let secrets = self.factory_secrets().await;
        let what = match proposal {
            BotProposal::New(args) => self.a_new_bot(args, &secrets),
            BotProposal::Change(args) => self.told_anew(args, &secrets).await,
        };
        let by = self.proposer();
        Ok(what
            .map(|what| (Check::Allow, Ready::Ask(Box::new(ToAsk { what, by }))))
            .map_err(not_proposed))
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

fn refused(why: &str) -> (Check, Ready) {
    (Check::Deny(why.into()), Ready::Refused)
}

#[cfg(test)]
mod tests {
    use super::super::tests::driven;
    use super::*;
    use forge_core::chat::Visibility;
    use forge_store::messages::{self, NewMessage};

    /// The gate's own check, without the one behind it that looks again as
    /// the ask is written (`tools::asking::put`): each of the three refuses
    /// by itself.
    #[tokio::test]
    async fn the_gate_itself_refuses_without_the_rule_unasked_and_after_reading_outside() {
        let (_home, agent) = driven().await;
        let set = async |sql: &'static str| {
            let write = move |tx: &mut forge_store::Tx<'_>| Ok(tx.conn().execute_batch(sql)?);
            agent.host.write(2, write).await.expect(sql);
        };
        let messages = |tx: &mut forge_store::Tx<'_>| {
            for (id, kind, trust) in [("yours", "you", "you"), ("shell", "shell", "external")] {
                let new = NewMessage {
                    id,
                    channel: "all",
                    author: kind,
                    author_kind: kind,
                    trust,
                    text: "a bot for the docs",
                    run_id: None,
                    reply: None,
                    visibility: Visibility::All,
                    approval: None,
                };
                messages::insert(tx, new)?;
            }
            Ok::<_, StoreError>(())
        };
        agent.host.write(2, messages).await.expect("written");
        set("UPDATE runs SET authorization = 'you_confirmed', trigger_message = 'yours'").await;
        let rule = RuleSet {
            bots: BotsRule::Ask,
            ..RuleSet::default()
        };
        let why = async |rules: &RuleSet| agent.no_bot_from_here(rules).await.expect("read");

        assert_eq!(why(&rule).await, None);
        assert_eq!(why(&RuleSet::default()).await, Some(NO_RULE));
        set("UPDATE runs SET trigger_message = 'shell'").await;
        assert_eq!(why(&rule).await, Some(BOT_NOT_ASKED));
        set("UPDATE runs SET trigger_message = 'yours', tainted = 1").await;
        assert_eq!(why(&rule).await, Some(BOT_TAINTED));
    }
}
