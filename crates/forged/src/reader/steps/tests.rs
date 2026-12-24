//! Time is tokio's own here (`start_paused`): waiting takes none.

use super::*;
use crate::reader::{Asking, Sites, ToDo};
use forge_core::browser::{Act, ElementRef, Key};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Switched on; `example.org` is only listed.
const ON: &str = "https://example.com/a";
const LISTED: &str = "https://example.org/b";

fn url(text: &str) -> PageUrl {
    PageUrl::parse(text).unwrap()
}

fn goto(text: &str) -> Step {
    Step::Goto(url(text))
}

fn click() -> Step {
    Step::Act(Act::Click(ElementRef(3)))
}

fn sites() -> Sites {
    let listed = vec!["example.com".into(), "example.org".into()];
    Sites::new(listed, Some(vec!["example.com".into()]))
}

fn page(at: &str, status: Option<u16>) -> Page {
    Page {
        url: at.into(),
        title: "A page".into(),
        status,
        text: "words".into(),
    }
}

/// What the extension was given, in words, with when.
type Log = Arc<Mutex<Vec<(Instant, String)>>>;

/// An extension with `sites`: each `goto` leads where it says, unless
/// `leads` has it end elsewhere, and so does each act.
fn extension(
    reader: &Arc<Reader>,
    sites: Sites,
    leads: impl Fn(&str) -> Result<Page, String> + Send + 'static,
) -> Log {
    let log = Log::default();
    let (reader, given) = (Arc::clone(reader), Arc::clone(&log));
    tokio::spawn(async move {
        let mut done = None;
        loop {
            let asking = Asking {
                profile: "bots".into(),
                sites: sites.clone(),
                done: done.take(),
            };
            let said = match reader.next(asking).await.unwrap() {
                None => continue,
                Some(ToDo::Close(tabs)) => format!("close {}", tabs.join(" ")),
                Some(ToDo::Read { id, url, .. }) => {
                    done = Some((id, leads(&url)));
                    format!("read {url}")
                }
                Some(ToDo::Step { id, tab, what }) => {
                    let what = match what {
                        Step::Goto(url) => url.to_string(),
                        Step::Snapshot => "snapshot".into(),
                        Step::Act(act) => format!("{act:?}"),
                    };
                    done = Some((id, leads(&what)));
                    format!("{tab}: {what}")
                }
            };
            given.lock().unwrap().push((Instant::now(), said));
        }
    });
    log
}

/// A page stays where its `goto` led.
fn stays(what: &str) -> Page {
    if what.starts_with("https:") {
        page(what, Some(200))
    } else {
        page(ON, None)
    }
}

async fn connected(reader: &Reader) {
    while reader.sites().is_none() {
        tokio::task::yield_now().await;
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
    let log = extension(&reader, sites(), |what| {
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
    extension(&reader, sites(), |what| {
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
    let log = extension(&reader, sites(), |what| {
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
        "the page sent Chrome on to `bank.test`, which Forge Reader may not read",
        "its address may carry a sign-in"
    );
    assert_eq!(
        step(&reader, "r1", &click()).await,
        Err(ReadError::NoTab),
        "nothing is done to a page that isn't yours"
    );
}

/// For a run that has read untrusted content and has no answer of yours,
/// only your switch opens a page, as it is when its turn comes.
#[tokio::test(start_paused = true)]
async fn a_site_switched_off_meanwhile_isnt_opened_without_your_answer() {
    let reader = Arc::new(Reader::default());
    let log = extension(&reader, sites(), |what| Ok(stays(what)));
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

#[tokio::test(start_paused = true)]
async fn an_extension_from_before_is_given_no_step_and_still_reads() {
    let reader = Arc::new(Reader::default());
    let log = extension(
        &reader,
        Sites::new(vec!["example.com".into()], None),
        |what| Ok(stays(what)),
    );
    connected(&reader).await;
    for what in [goto(ON), Step::Snapshot, click()] {
        let refused = step(&reader, "r1", &what).await.unwrap_err();
        assert_eq!(refused, ReadError::TooOld);
    }
    // It doesn't know to wait longer for a page's words either.
    let refused = reader.read(&url(ON), Some(8)).await;
    assert_eq!(refused, Err(ReadError::TooOld));
    reader.read(&url(ON), None).await.unwrap();
    assert_eq!(given(&log), [format!("read {ON}")]);
}

#[tokio::test(start_paused = true)]
async fn without_a_page_or_an_extension_there_is_no_step() {
    let reader = Arc::new(Reader::default());
    assert_eq!(
        step(&reader, "r1", &goto(ON)).await,
        Err(ReadError::NotThere)
    );
    extension(&reader, sites(), |what| Ok(stays(what)));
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
    extension(&reader, sites(), |what| {
        if what.starts_with("Click") {
            Err("@e3 is disabled.".into())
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
    assert_eq!(refused, Err(ReadError::NotDone("@e3 is disabled".into())));
    assert_eq!(outside, BTreeSet::from(["example.com".to_string()]));
    step(&reader, "r1", &Step::Snapshot).await.unwrap();
}

/// Two pages of a site are some seconds apart; what's done on one isn't.
#[tokio::test(start_paused = true)]
async fn only_opening_a_page_waits_for_its_site() {
    let reader = Arc::new(Reader::default());
    extension(&reader, sites(), |what| Ok(stays(what)));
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
    extension(&reader, sites(), |what| {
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
    let log = extension(&reader, sites(), |what| Ok(stays(what)));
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

/// Its run ends while Chrome opens its page: the tab is closed once Chrome
/// says it's there.
#[tokio::test(start_paused = true)]
async fn a_step_under_way_as_its_run_ends_leaves_no_tab() {
    let reader = Reader::default();
    let asking = |done| Asking {
        profile: "bots".into(),
        sites: sites(),
        done,
    };
    let what = goto(ON);
    let chrome = async {
        let Some(ToDo::Step { id, .. }) = reader.next(asking(None)).await.unwrap() else {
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
