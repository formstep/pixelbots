//! Slash commands (spec §6.4): the one list of the commands that work
//! today. The palette shows exactly this list and Enter runs from it, so
//! no command is offered that doesn't work, and none works unoffered.
//! Commands of later milestones join the list with their work.
//!
//! Only your own typing reaches a command: a bot's text that looks like
//! one is just text, and so is anything posted in a chat.

mod args;
mod says;

pub use args::{Arg, Args, Takes};
pub use says::Says;
#[cfg(test)]
pub use says::WORKFLOW;

use super::app::{App, Effect, Focus, Part, Request};
use super::completion::{self, Offers};
use super::places::{Place, View};
use super::wanted::Wanted;
use args::{one, word, written};
use forge_proto::LEAD_CHAT;

/// The palette's groups, in spec §6.4's order. Groups whose commands
/// arrive later aren't here yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
    Projects,
    Bots,
    Runs,
    Git,
    Forge,
}

impl Group {
    pub fn title(self) -> &'static str {
        match self {
            Self::Projects => "projects",
            Self::Bots => "bots",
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
            Args::None | Args::May(_) | Args::Text(_) => None,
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
        name: "new-project",
        also: &[],
        args: Args::Text("what for"),
        about: "tell lead what you want; it proposes a project",
        group: Group::Projects,
        offers: None,
        run: |app, args| app.ask_for_new(Wanted::Project, args.first().copied()),
    },
    Command {
        name: "projects",
        also: &[],
        args: Args::None,
        about: "go to your projects",
        group: Group::Projects,
        offers: None,
        run: |app, _| Ok(app.go_to_projects()),
    },
    Command {
        name: "workflow",
        also: &[],
        args: Args::Needs(&[one("card"), one("workflow")], &says::WORKFLOW),
        about: "set its workflow, or `none` for the factory's",
        group: Group::Projects,
        offers: Some(crate::tui::board::workflow_words),
        run: App::name_workflow,
    },
    Command {
        name: "new-bot",
        also: &[],
        args: Args::Text("job"),
        about: "tell lead what it should do; it proposes a bot",
        group: Group::Bots,
        offers: None,
        run: |app, args| app.ask_for_new(Wanted::Bot, args.first().copied()),
    },
    Command {
        name: "factory",
        also: &[],
        args: Args::None,
        about: "open what goes on in the factory",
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
        about: "open what waits on you",
        group: Group::Runs,
        offers: None,
        run: |app, _| Ok(asks(app)),
    },
    Command {
        name: "resume",
        also: &[],
        args: Args::May("run"),
        about: "resume a stopped run, or one at a limit",
        group: Group::Runs,
        offers: Some(completion::resumable_runs),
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
        about: "open the factory's chat, with its lead",
        group: Group::Forge,
        offers: None,
        run: |app, _| Ok(app.go_to_chat(LEAD_CHAT, Focus::Typing)),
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
        name: "memory",
        also: &[],
        args: Args::May("bot"),
        about: "open a bot's memory",
        group: Group::Forge,
        offers: Some(completion::a_bot),
        run: |app, args| match args {
            [] => {
                app.note("whose memory? `/memory <bot>`, or `memory` on a bot's page");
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
            let mut effects = app.go_to_chat(LEAD_CHAT, Focus::Typing);
            effects.extend(app.open_launch());
            Ok(effects)
        },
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
        about: "show or hide each step, in chats and on cards",
        group: Group::Forge,
        offers: None,
        run: super::details::command,
    },
    Command {
        name: "knowledge",
        also: &[],
        args: Args::None,
        about: "open what all projects share",
        group: Group::Forge,
        offers: None,
        run: |app, _| {
            let knowledge = Some(View::Knowledge);
            Ok(app.go_to_view(&Place::Factory, knowledge, Focus::Within))
        },
    },
    Command {
        name: "settings",
        also: &[],
        args: Args::None,
        about: "this Mac's display, models, secrets, servers",
        group: Group::Forge,
        offers: None,
        run: |app, _| Ok(app.go_to_settings()),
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
const HELP: [&str; 13] = [
    "at the left is what waits on you, the factory, your projects and the bots: ↑/↓ go through \
     them, ←/→ through the views of one, ⏎ goes into the page and esc back out · the factory has \
     its chat, its activity, what was used, knowledge and settings · ^o goes to what waits on you \
     from anywhere: one ask is open there, ↑/↓ open another",
    "a project has its board, its chat, its files and what it's about · the arrows move \
     between its cards, and ⏎ opens one · ⏎ on a file opens a copy to read in your text \
     editor, and on a document in knowledge the document itself, or a copy if it isn't plain \
     Markdown · `! tainted` on a card: a run that had read content from outside wrote its title \
     or its text",
    "^p goes to your previous message in a chat, ^n to the next one and then to the newest · \
     pgup and pgdn scroll, and end goes to the newest message while the prompt is empty",
    "tab writes from anywhere: to the project, the bot or the card you're on, else to the \
     lead · alt+⏎ breaks a line, ↑ in an empty prompt brings back your last message · ⇧tab \
     hides the prompt on every screen, or shows it again",
    "/details shows or hides what bots did step by step and what you said yes to, in every \
     chat and on every open card, and there the card's history too: who made, moved and \
     changed it · on a card v does the same",
    "@bot asks a bot · a message without @ goes to the bot the empty prompt names · ! runs a \
     command in your shell",
    "/ lists the commands; keep typing to narrow them, ↑/↓ pick one, ⏎ runs it",
    "click a place, a view or a line to go to it, a card again to open it · the wheel \
     scrolls what it's over · drag over text to copy it · /mouse gives the terminal its \
     mouse back",
    "^c stops the run here · a message that's only `stop` stops every run in its chat, \
     `@bot stop` only that bot's",
    "settings has how many bots work at once on this Mac, which only you change · the \
     factory's other settings are in its files: forge.toml has the default model and budgets, a \
     bot's bot.toml its model and permissions, routines/ the routines, mcp/servers.toml the \
     connections · ask a bot to change them; a change to permissions waits for your yes",
    "/new-project tells the lead what you want: it proposes the project, and your yes makes it · \
     + new project at the left puts that command in the prompt · \
     `forge project` makes and changes projects, `forge folder` says where their code is on \
     this Mac",
    "/new-bot tells the lead what a new bot should do: it proposes the bot, Forge shows you what \
     that may do, and your yes makes it · to have a bot told something else, tell the lead",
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
    let typed = typed.trim();
    let (word, rest) = typed.split_once(char::is_whitespace).unwrap_or((typed, ""));
    if word.is_empty() {
        return Vec::new();
    }
    if let Some(command) = named(word) {
        return command.run(app, &command.args.of(rest));
    }
    app.note(&format!("there's no /{word}; type / to see the commands"));
    Vec::new()
}

/// Open Waiting, where an ask whose answer never got a reply can be answered
/// again (forged refuses a second answer).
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
    use crate::tui::app::Screen;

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
                "connect" => &["github"],
                "install" => &["/repo"],
                "git" => &["restore", "4"],
                "workflow" => &["7", "feature"],
                _ => &[],
            };
            app.show(Screen::Knowledge, Focus::Within);
            let effects = command.run(&mut app, args);
            let note = app.entries().last().map(|e| e.text.clone());
            let did = !effects.is_empty()
                || app.screen != Screen::Knowledge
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

    /// Each goes straight to its view of the factory, from wherever you are
    /// and whichever view you left it on.
    #[test]
    fn knowledge_and_settings_open_their_view_of_the_factory() {
        use crate::tui::keys::tests::with_bots;
        for (command, view) in [
            ("knowledge", View::Knowledge),
            ("settings", View::Settings),
            ("secrets", View::Settings),
            ("connect github", View::Settings),
        ] {
            for width in [80, 120] {
                let mut app = with_bots();
                app.update(crate::tui::app::Msg::Resized { width, height: 24 });
                app.go_to_view(&Place::Factory, Some(View::Used), Focus::Within);
                app.go_to_project("shop");
                run(&mut app, command);
                assert_eq!(app.place_lit(), Place::Factory, "/{command}");
                assert_eq!(app.view_lit(), Some(view), "/{command}");
                assert_eq!(app.focus(), Focus::Within, "/{command}");
                app.go_out();
                assert_eq!(app.focus(), Focus::Navigating, "/{command}: its views");
                assert!(app.page_on_screen());
                app.go_to_project("shop");
                app.go_to_place(&Place::Factory, Focus::Within);
                assert_eq!(app.view_lit(), Some(view), "as you left it");
            }
        }
    }

    /// `/help` names the places from the top of the sidebar, and the views of
    /// the factory and of a project as the header does.
    #[test]
    fn help_names_every_place_and_the_views_of_two() {
        let in_order = |line: &str, names: &[&str]| {
            let mut after = 0;
            for name in names {
                let at = line[after..].find(name);
                after += at.unwrap_or_else(|| panic!("no {name} in {line}"));
            }
        };
        in_order(HELP[0], &["waits", "factory", "projects", "bots"]);
        let views = ["chat", "activity", "used", "knowledge", "settings"];
        in_order(HELP[0], &views);
        in_order(HELP[1], &["board", "chat", "files", "about"]);
    }

    /// Settings says only that everything else is in the factory's files,
    /// and projects are in none.
    #[test]
    fn help_says_which_file_holds_what_and_what_changes_a_project() {
        let all = HELP.join("\n");
        for said in [
            "settings has how many bots work at once on this Mac",
            "forge.toml has the default model and budgets",
            "bot.toml its model and permissions",
            "routines/ the routines",
            "mcp/servers.toml the connections",
            "waits for your yes",
            "/new-project tells the lead what you want",
            "+ new project at the left puts that command in the prompt",
            "`forge project` makes and changes projects",
            "`forge folder` says where their code is on this Mac",
            "/new-bot tells the lead what a new bot should do",
        ] {
            assert!(all.contains(said), "{said}");
        }
    }

    #[test]
    fn help_says_what_the_mark_on_a_card_means() {
        let says = "`! tainted` on a card: a run that had read content from outside wrote its \
                    title or its text";
        assert!(HELP[1].ends_with(says), "{}", HELP[1]);
    }

    /// The keys no footer names.
    #[test]
    fn help_names_the_keys_the_footer_has_no_room_for() {
        let all = HELP.join("\n");
        for key in [
            "alt+⏎",
            "↑ in an empty prompt",
            "^p goes to your previous message",
            "^n to the next one",
            "pgup and pgdn scroll",
            "end goes to the newest message",
            "⇧tab",
            "^q",
        ] {
            assert!(all.contains(key), "{key}");
        }
    }

    #[test]
    fn what_isnt_listed_doesnt_run() {
        let mut app = App::default();
        // Cards change when you ask a bot (ADR 38).
        for typed in ["new-card Fix it", "move 7 ready", "assign 7 you"] {
            assert!(run(&mut app, typed).is_empty(), "{typed}");
        }
        // Projects took the place of channels (ADR 46).
        for typed in ["new-channel ops qa", "add-bot qa", "instructions x"] {
            assert!(run(&mut app, typed).is_empty(), "{typed}");
        }
        // Bots have no setup interview any more (ADR 51).
        for typed in ["setup", "setup qa"] {
            assert!(run(&mut app, typed).is_empty(), "{typed}");
        }
        for typed in ["edit-bot qa", "status", "approve 3", "Quit", "x"] {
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
        let mut app = crate::tui::keys::project::tests::on_board();
        let bots = ["/workflow 64 none", "/cancel 1", "/discard 1"];
        for (seq, text) in (1..).zip(bots) {
            let said = message(seq, "shop", "developer", "bot", text);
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
            ("workflow", "card workflow", "/workflow <card> <workflow>"),
            ("git", "[restore snapshot]", "/git [restore snapshot]"),
            ("new-project", "[what for]", "/new-project [what for]"),
            ("new-bot", "[job]", "/new-bot [job]"),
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
        assert_eq!(names("r"), ["runs", "resume", "routines"]);
        assert_eq!(names("h"), ["help"]);
        assert_eq!(names("q"), ["quit"], "by another name too");
        assert_eq!(names("m"), ["memory", "mouse"]);
        assert!(names("z").is_empty());
    }
}
