//! Commands Forge itself runs in a worktree, to read how they ended and
//! never a bot's word: a workflow's checks ([`crate::workflows`]) and those
//! a card's work has to pass before it comes in ([`crate::copies`]).
//!
//! The commands are yours or your team's, but what they run is the bots'
//! code: they get no secret, no Git hook and no more than [`Reach`] says,
//! each within the factory's `tool_timeout`. What's in the worktree before
//! and after is the caller's.

use crate::daemon::Daemon;
use crate::host::FactoryHost;
use crate::platform::login_env;
use crate::platform::sandbox::Sandbox;
use crate::runner::{self, Ending};
use crate::tools::{self, CommandArgs};
use crate::workspace::Workspace;
use crate::worktrees;
use forge_core::budget::Limits;
use forge_core::permissions::Hooks;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

/// What a check's command said, kept: the end of it, where a test run says
/// what failed.
const MOST_SAID: usize = 8_000;

/// How far the commands reach.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    /// Into the worktree alone, as a sandboxed bot's.
    Worktree,
    /// As far as those of a bot that isn't sandboxed.
    Mac,
}

/// Where commands are run, and with what.
#[derive(Debug, Clone, Copy)]
pub struct Checking<'a> {
    pub daemon: &'a Daemon,
    pub host: &'a FactoryHost,
    /// The worktree.
    pub top: &'a Path,
    pub reach: Reach,
    /// Variables of your login environment they're given beside the usual.
    pub env: &'a [String],
    /// What the names of the snapshots saved around their Git commands
    /// start with.
    pub snapshots: &'a str,
    pub stop: &'a CancellationToken,
}

/// How commands ran on the worktree as it was.
#[derive(Debug)]
pub enum Ran {
    /// Each exited 0.
    Passed,
    /// One didn't, and the rest weren't run.
    Unpassed(Unpassed),
    /// They couldn't be run, and why: the check can't be done.
    Unrun(String),
}

/// How the first command that didn't pass ended.
#[derive(Debug)]
pub struct Unpassed {
    /// How it ended; `None` if it couldn't start.
    pub ending: Option<Ending>,
    /// What it said, as a model would be told it.
    pub said: String,
    /// What of that it printed itself.
    pub printed: String,
}

impl Checking<'_> {
    /// Run `commands` in order on the worktree as it is, until one doesn't
    /// pass, then take out what they planted. `pass` tells this time's
    /// snapshots from another's.
    ///
    /// The error is what they planted that couldn't be taken out: forged's
    /// git mustn't run in the worktree then, which is left as it is, and
    /// the check can't be done.
    pub async fn ran(&self, commands: &[String], pass: &str) -> Result<Ran, String> {
        let (daemon, host) = (self.daemon, self.host);
        let folder = worktrees::folder(daemon, host);
        let ws = match Workspace::worktree(self.top, &folder, &host.path, &daemon.cfg.data_dir) {
            Ok(ws) => ws,
            Err(e) => return Ok(Ran::Unrun(format!("its worktree can't be used: {e}"))),
        };
        if self.reach == Reach::Mac {
            return Ok(self.each(commands, &ws, None, pass).await);
        }
        let folders: Vec<_> = host.local.folders().into_iter().map(|f| f.path).collect();
        let sandbox = match ws.sandbox(&folders) {
            Ok(sandbox) => sandbox,
            Err(e) => {
                return Ok(Ran::Unrun(format!(
                    "its commands can't run in a sandbox: {e}"
                )));
            }
        };
        // What the commands plant is taken out against what was there
        // before the first, even if a process of one outlived it.
        let plants = sandbox.plants();
        let sandbox = sandbox.keeping(Arc::clone(&plants));
        let ran = self.each(commands, &ws, Some(sandbox), pass).await;
        match runner::take_out(Some(&plants)).await {
            Some(Err(told)) => Err(format!("its worktree can't be put back: {told}")),
            _ => Ok(ran),
        }
    }

    /// Run each command in `ws`, in `sandbox` if there's one, until one
    /// doesn't pass.
    async fn each(
        &self,
        commands: &[String],
        ws: &Workspace,
        sandbox: Option<Sandbox>,
        pass: &str,
    ) -> Ran {
        let (daemon, host) = (self.daemon, self.host);
        let loaded = match host.loaded() {
            Ok(loaded) => loaded,
            Err(e) => return Ran::Unrun(format!("the factory can't be read: {e}")),
        };
        let timeout = Duration::from_millis(Limits::check_timeout_ms(&loaded.factory));
        let secrets = crate::redaction::for_factory(daemon, host).await;
        let env = login_env::for_command(&*daemon.login_env().await, self.env);
        for (i, command) in commands.iter().enumerate() {
            let args = CommandArgs {
                command: command.clone(),
                reason: None,
                cwd: None,
            };
            let prepared = match tools::command::prepare(&args, ws, &secrets) {
                Ok((prepared, None)) => prepared,
                Ok((_, Some(_))) => {
                    return Ran::Unrun(format!(
                        "`{command}` drives the browser, which a check can't"
                    ));
                }
                // The line is yours or the team's, not a bot's.
                Err(said) => return Ran::Unrun(said),
            };
            let cx = tools::command::Context {
                workspace: ws,
                env: env.clone(),
                sandbox: sandbox.clone(),
                timeout,
                stop: self.stop.clone(),
                hooks: Hooks::Off,
                snapshot_prefix: format!("{}{pass}-{i}", self.snapshots),
                secrets: secrets.clone(),
                granted: Vec::new(),
            };
            return Ran::Unpassed(match tools::command::ran(&prepared, cx).await {
                Ok(ran) if ran.ending == Ending::Exited(0) => continue,
                Ok(ran) => Unpassed {
                    ending: Some(ran.ending),
                    said: ran.outcome.text,
                    printed: ran.printed,
                },
                Err(refused) => Unpassed {
                    ending: None,
                    said: refused.text,
                    printed: String::new(),
                },
            });
        }
        Ran::Passed
    }
}

/// The last [`MOST_SAID`] bytes of `text`, cut where a character starts.
pub fn end_of(text: &str) -> String {
    let mut from = text.len().saturating_sub(MOST_SAID);
    while !text.is_char_boundary(from) {
        from += 1;
    }
    let cut = if from > 0 { "…\n" } else { "" };
    format!("{cut}{}", &text[from..])
}
