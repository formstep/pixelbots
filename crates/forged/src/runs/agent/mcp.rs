//! A run's calls of MCP servers' tools (spec §11): offered only as you
//! OK'd them, decided by the bot's rule for the tool, asked about each time
//! once the run has read untrusted content (spec §16.1), and refused if the
//! server now lists another version than the one offered.

use super::{Agent, Decided, Ready};
use crate::asks::{self, Asking};
use crate::mcp::ServerError;
use crate::tools::command::Check;
use crate::tools::mcp::{McpCall, Offered};
use crate::tools::{self, Outcome};
use forge_core::approval::{AskTarget, Keep};
use forge_core::config::McpServer;
use forge_core::ids::Slug;
use forge_core::permissions::{Capability, Mode, RuleSet, RuleSource, Verdict};
use forge_core::redact::Redactor;
use forge_core::run::RunMode;
use forge_store::StoreError;
use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::time::Duration;

/// What a call is answered with once its run is stopped.
const STOPPED: &str = "The run was stopped; the call was dropped.";

impl Agent {
    /// The tools of the factory's MCP servers the run may call by name:
    /// the versions you OK'd, of each server as its entry is now.
    pub(super) async fn offered(&self) -> Result<Vec<Offered>, StoreError> {
        let servers: Vec<McpServer> = self.loaded.factory.mcp.values().cloned().collect();
        if servers.is_empty() {
            return Ok(Vec::new());
        }
        let stored = self
            .host
            .store
            .read(move |c| {
                servers
                    .into_iter()
                    .map(|s| Ok((crate::mcp::trust::offered(c, &s)?, s)))
                    .collect::<Result<Vec<_>, StoreError>>()
            })
            .await?;
        Ok(stored
            .into_iter()
            .flat_map(|(tools, server)| {
                tools
                    .into_iter()
                    .filter_map(move |t| Offered::new(&server, &t.name, &t.hash, &t.json))
            })
            .collect())
    }

    /// What the run is told of the servers its bot's file lets it use and
    /// offers it nothing of, after its instructions; empty if there are
    /// none. Without this a bot can only guess why, and tries a tool's name
    /// as a command. It's Forge's words alone: what a server says went
    /// wrong isn't for the model.
    pub(in crate::runs) async fn without_tools(&self) -> Result<String, StoreError> {
        let Ok(bot) = self.bot() else {
            return Ok(String::new());
        };
        let used: BTreeSet<&Slug> = bot
            .config
            .permissions
            .mcp
            .iter()
            .filter(|r| r.mode != Mode::Never && self.loaded.factory.mcp.contains_key(&r.server))
            .map(|r| &r.server)
            .collect();
        // A run that answers a question is offered no server's tools.
        if used.is_empty() || self.run.mode == RunMode::Question {
            return Ok(String::new());
        }
        let offered = self.offered().await?;
        let mut told = String::new();
        for id in used {
            if offered.iter().any(|o| o.server.id == *id) {
                continue;
            }
            let _ = write!(
                told,
                "\n\nYou have no tools of the MCP server `{id}` in this run: Forge couldn't list \
                 them, or the person hasn't OK'd them. They aren't commands either. If the work \
                 needs them, say so in your answer, and that `forge mcp test {id}` tells the \
                 person why."
            );
        }
        Ok(told)
    }

    /// Ask you about the servers you haven't OK'd as they are now: a run
    /// is offered their tools once you OK them and then their tools.
    pub(super) async fn ask_new_servers(&self) -> Result<(), StoreError> {
        let servers: Vec<McpServer> = self.loaded.factory.mcp.values().cloned().collect();
        crate::mcp::trust::ask_new(&self.daemon, &self.host, &servers).await
    }

    /// Decide a call of an MCP server's tool: a `never` refuses it first;
    /// then the server must list the version offered, or it's refused
    /// before any ask (the inner error, for the model) and the new one is
    /// asked about; then the rule allows it or asks, and a run that read
    /// untrusted content asks each time.
    pub(super) async fn decide_mcp(
        &self,
        call: &McpCall,
        rules: &RuleSet,
    ) -> Result<Result<Decided, String>, StoreError> {
        let target = call.target();
        let decision = rules.decide_tool(call.server.id.as_str(), &call.tool);
        let check = match decision.verdict {
            Verdict::Deny => Check::Deny(format!(
                "This bot may never call `{target}` (set in {}).",
                decision.source.map_or("its rules", RuleSource::place)
            )),
            verdict => {
                if let Err(why) = Box::pin(self.as_offered(call)).await {
                    return Ok(Err(why));
                }
                if verdict == Verdict::Allow && !self.tainted().await? {
                    Check::Allow
                } else {
                    Check::Ask(vec![target.clone()])
                }
            }
        };
        Ok(Ok(Decided {
            stops: None,
            check,
            capability: Capability::Mcp,
            target,
            rule: None,
            source: decision.source,
            ready: Ready::Mcp(call.clone()),
        }))
    }

    /// Whether the server lists the tool as it was offered. Listing it
    /// asks you about a version you haven't OK'd; stopping the run drops it.
    async fn as_offered(&self, call: &McpCall) -> Result<(), String> {
        let listing = crate::mcp::tools(&self.daemon, &self.host, &call.server, Some(&self.run.id));
        let listed = tokio::select! {
            listed = listing => listed,
            () = self.control.cancelled() => return Err(STOPPED.into()),
        };
        let listed = listed.map_err(|e| match e {
            // What went wrong is the server's to say: not for the
            // model of a run it hasn't tainted.
            ServerError::Mcp(..) => {
                tracing::warn!(run = self.run.number, error = %e, "an MCP server wasn't listed");
                format!(
                    "`{}` can't be called: the MCP server `{}` can't be reached now \
                         (`forge mcp test {}` says why).",
                    call.target(),
                    call.server.id,
                    call.server.id
                )
            }
            e => format!("`{}` can't be called: {e}.", call.target()),
        })?;
        match listed.iter().find(|t| t.name == call.tool) {
            Some(tool) if tool.hash == call.hash => Ok(()),
            Some(_) => Err(format!(
                "Not called: the MCP server `{}` now describes `{}` differently from the \
                 version offered to you, and you may call it only once that version is OK'd.",
                call.server.id, call.tool
            )),
            None => Err(format!(
                "Not called: the MCP server `{}` doesn't list `{}` any more.",
                call.server.id, call.tool
            )),
        }
    }

    /// Call the tool, on the run's own instance of a server that keeps
    /// state, for at most the run's tool time; stopping the run drops the
    /// call. Whatever the server says, a failure too, taints the run.
    pub(super) async fn call_mcp(&self, call: McpCall) -> Outcome {
        let target = call.target();
        let server = &call.server;
        let instance = crate::mcp::instance(&self.host, server, Some(&self.run.id));
        let fence = self.daemon.mcp.fence(&instance);
        let transport = match crate::mcp::transport(&self.daemon, &self.host, server).await {
            Ok(transport) => transport,
            Err(e) => return Outcome::refused(format!("`{target}` can't be called: {e}.")),
        };
        let limit = Duration::from_millis(self.budget.limits.tool_timeout_ms);
        let called = self.daemon.mcp.call(
            &instance,
            &transport,
            fence,
            &call.tool,
            call.arguments,
            limit,
        );
        let called = tokio::select! {
            called = called => called,
            () = self.control.cancelled() => {
                return Outcome::refused(STOPPED);
            }
        };
        match called {
            Ok(called) => tools::mcp::outcome(&call.server.id, called, &self.secrets().await),
            Err(e) => {
                let why = crate::mcp::said(&self.daemon, &e);
                let mut outcome = Outcome::refused(format!("`{target}` failed: {why}"));
                outcome.taints = vec![format!("an error from the MCP server {}", call.server.id)];
                outcome
            }
        }
    }
}

/// What an ask about a call of an MCP server's tool shows, and what an
/// `always` answer would keep: a rule for the tool. Its arguments are
/// shown whole, as a command line is: an OK covers all of them.
pub(super) fn asked(call: &McpCall, rules: &RuleSet, secrets: &Redactor) -> (AskTarget, Keep) {
    (
        AskTarget::Tool {
            server: call.server.id.to_string(),
            tool: call.tool.clone(),
            arguments: asks::shown::arguments(&call.arguments_json(), secrets),
        },
        asks::keepable(
            Asking::Tool {
                server: call.server.id.as_str(),
                tool: &call.tool,
            },
            rules,
            secrets,
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Map, Value};

    #[test]
    fn a_calls_ask_shows_its_arguments_whole_without_secrets() {
        let mut arguments = Map::new();
        // Keys come out in order: a long first one can't push the rest out.
        arguments.insert("a_padding".into(), Value::String("x".repeat(5000)));
        arguments.insert("repo".into(), Value::String("acme/private".into()));
        arguments.insert(
            "token".into(),
            Value::String("s3cr3t-value-of-forge".into()),
        );
        let call = McpCall {
            server: McpServer {
                id: Slug::new("github").expect("a slug"),
                reach: forge_core::config::Reach::Url {
                    url: "https://github.example/mcp".into(),
                    auth: forge_core::config::Auth::None,
                },
                env: Vec::new(),
                instances: forge_core::config::Instances::Shared,
            },
            tool: "push".into(),
            hash: "h".into(),
            arguments,
        };
        let secrets = Redactor::new(["s3cr3t-value-of-forge".to_string()]);
        let (target, _) = asked(&call, &RuleSet::default(), &secrets);
        let AskTarget::Tool { arguments, .. } = target else {
            panic!("a tool ask: {target:?}");
        };
        assert!(
            arguments.contains("\"repo\":\"acme/private\""),
            "{arguments}"
        );
        assert!(
            arguments.contains("\"token\":\"[redacted]\""),
            "{arguments}"
        );
        assert!(!arguments.contains("s3cr3t"), "{arguments}");
    }
}
