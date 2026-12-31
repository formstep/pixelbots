//! A run's `show_result` (ADR 70): whether its bot may read the pictures it
//! names, before one is opened.

use super::Agent;
use crate::permits;
use crate::tools::Outcome;
use crate::tools::results::{self, ShowResultArgs};
use forge_core::permissions::{Action, Verdict};
use forge_core::run::FileOp;

/// What a bot is told whose rules have you asked about each file it reads,
/// or let it read none.
const NOT_READ: &str = "Nothing was shown: your rules don't let you read files without the \
    person's yes, so no picture is taken from one. Say what's different and what you tried.";

impl Agent {
    pub(super) async fn show_result(&self, args: ShowResultArgs) -> Outcome {
        if args.has_pictures() {
            let rules = permits::for_run(&self.host, &self.loaded.factory, &self.run).await;
            let may = rules
                .map(|rules| rules.decide(Action::File(FileOp::Read)).verdict == Verdict::Allow);
            match may {
                Ok(true) => {}
                Ok(false) => return Outcome::refused(NOT_READ),
                Err(e) => {
                    tracing::error!(run = self.run.number, error = %e, "a run's rules can't be read");
                    return Outcome::refused("The result can't be shown now; Forge logged why.");
                }
            }
        }
        let (ws, secrets, run_id) = (
            self.workspace.clone(),
            self.secrets().await,
            self.run.id.clone(),
        );
        self.blocking(move || results::check(ws.as_ref(), run_id, &args, &secrets))
            .await
    }
}
