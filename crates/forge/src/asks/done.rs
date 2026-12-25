//! `#80 is finished: done?` in words (spec §8.4, §10.1), the same in the TUI
//! and the CLI: what a yes does, by the branch the work comes into, what
//! becomes of your files, and every bot and card it starts; and who works
//! on if it isn't done. Why its work didn't come in the last time is
//! [`crate::arrivals`]'s.

use super::cards::set_off_words;
use crate::arrivals::{named, your_folder};
use crate::text::{clean, one_line};
use forge_proto::{
    ComesIn, DoneAsk, DoneBranch, DoneChanged, EditedFile, StartAsk, StaysAsk, YourFiles,
};

/// `#80 is finished: done?`, `#80 has gone through feature: done?`, or
/// `#80 didn't come in, twice in a row: try again?`.
pub(super) fn finished(d: &DoneAsk) -> String {
    if is_another_try(d) {
        return format!("#{} didn't come in, twice in a row: try again?", d.card);
    }
    match &d.workflow {
        Some(workflow) => format!("#{} has gone through {}: done?", d.card, one_line(workflow)),
        None => format!("#{} is finished: done?", d.card),
    }
}

/// Whether its work didn't come in twice in a row.
fn is_another_try(d: &DoneAsk) -> bool {
    d.missed.as_ref().is_some_and(|missed| missed.again)
}

/// What a yes does: first where it brings the work, then in rows of their
/// own what becomes of your files and what it starts. `None` where there's
/// nowhere to bring it, so there's no yes.
pub(super) fn yes(d: &DoneAsk) -> Option<(String, Vec<String>)> {
    let starts = starts(d);
    let Some(branch) = d.branch.as_ref().filter(|branch| brings_something(branch)) else {
        let does = match starts {
            Some(starts) => format!("done · starts {starts}"),
            None => "done".into(),
        };
        return Some((does, Vec::new()));
    };
    let onto = one_line(&branch.onto);
    let (does, mut also) = if branch.by_pull_request {
        let does = format!("done · brings nothing into {onto}: that takes a pull request");
        let stays = one_line(&branch.name);
        let stays = format!("Forge doesn't open one yet: {stays} stays for you");
        (does, vec![stays])
    } else {
        let yes = if is_another_try(d) {
            "try again"
        } else {
            "done"
        };
        match &branch.comes_in {
            Some(way) if !way.has_place() => return None,
            Some(way) => {
                let does = format!("{yes} · brings it into {onto}{}", terms(way));
                (does, vec![yours(way)])
            }
            None => (format!("{yes} · brings it into {onto}"), Vec::new()),
        }
    };
    also.extend(starts.map(|starts| format!("then starts {starts}")));
    Some((does, also))
}

/// Whether a card's branch has changes to bring in, as far as it's known.
fn brings_something(branch: &DoneBranch) -> bool {
    let read = branch.files.as_ref().map(Vec::is_empty);
    let counted = branch.changed.map(|changed| changed.files == 0);
    !read.or(counted).unwrap_or(false)
}

/// After which card, and on what condition, a yes brings it in.
fn terms(way: &ComesIn) -> String {
    let after = way.after.map(|card| format!(" after #{card}"));
    let checks = match way.checks.as_slice() {
        [] => ", not tested".to_string(),
        checks => {
            let passes = if checks.len() == 1 { "passes" } else { "pass" };
            let comma = if after.is_some() { "," } else { "" };
            format!("{comma} if {} {passes}", named(checks))
        }
    };
    after.unwrap_or_default() + &checks
}

/// What becomes of the files in your checkout.
fn yours(way: &ComesIn) -> String {
    let folder = your_folder(&way.folder);
    match &way.yours {
        YourFiles::Along => format!("your files in {folder} change with it"),
        YourFiles::OnBranch(branch) => {
            format!(
                "{folder} is on {}: your files stay as they are",
                one_line(branch)
            )
        }
        YourFiles::OnNone => format!("{folder} is on no branch: your files stay as they are"),
        YourFiles::Behind(_) => format!("your files in {folder} stay as they are"),
    }
}

/// ``developer on #83; writer by the routine `draft` ``; nothing if a yes
/// starts nothing.
fn starts(d: &DoneAsk) -> Option<String> {
    let starts = d.starts.iter().map(starts_words);
    let starts: Vec<String> = starts.chain(d.sets_off.iter().map(set_off_words)).collect();
    (!starts.is_empty()).then(|| starts.join("; "))
}

/// `developer on #83`, or `workflow feature for developer on #83`.
fn starts_words(s: &StartAsk) -> String {
    let (bot, starts) = (one_line(&s.bot), one_line(&s.starts));
    if starts == format!("a run of {bot}") {
        format!("{bot} on #{}", s.card)
    } else {
        format!("{starts} for {bot} on #{}", s.card)
    }
}

/// What a no does: this card's bot works on with your words. `None` if
/// there's none to.
pub(super) fn no(d: &DoneAsk) -> Option<String> {
    let bot = one_line(d.works_on.as_deref()?);
    Some(if is_another_try(d) {
        format!("not yet · say what to do, and {bot} works on")
    } else {
        format!("not done · say what's missing, and {bot} works on")
    })
}

/// `#84 stays in Ready: it has no bot`: a card that a yes frees and that
/// doesn't start.
pub fn stays_words(s: &StaysAsk) -> String {
    format!("#{} stays in Ready: {}", s.card, one_line(&s.why))
}

/// Why you're asked again, if you are and [`since_words`] doesn't say it.
pub fn changed_words(d: &DoneAsk) -> Option<String> {
    let what = match d.changed? {
        DoneChanged::Card => format!("#{}", d.card),
        DoneChanged::Commit if has_new(d) => return None,
        DoneChanged::Commit => format!("The work on #{}", d.card),
        DoneChanged::Starts => "What it starts".into(),
    };
    Some(format!("{what} has changed since. This is how it is now."))
}

/// When you said yes, at `clock`, if there's other work since, which is shown
/// first.
pub fn since_words(d: &DoneAsk, clock: impl Fn(i64) -> String) -> Option<String> {
    let at = clock(d.agreed_at_ms.filter(|_| has_new(d))?);
    Some(format!(
        "You said yes at {at}. What's new since then stands first."
    ))
}

/// Whether the ask knows which files are other than when you said yes.
fn has_new(d: &DoneAsk) -> bool {
    let new = d
        .branch
        .as_ref()
        .is_some_and(|branch| !branch.new.is_empty());
    new && d.agreed_at_ms.is_some()
}

/// `main has moved on by 4 commits. They're merged with it first.`; nothing
/// if it hasn't.
pub fn ahead_words(branch: &DoneBranch) -> Option<String> {
    let ahead = branch.comes_in.as_ref()?.ahead;
    let onto = one_line(&branch.onto);
    match ahead {
        0 => None,
        1 => Some(format!(
            "{onto} has moved on by 1 commit, which is merged with it first."
        )),
        _ => Some(format!(
            "{onto} has moved on by {ahead} commits. They're merged with it first."
        )),
    }
}

/// `main changed it too`: said of a file that the branch the work goes back
/// to changed as well.
pub fn both_words(branch: &DoneBranch) -> String {
    format!("{} changed it too", one_line(&branch.onto))
}

/// A file the work changed: `crates/export/src/csv.rs  +84 -3`, or only its
/// path if its lines aren't known.
pub fn edited_words(file: &EditedFile) -> String {
    let path = clean(&one_line(&file.path));
    let lines = file.lines;
    let lines = lines.map(|lines| format!("+{} -{}", lines.added, lines.removed));
    let deleted = file.deleted.then(|| "deleted".to_string());
    let facts: Vec<String> = lines.into_iter().chain(deleted).collect();
    if facts.is_empty() {
        return path;
    }
    format!("{path}  {}", facts.join(" · "))
}

/// All the lines put in `files` and taken out, as far as they're known.
pub fn lines_words<'a>(files: impl IntoIterator<Item = &'a EditedFile>) -> String {
    let lines = files.into_iter().filter_map(|file| file.lines);
    let (added, removed) = lines.fold((0u64, 0u64), |(added, removed), lines| {
        (
            added + u64::from(lines.added),
            removed + u64::from(lines.removed),
        )
    });
    format!("+{added} -{removed}")
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use forge_proto::{BranchFile, DidntComeIn, LineCount, NotInWhy, SetsOff};

    fn start(card: u64, bot: &str, starts: &str) -> StartAsk {
        StartAsk {
            card,
            title: "Dates".into(),
            bot: bot.into(),
            starts: starts.into(),
            after: Vec::new(),
        }
    }

    fn asked() -> DoneAsk {
        DoneAsk {
            card: 80,
            title: "Export".into(),
            workflow: None,
            said: None,
            tainted: false,
            edited: Vec::new(),
            branch: None,
            starts: Vec::new(),
            stays: Vec::new(),
            sets_off: Vec::new(),
            works_on: Some("developer".into()),
            changed: None,
            agreed_at_ms: None,
            missed: None,
        }
    }

    fn file(path: &str) -> EditedFile {
        EditedFile {
            path: path.into(),
            lines: None,
            deleted: false,
        }
    }

    /// The branch of a card that changed `src/csv.rs`, which `comes_in`.
    fn branch(comes_in: Option<ComesIn>) -> DoneBranch {
        DoneBranch {
            name: "forge/card-80".into(),
            onto: "main".into(),
            changed: None,
            files: Some(vec![BranchFile {
                file: file("src/csv.rs"),
                both: false,
            }]),
            new: Vec::new(),
            comes_in,
            by_pull_request: false,
        }
    }

    fn way(checks: &[&str]) -> ComesIn {
        ComesIn {
            checks: checks.iter().map(ToString::to_string).collect(),
            after: None,
            ahead: 0,
            folder: "/code/shop".into(),
            yours: YourFiles::Along,
            in_the_way: Vec::new(),
            gone: false,
            unlinked: false,
        }
    }

    #[test]
    fn a_yes_names_every_bot_and_card_it_starts() {
        let mut ask = asked();
        assert_eq!(finished(&ask), "#80 is finished: done?");
        assert_eq!(yes(&ask), Some(("done".into(), vec![])));
        ask.starts = vec![
            start(83, "developer", "a run of developer"),
            start(84, "qa", "workflow feature"),
        ];
        ask.sets_off = vec![SetsOff {
            routine: "draft".into(),
            starts: "writer".into(),
        }];
        ask.workflow = Some("feature".into());
        assert_eq!(finished(&ask), "#80 has gone through feature: done?");
        let starts = "starts developer on #83; workflow feature for qa on #84; \
                      writer by the routine `draft`";
        assert_eq!(yes(&ask), Some((format!("done · {starts}"), vec![])));
        ask.branch = Some(branch(Some(way(&[]))));
        let (_, also) = yes(&ask).expect("a yes");
        assert_eq!(also.last(), Some(&format!("then {starts}")));
    }

    /// Each thing a yes does has a row: into which branch and on what terms,
    /// then what becomes of your files.
    #[test]
    fn a_yes_says_where_the_work_comes_in_and_on_what_terms() {
        let does = |way: ComesIn| {
            let branch = Some(branch(Some(way)));
            yes(&DoneAsk { branch, ..asked() })
        };
        let along = "your files in /code/shop change with it";
        let after = |checks: &[&str]| ComesIn {
            after: Some(79),
            ..way(checks)
        };
        for (way, says) in [
            (way(&["cargo test"]), " if `cargo test` passes"),
            (way(&["a", "b"]), " if `a` and `b` pass"),
            (way(&[]), ", not tested"),
            (after(&["a"]), " after #79, if `a` passes"),
            (after(&[]), " after #79, not tested"),
        ] {
            let does = does(way);
            let says = format!("done · brings it into main{says}");
            assert_eq!(does, Some((says, vec![along.into()])));
        }
        for (yours, says) in [
            (
                YourFiles::OnBranch("fix-login".into()),
                "/code/shop is on fix-login: your files stay as they are",
            ),
            (
                YourFiles::OnNone,
                "/code/shop is on no branch: your files stay as they are",
            ),
        ] {
            let way = ComesIn { yours, ..way(&[]) };
            assert_eq!(does(way).expect("a yes").1, [says]);
        }
        for (gone, unlinked) in [(true, false), (false, true)] {
            let way = ComesIn {
                gone,
                unlinked,
                ..way(&[])
            };
            assert_eq!(does(way), None, "there's nowhere to bring it");
        }
    }

    #[test]
    fn a_yes_that_merges_nothing_says_so() {
        let mut ask = asked();
        ask.branch = Some(DoneBranch {
            files: Some(Vec::new()),
            ..branch(Some(way(&["cargo test"])))
        });
        assert_eq!(yes(&ask), Some(("done".into(), vec![])), "no files");
        ask.branch = Some(DoneBranch {
            by_pull_request: true,
            ..branch(None)
        });
        let says = "done · brings nothing into main: that takes a pull request";
        let also = "Forge doesn't open one yet: forge/card-80 stays for you";
        assert_eq!(yes(&ask), Some((says.into(), vec![also.into()])));
    }

    #[test]
    fn twice_in_a_row_it_asks_whether_to_try_again() {
        let mut ask = asked();
        ask.branch = Some(branch(Some(way(&[]))));
        ask.missed = Some(DidntComeIn {
            onto: "main".into(),
            why: NotInWhy::Conflicts { files: vec![] },
            at_ms: 0,
            again: true,
        });
        assert_eq!(
            finished(&ask),
            "#80 didn't come in, twice in a row: try again?"
        );
        let (does, _) = yes(&ask).expect("a yes");
        assert_eq!(does, "try again · brings it into main, not tested");
        let no = no(&ask).expect("a no");
        assert_eq!(no, "not yet · say what to do, and developer works on");
    }

    #[test]
    fn a_file_says_its_lines_and_whether_its_gone() {
        let file = |lines, deleted| EditedFile {
            path: "a\u{1b}[2J.rs".into(),
            lines,
            deleted,
        };
        let count = |added, removed| Some(LineCount { added, removed });
        let files = [
            (file(count(84, 3), false), "a.rs  +84 -3"),
            (file(count(0, 31), true), "a.rs  +0 -31 · deleted"),
            (file(None, true), "a.rs  deleted"),
            (file(None, false), "a.rs"),
        ];
        for (file, says) in &files {
            assert_eq!(edited_words(file), *says);
        }
        let all = files.iter().map(|(file, _)| file);
        assert_eq!(lines_words(all), "+84 -34");
    }

    #[test]
    fn it_says_how_far_the_branch_moved_on() {
        let on = |ahead| ahead_words(&branch(Some(ComesIn { ahead, ..way(&[]) })));
        assert_eq!(on(0), None);
        assert_eq!(
            on(1).as_deref(),
            Some("main has moved on by 1 commit, which is merged with it first.")
        );
        assert_eq!(
            on(4).as_deref(),
            Some("main has moved on by 4 commits. They're merged with it first.")
        );
    }

    #[test]
    fn asked_again_it_says_what_changed() {
        let mut ask = asked();
        assert_eq!(changed_words(&ask), None);
        for (changed, what) in [
            (DoneChanged::Card, "#80"),
            (DoneChanged::Starts, "What it starts"),
            (DoneChanged::Commit, "The work on #80"),
        ] {
            ask.changed = Some(changed);
            let says = changed_words(&ask).expect("changed");
            let how = "has changed since. This is how it is now.";
            assert_eq!(says, format!("{what} {how}"));
        }
        // Where the files that are new are known, they say it.
        ask.agreed_at_ms = Some(5);
        ask.branch = Some(DoneBranch {
            new: vec![file("src/csv.rs")],
            ..branch(None)
        });
        assert_eq!(changed_words(&ask), None);
        let says = since_words(&ask, |ms| format!("14:4{ms}")).expect("since");
        assert_eq!(
            says,
            "You said yes at 14:45. What's new since then stands first."
        );
    }
}
