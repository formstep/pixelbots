//! A finished card's work on its way into your branch, in words (spec
//! §10.1): what Forge does with it, why it didn't come in, and what's to
//! know of your own files before it does.
//!
//! None of it holds what a program printed or a list of files: whoever shows
//! those ([`beside`]) sets them apart, so they never pass for Forge's words.

use crate::asks::code;
use crate::text::{all_of, clean, one_line, tilde_home};
use forge_proto::{CardComing, ComesIn, ComingNow, DidntComeIn, NotInWhy, Trouble, YourFiles};

/// What to do about a file of yours in the way.
pub const COMMIT_OR_STASH: &str = "Until you commit or stash them, a yes brings nothing in.";

/// What Pixelbots does with a card's work now: its state, and the rest, with
/// each bot as it's `shown_as` there.
///
/// ``● comes in…`` and `` · `cargo test` runs on it and main together``.
pub fn coming(coming: &CardComing, shown_as: impl Fn(&str) -> String) -> (&'static str, String) {
    let onto = one_line(&coming.onto);
    let doing = match &coming.now {
        ComingNow::After(card) => return ("● comes in", format!(" after #{card}")),
        ComingNow::Once { bots, asks } => {
            let names: Vec<String> = bots.iter().map(|bot| one_line(&shown_as(bot))).collect();
            return ("● comes in", once(&names, *asks));
        }
        ComingNow::Merging { again: false } => format!("merging it with {onto}"),
        ComingNow::Merging { again: true } => format!("{onto} moved on, merging it again"),
        ComingNow::Checking(command) => {
            format!("{} runs on it and {onto} together", code(command))
        }
    };
    ("● comes in…", format!(" · {doing}"))
}

/// What it waits for in the card's copy.
fn once(names: &[String], asks: bool) -> String {
    let bots = all_of(names);
    match (asks, names.len()) {
        (true, _) => format!(" once you've answered {bots}"),
        (false, 0 | 1) => format!(" once {bots} is through · it works in the card's copy"),
        (false, _) => format!(" once {bots} are through · they work in the card's copy"),
    }
}

/// That nothing of yours has changed while it comes in.
pub fn untouched(coming: &CardComing) -> String {
    let onto = one_line(&coming.onto);
    match coming.files {
        YourFiles::Along => {
            let folder = your_folder(&coming.folder);
            format!("{onto} and your files in {folder} are as they were")
        }
        YourFiles::OnBranch(_) | YourFiles::OnNone | YourFiles::Behind(_) => {
            format!("{onto} is as it was")
        }
    }
}

/// `conflicts with main`, `` `cargo test` failed again ``.
fn why(missed: &DidntComeIn) -> String {
    let onto = one_line(&missed.onto);
    let why = match &missed.why {
        NotInWhy::Conflicts { .. } => format!("conflicts with {onto}"),
        NotInWhy::Check {
            command,
            ran_out_ms: Some(ms),
            ..
        } => format!("{} took longer than {}", code(command), lasting(*ms)),
        NotInWhy::Check { command, .. } => format!("{} failed", code(command)),
        NotInWhy::InTheWay { files } if files.len() == 1 => {
            "a file you changed is in the way".into()
        }
        NotInWhy::InTheWay { .. } => "files you changed are in the way".into(),
        NotInWhy::Gone => format!("the branch {onto} is gone"),
        NotInWhy::Unlinked => "its folder isn't linked any more".into(),
        NotInWhy::Other(trouble) => one_line(&trouble.said),
    };
    if missed.again {
        format!("{why} again")
    } else {
        why
    }
}

/// That it didn't come in at `clock`, where you're asked again. Twice in a
/// row it says why too, else that's [`reason`]'s.
pub fn missed_at(missed: &DidntComeIn, clock: &str) -> String {
    let nothing = if left_as_it_was(missed) {
        " Nothing of yours has changed."
    } else {
        ""
    };
    if missed.again {
        let why = why(missed);
        format!("It didn't come in, twice: {why} at {clock}.{nothing}")
    } else {
        format!("It didn't come in at {clock}.{nothing}")
    }
}

fn left_as_it_was(missed: &DidntComeIn) -> bool {
    !matches!(&missed.why, NotInWhy::Other(Trouble { moved: true, .. }))
}

/// Why it didn't, where you're asked again and nothing else on the card says
/// so, and what helps. What's in the way now is [`in_the_way`]'s to say, and
/// that there's no place for it [`no_place`]'s.
pub fn reason(missed: &DidntComeIn) -> Option<(String, Option<String>)> {
    if missed.again {
        return None;
    }
    match &missed.why {
        NotInWhy::Other(trouble) => {
            let said = one_line(&trouble.said);
            let said = format!("{}.", said.trim_end_matches('.'));
            Some((said, trouble.to_do.as_deref().map(one_line)))
        }
        NotInWhy::Conflicts { .. } => Some((format!("It {}.", why(missed)), None)),
        NotInWhy::Check { .. } => Some((format!("{}.", why(missed)), None)),
        NotInWhy::InTheWay { .. } | NotInWhy::Gone | NotInWhy::Unlinked => None,
    }
}

/// The most files in the way that are named.
const IN_THE_WAY: usize = 3;

/// `src/csv.rs has changes of yours that aren't committed.`; nothing if no
/// file is in the way.
pub fn in_the_way(files: &[String]) -> Option<String> {
    let mut names: Vec<String> = files.iter().take(IN_THE_WAY).map(|f| one_line(f)).collect();
    let more = files.len().saturating_sub(IN_THE_WAY);
    if more > 0 {
        names.push(format!("{more} more of these files"));
    }
    let have = match names.len() {
        0 => return None,
        1 => "has",
        _ => "have",
    };
    let names = all_of(&names);
    Some(format!(
        "{names} {have} changes of yours that aren't committed."
    ))
}

/// Why there's nowhere to bring work whose branch goes back to `onto`, if
/// there isn't.
pub fn no_place(way: &ComesIn, onto: &str) -> Option<String> {
    let what = if way.unlinked {
        format!(
            "The folder {} isn't linked any more",
            your_folder(&way.folder)
        )
    } else if way.gone {
        format!("The branch {} is gone", one_line(onto))
    } else {
        return None;
    };
    Some(format!("{what}, so there's nowhere to bring it."))
}

/// What stands under Pixelbots’ words about a card's work, and isn't Pixelbots’.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Beside {
    /// The files in conflict.
    Files(Vec<String>),
    /// The end of what a program printed, a row each.
    Printed(Vec<String>),
}

/// What there is to show, cleaned, under why it didn't come in, where you're
/// asked again. The ask itself names the files in the way, as they are now
/// ([`in_the_way`]).
pub fn beside(missed: &DidntComeIn) -> Option<Beside> {
    match &missed.why {
        NotInWhy::Conflicts { files } => {
            let files: Vec<String> = files.iter().map(|file| one_line(file)).collect();
            (!files.is_empty()).then_some(Beside::Files(files))
        }
        NotInWhy::Check { printed: said, .. } => printed(said),
        NotInWhy::Other(trouble) => trouble.printed.as_deref().and_then(printed),
        NotInWhy::InTheWay { .. } | NotInWhy::Gone | NotInWhy::Unlinked => None,
    }
}

fn printed(text: &str) -> Option<Beside> {
    let text = clean(text);
    let rows: Vec<String> = text.trim_end().lines().map(String::from).collect();
    let says = rows.iter().any(|row| !row.trim().is_empty());
    says.then_some(Beside::Printed(rows))
}

/// `` `cargo test` and `cargo clippy` ``.
pub(crate) fn named(commands: &[String]) -> String {
    let commands: Vec<String> = commands.iter().map(|command| code(command)).collect();
    all_of(&commands)
}

/// A folder of yours, as you'd write it.
pub(crate) fn your_folder(folder: &str) -> String {
    one_line(&tilde_home(folder))
}

/// A limit in the biggest unit that says it whole: `30 minutes`.
fn lasting(ms: u64) -> String {
    let (n, unit) = match ms / 1000 {
        s if s >= 3600 && s % 3600 == 0 => (s / 3600, "hour"),
        s if s >= 60 && s % 60 == 0 => (s / 60, "minute"),
        s => (s, "second"),
    };
    let s = if n == 1 { "" } else { "s" };
    format!("{n} {unit}{s}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(now: ComingNow, files: YourFiles) -> CardComing {
        CardComing {
            onto: "main".into(),
            folder: "/code/shop".into(),
            files,
            now,
        }
    }

    #[test]
    fn what_comes_in_says_what_forge_does_with_it() {
        let once = |bots: &[&str], asks| ComingNow::Once {
            bots: bots.iter().map(ToString::to_string).collect(),
            asks,
        };
        for (now, says) in [
            (ComingNow::After(80), "● comes in after #80"),
            (
                ComingNow::Merging { again: false },
                "● comes in… · merging it with main",
            ),
            (
                ComingNow::Merging { again: true },
                "● comes in… · main moved on, merging it again",
            ),
            (
                ComingNow::Checking("cargo\u{1b}[2J test".into()),
                "● comes in… · `cargo test` runs on it and main together",
            ),
            (
                once(&["qa"], false),
                "● comes in once qa is through · it works in the card's copy",
            ),
            (
                once(&["qa", "reviewer"], false),
                "● comes in once qa and reviewer are through · they work in the card's copy",
            ),
            (once(&["qa"], true), "● comes in once you've answered qa"),
        ] {
            let (state, rest) = coming(&at(now, YourFiles::Along), one_line);
            assert_eq!(format!("{state}{rest}"), says);
        }
        let here = |files| untouched(&at(ComingNow::After(80), files));
        assert_eq!(
            here(YourFiles::Along),
            "main and your files in /code/shop are as they were"
        );
        assert_eq!(here(YourFiles::OnBranch("fix".into())), "main is as it was");
    }

    fn missed(why: NotInWhy, again: bool) -> DidntComeIn {
        DidntComeIn {
            onto: "main".into(),
            why,
            at_ms: 0,
            again,
            to_do: None,
        }
    }

    /// Where you're asked again the ask names them itself.
    #[test]
    fn files_in_the_way_arent_named_with_why_it_didnt_come_in() {
        for (files, says) in [
            (vec!["a.rs"], "a file you changed is in the way"),
            (vec!["a.rs", "b.rs"], "files you changed are in the way"),
        ] {
            let files: Vec<String> = files.into_iter().map(String::from).collect();
            let not = missed(NotInWhy::InTheWay { files }, false);
            assert_eq!(why(&not), says);
            assert_eq!(beside(&not), None);
        }
    }

    fn failed(ran_out_ms: Option<u64>) -> NotInWhy {
        NotInWhy::Check {
            command: "cargo test".into(),
            ran_out_ms,
            printed: "one\n\n\u{1b}[31mtwo\u{1b}[0m\n\n".into(),
        }
    }

    #[test]
    fn what_isnt_in_says_why_and_leaves_a_programs_words_to_stand_apart() {
        let conflicts = || NotInWhy::Conflicts {
            files: vec!["src/orders.rs".into()],
        };
        for (because, again, says) in [
            (conflicts(), false, "conflicts with main"),
            (conflicts(), true, "conflicts with main again"),
            (failed(None), false, "`cargo test` failed"),
            (failed(None), true, "`cargo test` failed again"),
            (
                failed(Some(30 * 60 * 1000)),
                false,
                "`cargo test` took longer than 30 minutes",
            ),
            (
                failed(Some(1000)),
                false,
                "`cargo test` took longer than 1 second",
            ),
        ] {
            assert_eq!(why(&missed(because, again)), says);
        }
        let printed = Beside::Printed(vec!["one".into(), String::new(), "two".into()]);
        assert_eq!(beside(&missed(failed(None), false)), Some(printed));
        let files = Beside::Files(vec!["src/orders.rs".into()]);
        assert_eq!(beside(&missed(conflicts(), false)), Some(files));
    }

    /// Where you're asked again it says when and why, but not that your
    /// files are as they were if your branch has moved.
    #[test]
    fn asked_again_it_says_when_it_missed_and_what_helps() {
        let trouble = |moved| {
            NotInWhy::Other(Trouble {
                said: "Git refused to merge it".into(),
                to_do: Some("Try again.".into()),
                printed: Some("fatal: no".into()),
                moved,
            })
        };
        let at = |missed: &DidntComeIn| missed_at(missed, "14:12");
        let still = missed(trouble(false), false);
        assert_eq!(
            at(&still),
            "It didn't come in at 14:12. Nothing of yours has changed."
        );
        let says = "Git refused to merge it.".to_string();
        assert_eq!(reason(&still), Some((says, Some("Try again.".into()))));
        let moved = missed(trouble(true), false);
        assert_eq!(at(&moved), "It didn't come in at 14:12.");
        let twice = missed(failed(None), true);
        assert_eq!(
            at(&twice),
            "It didn't come in, twice: `cargo test` failed again at 14:12. Nothing of yours has \
             changed."
        );
        assert_eq!(reason(&twice), None);
    }

    #[test]
    fn your_files_in_the_way_are_named_up_to_three() {
        let files = |n: usize| -> Vec<String> { (1..=n).map(|n| format!("{n}.rs")).collect() };
        for (n, says) in [
            (1, "1.rs has changes of yours that aren't committed."),
            (
                2,
                "1.rs and 2.rs have changes of yours that aren't committed.",
            ),
            (
                5,
                "1.rs, 2.rs, 3.rs and 2 more of these files have changes of yours that aren't \
                 committed.",
            ),
        ] {
            assert_eq!(in_the_way(&files(n)).as_deref(), Some(says));
        }
        assert_eq!(in_the_way(&[]), None);
    }
}
