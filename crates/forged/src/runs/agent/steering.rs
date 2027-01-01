//! `forge browser chrome …` (ADR 43): what a bot does in a tab of its run's
//! own in your Chrome, on the sites you listed in the Pixelbots extension, and acts on
//! only where you switched that on.

use super::Agent;
use crate::browser::shown;
use crate::reader::Reach;
use crate::tools::Outcome;
use crate::tools::command::browser::taints;
use forge_core::browser::ChromeCommand;
use forge_store::StoreError;
use std::collections::BTreeSet;
use std::time::Duration;

/// The most characters one step gives a bot.
const MAX_TEXT: usize = 40_000;

impl Agent {
    /// Take one step, for at most the run's tool time. Every page it reached
    /// taints the run with the result, one it didn't wait for to the end too.
    /// `yours` is how far your answer to this very step lets it go.
    pub(super) async fn steer(&self, command: &ChromeCommand, yours: Reach) -> Outcome {
        let ChromeCommand::Step(step) = command else {
            self.daemon.reader.leave(&self.run.id);
            return Outcome::done("Closed.", None);
        };
        let reach = match may_reach(self.tainted().await, yours) {
            Ok(reach) => reach,
            Err(why) => return Outcome::refused(why),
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

/// How far a step may lead. Without your yes to it (`Reach::SwitchedOn`), a run
/// that has read untrusted content gets nowhere but to sites you switched on.
fn may_reach(tainted: Result<bool, StoreError>, yours: Reach) -> Result<Reach, String> {
    match tainted {
        Ok(true) => Ok(yours),
        Ok(false) => Ok(Reach::Listed),
        Err(e) => Err(format!("Forge can't tell what this run read: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_goes_further_only_when_its_clean_or_you_said_yes() {
        for (tainted, yours, reach) in [
            (true, Reach::SwitchedOn, Reach::SwitchedOn),
            (true, Reach::Listed, Reach::Listed),
            (false, Reach::SwitchedOn, Reach::Listed),
        ] {
            assert_eq!(may_reach(Ok(tainted), yours), Ok(reach), "{tainted}");
        }
    }

    /// One Forge knows nothing of isn't taken for a clean one, nor asked about.
    #[test]
    fn a_step_isnt_taken_while_forge_cant_tell_what_the_run_read() {
        for yours in [Reach::SwitchedOn, Reach::Listed] {
            let why = may_reach(Err(StoreError::NotFound("run".into())), yours).unwrap_err();
            assert!(
                why.starts_with("Forge can't tell what this run read"),
                "{why}"
            );
        }
    }
}
