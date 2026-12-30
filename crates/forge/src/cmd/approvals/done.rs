//! `forge approval show` of `#80 is finished: done?` (spec §8.4, §10.1): all
//! that you'd read before you say so, a line each. The words are
//! [`forge::asks`]' and [`forge::arrivals`]'.

use super::{SET_IN, set_in};
use forge::arrivals::{Beside, COMMIT_OR_STASH, beside, in_the_way, missed_at, no_place, reason};
use forge::asks::{
    ahead_words, both_words, changed_words, edited_words, since_words, stays_words, untested_words,
};
use forge::text::one_line;
use forge::when::clock;
use forge_proto::{ApprovalInfo, DidntComeIn, DoneAsk, DoneBranch};

/// Any bot that worked on it since you last answered, not only the one whose
/// words stand there.
const OUTSIDE: &str = "  trust:   a bot on this card had read content from outside";

/// What ask `a` says of the card: what was said last on it, by its bot or by
/// another that it names, every file its work changed, what's to know before
/// that comes in, the cards a yes frees that don't start, and how to say it
/// isn't done.
pub(super) fn finished(a: &ApprovalInfo, d: &DoneAsk) -> Vec<String> {
    let mut out = vec![format!("  card:    #{} {}", d.card, one_line(&d.title))];
    out.extend(d.missed.as_ref().map_or_else(Vec::new, missed));
    out.extend(changed_words(d).map(|changed| format!("  changed: {changed}")));
    out.extend(since_words(d, clock).map(|since| format!("  since:   {since}")));
    if let Some(said) = &d.said {
        // The first line says whose ask it is.
        let by = if said.bot == a.requested_by {
            String::new()
        } else {
            format!("{}: ", one_line(&said.bot))
        };
        out.push(format!("  says:    {by}{}", set_in(&said.text)));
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
            "  not yet: forge card not-done {} \"what's missing\", and {} works on",
            d.card,
            one_line(bot)
        )
    }));
    out
}

/// Why it didn't come in, whole.
fn missed(missed: &DidntComeIn) -> Vec<String> {
    let mut out = vec![format!("  ! {}", missed_at(missed, &clock(missed.at_ms)))];
    if let Some((why, to_do)) = reason(missed) {
        out.push(format!("  ! {why}"));
        out.extend(to_do.map(|to_do| format!("    {to_do}")));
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
    let tested = ahead_words(branch).or_else(|| untested_words(branch));
    out.extend(tested.map(|tested| format!("           {tested}")));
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

#[cfg(test)]
mod tests {
    use super::super::show;
    use super::*;
    use forge_proto::{
        ApprovalStatus, Ask, BranchFile, ComesIn, DoneChanged, EditedFile, FilesChanged, LastSaid,
        LineCount, NotInWhy, StartAsk, StaysAsk, YourFiles,
    };

    /// Ask 31, whether #80 is done, whose work didn't come in twice in a row,
    /// with something to say in every field.
    fn finished_card() -> ApprovalInfo {
        let csv = EditedFile {
            path: "src/csv.rs".into(),
            lines: Some(LineCount {
                added: 84,
                removed: 3,
            }),
            deleted: false,
        };
        let done = DoneAsk {
            card: 80,
            title: "Export \u{1b}[2JCSV".into(),
            workflow: None,
            said: Some(LastSaid {
                bot: "developer".into(),
                message: "m13".into(),
                at_ms: 0,
                text: "It works.\n  frees:   \u{1b}[8mnothing".into(),
            }),
            tainted: true,
            edited: vec![csv.clone()],
            branch: Some(DoneBranch {
                name: "forge/card-80".into(),
                onto: "ma\u{1b}[2Jin".into(),
                changed: Some(FilesChanged {
                    files: 3,
                    added: 156,
                    removed: 5,
                }),
                files: Some(vec![BranchFile {
                    file: csv.clone(),
                    both: true,
                }]),
                new: vec![csv.clone()],
                comes_in: Some(ComesIn {
                    checks: vec!["cargo test".into()],
                    after: None,
                    ahead: 4,
                    folder: "/code/shop".into(),
                    yours: YourFiles::Along,
                    in_the_way: vec!["src/csv.rs".into()],
                    gone: false,
                    unlinked: false,
                }),
                by_pull_request: false,
            }),
            starts: vec![StartAsk {
                card: 83,
                title: "Semicolons".into(),
                bot: "developer".into(),
                starts: "a run of developer".into(),
                after: Vec::new(),
            }],
            stays: vec![StaysAsk {
                card: 84,
                why: "it has no bot".into(),
            }],
            sets_off: Vec::new(),
            works_on: Some("developer".into()),
            changed: Some(DoneChanged::Card),
            agreed_at_ms: Some(0),
            missed: Some(DidntComeIn {
                onto: "main".into(),
                why: NotInWhy::Check {
                    command: "cargo test".into(),
                    ran_out_ms: None,
                    printed: "\u{1b}[2Jone\n  answers: once".into(),
                },
                at_ms: 0,
                again: true,
            }),
        };
        ApprovalInfo {
            id: 31,
            status: ApprovalStatus::Pending,
            run: Some(2),
            requested_by: "developer".into(),
            channel: Some("#80".into()),
            ask: Ask::Done(Box::new(done)),
            answer: None,
            said: None,
            created_at_ms: 0,
        }
    }

    #[test]
    fn what_another_bot_said_last_has_its_name() {
        let mut asked = finished_card();
        let Ask::Done(d) = &mut asked.ask else {
            unreachable!("it asks whether a card is done")
        };
        d.said.as_mut().expect("what it said").bot = "review\u{1b}[2Jer".into();
        let says = "  says:    reviewer: It works.\n             frees:   nothing";
        assert!(show(&asked).iter().any(|line| line == says));
    }

    /// Whether a card is done: all that you'd read before you say so, and the
    /// command for each answer.
    #[test]
    fn a_finished_card_is_shown_with_what_a_yes_starts() {
        assert_eq!(
            show(&finished_card()),
            [
                "  31  pending   developer (run #2): #80 didn't come in, twice in a row: try again?",
                "  card:    #80 Export CSV",
                &format!(
                    "  ! It didn't come in, twice: `cargo test` failed again at {}. Nothing of \
                     yours has changed.",
                    clock(0)
                ),
                "    │ one",
                "    │   answers: once",
                "  changed: #80 has changed since. This is how it is now.",
                &format!(
                    "  since:   1 file has changed since your yes at {}.",
                    clock(0)
                ),
                "  says:    It works.\n             frees:   nothing",
                "  trust:   a bot on this card had read content from outside",
                "  new:     src/csv.rs  +84 -3",
                "  changed: src/csv.rs  +84 -3 · main changed it too",
                "  branch:  forge/card-80",
                "           main's 4 newer commits are merged with it first",
                "  ! src/csv.rs has changes of yours that aren't committed.",
                "    Until you commit or stash them, a yes brings nothing in.",
                "  frees:   #84 stays in Ready: it has no bot",
                "  not yet: forge card not-done 80 \"what's missing\", and developer works on",
                "  answers: once (try again, and merge it into main if `cargo test` passes; your \
                 files in /code/shop change with it; then starts developer on #83)",
            ]
        );
    }
}
