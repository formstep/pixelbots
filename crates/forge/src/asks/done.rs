//! `#80 is finished: done?` in words (spec §8.4, §10.1), the same in the TUI
//! and the CLI: what a yes starts, by every bot and card, and who works on
//! if it isn't done.

use super::cards::set_off_words;
use crate::text::{clean, one_line};
use crate::works::changed;
use forge_proto::{DoneAsk, DoneBranch, DoneChanged, EditedFile, StartAsk, StaysAsk};

/// `#80 is finished: done?`, or `#80 has gone through feature: done?`.
pub(super) fn finished(d: &DoneAsk) -> String {
    match &d.workflow {
        Some(workflow) => format!("#{} has gone through {}: done?", d.card, one_line(workflow)),
        None => format!("#{} is finished: done?", d.card),
    }
}

/// What a yes does: `done · starts developer on #83`, or `done` if nothing
/// starts.
pub(super) fn yes(d: &DoneAsk) -> String {
    let mut starts: Vec<String> = d.starts.iter().map(starts_words).collect();
    starts.extend(d.sets_off.iter().map(set_off_words));
    if starts.is_empty() {
        return "done".into();
    }
    format!("done · starts {}", starts.join("; "))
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

/// What a no does: this bot works on with your words.
pub(super) fn no(works_on: &str) -> String {
    let bot = one_line(works_on);
    format!("not done · say what's missing, and {bot} works on")
}

/// `#84 stays in Ready: it has no bot`: a card that a yes frees and that
/// doesn't start.
pub fn stays_words(s: &StaysAsk) -> String {
    format!("#{} stays in Ready: {}", s.card, one_line(&s.why))
}

/// Why you're asked again, if you are.
pub fn changed_words(d: &DoneAsk) -> Option<String> {
    let what = match d.changed? {
        DoneChanged::Card => format!("#{}", d.card),
        DoneChanged::Starts => "What it starts".into(),
    };
    Some(format!("{what} has changed since. This is how it is now."))
}

/// A file the work edited: `crates/export/src/csv.rs  +84 -3`, or only its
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

/// The branch the work is on and how much it changed, then in a line of its
/// own that you merge it, and when: what a yes starts begins without it.
pub fn branch_words(branch: &DoneBranch) -> String {
    let changed = branch.changed.map(changed);
    let facts: Vec<String> = std::iter::once(one_line(&branch.name))
        .chain(changed)
        .collect();
    format!(
        "{}\nmerge it into {} yourself before you say yes",
        facts.join(" · "),
        one_line(&branch.onto)
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use forge_proto::{LineCount, SetsOff};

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
        }
    }

    #[test]
    fn a_yes_names_every_bot_and_card_it_starts() {
        let mut ask = asked();
        assert_eq!(
            (finished(&ask), yes(&ask)),
            ("#80 is finished: done?".into(), "done".into())
        );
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
        assert_eq!(
            yes(&ask),
            "done · starts developer on #83; workflow feature for qa on #84; \
             writer by the routine `draft`"
        );
    }

    #[test]
    fn a_file_says_its_lines_and_whether_its_gone() {
        let file = |lines, deleted| EditedFile {
            path: "a\u{1b}[2J.rs".into(),
            lines,
            deleted,
        };
        let count = |added, removed| Some(LineCount { added, removed });
        for (file, says) in [
            (file(count(84, 3), false), "a.rs  +84 -3"),
            (file(count(0, 31), true), "a.rs  +0 -31 · deleted"),
            (file(None, true), "a.rs  deleted"),
            (file(None, false), "a.rs"),
        ] {
            assert_eq!(edited_words(&file), says);
        }
    }

    #[test]
    fn asked_again_it_says_what_changed() {
        let mut ask = asked();
        assert_eq!(changed_words(&ask), None);
        ask.changed = Some(DoneChanged::Card);
        let says = changed_words(&ask).expect("changed");
        assert_eq!(says, "#80 has changed since. This is how it is now.");
        ask.changed = Some(DoneChanged::Starts);
        let says = changed_words(&ask).expect("changed");
        assert_eq!(
            says,
            "What it starts has changed since. This is how it is now."
        );
    }
}
