//! Your `@all` while it goes on (spec §6.2): which runs are of a roll call,
//! and which bots still read for one in the open channel. How the chat says
//! it is the view's; what `^c` does with it is `keys::stops`'s.

use super::app::App;
use forge_proto::{BotInfo, BotStatus, RunStatus, RunSummary};
use std::collections::HashSet;

/// Whether `run` only reads, for your `@all`.
pub(super) fn is_of_one(run: &RunSummary) -> bool {
    run.mode == "roll_call"
}

impl App {
    /// The runs of the roll calls here that haven't ended, the newest
    /// first.
    pub(super) fn roll_call_here(&self) -> impl Iterator<Item = &RunSummary> {
        let place = self.here();
        let here = move |run: &&RunSummary| run.channel == *place && run.status.is_active();
        self.runs.iter().filter(here).filter(|run| is_of_one(run))
    }

    /// How many bots haven't finished reading for your `@all` in the open
    /// channel: each once, however often you asked.
    pub(super) fn readers_here(&self) -> usize {
        let bots: HashSet<&str> = self.roll_call_here().map(|run| run.bot.as_str()).collect();
        bots.len()
    }

    /// Whether `bot` is at work, and only for a roll call: its status says
    /// nothing of that.
    pub(super) fn only_reads(&self, bot: &BotInfo) -> bool {
        let reads = |run: &RunSummary| {
            run.bot == bot.id && run.status == RunStatus::Running && is_of_one(run)
        };
        bot.status != BotStatus::Running && self.runs.iter().any(reads)
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::tui::app::Msg;
    use crate::tui::keys::tests::run;

    /// Run `number`, in which `bot` reads for an `@all` in `channel`.
    pub fn reads(number: u64, bot: &str, channel: &str, status: RunStatus) -> RunSummary {
        RunSummary {
            bot: bot.into(),
            mode: "roll_call".into(),
            ..run(number, channel, status)
        }
    }

    #[test]
    fn a_bot_is_counted_once_over_the_roll_calls_of_the_open_channel() {
        use RunStatus::{Cancelled, Completed, Failed, Queued, Running};
        let mut app = App::default();
        app.update(Msg::Runs(vec![
            reads(9, "lead", "ops", Running),
            reads(8, "qa", "all", Queued),
            reads(7, "lead", "all", Queued),
            run(6, "all", Running),
            reads(5, "designer", "all", Failed),
            reads(4, "ops", "all", Cancelled),
            reads(3, "reviewer", "all", Completed),
            reads(2, "docs", "all", Running),
            reads(1, "lead", "all", Running),
        ]));
        assert_eq!(app.readers_here(), 3, "docs, lead and qa");
        app.open("ops");
        assert_eq!(app.readers_here(), 1, "lead");
        app.open("@lead");
        assert_eq!(app.readers_here(), 0);
    }
}
