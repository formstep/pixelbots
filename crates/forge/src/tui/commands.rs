//! Slash commands (spec §6.4): the one list of the commands that work
//! today. The palette shows exactly this list and Enter runs from it, so
//! no command is offered that doesn't work, and none works unoffered.
//! Commands of later milestones join the list with their work.
//!
//! Only your own typing reaches a command: a bot's text that looks like
//! one is just text, and so is anything posted to a channel.

mod args;
mod says;

pub use args::{Arg, Args, Takes};
#[cfg(test)]
pub use says::{ADD_BOT, WORKFLOW};
pub use says::{Says, Title};

use super::app::{App, Effect, Focus, Part, Request, Screen};
use super::channels;
use super::completion::{self, Offers};
use super::projects;
use args::{one, purpose, several, text, word, written};

/// The palette's groups, in spec §6.4's order. Groups whose commands
/// arrive later aren't here yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
    Board,
    Runs,
    Git,
    Forge,
}

impl Group {
    pub fn title(self) -> &'static str {
        match self {
            Self::Board => "board",
            Self::Runs => "runs and routines",
            Self::Git => "git",
            Self::Forge => "forge",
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
    /// The words its arguments can be, for the list to complete them.
    pub offers: Option<Offers>,
    /// What it does with the words after its name.
    run: fn(&mut App, &[&str]) -> Ran,
}

/// What a command does, or why it doesn't.
pub type Ran = Result<Vec<Effect>, Refusal>;

/// Why a command didn't run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// The words after its name don't fit it, or some are missing.
    Words,
    /// It can't now, as this says.
    Why(String),
}

impl From<String> for Refusal {
    fn from(why: String) -> Self {
        Self::Why(why)
    }
}

impl Refusal {
    /// The same in words: how to write `command`, if that's what's wrong.
    pub fn why(self, command: &Command) -> String {
        match self {
            Self::Words => format!("usage: {}", command.usage()),
            Self::Why(why) => why,
        }
    }
}

impl std::fmt::Debug for Command {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name)
    }
}

/// There's one of each name.
impl PartialEq for Command {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
    }
}

impl Eq for Command {}

impl Command {
    /// Whether it can't run without arguments.
    pub fn needs_args(&self) -> bool {
        matches!(self.args, Args::Needs(..))
    }

    /// How to write it: `/resume <run>`.
    pub fn usage(&self) -> String {
        match self.args {
            Args::None => format!("/{}", self.name),
            args => format!("/{} {}", self.name, args.usage()),
        }
    }

    /// Run it with `args`. Without the words it needs, its form asks for
    /// them; with others that don't fit it, say how to write it.
    pub fn run(&'static self, app: &mut App, args: &[&str]) -> Vec<Effect> {
        let why = match (self.run_with(app, args), self.args) {
            (Ok(effects), _) => return effects,
            (Err(Refusal::Words), Args::Needs(needs, says)) => {
                match app.ask_for(self, needs, says, args) {
                    Ok(()) => return Vec::new(),
                    Err(why) => why,
                }
            }
            (Err(refusal), _) => refusal.why(self),
        };
        app.note(&why);
        Vec::new()
    }

    /// What its form says; `None` for one that needs no words.
    pub fn says(&self) -> Option<&'static Says> {
        match self.args {
            Args::Needs(_, says) => Some(says),
            Args::None | Args::May(_) => None,
        }
    }

    /// What it does with `args`, or why it doesn't.
    pub(super) fn run_with(&self, app: &mut App, args: &[&str]) -> Ran {
        (self.run)(app, args)
    }
}

/// Every command that works today, grouped as the palette shows them.
pub const COMMANDS: &[Command] = &[
    Command {
        name: "board",
        also: &[],
        args: Args::None,
        about: "open the board",
        group: Group::Board,
        offers: None,
        run: |app, _| Ok(app.show(Screen::Board, Focus::Within)),
    },
    Command {
        name: "workflow",
        also: &[],
        args: Args::Needs(&[one("card"), one("workflow")], &says::WORKFLOW),
        about: "set its workflow, or `none` for the factory's",
        group: Group::Board,
        offers: Some(crate::tui::board::workflow_words),
        run: App::name_workflow,
    },
    Command {
        name: "factory",
        also: &[],
        args: Args::None,
        about: "open the factory: bots, routines, usage",
        group: Group::Runs,
        offers: None,
        run: |app, _| Ok(app.open_part(Part::Overview)),
    },
    Command {
        name: "runs",
        also: &[],
        args: Args::None,
        about: "open runs",
        group: Group::Runs,
        offers: None,
        run: |app, _| Ok(app.open_part(Part::Runs)),
    },
    Command {
        name: "log",
        also: &[],
        args: Args::None,
        about: "open the log: every event, to search",
        group: Group::Runs,
        offers: None,
        run: |app, _| Ok(app.open_part(Part::Log)),
    },
    Command {
        name: "asks",
        also: &["waiting"],
        args: Args::None,
        about: "open Waiting, with the asks you put off",
        group: Group::Runs,
        offers: None,
        run: |app, _| Ok(asks(app)),
    },
    Command {
        name: "resume",
        also: &[],
        args: Args::May("run"),
        about: "resume a stopped run, or the one stopped here",
        group: Group::Runs,
        offers: Some(completion::interrupted_runs),
        run: |app, args| match args {
            [] => Ok(app.resume_here()),
            _ => on_run(args, Request::Resume),
        },
    },
    Command {
        name: "cancel",
        also: &[],
        args: Args::Needs(&[one("run")], &says::CANCEL),
        about: "stop a run",
        group: Group::Runs,
        offers: Some(completion::active_runs),
        run: |_, args| on_run(args, Request::Cancel),
    },
    Command {
        name: "discard",
        also: &[],
        args: Args::Needs(&[one("run")], &says::DISCARD),
        about: "discard an interrupted run",
        group: Group::Runs,
        offers: Some(completion::interrupted_runs),
        run: |app, args| Ok(app.warn_of_discard(run_number(args)?)),
    },
    Command {
        name: "routines",
        also: &[],
        args: Args::May("pause-all | resume-all"),
        about: "what starts bots without you, or pause it all",
        group: Group::Runs,
        offers: Some(completion::routine_words),
        run: App::routines_command,
    },
    Command {
        name: "git",
        also: &[],
        args: Args::May("restore snapshot"),
        about: "list or restore snapshots",
        group: Group::Git,
        offers: Some(completion::git_words),
        run: git,
    },
    Command {
        name: "chat",
        also: &[],
        args: Args::None,
        about: "open the chat",
        group: Group::Forge,
        offers: None,
        run: |app, _| Ok(app.show(Screen::Chat, Focus::Typing)),
    },
    Command {
        name: "share",
        also: &[],
        args: Args::None,
        about: "show bots your newest hidden shell output",
        group: Group::Forge,
        offers: None,
        run: |app, _| Ok(app.share_here()),
    },
    Command {
        name: "link-project",
        also: &[],
        args: Args::Needs(&[text("folder", "e.g. ~/code/shop")], &says::LINK_PROJECT),
        about: "your code's folder, for bots to work on",
        group: Group::Forge,
        offers: None,
        run: |_, args| projects::link(args),
    },
    Command {
        name: "new-channel",
        also: &[],
        args: Args::Needs(
            &[
                word("name", "e.g. releases").hint("lowercase letters, digits and -"),
                several("bots"),
                purpose("e.g. deploys and outages"),
            ],
            &says::NEW_CHANNEL,
        ),
        // 18 columns, all the words a row has at 80×24.
        about: "e.g. ops qa : logs",
        group: Group::Forge,
        offers: Some(completion::bots_for_a_channel),
        run: |_, args| channels::create(args),
    },
    Command {
        name: "remove-channel",
        also: &[],
        args: Args::Needs(&[one("channel")], &says::REMOVE_CHANNEL),
        about: "e.g. ops",
        group: Group::Forge,
        offers: Some(completion::channels_to_remove),
        run: channels::remove_channel,
    },
    Command {
        name: "instructions",
        also: &[],
        args: Args::Needs(
            &[text("what it's for", "e.g. deploys and outages").hint("a line or two")],
            &says::INSTRUCTIONS,
        ),
        about: "what this channel is for; `clear` removes it",
        group: Group::Forge,
        offers: Some(completion::instruction_words),
        run: channels::instructions,
    },
    Command {
        name: "add-bot",
        also: &[],
        args: Args::Needs(&[several("bots")], &says::ADD_BOT),
        about: "add bots to this channel",
        group: Group::Forge,
        offers: Some(completion::bots_outside),
        run: channels::add,
    },
    Command {
        name: "remove-bot",
        also: &[],
        args: Args::Needs(&[several("bots")], &says::REMOVE_BOT),
        about: "take bots out of this channel",
        group: Group::Forge,
        offers: Some(completion::bots_inside),
        run: channels::remove,
    },
    Command {
        name: "memory",
        also: &[],
        args: Args::May("bot"),
        about: "open a bot's memory; in a bot's chat, its own",
        group: Group::Forge,
        offers: Some(completion::a_bot),
        run: |app, args| match args {
            [] => {
                if let Some(bot) = app.chat_bot().map(String::from) {
                    return Ok(app.open_memory(&bot));
                }
                app.note("whose memory? `/memory <bot>`, or `tab` in a bot's chat");
                Ok(Vec::new())
            }
            [bot] => Ok(app.open_memory(bot.trim_start_matches('@'))),
            _ => Err(Refusal::Words),
        },
    },
    Command {
        name: "secrets",
        also: &[],
        args: Args::None,
        about: "the secrets bots' commands are given",
        group: Group::Forge,
        offers: None,
        run: |app, _| Ok(app.open_secrets()),
    },
    Command {
        name: "starter",
        also: &[],
        args: Args::None,
        about: "bots suggested for your project",
        group: Group::Forge,
        offers: None,
        run: |app, _| {
            let mut effects = app.show(Screen::Chat, Focus::Typing);
            effects.extend(app.open_launch());
            Ok(effects)
        },
    },
    Command {
        name: "setup",
        also: &[],
        args: Args::May("bot [later]"),
        about: "start a bot's setup interview, or put it off",
        group: Group::Forge,
        offers: Some(completion::a_bot),
        run: super::setups::command,
    },
    Command {
        name: "install",
        also: &[],
        args: Args::Needs(
            &[
                word("url", "e.g. https://github.com/acme/bots"),
                written("[folder] [--at ref]"),
            ],
            &says::INSTALL,
        ),
        about: "add bots from a template, after a look",
        group: Group::Forge,
        offers: None,
        run: |app, args| Ok(app.install(super::install::asked(args).ok_or(Refusal::Words)?)),
    },
    Command {
        name: "connect",
        also: &[],
        args: Args::Needs(
            &[word("server", "e.g. github").hint("its name in mcp/servers.toml")],
            &says::CONNECT,
        ),
        about: "connect an MCP server on this Mac",
        group: Group::Forge,
        offers: None,
        run: |app, args| match args {
            [server] => Ok(app.connect_server(server)),
            _ => Err(Refusal::Words),
        },
    },
    Command {
        name: "mouse",
        also: &[],
        args: Args::None,
        about: "give the terminal the mouse, to select text",
        group: Group::Forge,
        offers: None,
        run: |app, _| Ok(mouse(app)),
    },
    Command {
        name: "details",
        also: &[],
        args: Args::None,
        about: "show or hide the chat's details",
        group: Group::Forge,
        offers: None,
        run: super::details::command,
    },
    Command {
        name: "files",
        also: &[],
        args: Args::None,
        about: "open the factory's files",
        group: Group::Forge,
        offers: None,
        run: |app, _| Ok(app.show(Screen::Files, Focus::Within)),
    },
    Command {
        name: "settings",
        also: &[],
        args: Args::None,
        about: "this Mac's settings, and the factory's",
        group: Group::Forge,
        offers: None,
        run: |app, _| Ok(app.show(Screen::Settings, Focus::Within)),
    },
    Command {
        name: "doctor",
        also: &[],
        args: Args::None,
        about: "check Forge's background service and this Mac",
        group: Group::Forge,
        offers: None,
        run: |_, _| Ok(vec![Effect::Request(Request::Doctor)]),
    },
    Command {
        name: "help",
        also: &[],
        args: Args::None,
        about: "how to move around and ask for things",
        group: Group::Forge,
        offers: None,
        run: |app, _| {
            for line in HELP {
                app.note(line);
            }
            Ok(Vec::new())
        },
    },
    Command {
        name: "quit",
        also: &["q"],
        args: Args::None,
        about: "leave forge",
        group: Group::Forge,
        offers: None,
        run: |_, _| Ok(vec![Effect::Quit]),
    },
];

/// What `/help` says: the few keys everything else is reached with.
const HELP: [&str; 8] = [
    "esc, then ←/→ change the screen (chat, board, files, factory, settings) and ↑/↓ the \
     channel or bot; \
     ⏎ or typing writes again",
    "tab asks a bot from the board, files, factory or settings · ⇧tab hides the prompt on every \
     screen, or shows it again",
    "v in a screen's list shows or hides its details: each step, numbers, paths, tokens · \
     /details does it for the chat",
    "@bot asks a bot · a message without @ goes to the bot the empty prompt names · ! runs a \
     command in your shell",
    "/ lists the commands; keep typing to narrow them, ↑/↓ pick one, ⏎ runs it",
    "click a screen, a channel or a line to go to it, a card again to open it · the wheel \
     scrolls what it's over · drag over text to copy it, or the sidebar's edge to resize it · \
     /mouse gives the terminal its mouse back",
    "^c stops the run here · a message that's only `stop` stops every run in its channel, \
     `@bot stop` only that bot's",
    "^q leaves forge; the bots keep working",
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
    app.asks.bring_back();
    let mut effects = app.open_waiting();
    effects.push(Effect::Request(Request::LoadAsks));
    effects
}

/// `/mouse`: give the mouse back to the terminal, or take it again to
/// click, scroll and copy.
fn mouse(app: &mut App) -> Vec<Effect> {
    let effect = app.switch_mouse();
    app.note(if app.mouse_captured {
        "forge has the mouse: click, scroll with the wheel, drag over text to copy it"
    } else {
        "the terminal has the mouse: drag selects text · /mouse takes it back"
    });
    vec![effect]
}

/// `request` for the run `args` names: `7` or `#7`.
fn on_run(args: &[&str], request: fn(u64) -> Request) -> Ran {
    Ok(vec![Effect::Request(request(run_number(args)?))])
}

fn run_number(args: &[&str]) -> Result<u64, Refusal> {
    let number = args.first().ok_or(Refusal::Words)?;
    forge::text::number(number).ok_or(Refusal::Words)
}

/// `/git` lists the snapshots; `/git restore <n>` puts one back.
fn git(_: &mut App, args: &[&str]) -> Ran {
    let number = |w: Option<&&str>| w.and_then(|n| forge::text::number(n));
    match (args.first().copied(), number(args.get(1))) {
        (Some("restore"), Some(n)) => Ok(vec![Effect::Request(Request::GitRestore(n))]),
        (Some("restore") | None, None) => Ok(vec![Effect::Request(Request::GitSnapshots)]),
        _ => Err(Refusal::Words),
    }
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

    /// The columns the palette has for it in a terminal 108 wide.
    #[test]
    fn no_command_says_more_than_the_palette_shows() {
        for c in COMMANDS {
            let wide = forge::columns::wide(c.about);
            assert!(wide <= 46, "/{}: {wide} columns: {}", c.name, c.about);
        }
    }

    #[test]
    fn every_listed_command_runs() {
        for command in COMMANDS {
            let mut app = App::default();
            let args: &[&str] = match command.name {
                "resume" | "cancel" | "discard" => &["7"],
                "new-channel" => &["ops", "ops"],
                "remove-channel" => &["ops"],
                "instructions" => &["Incidents."],
                "add-bot" | "remove-bot" | "setup" => &["qa"],
                "connect" => &["github"],
                "install" => &["/repo"],
                "git" => &["restore", "4"],
                "workflow" => &["7", "feature"],
                _ => &[],
            };
            app.show(Screen::Files, Focus::Within);
            let effects = command.run(&mut app, args);
            let note = app.entries().last().map(|e| e.text.clone());
            let did = !effects.is_empty()
                || app.screen != Screen::Files
                || app.dialog.is_some()
                || note.is_some();
            assert!(did, "{}: does nothing", command.name);
            assert!(
                !note.is_some_and(|n| n.starts_with("usage:")),
                "{}: its own arguments don't fit it",
                command.name
            );
        }
    }

    /// `/help` names the screens as the header does.
    #[test]
    fn help_names_every_screen_of_the_header() {
        let app = App::default();
        let header = crate::tui::view::tests::screen(&app, 120, 24);
        let header = header.lines().next().unwrap_or_default();
        let named = HELP[0]
            .split_once('(')
            .and_then(|(_, on)| on.split_once(')'));
        let (screens, _) = named.expect("the screens in brackets");
        let mut after = 0;
        for name in screens.split(", ") {
            let at = header[after..].find(name);
            after += at.unwrap_or_else(|| panic!("no {name} in {header}"));
        }
        assert_eq!(screens.split(", ").count(), 5);
    }

    #[test]
    fn what_isnt_listed_doesnt_run() {
        let mut app = App::default();
        // Cards change when you ask a bot (ADR 38).
        for typed in ["new-card Fix it", "move 7 ready", "assign 7 you"] {
            assert!(run(&mut app, typed).is_empty(), "{typed}");
        }
        for typed in ["new-bot qa", "status", "approve 3", "Quit", "x"] {
            assert!(run(&mut app, typed).is_empty(), "{typed}");
        }
        assert_eq!(
            app.entries().last().unwrap().text,
            "there's no /x; type / to see the commands"
        );
    }

    #[test]
    fn a_bots_text_that_reads_as_a_command_changes_nothing() {
        use crate::tui::app::tests::{message, posted};
        let mut app = crate::tui::keys::board::tests::on_board();
        let bots = [
            "/workflow 64 none",
            "/new-channel ops lead",
            "/remove-channel ops",
        ];
        for (seq, text) in (1..).zip(bots) {
            let said = message(seq, "all", "developer", "bot", text);
            assert_eq!(app.update(posted(seq, &said)), [], "{text}");
            let shown = app.entries().last().map(|e| e.text.as_str());
            assert_eq!(shown, Some(text), "shown as it was said");
        }
        assert_eq!((&app.dialog, app.board.awaiting), (&None, false));
    }

    #[test]
    fn a_command_with_words_that_dont_fit_it_says_how_to_write_it() {
        let mut app = App::default();
        assert!(run(&mut app, "resume soon").is_empty());
        assert_eq!(app.entries().last().unwrap().text, "usage: /resume [run]");
        assert!(run(&mut app, "git undo 3").is_empty());
        assert_eq!(
            app.entries().last().unwrap().text,
            "usage: /git [restore snapshot]"
        );
    }

    #[test]
    fn what_a_command_takes_is_shown_and_written_out() {
        let says = |name: &str| {
            let command = named(name).expect("a command");
            (command.args.shown(), command.usage())
        };
        for (name, shown, usage) in [
            ("new-channel", "name bots…", "/new-channel <name> <bots…>"),
            ("workflow", "card workflow", "/workflow <card> <workflow>"),
            ("git", "[restore snapshot]", "/git [restore snapshot]"),
            (
                "install",
                "url [folder] [--at ref]",
                "/install <url> [folder] [--at ref]",
            ),
            ("quit", "", "/quit"),
        ] {
            assert_eq!(says(name), (shown.into(), usage.into()));
        }
    }

    #[test]
    fn the_palette_narrows_to_the_commands_a_word_starts() {
        let names = |word: &str| -> Vec<&str> { matching(word).iter().map(|c| c.name).collect() };
        assert_eq!(names("").len(), COMMANDS.len());
        assert_eq!(
            names("r"),
            ["runs", "resume", "routines", "remove-channel", "remove-bot"]
        );
        assert_eq!(names("h"), ["help"]);
        assert_eq!(names("q"), ["quit"], "by another name too");
        assert_eq!(names("new"), ["new-channel"]);
        assert_eq!(names("m"), ["memory", "mouse"]);
        assert!(names("z").is_empty());
    }
}
