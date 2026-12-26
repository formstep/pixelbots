//! `#80 is finished: done?` (spec §8.4, §10.1): the files the card's work
//! changed, in the box, what's to know before its work comes in, then what
//! each answer does, by the branch and by every bot and card. It never holds
//! what the bot said: that stands once, as a message, on the card's page and
//! in Waiting above the ask.

use super::Card;
use super::fit::Part;
use crate::tui::details::Level;
use crate::tui::view::chat::aside;
use forge::arrivals::{COMMIT_OR_STASH, beside, in_the_way, missed_at, no_place, reason};
use forge::asks::{
    Act, ahead_words, both_words, changed_words, edited_words, finished, lines_words, since_words,
    stays_words,
};
use forge::text::clean;
use forge::when::clock;
use forge_proto::{
    ApprovalInfo, DidntComeIn, DoneAsk, DoneBranch, EditedFile, GrantScope, NotInWhy,
};

/// The most files it names; a line says how many more there are.
const FILES: usize = 5;

/// `level` and `rest` are how much shows of what a program printed, and what
/// shows the rest.
pub(super) fn done(card: &mut Card<'_>, a: &ApprovalInfo, d: &DoneAsk, printed: (Level, &str)) {
    let t = card.t;
    let missed = d.missed.as_ref();
    // The row over it says of which card.
    if card.whose.is_some() && missed.is_none() {
        card.title("finished. Is it done?");
    } else {
        card.title(&finished(d));
    }
    let missed_at = missed.and_then(|missed| missed_at(missed, &clock(missed.at_ms)));
    let from_outside = d.tainted.then(|| {
        let bot = clean(&a.requested_by);
        format!("{bot} had read content from outside")
    });
    let warns = missed_at.into_iter().chain(changed_words(d));
    for warn in warns.chain(from_outside) {
        card.warning(&format!("! {warn}"));
    }
    card.giving(Part::Files, |card| {
        if let Some(since) = since_words(d, clock) {
            card.text(&[(&since, t.muted)]);
        }
        card.gap();
        files(card, a.id, d);
    });
    // What to know before you say yes stays: files are cut first.
    card.stay();
    if let Some(branch) = &d.branch {
        before(card, branch, missed, printed);
    }
    card.gap();
    card.answers = Some(card.rows.len());
    for answer in &std::mem::take(&mut card.takes) {
        card.answer(answer, t.muted, &[(&answer.label, t.text)]);
        if answer.act == Act::Answer(GrantScope::Once) {
            card.giving(Part::Stays, |card| {
                for stays in &d.stays {
                    card.beside(&[(&stays_words(stays), t.muted)]);
                }
            });
        }
    }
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

/// What's to know before its work comes in: that the branch moved on, what's
/// in the way of it, or why it didn't come in the last time.
fn before(
    card: &mut Card<'_>,
    branch: &DoneBranch,
    missed: Option<&DidntComeIn>,
    printed: (Level, &str),
) {
    let t = card.t;
    if let Some(ahead) = ahead_words(branch) {
        card.text(&[(&ahead, t.muted)]);
    }
    let way = branch.comes_in.as_ref();
    if let Some(nowhere) = way.and_then(|way| no_place(way, &branch.onto)) {
        return card.warning(&format!("! {nowhere}"));
    }
    if let Some(yours) = way.and_then(|way| in_the_way(&way.in_the_way)) {
        card.warning(&format!("! {yours}"));
        card.text(&[(COMMIT_OR_STASH, t.muted)]);
    }
    let Some((missed, (why, to_do))) = missed.and_then(|m| Some((m, reason(m)?))) else {
        return;
    };
    card.warning(&format!("! {why}"));
    // Files in conflict and what a check printed stand on the card already.
    let unsaid = matches!(missed.why, NotInWhy::Other(_));
    if let Some(said) = beside(missed).filter(|_| unsaid) {
        for row in aside(&said, t, card.inner(), printed) {
            card.push(row);
        }
    }
    if let Some(to_do) = to_do {
        card.text(&[(&to_do, t.muted)]);
    }
}
