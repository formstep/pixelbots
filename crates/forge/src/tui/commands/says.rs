//! What each command's form says around the parts it asks for: its title,
//! what comes of it, and its last line, which names what `⏎` is about to
//! do with what you filled in.

use crate::tui::app::App;
use crate::tui::board::{STARTS, assigning, has_it};
use crate::tui::dialog::form::{Head, Last};
use forge::text::place;

/// The words of a command's form.
#[derive(Debug)]
pub struct Says {
    pub title: Title,
    /// What comes of it, in a sentence; empty when the title says it all.
    pub under: fn(&App) -> &'static str,
    /// What its first part starts with when you typed nothing for it: what
    /// it is now, for you to change.
    pub now: fn(&App) -> String,
    /// Why there's nothing to pick from, so that it doesn't open.
    pub nothing: fn(&App) -> String,
    /// Its last line until it can be sent: `make the channel`.
    pub act: &'static str,
    /// Its last line when these words would change nothing: `⏎` there
    /// closes the form and sends nothing.
    pub same: fn(&App, &[&str]) -> Option<String>,
    /// Its last line then: what it does with these words, in the channel
    /// it was opened in. ` · ` starts what else comes of it.
    pub ready: fn(&App, &[&str], &str) -> String,
    /// What it's `making` while forged hasn't answered. `None` where the
    /// form closes at once, since what it's about opens or asks you first.
    pub doing: Option<&'static str>,
    /// What `⏎` does on the last line, for the footer: `make it`.
    pub key: &'static str,
}

/// The whole action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Title {
    Plain(&'static str),
    /// With the channel it changes after it: the open one.
    Here(&'static str),
}

/// What most of them have.
const PLAIN: Says = Says {
    title: Title::Plain(""),
    under: |_| "",
    now: |_| String::new(),
    nothing: |_| String::new(),
    act: "",
    same: |_, _| None,
    ready: |_, _, _| String::new(),
    doing: None,
    key: "",
};

pub const NEW_CARD: Says = Says {
    title: Title::Plain("New card"),
    under: |_| "It goes to backlog and starts nothing.",
    act: "make the card",
    ready: |_, _, _| "make the card".into(),
    doing: Some("making"),
    key: "make it",
    ..PLAIN
};

pub const MOVE: Says = Says {
    title: Title::Plain("Move a card"),
    nothing: no_card,
    act: "move the card",
    ready: |_, words, _| {
        let [card, column] = words else {
            return MOVE.act.into();
        };
        // This `⏎` can start work, so the line says so.
        let starts = if *column == "ready" { STARTS } else { "" };
        let also = if starts.is_empty() { "" } else { " · " };
        format!("move #{card} to {column}{also}{starts}")
    },
    doing: Some("moving"),
    key: "move it",
    ..PLAIN
};

pub const ASSIGN: Says = Says {
    title: Title::Plain("Assign a card"),
    nothing: no_card,
    act: "assign the card",
    same: |app, words| match words {
        [card, who] => has_it(app, card, who),
        _ => None,
    },
    ready: |app, words, _| match words {
        [card, who] => assigning(app, card, who),
        _ => ASSIGN.act.into(),
    },
    doing: Some("assigning"),
    key: "assign it",
    ..PLAIN
};

pub const WORKFLOW: Says = Says {
    title: Title::Plain("Set a card's workflow"),
    under: |_| "The card starts it in ready. Nothing starts now.",
    nothing: no_card,
    act: "set the workflow",
    ready: |_, words, _| match words {
        [card, "none"] => format!("set #{card}'s workflow to the factory's"),
        [card, workflow] => format!("set #{card}'s workflow to {workflow}"),
        _ => WORKFLOW.act.into(),
    },
    key: "set it",
    ..PLAIN
};

pub const CANCEL: Says = Says {
    title: Title::Plain("Stop a run"),
    under: |_| "It can't be resumed after.",
    nothing: |_| "no run is going".into(),
    act: "stop the run",
    ready: |_, words, _| format!("stop run #{}", words.concat()),
    doing: Some("stopping"),
    key: "stop it",
    ..PLAIN
};

pub const DISCARD: Says = Says {
    title: Title::Plain("Discard a run"),
    under: |_| "You're asked once more before it goes.",
    nothing: |_| "no run is interrupted".into(),
    act: "discard the run",
    ready: |_, words, _| format!("discard run #{} · asks first", words.concat()),
    key: "go on",
    ..PLAIN
};

pub const LINK_PROJECT: Says = Says {
    title: Title::Plain("Link your code"),
    under: |_| "Your project's folder. Forge changes nothing there until you ask.",
    act: "link the folder",
    ready: |_, _, _| "link the folder".into(),
    doing: Some("linking"),
    key: "link it",
    ..PLAIN
};

pub const NEW_CHANNEL: Says = Says {
    title: Title::Plain("New channel"),
    nothing: |_| "the factory has no bots yet; /starter suggests some".into(),
    act: "make the channel",
    ready: |_, words, _| match words.first() {
        Some(name) => format!("make #{}", name.trim_start_matches('#')),
        None => NEW_CHANNEL.act.into(),
    },
    doing: Some("making"),
    key: "make it",
    ..PLAIN
};

pub const REMOVE_CHANNEL: Says = Says {
    title: Title::Plain("Remove a channel"),
    under: |_| "You're asked once more before it goes.",
    nothing: |_| {
        "there's no channel to remove: #all stays, and so does one an automation posts in".into()
    },
    act: "remove the channel",
    ready: |_, words, _| format!("remove #{} · asks first", words.concat()),
    key: "go on",
    ..PLAIN
};

pub const INSTRUCTIONS: Says = Says {
    title: Title::Here("Instructions for"),
    under: |app| {
        if purpose(app).is_empty() {
            "Shown at the channel's top, and read by its bots."
        } else {
            "Shown at the channel's top, and read by its bots. `clear` takes them away."
        }
    },
    now: purpose,
    act: "save the instructions",
    ready: |_, _, _| "save the instructions".into(),
    doing: Some("saving"),
    key: "save it",
    ..PLAIN
};

pub const ADD_BOT: Says = Says {
    title: Title::Here("Add bots to"),
    under: |_| "They read the channel from now on.",
    nothing: |app| match app.current.as_str() {
        "all" => ALL_IN_ALL.into(),
        here => format!("every bot is in #{here} already"),
    },
    act: "add the bots",
    ready: |_, bots, here| format!("add {} to #{here}", named(bots)),
    doing: Some("adding"),
    key: "add",
    ..PLAIN
};

pub const REMOVE_BOT: Says = Says {
    title: Title::Here("Take bots out of"),
    under: |_| "They stop reading the channel. One bot has to stay.",
    nothing: |app| match app.current.as_str() {
        "all" => ALL_IN_ALL.into(),
        here => format!("no bot is in #{here}"),
    },
    act: "take the bots out",
    ready: |_, bots, here| format!("take {} out of #{here}", named(bots)),
    doing: Some("taking"),
    key: "take out",
    ..PLAIN
};

pub const INSTALL: Says = Says {
    title: Title::Plain("Install a template"),
    under: |_| "You look it over before anything is written.",
    act: "look at the template",
    ready: |_, _, _| "look at the template".into(),
    key: "look",
    ..PLAIN
};

pub const CONNECT: Says = Says {
    title: Title::Plain("Connect an MCP server"),
    under: |_| "Settings opens, where you sign in or type its key.",
    act: "connect the server",
    ready: |_, words, _| format!("connect {}", words.concat()),
    key: "connect",
    ..PLAIN
};

const ALL_IN_ALL: &str = "every bot is in #all; /new-channel makes a channel for fewer";

fn no_card(app: &App) -> String {
    match app.board.info {
        Some(_) => "there's no card to pick; /new-card makes one".into(),
        None => "the board is still loading; try again in a moment".into(),
    }
}

/// What the open channel is for.
fn purpose(app: &App) -> String {
    let about = app.about.get(&app.current);
    about
        .and_then(|channel| channel.instructions.clone())
        .unwrap_or_default()
}

/// One bot by its name, more by how many.
fn named(bots: &[&str]) -> String {
    match bots {
        [bot] => (*bot).to_string(),
        bots => format!("{} bots", bots.len()),
    }
}

impl Says {
    /// What its form says above its parts, opened in the channel `here`.
    pub fn head(&self, app: &App, here: &str) -> Head {
        Head {
            title: match self.title {
                Title::Plain(title) => title.to_string(),
                Title::Here(title) => format!("{title} {}", place(here)),
            },
            under: (self.under)(app).into(),
            about: None,
        }
    }

    /// Its form's last line once it has all of its `words`.
    pub fn last(&self, app: &App, words: &[&str], here: &str) -> Last {
        match (self.same)(app, words) {
            Some(same) => Last::Same(same),
            None => Last::Does((self.ready)(app, words, here)),
        }
    }
}
