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
pub fn finished(d: &DoneAsk) -> String {
    if is_another_try(d) {
        return format!("#{} didn't come in, twice in a row: try again?", d.card);
    }
    match &d.workflow {
        Some(workflow) => format!("#{} has gone through {}: done?", d.card, one_line(workflow)),
        None => format!("#{} is finished: done?", d.card),
    }
}

/// The same where which card it is stands over it: `Is it done?`, or `Try
/// again?`.
pub fn question(d: &DoneAsk) -> &'static str {
    if is_another_try(d) {
        "Try again?"
    } else {
        "Is it done?"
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
    let again = is_another_try(d);
    let (does, mut also) = match d.branch.as_ref().filter(|branch| brings_something(branch)) {
        None if again => ("try again".into(), Vec::new()),
        None => ("yes".into(), Vec::new()),
        Some(branch) if branch.by_pull_request => {
            let onto = one_line(&branch.onto);
            let does = format!("yes, but nothing is merged into {onto}: that takes a pull request");
            let stays = one_line(&branch.name);
            let stays = format!("Forge doesn't open one yet: {stays} stays for you");
            (does, vec![stays])
        }
        Some(branch) => {
            let yes = if again { "try again, and" } else { "yes," };
            let does = format!("{yes} merge it into {}", one_line(&branch.onto));
            match &branch.comes_in {
                Some(way) if !way.has_place() => return None,
                Some(way) => (does + &terms(way), vec![yours(way)]),
                None => (does, Vec::new()),
            }
        }
    };
    also.extend(starts(d).map(|starts| format!("then starts {starts}")));
    Some((does, also))
}

/// Whether a card's branch has changes to bring in, as far as it's known.
fn brings_something(branch: &DoneBranch) -> bool {
    let read = branch.files.as_ref().map(Vec::is_empty);
    let counted = branch.changed.map(|changed| changed.files == 0);
    !read.or(counted).unwrap_or(false)
}

/// After which card, and on what condition, a yes brings it in. That it's on
/// none is [`untested_words`]'s to say.
fn terms(way: &ComesIn) -> String {
    let after = way.after.map(|card| format!(" after #{card}"));
    let checks = match way.checks.as_slice() {
        [] => String::new(),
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

/// What a no takes: your words, with which this card's bot works on. `None`
/// if there's none to.
pub(super) fn no(d: &DoneAsk) -> Option<&'static str> {
    d.works_on.as_ref()?;
    Some(if is_another_try(d) {
        "not yet, say what to do"
    } else {
        "not yet, say what's missing"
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

/// `2 files have changed since your yes at 14:40.`, if its branch has other
/// work since then.
pub fn since_words(d: &DoneAsk, clock: impl Fn(i64) -> String) -> Option<String> {
    let at = clock(d.agreed_at_ms.filter(|_| has_new(d))?);
    let new = d.branch.as_ref().map_or(0, |branch| branch.new.len());
    let have = if new == 1 { "has" } else { "have" };
    let new = count(new, "file");
    Some(format!("{new} {have} changed since your yes at {at}."))
}

/// Whether the ask knows which files are other than when you said yes.
fn has_new(d: &DoneAsk) -> bool {
    let new = d
        .branch
        .as_ref()
        .is_some_and(|branch| !branch.new.is_empty());
    new && d.agreed_at_ms.is_some()
}

/// How a yes merges the work of `branch`, if it does and there's somewhere to.
fn merged(branch: &DoneBranch) -> Option<&ComesIn> {
    let way = branch.comes_in.as_ref()?;
    (way.has_place() && brings_something(branch)).then_some(way)
}

/// `main's 4 newer commits`, or `main's newer commit`; nothing if it has
/// none.
fn newer(branch: &DoneBranch, ahead: u32) -> Option<String> {
    let onto = one_line(&branch.onto);
    match ahead {
        0 => None,
        1 => Some(format!("{onto}'s newer commit")),
        _ => Some(format!("{onto}'s {ahead} newer commits")),
    }
}

/// `main's 4 newer commits are merged with it first`: what its checks run
/// on. Nothing if there are none of either.
pub fn ahead_words(branch: &DoneBranch) -> Option<String> {
    let way = merged(branch).filter(|way| !way.checks.is_empty())?;
    let newer = newer(branch, way.ahead)?;
    let are = if way.ahead == 1 { "is" } else { "are" };
    Some(format!("{newer} {are} merged with it first"))
}

/// `not tested`, or `not tested with main's 4 newer commits`, where a yes
/// merges it and no check has to pass first.
pub fn untested_words(branch: &DoneBranch) -> Option<String> {
    let way = merged(branch).filter(|way| way.checks.is_empty())?;
    let with = newer(branch, way.ahead).map(|newer| format!(" with {newer}"));
    Some(format!("not tested{}", with.unwrap_or_default()))
}

/// How many files its work changed, and how many of those the branch it goes
/// back to changed as well: `12 files changed, 1 of them in main too`.
pub fn files_words(d: &DoneAsk) -> String {
    let Some(branch) = &d.branch else {
        return format!("{} edited", count(d.edited.len(), "file"));
    };
    let Some(files) = &branch.files else {
        return "what changed can't be read".into();
    };
    let all = count(files.len(), "file");
    let both = files.iter().filter(|file| file.both).count();
    let of_them = match (both, files.len()) {
        (0, _) => return format!("{all} changed"),
        (1, 1) => String::new(),
        _ => format!("{both} of them "),
    };
    format!("{all} changed, {of_them}in {} too", one_line(&branch.onto))
}

/// `no files`, `1 file`, `12 files`.
fn count(n: usize, what: &str) -> String {
    match n {
        0 => format!("no {what}s"),
        1 => format!("1 {what}"),
        _ => format!("{n} {what}s"),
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
        assert_eq!(question(&ask), "Is it done?");
        assert_eq!(yes(&ask), Some(("yes".into(), vec![])));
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
        let starts = "then starts developer on #83; workflow feature for qa on #84; \
                      writer by the routine `draft`";
        assert_eq!(yes(&ask), Some(("yes".into(), vec![starts.into()])));
        ask.branch = Some(branch(Some(way(&[]))));
        let (_, also) = yes(&ask).expect("a yes");
        assert_eq!(also.last().map(String::as_str), Some(starts));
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
            (way(&[]), ""),
            (after(&["a"]), " after #79, if `a` passes"),
            (after(&[]), " after #79"),
        ] {
            let does = does(way);
            let says = format!("yes, merge it into main{says}");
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
        assert_eq!(yes(&ask), Some(("yes".into(), vec![])), "no files");
        ask.branch = Some(DoneBranch {
            by_pull_request: true,
            ..branch(None)
        });
        let says = "yes, but nothing is merged into main: that takes a pull request";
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
            to_do: None,
        });
        assert_eq!(
            finished(&ask),
            "#80 didn't come in, twice in a row: try again?"
        );
        assert_eq!(question(&ask), "Try again?");
        let (does, _) = yes(&ask).expect("a yes");
        assert_eq!(does, "try again, and merge it into main");
        assert_eq!(no(&ask), Some("not yet, say what to do"));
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
    fn it_says_what_its_checked_with_or_that_it_isnt_tested() {
        let on = |ahead, checks: &[&str]| {
            branch(Some(ComesIn {
                ahead,
                ..way(checks)
            }))
        };
        for (ahead, first, untested) in [
            (0, None, "not tested"),
            (
                1,
                Some("main's newer commit is merged with it first"),
                "not tested with main's newer commit",
            ),
            (
                4,
                Some("main's 4 newer commits are merged with it first"),
                "not tested with main's 4 newer commits",
            ),
        ] {
            let checked = on(ahead, &["cargo test"]);
            assert_eq!(ahead_words(&checked).as_deref(), first);
            assert_eq!(untested_words(&checked), None);
            let unchecked = on(ahead, &[]);
            assert_eq!(ahead_words(&unchecked), None);
            assert_eq!(untested_words(&unchecked).as_deref(), Some(untested));
        }
        // Where nothing is merged there's nothing to test.
        let gone = ComesIn {
            gone: true,
            ..way(&[])
        };
        let nothing = DoneBranch {
            files: Some(Vec::new()),
            ..branch(Some(way(&[])))
        };
        for branch in [branch(Some(gone)), nothing, branch(None)] {
            assert_eq!(untested_words(&branch), None);
        }
    }

    #[test]
    fn its_files_are_counted_with_those_changed_on_both_sides() {
        let mut ask = asked();
        assert_eq!(files_words(&ask), "no files edited");
        ask.edited = vec![file("a.rs"), file("b.rs")];
        assert_eq!(files_words(&ask), "2 files edited");
        let of = |both: &[bool]| {
            let files = both.iter().map(|both| BranchFile {
                file: file("a.rs"),
                both: *both,
            });
            DoneBranch {
                files: Some(files.collect()),
                ..branch(None)
            }
        };
        for (both, says) in [
            (&[][..], "no files changed"),
            (&[false], "1 file changed"),
            (&[true], "1 file changed, in main too"),
            (&[false, false], "2 files changed"),
            (&[true, false], "2 files changed, 1 of them in main too"),
        ] {
            ask.branch = Some(of(both));
            assert_eq!(files_words(&ask), says);
        }
        ask.branch = Some(DoneBranch {
            files: None,
            ..branch(None)
        });
        assert_eq!(files_words(&ask), "what changed can't be read");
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
        assert_eq!(says, "1 file has changed since your yes at 14:45.");
    }
}
