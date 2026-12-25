//! Completion in the composer (spec §6.4, §6.5, §17.3): the one list that
//! shows above what you write and says what it could become. A `/` lists
//! commands and then a command's arguments, an `@` the bots you can ask,
//! and a `!` what your shell could run. This module says what the list
//! holds; `keys::palette` what the keys do with it, and `view::palette`
//! draws it.
//!
//! What a `!` could become is worked out by the runtime off the key path
//! (`shell::complete`) and arrives here as a message; nothing typed is
//! ever run to complete it, and no completion is sent to forged.

use super::app::{App, Composer, Focus, Screen};
use super::commands;
use forge::text::clean;
use forge_proto::BotInfo;

/// What an item of the list is, which is how the list draws it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A word: a command, a run's number, `@all`, a program, a path.
    Word,
    /// A bot, drawn with its spark before it.
    Bot,
    /// A whole command from your shell's history: tab doesn't fill it in
    /// unless you picked it.
    History,
}

/// One thing what you're typing could become.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// The byte of the composer's text it replaces from, to the end.
    pub from: usize,
    /// What it puts there, with the space after it if you'd type one.
    pub insert: String,
    /// As the list shows it: `@developer`, `#12`, `src/`.
    pub label: String,
    /// What it is, in a few words.
    pub about: String,
    pub kind: Kind,
}

/// What is being completed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    /// A slash command's name.
    Commands,
    /// A word after a slash command.
    Arguments,
    /// A bot or person after `@`.
    Mentions,
    /// A card or a channel after `#`.
    References,
    /// A `!` command for your shell.
    Shell,
}

/// The list, while it shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Completion {
    pub what: What,
    /// The word being completed, as typed.
    pub word: String,
    pub items: Vec<Item>,
    /// The item tab fills in, an index into `items`: the one you picked
    /// with ↑/↓ while it shows, else the first that completes a word.
    pub selected: usize,
}

impl Completion {
    pub fn selected(&self) -> Option<&Item> {
        self.items.get(self.selected)
    }
}

/// What the list remembers between keys.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Completing {
    /// What the item you picked with ↑/↓ inserts, while the list shows.
    pub picked: Option<String>,
    /// The text you closed the list at with esc; it stays closed until
    /// you type.
    pub closed: Option<String>,
    /// The `!` line completions were last asked for.
    pub asked: Option<String>,
    /// The newest completions of a `!` line, and the line they are for.
    pub shell: Option<(String, Vec<Item>)>,
}

/// The words a slash command's arguments can be, by the words before the
/// one being typed. `from` is 0: the caller knows where the word starts.
pub type Offers = fn(&App, &[&str]) -> Vec<Item>;

impl App {
    /// The list, while the composer holds something it can complete.
    pub fn completion(&self) -> Option<Completion> {
        let composes = self.screen == Screen::Chat || self.has_page_prompt();
        // What's missing on a card is words, and none of them starts a bot.
        let words = self.saying_whats_missing().is_some();
        if !composes || self.focus != Focus::Typing || words {
            return None;
        }
        let Composer::Draft(writing) = &self.composer else {
            return None;
        };
        // It completes the last word: elsewhere you're changing one.
        if !writing.at_end() {
            return None;
        }
        let text = writing.text();
        let (what, word, items) = self.offered(text)?;
        let closed = self.completing.closed.as_deref() == Some(text);
        if what != What::Commands && (items.is_empty() || closed) {
            return None;
        }
        let picked = self.completing.picked.as_deref();
        let selected = items
            .iter()
            .position(|item| Some(item.insert.as_str()) == picked)
            .or_else(|| items.iter().position(|item| item.kind != Kind::History))
            .unwrap_or(0);
        Some(Completion {
            what,
            word,
            items,
            selected,
        })
    }

    /// What `text` could become, by how it starts.
    fn offered(&self, text: &str) -> Option<(What, String, Vec<Item>)> {
        let start = text.len() - text.trim_start().len();
        match text[start..].chars().next()? {
            '/' => Some(self.commands_for(text, start + 1)),
            '!' => self.shell_for(&text[start + 1..], start + 1),
            _ => self
                .mentions_for(text)
                .or_else(|| self.references_for(text)),
        }
    }

    /// A command's arguments once its name is written out and they can be
    /// completed; else the commands the first word starts.
    fn commands_for(&self, text: &str, from: usize) -> (What, String, Vec<Item>) {
        let typed = &text[from..];
        let name = typed.split_whitespace().next().unwrap_or_default();
        if let Some(found) = self.arguments_for(text, from, name) {
            return found;
        }
        let items = commands::matching(name)
            .into_iter()
            .map(|c| Item {
                from,
                insert: c.name.to_string(),
                label: format!("/{}", c.name),
                about: c.about.to_string(),
                kind: Kind::Word,
            })
            .collect();
        (What::Commands, name.to_string(), items)
    }

    /// The words the argument being typed could be, if the command before
    /// it is written out and offers any that fit.
    fn arguments_for(
        &self,
        text: &str,
        from: usize,
        name: &str,
    ) -> Option<(What, String, Vec<Item>)> {
        let offers = commands::named(name)?.offers?;
        let rest = text[from..].trim_start().strip_prefix(name)?;
        if !rest.starts_with(char::is_whitespace) {
            return None;
        }
        let word = rest.rsplit(char::is_whitespace).next().unwrap_or_default();
        let before: Vec<&str> = rest[..rest.len() - word.len()].split_whitespace().collect();
        let at = text.len() - word.len();
        let wanted = word.trim_start_matches(['#', '@']);
        let items: Vec<Item> = offers(self, &before)
            .into_iter()
            .filter(|item| item.insert.starts_with(wanted))
            .map(|item| Item { from: at, ..item })
            .collect();
        (!items.is_empty()).then(|| (What::Arguments, word.to_string(), items))
    }

    /// Who the `@` word at the end of `text` could mention (spec §6.2):
    /// the channel's bots first, then the others, then everyone and you. A
    /// bot is found by its id and, after those, by its name.
    fn mentions_for(&self, text: &str) -> Option<(What, String, Vec<Item>)> {
        let word = text.rsplit(char::is_whitespace).next()?;
        let typed = word.strip_prefix('@')?;
        if !typed
            .chars()
            .all(|c| c.is_alphanumeric() || "-_".contains(c))
        {
            return None;
        }
        let from = text.len() - word.len();
        let wanted = typed.to_lowercase();
        let starts = |word: &str| word.to_lowercase().starts_with(&wanted);
        let item = |(id, about, kind): (String, String, Kind)| Item {
            from,
            insert: format!("@{id} "),
            label: format!("@{id}"),
            about,
            kind,
        };
        let (by_id, others): (Vec<_>, Vec<_>) = self
            .mentionable()
            .into_iter()
            .partition(|(id, ..)| starts(id));
        let name_of = |id: &str| self.bots.iter().find(|b| b.id == id).map(|b| &b.name);
        let by_name = others
            .into_iter()
            .filter(|(id, ..)| name_of(id).is_some_and(|name| starts(name)));
        let items = by_id.into_iter().chain(by_name).map(item).collect();
        Some((What::Mentions, word.to_string(), items))
    }

    /// Everyone a message here can mention: an id, what it is, its kind.
    fn mentionable(&self) -> Vec<(String, String, Kind)> {
        let here = self.members_here();
        let inside = |id: &str| {
            here.as_ref()
                .is_none_or(|members| members.iter().any(|m| m == id))
        };
        let bot = |b: &BotInfo, about: String| (b.id.clone(), with_name(b, about), Kind::Bot);
        let mut out: Vec<_> = self
            .bots
            .iter()
            .filter(|b| inside(&b.id))
            .map(|b| bot(b, clean(&b.description)))
            .collect();
        let outside = self.bots.iter().filter(|b| !inside(&b.id));
        out.extend(outside.map(|b| bot(b, "not in this channel; reads only this message".into())));
        let shared = !self.current.starts_with('@');
        let all = match self.card_page() {
            // `@all` asks nobody on a card.
            Some(_) => None,
            None if self.has_page_prompt() => Some("every bot, in #all"),
            None => shared.then_some("every bot in this channel"),
        };
        out.extend(all.map(|about| ("all".into(), about.into(), Kind::Word)));
        out.push(("you".into(), "yourself; starts nothing".into(), Kind::Word));
        if let Some(handle) = &self.handle {
            out.push((
                clean(handle),
                "your handle; starts nothing".into(),
                Kind::Word,
            ));
        }
        out
    }

    /// The newest completions of the `!` line, if they're for `line` as
    /// it is now; they start at byte `from` of the composer's text.
    fn shell_for(&self, line: &str, from: usize) -> Option<(What, String, Vec<Item>)> {
        let (for_line, items) = self.completing.shell.as_ref()?;
        if for_line != line {
            return None;
        }
        let items = items
            .iter()
            .map(|item| Item {
                from: item.from + from,
                ..item.clone()
            })
            .collect();
        Some((What::Shell, line.to_string(), items))
    }

    /// The `!` line in the composer, if completions for it haven't been
    /// asked for yet; asking is the runtime's, off the key path.
    pub(super) fn shell_line_to_complete(&mut self) -> Option<String> {
        let line = match &self.composer {
            Composer::Draft(writing) if self.focus == Focus::Typing => {
                let line = writing.text().trim_start();
                line.strip_prefix('!').map(str::to_string)
            }
            _ => None,
        };
        if line.is_none() {
            self.completing.shell = None;
        }
        if self.completing.asked == line {
            return None;
        }
        self.completing.asked.clone_from(&line);
        line
    }

    /// Completions of a `!` line arrived: kept if the line is still what
    /// you've typed, else you typed on and newer ones are coming.
    pub(super) fn shell_completed(&mut self, line: String, items: Vec<Item>) {
        if self.completing.asked.as_deref() == Some(line.as_str()) {
            self.completing.shell = Some((line, items));
        }
    }
}

/// `about` with the bot's name before it, unless the name only writes its
/// id another way: `Domain expert` is `domain-expert`.
fn with_name(bot: &BotInfo, about: String) -> String {
    let letters = |text: &str| -> String {
        let kept = text
            .chars()
            .filter(|c| !c.is_whitespace() && !"-_".contains(*c));
        kept.flat_map(char::to_lowercase).collect()
    };
    let name = clean(&bot.name);
    match (letters(&name) == letters(&bot.id), about.is_empty()) {
        (true, _) => about,
        (false, true) => name,
        (false, false) => format!("{name} · {about}"),
    }
}

/// Runs a command could be about, by `fits`: `12`, shown `#12`.
fn runs(app: &App, fits: fn(forge_proto::RunStatus) -> bool) -> Vec<Item> {
    app.runs
        .iter()
        .filter(|r| fits(r.status))
        .map(|r| Item {
            from: 0,
            insert: format!("{} ", r.number),
            label: format!("#{}", r.number),
            about: format!(
                "{} · {} · in {}",
                clean(&r.bot),
                r.status,
                clean(&r.channel)
            ),
            kind: Kind::Word,
        })
        .collect()
}

/// The runs `/resume` and `/discard` take: the interrupted ones.
pub fn interrupted_runs(app: &App, before: &[&str]) -> Vec<Item> {
    if !before.is_empty() {
        return Vec::new();
    }
    runs(app, |status| status == forge_proto::RunStatus::Interrupted)
}

/// The runs `/cancel` takes: those not ended.
pub fn active_runs(app: &App, before: &[&str]) -> Vec<Item> {
    if !before.is_empty() {
        return Vec::new();
    }
    runs(app, forge_proto::RunStatus::is_active)
}

/// One fixed word a command takes first.
fn first_word(before: &[&str], word: &str, about: &str) -> Vec<Item> {
    if !before.is_empty() {
        return Vec::new();
    }
    vec![Item {
        from: 0,
        insert: format!("{word} "),
        label: word.to_string(),
        about: about.to_string(),
        kind: Kind::Word,
    }]
}

/// `/git restore`.
pub fn git_words(_: &App, before: &[&str]) -> Vec<Item> {
    first_word(before, "restore", "put a snapshot back, by its number")
}

/// `/routines pause-all` and `resume-all`.
pub fn routine_words(app: &App, before: &[&str]) -> Vec<Item> {
    let list = app.routines.list.as_ref();
    if list.is_some_and(|l| l.paused_at_ms.is_some()) {
        first_word(before, "resume-all", "let them start their bots again")
    } else {
        first_word(before, "pause-all", "none starts anything until you say so")
    }
}

/// `/instructions clear`.
pub fn instruction_words(_: &App, before: &[&str]) -> Vec<Item> {
    first_word(before, "clear", "take this channel's instructions away")
}

/// The bots among the team that `keep` keeps and `before` doesn't name.
fn bots(app: &App, before: &[&str], keep: impl Fn(&str) -> bool) -> Vec<Item> {
    let named = |id: &str| before.iter().any(|w| w.trim_start_matches('@') == id);
    app.bots
        .iter()
        .filter(|b| keep(&b.id) && !named(&b.id))
        .map(|b| Item {
            from: 0,
            insert: format!("{} ", b.id),
            label: b.id.clone(),
            about: clean(&b.description),
            kind: Kind::Bot,
        })
        .collect()
}

/// The bots `/add-bot` can add: those not in the open channel.
pub fn bots_outside(app: &App, before: &[&str]) -> Vec<Item> {
    let Some(here) = app.members_here() else {
        return Vec::new();
    };
    bots(app, before, |id| !here.iter().any(|m| m == id))
}

/// The bots `/remove-bot` can take out: those in the open channel but the
/// lead, which is in every one, and none of one that every bot is in.
pub fn bots_inside(app: &App, before: &[&str]) -> Vec<Item> {
    let Some(here) = app.members_here() else {
        return Vec::new();
    };
    let leads = |id: &str| app.lead() == Some(id);
    bots(app, before, |id| !leads(id) && here.iter().any(|m| m == id))
}

/// The bot whose memory `/memory` opens: one of them.
pub fn a_bot(app: &App, before: &[&str]) -> Vec<Item> {
    if !before.is_empty() {
        return Vec::new();
    }
    bots(app, before, |_| true)
}

/// The channels `/remove-channel` can take out: every channel but `#all`,
/// and, as far as the factory page has listed them, those no routine
/// posts in. forged refuses the rest anyway.
pub fn channels_to_remove(app: &App, before: &[&str]) -> Vec<Item> {
    if !before.is_empty() {
        return Vec::new();
    }
    let routines = app.routines.list.iter().flat_map(|l| &l.routines);
    let posted_in = |name: &str| routines.clone().any(|a| a.channel.as_deref() == Some(name));
    app.channels
        .iter()
        .filter(|name| *name != "all" && !posted_in(name))
        .map(|name| Item {
            from: 0,
            insert: format!("{name} "),
            label: format!("#{}", clean(name)),
            about: app
                .about
                .get(name)
                .and_then(|c| c.instructions.as_deref())
                .map(clean)
                .unwrap_or_default(),
            kind: Kind::Word,
        })
        .collect()
}

/// The bots `/new-channel` can start with: after the channel's name, and
/// before the ` : ` that starts what it's for.
pub fn bots_for_a_channel(app: &App, before: &[&str]) -> Vec<Item> {
    if before.is_empty() || before.contains(&":") {
        return Vec::new();
    }
    bots(app, &before[1..], |_| true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::app::{Effect, Msg, Request};
    use crate::tui::composer::Outgoing;
    use crate::tui::keys::tests::{press, run, type_text, with_bots};
    use forge_proto::{ChannelInfo, RunStatus};
    use ratatui::crossterm::event::KeyCode;
    use std::path::PathBuf;

    fn labels(app: &App) -> Vec<String> {
        let list = app.completion();
        list.map(|l| l.items.into_iter().map(|i| i.label).collect())
            .unwrap_or_default()
    }

    /// `#all` with every bot, and `#ops` with only the developer.
    fn with_channels() -> App {
        let mut app = with_bots();
        let channel = |name: &str, members: &[&str]| ChannelInfo {
            name: name.into(),
            members: members.iter().map(|m| (*m).to_string()).collect(),
            default_bot: None,
            instructions: None,
        };
        app.update(Msg::Channels(vec![
            channel("all", &[]),
            channel("ops", &["developer"]),
        ]));
        app
    }

    #[test]
    fn an_at_lists_the_bots_to_ask_the_channels_first() {
        let mut app = with_channels();
        type_text(&mut app, "@");
        assert_eq!(labels(&app), ["@lead", "@developer", "@all", "@you"]);
        type_text(&mut app, "d");
        assert_eq!(labels(&app), ["@developer"]);
        press(&mut app, KeyCode::Backspace);
        press(&mut app, KeyCode::Backspace);
        assert!(app.completion().is_none(), "gone with the @");

        app.open("ops");
        app.update(Msg::Me(Some("onur".into())));
        type_text(&mut app, "please look @");
        assert_eq!(
            labels(&app),
            ["@developer", "@lead", "@all", "@you", "@onur"],
            "mid-text too, the channel's bots first, then you by both names"
        );
        let list = app.completion().unwrap();
        assert_eq!(list.what, What::Mentions);
        assert!(list.items[1].about.starts_with("not in this channel"));

        app.open("@developer");
        app.composer = "@".into();
        assert_eq!(
            labels(&app),
            ["@developer", "@lead", "@you", "@onur"],
            "a bot's chat has no @all"
        );
        for text in ["mail me@", "a@b", "@dev!", "@developer ", "/add-bot @d"] {
            app.composer = text.into();
            let mentions = app.completion().filter(|l| l.what == What::Mentions);
            assert!(mentions.is_none(), "{text}");
        }
    }

    /// Called by its name or its id, a bot is offered by its id.
    #[test]
    fn a_bot_is_found_by_its_name_too_after_those_found_by_id() {
        let mut app = with_channels();
        let mut team = app.bots.clone();
        team[0].name = "Travis\u{1b}".into();
        team[0].description = "Turns requests into specs".into();
        for (id, name) in [("triage", "Bo"), ("domain-expert", "Domain expert")] {
            let mut bot = team[1].clone();
            (bot.id, bot.name) = (id.into(), name.into());
            team.push(bot);
        }
        app.update(Msg::Bots(team));
        let offers = |app: &App| -> Vec<(String, String)> {
            let items = app.completion().expect("a list").items;
            items.into_iter().map(|i| (i.label, i.about)).collect()
        };
        let offer = |label: &str, about: &str| (label.to_string(), about.to_string());
        let travis = "Travis · Turns requests into specs";
        type_text(&mut app, "@TR");
        let found = [offer("@triage", "Bo"), offer("@lead", travis)];
        assert_eq!(offers(&app), found, "ids first");
        type_text(&mut app, "a");
        assert_eq!(offers(&app), [offer("@lead", travis)]);
        press(&mut app, KeyCode::Tab);
        assert_eq!(app.composer.text(), "@lead ", "its id goes in");
        app.composer = "@domain".into();
        assert_eq!(offers(&app), [offer("@domain-expert", "")], "said once");

        app.open("ops");
        app.composer = "@tra".into();
        let outside = "Travis · not in this channel; reads only this message";
        assert_eq!(offers(&app), [offer("@lead", outside)]);
    }

    #[test]
    fn tab_or_enter_accepts_a_mention_and_esc_closes_the_list_only() {
        let mut app = with_channels();
        type_text(&mut app, "hi @d");
        assert!(
            press(&mut app, KeyCode::Enter).is_empty(),
            "nothing is sent"
        );
        assert_eq!(app.composer.text(), "hi @developer ");
        assert!(app.completion().is_none());
        type_text(&mut app, "and @");
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Tab);
        assert_eq!(app.composer.text(), "hi @developer and @developer ");

        app.composer = "@le".into();
        press(&mut app, KeyCode::Esc);
        assert!(app.completion().is_none(), "closed");
        assert_eq!(
            (app.focus, app.composer.text()),
            (Focus::Typing, "@le"),
            "and you keep writing"
        );
        type_text(&mut app, "a");
        assert_eq!(labels(&app), ["@lead"], "typing opens it again");

        app.composer = "@developer".into();
        assert_eq!(
            press(&mut app, KeyCode::Enter),
            [Effect::Request(Request::Preview(Outgoing::in_chat(
                "all",
                "@developer"
            )))],
            "a name written out is sent, not completed again"
        );

        // Closing the list is forgotten once what you wrote changes.
        app.composer = "@".into();
        press(&mut app, KeyCode::Esc);
        assert!(app.completion().is_none());
        press(&mut app, KeyCode::Backspace);
        type_text(&mut app, "@");
        assert!(app.completion().is_some(), "a new @ lists again");
    }

    #[test]
    fn a_name_written_out_is_sent_though_a_longer_one_starts_with_it() {
        let mut app = with_channels();
        let mut bots = app.bots.clone();
        for id in ["allan", "developer-lead"] {
            let mut bot = bots[0].clone();
            bot.id = id.into();
            bots.insert(0, bot);
        }
        app.update(Msg::Bots(bots));
        for text in ["hello @all", "hello @developer"] {
            app.composer = text.into();
            let list = app.completion().unwrap();
            assert_ne!(list.selected().unwrap().label, list.word, "{text}");
            assert_eq!(
                press(&mut app, KeyCode::Enter),
                [Effect::Request(Request::Preview(Outgoing::in_chat(
                    "all", text
                )))],
                "{text} isn't turned into the longer name"
            );
            assert_eq!(app.composer.text(), text);
        }
    }

    #[test]
    fn a_commands_arguments_complete_from_what_it_can_take() {
        let mut app = with_channels();
        app.update(Msg::Runs(vec![
            run(3, "all", RunStatus::Interrupted),
            run(12, "all", RunStatus::Running),
            run(2, "all", RunStatus::Completed),
        ]));
        type_text(&mut app, "/discard ");
        assert_eq!(labels(&app), ["#3"], "only what can be discarded");
        let list = app.completion().unwrap();
        assert_eq!(list.what, What::Arguments);
        assert!(list.items[0].about.contains("developer · interrupted"));
        assert!(
            press(&mut app, KeyCode::Enter).is_empty(),
            "a run it needs and you didn't choose isn't guessed"
        );
        assert_eq!(app.key_mode(), crate::tui::keys::KeyMode::Form, "asked for");
        press(&mut app, KeyCode::Esc);
        type_text(&mut app, "/discard ");
        press(&mut app, KeyCode::Tab);
        assert_eq!(app.composer.text(), "/discard 3 ");
        assert!(press(&mut app, KeyCode::Enter).is_empty(), "it asks first");
        assert_eq!(
            press(&mut app, KeyCode::Char('y')),
            [Effect::Request(Request::Discard(3))]
        );

        // A command that runs without the word runs when you say so.
        type_text(&mut app, "/gi");
        press(&mut app, KeyCode::Tab);
        assert_eq!(app.composer.text(), "/git ");
        assert_eq!(labels(&app), ["restore"]);
        assert_eq!(
            press(&mut app, KeyCode::Enter),
            [Effect::Request(Request::GitSnapshots)],
            "enter after tab still runs it bare"
        );

        type_text(&mut app, "/cancel #1");
        assert_eq!(labels(&app), ["#12"], "`#` as you'd write it");
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.composer.text(), "/cancel 12 ", "a pick goes in");
        press(&mut app, KeyCode::Esc);
        assert!(app.composer.is_empty(), "esc drops a command");

        type_text(&mut app, "/git ");
        assert_eq!(labels(&app), ["restore"]);
        type_text(&mut app, "restore ");
        assert_eq!(
            app.completion().map(|l| l.what),
            Some(What::Commands),
            "nothing more to offer: the command's own line shows"
        );
        app.composer = "/instructions cl".into();
        assert_eq!(labels(&app), ["clear"]);
        assert_eq!(
            press(&mut app, KeyCode::Enter),
            [Effect::Request(Request::ChangeChannel {
                name: "all".into(),
                change: forge_proto::ChannelChange::Instructions { text: "cl".into() }
            })],
            "what you typed runs unless you picked"
        );
    }

    #[test]
    fn bot_arguments_know_who_is_in_the_channel() {
        let mut app = with_channels();
        app.composer = "/add-bot ".into();
        assert!(
            labels(&app).iter().all(|l| l.starts_with('/')),
            "#all has all"
        );
        app.open("ops");
        app.composer = "/add-bot ".into();
        assert_eq!(labels(&app), ["lead"]);
        app.composer = "/remove-bot @d".into();
        assert_eq!(labels(&app), ["developer"]);
        app.composer = "/new-channel ".into();
        assert_eq!(
            app.completion().map(|l| l.what),
            Some(What::Commands),
            "its name is yours to choose"
        );
        app.composer = "/new-channel launch developer ".into();
        assert_eq!(labels(&app), ["lead"], "not a bot twice");
        app.composer = "/new-channel launch developer : for p".into();
        assert_eq!(app.completion().map(|l| l.what), Some(What::Commands));
    }

    #[test]
    fn remove_channel_offers_the_channels_it_can_take_out() {
        let mut app = with_channels();
        app.composer = "/remove-channel ".into();
        assert_eq!(labels(&app), ["#ops"], "not #all, nor a bot's chat");
        app.composer = "/remove-channel #o".into();
        assert_eq!(labels(&app), ["#ops"]);
        assert_eq!(press(&mut app, KeyCode::Tab), [], "tab fills it in");
        assert_eq!(app.composer.text(), "/remove-channel ops ");
        app.composer = "/remove-channel ops ".into();
        assert_eq!(
            app.completion().map(|l| l.what),
            Some(What::Commands),
            "one channel at a time"
        );
        // One a routine posts in, as the factory page listed it, stays.
        let mut watch =
            crate::tui::settings::lines::tests::routine("watch", forge_proto::RoutineSwitch::On);
        watch.channel = Some("ops".into());
        app.routines.list = Some(forge_proto::RoutineList {
            host: None,
            here: true,
            this_mac: None,
            paused_at_ms: None,
            routines: vec![watch],
        });
        app.composer = "/remove-channel ".into();
        assert_eq!(app.completion().map(|l| l.what), Some(What::Commands));
    }

    fn item(from: usize, insert: &str, kind: Kind) -> Item {
        Item {
            from,
            insert: insert.into(),
            label: insert.trim().into(),
            about: String::new(),
            kind,
        }
    }

    #[test]
    fn a_shell_line_asks_the_runtime_and_keeps_only_the_newest_answer() {
        let mut app = with_bots();
        app.update(Msg::ShellFolder(PathBuf::from("/code/shop")));
        let complete = |line: &str| Effect::Complete {
            line: line.into(),
            folder: Some(PathBuf::from("/code/shop")),
        };
        assert_eq!(press(&mut app, KeyCode::Char('!')), [complete("")]);
        assert_eq!(press(&mut app, KeyCode::Char('c')), [complete("c")]);
        assert_eq!(press(&mut app, KeyCode::Char('a')), [complete("ca")]);
        assert!(app.completion().is_none(), "nothing until it answers");
        app.update(Msg::ShellCompleted {
            line: "c".into(),
            items: vec![item(0, "cd ", Kind::Word)],
        });
        assert!(
            app.completion().is_none(),
            "an answer for what you typed before"
        );
        let found = vec![
            item(0, "cargo test", Kind::History),
            item(0, "cargo ", Kind::Word),
            item(0, "cat ", Kind::Word),
        ];
        app.update(Msg::ShellCompleted {
            line: "ca".into(),
            items: found,
        });
        let list = app.completion().unwrap();
        assert_eq!(list.what, What::Shell);
        assert_eq!(
            list.selected().unwrap().insert,
            "cargo ",
            "tab completes the word; history is a ↑ away"
        );
        assert_eq!(list.items[1].from, 1, "after the !");
        app.update(Msg::ShellCompleted {
            line: "c".into(),
            items: Vec::new(),
        });
        assert!(
            app.completion().is_some(),
            "a late answer for an older line doesn't take the newest away"
        );
        assert!(
            press(&mut app, KeyCode::Down).is_empty(),
            "moving in the list asks for nothing"
        );
        assert_eq!(press(&mut app, KeyCode::Tab), [complete("cat ")]);
        assert_eq!(app.composer.text(), "!cat ");
    }

    #[test]
    fn a_shell_line_runs_as_typed_unless_you_picked() {
        let mut app = with_bots();
        let found = |app: &mut App, line: &str| {
            app.update(Msg::ShellCompleted {
                line: line.into(),
                items: vec![
                    item(0, "git status", Kind::History),
                    item(0, "git ", Kind::Word),
                ],
            });
        };
        type_text(&mut app, "!gi");
        found(&mut app, "gi");
        let ran = press(&mut app, KeyCode::Enter);
        assert_eq!(
            ran,
            [Effect::Shell {
                channel: "all".into(),
                command: "gi".into()
            }],
            "enter never runs a guess"
        );
        assert!(app.completion().is_none() && app.completing.shell.is_none());

        type_text(&mut app, "!gi");
        found(&mut app, "gi");
        press(&mut app, KeyCode::Up);
        assert!(matches!(
            press(&mut app, KeyCode::Enter)[..],
            [Effect::Complete { .. }]
        ));
        assert_eq!(
            app.composer.text(),
            "!git status",
            "the history line you chose"
        );
        found(&mut app, "gi");
        assert!(app.completion().is_none(), "a stale answer shows nothing");

        app.composer = "!gi".into();
        press(&mut app, KeyCode::Char('t'));
        found(&mut app, "git");
        press(&mut app, KeyCode::Esc);
        assert!(app.completion().is_none(), "esc closes the list");
        assert_eq!((app.focus, app.composer.text()), (Focus::Typing, "!git"));
        press(&mut app, KeyCode::Esc);
        assert_eq!(
            app.focus,
            Focus::Navigating,
            "and again leaves the composer"
        );
    }

    #[test]
    fn completions_never_become_a_call_to_forged() {
        let mut app = with_bots();
        type_text(&mut app, "!cat secret");
        app.update(Msg::ShellCompleted {
            line: "cat secret".into(),
            items: vec![item(4, "secrets.env ", Kind::Word)],
        });
        let mut effects = press(&mut app, KeyCode::Down);
        effects.extend(press(&mut app, KeyCode::Tab));
        effects.extend(press(&mut app, KeyCode::Esc));
        assert_eq!(app.composer.text(), "!cat secrets.env ");
        // And a pick accepted with Enter.
        effects.extend(press(&mut app, KeyCode::Char('n')));
        app.update(Msg::ShellCompleted {
            line: "cat secrets.env n".into(),
            items: vec![item(16, "notes.txt ", Kind::Word)],
        });
        effects.extend(press(&mut app, KeyCode::Down));
        effects.extend(press(&mut app, KeyCode::Enter));
        assert_eq!(app.composer.text(), "!cat secrets.env notes.txt ");
        assert!(
            effects.iter().all(|e| matches!(e, Effect::Complete { .. })),
            "{effects:?}"
        );
    }
}
