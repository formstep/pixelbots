//! Waiting (spec §10.4, §17.2; mockup `Waiting`): everything that waits on
//! you, grouped by kind and oldest first in each group. It's the sidebar's
//! first row: `↑` above the first channel opens it, and the arrows still
//! navigate there, so passing by it takes no other key. `⏎` steps into its
//! items, whose arrows pick one then, and `esc` goes back to the chat.
//!
//! The selected item shows in full, its keys with it, so they act either
//! way: an ask is answered with the keys its card shows, an interrupted run
//! is resumed (`r`) or discarded (`d`), one whose Claude Code doesn't start is
//! stopped (`^c`), and `o` opens where it arose, at a mention's message.
//!
//! The selection is held by what it is, not by its place, so an item
//! answered elsewhere never moves a key onto another one; the item that
//! takes its place is new on screen, and its card settles before it takes
//! a key (spec §17.3).

use super::keys::held;
use crate::tui::app::{App, Effect, Focus, Request, Screen};
use forge::text::card_of;
use forge_proto::{ApprovalInfo, Ask};
use ratatui::crossterm::event::{KeyCode, KeyEvent};

/// One thing waiting on you.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Item {
    /// An ask, by approval id.
    Ask(u64),
    /// A run whose Claude Code doesn't start, by number.
    Starting(u64),
    /// An interrupted run, by number.
    Run(u64),
}

/// The groups Waiting lists, in its order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
    Permission,
    Budget,
    RunStart,
    Gate,
    Mention,
    Trust,
    Proposal,
    Starting,
    Interrupted,
}

impl Group {
    /// Its name in the list, as the mockup's first column.
    pub fn name(self) -> &'static str {
        match self {
            Self::Permission => "permission",
            Self::Budget => "budget",
            Self::RunStart => "run start",
            Self::Gate => "gate",
            Self::Mention => "mention",
            Self::Trust => "trust",
            Self::Proposal => "proposal",
            Self::Starting => "not started",
            Self::Interrupted => "interrupted",
        }
    }

    fn of(ask: &Ask) -> Self {
        match ask {
            Ask::Permission(_) => Self::Permission,
            Ask::Budget(_) => Self::Budget,
            Ask::RunStart(_) => Self::RunStart,
            Ask::Gate(_) => Self::Gate,
            Ask::Mention(_) => Self::Mention,
            Ask::Trust(_) | Ask::McpTools(_) => Self::Trust,
            Ask::Proposal(_)
            | Ask::SkillChange(_)
            | Ask::Brief(_)
            | Ask::Term(_)
            | Ask::Decision(_) => Self::Proposal,
        }
    }
}

/// Which item Waiting has selected: the one you picked while it's there,
/// else the one now where it was.
#[derive(Debug, Clone, Copy, Default)]
pub struct Selection {
    picked: Option<Item>,
    place: usize,
}

impl App {
    /// Everything that waits on you, in the order Waiting lists it: one
    /// list, so the header, the sidebar, the footer and Waiting count alike.
    pub fn waiting_items(&self) -> Vec<(Group, Item)> {
        let mut asks: Vec<(Group, &ApprovalInfo)> =
            self.asks.iter().map(|a| (Group::of(&a.ask), a)).collect();
        asks.sort_by_key(|(g, a)| (*g, a.created_at_ms, a.id));
        let mut items: Vec<(Group, Item)> = asks
            .into_iter()
            .map(|(g, a)| (g, Item::Ask(a.id)))
            .collect();
        let runs = forge::runs::not_starting(&self.runs).into_iter();
        items.extend(runs.map(|r| (Group::Starting, Item::Starting(r.number))));
        let runs = forge::runs::interrupted(&self.runs).into_iter();
        items.extend(runs.map(|r| (Group::Interrupted, Item::Run(r.number))));
        items
    }

    /// The item Waiting has selected, if anything waits.
    pub fn waiting_selected(&self) -> Option<Item> {
        let items = self.waiting_items();
        let picked = self
            .waiting_at
            .picked
            .filter(|p| items.iter().any(|(_, i)| i == p));
        picked.or_else(|| {
            let last = items.len().checked_sub(1)?;
            Some(items[self.waiting_at.place.min(last)].1)
        })
    }

    /// The ask Waiting has selected, unless you've answered it and forged
    /// hasn't said so yet: the card that takes the keys there.
    pub(crate) fn waiting_ask(&self) -> Option<&ApprovalInfo> {
        let Item::Ask(id) = self.waiting_selected()? else {
            return None;
        };
        self.asks.unanswered(id)
    }

    /// Open Waiting with the keys on its items, at the one it had selected.
    pub(crate) fn open_waiting(&mut self) -> Vec<Effect> {
        self.show(Screen::Waiting, Focus::Within)
    }

    /// Go to Waiting as to any row of the sidebar: the arrows go on from it.
    pub(super) fn go_to_waiting(&mut self) -> Vec<Effect> {
        self.show(Screen::Waiting, Focus::Navigating)
    }

    /// A key while you navigate and Waiting is open: its place is above the
    /// sidebar's first channel.
    pub(super) fn waiting_passed(&mut self, key: KeyEvent) -> Vec<Effect> {
        if held(key) {
            return Vec::new();
        }
        match key.code {
            KeyCode::Up => Vec::new(),
            KeyCode::Down => self.go_to_the_first_channel(),
            KeyCode::Esc => self.show(Screen::Chat, Focus::Navigating),
            KeyCode::Enter => {
                if self.waiting() > 0 {
                    self.focus = Focus::Within;
                }
                Vec::new()
            }
            // Picking an answer is for `⏎` to give it.
            KeyCode::Tab | KeyCode::BackTab if self.live_card().is_some() => {
                self.focus = Focus::Within;
                self.item_key(key)
            }
            _ => self.item_key(key),
        }
    }

    /// A key among Waiting's items.
    pub(super) fn waiting_key(&mut self, key: KeyEvent) -> Vec<Effect> {
        match key.code {
            KeyCode::Up | KeyCode::Char('k') if self.on_the_first() => {
                self.step_out();
                Vec::new()
            }
            KeyCode::Up | KeyCode::Char('k') => self.pick(-1),
            KeyCode::Down | KeyCode::Char('j') => self.pick(1),
            KeyCode::Esc => self.show(Screen::Chat, Focus::Navigating),
            _ => self.item_key(key),
        }
    }

    /// Whether there's no item above the selected one.
    fn on_the_first(&self) -> bool {
        let first = self.waiting_items().first().map(|(_, item)| *item);
        first == self.waiting_selected()
    }

    /// A key of the selected item's own: what it offers, else an answer its
    /// ask's card shows.
    fn item_key(&mut self, key: KeyEvent) -> Vec<Effect> {
        match (key.code, self.waiting_selected()) {
            (KeyCode::Char('o'), Some(item)) => self.open_source(item),
            (KeyCode::Char('r'), Some(Item::Run(n))) => vec![Effect::Request(Request::Resume(n))],
            (KeyCode::Char('d'), Some(Item::Run(n))) => self.warn_of_discard(n),
            // A command is edited where it was asked; any other edit is
            // the card's.
            (KeyCode::Char('e'), Some(Item::Ask(_)))
                if matches!(self.card().map(|a| &a.ask), Some(Ask::Permission(_))) =>
            {
                // A card's page has no asks to answer.
                let on_a_card = self.waiting_selected().and_then(|item| self.arose_in(item));
                let note = match on_a_card.and_then(card_of) {
                    Some(_) => {
                        "a command asked on a card can't be edited: deny it and say what to run"
                    }
                    None => "open it where it was asked (o) to edit its command",
                };
                self.note(note);
                Vec::new()
            }
            (_, Some(Item::Ask(_))) => match self.live_card() {
                Some(id) => self.card_key(key, id),
                None => Vec::new(),
            },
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
            .and_then(|s| items.iter().position(|(_, i)| *i == s))
            .unwrap_or(0);
        let next = here.saturating_add_signed(by).min(last);
        self.waiting_at = Selection {
            picked: Some(items[next].1),
            place: next,
        };
        Vec::new()
    }

    /// Select `item`, if it still waits.
    pub(super) fn pick_item(&mut self, item: Item) {
        let place = self.waiting_items().iter().position(|(_, i)| *i == item);
        if let Some(place) = place {
            self.waiting_at = Selection {
                picked: Some(item),
                place,
            };
        }
    }

    /// `o`: a mention's message, or where anything else arose: its card on
    /// the board, or its channel in the chat.
    fn open_source(&mut self, item: Item) -> Vec<Effect> {
        if let Item::Ask(id) = item
            && matches!(self.asks.get(id).map(|a| &a.ask), Some(Ask::Mention(_)))
        {
            return self.show_mention(id);
        }
        let channel = self.arose_in(item).map(String::from);
        if let Some(card) = channel.as_deref().and_then(card_of) {
            return self.open_card(card);
        }
        let mut effects = self.show(Screen::Chat, Focus::Navigating);
        if let Some(channel) = channel {
            effects.extend(self.open(&channel));
        }
        effects
    }

    /// Where `item` arose, if it's still known.
    pub(super) fn arose_in(&self, item: Item) -> Option<&str> {
        match item {
            Item::Ask(id) => self.asks.get(id)?.channel.as_deref(),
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

    /// Navigating in the chat, on its first channel, with these waiting.
    fn waiting_on(asks: Vec<ApprovalInfo>, interrupted: &[u64]) -> App {
        let mut app = with_bots();
        app.update(Msg::Runs(
            interrupted
                .iter()
                .map(|n| run(*n, "all", RunStatus::Interrupted))
                .collect(),
        ));
        show(&mut app, asks);
        // As after esc: a card in the channel holds no arrow then.
        app.focus = Focus::Navigating;
        app
    }

    fn items(app: &App) -> Vec<Item> {
        app.waiting_items().into_iter().map(|(_, i)| i).collect()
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
        press(&mut app, KeyCode::Up);
        press(&mut app, KeyCode::Enter);
        assert_eq!(items(&app), [Item::Starting(8), Item::Run(9)]);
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
        assert_eq!(items(&app), [], "a usage limit resets by itself");
    }

    #[test]
    fn up_above_the_first_channel_opens_waiting_by_kind_oldest_first() {
        let mut app = waiting_on(
            vec![
                proposal(6, 0),
                mention(1, 10),
                request(2, 30),
                ask(3, "all", "cargo test", &["cargo test"]),
                request(4, 20),
                budget_ask(5, "all"),
            ],
            &[9, 8],
        );
        assert_eq!(app.screen, Screen::Chat);
        press(&mut app, KeyCode::Up);
        assert_eq!(app.screen, Screen::Waiting);
        assert_eq!(
            items(&app),
            [
                Item::Ask(3),
                Item::Ask(5),
                Item::Ask(4),
                Item::Ask(2),
                Item::Ask(1),
                Item::Ask(6),
                Item::Run(8),
                Item::Run(9),
            ],
            "permission, budget, run start, mention, proposal, then interrupted runs"
        );
        // One count everywhere.
        assert_eq!(app.waiting(), 8);
        assert_eq!(app.waiting_selected(), Some(Item::Ask(3)));
        press(&mut app, KeyCode::Esc);
        assert_eq!(
            (app.screen, app.focus, app.current.as_str()),
            (Screen::Chat, Focus::Navigating, "all")
        );
    }

    /// Waiting is one more row of the sidebar to the arrows, but its item
    /// shows its keys, so they act.
    #[test]
    fn passing_waiting_the_arrows_navigate_and_the_shown_items_keys_act() {
        let asks = || vec![request(1, 10), request(2, 20)];
        let passing = |asks| {
            let mut app = waiting_on(asks, &[]);
            press(&mut app, KeyCode::Up);
            settle(&mut app);
            app
        };
        let mut app = passing(asks());
        assert!(
            hint_line(&app).starts_with(
                "←/→ screens · ↓ channels, bots · ⏎ items · tab pick · y start it · n start nothing"
            ),
            "{}",
            hint_line(&app)
        );
        press(&mut app, KeyCode::Down);
        assert_eq!((app.screen, app.focus), (Screen::Chat, Focus::Navigating));
        assert_eq!(
            app.waiting_selected(),
            Some(Item::Ask(1)),
            "none was picked"
        );

        // `⏎` gives no answer on the way in; `↑` from the first is out again.
        let mut app = passing(asks());
        assert_eq!(press(&mut app, KeyCode::Enter), []);
        assert_eq!(app.focus, Focus::Within);
        press(&mut app, KeyCode::Down);
        assert_eq!(app.waiting_selected(), Some(Item::Ask(2)));
        press(&mut app, KeyCode::Up);
        assert_eq!(app.focus, Focus::Within);
        press(&mut app, KeyCode::Up);
        assert_eq!(
            (app.screen, app.focus),
            (Screen::Waiting, Focus::Navigating)
        );

        let mut app = passing(asks());
        let given = |id| {
            Effect::Request(Request::Resolve {
                id,
                answer: GrantScope::Once,
                command: None,
            })
        };
        assert_eq!(press(&mut app, KeyCode::Char('y')), [given(1)]);
        // A picked answer is `⏎`'s to give.
        let mut app = passing(asks());
        press(&mut app, KeyCode::Tab);
        assert_eq!(press(&mut app, KeyCode::Enter), [given(1)]);

        let mut app = passing(Vec::new());
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.focus, Focus::Navigating, "nothing to step into");
    }

    #[test]
    fn the_selection_is_held_by_item_so_a_key_never_lands_on_another() {
        let mut app = waiting_on(vec![request(1, 10), request(2, 20), request(3, 30)], &[]);
        press(&mut app, KeyCode::Up);
        press(&mut app, KeyCode::Enter);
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
        assert_eq!(
            press(&mut app, KeyCode::Char('y')),
            [Effect::Request(Request::Resolve {
                id: 3,
                answer: GrantScope::Once,
                command: None,
            })]
        );
        assert!(
            press(&mut app, KeyCode::Char('n')).is_empty(),
            "answered, it takes no second answer before forged replies"
        );
    }

    #[test]
    fn an_ask_is_answered_with_its_cards_keys_and_a_run_resumed_or_discarded() {
        let mut app = waiting_on(
            vec![
                ask(3, "@developer", "cargo test", &["cargo test"]),
                request(4, 0),
            ],
            &[7],
        );
        press(&mut app, KeyCode::Up);
        press(&mut app, KeyCode::Enter);
        settle(&mut app);
        assert!(
            hint_line(&app)
                .starts_with("↑/↓ item · tab pick · 1–4 allow · y allow for this run · n deny"),
            "{}",
            hint_line(&app)
        );
        assert!(
            press(&mut app, KeyCode::Char('e')).is_empty(),
            "its command is edited where it was asked"
        );
        for key in ['r', 'd'] {
            assert!(
                press(&mut app, KeyCode::Char(key)).is_empty(),
                "{key} acts on a run, not an ask"
            );
        }
        assert_eq!(
            press(&mut app, KeyCode::Char('4')),
            [Effect::Request(Request::Resolve {
                id: 3,
                answer: GrantScope::Team,
                command: None,
            })]
        );
        press(&mut app, KeyCode::Down);
        settle(&mut app);
        assert!(
            hint_line(&app).starts_with("↑/↓ item · tab pick · y start it · n start nothing"),
            "{}",
            hint_line(&app)
        );
        press(&mut app, KeyCode::Down);
        assert_eq!(app.waiting_selected(), Some(Item::Run(7)));
        assert!(hint_line(&app).starts_with("↑/↓ item · r resume · d discard"));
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

        // `o` opens where it arose: the ask's channel.
        press(&mut app, KeyCode::Up);
        press(&mut app, KeyCode::Up);
        press(&mut app, KeyCode::Char('o'));
        assert_eq!(
            (app.screen, app.current.as_str()),
            (Screen::Chat, "@developer")
        );
    }

    /// What arose on a card is seen on the card: a card has no chat.
    #[test]
    fn o_opens_the_card_an_ask_or_a_run_is_on() {
        let on_a_card = |app: &mut App| {
            press(app, KeyCode::Up);
            assert!(hint_line(app).contains("o its card"), "{}", hint_line(app));
            press(app, KeyCode::Char('o'));
            assert_eq!((app.screen, app.board.open), (Screen::Board, Some(61)));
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
        press(&mut app, KeyCode::Up);
        press(&mut app, KeyCode::Enter);
        settle(&mut app);
        assert!(
            hint_line(&app)
                .starts_with("↑/↓ item · tab pick · y accept it · e edit it first · n reject it"),
            "{}",
            hint_line(&app)
        );
        assert_eq!(
            press(&mut app, KeyCode::Char('e')),
            [Effect::Edit(Editing::Proposal(6))]
        );
    }

    #[test]
    fn a_proposal_is_accepted_or_rejected_and_never_kept_as_a_grant() {
        let mut app = waiting_on(vec![proposal(6, 0)], &[]);
        press(&mut app, KeyCode::Up);
        press(&mut app, KeyCode::Enter);
        settle(&mut app);
        assert!(
            hint_line(&app).starts_with("↑/↓ item · tab pick · y accept it · n reject it"),
            "{}",
            hint_line(&app)
        );
        for key in ['2', '3', '4', 'e', 'r', 'd'] {
            assert!(press(&mut app, KeyCode::Char(key)).is_empty(), "{key}");
        }
        assert_eq!(
            press(&mut app, KeyCode::Char('y')),
            [Effect::Request(Request::Resolve {
                id: 6,
                answer: GrantScope::Once,
                command: None,
            })]
        );
        let mut app = waiting_on(vec![proposal(6, 0)], &[]);
        press(&mut app, KeyCode::Up);
        settle(&mut app);
        assert_eq!(
            press(&mut app, KeyCode::Char('n')),
            [Effect::Request(Request::Resolve {
                id: 6,
                answer: GrantScope::Deny,
                command: None,
            })]
        );
    }
}
