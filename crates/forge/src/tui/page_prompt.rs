//! The prompt under a page (spec §17.3): the composer the chat has, under
//! every page, so that you can ask a bot from wherever you are; on a card
//! (`card_page`) it writes there, and on a bot's page or an ask to that bot.
//! Here is where such a message goes, what it says it's about, and what came
//! of it. Its keys are the composer's (`keys`), and it's drawn by
//! `view::page_prompt`.

use super::app::{App, Connection, Focus, Part, Screen};
use super::composer::{Composer, Outgoing, Posted};
use super::to_card::{self, Does, Plan};
use super::waiting::Item;
use forge::mentions::mentions;
use forge::text::card_of;
use forge_proto::{ALL, LEAD_CHAT};

/// What a message written under a page is about: the page, and what's
/// picked on it if that has a number. Its last line says so. It holds
/// numbers and no words: a title, a name or a path is somebody else's, and
/// in your message it would read as yours.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum About {
    /// What waits on you, and which of it is lit.
    Waiting(Option<Item>),
    /// A bot's pages: whose they are, `work` says.
    Bot,
    /// A project's page or what it's about, and the card that's picked there.
    Project(Option<u64>),
    /// A project's files: the lit one, by its number.
    ProjectFile(u64),
    /// A card's own page: what you write there is said on the card.
    Card(u64),
    Knowledge,
    /// The factory page's lists, on anything but a run: a bot or a routine
    /// has a name and no number.
    Factory,
    /// The picked run.
    Runs(Option<u64>),
    Log,
    Settings,
}

impl About {
    /// What's picked, by its number, for the prompt's rule.
    pub fn picked(self) -> Option<String> {
        match self {
            Self::Project(card) => card.map(|n| format!("#{n}")),
            // `run` before it: `#152` alone would be a card's number.
            Self::Runs(run) => run.map(|n| format!("run #{n}")),
            // The page's title says it, or its list, where a file has a name
            // and no number.
            Self::Waiting(_)
            | Self::Bot
            | Self::ProjectFile(_)
            | Self::Card(_)
            | Self::Knowledge
            | Self::Factory
            | Self::Log
            | Self::Settings => None,
        }
    }

    /// The last line of what's posted from the page, which says so. None
    /// where the message is for a bot or a card, and stands with them. forged
    /// knows these lines (`forge_core::chat::stop`), so they keep the names
    /// they have there.
    pub fn line(self) -> Option<String> {
        let page = match self {
            Self::Waiting(_) | Self::Bot | Self::Card(_) => return None,
            Self::Project(_) | Self::ProjectFile(_) => "projects",
            Self::Knowledge => "knowledge",
            Self::Factory | Self::Runs(_) | Self::Log => "factory",
            Self::Settings => "settings",
        };
        let on = match self {
            Self::Runs(None) => Some("runs".into()),
            Self::Log => Some("log".into()),
            Self::ProjectFile(file) => Some(format!("file {file}")),
            about => about.picked(),
        };
        Some(match on {
            Some(on) => format!("from {page} · {on}"),
            None => format!("from {page}"),
        })
    }

    /// Whether `other` is about the same page, whatever is picked there. A
    /// project's pages are one: when a file is removed, what you wrote about
    /// it is about the project.
    fn is_the_page_of(self, other: Self) -> bool {
        let page = |about| match about {
            Self::ProjectFile(_) => Self::Project(None),
            about => about,
        };
        std::mem::discriminant(&page(self)) == std::mem::discriminant(&page(other))
    }
}

/// What the prompt's rule says of the last `⏎` there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Said {
    /// It was posted in `channel`.
    Sent { channel: String, posted: Posted },
    /// It stands on `card`, and you're elsewhere.
    OnCard { card: u64, does: Does },
    /// It stands on the card whose page this is, and named somebody who
    /// can't be asked there.
    Wrong(String),
    /// Why it wasn't; what you wrote is still in the prompt.
    Refused(String),
    /// Why an earlier message wasn't: another draft is in the prompt, and
    /// the message stands in `channel`, which isn't on screen.
    NotSent { channel: String, why: String },
    /// `card` was open and isn't one of `project`'s any more.
    Gone { card: u64, project: String },
    /// The file you read is one of the project's no more.
    FileRemoved,
    /// The place you were in, by its name, isn't there any more.
    PlaceGone(String),
    /// Why your no wasn't: its ask is gone, and your words stand in `place`,
    /// which isn't on screen.
    NoNotSent { place: String, why: String },
    /// The ask you had begun to write about went, and what you wrote is in
    /// `place` now.
    Moved { what: Written, place: String },
    /// The project or the bot of this name went, or several did, and what you
    /// had begun to write there is in the factory's chat now.
    DraftKept(Option<String>),
}

/// What you wrote about an ask that went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Written {
    /// A message you had begun.
    Draft,
    /// Why you say no.
    Words,
    /// Both, and they went to the same place.
    WordsAndDraft,
}

/// What the prompt keeps besides what you write, which is the composer's.
#[derive(Debug, Default)]
pub struct PagePrompt {
    /// What you're writing about, from when the keys came to the prompt: a
    /// card or a run that comes meanwhile doesn't change it, but another of a
    /// project's files does once you light it.
    about: Option<About>,
    /// Where that goes and to whom, if it's about what waits on you: that may
    /// go meanwhile, and what you write is still for the one who asked.
    to: Option<(String, Option<String>)>,
    /// What came of the last `⏎`, and what the composer held then: it's
    /// said until you write.
    said: Option<(Said, String)>,
    /// Where the words of a no went, its ask being gone, and whether a draft
    /// went there with them: kept until you're where you go, when the rule
    /// says it unless that's there.
    pub(super) words_went: Option<(String, Written)>,
    /// The message you confirmed last and what it was to do, until forged
    /// says what it did.
    confirmed: Option<(Outgoing, Plan)>,
}

impl App {
    /// Whether the page you're on has a prompt under it.
    pub fn has_page_prompt(&self) -> bool {
        self.about_now().is_some()
    }

    /// Whether the screen you're on has the prompt at its foot, hidden or
    /// not: the chat, but for the form that makes the first factory in its
    /// place, and every page that has one.
    pub fn has_prompt(&self) -> bool {
        let chat = self.screen == Screen::Chat && self.new_factory_form().is_none();
        chat || self.has_page_prompt()
    }

    /// Whether the prompt is drawn. Hidden, it still is while you write in
    /// it, confirm a message there or are at an ask in it, and while it
    /// says what came of a message: the keys are never in a prompt you
    /// can't see.
    pub fn prompt_shown(&self) -> bool {
        let needed = self.focus() == Focus::Typing
            || self.page_said().is_some()
            || self.board_notice().is_some()
            || !matches!(self.composer, Composer::Draft(_));
        self.has_prompt() && (!self.prompt_off || needed)
    }

    /// `⇧tab`: hide the prompt that's there, or show it again.
    pub(super) fn switch_prompt(&mut self) {
        if self.prompt_shown() {
            self.hide_prompt();
        } else {
            self.show_prompt();
        }
    }

    /// Show the prompt at the foot of every screen from now on.
    pub(super) fn show_prompt(&mut self) {
        self.keep_line_shown(|app| app.prompt_off = false);
    }

    /// Hide the prompt until you write. The keys go to the screen over it,
    /// and what you wrote is kept as a draft.
    pub(super) fn hide_prompt(&mut self) {
        self.keep_line_shown(|app| {
            app.prompt_off = true;
            app.unsay();
            app.composer.unconfirm();
            if app.focus() == Focus::Typing {
                app.put_keys(Focus::Within);
            }
        });
    }

    /// The page you're on, with what's picked on it now. None in a chat, on
    /// what opens from a chat, and while there's no factory to ask.
    pub(super) fn about_now(&self) -> Option<About> {
        if self.connection == Connection::NoFactory {
            return None;
        }
        match self.screen {
            Screen::Chat => None,
            Screen::Waiting => Some(About::Waiting(self.waiting_selected())),
            Screen::Work | Screen::Memory => Some(About::Bot),
            Screen::Project | Screen::About => Some(About::Project(self.card_at())),
            Screen::ProjectFiles => {
                let lit = self.lit_file().filter(|_| !self.is_adrift());
                Some(lit.map_or(About::Project(None), |lit| About::ProjectFile(lit.number)))
            }
            Screen::Card => self.board.open.map(About::Card),
            Screen::Knowledge => Some(About::Knowledge),
            Screen::Factory => Some(match self.factory.part {
                Part::Overview => match self.selected_run() {
                    Some(run) => About::Runs(Some(run.number)),
                    None => About::Factory,
                },
                Part::Used | Part::Routines | Part::Connections => About::Factory,
                Part::Runs => About::Runs(self.selected_run().map(|run| run.number)),
                Part::Log => About::Log,
            }),
            Screen::Settings => Some(About::Settings),
        }
    }

    /// What a message written under this page is about; none where the page
    /// has no prompt.
    pub fn page_about(&self) -> Option<About> {
        let now = self.about_now()?;
        let writing = self.focus() == Focus::Typing;
        Some(self.page_prompt.about.filter(|_| writing).unwrap_or(now))
    }

    /// What you began to write is about, wherever the keys are now.
    pub(super) fn writes_about(&self) -> Option<About> {
        self.page_prompt.about
    }

    /// What the prompt's rule says of your last `⏎` there.
    pub fn page_said(&self) -> Option<&Said> {
        self.page_prompt.said.as_ref().map(|(said, _)| said)
    }

    /// Hand the keys to the prompt under the page, if it has one.
    pub(super) fn write_here(&mut self) {
        if !self.has_page_prompt() {
            return;
        }
        // Who a message starts depends on where it's written.
        self.composer.unconfirm();
        self.settle_adrift();
        let about = self.about_now();
        let waits = about.filter(|about| matches!(about, About::Waiting(_)));
        self.page_prompt = PagePrompt {
            about,
            to: waits.map(|about| (self.page_place(about), self.page_bot(about))),
            ..PagePrompt::default()
        };
        self.put_keys(Focus::Typing);
    }

    /// What you write is about something else from now on. Who it starts may
    /// be too, so a message being confirmed is a draft again.
    pub(super) fn turn_draft_to(&mut self, about: About) {
        self.composer.unconfirm();
        self.page_prompt.about = Some(about);
    }

    /// Another screen shows: what was said on the last one goes, and a
    /// message being confirmed there is a draft again. Where the words of a
    /// no went is yet to be said.
    pub(super) fn left_page(&mut self) {
        self.leave_no();
        self.page_prompt = PagePrompt {
            words_went: self.page_prompt.words_went.take(),
            ..PagePrompt::default()
        };
        self.composer.unconfirm();
    }

    /// What was said of the last `⏎` goes once you write.
    pub(super) fn wrote_on(&mut self) {
        let text = self.composer.text();
        if self
            .page_prompt
            .said
            .as_ref()
            .is_some_and(|(_, over)| over != text)
        {
            self.unsay();
        }
    }

    /// A message that wasn't sent speaks for itself once the place it stands
    /// in is on screen, and so do the words of a no whose ask is gone.
    pub(super) fn settle_said(&mut self) {
        if self.shows_a_place() && matches!(self.page_said(), Some(Said::NotSent { .. })) {
            self.unsay();
        }
        let went = self.page_prompt.words_went.take();
        if let Some((place, what)) = went.filter(|(place, _)| !self.shows(place)) {
            self.say_on_page(Said::Moved { what, place });
        }
    }

    /// Say nothing more of the last `⏎`.
    pub(super) fn unsay(&mut self) {
        self.page_prompt.said = None;
    }

    /// Keep what `message` was confirmed to do, if it was, until forged says
    /// what it did.
    pub(super) fn keep_plan(&mut self, message: &Outgoing) {
        let plan = self.composer.plan().cloned();
        self.page_prompt.confirmed = plan.map(|plan| (message.clone(), plan));
    }

    /// Where `sent` stands and what came of it there, if forged put it on a
    /// card.
    fn on_a_card(&mut self, sent: &Outgoing, posted: &Posted) -> Option<Said> {
        let kept = &mut self.page_prompt.confirmed;
        let planned = kept.take_if(|(message, _)| message == sent);
        let card = card_of(&posted.channel)?;
        let does = to_card::came(posted, planned.as_ref().map(|(_, plan)| plan));
        Some(Said::OnCard { card, does })
    }

    /// What came of a message sent from the chat: what's wrong with it, and
    /// where it is if it isn't among the messages, while you're still there.
    pub(super) fn posted_from_chat(&mut self, sent: &Outgoing, posted: &Posted) {
        self.note_unknown(posted);
        let here = self.screen == Screen::Chat && self.current == sent.channel;
        if let Some(said) = self.on_a_card(sent, posted).filter(|_| here) {
            self.say_on_page(said);
        }
    }

    pub(super) fn say_on_page(&mut self, said: Said) {
        self.page_prompt.said = Some((said, self.composer.text().to_string()));
    }

    /// Say on the prompt's rule why `⏎` sent nothing.
    pub(super) fn refuse(&mut self, why: String) {
        self.say_on_page(Said::Refused(why));
    }

    /// Where what's written under a page about `about` goes: on the card
    /// whose page it is, from a project's pages into its chat, to where an
    /// ask stands, and to the factory's chat from every other page.
    pub(super) fn page_place(&self, about: About) -> String {
        if let Some((place, _)) = self.began_to(about) {
            return place.clone();
        }
        match about {
            About::Card(card) => format!("#{card}"),
            About::Project(_) | About::ProjectFile(_) => self.current.clone(),
            About::Waiting(item) => {
                let place = item.and_then(|item| self.arose_in(item));
                // What was said to a bot alone has no page any more.
                let place = place.filter(|place| !place.starts_with('@'));
                place.unwrap_or(LEAD_CHAT).into()
            }
            About::Bot
            | About::Knowledge
            | About::Factory
            | About::Runs(_)
            | About::Log
            | About::Settings => LEAD_CHAT.into(),
        }
    }

    /// Where what you're writing about `about` was to go when you began, if
    /// that's kept.
    fn began_to(&self, about: About) -> Option<&(String, Option<String>)> {
        let writing = self.focus() == Focus::Typing && self.page_prompt.about == Some(about);
        self.page_prompt.to.as_ref().filter(|_| writing)
    }

    /// The bot that what's written about `about` is for unless it names
    /// another: whose page it is, or who asks.
    pub(super) fn page_bot(&self, about: About) -> Option<String> {
        if let Some((_, bot)) = self.began_to(about) {
            return bot.clone();
        }
        let bot = match about {
            About::Bot => Some(self.work.bot.as_str()),
            About::Waiting(item) => self.who_waits(item?),
            _ => None,
        };
        let known = |bot: &&str| self.bots.iter().any(|known| known.id == *bot);
        bot.filter(known).map(String::from)
    }

    /// Why `text`, written under a page that isn't a card's, can't be sent:
    /// nobody would read it.
    pub(super) fn reads_it(&self, text: &str) -> Result<(), String> {
        let named: Vec<&str> = mentions(text).into_iter().map(|(_, name)| name).collect();
        // Until forged has listed the bots, it's the one to refuse a name.
        let connected = matches!(self.connection, Connection::Connected { .. });
        let unlisted = self.bots.is_empty() && !connected;
        let bot = |name: &str| {
            name == ALL || self.called(name).is_some() || (unlisted && !self.is_you(name))
        };
        if named.iter().any(|name| bot(name)) {
            return Ok(());
        }
        // A name nobody has is a slip: the lead isn't who you meant.
        if let Some(nobody) = named.iter().find(|name| !self.is_you(name)) {
            return Err(format!("No bot is called @{nobody}."));
        }
        match self.lead() {
            Some(_) => Ok(()),
            None if self.projects.list.is_empty() => {
                Err("Name a bot with @: who leads isn't loaded yet.".into())
            }
            None => Err("Name a bot with @: the factory's files don't say who leads.".into()),
        }
    }

    /// What came of a message sent from a page: said over the prompt, or in
    /// the chat where there's none.
    pub(super) fn posted_from_page(
        &mut self,
        about: About,
        sent: Outgoing,
        answer: Result<Posted, String>,
    ) {
        // Else you've gone on to something else, or write already.
        let there = match about {
            About::Card(card) => self.card_page() == Some(card),
            _ => self
                .about_now()
                .is_some_and(|now| now.is_the_page_of(about)),
        };
        let waits = there && self.focus() != Focus::Typing;
        match answer {
            // The message stands on the page itself: only what's wrong with
            // it is left to say.
            Ok(posted) if self.card_page().is_some_and(|n| about == About::Card(n)) => {
                match Self::nobody_on_card(&posted.unknown) {
                    Some(wrong) if waits => self.say_on_page(Said::Wrong(wrong)),
                    Some(wrong) => self.note(&wrong),
                    None => {}
                }
            }
            Ok(posted) if waits => {
                let on_card = self.on_a_card(&sent, &posted);
                let channel = sent.channel;
                self.say_on_page(on_card.unwrap_or(Said::Sent { channel, posted }));
            }
            Ok(posted) => self.note_unknown(&posted),
            Err(why) => self.not_posted(sent, why),
        }
    }

    /// `sent` wasn't posted, and why. It's the draft again of the place it
    /// was for, whose prompt says why if you're there. Elsewhere that place
    /// itself does, and also what you wrote if another draft is there.
    pub(super) fn not_posted(&mut self, sent: Outgoing, why: String) {
        let draft = sent.draft();
        let Outgoing { channel, text, .. } = sent;
        let here = self.writes_in(&draft);
        if !self.give_back(&draft, &text) {
            let why = why.trim_end_matches('.').to_string();
            let note = format!("{why}. You wrote: {text}");
            self.note_in(channel.clone(), &note);
            // Where no messages show, only the prompt can say it.
            if here && !self.shows_a_place() {
                self.say_on_page(Said::NotSent { channel, why });
            }
        } else if here {
            self.refuse(why);
        } else {
            self.note_in(channel, &why);
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;
