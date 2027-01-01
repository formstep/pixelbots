//! Time is tokio's own here (`start_paused`): waiting takes none.

use super::*;
use crate::reader::tests::{Log, connected, extension as any_extension, page, url};
use crate::reader::{Asking, ToDo};
use forge_core::browser::{Act, ElementRef, Key, Sites};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// Switched on; `example.org` is only listed.
const ON: &str = "https://example.com/a";
const LISTED: &str = "https://example.org/b";

fn goto(text: &str) -> Step {
    Step::Goto(url(text))
}

fn click() -> Step {
    Step::Act(Act::Click(ElementRef(3)))
}

fn asking(done: Option<(u64, Result<Page, String>)>) -> Asking {
    let listed = vec!["example.com".into(), "example.org".into()];
    Asking {
        profile: "bots".into(),
        sites: Sites::new(listed, vec!["example.com".into()]),
        steers: true,
        done,
    }
}

/// An extension that takes steps: each `goto` leads where it says, unless
/// `leads` has it end elsewhere, and so does each act.
fn extension(
    reader: &Arc<Reader>,
    leads: impl Fn(&str) -> Result<Page, String> + Send + 'static,
) -> Log {
    any_extension(reader, asking, leads)
}

/// A page stays where its `goto` led.
fn stays(what: &str) -> Page {
    if what.starts_with("https:") {
        page(what, Some(200))
    } else {
        page(ON, None)
    }
}

fn given(log: &Log) -> Vec<String> {
    log.lock()
        .unwrap()
        .iter()
        .map(|(_, it)| it.clone())
        .collect()
}

async fn step(reader: &Reader, tab: &str, what: &Step) -> Result<Stepped, ReadError> {
    let mut outside = BTreeSet::new();
    reader.step(tab, what, Reach::Listed, &mut outside).await
}

#[tokio::test(start_paused = true)]
async fn bots_act_where_you_switched_it_on_and_only_read_elsewhere() {
    let reader = Arc::new(Reader::default());
    let log = extension(&reader, |what| {
        Ok(match what {
            "snapshot" => page(LISTED, None),
            _ => stays(what),
        })
    });
    connected(&reader).await;
    step(&reader, "r1", &goto(ON)).await.unwrap();
    step(&reader, "r1", &click()).await.unwrap();

    step(&reader, "r1", &goto(LISTED)).await.unwrap();
    let before = given(&log).len();
    let acts = [
        Act::Click(ElementRef(3)),
        Act::Fill {
            target: ElementRef(3),
            text: "x".into(),
        },
        Act::Press(Key::parse("Enter").unwrap()),
    ];
    for act in acts {
        assert_eq!(
            step(&reader, "r1", &Step::Act(act)).await,
            Err(ReadError::NotSwitchedOn("example.org".into()))
        );
    }
    assert_eq!(given(&log).len(), before, "Chrome was told of none");
    step(&reader, "r1", &Step::Snapshot).await.unwrap();
}

/// A click can lead from a site you switched on to one you only listed.
#[tokio::test(start_paused = true)]
async fn a_tab_that_moved_on_is_judged_by_where_it_is() {
    let reader = Arc::new(Reader::default());
    extension(&reader, |what| {
        if what.starts_with("Click") {
            Ok(page(LISTED, Some(200)))
        } else {
            Ok(stays(what))
        }
    });
    connected(&reader).await;
    step(&reader, "r1", &goto(ON)).await.unwrap();
    let mut outside = BTreeSet::new();
    let clicked = reader
        .step("r1", &click(), Reach::Listed, &mut outside)
        .await
        .unwrap();
    assert_eq!(
        clicked.said(&click()),
        format!("words The page is now {LISTED} (A page).")
    );
    let both = ["example.com", "example.org"].map(String::from);
    assert_eq!(outside, BTreeSet::from(both));
    assert_eq!(
        step(&reader, "r1", &click()).await,
        Err(ReadError::NotSwitchedOn("example.org".into()))
    );
}

#[tokio::test(start_paused = true)]
async fn a_site_you_didnt_list_isnt_opened_and_one_a_step_ends_on_isnt_told() {
    let reader = Arc::new(Reader::default());
    let log = extension(&reader, |what| {
        if what.starts_with("Click") {
            Ok(page("https://bank.test/account?token=1", Some(302)))
        } else {
            Ok(stays(what))
        }
    });
    connected(&reader).await;
    assert_eq!(
        step(&reader, "r1", &goto("https://bank.test/")).await,
        Err(ReadError::NotAllowed("bank.test".into()))
    );
    assert!(given(&log).is_empty(), "nothing was opened");
    step(&reader, "r1", &goto(ON)).await.unwrap();
    let away = step(&reader, "r1", &click()).await.unwrap_err();
    assert_eq!(
        away.to_string(),
        "the page sent Chrome on to `bank.test`, which the Pixelbots extension may not read",
        "its address may carry a sign-in"
    );
    assert_eq!(
        step(&reader, "r1", &click()).await,
        Err(ReadError::NoTab),
        "nothing is done to a page that isn't yours"
    );
}

/// For a run that has read untrusted content and has no answer of yours,
/// only your switch opens a page.
#[tokio::test(start_paused = true)]
async fn a_site_you_only_listed_isnt_opened_without_your_answer() {
    let reader = Arc::new(Reader::default());
    let log = extension(&reader, |what| Ok(stays(what)));
    connected(&reader).await;
    let mut outside = BTreeSet::new();
    let unasked = reader
        .step("r1", &goto(LISTED), Reach::SwitchedOn, &mut outside)
        .await;
    assert_eq!(unasked, Err(ReadError::SwitchedOff("example.org".into())));
    assert!(outside.is_empty() && given(&log).is_empty());
    reader
        .step("r1", &goto(ON), Reach::SwitchedOn, &mut outside)
        .await
        .unwrap();
    assert_eq!(outside, BTreeSet::from(["example.com".to_string()]));
}

/// Your switch is looked at as the step's turn comes, not as it was asked.
#[tokio::test(start_paused = true)]
async fn a_site_switched_off_while_a_step_waits_isnt_opened() {
    let reader = Arc::new(Reader::default());
    let on = Arc::new(AtomicBool::new(true));
    let switch = Arc::clone(&on);
    let asks = move |done| {
        let mut asking = asking(done);
        if !switch.load(Ordering::Relaxed) {
            asking.sites = Sites::new(vec!["example.com".into()], Vec::new());
        }
        asking
    };
    let log = any_extension(&reader, asks, |what| Ok(stays(what)));
    connected(&reader).await;
    step(&reader, "r1", &goto(ON)).await.unwrap();
    // The site was just visited: the next page of it waits, and you hear of
    // the switch with what Chrome says of another tab.
    on.store(false, Ordering::Relaxed);
    let mut outside = BTreeSet::new();
    let what = goto(ON);
    let waits = reader.step("r2", &what, Reach::SwitchedOn, &mut outside);
    let told = async {
        tokio::time::sleep(Duration::from_secs(1)).await;
        reader.leave("r1");
    };
    let (refused, ()) = tokio::join!(waits, told);
    assert_eq!(refused, Err(ReadError::SwitchedOff("example.com".into())));
    assert_eq!(given(&log), [format!("r1: {ON}"), "close r1".into()]);
}

/// Where a page sends a step, or a click leads, is judged as a `goto` there.
#[tokio::test(start_paused = true)]
async fn a_step_without_your_answer_that_ends_on_a_site_you_only_listed_says_so() {
    let reader = Arc::new(Reader::default());
    extension(&reader, |what| {
        Ok(match what {
            "snapshot" => page(LISTED, None),
            what if what.ends_with("/on") => page(LISTED, 302),
            what if what.starts_with("Click") => page(LISTED, 200),
            what => stays(what),
        })
    });
    connected(&reader).await;
    let mut outside = BTreeSet::new();
    let asks = Err(ReadError::AsksFirst("example.org".into()));
    let on = goto("https://example.com/on");
    let sent = reader.step("r1", &on, Reach::SwitchedOn, &mut outside);
    assert_eq!(sent.await, asks);
    step(&reader, "r1", &goto(ON)).await.unwrap();
    let click = click();
    let clicked = reader.step("r1", &click, Reach::SwitchedOn, &mut outside);
    assert_eq!(clicked.await, asks);
    // A page you did say yes to is still read.
    let read = reader.step("r1", &Step::Snapshot, Reach::SwitchedOn, &mut outside);
    assert_eq!(read.await.unwrap().said(&Step::Snapshot), "words");
}

#[tokio::test(start_paused = true)]
async fn an_extension_from_before_is_given_no_step_and_still_reads() {
    let reader = Arc::new(Reader::default());
    let older = |done| Asking {
        steers: false,
        ..asking(done)
    };
    let log = any_extension(&reader, older, |what| Ok(stays(what)));
    connected(&reader).await;
    for what in [goto(ON), Step::Snapshot, click()] {
        let refused = step(&reader, "r1", &what).await.unwrap_err();
        assert_eq!(refused, ReadError::TooOld);
    }
    // It doesn't know to wait longer for a page's words either.
    let mut outside = BTreeSet::new();
    let refused = reader.read(&url(ON), Some(8), &mut outside).await;
    assert_eq!(refused, Err(ReadError::TooOld));
    assert!(outside.is_empty(), "nothing was opened");
    reader.read(&url(ON), None, &mut outside).await.unwrap();
    assert_eq!(given(&log), [ON]);
}

#[tokio::test(start_paused = true)]
async fn without_a_page_or_an_extension_there_is_no_step() {
    let reader = Arc::new(Reader::default());
    for what in [goto(ON), Step::Snapshot, click()] {
        let refused = step(&reader, "r1", &what).await;
        assert_eq!(refused, Err(ReadError::NotThere));
    }
    extension(&reader, |what| Ok(stays(what)));
    connected(&reader).await;
    step(&reader, "r1", &goto(ON)).await.unwrap();
    for what in [Step::Snapshot, click()] {
        let other = step(&reader, "r2", &what).await;
        assert_eq!(other, Err(ReadError::NoTab), "another run's tab isn't its");
    }
}

#[tokio::test(start_paused = true)]
async fn what_the_extension_wouldnt_do_says_why_and_the_tab_stays() {
    let reader = Arc::new(Reader::default());
    extension(&reader, |what| {
        if what.starts_with("Click") {
            Err("@e3 is disabled".into())
        } else {
            Ok(stays(what))
        }
    });
    connected(&reader).await;
    step(&reader, "r1", &goto(ON)).await.unwrap();
    let mut outside = BTreeSet::new();
    let refused = reader
        .step("r1", &click(), Reach::Listed, &mut outside)
        .await;
    assert_eq!(refused, Err(ReadError::Failed("@e3 is disabled".into())));
    assert_eq!(outside, BTreeSet::from(["example.com".to_string()]));
    step(&reader, "r1", &Step::Snapshot).await.unwrap();
}

/// Two pages of a site are some seconds apart; what's done on one isn't.
#[tokio::test(start_paused = true)]
async fn only_opening_a_page_waits_for_its_site() {
    let reader = Arc::new(Reader::default());
    extension(&reader, |what| Ok(stays(what)));
    connected(&reader).await;
    let start = Instant::now();
    step(&reader, "r1", &goto(ON)).await.unwrap();
    step(&reader, "r1", &Step::Snapshot).await.unwrap();
    step(&reader, "r1", &click()).await.unwrap();
    assert!(start.elapsed() < Duration::from_secs(1));
    step(&reader, "r1", &goto(ON)).await.unwrap();
    assert!(start.elapsed() >= super::super::PACE);
}

#[tokio::test(start_paused = true)]
async fn a_site_that_turns_a_step_away_is_left_alone() {
    let reader = Arc::new(Reader::default());
    extension(&reader, |what| {
        if what.starts_with("Click") {
            Ok(page(ON, Some(429)))
        } else {
            Ok(stays(what))
        }
    });
    connected(&reader).await;
    step(&reader, "r1", &goto(ON)).await.unwrap();
    step(&reader, "r1", &click()).await.unwrap();
    for what in [click(), Step::Snapshot, goto(ON)] {
        let refused = step(&reader, "r1", &what).await.unwrap_err();
        assert!(matches!(refused, ReadError::Resting { .. }), "{refused}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_run_that_ends_has_its_tab_closed_and_no_other() {
    let reader = Arc::new(Reader::default());
    let log = extension(&reader, |what| Ok(stays(what)));
    connected(&reader).await;
    step(&reader, "r1", &goto(ON)).await.unwrap();
    step(&reader, "r2", &goto(LISTED)).await.unwrap();
    reader.leave("r1");
    // One without a tab leaves nothing to close.
    reader.leave("r3");
    assert_eq!(
        step(&reader, "r1", &Step::Snapshot).await,
        Err(ReadError::NoTab)
    );
    step(&reader, "r2", &Step::Snapshot).await.unwrap();
    let closed = given(&log).into_iter().filter(|it| it.starts_with("close"));
    assert_eq!(closed.collect::<Vec<_>>(), ["close r1"]);
}

/// Chrome may hold a tab though no page of yours came to be in it.
#[tokio::test(start_paused = true)]
async fn a_tab_whose_page_never_came_is_closed_with_its_run_too() {
    let reader = Arc::new(Reader::default());
    let log = extension(&reader, |what| match what {
        ON => Err("the tab shows no page".into()),
        what if what.starts_with("Click") => Ok(page("https://bank.test/", 302)),
        what => Ok(stays(what)),
    });
    connected(&reader).await;
    step(&reader, "r1", &goto(ON)).await.unwrap_err();
    let elsewhere = goto("https://www.example.com/b");
    step(&reader, "r2", &elsewhere).await.unwrap();
    step(&reader, "r2", &click()).await.unwrap_err();
    for tab in ["r1", "r2"] {
        let gone = step(&reader, tab, &Step::Snapshot).await;
        assert_eq!(gone, Err(ReadError::NoTab));
        reader.leave(tab);
        // The extension hears of it as it asks again.
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    let closed = given(&log).into_iter().filter(|it| it.starts_with("close"));
    assert_eq!(closed.collect::<Vec<_>>(), ["close r1", "close r2"]);
}

/// A click whose run ended meanwhile, and that loaded nothing, says nothing
/// of its site: the next page there needn't wait.
#[tokio::test(start_paused = true)]
async fn a_click_of_a_run_that_ended_counts_as_no_visit() {
    let reader = Reader::default();
    let next = async |done| match reader.next(asking(done)).await.unwrap() {
        Some(ToDo::Do { id, .. }) => id,
        other => panic!("nothing to do: {other:?}"),
    };
    let what = goto(ON);
    let opened = async {
        let id = next(None).await;
        let none = reader.next(asking(Some((id, Ok(page(ON, 200))))));
        tokio::time::timeout(Duration::from_secs(1), none).await
    };
    let (_, went) = tokio::join!(opened, step(&reader, "r1", &what));
    went.unwrap();
    tokio::time::advance(super::super::PACE).await;

    let click = click();
    let (id, stopped) = tokio::join!(
        next(None),
        tokio::time::timeout(Duration::from_secs(1), step(&reader, "r1", &click))
    );
    stopped.expect_err("it was stopped");
    reader.leave("r1");
    let close = reader.next(asking(Some((id, Ok(page(ON, None)))))).await;
    assert_eq!(close, Ok(Some(ToDo::Close(vec!["r1".into()]))));
    let start = Instant::now();
    let (_, _) = tokio::join!(
        next(None),
        tokio::time::timeout(Duration::from_secs(1), step(&reader, "r2", &what))
    );
    assert!(start.elapsed() <= Duration::from_secs(1), "it waited");
}

/// Its run ends while Chrome opens its page: the tab is closed once Chrome
/// says it's there.
#[tokio::test(start_paused = true)]
async fn a_step_under_way_as_its_run_ends_leaves_no_tab() {
    let reader = Reader::default();
    let what = goto(ON);
    let chrome = async {
        let Some(ToDo::Do { id, .. }) = reader.next(asking(None)).await.unwrap() else {
            panic!("no step");
        };
        id
    };
    let stopped = tokio::time::timeout(Duration::from_secs(1), step(&reader, "r1", &what));
    let (id, stopped) = tokio::join!(chrome, stopped);
    stopped.expect_err("it was stopped");
    reader.leave("r1");
    let next = reader
        .next(asking(Some((id, Ok(page(ON, Some(200)))))))
        .await;
    assert_eq!(next, Ok(Some(ToDo::Close(vec!["r1".into()]))));
    assert!(reader.state().tabs.is_empty());
}
