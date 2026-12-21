//! Channels as the TUI knows them (spec §6.1): which there are, what each
//! is for and which bots are in it, and what the commands that make and
//! change them ask forged for. forged checks every name and bot; nothing
//! here decides what a channel may be.

use super::app::{App, Effect, Request};
use forge_proto::{ChannelChange, ChannelInfo};

/// Where a channel you made or changed is kept, said after each.
const KEPT: &str = "It's in channels.toml, to commit with the factory";

impl App {
    /// The channels forged lists; bots' chats are listed with the bots. One
    /// that's gone was taken out elsewhere (the shell, a hand edit you
    /// trusted): its messages are forgotten here, as in
    /// [`Self::channel_removed`], and if it was open, the chat goes to
    /// `#all` and says why.
    pub(super) fn take_channels(&mut self, list: Vec<ChannelInfo>) -> Vec<Effect> {
        let listed = list
            .iter()
            .map(|c| c.name.clone())
            .filter(|n| !n.starts_with('@'))
            .collect();
        let before = std::mem::replace(&mut self.channels, listed);
        self.about = list.into_iter().map(|c| (c.name.clone(), c)).collect();
        for gone in before.iter().filter(|c| !self.channels.contains(c)) {
            self.logs.remove(gone);
        }
        let open = self.current.clone();
        if !before.contains(&open) || self.channels.contains(&open) {
            return Vec::new();
        }
        let effects = self.open("all");
        self.note(&format!(
            "#{open} isn't in channels.toml anymore, so you're in #all now. {}",
            crate::cmd::channels::what_stays(&open)
        ));
        effects
    }

    /// The channel you made: listed, and open. The list itself is asked
    /// for again by the `factory.loaded` event of the load that made it,
    /// not here.
    pub(super) fn channel_made(&mut self, made: ChannelInfo) -> Vec<Effect> {
        if !self.channels.contains(&made.name) {
            self.channels.push(made.name.clone());
        }
        let effects = self.open(&made.name);
        let purpose = match &made.instructions {
            Some(about) => format!("it's for: {about}"),
            None => "say what it's for with /instructions".to_string(),
        };
        self.note(&format!(
            "you made #{} with {}; {}. {KEPT}",
            made.name,
            made.members.join(", "),
            purpose.trim_end_matches('.')
        ));
        self.about.insert(made.name.clone(), made);
        effects
    }

    /// forged changed a channel as you asked: say what's different.
    pub(super) fn channel_changed(
        &mut self,
        now: ChannelInfo,
        change: &ChannelChange,
    ) -> Vec<Effect> {
        let name = &now.name;
        let said = match (change, &now.instructions) {
            (ChannelChange::Remove {}, _) => return self.channel_removed(name),
            (ChannelChange::Instructions { .. }, Some(about)) => {
                format!("#{name} is now for: {about}")
            }
            (ChannelChange::Instructions { .. }, None) => {
                format!("#{name} has no instructions now")
            }
            (ChannelChange::AddBots { bots }, _) => format!(
                "{} joined #{name}; it reads the channel from now on",
                bots.join(", ")
            ),
            (ChannelChange::RemoveBots { bots }, _) => format!(
                "{} left #{name}; it doesn't read the channel any more",
                bots.join(", ")
            ),
        };
        self.note(&format!("{}. {KEPT}", said.trim_end_matches('.')));
        self.about.insert(now.name.clone(), now);
        Vec::new()
    }

    /// forged took the channel `name` out: no longer listed, and if it was
    /// open, the chat goes to `#all`. Its messages are forgotten here; a
    /// channel made again under its name loads them from forged.
    fn channel_removed(&mut self, name: &str) -> Vec<Effect> {
        self.channels.retain(|c| c != name);
        self.about.remove(name);
        self.logs.remove(name);
        let effects = if self.current == name {
            self.open("all")
        } else {
            Vec::new()
        };
        self.note(&format!(
            "you removed #{name}. It's out of channels.toml, to commit with the factory. {}",
            crate::cmd::channels::what_stays(name)
        ));
        effects
    }

    /// A change to the open channel, for forged to make; in a bot's chat
    /// there's no channel to change, and it says so.
    fn change_here(&mut self, change: ChannelChange) -> Vec<Effect> {
        if self.current.starts_with('@') {
            self.note("this is a bot's chat; open a channel (esc, then ↑/↓) to change it");
            return Vec::new();
        }
        vec![Effect::Request(Request::ChangeChannel {
            name: self.current.clone(),
            change,
        })]
    }
}

/// What `/new-channel` says when it's sent without a name or bots: an
/// example to copy rather than the rule.
const NEW_CHANNEL: &str = "/new-channel needs a name and its bots, e.g. \
    `/new-channel ops developer qa : deploys and outages`; after ` : ` you can say what it's for";

/// `/new-channel <name> <bots…> [: what it's for]` (spec §6.1). forged
/// checks the name, the bots and the instructions; `#` and `@` as you'd
/// write them in chat are fine. Without a name or bots it shows an
/// example instead.
pub fn create(app: &mut App, args: &[&str]) -> Vec<Effect> {
    let (bots, about) = match args.iter().position(|word| *word == ":") {
        Some(at) => (&args[..at], Some(args[at + 1..].join(" "))),
        None => (args, None),
    };
    let Some((name, bots)) = bots.split_first().filter(|(_, bots)| !bots.is_empty()) else {
        app.note(NEW_CHANNEL);
        return Vec::new();
    };
    vec![Effect::Request(Request::NewChannel {
        name: name.trim_start_matches('#').to_string(),
        bots: bots.iter().map(|b| bot(b)).collect(),
        instructions: about.filter(|text| !text.is_empty()),
    })]
}

/// `/instructions <what it's for>`: say what the open channel is for;
/// `/instructions clear` takes that away.
pub fn instructions(app: &mut App, args: &[&str]) -> Option<Vec<Effect>> {
    let text = match args {
        [] => return None,
        ["clear"] => String::new(),
        words => words.join(" "),
    };
    Some(app.change_here(ChannelChange::Instructions { text }))
}

/// `/add-bot <bots…>`: add bots to the open channel.
pub fn add(app: &mut App, args: &[&str]) -> Option<Vec<Effect>> {
    let bots = bots(args)?;
    Some(app.change_here(ChannelChange::AddBots { bots }))
}

/// `/remove-bot <bots…>`: take bots out of the open channel.
pub fn remove(app: &mut App, args: &[&str]) -> Option<Vec<Effect>> {
    let bots = bots(args)?;
    Some(app.change_here(ChannelChange::RemoveBots { bots }))
}

/// `/remove-channel <name>`: take a channel out, `#ops` or `ops`, once
/// you've said yes to a warning. forged refuses `#all`, a bot's chat and a
/// channel an automation posts in, and says why.
pub fn remove_channel(app: &mut App, args: &[&str]) -> Option<Vec<Effect>> {
    let [name] = args else {
        return None;
    };
    Some(app.warn_of_channel(name.strip_prefix('#').unwrap_or(name)))
}

/// A bot as you'd write it in chat, `@qa` or `qa`.
fn bot(word: &str) -> String {
    word.trim_start_matches('@').to_string()
}

/// The bots named, one at least.
fn bots(args: &[&str]) -> Option<Vec<String>> {
    (!args.is_empty()).then(|| args.iter().map(|b| bot(b)).collect())
}

#[cfg(test)]
mod tests {
    use crate::tui::app::{App, Effect, Msg, Request};
    use crate::tui::commands::run;
    use forge_proto::{ChannelChange, ChannelInfo, EventRecord};
    use ratatui::crossterm::event::KeyCode;
    use serde_json::json;

    fn info(name: &str, members: &[&str], about: Option<&str>) -> ChannelInfo {
        ChannelInfo {
            name: name.into(),
            members: members.iter().map(ToString::to_string).collect(),
            default_bot: None,
            instructions: about.map(String::from),
        }
    }

    fn asked(effects: &[Effect]) -> Option<(&str, &ChannelChange)> {
        match effects {
            [Effect::Request(Request::ChangeChannel { name, change })] => {
                Some((name.as_str(), change))
            }
            _ => None,
        }
    }

    #[test]
    fn new_channel_takes_a_name_bots_and_what_it_is_for_after_a_colon() {
        let mut app = App::default();
        assert_eq!(
            run(&mut app, "new-channel #ops @ops qa"),
            [Effect::Request(Request::NewChannel {
                name: "ops".into(),
                bots: vec!["ops".into(), "qa".into()],
                instructions: None,
            })]
        );
        assert_eq!(
            run(
                &mut app,
                "new-channel friday-wins developer qa : once a week  every bot reports: its wins"
            ),
            [Effect::Request(Request::NewChannel {
                name: "friday-wins".into(),
                bots: vec!["developer".into(), "qa".into()],
                instructions: Some("once a week every bot reports: its wins".into()),
            })]
        );
        let bare = run(&mut app, "new-channel ops qa :");
        assert!(
            matches!(
                &*bare,
                [Effect::Request(Request::NewChannel {
                    instructions: None,
                    ..
                })]
            ),
            "{bare:?}"
        );
    }

    #[test]
    fn new_channel_without_a_name_or_bots_shows_an_example_that_works() {
        let mut app = App::default();
        for typed in [
            "new-channel",
            "new-channel ops",
            "new-channel #ops : deploys",
            "new-channel : deploys",
        ] {
            assert!(run(&mut app, typed).is_empty(), "{typed}");
            assert_eq!(app.entries().last().unwrap().text, super::NEW_CHANNEL);
        }
        let example = super::NEW_CHANNEL.split('`').nth(1).unwrap();
        assert_eq!(
            run(&mut app, example.trim_start_matches('/')),
            [Effect::Request(Request::NewChannel {
                name: "ops".into(),
                bots: vec!["developer".into(), "qa".into()],
                instructions: Some("deploys and outages".into()),
            })]
        );
    }

    #[test]
    fn a_channel_made_is_listed_opened_and_says_what_it_is_for() {
        let mut app = App::default();
        let effects = app.update(Msg::ChannelMade(info("ops", &["ops", "qa"], None)));
        assert_eq!(app.current, "ops");
        assert_eq!(app.channels, ["all", "ops"]);
        assert_eq!(
            effects,
            [Effect::Request(Request::LoadHistory("ops".into()))]
        );
        assert_eq!(
            app.entries().last().unwrap().text,
            "you made #ops with ops, qa; say what it's for with /instructions. It's in \
             channels.toml, to commit with the factory"
        );
        app.update(Msg::ChannelMade(info(
            "wins",
            &["qa"],
            Some("Weekly wins."),
        )));
        assert!(
            app.entries()
                .last()
                .unwrap()
                .text
                .starts_with("you made #wins with qa; it's for: Weekly wins. It's in")
        );
    }

    fn event(seq: i64, kind: &str, subject: &str, data: serde_json::Value) -> Msg {
        Msg::Event(EventRecord {
            seq,
            factory: "acme".into(),
            ts_ms: 1,
            kind: kind.into(),
            subject: subject.into(),
            data,
        })
    }

    fn lists(effects: &[Effect]) -> usize {
        effects
            .iter()
            .filter(|e| **e == Effect::Request(Request::LoadChannels))
            .count()
    }

    /// The events forged sends for one `channel.create` (the scenario
    /// `a_channel_made_is_announced_once_by_the_load_that_made_it`).
    #[test]
    fn making_a_channel_asks_for_the_list_once_from_forgeds_events() {
        let mut app = App::default();
        let made = json!({ "name": "ops", "source": "factory", "snapshot": "ab12" });
        let mut effects = app.update(event(1, "channel.created", "channel:ops", made));
        let loaded = json!({ "snapshot": "ab12", "bots": 2, "channels": 4 });
        effects.extend(app.update(event(2, "factory.loaded", "factory", loaded)));
        effects.extend(app.update(Msg::ChannelMade(info("ops", &["ops", "qa"], None))));
        assert_eq!(lists(&effects), 1, "{effects:?}");
    }

    #[test]
    fn a_channel_made_outside_a_load_still_brings_the_list() {
        // As trust makes #all when it's missing: no factory.loaded follows.
        let mut app = App::default();
        let made = json!({ "name": "all", "source": "factory" });
        let effects = app.update(event(1, "channel.created", "channel:all", made));
        assert_eq!(lists(&effects), 1, "{effects:?}");
        assert!(effects.contains(&Effect::Request(Request::LoadBots)));
    }

    #[test]
    fn the_open_channels_instructions_and_bots_change_by_command() {
        let mut app = App::default();
        app.update(Msg::ChannelMade(info("ops", &["ops", "qa"], None)));
        let set = run(&mut app, "instructions Incidents:  what broke");
        assert_eq!(
            asked(&set),
            Some((
                "ops",
                &ChannelChange::Instructions {
                    text: "Incidents: what broke".into()
                }
            ))
        );
        let cleared = run(&mut app, "instructions clear");
        assert_eq!(
            asked(&cleared),
            Some((
                "ops",
                &ChannelChange::Instructions {
                    text: String::new()
                }
            ))
        );
        let added = run(&mut app, "add-bot @developer reviewer");
        assert_eq!(
            asked(&added),
            Some((
                "ops",
                &ChannelChange::AddBots {
                    bots: vec!["developer".into(), "reviewer".into()]
                }
            ))
        );
        let removed = run(&mut app, "remove-bot qa");
        assert_eq!(
            asked(&removed),
            Some((
                "ops",
                &ChannelChange::RemoveBots {
                    bots: vec!["qa".into()]
                }
            ))
        );
        for (typed, usage) in [
            ("instructions", "usage: /instructions <what it's for>"),
            ("add-bot", "usage: /add-bot <bots…>"),
            ("remove-bot", "usage: /remove-bot <bots…>"),
        ] {
            assert!(run(&mut app, typed).is_empty(), "{typed}");
            assert_eq!(app.entries().last().unwrap().text, usage);
        }
    }

    #[test]
    fn a_bots_chat_has_no_channel_to_change() {
        let mut app = App::default();
        app.open("@developer");
        for typed in ["instructions x", "add-bot qa", "remove-bot developer"] {
            assert!(run(&mut app, typed).is_empty(), "{typed}");
            assert!(
                app.entries()
                    .last()
                    .unwrap()
                    .text
                    .starts_with("this is a bot's chat; open a channel"),
                "{typed}"
            );
        }
    }

    #[test]
    fn remove_channel_names_one_channel_with_or_without_a_hash() {
        let mut app = App::default();
        app.update(Msg::ChannelMade(info("ops", &["qa"], None)));
        let remove = ChannelChange::Remove {};
        // forged refuses these and says why, so there's nothing to warn of.
        for (typed, name) in [("remove-channel @qa", "@qa"), ("remove-channel all", "all")] {
            let effects = run(&mut app, typed);
            assert_eq!(asked(&effects), Some((name, &remove)), "{typed}");
        }
        for typed in ["remove-channel ops", "remove-channel #ops"] {
            assert!(run(&mut app, typed).is_empty(), "{typed}: it asks first");
            let effects = app.key(KeyCode::Char('y').into());
            assert_eq!(asked(&effects), Some(("ops", &remove)), "{typed}");
        }
        for typed in ["remove-channel", "remove-channel ops qa"] {
            assert!(run(&mut app, typed).is_empty(), "{typed}");
            assert_eq!(
                app.entries().last().unwrap().text,
                "usage: /remove-channel <name>"
            );
        }
    }

    /// The events forged sends for one removal (the scenario
    /// `a_channel_removed_leaves_channels_toml_and_keeps_its_messages`): a
    /// `factory.loaded` of the load after, and no event of the channel's.
    #[test]
    fn a_channel_removed_while_open_leaves_the_sidebar_and_the_chat_goes_to_all() {
        let mut app = App::default();
        app.update(Msg::ChannelMade(info("ops", &["ops", "qa"], None)));
        app.update(Msg::ChannelMade(info("wins", &["qa"], None)));
        app.open("ops");
        let loaded = json!({ "snapshot": "cd34", "bots": 2, "channels": 2 });
        let mut effects = app.update(event(3, "factory.loaded", "factory", loaded));
        effects.extend(app.update(Msg::ChannelChanged {
            now: info("ops", &["ops", "qa"], None),
            change: ChannelChange::Remove {},
        }));
        assert_eq!(lists(&effects), 1, "{effects:?}");
        assert_eq!(app.current, "all");
        assert!(effects.contains(&Effect::Request(Request::LoadHistory("all".into()))));
        assert_eq!(
            app.channels,
            ["all", "wins"],
            "gone at once, before the list"
        );
        assert!(!app.about.contains_key("ops"));
        assert_eq!(
            app.entries().last().unwrap().text,
            "you removed #ops. It's out of channels.toml, to commit with the factory. Its \
             messages stay: a channel made again as #ops shows them to whoever is in it.",
            "said in #all, where you are now"
        );
        // The list forged sends after doesn't bring it back.
        app.update(Msg::Channels(vec![
            info("all", &[], None),
            info("wins", &["qa"], None),
        ]));
        assert_eq!(app.channels, ["all", "wins"]);
    }

    #[test]
    fn a_channel_removed_elsewhere_leaves_you_where_you_are() {
        let mut app = App::default();
        app.update(Msg::ChannelMade(info("ops", &["ops", "qa"], None)));
        app.update(Msg::ChannelMade(info("wins", &["qa"], None)));
        let effects = app.update(Msg::ChannelChanged {
            now: info("ops", &["ops", "qa"], None),
            change: ChannelChange::Remove {},
        });
        assert!(effects.is_empty(), "{effects:?}");
        assert_eq!(app.current, "wins");
        assert_eq!(app.channels, ["all", "wins"]);
        assert!(
            app.entries()
                .last()
                .unwrap()
                .text
                .starts_with("you removed #ops.")
        );
    }

    /// Taken out by another client or a hand edit, a channel is only missing
    /// from the next list.
    #[test]
    fn an_open_channel_missing_from_the_list_sends_the_chat_to_all() {
        let mut app = App::default();
        app.update(Msg::ChannelMade(info("ops", &["ops"], None)));
        app.update(Msg::History {
            channel: "ops".into(),
            page: crate::tui::messages::tests::page("ops", 3, None),
        });
        let effects = app.update(Msg::Channels(vec![info("all", &[], None)]));
        assert_eq!(app.current, "all");
        assert_eq!(app.channels, ["all"]);
        assert_eq!(
            effects,
            [Effect::Request(Request::LoadHistory("all".into()))]
        );
        assert_eq!(
            app.entries().last().unwrap().text,
            "#ops isn't in channels.toml anymore, so you're in #all now. Its messages stay: a \
             channel made again as #ops shows them to whoever is in it."
        );
        assert_eq!(
            app.update(Msg::ChannelMade(info("ops", &["qa"], None))),
            [Effect::Request(Request::LoadHistory("ops".into()))],
            "made again, it loads from forged"
        );
    }

    #[test]
    fn a_list_moves_you_only_from_a_channel_thats_gone() {
        for open in ["wins", "@qa", "all"] {
            let mut app = App::default();
            app.update(Msg::ChannelMade(info("ops", &["ops"], None)));
            app.update(Msg::ChannelMade(info("wins", &["qa"], None)));
            app.open(open);
            let said = app.entries().len();
            let list = vec![info("all", &[], None), info("wins", &["qa"], None)];
            assert!(app.update(Msg::Channels(list)).is_empty(), "{open}");
            assert_eq!(app.current, open);
            assert_eq!(app.entries().len(), said, "nothing said in {open}");
        }
    }

    /// Forge keeps a removed channel's messages; made again, the channel
    /// loads them from forged rather than showing what was open before.
    #[test]
    fn a_channel_made_again_loads_its_messages_from_forged() {
        let mut app = App::default();
        app.update(Msg::ChannelMade(info("ops", &["ops"], None)));
        app.update(Msg::History {
            channel: "ops".into(),
            page: crate::tui::messages::tests::page("ops", 3, None),
        });
        assert!(app.open("ops").is_empty(), "loaded");
        app.update(Msg::ChannelChanged {
            now: info("ops", &["ops"], None),
            change: ChannelChange::Remove {},
        });
        let effects = app.update(Msg::ChannelMade(info("ops", &["qa"], None)));
        assert_eq!(app.current, "ops");
        assert_eq!(
            effects,
            [Effect::Request(Request::LoadHistory("ops".into()))]
        );
    }

    #[test]
    fn a_change_forged_made_is_said_and_shown() {
        let mut app = App::default();
        app.update(Msg::ChannelMade(info("ops", &["ops", "qa"], None)));
        let said = |app: &App| app.entries().last().unwrap().text.clone();
        app.update(Msg::ChannelChanged {
            now: info("ops", &["ops", "qa"], Some("Incidents.")),
            change: ChannelChange::Instructions {
                text: "Incidents.".into(),
            },
        });
        assert!(said(&app).starts_with("#ops is now for: Incidents."));
        assert_eq!(
            app.about["ops"].instructions.as_deref(),
            Some("Incidents."),
            "shown at once, before the list is loaded again"
        );
        app.update(Msg::ChannelChanged {
            now: info("ops", &["ops", "qa"], None),
            change: ChannelChange::Instructions {
                text: String::new(),
            },
        });
        assert!(said(&app).starts_with("#ops has no instructions now"));
        app.update(Msg::ChannelChanged {
            now: info("ops", &["ops", "qa", "developer"], None),
            change: ChannelChange::AddBots {
                bots: vec!["developer".into()],
            },
        });
        assert!(said(&app).starts_with("developer joined #ops; it reads the channel from now on"));
        app.update(Msg::ChannelChanged {
            now: info("ops", &["qa", "developer"], None),
            change: ChannelChange::RemoveBots {
                bots: vec!["ops".into()],
            },
        });
        assert!(said(&app).starts_with("ops left #ops; it doesn't read the channel any more"));
    }
}
