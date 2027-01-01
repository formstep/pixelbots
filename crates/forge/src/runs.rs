//! Runs in words, as `forge runs` and `forge run show` print them.
//!
//! One line a run, and a run with its steps and what to know before going
//! on with it. Fetching runs and acting on them stays with the commands.

use crate::text::{at_place, clean, place, short};
use forge_proto::{RunDetail, RunStatus, RunSummary, Standing, StepStatus};

/// One run on one line: number, status, bot, place, tokens.
pub fn line(r: &RunSummary) -> String {
    let error = r
        .error
        .as_deref()
        .map(|e| format!(" · {}", clean(e)))
        .unwrap_or_default();
    let place = place(&r.channel);
    format!(
        "#{:<5} {:<12} {:<16} {place:<15} {} in / {} out{error}",
        r.number,
        status(r),
        clean(&r.bot),
        r.tokens_in,
        r.tokens_out
    )
}

/// What a run is once you've resumed, cancelled or discarded it: `run #4
/// is cancelled`.
pub fn is_now(r: &RunSummary) -> String {
    format!("run #{} is {}", r.number, r.status)
}

/// The interrupted runs, which wait on you to resume or discard them, in
/// the order Waiting lists them: by number.
pub fn interrupted(runs: &[RunSummary]) -> Vec<&RunSummary> {
    by_number(runs, |r| r.standing == Standing::Interrupted)
}

/// The runs whose Claude Code was started and says nothing, in the order
/// Waiting lists them: by number. They wait on you to look why.
pub fn not_starting(runs: &[RunSummary]) -> Vec<&RunSummary> {
    by_number(runs, |r| r.standing == Standing::NotStarting)
}

/// The runs that ask whether they may go on, by number: your Claude limit
/// stopped them and has reset, and the switch in Settings has them ask.
pub fn may_go_on(runs: &[RunSummary]) -> Vec<&RunSummary> {
    by_number(runs, |r| r.standing == Standing::CanGoOn)
}

fn by_number(runs: &[RunSummary], which: impl Fn(&RunSummary) -> bool) -> Vec<&RunSummary> {
    let mut found: Vec<_> = runs.iter().filter(|r| which(r)).collect();
    found.sort_unstable_by_key(|r| r.number);
    found
}

/// What a run that your Claude limit stopped asks once it has reset.
pub const MAY_GO_ON: &str = "Claude's limit has reset: may it go on?";

/// A run that waits on you among the asks `pixelbots approval list` prints,
/// with the commands that answer it. The asks' id column stays blank: a
/// run's number there would read as an approval's.
pub fn waiting_line(r: &RunSummary) -> String {
    let n = r.number;
    let place = at_place(&r.channel);
    let who = format!("{} (run #{n}) {place}", clean(&r.bot));
    if r.standing == Standing::NotStarting {
        return format!(
            "      not started  {who}: Claude Code says nothing; is macOS asking you about it? \
             · pixelbots run cancel {n}"
        );
    }
    if r.standing == Standing::CanGoOn {
        return format!(
            "      limit        {who}: {MAY_GO_ON} pixelbots run resume {n} · pixelbots run cancel {n}"
        );
    }
    format!(
        "      {}  {who}: pixelbots run resume {n} · pixelbots run discard {n}",
        r.status
    )
}

fn status(r: &RunSummary) -> String {
    // A glyph and a word, never color alone (spec §17.1).
    format!("{} {}", crate::glyphs::standing(r.standing), r.status)
}

/// A run, its steps, and what to know before going on with it: every step
/// whose outcome is unknown is named (spec §20, 9).
pub fn shown(d: &RunDetail) -> Vec<String> {
    let snapshot = clean(&d.config_snapshot);
    let mut lines = vec![
        line(&d.run),
        format!(
            "  authorization {} · mode {} · config {}",
            clean(&d.run.authorization),
            clean(&d.run.mode),
            short(&snapshot)
        ),
    ];
    for s in &d.steps {
        let summary = clean(s.summary.as_deref().unwrap_or_default());
        lines.push(format!(
            "  step {} {:<11} {:<8} {summary}",
            s.n, s.kind, s.status
        ));
    }
    let unknown: Vec<String> = d
        .steps
        .iter()
        .filter(|s| s.status == StepStatus::Unknown)
        .map(|s| s.n.to_string())
        .collect();
    if !unknown.is_empty() {
        // The words the model is told on resume (spec §7.4).
        let (steps, these_were) = match unknown.len() {
            1 => ("step", "this was"),
            _ => ("steps", "these were"),
        };
        lines.push(format!(
            "  ! outcome unknown for {steps} {}: Pixelbots stopped while {these_were} running; \
             check the state before retrying",
            unknown.join(", ")
        ));
    }
    if d.run.status == RunStatus::Interrupted {
        lines.push(format!(
            "  resume with `pixelbots run resume {}`",
            d.run.number
        ));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_proto::{StepInfo, StepKind};

    fn summary() -> RunSummary {
        RunSummary {
            number: 4,
            id: "r4".into(),
            bot: "developer".into(),
            channel: "all".into(),
            status: RunStatus::Failed,
            wait_reason: None,
            standing: Standing::Failed,
            authorization: "you_confirmed".into(),
            mode: "interactive".into(),
            created_at_ms: 0,
            updated_at_ms: 0,
            error: Some("model said \u{1b}]0;pwned\u{7}\u{1b}[2Jno".into()),
            tokens_in: 0,
            tokens_out: 0,
            project: "shop".into(),
            card: None,
            card_title: None,
            tainted: false,
            taint_sources: Vec::new(),
            routine: None,
            asked: None,
            said: None,
            limit_resets_at_ms: None,
        }
    }

    fn detail(statuses: &[StepStatus]) -> RunDetail {
        RunDetail {
            run: RunSummary {
                status: RunStatus::Interrupted,
                error: None,
                ..summary()
            },
            steps: (1..)
                .zip(statuses)
                .map(|(n, &status)| StepInfo {
                    n,
                    kind: StepKind::ToolCall,
                    tool: Some("run_command".into()),
                    status,
                    started_at_ms: 0,
                    finished_at_ms: None,
                    summary: Some(format!("run_command step-{n}")),
                    secrets: Vec::new(),
                })
                .collect(),
            config_snapshot: "a1c4e02".into(),
            workspace: None,
            said: None,
        }
    }

    /// A step a crash cut off is named, with what to do, before the way on.
    #[test]
    fn show_names_each_step_whose_outcome_is_unknown() {
        use StepStatus::{Finished, Unknown};
        let one = shown(&detail(&[Finished, Unknown]));
        assert_eq!(
            one[one.len() - 2..],
            [
                "  ! outcome unknown for step 2: Pixelbots stopped while this was running; \
                 check the state before retrying"
                    .to_string(),
                "  resume with `pixelbots run resume 4`".to_string(),
            ],
            "{one:#?}"
        );
        let many = shown(&detail(&[Unknown, Finished, Unknown]));
        assert!(
            many.iter().any(|l| l
                == "  ! outcome unknown for steps 1, 3: Pixelbots stopped while these were running; \
                    check the state before retrying"),
            "{many:#?}"
        );
        let none = shown(&detail(&[Finished, Finished]));
        assert!(!none.iter().any(|l| l.contains("unknown")), "{none:#?}");
    }

    #[test]
    fn a_run_you_changed_says_what_it_is_now() {
        let r = RunSummary {
            status: RunStatus::Cancelled,
            ..summary()
        };
        assert_eq!(is_now(&r), "run #4 is cancelled");
    }

    #[test]
    fn a_waiting_runs_names_are_cleaned() {
        let r = RunSummary {
            status: RunStatus::Interrupted,
            bot: "dev\u{1b}[2J".into(),
            channel: "al\u{7}l".into(),
            ..summary()
        };
        assert_eq!(
            waiting_line(&r),
            "      interrupted  dev (run #4) in the factory's chat: pixelbots run resume 4 · pixelbots run discard 4"
        );
    }

    /// What forged says of a run is printed clean, and none of it can
    /// stop the command: its snapshot's id is cut by characters.
    #[test]
    fn a_runs_line_and_its_detail_are_cleaned() {
        let r = RunSummary {
            bot: "dev\u{1b}[2J".into(),
            authorization: "you\u{1b}[31m".into(),
            mode: "inter\u{7}active".into(),
            error: None,
            ..summary()
        };
        assert_eq!(
            line(&r),
            "#4     × failed     dev              the factory's chat 0 in / 0 out"
        );
        let d = RunDetail {
            run: r,
            config_snapshot: "aééééééé\u{1b}[2J".into(),
            ..detail(&[])
        };
        let lines = shown(&d);
        assert_eq!(
            lines[1],
            "  authorization you · mode interactive · config aééééééé"
        );
        assert!(!lines.concat().contains('\u{1b}'), "{lines:#?}");
    }

    #[test]
    fn a_run_whose_claude_code_says_nothing_says_where_to_look() {
        let r = RunSummary {
            standing: Standing::NotStarting,
            ..summary()
        };
        let line = waiting_line(&r);
        assert!(line.contains("is macOS asking you about it?"), "{line}");
        assert!(line.ends_with("pixelbots run cancel 4"), "{line}");
        let limited = RunSummary {
            standing: Standing::WaitsForClaude,
            ..r.clone()
        };
        let second = RunSummary {
            number: 2,
            ..r.clone()
        };
        let runs = [r, limited, second];
        let numbers: Vec<u64> = not_starting(&runs).iter().map(|r| r.number).collect();
        assert_eq!(numbers, [2, 4], "a usage limit resets by itself");
    }

    #[test]
    fn a_run_that_may_go_on_says_how_to_let_it() {
        let asks = RunSummary {
            standing: Standing::CanGoOn,
            ..summary()
        };
        assert_eq!(
            waiting_line(&asks),
            "      limit        developer (run #4) in the factory's chat: Claude's limit has reset: \
             may it go on? pixelbots run resume 4 · pixelbots run cancel 4"
        );
        let still = RunSummary {
            standing: Standing::WaitsForClaude,
            ..asks.clone()
        };
        let went_on = RunSummary {
            standing: Standing::Working,
            ..asks.clone()
        };
        let second = RunSummary {
            number: 2,
            ..asks.clone()
        };
        let runs = [asks, still, went_on, second];
        let numbers: Vec<u64> = may_go_on(&runs).iter().map(|r| r.number).collect();
        assert_eq!(numbers, [2, 4]);
    }

    /// A run's error can quote a model or a command: it prints cleaned.
    #[test]
    fn a_runs_line_prints_its_error_cleaned() {
        let r = summary();
        let shown = line(&r);
        assert!(shown.ends_with(" · model said no"), "{shown}");
        assert!(!shown.contains('\u{1b}'), "{shown}");
    }
}
