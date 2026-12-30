//! `Is it done?` (spec §8.4, §10.1): the question, what's to know before you
//! say yes, then what each answer does, by the branch and by every bot and
//! card. What helps you decide stands under that. On the card's page it's the
//! files the work changed, in the box: what its bot said stands above the
//! ask. In Waiting it's [`report`]'s.

mod report;

use super::Card;
use crate::tui::details::Level;
use crate::tui::view::chat::aside;
use forge::arrivals::{Beside, COMMIT_OR_STASH, beside, in_the_way, missed_at, no_place, reason};
use forge::asks::{
    Act, ahead_words, both_words, changed_words, edited_words, lines_words, question, since_words,
    stays_words, untested_words,
};
use forge::when::clock;
use forge_proto::{ApprovalInfo, DoneAsk, EditedFile, GrantScope, NotInWhy};
pub(in crate::tui::view) use report::InWaiting;

/// The most files it names; a line says how many more there are.
const FILES: usize = 5;

/// The ask in Waiting, up to its answers: what helps to give one comes with
/// [`InWaiting`]. It's the only one that's open, so its question needs no
/// sign of its own, and what a program printed is for its card to show.
pub(super) fn in_waiting(card: &mut Card<'_>, d: &DoneAsk) {
    card.text(&[(question(d), card.t.strong)]);
    warn(card, warnings(d), None);
    answers(card, d);
}

/// The whole ask on the card's page, where `level` is how much shows of what
/// a program printed.
pub(super) fn on_its_card(card: &mut Card<'_>, a: &ApprovalInfo, d: &DoneAsk, level: Level) {
    card.title(question(d));
    warn(card, warnings(d), Some(level));
    answers(card, d);
    card.gap();
    files(card, a.id, d);
    card.stay();
    let branch = d.branch.as_ref();
    let tested = branch.and_then(|branch| ahead_words(branch).or_else(|| untested_words(branch)));
    if let Some(tested) = tested {
        card.gap();
        card.text(&[(&tested, card.t.muted)]);
    }
}

/// Puts `warnings` on the card. `level` is how much shows of what a program
/// printed, if any of it does.
fn warn(card: &mut Card<'_>, warnings: Vec<Warning>, level: Option<Level>) {
    let t = card.t;
    for Warning {
        says,
        printed,
        to_do,
    } in warnings
    {
        card.warning(&format!("! {says}"));
        if let (Some(printed), Some(level)) = (printed, level) {
            for row in aside(&printed, t, card.inner(), (level, " · v")) {
                card.push(row);
            }
        }
        if let Some(to_do) = to_do {
            card.warned(|card| card.text(&[(&to_do, t.muted)]));
        }
    }
}

/// The answers with all they do.
fn answers(card: &mut Card<'_>, d: &DoneAsk) {
    let t = card.t;
    card.gap();
    card.answering(|card| {
        for answer in &std::mem::take(&mut card.takes) {
            card.answer(answer, t.accent, &[(&answer.label, t.text)]);
            if answer.act == Act::Answer(GrantScope::Once) {
                for stays in &d.stays {
                    card.beside(&[(&stays_words(stays), t.muted)]);
                }
            }
        }
    });
}

/// What to know before you say yes.
struct Warning {
    says: String,
    /// What a program said of it, if nothing else on the card's page does.
    printed: Option<Beside>,
    /// What helps.
    to_do: Option<String>,
}

impl From<String> for Warning {
    fn from(says: String) -> Self {
        Self {
            says,
            printed: None,
            to_do: None,
        }
    }
}

/// That its work didn't come in, what's in its way now, what has changed
/// since you were asked or said yes, and that a bot that worked on it had
/// read content from outside.
fn warnings(d: &DoneAsk) -> Vec<Warning> {
    let missed = d.missed.as_ref();
    let at = missed.map(|missed| missed_at(missed, &clock(missed.at_ms)));
    let mut warns: Vec<Warning> = at.into_iter().map(Warning::from).collect();
    let branch = d.branch.as_ref();
    let way = branch.and_then(|branch| Some((branch.comes_in.as_ref()?, &branch.onto)));
    if let Some(nowhere) = way.and_then(|(way, onto)| no_place(way, onto)) {
        warns.push(nowhere.into());
    } else {
        let yours = way.and_then(|(way, _)| in_the_way(&way.in_the_way));
        warns.extend(yours.map(|says| Warning {
            to_do: Some(COMMIT_OR_STASH.into()),
            ..says.into()
        }));
        let why = missed.and_then(|missed| Some((missed, reason(missed)?)));
        warns.extend(why.map(|(missed, (says, to_do))| Warning {
            says,
            // Files in conflict and what a check printed stand on the card
            // already.
            printed: beside(missed).filter(|_| matches!(missed.why, NotInWhy::Other(_))),
            to_do,
        }));
    }
    let changed = since_words(d, clock).into_iter().chain(changed_words(d));
    warns.extend(changed.map(Warning::from));
    if d.tainted {
        // Any bot that worked on it since you last answered, not only the
        // one whose ask it is.
        let says = "a bot on this card had read content from outside";
        warns.push(says.to_string().into());
    }
    warns
}

/// The files its work changed: as Git has them if it's on a branch, those
/// that are new since your yes first, else those the edit tools changed.
fn files(card: &mut Card<'_>, id: u64, d: &DoneAsk) {
    let Some(branch) = &d.branch else {
        let edited: Vec<File<'_>> = d.edited.iter().map(File::from).collect();
        return named(card, id, "edited", &edited, "no files", |_| String::new());
    };
    let lines = |more: &[File<'_>]| format!(", {}", lines_words(more.iter().map(|m| m.file)));
    if !branch.new.is_empty() {
        let new: Vec<File<'_>> = branch.new.iter().map(File::from).collect();
        named(card, id, "new", &new, "", lines);
    }
    let Some(files) = &branch.files else {
        return card.named("changed", "what changed can't be read");
    };
    let note = format!(" · {}", both_words(branch));
    let mut changed: Vec<File<'_>> = files
        .iter()
        .map(|changed| File {
            file: &changed.file,
            note: if changed.both { &note } else { "" },
        })
        .collect();
    // What main changed too is what you'd look at.
    changed.sort_by_key(|file| file.note.is_empty());
    named(card, id, "changed", &changed, "no files", lines);
}

/// A file, and what Forge says of it.
struct File<'a> {
    file: &'a EditedFile,
    note: &'a str,
}

impl<'a> From<&'a EditedFile> for File<'a> {
    fn from(file: &'a EditedFile) -> Self {
        Self { file, note: "" }
    }
}

/// The first of `files` under Forge's `name` for them, and how many more
/// there are, with what `of_more` says of those; `none` if there are none.
fn named(
    card: &mut Card<'_>,
    id: u64,
    name: &str,
    files: &[File<'_>],
    none: &str,
    of_more: fn(&[File<'_>]) -> String,
) {
    if files.is_empty() {
        return card.named(name, none);
    }
    let (shown, more) = files.split_at(files.len().min(FILES));
    for (i, File { file, note }) in shown.iter().enumerate() {
        let name = if i == 0 { name } else { "" };
        card.named_in(name, &edited_words(file), note);
    }
    if !more.is_empty() {
        let s = if more.len() == 1 { "" } else { "s" };
        let (left, of_more) = (more.len(), of_more(more));
        let rest = format!("⋯ {left} more file{s}{of_more}: `forge approval show {id}` shows them");
        card.text(&[(&rest, card.t.accent)]);
    }
}
