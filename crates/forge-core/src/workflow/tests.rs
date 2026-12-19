use super::*;
use AttemptStatus::{Failed, Passed, Running, Stopped};

fn slug(s: &str) -> Slug {
    Slug::new(s).unwrap()
}

fn bot(key: &str, attempts: u32) -> Step {
    Step {
        key: slug(key),
        needs: Vec::new(),
        does: Does::Bot {
            bot: slug("developer"),
            instruction: "Do it.".into(),
            attempts,
        },
    }
}

fn check(key: &str, attempts: u32, on_fail: OnFail) -> Step {
    Step {
        key: slug(key),
        needs: Vec::new(),
        does: Does::Check {
            check: Check::GlossaryLint,
            attempts,
            on_fail,
        },
    }
}

fn workflow(steps: Vec<Step>) -> Workflow {
    Workflow {
        id: slug("w"),
        version: 1,
        input: Input::Nothing,
        workspace: Workspace::Branch,
        budget_tokens: None,
        steps,
    }
}

/// Attempts at steps, in round 1.
fn tried<'a>(all: &[(&'a str, AttemptStatus)]) -> Vec<Tried<'a>> {
    all.iter()
        .map(|&(step, status)| Tried {
            step,
            round: 1,
            status,
        })
        .collect()
}

/// What `next` says, owned.
#[derive(Debug, PartialEq, Eq)]
enum Did {
    Start(String, u32),
    Wait,
    Pause(String),
    Done,
}

fn next(w: &Workflow, all: &[Tried<'_>], round: u32) -> Did {
    match w.next(all, round) {
        Next::Start { step, attempt } => Did::Start(step.key.to_string(), attempt),
        Next::Wait => Did::Wait,
        Next::Pause(why) => Did::Pause(why),
        Next::Done => Did::Done,
    }
}

fn start(key: &str, attempt: u32) -> Did {
    Did::Start(key.to_string(), attempt)
}

fn pause(why: &str) -> Did {
    Did::Pause(why.to_string())
}

/// Steps run in order, each once it passes the one before; a run that's
/// under way, or waits, is waited for.
#[test]
fn steps_run_in_order() {
    let w = workflow(vec![bot("a", 3), bot("b", 3), bot("c", 3)]);
    assert_eq!(next(&w, &[], 1), start("a", 1));
    assert_eq!(next(&w, &tried(&[("a", Running)]), 1), Did::Wait);
    assert_eq!(next(&w, &tried(&[("a", Passed)]), 1), start("b", 1));
    let all = tried(&[("a", Passed), ("b", Passed), ("c", Running)]);
    assert_eq!(next(&w, &all, 1), Did::Wait);
    let all = tried(&[("a", Passed), ("b", Passed), ("c", Passed)]);
    assert_eq!(next(&w, &all, 1), Did::Done);
    assert_eq!(next(&workflow(Vec::new()), &[], 1), Did::Done);
}

/// A step that fails goes again, until it has failed its attempts: then
/// the workflow asks you.
#[test]
fn a_step_fails_its_attempts_then_asks_you() {
    let w = workflow(vec![bot("a", 3), bot("b", 2)]);
    assert_eq!(next(&w, &tried(&[("a", Failed)]), 1), start("a", 2));
    let all = tried(&[("a", Failed), ("a", Failed)]);
    assert_eq!(next(&w, &all, 1), start("a", 3));
    let all = tried(&[("a", Failed), ("a", Failed), ("a", Failed)]);
    assert_eq!(next(&w, &all, 1), pause("step `a` failed 3 times"));
    let all = tried(&[("a", Failed), ("a", Passed), ("b", Failed)]);
    assert_eq!(next(&w, &all, 1), start("b", 2));
    let all = tried(&[("a", Passed), ("b", Failed), ("b", Failed)]);
    assert_eq!(next(&w, &all, 1), pause("step `b` failed 2 times"));
    let once = workflow(vec![bot("a", 1)]);
    assert_eq!(
        next(&once, &tried(&[("a", Failed)]), 1),
        pause("step `a` failed 1 time")
    );
}

/// A check that fails goes back to the step it names, and on from there;
/// its failures add up across those rounds, so the loop ends.
#[test]
fn a_check_sends_back_until_it_has_failed_its_attempts() {
    let w = workflow(vec![
        bot("fix", 3),
        bot("test", 3),
        check("prove", 2, OnFail::Retry(slug("fix"))),
        bot("review", 3),
    ]);
    let mut all = vec![("fix", Passed), ("test", Passed), ("prove", Failed)];
    assert_eq!(next(&w, &tried(&all), 1), start("fix", 2));
    all.extend([("fix", Passed), ("test", Passed)]);
    assert_eq!(next(&w, &tried(&all), 1), start("prove", 2));
    all.push(("prove", Failed));
    assert_eq!(
        next(&w, &tried(&all), 1),
        pause("step `prove` failed 2 times")
    );
    // A step sent back to counts its failures since it last passed.
    let all = [
        ("fix", Failed),
        ("fix", Passed),
        ("test", Passed),
        ("prove", Failed),
        ("fix", Failed),
    ];
    let w2 = workflow(vec![
        bot("fix", 2),
        bot("test", 3),
        check("prove", 2, OnFail::Retry(slug("fix"))),
    ]);
    assert_eq!(next(&w2, &tried(&all), 1), start("fix", 4));
    // One that passes in between starts its count again.
    let all = [
        ("fix", Passed),
        ("prove", Failed),
        ("fix", Passed),
        ("prove", Passed),
        ("review", Failed),
        ("review", Passed),
    ];
    let w = workflow(vec![
        bot("fix", 3),
        check("prove", 2, OnFail::Retry(slug("fix"))),
        bot("review", 3),
        check("lint", 1, OnFail::Pause),
    ]);
    assert_eq!(next(&w, &tried(&all), 1), start("lint", 1));
    let mut again = all.to_vec();
    again.extend([("lint", Passed)]);
    assert_eq!(next(&w, &tried(&again), 1), Did::Done);
    let mut lint = all.to_vec();
    lint.push(("lint", Failed));
    assert_eq!(
        next(&w, &tried(&lint), 1),
        pause("step `lint` failed 1 time")
    );
}

/// A step's run you stopped spends no attempt: the workflow asks you. Once
/// you resume it, a step that failed or was stopped gets its attempts
/// again.
#[test]
fn you_stop_a_step_and_resume_the_workflow() {
    let w = workflow(vec![bot("a", 2), bot("b", 2)]);
    let stopped = tried(&[("a", Passed), ("b", Stopped)]);
    assert_eq!(next(&w, &stopped, 1), pause("you stopped step `b`"));
    assert_eq!(next(&w, &stopped, 2), start("b", 2));
    let failed = tried(&[("a", Passed), ("b", Failed), ("b", Failed)]);
    assert_eq!(next(&w, &failed, 1), pause("step `b` failed 2 times"));
    assert_eq!(next(&w, &failed, 2), start("b", 3));
    let mut resumed = failed.clone();
    resumed.push(Tried {
        step: "b",
        round: 2,
        status: Failed,
    });
    assert_eq!(next(&w, &resumed, 2), start("b", 4));
    resumed.push(Tried {
        step: "b",
        round: 2,
        status: Failed,
    });
    assert_eq!(next(&w, &resumed, 2), pause("step `b` failed 2 times"));
}

/// A run whose workflow no longer has the step it was at asks you.
#[test]
fn a_step_that_isnt_there_asks_you() {
    let w = workflow(vec![bot("a", 2)]);
    let all = tried(&[("gone", Passed)]);
    assert_eq!(
        next(&w, &all, 1),
        pause("the workflow has no step `gone` now")
    );
}
