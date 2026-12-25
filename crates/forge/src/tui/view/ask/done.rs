//! `#80 is finished: done?` (spec §8.4, §10.1): the files the card's work
//! edited and the branch it's on, in the box, then what each answer does, by every bot and card.
//! It never holds what the bot said: that stands once, as a message, on the
//! card's page and in Waiting above the ask.

use super::Card;
use forge::asks::{Act, branch_words, changed_words, edited_words, stays_words, what};
use forge::text::clean;
use forge_proto::{ApprovalInfo, DoneAsk, GrantScope};

/// The most files it names; a line says how many more there are.
const FILES: usize = 5;

pub(super) fn done(card: &mut Card<'_>, a: &ApprovalInfo, d: &DoneAsk) {
    let t = card.t;
    card.title(&what(a));
    let changed = changed_words(d);
    let from_outside = d.tainted.then(|| {
        let bot = clean(&a.requested_by);
        format!("{bot} had read content from outside")
    });
    for warn in changed.into_iter().chain(from_outside) {
        card.text(&[(&format!("! {warn}"), t.bad)]);
    }
    card.gap();
    let files = d.edited.iter().take(FILES).map(edited_words);
    let files: Vec<String> = files.collect();
    if files.is_empty() {
        card.said("edited", "no files");
    } else {
        card.said("edited", &files.join("\n"));
    }
    let more = d.edited.len().saturating_sub(FILES);
    if more > 0 {
        let s = if more == 1 { "" } else { "s" };
        let id = a.id;
        let shows = format!("⋯ {more} more file{s}: `forge approval show {id}` shows them");
        card.text(&[(&shows, t.accent)]);
    }
    // You merge it before you say yes: files are cut first.
    card.stay();
    if let Some(branch) = &d.branch {
        card.said("branch", &branch_words(branch));
    }
    card.gap();
    card.answers = Some(card.rows.len());
    for answer in &std::mem::take(&mut card.takes) {
        card.answer(answer, t.muted, &[(&answer.label, t.text)]);
        if answer.act == Act::Answer(GrantScope::Once) {
            for stays in &d.stays {
                card.beside(&[(&stays_words(stays), t.muted)]);
            }
        }
    }
}
