//! `forge browser chrome …` (ADR 43): what a bot does in a tab of its run's
//! own in your Chrome, on the sites you listed in Forge Reader, and acts on
//! only where you switched that on.

use super::Agent;
use crate::browser::shown;
use crate::reader::Reach;
use crate::tools::Outcome;
use crate::tools::command::browser::taints;
use forge_core::browser::ChromeCommand;
use std::collections::BTreeSet;
use std::time::Duration;

/// The most characters one step gives a bot.
const MAX_TEXT: usize = 40_000;

impl Agent {
    /// Take one step, for at most the run's tool time. Every page it reached
    /// taints the run with the result, one it didn't wait for to the end too.
    pub(super) async fn steer(&self, command: &ChromeCommand, answered: bool) -> Outcome {
        let ChromeCommand::Step(step) = command else {
            self.daemon.reader.leave(&self.run.id);
            return Outcome::done("Closed.", None);
        };
        let reach = match self.tainted().await {
            // It wasn't asked about, as the site was switched on. You may
            // switch it off before the step's turn comes.
            Ok(true) if !answered => Reach::SwitchedOn,
            Ok(_) => Reach::Listed,
            Err(e) => return Outcome::refused(format!("Forge can't tell what this run read: {e}")),
        };
        let secrets = self.secrets().await;
        let limit = Duration::from_millis(self.budget.limits.tool_timeout_ms);
        let mut outside = BTreeSet::new();
        let taken = self
            .daemon
            .reader
            .step(&self.run.id, step, reach, &mut outside);
        let stepped = tokio::select! {
            stepped = taken => stepped.map_err(|why| format!("Not done: {why}.")),
            () = self.control.cancelled() => Err("Stopped.".to_string()),
            () = tokio::time::sleep(limit) => {
                Err(format!("Chrome didn't finish within {} s.", limit.as_secs()))
            }
        };
        let mut outcome = match stepped {
            Ok(stepped) => Outcome::done(shown(&stepped.said(step), &secrets, MAX_TEXT), None),
            Err(why) => Outcome::refused(shown(&why, &secrets, MAX_TEXT)),
        };
        outcome.taints = taints(&outside, &secrets);
        outcome
    }
}
