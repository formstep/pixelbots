//! What a new bot may do, in the words you're asked with (ADR 51).
//!
//! Every rule there is has its word here, or [`may_do`] says nothing at all
//! and no such bot is proposed: you never say yes to a permission you weren't
//! told of. A rule that's added to `bot.toml` doesn't build until it has its
//! place here.

use crate::config::{BoardModes, FilePerms, GitPerms, PermissionsSection, Sandbox};
use crate::permissions::{BotsRule, Mode, ProjectsRule};

/// What a bot may do, asks before and never does, each as the rest of a
/// sentence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MayDo {
    /// `read your files and their history, comment on cards`.
    pub may: String,
    /// `before it changes a file, … or does anything else`.
    pub asks: String,
    /// `deletes a file or pushes`; none if there's nothing it never does.
    pub never: Option<String>,
}

/// `rules` in plain words, if each of them has one.
pub fn may_do(rules: &PermissionsSection) -> Option<MayDo> {
    let PermissionsSection {
        env,
        sandbox,
        commands,
        mcp,
        secrets,
        files,
        git,
        board,
        projects,
        bots,
    } = rules;
    let has_more = !(env.is_empty()
        && *sandbox == Sandbox::Automated
        && commands.is_empty()
        && mcp.is_empty()
        && secrets.is_empty()
        && *projects == ProjectsRule::Never
        && *bots == BotsRule::Never);
    if has_more {
        return None;
    }
    let (mut may, mut asks, mut never) = (Vec::new(), Vec::new(), Vec::new());
    let may_change = files_and_git(files, git, &mut may, &mut asks, &mut never)?;
    if !may_change {
        may.insert(0, "read your files and their history");
    }
    on_the_board(*board, &mut may, &mut asks)?;
    // Every command is asked about, as is what no rule covers.
    asks.push("runs a command");
    asks.push("does anything else");
    Some(MayDo {
        may: may.join(", "),
        asks: format!("before it {}", either(&asks)),
        never: (!never.is_empty()).then(|| either(&never)),
    })
}

/// The words for files and Git, and whether it changes files unasked.
fn files_and_git(
    files: &FilePerms,
    git: &GitPerms,
    may: &mut Vec<&'static str>,
    asks: &mut Vec<&'static str>,
    never: &mut Vec<&'static str>,
) -> Option<bool> {
    let FilePerms {
        read,
        write,
        delete,
    } = files;
    let GitPerms {
        read: history,
        write: commit,
        push,
        hooks,
    } = git;
    if (*read, *history, *hooks) != (Mode::Always, Mode::Always, Mode::Never) {
        return None;
    }
    match (write, delete) {
        (Mode::Always, Mode::Ask) => {
            may.push("read and change your files");
            asks.push("deletes a file");
        }
        (Mode::Ask, Mode::Never) => {
            asks.push("changes a file");
            never.push("deletes a file");
        }
        (Mode::Never, Mode::Never) => never.push("changes or deletes a file"),
        _ => return None,
    }
    for (mode, does, word) in [(commit, "commit", "commits"), (push, "push", "pushes")] {
        match mode {
            Mode::Always => may.push(does),
            Mode::Ask => asks.push(word),
            Mode::Never => never.push(word),
        }
    }
    Some(*write == Mode::Always)
}

/// The words for the board. What's left out there is asked about, or never
/// happens without a rule of its own (`ready_card`, a proposal).
fn on_the_board(
    board: BoardModes,
    may: &mut Vec<&'static str>,
    asks: &mut Vec<&'static str>,
) -> Option<()> {
    let BoardModes {
        create_card,
        comment,
        ready_card,
        move_card,
        edit_card,
        propose_brief,
        propose_glossary_term,
        propose_adr,
    } = board;
    let unsaid = [ready_card, move_card, edit_card, propose_brief];
    if unsaid.iter().any(Option::is_some) || comment != Some(Mode::Always) {
        return None;
    }
    may.push("comment on cards");
    match create_card {
        None => {}
        Some(Mode::Ask) => asks.push("makes a card"),
        Some(Mode::Always | Mode::Never) => return None,
    }
    match (propose_glossary_term, propose_adr) {
        (None, None) => {}
        (Some(Mode::Ask), Some(Mode::Ask)) => asks.push("proposes a term or a decision"),
        _ => return None,
    }
    Some(())
}

/// `a`, `a or b`, `a, b or c`.
fn either(items: &[&str]) -> String {
    match items {
        [rest @ .., last] if !rest.is_empty() => format!("{} or {last}", rest.join(", ")),
        _ => items.concat(),
    }
}
