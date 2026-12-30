//! Your yes brings a card's work into the branch it goes back to (spec
//! §10.1, ADR 46): merged and checked, one card at a time in the order of
//! your yeses, and with it the files of your checkout if that's on the
//! branch. What goes wrong is in [`crate::not_arriving`], what bots and
//! checks can't do in [`crate::arriving_limits`], and a forged killed in
//! between in `survives_kill/arriving.rs`.

use crate::card_work::{export, ready};
use crate::copies::{copy_of, developer_runs, folder_of, program};
use crate::harness::{
    Daemon, approvals, call, event, eventually, git, history, next_ask_of, post, qa_bot, resolve,
    writes,
};
use crate::move_cards::{card, yours};
use crate::routines::{commit, project};
use forge::Client;
use forge_llm::FakeTurn;
use forge_proto::{
    ApprovalInfo, ApprovalKind, Ask, CameIn, CardColumn, CardDetail, CardNews, ComesIn, ComingNow,
    DidntComeIn, DoneAsk, FolderInfo, GrantScope, Notification, Standing, YourFiles, method,
};
use serde_json::json;
use std::path::Path;
use tokio::sync::mpsc::UnboundedReceiver;

/// The folder `app`, a repository in which developer writes and runs its
/// scripts without asking, and what it takes to watch its cards.
pub struct Shop {
    pub d: Daemon,
    pub dir: tempfile::TempDir,
    pub client: Client,
    pub notes: UnboundedReceiver<Notification>,
}

impl Shop {
    pub async fn new(turns: impl IntoIterator<Item = FakeTurn>) -> Self {
        Self::with(turns, |_| {}).await
    }

    pub async fn with(
        turns: impl IntoIterator<Item = FakeTurn>,
        setup: impl FnOnce(&Path),
    ) -> Self {
        let d = Daemon::start_with(turns, |f| {
            developer_runs(&["./…", "./solve.sh", "true"])(f);
            setup(f);
        })
        .await;
        let dir = project();
        d.link(dir.path()).await;
        let (client, notes) = d.watcher().await;
        Self {
            d,
            dir,
            client,
            notes,
        }
    }

    pub fn at(&self) -> &Path {
        self.dir.path()
    }

    /// Have `checks` pass on a card's work before it comes in.
    pub async fn checks(&self, checks: &[&str]) {
        let params = json!({ "name": "app", "checks": checks });
        let _: FolderInfo = call(&self.client, method::FOLDER_CHANGE, params).await;
    }

    /// Card #1, "Export CSV", worked on by developer until it asks and its
    /// branch has the work.
    pub async fn finished(&mut self) -> ApprovalInfo {
        let card = export(&self.client).await;
        ready(&self.client, &card).await;
        let asked = self.asks().await;
        if let Some(branch) = &done_ask(&asked).branch {
            let new = format!("{}..{}", branch.onto, branch.name);
            eventually("the card's branch has its work", async || {
                let commits = git(self.at(), &["rev-list", &new]);
                (!commits.is_empty()).then_some(())
            })
            .await;
        }
        asked
    }

    /// The next ask whether a card is done. It's asked as the commit of the
    /// work is kept, before the card's branch has that: whoever looks at the
    /// branch waits for it, as [`Shop::finished`] and [`Shop::solved`] do.
    pub async fn asks(&mut self) -> ApprovalInfo {
        next_ask_of(&self.client, &mut self.notes, ApprovalKind::Done).await
    }

    /// Wait until card #1's branch has what `main` has, which its bot solved
    /// the conflicts with; the parents of the commit it's at then.
    pub async fn solved(&self) -> String {
        let main = self.main();
        eventually("the card's branch has main's commit", async || {
            let has = ["branch", "--list", "forge/card-1", "--contains", &main];
            (!git(self.at(), &has).is_empty()).then_some(())
        })
        .await;
        git(self.at(), &["log", "-1", "--format=%P", "forge/card-1"])
    }

    pub async fn yes(&self, asked: &ApprovalInfo) {
        let yes = resolve(&self.client, asked.id, GrantScope::Once, None).await;
        yes.expect("taken");
    }

    /// What Forge said last of card `number`'s work, once it's said more
    /// than `before` times.
    pub async fn news(&self, number: u64, before: usize) -> CardNews {
        eventually("what came of it", async || {
            let mut all = all_news(&self.client, number).await;
            (all.len() > before).then(|| all.pop()).flatten()
        })
        .await
    }

    /// Wait until card `number` is in, and return how.
    pub async fn in_now(&self, number: u64) -> CameIn {
        eventually("it comes in", async || {
            // What's yours to mend asks you and isn't said besides.
            for asked in approvals(&self.client).await {
                if let Ask::Done(done) = asked.ask
                    && done.card == number
                    && let Some(missed) = done.missed
                {
                    panic!("#{number} didn't come in: {missed:?}");
                }
            }
            match all_news(&self.client, number).await.pop()? {
                CardNews::CameIn(came) => Some(came),
                not => panic!("#{number} didn't come in: {not:?}"),
            }
        })
        .await
    }

    /// Why card `number` didn't come in the `nth` time, from 0 on.
    pub async fn not_in(&self, number: u64, nth: usize) -> DidntComeIn {
        match self.news(number, nth).await {
            CardNews::DidntComeIn(not) => not,
            other => panic!("#{number} wasn't kept out: {other:?}"),
        }
    }

    pub fn main(&self) -> String {
        git(self.at(), &["rev-parse", "main"])
    }

    /// The subjects of the commits `main` was moved to, the newest first.
    pub fn merged(&self) -> Vec<String> {
        let log = git(self.at(), &["log", "--first-parent", "--format=%s", "main"]);
        log.lines().map(String::from).collect()
    }

    pub fn status(&self) -> String {
        git(self.at(), &["status", "--porcelain"])
    }

    pub fn has(&self, file: &str) -> bool {
        self.at().join(file).exists()
    }
}

/// What Forge said on card `number` of its work.
async fn all_news(client: &Client, number: u64) -> Vec<CardNews> {
    let said = history(client, &format!("#{number}")).await;
    said.into_iter().filter_map(|m| m.news).collect()
}

pub fn done_ask(asked: &ApprovalInfo) -> &DoneAsk {
    match &asked.ask {
        Ask::Done(done) => done,
        other => panic!("not whether a card is done: {other:?}"),
    }
}

/// How a yes to `asked` would bring its work in.
pub fn way(asked: &ApprovalInfo) -> &ComesIn {
    let branch = done_ask(asked).branch.as_ref().expect("a branch");
    branch.comes_in.as_ref().expect("a way in")
}

/// What Forge does with card `number`'s work now.
pub async fn coming(client: &Client, number: u64) -> Option<ComingNow> {
    card(client, number).await.coming.map(|coming| coming.now)
}

/// One finished card, in one key: its work is on your branch and in your
/// checkout as a merge that says which card it is, tested, and the card
/// that waited for it starts from there.
#[tokio::test(flavor = "multi_thread")]
async fn a_yes_brings_the_work_in_and_then_the_card_is_done() {
    let mut shop = Shop::new([
        writes("src/csv.rs", "csv\n"),
        FakeTurn::text("Exported."),
        FakeTurn::call("", "read_file", &json!({ "path": "src/csv.rs" })),
        FakeTurn::text("It's there."),
    ])
    .await;
    program(shop.at(), "check.sh", "test -f src/csv.rs && echo fine");
    shop.checks(&["./check.sh"]).await;
    let more = json!({ "assignee": { "bot": "developer" }, "column": "ready" });
    let asked = shop.finished().await;
    let mut after = more.clone();
    after["blocked_by"] = json!([1]);
    yours(&shop.client, "Import CSV", after).await;
    let before = shop.main();
    // Made since, so it's asked anew with what a yes starts now.
    let refused = resolve(&shop.client, asked.id, GrantScope::Once, None).await;
    refused.expect_err("it's asked again");
    let asked = shop.asks().await;
    let done = done_ask(&asked);
    let files = done.branch.as_ref().and_then(|b| b.files.as_ref());
    let files = files.expect("its files").iter();
    let files: Vec<_> = files.map(|f| (f.file.path.as_str(), f.both)).collect();
    assert_eq!(files, [("src/csv.rs", false)]);
    let folder = shop.at().canonicalize().expect("a path");
    let folder = folder.display().to_string();
    let expected = ComesIn {
        checks: vec!["./check.sh".into()],
        after: None,
        ahead: 0,
        folder: folder.clone(),
        yours: YourFiles::Along,
        in_the_way: Vec::new(),
        gone: false,
        unlinked: false,
    };
    assert_eq!(way(&asked), &expected);
    assert_eq!(shop.main(), before, "nothing comes in before your yes");

    shop.yes(&asked).await;
    let came = shop.in_now(1).await;
    let expected = CameIn {
        onto: "main".into(),
        merge: Some(shop.main()),
        checks: vec!["./check.sh".into()],
        folder,
        files: YourFiles::Along,
    };
    assert_eq!(came, expected);
    assert_eq!(card(&shop.client, 1).await.column, CardColumn::Done);
    assert!(shop.has("src/csv.rs"));
    assert_eq!(shop.status(), "");
    let merge = git(shop.at(), &["log", "-1", "--format=%an|%s|%P", "main"]);
    let [by, says, parents] = merge.split('|').collect::<Vec<_>>()[..] else {
        panic!("{merge}");
    };
    assert_eq!((by, says), ("forge", "Export CSV"));
    assert_eq!(parents.split(' ').next(), Some(before.as_str()));
    event(&mut shop.notes, "run.completed", "run:2").await;
    let read = crate::harness::last_results(&shop.d);
    assert!(read.iter().any(|r| r.contains("csv")), "{read:?}");

    // Its copy goes, and its branch with it.
    eventually("the branch goes", async || {
        let left = git(shop.at(), &["branch", "--list", "forge/card-1"]);
        left.is_empty().then_some(())
    })
    .await;
    let shown: CardDetail = call(&shop.client, method::CARD_SHOW, json!({ "number": 1 })).await;
    let Some(forge_proto::CardWorks::Copy(copy)) = shown.works else {
        panic!("{:?}", shown.works);
    };
    assert_eq!((copy.is_in, copy.merged), (true, came.merge));
}

/// A card that came in once goes on, and then you put it in Done yourself:
/// your yes was to what came in, so its branch keeps what's new.
#[tokio::test(flavor = "multi_thread")]
async fn work_after_your_yes_stays_on_the_branch_if_you_move_the_card_to_done() {
    let mut shop = Shop::new([
        writes("src/csv.rs", "csv\n"),
        FakeTurn::text("Exported."),
        writes("src/dates.rs", "dates\n"),
        FakeTurn::text("With dates."),
        FakeTurn::text("Nothing more to do."),
    ])
    .await;
    let asked = shop.finished().await;
    shop.yes(&asked).await;
    shop.in_now(1).await;
    let branch = async || git(shop.at(), &["branch", "--list", "forge/card-1"]);
    eventually("the branch goes", async || {
        branch().await.is_empty().then_some(())
    })
    .await;

    let done = card(&shop.client, 1).await;
    ready(&shop.client, &done).await;
    shop.asks().await;
    let goes_on = card(&shop.client, 1).await;
    let to = json!({ "number": 1, "version": goes_on.version, "column": "done" });
    let _: forge_proto::CardInfo = call(&shop.client, method::CARD_MOVE, to).await;
    eventually("its copy goes", async || {
        let copy = copy_of(&shop.client, 1).await;
        copy.folder.is_none().then_some(())
    })
    .await;
    // The next run's copy is made once the last one and its branch are dealt
    // with, and from that branch.
    let done = card(&shop.client, 1).await;
    ready(&shop.client, &done).await;
    event(&mut shop.notes, "run.completed", "run:3").await;
    let files = git(
        shop.at(),
        &["ls-tree", "-r", "--name-only", "forge/card-1", "src/"],
    );
    assert_eq!(files, "src/csv.rs\nsrc/dates.rs\nsrc/lib.rs");
    assert!(!shop.has("src/dates.rs"), "you never said yes to it");
}

/// A card that changed no file, and one of a folder without a check.
#[tokio::test(flavor = "multi_thread")]
async fn a_card_with_nothing_to_bring_in_is_done_at_once_and_one_without_a_check_untested() {
    let mut shop = Shop::new([
        FakeTurn::text("It's 42."),
        writes("src/csv.rs", "csv\n"),
        FakeTurn::text("Exported."),
    ])
    .await;
    let main = shop.main();
    let asked = shop.finished().await;
    assert_eq!(done_ask(&asked).branch, None);
    shop.yes(&asked).await;
    assert_eq!(card(&shop.client, 1).await.column, CardColumn::Done);
    assert_eq!(shop.main(), main);

    let for_developer = json!({ "assignee": { "bot": "developer" }, "column": "ready" });
    yours(&shop.client, "Import CSV", for_developer).await;
    let asked = shop.asks().await;
    assert_eq!(way(&asked).checks, [""; 0]);
    shop.yes(&asked).await;
    let came = shop.in_now(2).await;
    assert_eq!((came.checks, came.files), (vec![], YourFiles::Along));
}

/// Two yeses at once come in one after the other, in that order, and the
/// second is merged with and checked on the first.
#[tokio::test(flavor = "multi_thread")]
async fn cards_come_in_one_at_a_time_in_the_order_of_your_yeses() {
    let mut shop = Shop::with(
        [
            writes("src/a.rs", "a\n"),
            FakeTurn::text("One."),
            writes("src/b.rs", "b\n"),
            FakeTurn::text("Two."),
        ],
        |_| {},
    )
    .await;
    // The second waits until the test lets the first go on.
    let (gate, log) = (
        shop.d.home.path().join("gate"),
        shop.d.home.path().join("log"),
    );
    let lines = format!(
        "echo $(ls src) >> {}\nwhile [ ! -e {} ]; do sleep 0.05; done",
        log.display(),
        gate.display()
    );
    program(shop.at(), "check.sh", &lines);
    shop.checks(&["./check.sh"]).await;
    let first = shop.finished().await;
    let for_developer = json!({ "assignee": { "bot": "developer" }, "column": "ready" });
    yours(&shop.client, "Import CSV", for_developer).await;
    let second = shop.asks().await;
    let was = shop.main();
    shop.yes(&second).await;
    let again = crate::harness::approval(&shop.client, first.id).await;
    assert_eq!(way(&again).after, Some(2), "it says what's before it");
    shop.yes(&first).await;
    let checks = ComingNow::Checking("./check.sh".into());
    eventually("#2 is checked", async || {
        (coming(&shop.client, 2).await == Some(checks.clone())).then_some(())
    })
    .await;
    assert_eq!(coming(&shop.client, 1).await, Some(ComingNow::After(2)));
    for number in [1, 2] {
        let column = card(&shop.client, number).await.column;
        assert_eq!(column, CardColumn::InProgress, "#{number}");
    }
    assert_eq!((shop.main(), shop.status()), (was, String::new()));

    std::fs::write(&gate, "").expect("open");
    shop.in_now(2).await;
    shop.in_now(1).await;
    let checked = std::fs::read_to_string(&log).expect("both were checked");
    assert_eq!(checked, "b.rs lib.rs\na.rs b.rs lib.rs\n");
    assert_eq!(shop.merged()[..2], ["Export CSV", "Import CSV"]);
    assert!(shop.has("src/a.rs") && shop.has("src/b.rs"));
    assert_eq!(shop.status(), "");
}

/// Your branch moves while the merge is checked: it's merged anew with
/// what you committed, checked again, and nothing of yours is lost.
#[tokio::test(flavor = "multi_thread")]
async fn a_branch_that_moves_meanwhile_is_merged_again() {
    let mut shop = Shop::new([writes("src/csv.rs", "csv\n"), FakeTurn::text("Exported.")]).await;
    let counts = shop.d.home.path().join("counts");
    // You commit as the first check runs.
    let lines = format!(
        "echo x >> {counts}\n[ $(wc -l < {counts}) -gt 1 ] || (cd {dir} && echo yours > yours.txt \
         && git add yours.txt && git -c user.name=a -c user.email=a@a commit -qm yours)",
        counts = counts.display(),
        dir = shop.at().display()
    );
    program(shop.at(), "check.sh", &lines);
    shop.checks(&["./check.sh"]).await;
    let asked = shop.finished().await;
    shop.yes(&asked).await;
    shop.in_now(1).await;
    assert_eq!(shop.merged()[..2], ["Export CSV", "yours"]);
    let checked = std::fs::read_to_string(&counts).expect("it's counted");
    assert_eq!(checked.lines().count(), 2, "what's in was checked");
    assert!(shop.has("yours.txt") && shop.has("src/csv.rs"));
    assert_eq!(shop.status(), "");
}

/// On another branch, or on none, your files stay as they are, changed
/// ones too, and the work is on the branch it goes back to.
#[tokio::test(flavor = "multi_thread")]
async fn a_checkout_thats_elsewhere_stays_as_it_is() {
    for (args, files) in [
        (
            &["checkout", "-q", "-b", "fix-login"][..],
            YourFiles::OnBranch("fix-login".into()),
        ),
        (&["checkout", "-q", "--detach"], YourFiles::OnNone),
    ] {
        let mut shop =
            Shop::new([writes("src/csv.rs", "csv\n"), FakeTurn::text("Exported.")]).await;
        let asked = shop.finished().await;
        git(shop.at(), args);
        forge_testkit::write(shop.at(), "src/csv.rs", "yours\n");
        let was = (shop.status(), git(shop.at(), &["rev-parse", "HEAD"]));
        let asked = crate::harness::approval(&shop.client, asked.id).await;
        assert_eq!(
            (&way(&asked).yours, &*way(&asked).in_the_way),
            (&files, &[][..])
        );
        shop.yes(&asked).await;
        assert_eq!(shop.in_now(1).await.files, files);
        let now = (shop.status(), git(shop.at(), &["rev-parse", "HEAD"]));
        assert_eq!(now, was);
        let text = std::fs::read_to_string(shop.at().join("src/csv.rs"));
        assert_eq!(text.expect("yours"), "yours\n");
        let there = git(shop.at(), &["show", "main:src/csv.rs"]);
        assert_eq!(there, "csv");
    }
}

/// While it comes in, the board of its project and the one of all say the
/// same of your files: that they stay.
#[tokio::test(flavor = "multi_thread")]
async fn every_board_says_what_becomes_of_your_files() {
    let mut shop = Shop::new([writes("src/csv.rs", "csv\n"), FakeTurn::text("Exported.")]).await;
    let gate = shop.d.home.path().join("gate");
    let lines = format!("while [ ! -e {} ]; do sleep 0.05; done", gate.display());
    program(shop.at(), "check.sh", &lines);
    shop.checks(&["./check.sh"]).await;
    let asked = shop.finished().await;
    git(shop.at(), &["checkout", "-q", "-b", "fix-login"]);
    shop.yes(&asked).await;
    let checks = ComingNow::Checking("./check.sh".into());
    eventually("it's checked", async || {
        (coming(&shop.client, 1).await == Some(checks.clone())).then_some(())
    })
    .await;
    for project in [json!({}), json!({ "project": "all" })] {
        let shown = call(&shop.client, method::BOARD_SHOW, project.clone()).await;
        let shown: forge_proto::BoardInfo = shown;
        assert_eq!(shown.cards[0].standing, Some(Standing::ComingIn));
        let coming = shown.cards[0].coming.as_ref().expect("it comes in");
        let stays = YourFiles::OnBranch("fix-login".into());
        assert_eq!(coming.files, stays, "{project}");
    }
    std::fs::write(&gate, "").expect("open");
    shop.in_now(1).await;
}

/// What you changed and it doesn't stays changed, staged or not.
#[tokio::test(flavor = "multi_thread")]
async fn a_file_you_changed_that_isnt_in_the_way_stays_changed() {
    let mut shop = Shop::new([writes("src/csv.rs", "csv\n"), FakeTurn::text("Exported.")]).await;
    commit(shop.at(), "a.txt", "a\n");
    let asked = shop.finished().await;
    forge_testkit::write(shop.at(), "src/lib.rs", "fn yours() {}\n");
    forge_testkit::write(shop.at(), "a.txt", "yours\n");
    forge_testkit::write(shop.at(), "new.txt", "yours\n");
    git(shop.at(), &["add", "a.txt"]);
    let was = shop.status();
    shop.yes(&asked).await;
    assert_eq!(shop.in_now(1).await.files, YourFiles::Along);
    assert_eq!(shop.status(), was);
    assert!(shop.has("src/csv.rs"));
}

/// A bot you asked on the card works in its copy: the merge waits for it,
/// says so, and brings in only what you said yes to.
#[tokio::test(flavor = "multi_thread")]
async fn a_card_comes_in_once_nothing_works_in_its_copy() {
    let mut shop = Shop::with(
        [
            writes("src/csv.rs", "csv\n"),
            FakeTurn::text("Exported."),
            writes("src/more.rs", "more\n"),
            FakeTurn::text("More."),
            crate::harness::command("true qa"),
            FakeTurn::text("It's fine."),
        ],
        qa_bot,
    )
    .await;
    let gate = shop.d.home.path().join("gate");
    let lines = format!("while [ ! -e {} ]; do sleep 0.05; done", gate.display());
    program(shop.at(), "check.sh", &lines);
    shop.checks(&["./check.sh"]).await;
    let asked = shop.finished().await;
    // Another card holds it up, for you to ask qa after your yes.
    let for_developer = json!({ "assignee": { "bot": "developer" }, "column": "ready" });
    yours(&shop.client, "Import CSV", for_developer).await;
    let other = shop.asks().await;
    shop.yes(&other).await;
    shop.yes(&asked).await;
    post(&shop.client, "#1", "@qa is it right?").await;
    let ask = next_ask_of(&shop.client, &mut shop.notes, ApprovalKind::Permission).await;
    std::fs::write(&gate, "").expect("open");
    shop.in_now(2).await;
    let waits = ComingNow::Once {
        bots: vec!["qa".into()],
        asks: true,
    };
    // Long enough for a merge that doesn't wait to be in.
    let main = shop.main();
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    assert_eq!(coming(&shop.client, 1).await, Some(waits));
    assert_eq!(shop.main(), main);
    let no = resolve(&shop.client, ask.id, GrantScope::Deny, None).await;
    no.expect("taken");
    assert!(
        shop.in_now(1)
            .await
            .merge
            .is_some_and(|merge| merge != main)
    );
}

/// While a check has the copy, its files aren't the card's work: a bot you
/// ask on the card then starts after it, in the copy as its branch has it.
#[tokio::test(flavor = "multi_thread")]
async fn a_bot_asked_while_a_check_runs_starts_after_it() {
    let turns = [
        writes("src/csv.rs", "csv\n"),
        FakeTurn::text("Exported."),
        FakeTurn::call("", "list_files", &json!({ "path": "." })),
        FakeTurn::text("It's fine."),
    ];
    let reads = |f: &Path| {
        qa_bot(f);
        crate::harness::file_permissions(f, "qa", "read = \"always\"");
    };
    let mut shop = Shop::with(turns, reads).await;
    let gate = shop.d.home.path().join("gate");
    let lines = format!(
        "while [ ! -e {} ]; do sleep 0.05; done\necho x > left.txt",
        gate.display()
    );
    program(shop.at(), "check.sh", &lines);
    shop.checks(&["./check.sh"]).await;
    let asked = shop.finished().await;
    // Only the merge has it, and the copy while that's checked.
    commit(shop.at(), "yours.txt", "yours\n");
    shop.yes(&asked).await;
    let at = folder_of(&shop.client, 1).await;
    eventually("the merge is in the copy", async || {
        at.join("yours.txt").exists().then_some(())
    })
    .await;
    post(&shop.client, "#1", "@qa is it right?").await;
    // Long enough for a run that doesn't wait to have asked the model.
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    assert_eq!(shop.d.fake.requests().len(), 2, "qa hasn't begun");
    std::fs::write(&gate, "").expect("open");
    shop.in_now(1).await;
    let listed = crate::harness::all_results(&shop.d);
    let listed = listed.last().expect("what qa saw");
    assert!(listed.contains("check.sh"), "{listed}");
    assert!(!listed.contains("yours.txt"), "{listed}");
    assert!(!listed.contains("left.txt"), "{listed}");
}

/// You take your yes back while a check runs, or while the card waits its
/// turn: the check ends, nothing came in, and you're asked again.
#[tokio::test(flavor = "multi_thread")]
async fn a_yes_can_be_taken_back_until_its_in() {
    let mut shop = Shop::new([
        writes("src/csv.rs", "csv\n"),
        FakeTurn::text("Exported."),
        writes("src/more.rs", "more\n"),
        FakeTurn::text("More."),
    ])
    .await;
    let pid = shop.d.home.path().join("pid");
    let lines = format!("echo $$ > {}\nexec sleep 600", pid.display());
    program(shop.at(), "check.sh", &lines);
    shop.checks(&["./check.sh"]).await;
    let asked = shop.finished().await;
    let was = shop.main();
    shop.yes(&asked).await;
    let runs = eventually("the check runs", async || {
        let pid = std::fs::read_to_string(&pid).ok()?;
        (!pid.trim().is_empty()).then(|| pid.trim().to_string())
    })
    .await;
    let one = json!({ "number": 1 });
    let back: forge_proto::CardInfo = call(&shop.client, method::CARD_TAKE_BACK, one.clone()).await;
    assert_eq!((back.coming, back.column), (None, CardColumn::InProgress));
    let asked = shop.asks().await;
    assert_eq!(done_ask(&asked).missed, None);
    eventually("the check ends", async || {
        (!crate::harness::alive(&runs)).then_some(())
    })
    .await;
    let twice = crate::harness::refusal(&shop.client, method::CARD_TAKE_BACK, one).await;
    assert_eq!(twice.0, forge_proto::code::CONFLICT, "{}", twice.1);
    assert_eq!(shop.main(), was);

    // Its copy is the card's work again before a bot works on in it.
    post(&shop.client, "#1", "@developer and more").await;
    shop.asks().await;
    let at = folder_of(&shop.client, 1).await;
    assert_eq!(git(&at, &["branch", "--show-current"]), "forge/card-1");
    let copy = copy_of(&shop.client, 1).await;
    assert_eq!(copy.changed.map(|changed| changed.files), Some(2));
}
