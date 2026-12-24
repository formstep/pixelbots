//! Time is tokio's own here (`start_paused`): waiting takes none.

use super::*;
use std::sync::Arc;

const SITE: &str = "example.com";

fn url(text: &str) -> PageUrl {
    PageUrl::parse(text).unwrap()
}

fn page(at: &str, status: u16) -> Page {
    Page {
        url: at.into(),
        title: "A page".into(),
        status: Some(status),
        text: "words".into(),
    }
}

fn asking(profile: &str, done: Option<(u64, Result<Page, String>)>) -> Asking {
    Asking {
        profile: profile.into(),
        sites: vec![SITE.into()],
        done,
    }
}

/// An extension that answers each page it's given as `answer` says, and
/// keeps when it was given which.
fn extension(
    reader: &Arc<Reader>,
    answer: impl Fn(&str) -> Result<Page, String> + Send + 'static,
) -> Arc<Mutex<Vec<(Instant, String)>>> {
    let given = Arc::new(Mutex::new(Vec::new()));
    let (reader, log) = (Arc::clone(reader), Arc::clone(&given));
    tokio::spawn(async move {
        let mut done = None;
        loop {
            let next = reader.next(asking("bots", done.take())).await.unwrap();
            if let Some(ToRead { id, url }) = next {
                log.lock().unwrap().push((Instant::now(), url.clone()));
                done = Some((id, answer(&url)));
            }
        }
    });
    given
}

/// Until the extension has asked for its first page.
async fn connected(reader: &Reader) {
    while reader.sites().is_none() {
        tokio::task::yield_now().await;
    }
}

#[tokio::test(start_paused = true)]
async fn pages_are_read_one_at_a_time_with_a_pause_between_two_of_a_site() {
    let reader = Arc::new(Reader::default());
    let given = extension(&reader, |url| Ok(page(url, 200)));
    connected(&reader).await;
    let (a, b) = (
        url("https://example.com/a"),
        url("https://www.example.com/b"),
    );
    let (one, two) = tokio::join!(reader.read(&a), reader.read(&b));
    assert_eq!(one, Ok(page("https://example.com/a", 200)));
    assert_eq!(two, Ok(page("https://www.example.com/b", 200)));
    let given = given.lock().unwrap();
    let [(first, _), (second, _)] = given.as_slice() else {
        panic!("{given:?}");
    };
    assert!(*second - *first >= PACE, "{:?}", *second - *first);
}

#[tokio::test(start_paused = true)]
async fn only_your_sites_are_opened_and_only_while_the_extension_is_there() {
    let reader = Arc::new(Reader::default());
    let a = url("https://example.com/a");
    assert_eq!(reader.read(&a).await, Err(ReadError::NotThere));
    let given = extension(&reader, |url| Ok(page(url, 200)));
    connected(&reader).await;
    for (other, host) in [
        ("https://bank.test/", "bank.test"),
        ("https://notexample.com/", "notexample.com"),
        ("https://example.com.bank.test/", "example.com.bank.test"),
    ] {
        let refused = reader.open(&url(other)).await.map(drop).unwrap_err();
        assert_eq!(refused, ReadError::NotAllowed(host.into()));
    }
    assert!(given.lock().unwrap().is_empty(), "nothing was opened");
}

/// A site you take away while its page waits for its turn isn't opened.
#[tokio::test(start_paused = true)]
async fn a_site_taken_away_meanwhile_isnt_opened() {
    let reader = Reader::default();
    let a = url("https://example.com/a");
    let without = || Asking {
        sites: Vec::new(),
        ..asking("bots", None)
    };
    assert_eq!(reader.next(asking("bots", None)).await, Ok(None));
    // The site was just visited: the page waits.
    reader.state().opened(SITE, Instant::now());
    let (read, next) = tokio::join!(reader.read(&a), reader.next(without()));
    assert_eq!(read, Err(ReadError::NotAllowed("example.com".into())));
    assert_eq!(next, Ok(None));
}

#[tokio::test(start_paused = true)]
async fn a_page_that_sends_chrome_to_another_site_isnt_told() {
    let reader = Arc::new(Reader::default());
    extension(&reader, |_| Ok(page("https://bank.test/account", 200)));
    connected(&reader).await;
    let out = url("https://example.com/out");
    let opened = reader.open(&out).await.expect("a page was opened for it");
    let refused = opened.page().await;
    assert_eq!(refused, Err(ReadError::SentOn("bank.test".into())));
}

#[tokio::test(start_paused = true)]
async fn a_site_that_turns_chrome_away_is_left_alone_for_a_while() {
    let reader = Arc::new(Reader::default());
    let given = extension(&reader, |url| match url.rsplit('/').next() {
        Some("gone") => Err("the tab was closed".into()),
        Some("much") => Ok(page(url, 429)),
        _ => Ok(page(url, 403)),
    });
    connected(&reader).await;
    let rests = |left: Duration| {
        Err(ReadError::Resting {
            site: SITE.into(),
            left,
        })
    };
    // One 403 may be about its page only; two in a row are about Chrome.
    let private = url("https://example.com/private");
    reader.read(&private).await.unwrap();
    reader.read(&private).await.unwrap();
    assert_eq!(reader.read(&private).await, rests(REST));
    assert_eq!(given.lock().unwrap().len(), 2, "it isn't asked again");
    tokio::time::advance(REST).await;
    connected(&reader).await;
    // Its rest is over: a page that then fails isn't a third refusal.
    let gone = url("https://example.com/gone");
    reader.read(&gone).await.unwrap_err();
    reader.read(&gone).await.unwrap_err();
    // A 429 is, at once.
    reader.read(&url("https://example.com/much")).await.unwrap();
    assert_eq!(reader.read(&private).await, rests(REST));
    assert_eq!(
        rests(Duration::from_secs(61))
            .map(|p: Page| p.text)
            .unwrap_err()
            .to_string(),
        "`example.com` turned Chrome away, so Forge leaves it alone for 2 more min"
    );
}

#[tokio::test(start_paused = true)]
async fn a_page_between_two_403s_makes_them_two_first_ones() {
    let reader = Arc::new(Reader::default());
    extension(&reader, |url| {
        Ok(page(url, if url.contains("private") { 403 } else { 200 }))
    });
    connected(&reader).await;
    for path in ["private", "open", "private", "open"] {
        let url = url(&format!("https://example.com/{path}"));
        reader.read(&url).await.expect(path);
    }
}

#[tokio::test(start_paused = true)]
async fn another_chrome_profile_is_refused_while_one_is_the_reader() {
    let reader = Reader::default();
    assert_eq!(reader.next(asking("bots", None)).await, Ok(None));
    assert_eq!(reader.next(asking("mine", None)).await, Err(Taken));
    // Its Chrome was closed.
    tokio::time::advance(AGAIN).await;
    assert_eq!(reader.sites(), None);
    assert_eq!(reader.next(asking("mine", None)).await, Ok(None));
}

/// Chrome was closed while its request waited and is open again: the page
/// goes to the request that's still there.
#[tokio::test(start_paused = true)]
async fn a_request_left_behind_gets_no_page() {
    let reader = Reader::default();
    let a = url("https://example.com/a");
    let started = Instant::now();
    let left = async {
        let told = reader.next(asking("bots", None)).await;
        (told, started.elapsed())
    };
    let (left, given, _read) = tokio::join!(left, reader.next(asking("bots", None)), async {
        tokio::time::sleep(Duration::from_secs(1)).await;
        timeout(Duration::from_secs(1), reader.read(&a)).await
    });
    assert_eq!(
        left,
        (Ok(None), Duration::ZERO),
        "it ends as the next one comes"
    );
    assert_eq!(given.unwrap().unwrap().url, "https://example.com/a");
}

#[tokio::test(start_paused = true)]
async fn what_chrome_couldnt_read_says_why_and_no_answer_ends_the_wait() {
    let reader = Arc::new(Reader::default());
    let a = url("https://example.com/a");
    // Given the page, it says nothing more.
    let (given, read) = tokio::join!(reader.next(asking("bots", None)), reader.read(&a));
    let given = given.unwrap().unwrap();
    assert_eq!(read, Err(ReadError::NoAnswer));
    // What it says too late is no answer to the page that waits by then.
    assert_eq!(reader.next(asking("bots", None)).await, Ok(None));
    let b = url("https://example.com/b");
    let (read, next) = tokio::join!(
        timeout(Duration::from_secs(1), reader.read(&b)),
        reader.next(asking(
            "bots",
            Some((given.id, Ok(page("https://example.com/a", 200))))
        ))
    );
    read.expect_err("nobody read it");
    assert_eq!(next.unwrap().unwrap().url, "https://example.com/b");

    extension(&reader, |_| Err("the tab was closed".into()));
    assert_eq!(
        reader.read(&a).await,
        Err(ReadError::Failed("the tab was closed".into()))
    );
}

/// Chrome reads a stopped run's page to its end first: that's not time the
/// next run's page took.
#[tokio::test(start_paused = true)]
async fn a_page_whose_run_was_stopped_takes_no_time_from_the_next() {
    const LONG: Duration = Duration::from_secs(40);
    let reader = Arc::new(Reader::default());
    let (a, b) = (url("https://example.com/a"), url("https://example.com/b"));
    let chrome = async {
        let given = reader.next(asking("bots", None)).await.unwrap().unwrap();
        tokio::time::sleep(LONG).await;
        let late = Some((given.id, Err("too late".into())));
        let given = reader.next(asking("bots", late)).await.unwrap().unwrap();
        tokio::time::sleep(LONG).await;
        let done = Some((given.id, Ok(page(&given.url, 200))));
        reader.next(asking("bots", done)).await
    };
    let runs = async {
        let stopped = timeout(Duration::from_secs(1), reader.read(&a)).await;
        stopped.expect_err("it was stopped");
        reader.read(&b).await
    };
    let (_, read) = tokio::join!(chrome, runs);
    assert_eq!(read, Ok(page("https://example.com/b", 200)));

    // One that never comes back wasn't given the next page.
    let (_, stopped) = tokio::join!(
        reader.next(asking("bots", None)),
        timeout(PACE * 2, reader.read(&a))
    );
    stopped.expect_err("it was stopped");
    let left = reader.read(&b).await.unwrap_err();
    assert_eq!(left, ReadError::NotThere);
}

/// A run is marked by the pages opened for it, whatever became of them.
#[tokio::test(start_paused = true)]
async fn a_page_counts_as_opened_once_chrome_has_it() {
    let reader = Arc::new(Reader::default());
    let a = url("https://example.com/a");
    let left = async |reader: &Reader| reader.open(&a).await.map(drop);
    assert_eq!(left(&reader).await, Err(ReadError::NotThere));

    extension(&reader, |url| {
        if url.ends_with("/a") {
            Err("the tab was closed".into())
        } else {
            Ok(page(url, 429))
        }
    });
    connected(&reader).await;
    let opened = reader.open(&a).await.expect("opened");
    let failed = Err(ReadError::Failed("the tab was closed".into()));
    assert_eq!(opened.page().await, failed);

    reader.read(&url("https://example.com/b")).await.unwrap();
    let resting = left(&reader).await.unwrap_err();
    assert!(matches!(resting, ReadError::Resting { .. }), "{resting}");
}

/// What a site answered counts though the run that asked was stopped.
#[tokio::test(start_paused = true)]
async fn a_site_that_turned_a_stopped_runs_page_away_is_left_alone_too() {
    let reader = Reader::default();
    let a = url("https://example.com/a");
    let (given, stopped) = tokio::join!(
        reader.next(asking("bots", None)),
        timeout(Duration::from_secs(1), reader.read(&a))
    );
    stopped.expect_err("it was stopped");
    let ToRead { id, url } = given.unwrap().unwrap();
    let much = Some((id, Ok(page(&url, 429))));
    assert_eq!(reader.next(asking("bots", much)).await, Ok(None));
    assert_eq!(reader.next(asking("bots", None)).await, Ok(None));
    let refused = reader.read(&a).await.unwrap_err();
    assert!(matches!(refused, ReadError::Resting { .. }), "{refused}");
}

/// The site that answered is the one left alone, not the one that sent
/// Chrome there.
#[tokio::test(start_paused = true)]
async fn the_site_a_page_ended_on_is_the_one_that_turned_it_away() {
    let reader = Reader::default();
    let asks = |done| Asking {
        sites: vec![SITE.into(), "example.org".into()],
        ..asking("bots", done)
    };
    let (a, b) = (url("https://example.com/a"), url("https://example.org/b"));
    let chrome = async {
        let given = reader.next(asks(None)).await.unwrap().unwrap();
        let much = Some((given.id, Ok(page("https://example.org/login", 429))));
        reader.next(asks(much)).await
    };
    let (_, read) = tokio::join!(chrome, reader.read(&a));
    assert_eq!(read.unwrap().status, Some(429));
    assert_eq!(reader.next(asks(None)).await, Ok(None));
    let refused = reader.read(&b).await.unwrap_err();
    assert!(matches!(refused, ReadError::Resting { .. }), "{refused}");
    let state = reader.state();
    assert_eq!(state.visits[SITE].refused, 0, "it only sent Chrome on");
}

/// The pause counts from the answer: a slow site isn't asked again at once.
/// An answer to another page than the last one given isn't a site's.
#[tokio::test(start_paused = true)]
async fn a_site_is_left_alone_for_a_while_after_it_answered() {
    let reader = Reader::default();
    let a = url("https://example.com/a");
    let chrome = async {
        let given = reader.next(asking("bots", None)).await.unwrap().unwrap();
        tokio::time::sleep(PACE * 3).await;
        let other = Some((given.id + 1, Ok(page(&given.url, 429))));
        let _none = reader.next(asking("bots", other)).await;
        let answered = Instant::now();
        let done = Some((given.id, Ok(page(&given.url, 200))));
        let next = reader.next(asking("bots", done)).await.unwrap();
        (next.expect("the second page"), answered.elapsed())
    };
    let twice = async {
        reader.read(&a).await.unwrap();
        timeout(PACE * 2, reader.read(&a)).await
    };
    let ((_, waited), _) = tokio::join!(chrome, twice);
    assert!(waited >= PACE, "{waited:?}");
}

/// forged counts its pages anew when it starts: one Chrome was given before
/// that is no answer to a page it doesn't have yet.
#[tokio::test(start_paused = true)]
async fn what_is_said_of_a_page_not_given_yet_is_no_answer() {
    let reader = Reader::default();
    assert_eq!(reader.next(asking("bots", None)).await, Ok(None));
    let (a, b) = ("https://example.com/a", url("https://example.com/b"));
    let before = Some((1, Ok(page(a, 200))));
    let (read, next) = tokio::join!(
        timeout(Duration::from_secs(1), reader.read(&b)),
        reader.next(asking("bots", before))
    );
    read.expect_err("nobody read it");
    assert_eq!(next.unwrap().unwrap().url, b.as_str());
}

/// A run you stop gives its turn back, and the pause still holds.
#[tokio::test(start_paused = true)]
async fn whoever_stops_waiting_gives_the_turn_back() {
    let reader = Arc::new(Reader::default());
    let a = url("https://example.com/a");
    let (given, stopped) = tokio::join!(
        reader.next(asking("bots", None)),
        timeout(Duration::from_secs(1), reader.read(&a))
    );
    stopped.expect_err("it was stopped");
    let stopped = Instant::now();
    let done = Some((
        given.unwrap().unwrap().id,
        Ok(page("https://example.com/a", 200)),
    ));
    let b = url("https://example.com/b");
    let (next, _) = tokio::join!(
        reader.next(asking("bots", done)),
        timeout(PACE * 2, reader.read(&b))
    );
    assert_eq!(next.unwrap().unwrap().url, "https://example.com/b");
    assert!(stopped.elapsed() + Duration::from_secs(1) >= PACE);
}
