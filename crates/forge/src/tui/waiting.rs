//! Waiting (spec §10.4, §17.2; "Waiting" in docs/design/sidebar-screens.md):
//! everything that waits on you, the oldest first. It's the first place of
//! the sidebar, and `^o` goes there from anywhere. The arrows light an item.
//!
//! The lit item has the page's keys: an ask is answered with the keys its
//! card shows, the runs your Claude limit stopped go on (`y`), an
//! interrupted run is resumed (`r`) or discarded (`d`), one whose Claude
//! Code doesn't start is stopped (`^c`), and `⏎` opens where it arose, at a
//! mention's message. It gives no answer.
//!
//! The selection is held by what it is, not by its place, so an item
//! answered elsewhere never moves a key onto another one; the item that
//! takes its place is new on screen, and its card settles before it takes
//! a key (spec §17.3). What the wheel opens beside it is `opened`'s.

mod opened;

use crate::tui::app::{App, Effect, Focus, Request, Screen};
use crate::tui::mentions::Stands;
use crate::tui::places::Place;
use forge::text::card_of;
use forge_proto::{ApprovalInfo, Ask, LEAD_CHAT, RunSummary};
use ratatui::crossterm::event::{KeyCode, KeyEvent};

/// One thing waiting on you.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Item {
    /// An ask, by approval id.
    Ask(u64),
    /// Every run that asks whether it may go on, now that your Claude limit
    /// has reset: one question for them all.
    GoOn,
    /// A run whose Claude Code doesn't start, by number.
    Starting(u64),
    /// An interrupted run, by number.
    Run(u64),
}

/// Which item Waiting has selected: the one you picked while it's there,
/// else the one now where it was.
#[derive(Debug, Clone, Copy, Default)]
pub struct Selection {
    picked: Option<Item>,
    place: usize,
    /// The one the wheel opened since your last key.
    opened: Option<Item>,
}

impl App {
    /// Everything that waits on you, in the order Waiting lists it: one
    /// list, so the header, the footer and Waiting count alike.
    pub fn waiting_items(&self) -> Vec<Item> {
        let asks = self.asks.iter();
        let mut items: Vec<_> = asks
            .map(|a| (a.created_at_ms, a.id, Item::Ask(a.id)))
            .collect();
        let of = |run: &RunSummary, item| (run.updated_at_ms, run.number, item);
        let go_on = forge::runs::may_go_on(&self.runs).into_iter();
        let go_on = go_on.map(|run| of(run, Item::GoOn));
        items.extend(go_on.min_by_key(|(at, number, _)| (*at, *number)));
        let runs = forge::runs::not_starting(&self.runs).into_iter();
        items.extend(runs.map(|run| of(run, Item::Starting(run.number))));
        let runs = forge::runs::interrupted(&self.runs).into_iter();
        items.extend(runs.map(|run| of(run, Item::Run(run.number))));
        items.sort_by_key(|(at, number, _)| (*at, *number));
        items.into_iter().map(|(_, _, item)| item).collect()
    }

    /// The item Waiting has selected, if anything waits.
    pub fn waiting_selected(&self) -> Option<Item> {
        let items = self.waiting_items();
        let picked = self
            .waiting_at
            .picked
            .filter(|picked| items.contains(picked));
        picked.or_else(|| {
            let last = items.len().checked_sub(1)?;
            Some(items[self.waiting_at.place.min(last)])
        })
    }

    /// What's lit on Waiting is held by what it is from the moment it's lit,
    /// also when it was lit for where it stands: what comes or goes beside it
    /// never lights another.
    pub(super) fn hold_the_lit(&mut self) {
        if self.screen != Screen::Waiting {
            return;
        }
        let lit = self.waiting_selected();
        let place = self.waiting_items().iter().position(|n| Some(*n) == lit);
        self.waiting_at.picked = lit;
        self.waiting_at.place = place.unwrap_or(0);
    }

    /// The ask Waiting has selected, unless you've answered it and forged
    /// hasn't said so yet: the card that takes the keys there.
    pub(crate) fn waiting_ask(&self) -> Option<&ApprovalInfo> {
        let Item::Ask(id) = self.waiting_selected()? else {
            return None;
        };
        self.asks.unanswered(id)
    }

    /// Go to Waiting, at the item it had selected, with the keys in it.
    pub(crate) fn open_waiting(&mut self) -> Vec<Effect> {
        self.go_to_place(&Place::Waiting, Focus::Within)
    }

    /// A key among Waiting's items.
    pub(super) fn waiting_key(&mut self, key: KeyEvent) -> Vec<Effect> {
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => self.pick(-1),
            KeyCode::Down | KeyCode::Char('j') => self.pick(1),
            KeyCode::Home => self.pick(isize::MIN),
            KeyCode::End => self.pick(isize::MAX),
            KeyCode::Esc => {
                self.go_out();
                Vec::new()
            }
            _ => self.item_key(key),
        }
    }

    /// A key of the selected item's own: what it offers, else an answer its
    /// ask's card shows. While it isn't whole in view they only bring it back.
    fn item_key(&mut self, key: KeyEvent) -> Vec<Effect> {
        if self.back_to_the_lit() {
            return Vec::new();
        }
        let Some(lit) = self.waiting_selected() else {
            return Vec::new();
        };
        match (key.code, lit) {
            (_, Item::GoOn) if key.code != KeyCode::Char('y') => Vec::new(),
            (KeyCode::Enter, item) => self.open_source(item),
            _ if !self.has_settled(lit) => Vec::new(),
            (KeyCode::Char('y'), Item::GoOn) => self.let_them_go_on(),
            (KeyCode::Char('r'), Item::Run(n)) => vec![Effect::Request(Request::Resume(n))],
            (KeyCode::Char('d'), Item::Run(n)) => self.warn_of_discard(n),
            // Its answers are given by their own keys alone.
            (KeyCode::Char(_), Item::Ask(id)) => self.card_key(key, id),
            _ => Vec::new(),
        }
    }

    /// Move the selection `by` items, stopping at the ends.
    pub(super) fn pick(&mut self, by: isize) -> Vec<Effect> {
        let items = self.waiting_items();
        let Some(last) = items.len().checked_sub(1) else {
            return Vec::new();
        };
        let here = self
            .waiting_selected()
            .and_then(|s| items.iter().position(|item| *item == s))
            .unwrap_or(0);
        let next = here.saturating_add_signed(by).min(last);
        self.waiting_at = Selection {
            picked: Some(items[next]),
            place: next,
            opened: None,
        };
        Vec::new()
    }

    /// Select `item`, if it still waits.
    pub(super) fn pick_item(&mut self, item: Item) {
        let place = self.waiting_items().iter().position(|waits| *waits == item);
        if let Some(place) = place {
            self.waiting_at = Selection {
                picked: Some(item),
                place,
                opened: None,
            };
        }
    }

    /// `⏎`: a mention's message, or where anything else arose: its card on
    /// its project's page, its chat, or the page of a bot you wrote to alone,
    /// with the run it's of lit.
    fn open_source(&mut self, item: Item) -> Vec<Effect> {
        let alone = |place: &str| place.starts_with('@');
        let mention = |id| self.mention_in(self.asks.get(id)?);
        if let Item::Ask(id) = item
            && matches!(mention(id), Some((_, Stands::Message(_))))
            && !self.arose_in(item).is_some_and(alone)
        {
            return self.show_mention(id);
        }
        let run = match item {
            Item::Ask(id) => self.asks.get(id).and_then(|ask| ask.run),
            Item::Run(run) | Item::Starting(run) => Some(run),
            Item::GoOn => None,
        };
        let place = self.arose_in(item).map(String::from);
        if let Some(card) = place.as_deref().and_then(card_of) {
            return self.open_card(card);
        }
        let Some(place) = place else {
            return self.go_to_chat(LEAD_CHAT, Focus::Navigating);
        };
        let effects = self.go_to_chat(&place, Focus::Navigating);
        if let Some(run) = run.filter(|_| alone(&place)) {
            self.light_run(run);
        }
        effects
    }

    /// Whom `item` is from: who asks, or whose run it is.
    pub(super) fn who_waits(&self, item: Item) -> Option<&str> {
        match item {
            Item::GoOn => None,
            Item::Ask(id) => Some(&self.asks.get(id)?.requested_by),
            Item::Run(n) | Item::Starting(n) => Some(&self.run_numbered(n)?.bot),
        }
    }

    /// Where `item` arose, if it's still known and one place.
    pub(super) fn arose_in(&self, item: Item) -> Option<&str> {
        match item {
            Item::GoOn => None,
            Item::Ask(id) => {
                let ask = self.asks.get(id)?;
                match &ask.ask {
                    // Its words are on a card, wherever the bot works.
                    Ask::Mention(m) if card_of(&m.channel).is_some() => Some(&m.channel),
                    _ => ask.channel.as_deref(),
                }
            }
            Item::Run(n) | Item::Starting(n) => {
                Some(self.runs.iter().find(|r| r.number == n)?.channel.as_str())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::app::{Editing, Msg};
    use crate::tui::keys::asks::tests::{ask, budget_ask, settle, show};
    use crate::tui::keys::stops::Stops;
    use crate::tui::keys::tests::{hint_line, press, run, with_bots};
    use crate::tui::not_done::tests::done_ask;
    use forge_proto::{
        ApprovalStatus, GrantScope, MentionAsk, ProposalAsk, RunStartAsk, RunStatus, Trust,
        WaitReason,
    };

    fn request(id: u64, at: i64) -> ApprovalInfo {
        ApprovalInfo {
            id,
            status: ApprovalStatus::Pending,
            run: None,
            requested_by: "developer".into(),
            channel: Some("all".into()),
            ask: Ask::RunStart(RunStartAsk {
                tainted: false,
                bot: "qa".into(),
                by: "developer".into(),
                channel: "all".into(),
                run: 1,
                text: "@qa test it".into(),
                trust: Trust::Bot,
                model: Some("sonnet".into()),
                project: Some("shop".into()),
                folder: None,
            }),
            answer: None,
            created_at_ms: at,
        }
    }

    fn mention(id: u64, at: i64) -> ApprovalInfo {
        ApprovalInfo {
            ask: Ask::Mention(MentionAsk {
                tainted: false,
                bot: "developer".into(),
                channel: "all".into(),
                message: None,
                run: 1,
                text: "@you which format?".into(),
            }),
            ..request(id, at)
        }
    }

    fn proposal(id: u64, at: i64) -> ApprovalInfo {
        ApprovalInfo {
            ask: Ask::Proposal(ProposalAsk {
                bot: "developer".into(),
                file: "bots/developer/bot.toml".into(),
                rules: vec!["cargo test".into()],
                from_approval: 3,
            }),
            ..request(id, at)
        }
    }

    /// On Waiting, at the oldest of these, and settled there.
    fn waiting_on(asks: Vec<ApprovalInfo>, interrupted: &[u64]) -> App {
        let mut app = with_bots();
        app.update(Msg::Runs(
            interrupted
                .iter()
                .map(|n| run(*n, "all", RunStatus::Interrupted))
                .collect(),
        ));
        show(&mut app, asks);
        app.open_waiting();
        settle(&mut app);
        app
    }

    fn given(id: u64, answer: GrantScope) -> [Effect; 1] {
        let command = None;
        [Effect::Request(Request::Resolve {
            id,
            answer,
            command,
        })]
    }

    /// It has no answer: you look for macOS's window, or stop it.
    #[test]
    fn a_run_whose_claude_code_doesnt_start_waits_on_you_until_it_does() {
        let mut app = waiting_on(Vec::new(), &[9]);
        let mut held = run(8, "all", RunStatus::Waiting);
        held.wait_reason = Some(WaitReason::Start);
        app.update(Msg::Runs(vec![
            held.clone(),
            run(9, "all", RunStatus::Interrupted),
        ]));
        app.pick_item(Item::Starting(8));
        assert_eq!(app.waiting_items(), [Item::Starting(8), Item::Run(9)]);
        assert_eq!(app.waiting(), 2);
        assert!(
            hint_line(&app).contains("^c stop it"),
            "{}",
            hint_line(&app)
        );
        for key in ['r', 'd', 'y'] {
            assert_eq!(press(&mut app, KeyCode::Char(key)), [], "{key}");
        }
        assert_eq!(app.to_stop(), Some(Stops::Run(8)));
        press(&mut app, KeyCode::Down);
        assert_eq!(app.to_stop(), None, "an interrupted run is discarded");
        held.wait_reason = Some(WaitReason::Provider);
        app.update(Msg::Runs(vec![held]));
        let waits = app.waiting_items();
        assert_eq!(waits, [], "a usage limit resets by itself");
    }

    #[test]
    fn waiting_lists_every_kind_the_oldest_first() {
        let mut app = waiting_on(
            vec![
                proposal(6, 0),
                mention(1, 10),
                request(2, 30),
                ask(3, "all", "cargo test", &["cargo test"]),
                request(4, 20),
                budget_ask(5, "all"),
                done_ask(7),
            ],
            &[9, 8],
        );
        assert_eq!(app.screen, Screen::Waiting);
        let mut kinds = app.waiting_items();
        let last = kinds.split_off(kinds.len() - 4);
        assert_eq!(last, [1, 4, 2, 7].map(Item::Ask));
        // Those that came at once are in the order of their numbers.
        let numbers = kinds.iter().map(|item| match item {
            Item::Ask(n) | Item::Run(n) | Item::Starting(n) => *n,
            Item::GoOn => 0,
        });
        assert_eq!(numbers.collect::<Vec<_>>(), [3, 5, 6, 8, 9]);
        // One count everywhere.
        assert_eq!(app.waiting(), 9);
        assert_eq!(app.waiting_selected(), Some(Item::Ask(3)));
        press(&mut app, KeyCode::Esc);
        assert_eq!((app.screen, app.focus()), (Screen::Waiting, Focus::Places));
    }

    #[test]
    fn the_lit_items_keys_answer_it_and_enter_never_does() {
        let asks = || vec![request(1, 10), request(2, 20)];
        let mut app = waiting_on(asks(), &[]);
        let keys = "↑/↓ ask · y, n answer · ⏎ open";
        assert!(hint_line(&app).starts_with(keys), "{}", hint_line(&app));
        press(&mut app, KeyCode::Down);
        assert_eq!(app.waiting_selected(), Some(Item::Ask(2)));
        for _ in 0..2 {
            press(&mut app, KeyCode::Up);
            assert_eq!((app.screen, app.focus()), (Screen::Waiting, Focus::Within));
            assert_eq!(app.waiting_selected(), Some(Item::Ask(1)), "the first");
        }

        let mut app = waiting_on(asks(), &[]);
        let answered = press(&mut app, KeyCode::Char('y'));
        assert_eq!(answered, given(1, GrantScope::Once));

        // `⏎` opens where it arose, and `tab` writes to who asks.
        let mut app = waiting_on(asks(), &[]);
        let opened = press(&mut app, KeyCode::Enter);
        let resolves = |e: &Effect| matches!(e, Effect::Request(Request::Resolve { .. }));
        assert!(!opened.iter().any(resolves), "{opened:?}");
        assert_eq!((app.screen, app.current.as_str()), (Screen::Chat, "all"));
        let mut app = waiting_on(asks(), &[]);
        assert_eq!(press(&mut app, KeyCode::Tab), []);
        assert_eq!((app.screen, app.focus()), (Screen::Waiting, Focus::Typing));
    }

    #[test]
    fn the_selection_is_held_by_item_so_a_key_never_lands_on_another() {
        let mut app = waiting_on(vec![request(1, 10), request(2, 20), request(3, 30)], &[]);
        press(&mut app, KeyCode::Down);
        settle(&mut app);
        assert_eq!(app.live_card(), Some(2));

        // Answered elsewhere, the first goes: the selection stays on 2.
        app.update(Msg::Asks(vec![request(2, 20), request(3, 30)]));
        assert_eq!(app.waiting_selected(), Some(Item::Ask(2)));

        // 2 goes: 3 takes its place, and takes no key until it settles.
        app.update(Msg::Asks(vec![request(3, 30)]));
        assert_eq!(app.waiting_selected(), Some(Item::Ask(3)));
        app.drawn(std::time::Instant::now());
        assert_eq!(app.live_card(), None, "not on screen long enough");
        assert!(press(&mut app, KeyCode::Char('y')).is_empty());
        settle(&mut app);
        let answered = press(&mut app, KeyCode::Char('y'));
        assert_eq!(answered, given(3, GrantScope::Once));
        assert!(
            press(&mut app, KeyCode::Char('n')).is_empty(),
            "answered, it takes no second answer before forged replies"
        );
    }

    /// Lit because it stood first, with no arrow pressed: it's held all the
    /// same, whatever comes in front of it or goes from there.
    #[test]
    fn an_item_lit_by_its_place_is_held_from_the_start() {
        let two = || vec![request(2, 20), request(3, 30)];
        let mut app = waiting_on(two(), &[]);
        app.update(Msg::Asks(vec![
            request(1, 10),
            request(2, 20),
            request(3, 30),
        ]));
        assert_eq!(app.waiting_selected(), Some(Item::Ask(2)), "an older one");
        let answered = press(&mut app, KeyCode::Char('y'));
        assert_eq!(answered, given(2, GrantScope::Once));

        // It's among those that wait when you come, and the first goes.
        let mut app = with_bots();
        show(&mut app, two());
        app.open_waiting();
        press(&mut app, KeyCode::Down);
        app.update(Msg::Asks(vec![request(3, 30), request(4, 40)]));
        app.show(Screen::Knowledge, Focus::Within);
        app.update(Msg::Asks(vec![request(4, 40)]));
        app.open_waiting();
        app.update(Msg::Asks(vec![request(1, 10), request(4, 40)]));
        assert_eq!(app.waiting_selected(), Some(Item::Ask(4)));

        // Answered on the iPhone, and the one after it takes no key yet.
        let mut app = waiting_on(two(), &[]);
        app.update(Msg::Asks(vec![request(3, 30)]));
        assert_eq!(press(&mut app, KeyCode::Char('y')), []);
        app.update(Msg::Asks(two()));
        assert_eq!(app.waiting_selected(), Some(Item::Ask(3)), "held as well");
        settle(&mut app);
        let answered = press(&mut app, KeyCode::Char('y'));
        assert_eq!(answered, given(3, GrantScope::Once));
    }

    #[test]
    fn an_ask_is_answered_with_its_cards_keys_and_a_run_resumed_or_discarded() {
        let mut app = waiting_on(
            vec![ask(3, "shop", "cargo test", &["cargo test"]), request(4, 0)],
            &[7],
        );
        let keys = "↑/↓ ask · 1–4, n, e answer · ⏎ open";
        assert!(hint_line(&app).starts_with(keys), "{}", hint_line(&app));
        for key in ['r', 'd'] {
            assert!(
                press(&mut app, KeyCode::Char(key)).is_empty(),
                "{key} acts on a run, not an ask"
            );
        }
        let answered = press(&mut app, KeyCode::Char('4'));
        assert_eq!(answered, given(3, GrantScope::Team));
        press(&mut app, KeyCode::Down);
        settle(&mut app);
        let keys = "↑/↓ ask · y, n answer · ⏎ open";
        assert!(hint_line(&app).starts_with(keys), "{}", hint_line(&app));
        press(&mut app, KeyCode::Down);
        assert_eq!(app.waiting_selected(), Some(Item::Run(7)));
        settle(&mut app);
        let keys = "↑/↓ ask · r resume · d discard";
        assert!(hint_line(&app).starts_with(keys), "{}", hint_line(&app));
        assert_eq!(
            press(&mut app, KeyCode::Char('r')),
            [Effect::Request(Request::Resume(7))]
        );
        assert_eq!(press(&mut app, KeyCode::Char('d')), [], "it asks first");
        assert_eq!(app.key_mode(), crate::tui::keys::KeyMode::Warning);
        press(&mut app, KeyCode::Esc);
        assert!(
            press(&mut app, KeyCode::Char('y')).is_empty(),
            "y doesn't answer a run"
        );

        // `⏎` opens where it arose: the ask's chat.
        press(&mut app, KeyCode::Up);
        press(&mut app, KeyCode::Up);
        press(&mut app, KeyCode::Enter);
        assert_eq!((app.screen, app.current.as_str()), (Screen::Chat, "shop"));
    }

    /// A bot you wrote to alone has no chat: what it asked there opens its
    /// page, with the run lit.
    #[test]
    fn enter_opens_the_page_of_a_bot_you_wrote_to_alone() {
        let mut app = waiting_on(Vec::new(), &[]);
        let runs = [8, 9].map(|n| run(n, "@developer", RunStatus::Interrupted));
        app.update(Msg::Runs(runs.to_vec()));
        app.pick_item(Item::Run(8));
        assert!(hint_line(&app).contains("⏎ open developer"));
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.place_lit(), Place::Bot("developer".into()));
        app.put_keys(Focus::Within);
        assert_eq!(app.work_at(), Some(crate::tui::work::Item::Run(8)));
    }

    /// What arose on a card is seen on the card: a card has no chat.
    #[test]
    fn enter_opens_the_card_an_ask_or_a_run_is_on() {
        let on_a_card = |app: &mut App| {
            crate::tui::board::tests::arrives(app, crate::tui::board::tests::board());
            assert!(hint_line(app).contains("⏎ open #61"), "{}", hint_line(app));
            press(app, KeyCode::Enter);
            assert_eq!((app.screen, app.card_page()), (Screen::Card, Some(61)));
        };
        on_a_card(&mut waiting_on(
            vec![ask(3, "#61", "cargo test", &["cargo test"])],
            &[],
        ));
        let mut app = waiting_on(Vec::new(), &[]);
        app.update(Msg::Runs(vec![run(8, "#61", RunStatus::Interrupted)]));
        on_a_card(&mut app);
    }

    #[test]
    fn a_skill_change_is_edited_from_waiting_too() {
        let change = crate::tui::keys::asks::tests::skill_change_ask(6);
        let mut app = waiting_on(vec![change], &[]);
        let keys = "y, e, n answer · ⏎ open";
        assert!(hint_line(&app).starts_with(keys), "{}", hint_line(&app));
        assert_eq!(
            press(&mut app, KeyCode::Char('e')),
            [Effect::Edit(Editing::Proposal(6))]
        );
    }

    #[test]
    fn a_proposal_is_accepted_or_rejected_and_never_kept_as_a_grant() {
        let mut app = waiting_on(vec![proposal(6, 0)], &[]);
        let keys = "y, n answer · ⏎ open";
        assert!(hint_line(&app).starts_with(keys), "{}", hint_line(&app));
        for key in ['2', '3', '4', 'e', 'r', 'd'] {
            assert!(press(&mut app, KeyCode::Char(key)).is_empty(), "{key}");
        }
        let answered = press(&mut app, KeyCode::Char('y'));
        assert_eq!(answered, given(6, GrantScope::Once));
        let mut app = waiting_on(vec![proposal(6, 0)], &[]);
        let answered = press(&mut app, KeyCode::Char('n'));
        assert_eq!(answered, given(6, GrantScope::Deny));
    }
}
