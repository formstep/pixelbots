//! The GitHub client against a fake GitHub on this Mac.

use super::*;
use forge_testkit::github::{Canned, FakeGithub};

const TOKEN: &str = "ghp_test_token_0123456789";

fn repo() -> Repo {
    Repo::parse("acme/shop").expect("a repo")
}

async fn fake() -> (FakeGithub, Github) {
    let fake = FakeGithub::start("acme/shop", TOKEN).await;
    let github = Github::new(&fake.api, TOKEN.into()).expect("a client");
    (fake, github)
}

fn sha(c: char) -> String {
    c.to_string().repeat(40)
}

#[test]
fn a_token_goes_only_to_https_or_this_mac() {
    for refused in [
        "http://api.example.com",
        "http://10.0.0.2:8080",
        "ftp://x",
        "api.github.com",
    ] {
        let made = Github::new(refused, TOKEN.into());
        assert_eq!(made.err(), Some(GithubError::Address), "{refused}");
    }
    for taken in [
        "https://api.github.com",
        "http://127.0.0.1:9",
        "http://localhost:9",
    ] {
        assert!(Github::new(taken, TOKEN.into()).is_ok(), "{taken}");
    }
}

#[tokio::test]
async fn the_token_is_checked_against_the_repository() {
    let (fake, github) = fake().await;
    assert_eq!(github.check(&repo()).await, Ok("main".into()));
    let wrong = Github::new(&fake.api, "ghp_wrong".into()).expect("a client");
    assert_eq!(wrong.check(&repo()).await, Err(GithubError::Refused));
    let other = Repo::parse("acme/other").expect("a repo");
    assert_eq!(github.check(&other).await, Err(GithubError::NotFound));
    assert!(fake.got().iter().all(|got| got.method == "GET"));
}

#[tokio::test]
async fn a_look_finds_only_what_changed_since_the_last() {
    let (fake, github) = fake().await;
    let one = fake.add_pull("fix-login", &sha('a'), "dana", "Fix login");
    let two = fake.add_pull("csv", &sha('b'), "lee", "CSV export");
    let first = github
        .look(&repo(), &Seen::default())
        .await
        .expect("a look");
    let numbers = |looked: &Looked| looked.changed.iter().map(|p| p.number).collect::<Vec<_>>();
    assert_eq!(numbers(&first), [two, one]);

    let again = github.look(&repo(), &first.seen).await.expect("a look");
    assert_eq!(numbers(&again), Vec::<u64>::new());
    assert_eq!(again.seen, first.seen);
    let tagged = fake.got().last().cloned().expect("a request");
    assert_eq!(
        tagged.if_none_match, first.seen.etag,
        "GitHub's tag is sent"
    );

    // The newest seen before is listed again: it may have changed in the
    // same second.
    fake.push(one, &sha('c'));
    let later = github.look(&repo(), &first.seen).await.expect("a look");
    assert_eq!(numbers(&later), [one, two]);
    assert_eq!(later.changed[0].head.sha, sha('c'));
}

#[tokio::test]
async fn a_look_reads_pages_until_one_is_no_newer_and_no_more() {
    let (fake, github) = fake().await;
    for n in 0..250 {
        fake.add_pull(&format!("b{n}"), &sha('a'), "dana", "A change");
    }
    let first = github
        .look(&repo(), &Seen::default())
        .await
        .expect("a look");
    assert_eq!(first.changed.len(), 250);
    let pages = fake
        .got()
        .iter()
        .filter(|g| g.target.contains("/pulls?"))
        .count();
    assert_eq!(pages, 3, "the last page is short");

    fake.add_pull("new", &sha('a'), "dana", "One more");
    let before = fake.got().len();
    let later = github.look(&repo(), &first.seen).await.expect("a look");
    assert_eq!(
        later.changed.len(),
        2,
        "the new one, and the newest seen before"
    );
    assert_eq!(
        fake.got().len() - before,
        1,
        "the first page held one it had seen"
    );

    for n in 0..1200 {
        fake.add_pull(&format!("c{n}"), &sha('a'), "dana", "A change");
    }
    let before = fake.got().len();
    let most = github.look(&repo(), &later.seen).await.expect("a look");
    assert_eq!(fake.got().len() - before, MAX_PAGES as usize);
    assert_eq!(most.changed.len(), MAX_PAGES as usize * PER_PAGE as usize);
}

#[tokio::test]
async fn opening_twice_opens_one() {
    let (fake, github) = fake().await;
    let opened = github
        .open(&repo(), "forge/fix-1", "main", "Fix", "Why")
        .await
        .expect("opened");
    let again = github
        .open(&repo(), "forge/fix-1", "main", "Fix", "Why")
        .await
        .expect("found");
    assert_eq!(opened.number, again.number);
    let posts = fake.got().iter().filter(|g| g.method == "POST").count();
    assert_eq!(posts, 1);

    // Opened by hand between Forge's look and its ask.
    fake.answer_next(Canned {
        status: 200,
        headers: Vec::new(),
        body: "[]".into(),
    });
    fake.add_pull("forge/fix-2", &sha('d'), "dana", "By hand");
    let raced = github
        .open(&repo(), "forge/fix-2", "main", "Fix", "Why")
        .await
        .expect("found after GitHub refused a second");
    assert_eq!(raced.title, "By hand");
}

#[tokio::test]
async fn the_checks_waited_for_are_those_required() {
    let (fake, github) = fake().await;
    let at = sha('e');
    fake.check(&at, "test", Some("success"));
    fake.check(&at, "lint", Some("failure"));
    fake.status(&at, "ci/deploy-preview", "pending");
    let all = github.checks(&repo(), "main", &at).await.expect("checks");
    assert_eq!(all.passed, ["test"]);
    assert_eq!(all.failed, ["lint"]);
    assert_eq!(all.waiting, ["ci/deploy-preview"]);

    fake.require(&["test", "build"]);
    let required = github.checks(&repo(), "main", &at).await.expect("checks");
    assert_eq!(required.passed, ["test"]);
    assert!(required.failed.is_empty(), "lint isn't required");
    assert_eq!(required.waiting, ["build"], "one not started is waited for");
}

fn answer(status: u16, body: &serde_json::Value) -> Canned {
    Canned {
        status,
        headers: Vec::new(),
        body: body.to_string(),
    }
}

/// A commit's checks as GitHub lists them, each finished.
fn check_runs<'a>(each: impl IntoIterator<Item = (&'a str, &'a str)>) -> Canned {
    let run = |(name, conclusion): (&str, &str)| json!({ "name": name, "status": "completed", "conclusion": conclusion });
    let each: Vec<_> = each.into_iter().map(run).collect();
    answer(200, &json!({ "check_runs": each }))
}

/// Two workflows with a job of one name give two checks of it, and a check
/// and a status may share one: it passed only if each did.
#[tokio::test]
async fn checks_of_one_name_pass_only_together() {
    let (fake, github) = fake().await;
    let at = sha('e');
    fake.status(&at, "test", "pending");
    for order in [["success", "failure"], ["failure", "success"]] {
        fake.answer_next(answer(404, &json!({})));
        let builds = order.map(|conclusion| ("build", conclusion));
        fake.answer_next(check_runs(builds.into_iter().chain([("test", "success")])));
        let checks = github.checks(&repo(), "main", &at).await.expect("checks");
        assert_eq!(checks.failed, ["build"], "{order:?}");
        assert_eq!(checks.waiting, ["test"]);
        assert_eq!(checks.passed, Vec::<String>::new());
    }
}

/// GitHub gives a commit's checks a hundred at a time: one that failed may
/// be on any page. More than Forge reads are never taken as passed.
#[tokio::test]
async fn checks_are_read_to_the_last_page() {
    let (fake, github) = fake().await;
    let names: Vec<String> = (0..PER_PAGE).map(|n| format!("t{n}")).collect();
    let page = || check_runs(names.iter().map(|name| (name.as_str(), "success")));
    fake.answer_next(answer(404, &json!({})));
    fake.answer_next(page());
    fake.answer_next(check_runs([("last", "failure")]));
    let checks = github.checks(&repo(), "main", &sha('e')).await;
    let checks = checks.expect("checks");
    assert_eq!(checks.failed, ["last"]);
    assert_eq!(checks.passed, names);

    fake.answer_next(answer(404, &json!({})));
    for _ in 1..=MAX_PAGES {
        fake.answer_next(page());
    }
    let more = github.checks(&repo(), "main", &sha('e')).await;
    assert_eq!(more, Err(GithubError::TooLong));
}

#[tokio::test]
async fn a_merge_is_of_the_commit_checked_only() {
    let (fake, github) = fake().await;
    let number = fake.add_pull("forge/fix-1", &sha('a'), "forge", "Fix");
    fake.push(number, &sha('b'));
    assert_eq!(
        github.merge(&repo(), number, &sha('a')).await,
        Err(GithubError::Moved)
    );
    assert!(fake.merged().is_empty());
    github
        .merge(&repo(), number, &sha('b'))
        .await
        .expect("merged");
    assert_eq!(fake.merged(), [(number, sha('b'))]);
}

#[tokio::test]
async fn what_isnt_a_full_sha_goes_into_no_address() {
    let (fake, github) = fake().await;
    for wrong in [
        "abc",
        "../../../user",
        &"A".repeat(40),
        &format!("{}?x=1", sha('a')),
    ] {
        assert!(github.merge(&repo(), 1, wrong).await.is_err(), "{wrong}");
        assert!(
            github.checks(&repo(), "main", wrong).await.is_err(),
            "{wrong}"
        );
    }
    assert!(fake.got().is_empty());
}

#[tokio::test]
async fn what_github_says_keeps_no_token_and_is_cut_short() {
    let (fake, github) = fake().await;
    let long = "x".repeat(5000);
    fake.answer_next(Canned {
        status: 500,
        headers: Vec::new(),
        body: format!("{{\"message\":\"bad {TOKEN}\\n\\u001b[2J {long}\"}}"),
    });
    let Err(GithubError::Said { status, said }) = github.check(&repo()).await else {
        panic!("a failure");
    };
    assert_eq!(status, 500);
    assert!(!said.contains(TOKEN), "{said}");
    assert!(said.contains("[redacted]"), "{said}");
    assert!(!said.contains('\n'), "one line");
    assert!(!said.contains('\u{1b}'), "no escapes");
    assert!(said.chars().count() <= 301, "{}", said.len());
}

/// A default branch whose name would write to your terminal isn't taken.
#[tokio::test]
async fn a_branch_name_that_would_steer_a_terminal_isnt_taken() {
    let (fake, github) = fake().await;
    for name in ["main\\u009b2J", "main\\u001b[2J", "a\\nb"] {
        fake.answer_next(Canned {
            status: 200,
            headers: Vec::new(),
            body: format!("{{\"default_branch\":\"{name}\"}}"),
        });
        let checked = github.check(&repo()).await;
        assert!(
            matches!(checked, Err(GithubError::Unreadable(_))),
            "{name}: {checked:?}"
        );
    }
}

#[tokio::test]
async fn a_long_answer_isnt_read_on() {
    let (fake, github) = fake().await;
    fake.answer_next(Canned {
        status: 200,
        headers: Vec::new(),
        body: format!("\"{}\"", "x".repeat(9 << 20)),
    });
    assert_eq!(github.check(&repo()).await, Err(GithubError::TooLong));
}

#[tokio::test]
async fn a_limit_says_how_long_to_wait() {
    let (fake, github) = fake().await;
    fake.answer_next(Canned {
        status: 429,
        headers: vec![("Retry-After".into(), "7".into())],
        body: "{}".into(),
    });
    assert_eq!(
        github.check(&repo()).await,
        Err(GithubError::Limited(Duration::from_secs(7)))
    );
    let reset = jiff::Timestamp::now().as_second() + 120;
    fake.answer_next(Canned {
        status: 403,
        headers: vec![
            ("X-RateLimit-Remaining".into(), "0".into()),
            ("X-RateLimit-Reset".into(), reset.to_string()),
        ],
        body: "{}".into(),
    });
    let Err(GithubError::Limited(wait)) = github.check(&repo()).await else {
        panic!("limited");
    };
    assert!((100..=121).contains(&wait.as_secs()), "{wait:?}");
    fake.answer_next(Canned {
        status: 403,
        headers: Vec::new(),
        body: "{}".into(),
    });
    assert_eq!(github.check(&repo()).await, Err(GithubError::Refused));
}

#[tokio::test]
async fn a_redirect_elsewhere_takes_no_token_there() {
    let (fake, github) = fake().await;
    let elsewhere = FakeGithub::start("acme/shop", TOKEN).await;
    let to = &elsewhere.api;
    fake.answer_next(Canned {
        status: 302,
        headers: vec![("Location".into(), format!("{to}/repos/acme/shop"))],
        body: String::new(),
    });
    github.check(&repo()).await.expect_err("not sent on");
    assert!(elsewhere.got().is_empty(), "{:?}", elsewhere.got());
}
