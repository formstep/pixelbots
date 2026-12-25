//! What `^c` stops (spec §17.3): one run, or all that's left of a roll call
//! (§6.2) once no other run goes on in its chat.

use crate::tui::app::{App, Effect, Request, Screen};
use crate::tui::roll_call;
use crate::tui::waiting::Item;
use forge_proto::RunStatus;

/// What `^c` stops now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::tui) enum Stops {
    Run(u64),
    /// Every run left of the open chat's roll calls.
    RollCall(Vec<u64>),
}

impl App {
    /// ^c: stop what [`App::to_stop`] names.
    pub(super) fn stop(&mut self) -> Vec<Effect> {
        let request = self.to_stop().map(|stops| match stops {
            Stops::Run(number) => Request::Cancel(number),
            Stops::RollCall(runs) => Request::StopRollCall(runs),
        });
        request.map(Effect::Request).into_iter().collect()
    }

    /// What ^c stops: the selected run on the factory page, the selected
    /// card's on the board, else the newest live run in the open chat or
    /// on the open card, or the roll call there when nothing else goes on.
    pub(in crate::tui) fn to_stop(&self) -> Option<Stops> {
        let run = match self.screen {
            Screen::Factory => {
                let selected = self.selected_run();
                selected.filter(|run| run.status.is_active())?.number
            }
            Screen::Board => match self.board.live_run() {
                Some(number) => number,
                None if self.card_page().is_some() => return self.to_stop_here(),
                None => return None,
            },
            Screen::Chat => return self.to_stop_here(),
            Screen::Waiting => match self.waiting_selected()? {
                Item::Starting(number) => number,
                _ => return None,
            },
            Screen::Quiet | Screen::Files | Screen::Settings | Screen::Memory => return None,
        };
        Some(Stops::Run(run))
    }

    fn to_stop_here(&self) -> Option<Stops> {
        let place = self.here();
        let mut here = self.runs.iter().filter(|r| r.channel == *place);
        let ordinary = here.find(|r| r.status.is_active() && !roll_call::is_of_one(r));
        if let Some(run) = ordinary {
            return Some(Stops::Run(run.number));
        }
        // Those that wait for their turn first, or one would begin in the
        // place of one that's stopped.
        let mut runs: Vec<_> = self.roll_call_here().collect();
        runs.sort_by_key(|run| run.status != RunStatus::Queued);
        let runs: Vec<u64> = runs.iter().map(|run| run.number).collect();
        (!runs.is_empty()).then_some(Stops::RollCall(runs))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::app::Msg;
    use crate::tui::keys::tests::{ctrl, hint_line, run, with_bots};
    use crate::tui::roll_call::tests::reads;

    #[test]
    fn ctrl_c_stops_the_live_run_here() {
        let mut app = App::default();
        app.update(Msg::Runs(vec![run(4, "all", RunStatus::Running)]));
        assert_eq!(ctrl(&mut app, 'c'), [Effect::Request(Request::Cancel(4))]);
    }

    #[test]
    fn ctrl_c_stops_all_of_a_roll_call_those_that_havent_begun_first() {
        use RunStatus::{Completed, Queued, Running};
        let mut app = with_bots();
        app.update(Msg::Runs(vec![
            reads(7, "qa", "ops", Running),
            reads(6, "lead", "all", Running),
            reads(5, "ops", "all", Queued),
            reads(4, "docs", "all", Queued),
            reads(3, "qa", "all", Completed),
            reads(2, "developer", "all", Running),
        ]));
        let line = hint_line(&app);
        assert!(line.contains("^c stop reading"), "{line}");
        let all = Request::StopRollCall(vec![5, 4, 6, 2]);
        assert_eq!(ctrl(&mut app, 'c'), [Effect::Request(all)]);
    }

    /// The ordinary run, though it's older, and queued or waiting for you;
    /// then the roll call.
    #[test]
    fn ctrl_c_stops_another_run_here_before_a_roll_call() {
        use RunStatus::{Cancelled, Completed, Queued, Running, Waiting};
        let mut app = with_bots();
        let with = |app: &mut App, channel: &str, status| {
            let ordinary = run(1, channel, status);
            let calls = reads(2, "lead", "all", Running);
            app.update(Msg::Runs(vec![calls, ordinary]));
        };
        for status in [Running, Queued, Waiting] {
            with(&mut app, "all", status);
            let line = hint_line(&app);
            assert!(line.contains("^c stop run"), "{status:?}: {line}");
            assert_eq!(ctrl(&mut app, 'c'), [Effect::Request(Request::Cancel(1))]);
        }
        for (channel, status) in [("all", Cancelled), ("all", Completed), ("ops", Running)] {
            with(&mut app, channel, status);
            let line = hint_line(&app);
            assert!(line.contains("^c stop reading"), "{status:?}: {line}");
            let calls = Request::StopRollCall(vec![2]);
            assert_eq!(ctrl(&mut app, 'c'), [Effect::Request(calls)]);
        }
        app.open("ops");
        assert_eq!(ctrl(&mut app, 'c'), [Effect::Request(Request::Cancel(1))]);
        app.open("@lead");
        assert_eq!(ctrl(&mut app, 'c'), [], "it reads elsewhere");
    }
}
