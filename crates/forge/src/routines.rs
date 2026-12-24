//! Routines in words (spec §9.1), the same in `forge routine` and on
//! the factory page: how one is on this Mac, what last happened to it and
//! when it's due next.

use crate::text::clean;
use forge_proto::{
    FireOutcome, RoutineAction, RoutineFire, RoutineInfo, RoutineList, RoutineStarted,
    RoutineSwitch, RoutinesPaused,
};
use jiff::civil::Date;
use jiff::tz::TimeZone;

/// What letting them all start again did.
pub const RESUMED: &str = "Routines start their bots again.";

/// What lets them all start again, as it's typed in the TUI.
pub const RESUME: &str = "/routines resume-all";
/// And in a shell.
pub const RESUME_IN_SHELL: &str = "forge routine resume-all";

/// What pausing them all did, with the runs it left going; `resume` is what
/// ends it where this is read.
pub fn paused(paused: &RoutinesPaused, resume: &str) -> String {
    let what = format!("No routine starts anything until you let them again (`{resume}`)");
    let numbers = |all: &[u64]| all.iter().map(|n| format!("#{n}")).collect::<Vec<_>>();
    let mut going = Vec::new();
    if !paused.under_way.is_empty() {
        going.push(format!("run {}", numbers(&paused.under_way).join(", ")));
    }
    if !paused.workflow_runs.is_empty() {
        let runs = numbers(&paused.workflow_runs).join(", ");
        going.push(format!("workflow run {runs}"));
    }
    if going.is_empty() {
        return format!("{what}.");
    }
    format!(
        "{what}. Still going, yours to cancel: {}.",
        going.join("; ")
    )
}

const PAUSED: &str = "paused, all of them, until you let them start again";

/// Why none of them starts anything here, if none does, and what to do
/// about it; `resume` is what ends a pause where this is read.
pub fn none_start(list: &RoutineList, resume: &str) -> Option<String> {
    if list.paused_at_ms.is_some() {
        return Some(format!("{PAUSED} (`{resume}`)"));
    }
    let (why, how) = why_none_start(list)?;
    Some(match how {
        Some(how) => format!("{why}, {how}"),
        None => why,
    })
}

/// [`none_start`] without the lines of forge.toml it names, for a screen
/// that shows the work without its details.
pub fn none_start_briefly(list: &RoutineList) -> Option<String> {
    why_none_start(list).map(|(why, _)| why)
}

/// Why none of them starts anything here, and the lines of forge.toml
/// that would make one Mac run them, when none does.
fn why_none_start(list: &RoutineList) -> Option<(String, Option<String>)> {
    if list.paused_at_ms.is_some() {
        return Some((PAUSED.into(), None));
    }
    if list.here {
        return None;
    }
    let this = list.this_mac.as_deref().unwrap_or("this Mac's name");
    Some(match &list.host {
        Some(host) => (
            format!("they run on {host}, not on this Mac ({this})"),
            None,
        ),
        None => (
            "no Mac runs them yet: name one in forge.toml".into(),
            Some(format!(
                "with `[routines]` and `host = \"{this}\"` for this one"
            )),
        ),
    })
}

/// What it starts, in words: `reviewer`, `workflow heal`.
pub fn starts(routine: &RoutineInfo) -> String {
    match &routine.action {
        RoutineAction::Bot { bot } => clean(bot),
        RoutineAction::Workflow { workflow } => format!("workflow {}", clean(workflow)),
    }
}

/// What starting it by hand started: `reviewer started as run #17`.
pub fn started(started: &RoutineStarted) -> String {
    match started {
        RoutineStarted::Run { run } => {
            format!("{} started as run #{}", clean(&run.bot), run.number)
        }
        RoutineStarted::WorkflowRun { number, workflow } => {
            format!("{} started as workflow run #{number}", clean(workflow))
        }
    }
}

/// What switching it on did.
pub fn switched_on(routine: &RoutineInfo) -> String {
    format!("{} is on", clean(&routine.name))
}

/// What switching it off did.
pub fn switched_off(routine: &RoutineInfo) -> String {
    format!("{} is off on this Mac", clean(&routine.name))
}

/// Whether it's switched on here.
pub fn switch(routine: &RoutineInfo) -> &'static str {
    match routine.switch {
        RoutineSwitch::On => "on",
        RoutineSwitch::Off => "off",
        RoutineSwitch::Tripped => "off after failing",
    }
}

/// What an event did to it: `commit c41e7a2 · run #17 completed`.
pub fn came_of(fire: &RoutineFire) -> String {
    let came = match (fire.outcome, fire.run, fire.workflow_run) {
        (FireOutcome::Started, Some(run), _) => format!("run #{} {}", run.number, run.status),
        (FireOutcome::Started, None, Some(run)) => {
            format!("workflow run #{} {}", run.number, run.status)
        }
        (FireOutcome::Started, None, None) => "started a run".into(),
        (FireOutcome::OverBudget, ..) => "not started: over its daily tokens".into(),
        (FireOutcome::FactoryOverBudget, ..) => {
            "not started: the factory is over its daily tokens".into()
        }
        (FireOutcome::TooDeep, ..) => {
            "not started: routines started each other too many times".into()
        }
        (FireOutcome::NoProject, ..) => "not started: its project isn't linked here".into(),
        (FireOutcome::Refused, ..) => "not started: its workflow couldn't start".into(),
    };
    format!("{} · {came}", fire.event)
}

/// When it last started or will next: `last 11:17 · next tomorrow 02:00`.
pub fn times(routine: &RoutineInfo, now_ms: i64) -> String {
    let mut parts = Vec::new();
    if let Some(last) = &routine.last {
        parts.push(format!("last {}", near(last.fired_at_ms, now_ms)));
    }
    if let Some(next) = routine.next_ms {
        parts.push(format!("next {}", near(next, now_ms)));
    }
    parts.join(" · ")
}

/// A time near now on this Mac's clock: `11:17` today, `tomorrow 02:00`,
/// `fri 17:45` within a week, else `dec 24 09:00`.
pub fn near(at_ms: i64, now_ms: i64) -> String {
    let zoned = |ms| {
        let at = jiff::Timestamp::from_millisecond(ms).unwrap_or_default();
        at.to_zoned(TimeZone::system())
    };
    let (at, now) = (zoned(at_ms), zoned(now_ms));
    let time = at.strftime("%H:%M");
    match day(at.date(), now.date()) {
        Some(day) => format!("{day} {time}"),
        None => time.to_string(),
    }
}

/// A day as it's said on `today`; nothing for today itself.
fn day(day: Date, today: Date) -> Option<String> {
    let away = (day - today).get_days();
    Some(match away {
        0 => return None,
        -1 => "yesterday".into(),
        1 => "tomorrow".into(),
        2..=6 => day.strftime("%a").to_string().to_lowercase(),
        _ => day.strftime("%b %-d").to_string().to_lowercase(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_proto::{FiredRun, RunStatus};
    use jiff::civil::date;

    #[test]
    fn a_day_is_said_as_seen_from_today() {
        let today = date(2026, 12, 17);
        for (on, said) in [
            (date(2026, 12, 17), None),
            (date(2026, 12, 16), Some("yesterday")),
            (date(2026, 12, 18), Some("tomorrow")),
            (date(2026, 12, 20), Some("sun")),
            (date(2026, 12, 24), Some("dec 24")),
            (date(2026, 12, 13), Some("dec 13")),
        ] {
            assert_eq!(day(on, today).as_deref(), said, "{on}");
        }
    }

    #[test]
    fn what_came_of_an_event_says_the_run_or_why_there_is_none() {
        let fire = |outcome, run: Option<u64>| RoutineFire {
            event: "commit c41e7a2".into(),
            outcome,
            run: run.map(|number| FiredRun {
                number,
                status: RunStatus::Completed,
            }),
            workflow_run: None,
            fired_at_ms: 0,
        };
        assert_eq!(
            came_of(&fire(FireOutcome::Started, Some(17))),
            "commit c41e7a2 · run #17 completed"
        );
        for outcome in FireOutcome::ALL {
            if *outcome != FireOutcome::Started {
                let said = came_of(&fire(*outcome, None));
                assert!(said.contains("not started: "), "{outcome}: {said}");
            }
        }
    }

    #[test]
    fn pausing_says_the_runs_and_workflow_runs_still_going() {
        let paused = |under_way: &[u64], workflow_runs: &[u64]| {
            let all = RoutinesPaused {
                under_way: under_way.to_vec(),
                workflow_runs: workflow_runs.to_vec(),
            };
            paused(&all, RESUME)
        };
        assert!(paused(&[], &[]).ends_with("(`/routines resume-all`)."));
        assert!(paused(&[3, 4], &[]).ends_with("yours to cancel: run #3, #4."));
        assert!(
            paused(&[3], &[2]).ends_with("yours to cancel: run #3; workflow run #2."),
            "{}",
            paused(&[3], &[2])
        );
    }

    #[test]
    fn what_a_routine_started_is_a_run_or_a_workflow_run() {
        let flow = RoutineStarted::WorkflowRun {
            number: 3,
            workflow: "heal".into(),
        };
        assert_eq!(started(&flow), "heal started as workflow run #3");
        let fire = RoutineFire {
            event: "commit c41e7a2".into(),
            outcome: FireOutcome::Started,
            run: None,
            workflow_run: Some(forge_proto::FiredWorkflowRun {
                number: 3,
                status: forge_proto::WorkflowStatus::Paused,
            }),
            fired_at_ms: 0,
        };
        assert_eq!(came_of(&fire), "commit c41e7a2 · workflow run #3 paused");
    }

    /// A bot's and a workflow's names are from the factory's files.
    #[test]
    fn what_a_routine_starts_is_said_without_escapes() {
        let flow = RoutineStarted::WorkflowRun {
            number: 3,
            workflow: "he\u{1b}[2Jal".into(),
        };
        assert_eq!(started(&flow), "heal started as workflow run #3");
    }

    #[test]
    fn none_start_where_they_are_paused_or_run_elsewhere() {
        let list = |host: Option<&str>, here, paused| RoutineList {
            host: host.map(Into::into),
            here,
            this_mac: Some("erik-mbp".into()),
            paused_at_ms: paused,
            routines: Vec::new(),
        };
        assert_eq!(
            none_start(&list(Some("erik-mbp"), true, None), RESUME),
            None
        );
        let said = |l: RoutineList| none_start(&l, RESUME).expect("none start");
        assert!(said(list(Some("erik-mbp"), true, Some(5))).contains("paused"));
        assert!(said(list(Some("kari-mbp"), false, None)).contains("they run on kari-mbp"));
        assert!(said(list(None, false, None)).contains("host = \"erik-mbp\""));
    }

    #[test]
    fn briefly_none_start_says_why_without_the_lines_of_forge_toml() {
        let list = RoutineList {
            host: None,
            here: false,
            this_mac: Some("erik-mbp".into()),
            paused_at_ms: None,
            routines: Vec::new(),
        };
        assert_eq!(
            none_start_briefly(&list).as_deref(),
            Some("no Mac runs them yet: name one in forge.toml")
        );
        assert_eq!(
            none_start(&list, RESUME).as_deref(),
            Some(
                "no Mac runs them yet: name one in forge.toml, with `[routines]` and \
                 `host = \"erik-mbp\"` for this one"
            )
        );
        let paused = RoutineList {
            paused_at_ms: Some(5),
            ..list
        };
        let brief = none_start_briefly(&paused).expect("paused");
        let whole = none_start(&paused, RESUME_IN_SHELL).expect("paused");
        assert_eq!(whole, format!("{brief} (`forge routine resume-all`)"));
    }
}
