//! A run's calls about projects (ADR 50): a plan for one, or a change to
//! one, is only for a bot whose `bot.toml` says `projects = "ask"`, in a run
//! your own typed message started. Its proposal is the ask, so the call
//! itself asks nothing: it's worked out here and put in Waiting with its
//! result ([`crate::tools::asking::put`]).

use super::{Agent, Decided, Ready};
use crate::plans;
use crate::tools::asking::{Asking, PROJECT_NOT_ASKED, ToAsk, not_proposed};
use crate::tools::command::Check;
use crate::tools::{ProjectsCall, board, projects};
use forge_core::permissions::{Capability, ProjectsRule, RuleSet};
use forge_store::{StoreError, runs};

/// What a bot without the rule is told.
const NO_RULE: &str = "No rule lets this bot propose or change projects. Say in your reply what \
                       you'd propose. Nothing was proposed.";

impl Agent {
    /// Whether your own typed message started this run, to do what it says
    /// (ADR 15), as the store has it now.
    pub(super) async fn you_asked(&self) -> Result<bool, StoreError> {
        let run_id = self.run.id.clone();
        let read = move |c: &forge_store::Connection| match runs::get(c, &run_id)? {
            Some(run) => Ok(board::requester(c, &run)?.you_asked()),
            None => Ok(false),
        };
        self.host.store.read(read).await
    }

    /// Whether this run may propose projects and carry your words to any
    /// card: by its bot's rule, and as your own request.
    pub(super) async fn projects_are_open(&self, rules: &RuleSet) -> Result<bool, StoreError> {
        Ok(rules.projects == ProjectsRule::Ask && self.you_asked().await?)
    }

    /// Decide a call about projects: without the rule it's refused before
    /// anything of it is read, and so it is in a run that isn't your own
    /// request. Then what it proposes is worked out; the inner error is
    /// what the model is told.
    pub(super) async fn decide_projects(
        &self,
        call: &ProjectsCall,
        rules: &RuleSet,
    ) -> Result<Result<Decided, String>, StoreError> {
        let decided = |check, ready| Decided {
            stops: None,
            check,
            capability: Capability::Projects,
            target: call.target().to_string(),
            rule: None,
            source: None,
            ready,
        };
        let refused = |why: &str| Ok(Ok(decided(Check::Deny(why.into()), Ready::Refused)));
        if rules.projects != ProjectsRule::Ask {
            return refused(NO_RULE);
        }
        if !self.you_asked().await? {
            return refused(PROJECT_NOT_ASKED);
        }
        // A plan that brings a bot is held to all that a new bot is.
        if let ProjectsCall::Propose(plan) = call
            && !plan.new_bots.is_empty()
            && let Some(why) = self.no_bot_from_here(rules).await?
        {
            return refused(why);
        }
        let tainted = self.tainted().await?;
        Ok(self.proposing(call, tainted).await.map(|what| {
            let asks = ToAsk {
                what,
                by: self.proposer(),
            };
            decided(Check::Allow, Ready::Ask(Box::new(asks)))
        }))
    }

    /// What `call` proposes, checked and worked out as the factory is now.
    async fn proposing(&self, call: &ProjectsCall, tainted: bool) -> Result<Asking, String> {
        let secrets = self.factory_secrets().await;
        let by = self.run.bot.as_str();
        match call {
            ProjectsCall::Propose(args) => {
                let proposed = projects::plan(args, by, tainted, &secrets)?;
                let now = plans::work_out(&self.daemon, &self.host, proposed).await;
                Ok(Asking::Plan(now.map_err(not_proposed)?.plan))
            }
            ProjectsCall::Change(args) => {
                let all = self.host.projects();
                let change = projects::change(args, &all, by, tainted, &secrets)?;
                match plans::change_refused(&self.host, &change) {
                    Some(why) => Err(not_proposed(why)),
                    None => Ok(Asking::Change(change)),
                }
            }
        }
    }
}
