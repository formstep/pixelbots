//! forged killed while a card's copy of the repository is made, while what
//! a run left in it is committed, and while it's removed (spec §7.1). Each
//! time, once it's back, the card's work goes on in one whole copy, and is
//! on the card's branch once.

use super::chaos::factory_and_program;
use super::workflow_chaos::{git, the_project};
use super::{Forged, WAIT, event, register_and_link, scripted_model, subscribe};
use forge_llm::FakeTurn;
use forge_proto::{ApprovalInfo, CardDetail, CardInfo, RunParams, RunStatus, RunSummary, method};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::time::timeout;

const BRANCH: &str = "forge/card-1";

/// How many files the project has, so its copy takes a while.
const FILES: usize = 3000;

/// A forged with card #1 on developer, whose run leaves a mark in
/// `marks.txt`, in a project with a lot of files.
pub struct Card {
    pub home: tempfile::TempDir,
    _factory: tempfile::TempDir,
    pub project: tempfile::TempDir,
    /// The commit the project is at.
    base: String,
    socket: String,
    pub forged: Forged,
}

impl Card {
    pub async fn new() -> Self {
        let home = tempfile::tempdir().expect("a home");
        let factory = factory_and_program();
        let mark = |mark: &str| {
            let command = json!({ "command": format!("./add.sh {mark}") });
            FakeTurn::call("", "run_command", &command)
        };
        let done = || FakeTurn::text("Done.");
        let (_fake, socket) = scripted_model(
            home.path(),
            vec![mark("w0"), done(), done(), done(), done()],
        );
        let forged = Forged::start_with(home.path(), &[("FORGE_FAKE_MODEL", &socket)]).await;
        let you = forged.client().await;
        let project = register_and_link(&you, factory.path()).await;
        for n in 0..FILES {
            let path = format!("src/{}/{n}.txt", n % 30);
            forge_testkit::write(project.path(), &path, "a line\n");
        }
        forge_testkit::write(project.path(), "ignored/dep.txt", "dep\n");
        the_project(project.path());
        let bring = json!({ "name": "app", "bring": ["ignored"] });
        let _: Value = you
            .call(method::FOLDER_CHANGE, bring)
            .await
            .expect("changed");
        Self {
            base: git(project.path(), &["rev-parse", "HEAD"]),
            home,
            _factory: factory,
            project,
            socket,
            forged,
        }
    }

    /// Make the card, in Ready, so its bot starts on it.
    pub async fn begin(&self) {
        let card = json!({
            "title": "Export CSV", "column": "ready", "assignee": { "bot": "developer" },
        });
        let you = self.forged.client().await;
        let made = you.call::<_, CardInfo>(method::CARD_CREATE, card).await;
        made.expect("a card");
    }

    /// forged is killed, `look` sees what it left, and it's started again.
    pub async fn killed(self, look: impl FnOnce()) -> Self {
        self.forged.kill();
        look();
        let vars = [("FORGE_FAKE_MODEL", self.socket.as_str())];
        let forged = Forged::start_with(self.home.path(), &vars).await;
        Self { forged, ..self }
    }

    /// The copy's folder, there or not.
    fn copy(&self) -> PathBuf {
        let factories = self.home.path().join("factories");
        let mut each = std::fs::read_dir(factories).expect("the factories");
        let factory = each.next().expect("one").expect("its folder");
        factory.path().join("worktrees/card-1")
    }

    /// What the repository keeps of the copy.
    fn record(&self) -> PathBuf {
        self.project.path().join(".git/worktrees/card-1")
    }

    fn tip(&self) -> PathBuf {
        self.project.path().join(".git/refs/heads").join(BRANCH)
    }

    /// Wait until you're asked whether the card is done, and resume its run
    /// if the kill interrupted it; the ask.
    async fn asked(&self) -> ApprovalInfo {
        let you = self.forged.client().await;
        timeout(WAIT, async {
            loop {
                let list = json!({ "limit": 9 });
                let asks = you.call::<_, Vec<ApprovalInfo>>(method::APPROVAL_LIST, list);
                if let Some(ask) = asks.await.expect("the asks").pop() {
                    return ask;
                }
                let list = json!({ "limit": 9 });
                let runs = you.call::<_, Vec<RunSummary>>(method::RUN_LIST, list);
                for run in runs.await.expect("the runs") {
                    assert_ne!(run.status, RunStatus::Failed, "{run:?}");
                    if run.status == RunStatus::Interrupted {
                        let run = RunParams {
                            factory: None,
                            run: run.number,
                        };
                        let _: RunSummary =
                            you.call(method::RUN_RESUME, run).await.expect("resumed");
                    }
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .expect("it's asked whether the card is done")
    }

    pub async fn say_done(&self) {
        let ask = self.asked().await;
        let yes = json!({ "id": ask.id, "answer": "once" });
        let you = self.forged.client().await;
        let _: Value = you.call(method::APPROVAL_RESOLVE, yes).await.expect("done");
    }

    pub async fn shown(&self) -> CardInfo {
        let you = self.forged.client().await;
        let shown = you.call::<_, CardDetail>(method::CARD_SHOW, json!({ "number": 1 }));
        shown.await.expect("the card").card
    }

    /// Move the card yourself: into Done that merges nothing.
    async fn put_in(&self, column: &str) {
        let version = self.shown().await.version;
        let to = json!({ "number": 1, "version": version, "column": column });
        let you = self.forged.client().await;
        let _: CardInfo = you.call(method::CARD_MOVE, to).await.expect("moved");
    }

    /// The card's work is on its branch once, all of it, in the one copy,
    /// which has every file of the branch and what's brought along.
    async fn is_whole(&self, said: &str) {
        let project = self.project.path();
        until(said, || {
            git(project, &["log", "--format=%s", &self.since()]) == "Export CSV"
        })
        .await;
        let marks = git(project, &["show", &format!("{BRANCH}:marks.txt")]);
        assert_eq!(marks, "w0", "{said}");
        let copy = self.copy();
        assert_eq!(git(&copy, &["status", "--porcelain"]), "", "{said}");
        assert_eq!(git(&copy, &["branch", "--show-current"]), BRANCH, "{said}");
        assert!(copy.join("ignored/dep.txt").exists(), "{said}");
        let listed = git(project, &["worktree", "list"]);
        assert_eq!(listed.lines().count(), 2, "{said}: {listed}");
        assert_eq!(git(project, &["status", "--porcelain"]), "", "{said}");
        assert_eq!(git(project, &["rev-parse", "main"]), self.base, "{said}");
    }

    fn since(&self) -> String {
        format!("{}..{BRANCH}", self.base)
    }
}

/// Wait until `there`, looked at so often that a kill can follow at once.
pub async fn until(what: &str, there: impl Fn() -> bool) {
    timeout(WAIT, async {
        while !there() {
            tokio::time::sleep(Duration::from_micros(300)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("{what}: it never came to that"));
}

/// How many of the project's files are in the folder `copy`.
fn files(copy: &Path) -> usize {
    let folders = (0..30).filter_map(|n| std::fs::read_dir(copy.join(format!("src/{n}"))).ok());
    folders.map(Iterator::count).sum()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_copy_whose_making_a_kill_cut_off_is_made_whole() {
    let mut half = 0;
    for point in ["its record", "some files", "all files", "what it brings"] {
        let card = Card::new().await;
        card.begin().await;
        let (record, copy) = (card.record(), card.copy());
        until(point, || match point {
            "its record" => record.exists(),
            "some files" => files(&copy) > 0,
            "all files" => files(&copy) == FILES,
            _ => copy.join("ignored").exists(),
        })
        .await;
        let card = card.killed(|| half += usize::from(files(&copy) < FILES));
        let card = card.await;
        card.asked().await;
        card.is_whole(point).await;
    }
    assert!(half > 0, "one was cut off half made at least");
}

#[tokio::test(flavor = "multi_thread")]
async fn work_whose_commit_a_kill_cut_off_is_on_the_branch_once() {
    let mut before = 0;
    for point in ["staged", "completed", "landed"] {
        let card = Card::new().await;
        let mut you = card.forged.client().await;
        let mut notes = subscribe(&mut you).await;
        card.begin().await;
        let (index, tip) = (card.record().join("index"), card.tip());
        let base = card.base.clone();
        let landed = || std::fs::read_to_string(&tip).is_ok_and(|at| at.trim() != base);
        match point {
            "staged" => {
                let name = b"marks.txt";
                let has = |index: Vec<u8>| index.windows(name.len()).any(|at| at == name);
                until(point, || std::fs::read(&index).is_ok_and(has)).await;
            }
            "completed" => {
                event(&mut notes, "run.completed").await;
            }
            _ => until(point, landed).await,
        }
        let card = card.killed(|| before += usize::from(!landed())).await;
        card.asked().await;
        card.is_whole(point).await;
    }
    assert!(before > 0, "one was cut off before the branch had it");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_copy_whose_removal_a_kill_cut_off_goes_and_comes_back_whole() {
    let mut half = 0;
    for (point, swept) in [
        ("written down", true),
        ("some files", true),
        ("some files", false),
        ("its folder", true),
    ] {
        let card = Card::new().await;
        let mut you = card.forged.client().await;
        let mut notes = subscribe(&mut you).await;
        card.begin().await;
        card.asked().await;
        card.put_in("done").await;
        let copy = card.copy();
        match point {
            "written down" => {
                event(&mut notes, "card.copy_removed").await;
            }
            "some files" => until(point, || files(&copy) < FILES).await,
            _ => until(point, || !copy.exists()).await,
        }
        let card = card.killed(|| half += usize::from((1..FILES).contains(&files(&copy))));
        let card = card.await;
        if swept {
            until("what's left goes", || !copy.exists()).await;
            let marks = git(
                card.project.path(),
                &["show", &format!("{BRANCH}:marks.txt")],
            );
            assert_eq!(marks, "w0", "the branch stays");
        }

        // The card goes on, at once or later.
        card.put_in("ready").await;
        card.asked().await;
        card.is_whole(point).await;
    }
    assert!(half > 0, "one was cut off half removed at least");
}
