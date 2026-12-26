//! What's on screen that changes with no event of forged's to say so: your
//! checkout's files and your branch under an ask whether a card is done,
//! what a bot changed in its card's copy so far, your limits on the factory
//! page, and what a project used today once that's another day. The runtime has it read again every few seconds, only while
//! it shows.

use super::app::{App, Connection, Effect, Request};
use super::board::BoardCall;
use super::not_done::whether_done;
use forge_proto::RunStatus;

impl App {
    /// What to read again now; nothing where all that shows is kept current
    /// by events.
    pub fn out_of_date(&self) -> Vec<Effect> {
        if !matches!(self.connection, Connection::Connected { .. }) {
            return Vec::new();
        }
        let asked = self.card().or_else(|| self.saying_whats_missing());
        let branch = asked.and_then(whether_done).and_then(|d| d.branch.as_ref());
        let comes_in = branch.is_some_and(|branch| branch.comes_in.is_some());
        let asks = comes_in.then_some(Request::LoadAsks);
        let page = self.card_page().filter(|_| {
            let run = self.board.current().and_then(|card| card.run.as_ref());
            run.is_some_and(|run| run.status == RunStatus::Running)
        });
        let page = page.map(|card| Request::Board(BoardCall::Open(card)));
        let limits = self.shows_limits().then_some(Request::LoadLimits);
        let used = self.use_of_another_day();
        let all = asks.into_iter().chain(page).chain(limits).chain(used);
        all.map(Effect::Request).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::app::{Focus, Msg, Part, Screen};
    use crate::tui::card_page::tests::{at_work, ended_twice, ends};
    use crate::tui::keys::asks::tests::show;
    use crate::tui::keys::tests::press;
    use crate::tui::not_done::tests::{but, done_ask};
    use crate::tui::view::factory::tests::acme;
    use forge_proto::{ComesIn, DoneBranch, YourFiles};
    use ratatui::crossterm::event::KeyCode;

    /// #80's page, which asks whether what's on its branch is done.
    fn asked(by_pull_request: bool) -> App {
        let comes_in = ComesIn {
            checks: Vec::new(),
            after: None,
            ahead: 0,
            folder: "/code/shop".into(),
            yours: YourFiles::Along,
            in_the_way: Vec::new(),
            gone: false,
            unlinked: false,
        };
        let mut app = ended_twice();
        let ask = but(done_ask(31), |d| {
            d.branch = Some(DoneBranch {
                name: "forge/card-80".into(),
                onto: "main".into(),
                changed: None,
                files: None,
                new: Vec::new(),
                comes_in: (!by_pull_request).then_some(comes_in),
                by_pull_request,
            });
        });
        show(&mut app, vec![ask]);
        app
    }

    #[test]
    fn an_ask_about_a_branch_is_read_again_while_it_shows() {
        let asks = [Effect::Request(Request::LoadAsks)];
        let mut app = asked(false);
        assert_eq!(app.out_of_date(), asks);
        assert_eq!(app.update(Msg::ReadAgain), asks);
        press(&mut app, KeyCode::Char('n'));
        assert_eq!(app.out_of_date(), asks, "as you write what's missing");
        press(&mut app, KeyCode::Esc);
        press(&mut app, KeyCode::Esc);
        assert_eq!(app.out_of_date(), [], "put off");
        assert_eq!(asked(true).out_of_date(), [], "nothing is merged");
        let mut lost = asked(false);
        lost.update(Msg::Disconnected);
        assert_eq!(lost.out_of_date(), [], "nobody would answer");
    }

    #[test]
    fn a_card_is_read_again_while_its_bot_works_and_its_page_is_open() {
        let mut app = at_work();
        let card = [Effect::Request(Request::Board(BoardCall::Open(83)))];
        assert_eq!(app.out_of_date(), card);
        ends(&mut app, RunStatus::Completed);
        assert_eq!(app.out_of_date(), []);
        let mut app = at_work();
        press(&mut app, KeyCode::Esc);
        press(&mut app, KeyCode::Home);
        assert_eq!(app.out_of_date(), []);
    }

    /// Nothing is read of them on any other page, which would have forged
    /// ask Claude Code for nobody.
    #[test]
    fn your_limits_are_read_again_while_the_factory_page_shows_them() {
        let limits = [Effect::Request(Request::LoadLimits)];
        let mut app = acme();
        assert_eq!(app.out_of_date(), limits);
        assert_eq!(app.update(Msg::ReadAgain), limits);
        for part in [Part::Bots, Part::Routines, Part::Runs, Part::Log] {
            app.open_part(part);
            assert_eq!(app.out_of_date(), [], "{part:?}");
        }
        app.open_part(Part::Overview);
        app.show(Screen::Chat, Focus::Navigating);
        assert_eq!(app.out_of_date(), []);
        app.show(Screen::Factory, Focus::Within);
        app.update(Msg::Disconnected);
        assert_eq!(app.out_of_date(), [], "nobody would answer");
    }
}
