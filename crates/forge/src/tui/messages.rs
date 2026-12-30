//! The messages of each chat that the TUI has loaded: the newest page
//! when a chat opens, what's posted from then on, and the older pages
//! scrolling up asks for, each message once and in forged's order. It also
//! owns a chat's place: which message you're reading, so nothing that
//! comes in moves it. A card is a chat of its own here (`card_page`).
//! How rows are laid out, and so where a scroll ends up, is the chat
//! view's.

use super::app::{App, Effect, Request, Screen, board};
use super::folds::Line;
use super::keys::KeyMode;
use super::{notices, view};
use crate::replies::Reply;
use forge::text::clean;
use forge_proto::{ApprovalNotice, AskEnded, CardNews, MessageInfo};
use std::collections::HashSet;

/// The messages a page holds.
const PAGE: u32 = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Author {
    You,
    /// A command you ran with `!`, and what it printed.
    Shell,
    Bot,
    Forge,
    /// Written by this TUI, not stored anywhere.
    Local,
    /// Why what was said here didn't load, where it's missing. Of this TUI
    /// too, and gone once it loads.
    Unread,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub id: Option<String>,
    /// forged's number for a stored message: the order they're in.
    pub seq: Option<i64>,
    pub author: String,
    pub kind: Author,
    pub text: String,
    pub ts_ms: i64,
    /// The run that wrote it, for bot replies and run notices.
    pub run_id: Option<String>,
    /// A bot reply's number in its run, if forged numbered it.
    pub reply: Option<u32>,
    /// Hidden from bots until you share it (spec §6.5).
    pub hidden: bool,
    /// For a notice from Forge about an approval: the one it asks or
    /// answers.
    pub approval: Option<ApprovalNotice>,
    /// For what Forge says of a card's work: that it came in, or why not.
    pub news: Option<CardNews>,
    /// For what Forge says of your Claude limit when it stops a run: when it
    /// resets.
    pub limit_resets_at_ms: Option<i64>,
}

impl Entry {
    /// What the chat's place holds on to; none for a line of the TUI's own.
    pub fn spot(&self) -> Option<Spot> {
        match (&self.run_id, self.reply) {
            (Some(run), Some(number)) => Some(Spot::Reply(Reply {
                run_id: run.clone(),
                number,
            })),
            _ => self.seq.map(Spot::Message),
        }
    }
}

impl Entry {
    /// What this TUI itself says at `ts_ms`, stored nowhere.
    fn ours(kind: Author, text: String, ts_ms: i64) -> Self {
        Self {
            id: None,
            seq: None,
            author: "forge".into(),
            kind,
            text,
            ts_ms,
            run_id: None,
            reply: None,
            hidden: false,
            approval: None,
            news: None,
            limit_resets_at_ms: None,
        }
    }
}

impl From<MessageInfo> for Entry {
    fn from(m: MessageInfo) -> Self {
        let hidden = m.hidden();
        let kind = match m.author_kind.as_str() {
            "you" => Author::You,
            "shell" => Author::Shell,
            "forge" => Author::Forge,
            _ => Author::Bot,
        };
        Self {
            id: Some(m.id),
            seq: Some(m.seq),
            author: m.author,
            kind,
            text: clean(&m.text),
            ts_ms: m.ts_ms,
            run_id: m.run_id,
            reply: m.reply,
            hidden,
            approval: m.approval.map(notices::taken),
            // Only Forge has news of a card's work or says what your limit
            // does, whatever a message says.
            news: m.news.filter(|_| kind == Author::Forge),
            limit_resets_at_ms: m.limit_resets_at_ms.filter(|_| kind == Author::Forge),
        }
    }
}

/// A message that can be found again however many come before or after it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Spot {
    /// What the card asks for, first on its page.
    Text,
    /// A stored message, by forged's number for it.
    Message(i64),
    /// A bot's reply: the same one while it's written and once it's stored.
    Reply(Reply),
    /// Where a run that wrote nothing stands, by its id.
    Run(String),
    /// The line that counts what a run did. It keeps the row it's on, though
    /// the messages under it end above the pane's last row.
    Steps(Box<Line>),
}

/// Where the open chat is scrolled to.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Place {
    /// At the newest message, following what comes.
    #[default]
    Newest,
    /// The pane's top row is `lines` rows below the first row of `spot`
    /// (above it when negative), or of the chat when there's no spot.
    At { spot: Option<Spot>, lines: isize },
}

/// The messages before the oldest one loaded.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Older {
    /// None that the TUI knows of.
    #[default]
    None,
    Unloaded,
    Loading,
    /// They didn't load, and why.
    Failed(String),
}

/// A page of a chat's messages, oldest first.
#[derive(Debug, Clone)]
pub struct Page {
    messages: Vec<MessageInfo>,
    /// Whether the chat has messages before these.
    more: bool,
}

impl Page {
    /// How many messages to ask forged for: one more than a page, which
    /// tells the chat's start from a page that just ends there.
    pub const ASK: u32 = PAGE + 1;

    /// forged's answer to [`Page::ASK`] messages, oldest first.
    pub fn new(mut messages: Vec<MessageInfo>) -> Self {
        let page = usize::try_from(PAGE).unwrap_or(usize::MAX);
        let extra = messages.len().saturating_sub(page);
        messages.drain(..extra);
        Self {
            messages,
            more: extra > 0,
        }
    }

    /// How the asks its messages are about ended, of those that have.
    fn ended(&self) -> impl Iterator<Item = (u64, AskEnded)> + '_ {
        let told = |m: &MessageInfo| Some((m.approval.as_ref()?.id(), m.ended?));
        self.messages.iter().filter_map(told)
    }

    fn older(&self) -> Older {
        if self.more {
            Older::Unloaded
        } else {
            Older::None
        }
    }
}

#[derive(Debug, Default)]
pub struct ChatLog {
    pub entries: Vec<Entry>,
    ids: HashSet<String>,
    loaded: bool,
    pub older: Older,
}

impl ChatLog {
    /// A message just posted, or posted while forged was out of reach: in
    /// its place by forged's number, which is the end but for one that a
    /// page read after a reconnect overtook.
    pub fn posted(&mut self, message: MessageInfo) {
        if !self.ids.insert(message.id.clone()) {
            return;
        }
        let later = |e: &Entry| e.seq.is_some_and(|seq| seq > message.seq);
        let at = self.entries.iter().position(later);
        let at = at.unwrap_or(self.entries.len());
        self.entries.insert(at, message.into());
    }

    /// Whether the chat's newest page is here.
    pub fn is_loaded(&self) -> bool {
        self.loaded
    }

    /// Where message `id` is found in the chat, if it's loaded.
    pub fn spot_of(&self, id: &str) -> Option<Spot> {
        let entry = self.entries.iter().find(|e| e.id.as_deref() == Some(id));
        entry.and_then(Entry::spot)
    }

    /// The chat's newest page. Read again after a reconnect, it says
    /// nothing new of what comes before the older pages already here.
    fn newest(&mut self, page: Page) {
        if !self.loaded {
            self.older = page.older();
        }
        self.loaded = true;
        self.entries.retain(|e| e.kind != Author::Unread);
        self.merge(page.messages);
    }

    /// Its newest page didn't load, and why: said where messages are missing,
    /// over those that came by themselves, or under what was here when it was
    /// read again. It stays there until the page loads.
    fn unread(&mut self, why: &str, now_ms: i64) {
        let why = clean(why.trim().trim_end_matches('.'));
        let said = self.entries.iter_mut().find(|e| e.kind == Author::Unread);
        if let Some(said) = said {
            said.text = why;
        } else if self.loaded {
            self.entries.push(Entry::ours(Author::Unread, why, now_ms));
        } else {
            // Before anything that has a time.
            self.entries.insert(0, Entry::ours(Author::Unread, why, 0));
        }
    }

    /// Whether its newest page didn't load the last time it was asked for.
    pub fn is_unread(&self) -> bool {
        self.entries.iter().any(|e| e.kind == Author::Unread)
    }

    /// Start loading the page before the oldest message here, unless one
    /// is on its way or there's none: the number it ends before.
    fn load_older(&mut self) -> Option<i64> {
        if matches!(self.older, Older::None | Older::Loading) {
            return None;
        }
        let before = self.entries.iter().find_map(|e| e.seq)?;
        self.older = Older::Loading;
        Some(before)
    }

    fn older_came(&mut self, answer: Result<Page, String>) {
        match answer {
            Ok(page) => {
                self.older = page.older();
                self.merge(page.messages);
            }
            Err(why) => self.older = Older::Failed(why.trim().trim_end_matches('.').to_string()),
        }
    }

    /// Take `messages` in, those already here once: stored ones in
    /// forged's order, each of the TUI's own lines after the message it
    /// followed, or by time if it followed none.
    fn merge(&mut self, messages: Vec<MessageInfo>) {
        let new: Vec<Entry> = messages
            .into_iter()
            .filter(|m| self.ids.insert(m.id.clone()))
            .map(Entry::from)
            .collect();
        let mut follows = None;
        let mut ordered: Vec<(Option<i64>, Entry)> = Vec::new();
        for e in std::mem::take(&mut self.entries) {
            follows = e.seq.or(follows);
            let earlier = || new.iter().rfind(|n| n.ts_ms <= e.ts_ms);
            let after = follows.or_else(|| earlier().and_then(|n| n.seq));
            ordered.push((after, e));
        }
        ordered.extend(new.into_iter().map(|e| (e.seq, e)));
        ordered.sort_by_key(|(after, e)| (*after, e.seq.is_none()));
        self.entries = ordered.into_iter().map(|(_, e)| e).collect();
    }
}

impl App {
    /// A chat's newest messages, loaded.
    pub(super) fn history(&mut self, channel: String, page: Page) -> Vec<Effect> {
        self.asks.have_ended(page.ended());
        self.logs.entry(channel).or_default().newest(page);
        let mut effects = self.look_on();
        effects.extend(self.fill_page());
        effects.extend(self.offer_launch());
        effects
    }

    /// The newest messages of `channel` didn't load, and why.
    pub(super) fn history_unread(&mut self, channel: String, why: &str) -> Vec<Effect> {
        if channel == *self.here() {
            self.search = None;
        }
        let log = self.logs.entry(channel).or_default();
        log.unread(why, self.now_ms);
        Vec::new()
    }

    /// The messages before those of `channel`, or why they didn't load.
    pub(super) fn older_came(
        &mut self,
        channel: String,
        answer: Result<Page, String>,
    ) -> Vec<Effect> {
        let here = channel == *self.here();
        if let Ok(page) = &answer {
            self.asks.have_ended(page.ended());
        }
        self.logs.entry(channel).or_default().older_came(answer);
        if here && let Older::Failed(why) = self.older().clone() {
            self.looking_failed(&why);
        }
        let mut effects = self.look_on();
        effects.extend(self.fill_page());
        effects
    }

    /// Ask for the messages before the loaded ones while what says that
    /// there are some is in view: a page of lines that are folded leaves the
    /// chat short, or empty. After a load that failed it's yours to ask.
    pub(super) fn fill_page(&mut self) -> Vec<Effect> {
        let short = self.shows_a_place()
            && self.search.is_none()
            && *self.older() == Older::Unloaded
            && view::older_in_view(self);
        if short { self.load_older() } else { Vec::new() }
    }

    /// Ask for the messages here before the loaded ones, unless they're on
    /// their way or there are none.
    pub(super) fn load_older(&mut self) -> Vec<Effect> {
        let channel = self.here().into_owned();
        let log = self.logs.get_mut(&channel);
        let Some(before) = log.and_then(ChatLog::load_older) else {
            return Vec::new();
        };
        vec![Effect::Request(Request::LoadOlder { channel, before })]
    }

    /// Scroll the chat `by` rows down, or up when negative. Up to the
    /// oldest message that's loaded, the ones before it are asked for;
    /// after they failed to load, only from where the row that says why
    /// shows from its start, so it can be read first. It ends looking for a
    /// message: the chat goes where you take it.
    pub(super) fn scroll_chat(&mut self, by: isize) -> Vec<Effect> {
        self.search = None;
        let scrolled = view::scroll_chat(self, by);
        self.go_to(scrolled.place);
        let wanted = match self.older() {
            Older::Failed(_) => scrolled.read_older,
            _ => scrolled.at_oldest,
        };
        if by >= 0 || !wanted {
            return Vec::new();
        }
        self.load_older()
    }

    /// Whether `end` goes to the newest message: it's the end of the text
    /// when you've written some.
    pub fn end_is_newest(&self) -> bool {
        *self.place_here() != Place::Newest && self.ends_are_the_places()
    }

    /// Whether `home` goes to what the card asks for, on its page.
    pub fn home_is_the_text(&self) -> bool {
        self.card_page().is_some() && self.ends_are_the_places()
    }

    /// Whether `home` and `end` are the ends of what was said here, and not
    /// of what you write or of a list.
    pub(super) fn ends_are_the_places(&self) -> bool {
        match self.key_mode() {
            KeyMode::Typing(_) => self.shows_a_place() && self.composer.is_empty(),
            KeyMode::Navigating(Screen::Chat) => self.composer.is_empty(),
            KeyMode::Within(Screen::Card) => true,
            KeyMode::Card { .. } => self.in_project().is_some(),
            _ => false,
        }
    }

    /// `home`: what the card asks for, from its first row.
    pub(super) fn show_the_text(&mut self) {
        self.search = None;
        self.go_to(view::first_place(self));
    }

    /// A line from the TUI itself in the place you're in.
    pub fn note(&mut self, text: &str) {
        let here = self.here().into_owned();
        self.note_in(here, text);
    }

    /// A line from the TUI itself in the place `channel`.
    pub(super) fn note_in(&mut self, channel: String, text: &str) {
        let log = self.logs.entry(channel).or_default();
        log.entries
            .push(Entry::ours(Author::Local, text.to_string(), self.now_ms));
    }

    /// Open the factory's chat or a project's, and load what it needs.
    #[cfg(test)]
    pub fn open(&mut self, channel: &str) -> Vec<Effect> {
        self.turn_to_chat(channel);
        self.load_chat()
    }

    /// Turn to the factory's chat or a project's where you left it, the first
    /// time at its newest message, with nothing loaded yet. The board is of
    /// its cards.
    pub(super) fn turn_to_chat(&mut self, channel: &str) {
        self.folds.left();
        self.search = None;
        self.composer.unconfirm();
        self.unsay();
        if self.current != channel {
            self.leave_card();
            let place = self.places.remove(channel).unwrap_or_default();
            let place = std::mem::replace(&mut self.place, place);
            let left = std::mem::replace(&mut self.current, channel.to_string());
            self.places.insert(left, place);
            self.files_may_be_old();
        }
        self.show_board_of_picked();
        self.settle_project();
    }

    /// Ask for what the open chat needs and hasn't been asked for: its board,
    /// what was said there, and the files it names.
    pub(super) fn load_chat(&mut self) -> Vec<Effect> {
        let mut effects = board(self.board.load());
        if !self.logs.get(&self.current).is_some_and(|l| l.loaded) {
            effects.push(Effect::Request(Request::LoadHistory(self.current.clone())));
        }
        effects.extend(self.load_old_files());
        effects.extend(self.fill_page());
        effects
    }

    /// Ask for the newest messages on card `number`: from then on what's
    /// posted there comes as it does in a chat.
    pub(super) fn read_card(number: u64) -> Effect {
        Effect::Request(Request::LoadHistory(format!("#{number}")))
    }

    /// What's written on card `number`, once its newest page is here.
    pub fn on_card(&self, number: u64) -> Option<&ChatLog> {
        let log = self.logs.get(&format!("#{number}"));
        log.filter(|log| log.is_loaded())
    }

    /// The place you're in, once anything of it is here.
    pub fn log_here(&self) -> Option<&ChatLog> {
        self.logs.get(&*self.here())
    }

    /// What was said in the place you're in, as far as it's loaded.
    pub fn entries(&self) -> &[Entry] {
        self.log_here().map_or(&[], |log| &log.entries)
    }

    /// What's known of the messages here before the loaded ones.
    pub fn older(&self) -> &Older {
        self.log_here().map_or(&Older::None, |log| &log.older)
    }
}

#[cfg(test)]
pub(crate) mod tests;
