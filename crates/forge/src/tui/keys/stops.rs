//! What `^c` stops (spec §17.3): one run, or all that's left of a roll call
//! (§6.2) once no other run goes on in its chat.

use crate::tui::app::{App, Effect, Request, Screen};
use crate::tui::board::BoardCall;
use crate::tui::project::Right;
use crate::tui::roll_call;
use crate::tui::waiting::Item;
use forge_proto::{BotStatus, LEAD_CHAT, RunStatus};

/// What `^c` stops now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::tui) enum Stops {
    Run(u64),
    /// Every run left of the open chat's roll calls.
    RollCall(Vec<u64>),
    /// This card's work, on its way into your branch: your yes doesn't count
    /// any more.
    ComingIn(u64),
}

impl App {
    /// ^c: stop what [`App::to_stop`] names.
    pub(super) fn stop(&mut self) -> Vec<Effect> {
        let Some(stops) = self.to_stop() else {
            return Vec::new();
        };
        let in_a_chat = match self.right() {
            // What goes on with it is in view.
            Some(Right::Card(_)) => false,
            Some(Right::Chat) | None => self.screen == Screen::Chat,
        };
        if in_a_chat && let Stops::Run(number) = &stops {
            self.stopping = Some((*number, self.current.clone()));
        }
        let request = match stops {
            Stops::Run(number) => Request::Cancel(number),
            Stops::RollCall(runs) => Request::StopRollCall(runs),
            // Pressed twice, the second doesn't stop what's behind it.
            Stops::ComingIn(_) if self.board.awaiting => return Vec::new(),
            Stops::ComingIn(card) => {
                self.board.awaiting = true;
                Request::Board(BoardCall::TakeBack(card))
            }
        };
        vec![Effect::Request(request)]
    }

    /// Once the run you stopped from a chat has: which bots are still at
    /// work on a card there, as `^c` stops none of those. Nothing if none
    /// is, or if it ended by itself before the stop came.
    pub(super) fn say_who_goes_on(&mut self) {
        let Some((number, chat)) = self.stopping.take() else {
            return;
        };
        let run = self.runs.iter().find(|run| run.number == number);
        let status = run.map(|run| run.status);
        if status.is_some_and(RunStatus::is_active) {
            self.stopping = Some((number, chat));
            return;
        }
        let working = self.working_in(&chat);
        if status == Some(RunStatus::Cancelled) && !working.is_empty() {
            self.note_in(chat, &format!("Stopped here. {working}."));
        }
    }

    /// The bots at work on a card of the project `chat`, or in the lead's chat
    /// on any, or in another bot's that bot: `developer is still on #83, qa
    /// on #84`.
    fn working_in(&self, chat: &str) -> String {
        let bots = self.bots.iter().filter_map(|bot| {
            let card = bot.card.filter(|_| bot.status == BotStatus::Running)?;
            let here = match chat.strip_prefix('@') {
                Some(id) => bot.id == id,
                None => chat == LEAD_CHAT || self.board.project_of(card) == Some(chat),
            };
            here.then(|| (self.shown_as(&bot.id), card))
        });
        let said = bots.enumerate().map(|(at, (bot, card))| match at {
            0 => format!("{bot} is still on #{card}"),
            _ => format!("{bot} on #{card}"),
        });
        said.collect::<Vec<_>>().join(", ")
    }

    /// What ^c stops: the selected run on the factory page, the work of the
    /// card that's lit or selected on its way in, or else its run, else
    /// the newest live run in the open chat or on the open card, or the roll
    /// call there when nothing else goes on.
    pub(in crate::tui) fn to_stop(&self) -> Option<Stops> {
        let run = match self.screen {
            Screen::Factory => {
                let selected = self.selected_run();
                selected.filter(|run| run.status.is_active())?.number
            }
            Screen::Chat => {
                let on_card = match self.right() {
                    Some(Right::Card(_)) => self.to_stop_on_card(),
                    Some(Right::Chat) | None => None,
                };
                return on_card.or_else(|| self.to_stop_here());
            }
            Screen::Board => return self.to_stop_on_card(),
            Screen::Waiting => match self.waiting_selected()? {
                Item::Starting(number) => number,
                _ => return None,
            },
            Screen::Projects | Screen::Files | Screen::Settings | Screen::Memory => return None,
        };
        Some(Stops::Run(run))
    }

    /// What `^c` stops of the lit or selected card's work: its way in comes
    /// before its run.
    fn to_stop_on_card(&self) -> Option<Stops> {
        let coming = self.board.coming().map(Stops::ComingIn);
        coming.or_else(|| self.board.live_run().map(Stops::Run))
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
    use crate::tui::app::{Focus, Msg};
    use crate::tui::keys::tests::{ctrl, hint_line, run, with_bots};
    use crate::tui::roll_call::tests::reads;

    #[test]
    fn ctrl_c_stops_the_live_run_here() {
        let mut app = App::default();
        app.update(Msg::Runs(vec![run(4, "all", RunStatus::Running)]));
        assert_eq!(ctrl(&mut app, 'c'), [Effect::Request(Request::Cancel(4))]);
    }

    /// Your yes is taken back first, once, and only then does ^c stop the
    /// bot that works in the card's copy.
    #[test]
    fn ctrl_c_takes_your_yes_back_before_it_stops_a_run() {
        use crate::tui::board::BoardMsg;
        use crate::tui::card_page::tests::{at_work, change};
        use crate::tui::keys::tests::press;
        use ratatui::crossterm::event::KeyCode;
        let mut app = at_work();
        change(&mut app, |card| {
            card.coming = Some(forge_proto::CardComing {
                onto: "main".into(),
                folder: "/code/shop".into(),
                files: forge_proto::YourFiles::Along,
                now: forge_proto::ComingNow::Checking("cargo test".into()),
            });
        });
        // The footer names what comes next, in the prompt too.
        let named = |app: &mut App, on_page: &str, in_prompt: &str| {
            let line = hint_line(app);
            assert!(line.contains(&format!("^c {on_page} · ")), "{line}");
            press(app, KeyCode::Tab);
            let line = hint_line(app);
            assert!(line.contains(&format!("^c {in_prompt} · ")), "{line}");
            press(app, KeyCode::Esc);
        };
        named(&mut app, "take back", "take back");
        let back = Request::Board(BoardCall::TakeBack(83));
        assert_eq!(ctrl(&mut app, 'c'), [Effect::Request(back.clone())]);
        assert_eq!(ctrl(&mut app, 'c'), [], "not twice");
        let mut card = app.board.current().expect("the card").clone();
        card.coming = None;
        app.update(Msg::Board(BoardMsg::Changed(Ok(Box::new(card)))));
        named(&mut app, "stop", "stop run");
        assert_eq!(ctrl(&mut app, 'c'), [Effect::Request(Request::Cancel(7))]);

        // From the project's list and its columns too.
        for way in [&[KeyCode::Esc][..], &[KeyCode::Esc, KeyCode::Char('b')]] {
            let mut app = at_work();
            change(&mut app, |card| {
                card.coming = Some(forge_proto::CardComing {
                    onto: "main".into(),
                    folder: "/code/shop".into(),
                    files: forge_proto::YourFiles::Along,
                    now: forge_proto::ComingNow::After(80),
                });
            });
            for key in way {
                press(&mut app, *key);
            }
            assert_eq!(app.focus, Focus::Within);
            assert_eq!(ctrl(&mut app, 'c'), [Effect::Request(back.clone())]);
        }
    }

    /// It stops the run in the chat, and says who goes on with a card of the
    /// project once it has.
    #[test]
    fn a_stop_in_a_project_says_who_is_still_on_its_cards() {
        use crate::tui::board::tests::{board, card};
        use crate::tui::board::{BoardMsg, shown_tests};
        use crate::tui::projects::tests::{listed, project, shop};
        use BotStatus::{Queued, Running, Waiting};
        let stopped = |chat: &str, bots: &[(&str, BotStatus, u64)], ends| {
            let mut app = with_bots();
            app.update(listed(vec![shop(&[]), project("web", &[])]));
            app.update(Msg::Board(BoardMsg::Boards(shown_tests::boards())));
            let mut all = board();
            let mut other = card(90, forge_proto::CardColumn::InProgress, "Another's");
            other.project = "web".into();
            all.cards.push(other);
            app.update(Msg::Board(BoardMsg::Loaded(all)));
            let bot = app.bots[1].clone();
            let bots = bots.iter().map(|(id, status, card)| forge_proto::BotInfo {
                id: (*id).into(),
                status: *status,
                card: Some(*card),
                ..bot.clone()
            });
            app.update(Msg::Bots(bots.collect()));
            let mut its = app.board.info.clone().expect("the lead's board");
            app.open(chat);
            // A project's page has the project's own cards.
            if app.board.info.is_none() {
                its.project = chat.into();
                its.cards.retain(|card| card.project == chat);
                app.update(Msg::Board(BoardMsg::Loaded(its)));
            }
            app.update(Msg::Runs(vec![run(4, chat, RunStatus::Running)]));
            ctrl(&mut app, 'c');
            app.update(Msg::Runs(vec![run(4, chat, RunStatus::Running)]));
            assert!(app.entries().is_empty(), "not yet");
            app.update(Msg::Runs(vec![run(4, chat, ends)]));
            let said = app.entries().iter().map(|e| e.text.clone());
            said.collect::<Vec<_>>()
        };
        let bots = [
            ("developer", Running, 61),
            ("qa", Running, 90),
            ("ops", Waiting, 63),
            ("docs", Queued, 64),
        ];
        let ended = RunStatus::Cancelled;
        let one = ["Stopped here. developer is still on #61."];
        assert_eq!(stopped("shop", &bots, ended), one);
        assert_eq!(stopped("@developer", &bots, ended), one);
        let all = ["Stopped here. developer is still on #61, qa on #90."];
        assert_eq!(stopped("all", &bots, ended), all);
        let none: [&str; 0] = [];
        assert_eq!(
            stopped("docs", &bots, ended),
            none,
            "nobody is on its cards"
        );
        assert_eq!(stopped("shop", &bots, RunStatus::Completed), none);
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
        app.open("@developer");
        assert_eq!(ctrl(&mut app, 'c'), [], "it reads elsewhere");
    }
}
