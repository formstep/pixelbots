//! Slash commands (spec §6.4): the one list of the commands that work
//! today. The palette shows exactly this list and Enter runs from it, so
//! no command is offered that doesn't work, and none works unoffered.
//! Commands of later milestones join the list with their work.
//!
//! Only your own typing reaches a command: a bot's text that looks like
//! one is just text, and so is anything posted to a channel.

use super::app::{App, Effect, Request, Screen};

/// The palette's groups, in spec §6.4's order. Groups whose commands
/// arrive later aren't here yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
    Runs,
    Git,
    Forge,
}

impl Group {
    pub fn title(self) -> &'static str {
        match self {
            Self::Runs => "runs and automations",
            Self::Git => "git",
            Self::Forge => "forge",
        }
    }
}

/// The words a command takes after its name, by what they stand for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Args {
    None,
    /// Words it can't run without: `name bots…`.
    Needs(&'static str),
    /// Words it may take: `restore snapshot`.
    May(&'static str),
}

impl Args {
    /// As the palette shows them: `name bots…`, `[restore snapshot]`.
    pub fn shown(self) -> String {
        match self {
            Self::None => String::new(),
            Self::Needs(words) => words.to_string(),
            Self::May(words) => format!("[{words}]"),
        }
    }

    /// As a usage line writes them: `<name> <bots…>`, `[restore snapshot]`.
    fn usage(self) -> String {
        match self {
            Self::Needs(words) => words
                .split(' ')
                .map(|w| format!("<{w}>"))
                .collect::<Vec<_>>()
                .join(" "),
            Self::None | Self::May(_) => self.shown(),
        }
    }
}

/// One slash command: what the palette says about it, and what it does.
pub struct Command {
    pub name: &'static str,
    /// Other names it answers to.
    pub also: &'static [&'static str],
    pub args: Args,
    pub about: &'static str,
    pub group: Group,
    /// What it does with the words after its name; `None` if they don't
    /// fit it.
    run: fn(&mut App, &[&str]) -> Option<Vec<Effect>>,
}

impl std::fmt::Debug for Command {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name)
    }
}

impl Command {
    /// Whether it can't run without arguments.
    pub fn needs_args(&self) -> bool {
        matches!(self.args, Args::Needs(_))
    }

    /// How to write it: `/resume <run>`.
    pub fn usage(&self) -> String {
        match self.args {
            Args::None => format!("/{}", self.name),
            args => format!("/{} {}", self.name, args.usage()),
        }
    }

    /// Run it with `args`; with words that don't fit it, say how to write
    /// it instead.
    pub fn run(&self, app: &mut App, args: &[&str]) -> Vec<Effect> {
        (self.run)(app, args).unwrap_or_else(|| {
            app.note(&format!("usage: {}", self.usage()));
            Vec::new()
        })
    }
}

/// Every command that works today, grouped as the palette shows them.
pub const COMMANDS: &[Command] = &[
    Command {
        name: "runs",
        also: &[],
        args: Args::None,
        about: "open runs",
        group: Group::Runs,
        run: |app, _| {
            app.screen = Screen::Runs;
            Some(vec![Effect::Request(Request::LoadRuns)])
        },
    },
    Command {
        name: "asks",
        also: &[],
        args: Args::None,
        about: "show the asks you put off",
        group: Group::Runs,
        run: |app, _| Some(asks(app)),
    },
    Command {
        name: "resume",
        also: &[],
        args: Args::Needs("run"),
        about: "resume a stopped run",
        group: Group::Runs,
        run: |_, args| on_run(args, Request::Resume),
    },
    Command {
        name: "cancel",
        also: &[],
        args: Args::Needs("run"),
        about: "stop a run",
        group: Group::Runs,
        run: |_, args| on_run(args, Request::Cancel),
    },
    Command {
        name: "discard",
        also: &[],
        args: Args::Needs("run"),
        about: "discard an interrupted run",
        group: Group::Runs,
        run: |_, args| on_run(args, Request::Discard),
    },
    Command {
        name: "git",
        also: &[],
        args: Args::May("restore snapshot"),
        about: "list or restore snapshots",
        group: Group::Git,
        run: git,
    },
    Command {
        name: "new-channel",
        also: &[],
        args: Args::Needs("name bots…"),
        about: "add a channel",
        group: Group::Forge,
        run: new_channel,
    },
    Command {
        name: "doctor",
        also: &[],
        args: Args::None,
        about: "check forged and this Mac",
        group: Group::Forge,
        run: |_, _| Some(vec![Effect::Request(Request::Doctor)]),
    },
    Command {
        name: "quit",
        also: &["q"],
        args: Args::None,
        about: "leave forge",
        group: Group::Forge,
        run: |_, _| Some(vec![Effect::Quit]),
    },
];

/// The command `word` names, by its name or another it answers to.
pub fn named(word: &str) -> Option<&'static Command> {
    COMMANDS
        .iter()
        .find(|c| c.name == word || c.also.contains(&word))
}

/// The commands the palette shows while you've typed `word` after `/`:
/// those it starts, in the palette's order.
pub fn matching(word: &str) -> Vec<&'static Command> {
    COMMANDS
        .iter()
        .filter(|c| c.name.starts_with(word) || c.also.iter().any(|a| a.starts_with(word)))
        .collect()
}

/// Run what you typed after `/`.
pub fn run(app: &mut App, typed: &str) -> Vec<Effect> {
    let mut words = typed.split_whitespace();
    let Some(word) = words.next() else {
        return Vec::new();
    };
    let args: Vec<&str> = words.collect();
    if let Some(command) = named(word) {
        return command.run(app, &args);
    }
    app.note(&format!("there's no /{word}; type / to see the commands"));
    Vec::new()
}

/// Bring back the asks you put off, and any answer still without a reply
/// (forged refuses a second answer).
fn asks(app: &mut App) -> Vec<Effect> {
    app.later.clear();
    app.answering.clear();
    if app.asks.is_empty() {
        app.note("nothing waits on you");
    }
    vec![Effect::Request(Request::LoadAsks)]
}

/// `request` for the run `args` names: `7` or `#7`.
fn on_run(args: &[&str], request: fn(u64) -> Request) -> Option<Vec<Effect>> {
    let number = args.first()?.trim_start_matches('#').parse().ok()?;
    Some(vec![Effect::Request(request(number))])
}

/// `/git` lists the snapshots; `/git restore <n>` puts one back.
fn git(_: &mut App, args: &[&str]) -> Option<Vec<Effect>> {
    let number = |w: Option<&&str>| w.and_then(|n| n.trim_start_matches('#').parse::<u64>().ok());
    match (args.first().copied(), number(args.get(1))) {
        (Some("restore"), Some(n)) => Some(vec![Effect::Request(Request::GitRestore(n))]),
        (Some("restore") | None, None) => Some(vec![Effect::Request(Request::GitSnapshots)]),
        _ => None,
    }
}

/// `/new-channel <name> <bots…>` (spec §6.1). forged checks the name and
/// the bots; `#` and `@` as you'd write them in chat are fine.
fn new_channel(_: &mut App, args: &[&str]) -> Option<Vec<Effect>> {
    let (name, bots) = args.split_first()?;
    Some(vec![Effect::Request(Request::NewChannel {
        name: name.trim_start_matches('#').to_string(),
        bots: bots
            .iter()
            .map(|b| b.trim_start_matches('@').to_string())
            .collect(),
    })])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_command_has_one_name_and_its_groups_stay_together() {
        let mut names: Vec<&str> = COMMANDS
            .iter()
            .flat_map(|c| std::iter::once(c.name).chain(c.also.iter().copied()))
            .collect();
        let count = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), count, "a name is used twice");
        let groups: Vec<Group> = COMMANDS.iter().map(|c| c.group).collect();
        assert!(groups.is_sorted(), "the palette shows groups in order");
    }

    #[test]
    fn every_listed_command_runs() {
        for command in COMMANDS {
            let mut app = App::default();
            let args: &[&str] = match command.name {
                "resume" | "cancel" | "discard" => &["7"],
                "new-channel" => &["ops", "ops"],
                "git" => &["restore", "4"],
                _ => &[],
            };
            let effects = command.run(&mut app, args);
            let note = app.entries().last().map(|e| e.text.clone());
            assert!(
                !effects.is_empty(),
                "{}: does nothing ({note:?})",
                command.name
            );
        }
    }

    #[test]
    fn what_isnt_listed_doesnt_run() {
        let mut app = App::default();
        for typed in ["new-card fix it", "help", "approve 3", "Quit", "x"] {
            assert!(run(&mut app, typed).is_empty(), "{typed}");
        }
        assert_eq!(
            app.entries().last().unwrap().text,
            "there's no /x; type / to see the commands"
        );
    }

    #[test]
    fn a_command_without_the_arguments_it_needs_says_how_to_write_it() {
        let mut app = App::default();
        assert!(run(&mut app, "resume").is_empty());
        assert_eq!(app.entries().last().unwrap().text, "usage: /resume <run>");
        assert!(run(&mut app, "new-channel").is_empty());
        assert_eq!(
            app.entries().last().unwrap().text,
            "usage: /new-channel <name> <bots…>"
        );
        assert!(run(&mut app, "cancel soon").is_empty());
        assert_eq!(app.entries().last().unwrap().text, "usage: /cancel <run>");
        assert!(run(&mut app, "git undo 3").is_empty());
        assert_eq!(
            app.entries().last().unwrap().text,
            "usage: /git [restore snapshot]"
        );
    }

    #[test]
    fn new_channel_takes_a_name_and_bots_as_you_would_write_them() {
        let mut app = App::default();
        assert_eq!(
            run(&mut app, "new-channel #ops @ops qa"),
            [Effect::Request(Request::NewChannel {
                name: "ops".into(),
                bots: vec!["ops".into(), "qa".into()],
            })]
        );
    }

    #[test]
    fn a_channel_made_is_listed_and_opened() {
        let mut app = App::default();
        let effects = app.update(crate::tui::app::Msg::ChannelMade(
            forge_proto::ChannelInfo {
                name: "ops".into(),
                members: vec!["ops".into(), "qa".into()],
                default_bot: Some("ops".into()),
            },
        ));
        assert_eq!(app.current, "ops");
        assert_eq!(app.channels, ["all", "ops"]);
        assert_eq!(app.routes.get("ops").map(String::as_str), Some("ops"));
        assert_eq!(
            effects,
            [
                Effect::Request(Request::LoadHistory("ops".into())),
                Effect::Request(Request::LoadChannels)
            ]
        );
        assert_eq!(
            app.entries().last().unwrap().text,
            "you made #ops with ops, qa; it's in channels.toml, to commit with the factory"
        );
    }

    #[test]
    fn the_palette_narrows_to_the_commands_a_word_starts() {
        let names = |word: &str| -> Vec<&str> { matching(word).iter().map(|c| c.name).collect() };
        assert_eq!(names("").len(), COMMANDS.len());
        assert_eq!(names("r"), ["runs", "resume"]);
        assert_eq!(names("q"), ["quit"], "by another name too");
        assert_eq!(names("new"), ["new-channel"]);
        assert!(names("z").is_empty());
    }
}
