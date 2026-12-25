//! What each command's form says around the parts it asks for: its title,
//! what comes of it, and its last line, which names what `⏎` is about to
//! do with what you filled in.

use crate::tui::app::App;

/// The words of a command's form.
#[derive(Debug)]
pub struct Says {
    /// The whole action.
    pub title: &'static str,
    /// What comes of it, in a sentence.
    pub under: &'static str,
    /// Why there's nothing to pick from, so that it doesn't open.
    pub nothing: fn(&App) -> String,
    /// Its last line until it can be sent: `stop the run`.
    pub act: &'static str,
    /// Its last line then: what it does with these words. ` · ` starts what
    /// else comes of it.
    pub ready: fn(&[&str]) -> String,
    /// What it's `stopping` while forged hasn't answered. `None` where the
    /// form closes at once, since what it's about opens or asks you first.
    pub doing: Option<&'static str>,
    /// What `⏎` does on the last line, for the footer: `stop it`.
    pub key: &'static str,
}

/// What most of them have.
const PLAIN: Says = Says {
    title: "",
    under: "",
    nothing: |_| String::new(),
    act: "",
    ready: |_| String::new(),
    doing: None,
    key: "",
};

pub const WORKFLOW: Says = Says {
    title: "Set a card's workflow",
    under: "The card starts it in ready. Nothing starts now.",
    nothing: no_card,
    act: "set the workflow",
    ready: |words| match words {
        [card, "none"] => format!("set #{card}'s workflow to the factory's"),
        [card, workflow] => format!("set #{card}'s workflow to {workflow}"),
        _ => WORKFLOW.act.into(),
    },
    key: "set it",
    ..PLAIN
};

pub const CANCEL: Says = Says {
    title: "Stop a run",
    under: "It can't be resumed after.",
    nothing: |_| "no run is going".into(),
    act: "stop the run",
    ready: |words| format!("stop run #{}", words.concat()),
    doing: Some("stopping"),
    key: "stop it",
};

pub const DISCARD: Says = Says {
    title: "Discard a run",
    under: "You're asked once more before it goes.",
    nothing: |_| "no run is interrupted".into(),
    act: "discard the run",
    ready: |words| format!("discard run #{} · asks first", words.concat()),
    key: "go on",
    ..PLAIN
};

pub const INSTALL: Says = Says {
    title: "Install a template",
    under: "You look it over before anything is written.",
    act: "look at the template",
    ready: |_| "look at the template".into(),
    key: "look",
    ..PLAIN
};

pub const CONNECT: Says = Says {
    title: "Connect an MCP server",
    under: "Settings opens, where you sign in or type its key.",
    act: "connect the server",
    ready: |words| format!("connect {}", words.concat()),
    key: "connect",
    ..PLAIN
};

fn no_card(app: &App) -> String {
    match app.board.info {
        Some(_) => "there's no card to pick; ask a bot for one".into(),
        None => "the board is still loading; try again in a moment".into(),
    }
}
