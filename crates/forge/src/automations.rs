//! Automations in words (spec §9.1), the same in `forge automation` and on
//! the factory page: how one is on this Mac, what last happened to it and
//! when it's due next.

use crate::text::clean;
use forge_proto::{
    AutomationAction, AutomationFire, AutomationInfo, AutomationList, AutomationStarted,
    AutomationSwitch, AutomationsPaused, FireOutcome,
};
use jiff::civil::Date;
use jiff::tz::TimeZone;

/// What letting them all start again did.
pub const RESUMED: &str = "Automations start their bots again.";

/// What pausing them all did, with the runs it left going.
pub fn paused(paused: &AutomationsPaused) -> String {
    let what = "No automation starts anything until you let them again (`resume-all`)";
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

/// Why none of them starts anything here, if none does, and what to do
/// about it.
pub fn none_start(list: &AutomationList) -> Option<String> {
    let (why, how) = why_none_start(list)?;
    Some(match how {
        Some(how) => format!("{why}, {how}"),
        None => why,
    })
}

/// [`none_start`] without the lines of forge.toml it names, for a screen
/// that shows the work without its details.
pub fn none_start_briefly(list: &AutomationList) -> Option<String> {
    why_none_start(list).map(|(why, _)| why)
}

/// Why none of them starts anything here, and the lines of forge.toml
/// that would make one Mac run them, when none does.
fn why_none_start(list: &AutomationList) -> Option<(String, Option<String>)> {
    if list.paused_at_ms.is_some() {
        return Some((
            "paused, all of them, until you let them start again".into(),
            None,
        ));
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
                "with `[automations]` and `host = \"{this}\"` for this one"
            )),
        ),
    })
}

/// What it starts, in words: `reviewer`, `workflow heal`.
pub fn starts(automation: &AutomationInfo) -> String {
    match &automation.action {
        AutomationAction::Bot { bot } => clean(bot),
        AutomationAction::Workflow { workflow } => format!("workflow {}", clean(workflow)),
    }
}

/// What starting it by hand started: `reviewer started as run #17`.
pub fn started(started: &AutomationStarted) -> String {
    match started {
        AutomationStarted::Run { run } => {
            format!("{} started as run #{}", clean(&run.bot), run.number)
        }
        AutomationStarted::WorkflowRun { number, workflow } => {
            format!("{} started as workflow run #{number}", clean(workflow))
        }
    }
}

/// What switching it on did.
pub fn switched_on(automation: &AutomationInfo) -> String {
    format!("{} is on", clean(&automation.name))
}

/// What switching it off did.
pub fn switched_off(automation: &AutomationInfo) -> String {
    format!("{} is off on this Mac", clean(&automation.name))
}

/// Whether it's switched on here.
pub fn switch(automation: &AutomationInfo) -> &'static str {
    match automation.switch {
        AutomationSwitch::On => "on",
        AutomationSwitch::Off => "off",
        AutomationSwitch::Tripped => "off after failing",
    }
}

/// What an event did to it: `commit c41e7a2 · run #17 completed`.
pub fn came_of(fire: &AutomationFire) -> String {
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
            "not started: automations started each other too many times".into()
        }
        (FireOutcome::NoProject, ..) => "not started: its project isn't linked here".into(),
        (FireOutcome::Refused, ..) => "not started: its workflow couldn't start".into(),
    };
    format!("{} · {came}", fire.event)
}

/// When it last started or will next: `last 11:17 · next tomorrow 02:00`.
pub fn times(automation: &AutomationInfo, now_ms: i64) -> String {
    let mut parts = Vec::new();
    if let Some(last) = &automation.last {
        parts.push(format!("last {}", near(last.fired_at_ms, now_ms)));
    }
    if let Some(next) = automation.next_ms {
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
        let fire = |outcome, run: Option<u64>| AutomationFire {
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
            paused(&AutomationsPaused {
                under_way: under_way.to_vec(),
                workflow_runs: workflow_runs.to_vec(),
            })
        };
        assert!(paused(&[], &[]).ends_with("(`resume-all`)."));
        assert!(paused(&[3, 4], &[]).ends_with("yours to cancel: run #3, #4."));
        assert!(
            paused(&[3], &[2]).ends_with("yours to cancel: run #3; workflow run #2."),
            "{}",
            paused(&[3], &[2])
        );
    }

    #[test]
    fn what_an_automation_started_is_a_run_or_a_workflow_run() {
        let flow = AutomationStarted::WorkflowRun {
            number: 3,
            workflow: "heal".into(),
        };
        assert_eq!(started(&flow), "heal started as workflow run #3");
        let fire = AutomationFire {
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
    fn what_an_automation_starts_is_said_without_escapes() {
        let flow = AutomationStarted::WorkflowRun {
            number: 3,
            workflow: "he\u{1b}[2Jal".into(),
        };
        assert_eq!(started(&flow), "heal started as workflow run #3");
    }

    #[test]
    fn none_start_where_they_are_paused_or_run_elsewhere() {
        let list = |host: Option<&str>, here, paused| AutomationList {
            host: host.map(Into::into),
            here,
            this_mac: Some("erik-mbp".into()),
            paused_at_ms: paused,
            automations: Vec::new(),
        };
        assert_eq!(none_start(&list(Some("erik-mbp"), true, None)), None);
        let said = |l: AutomationList| none_start(&l).expect("none start");
        assert!(said(list(Some("erik-mbp"), true, Some(5))).contains("paused"));
        assert!(said(list(Some("kari-mbp"), false, None)).contains("they run on kari-mbp"));
        assert!(said(list(None, false, None)).contains("host = \"erik-mbp\""));
    }

    #[test]
    fn briefly_none_start_says_why_without_the_lines_of_forge_toml() {
        let list = AutomationList {
            host: None,
            here: false,
            this_mac: Some("erik-mbp".into()),
            paused_at_ms: None,
            automations: Vec::new(),
        };
        assert_eq!(
            none_start_briefly(&list).as_deref(),
            Some("no Mac runs them yet: name one in forge.toml")
        );
        assert_eq!(
            none_start(&list).as_deref(),
            Some(
                "no Mac runs them yet: name one in forge.toml, with `[automations]` and \
                 `host = \"erik-mbp\"` for this one"
            )
        );
        let paused = AutomationList {
            paused_at_ms: Some(5),
            ..list
        };
        assert_eq!(none_start_briefly(&paused), none_start(&paused));
    }
}
