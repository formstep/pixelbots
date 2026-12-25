//! What Forge says of bots' setups (spec §6.3, ADR 23), in the TUI and on
//! the command line alike: `how` is the command that starts one there,
//! `/setup` or `forge setup`.

use crate::text::one_line;
use forge_proto::{SetupInfo, SetupList, SetupState};

/// After bots were added: the setups that wait for you, and how to start
/// the first; empty if none waits. Starts with a space, to follow a
/// sentence.
pub fn waiting(bots: &[String], how: &str) -> String {
    let names: Vec<String> = bots.iter().map(|b| one_line(b)).collect();
    match names.as_slice() {
        [] => String::new(),
        [one] => format!(
            " {one} has a setup that interviews you: `{how} {one}` starts it when you're ready."
        ),
        [first, ..] => format!(
            " {} have setups that interview you, one at a time: `{how} {first}` starts the \
             first when you're ready.",
            names.join(", ")
        ),
    }
}

/// One bot's setup, as `/setup` lists it.
pub fn line(s: &SetupInfo, how: &str) -> String {
    let bot = one_line(&s.bot);
    let run = s.run.map(|n| format!(" (run #{n})")).unwrap_or_default();
    let state = match s.state {
        SetupState::Waiting => format!("waits: `{how} {bot}` starts it"),
        SetupState::Started => {
            format!("open{run}: answer it in its chat, or `{how} {bot} later` puts it off")
        }
        SetupState::Done => format!("done{run}: `{how} {bot}` runs it again"),
        SetupState::Never => format!("not run on this Mac: `{how} {bot}` starts it"),
    };
    format!("{bot}, by its `{}` skill: {state}", one_line(&s.skill))
}

/// Every bot's setup, a line each, or that no bot has one.
pub fn listed(list: &SetupList, how: &str) -> Vec<String> {
    if list.setups.is_empty() {
        return vec!["No bot here has a setup: a bot.toml's [setup] names one.".into()];
    }
    list.setups.iter().map(|s| line(s, how)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_waiting_setups_name_the_first_to_start() {
        assert_eq!(waiting(&[], "/setup"), "");
        assert_eq!(
            waiting(&["qa".into()], "/setup"),
            " qa has a setup that interviews you: `/setup qa` starts it when you're ready."
        );
        let two = waiting(&["qa".into(), "ops".into()], "forge setup");
        assert!(two.contains("qa, ops have setups"), "{two}");
        assert!(two.contains("`forge setup qa` starts the first"), "{two}");
        // A bot's id is shown on one line, whatever it holds.
        assert!(!waiting(&["q\na".into()], "/setup").contains('\n'));
    }

    #[test]
    fn each_setup_says_how_to_go_on() {
        let s = |state, run| SetupInfo {
            bot: "qa".into(),
            skill: "qa-setup".into(),
            state,
            run,
        };
        let lines = listed(
            &SetupList {
                setups: vec![
                    s(SetupState::Waiting, None),
                    s(SetupState::Started, Some(4)),
                    s(SetupState::Done, Some(4)),
                    s(SetupState::Never, None),
                ],
            },
            "/setup",
        );
        assert_eq!(
            lines,
            [
                "qa, by its `qa-setup` skill: waits: `/setup qa` starts it",
                "qa, by its `qa-setup` skill: open (run #4): answer it in its chat, or \
                 `/setup qa later` puts it off",
                "qa, by its `qa-setup` skill: done (run #4): `/setup qa` runs it again",
                "qa, by its `qa-setup` skill: not run on this Mac: `/setup qa` starts it",
            ]
        );
        assert!(listed(&SetupList { setups: vec![] }, "/setup")[0].starts_with("No bot"));
    }
}
