//! `forge approval show` of `#80 is finished: done?` (spec §8.4, §10.1): all
//! that you'd read before you say so, a line each. The words are
//! [`forge::asks`]' and [`forge::arrivals`]'.

use super::{OUTSIDE, SET_IN, set_in};
use forge::arrivals::{Beside, COMMIT_OR_STASH, beside, in_the_way, missed_at, no_place, reason};
use forge::asks::{ahead_words, both_words, changed_words, edited_words, since_words, stays_words};
use forge::text::one_line;
use forge::when::clock;
use forge_proto::{DidntComeIn, DoneAsk, DoneBranch};

/// What the ask says of the card: what its bot said last, every file its
/// work changed, what's to know before that comes in, the cards a yes frees
/// that don't start, and how to say it isn't done.
pub(super) fn finished(d: &DoneAsk) -> Vec<String> {
    let mut out = vec![format!("  card:    #{} {}", d.card, one_line(&d.title))];
    out.extend(d.missed.as_ref().map_or_else(Vec::new, missed));
    out.extend(changed_words(d).map(|changed| format!("  changed: {changed}")));
    out.extend(since_words(d, clock).map(|since| format!("  since:   {since}")));
    if let Some(said) = &d.said {
        out.push(format!("  says:    {}", set_in(&said.text)));
    }
    out.extend(d.tainted.then(|| OUTSIDE.into()));
    match &d.branch {
        Some(branch) => out.extend(on_branch(branch)),
        None => out.push(files(
            "edited:",
            d.edited.iter().map(edited_words).collect(),
        )),
    }
    let stays = d.stays.iter().map(stays_words);
    out.extend(stays.map(|stays| format!("  frees:   {stays}")));
    out.extend(d.works_on.as_deref().map(|bot| {
        format!(
            "  not done: forge card not-done {} \"what's missing\", and {} works on",
            d.card,
            one_line(bot)
        )
    }));
    out
}

/// Why it didn't come in, whole: twice in a row the ask itself says that it
/// didn't.
fn missed(missed: &DidntComeIn) -> Vec<String> {
    let says = missed_at(missed, &clock(missed.at_ms));
    let mut out: Vec<String> = says.map(|says| format!("  ! {says}")).into_iter().collect();
    match reason(missed) {
        Some((why, to_do)) => {
            out.push(format!("  ! {why}"));
            out.extend(to_do.map(|to_do| format!("    {to_do}")));
        }
        None if missed.again => {
            let why = forge::arrivals::didnt_come_in(missed).join(" · ");
            out.push(format!("  ! {why}"));
        }
        None => {}
    }
    // The edge keeps it from passing for a line of Forge's.
    let (Beside::Files(rows) | Beside::Printed(rows)) =
        beside(missed).unwrap_or_else(|| Beside::Files(Vec::new()));
    out.extend(rows.into_iter().map(|row| format!("    │ {row}")));
    out
}

/// The files on the card's branch, and what's to know before it comes in.
fn on_branch(branch: &DoneBranch) -> Vec<String> {
    let mut out = Vec::new();
    if !branch.new.is_empty() {
        out.push(files("new:", branch.new.iter().map(edited_words).collect()));
    }
    out.push(match &branch.files {
        None => "  changed: what changed can't be read".into(),
        Some(all) => {
            let both = both_words(branch);
            let words = all.iter().map(|changed| {
                let words = edited_words(&changed.file);
                if changed.both {
                    format!("{words} · {both}")
                } else {
                    words
                }
            });
            files("changed:", words.collect())
        }
    });
    out.push(format!("  branch:  {}", one_line(&branch.name)));
    out.extend(ahead_words(branch).map(|ahead| format!("           {ahead}")));
    if let Some(way) = &branch.comes_in {
        out.extend(no_place(way, &branch.onto).map(|nowhere| format!("  ! {nowhere}")));
        if let Some(yours) = in_the_way(&way.in_the_way) {
            out.push(format!("  ! {yours}"));
            out.push(format!("    {}", COMMIT_OR_STASH.replace("`y`", "a yes")));
        }
    }
    out
}

/// Files under Forge's `name` for them, each on a line.
fn files(name: &str, mut files: Vec<String>) -> String {
    if files.is_empty() {
        files.push("no files".into());
    }
    let next = format!("\n{}", " ".repeat(SET_IN));
    format!("  {name:<8} {}", files.join(&next))
}
