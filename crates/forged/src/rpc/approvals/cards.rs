//! What an ask to move or edit a card shows (spec §8.4, §10.1): the card's
//! texts, some of which someone else wrote, without secrets and with a mark
//! for each character you wouldn't see. The card's version isn't told: it's
//! for the check that what you OK is still so.

use super::super::board::{actor, card_priority, columns};
use super::{as_shown, asked_write, name_shown};
use crate::rpc::wire;
use forge_core::approval::{EditAsk, MoveAsk, SetsOff, StartAsk, Was};
use forge_core::board::Who;
use forge_core::redact::Redactor;
use forge_core::text::Lines;

/// A move, as clients see it: the card whole, and the work it starts.
pub(super) fn moved(asked: &MoveAsk, secrets: &Redactor) -> forge_proto::MoveAsk {
    let one = |text: &str| as_shown(text, Lines::One, secrets);
    let card = &asked.card;
    forge_proto::MoveAsk {
        card: wire(card.number),
        project: name_shown(&card.project, secrets),
        from: columns::asked(&asked.from, secrets),
        to: to(asked, secrets),
        title: one(&card.title),
        description: as_shown(&card.description, Lines::Many, secrets),
        labels: card.labels.iter().map(|l| one(l)).collect(),
        priority: card_priority(card.priority),
        assignee: card.assignee.as_ref().map(actor),
        starts: asked.starts.iter().map(|s| start(s, secrets)).collect(),
        sets_off: asked
            .sets_off
            .iter()
            .map(|s| sets_off(s, secrets))
            .collect(),
        tainted: card.tainted,
    }
}

/// Where the card goes: on another project's board, the column says so in
/// its name, which is all that a client shows of it.
fn to(asked: &MoveAsk, secrets: &Redactor) -> forge_proto::ColumnInfo {
    let column = columns::asked(&asked.to, secrets);
    match &asked.into {
        None => column,
        Some(into) => forge_proto::ColumnInfo {
            name: format!("{} on {}", column.name, name_shown(into.as_str(), secrets)),
            ..column
        },
    }
}

/// Work that a move starts, as clients see it.
pub(super) fn start(s: &StartAsk, secrets: &Redactor) -> forge_proto::StartAsk {
    let one = |text: &str| as_shown(text, Lines::One, secrets);
    forge_proto::StartAsk {
        card: wire(s.card),
        title: one(&s.title),
        bot: name_shown(s.bot.as_str(), secrets),
        starts: one(&s.starts),
        after: s.after.iter().map(|n| wire(*n)).collect(),
    }
}

/// A routine that a move sets off, as clients see it.
pub(super) fn sets_off(s: &SetsOff, secrets: &Redactor) -> forge_proto::SetsOff {
    forge_proto::SetsOff {
        routine: name_shown(s.routine.as_str(), secrets),
        starts: as_shown(&s.starts, Lines::One, secrets),
    }
}

/// An edit, as clients see it: each field it changes, as it is and as it
/// would be.
pub(super) fn edited(asked: &EditAsk, secrets: &Redactor) -> forge_proto::EditAsk {
    let one = |text: &str| as_shown(text, Lines::One, secrets);
    let labels = |all: &Vec<String>| all.iter().map(|l| one(l)).collect();
    let who = |who: &Option<Who>| who.as_ref().map(actor);
    forge_proto::EditAsk {
        card: wire(asked.number),
        project: name_shown(&asked.project, secrets),
        title: one(&asked.title),
        new_title: asked.new_title.as_deref().map(one),
        description: asked.description.as_ref().map(asked_write),
        labels: asked.labels.as_ref().map(|was| both(was, labels)),
        priority: asked
            .priority
            .as_ref()
            .map(|was| both(was, |p| card_priority(*p))),
        assignee: asked.assignee.as_ref().map(|was| both(was, who)),
    }
}

/// A field as it is and as it would be, each `shown`.
fn both<T, U>(was: &Was<T>, shown: impl Fn(&T) -> U) -> forge_proto::Was<U> {
    forge_proto::Was {
        was: shown(&was.was),
        now: shown(&was.now),
    }
}
