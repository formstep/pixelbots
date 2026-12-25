//! forged killed as a card's work comes in after your yes (spec §10.1),
//! after each step: once it's back it goes on without you, and your branch
//! and your files have the work once.

use super::WAIT;
use super::copies::{Card, until};
use super::workflow_chaos::git;
use forge_proto::{CardColumn, method};
use serde_json::{Value, json};
use std::path::Path;
use std::time::Duration;
use tokio::time::timeout;

/// How many files the card adds, so that bringing them into the checkout
/// takes a while.
const ADDED: usize = 2000;

/// The project's program as the card's bot runs it, and as the check, which
/// leaves a line in the file `ran` and takes a moment.
fn programs(project: &Path, ran: &Path) {
    let adds = format!(
        "#!/bin/sh\nmkdir -p new && i=0\n\
         while [ $i -lt {ADDED} ]; do echo x > new/$i.txt; i=$((i+1)); done\n"
    );
    let ran = ran.display();
    let check = format!("#!/bin/sh\necho x >> {ran}\nsleep 0.3\ntest -e new/0.txt\n");
    for (name, text) in [("add.sh", adds), ("check.sh", check)] {
        std::fs::write(project.join(name), text).expect("the program");
        let runs = std::os::unix::fs::PermissionsExt::from_mode(0o755);
        std::fs::set_permissions(project.join(name), runs).expect("it may run");
        git(project, &["add", name]);
    }
    git(project, &["commit", "-qm", "programs"]);
}

/// How many of the card's files are in your checkout.
fn along(project: &Path) -> usize {
    std::fs::read_dir(project.join("new")).map_or(0, Iterator::count)
}

async fn done(card: &Card, point: &str) {
    let is_done = async {
        while card.shown().await.column != CardColumn::Done {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    let ended = timeout(WAIT, is_done).await;
    ended.unwrap_or_else(|_| panic!("{point}: it never came in"));
}

#[tokio::test(flavor = "multi_thread")]
async fn work_a_kill_cut_off_on_its_way_in_is_in_once() {
    let mut half = 0;
    for point in ["agreed", "checked", "moved", "along", "done"] {
        let card = Card::new().await;
        let project = card.project.path().to_path_buf();
        let ran = card.home.path().join("ran");
        programs(&project, &ran);
        let checks = json!({ "name": "app", "checks": ["./check.sh"] });
        let you = card.forged.client().await;
        let changed = you.call::<_, Value>(method::FOLDER_CHANGE, checks).await;
        changed.expect("changed");
        let base = git(&project, &["rev-parse", "main"]);
        card.begin().await;
        card.say_done().await;
        let at = project.join(".git/refs/heads/main");
        let moved = || std::fs::read_to_string(&at).is_ok_and(|at| at.trim() != base);
        match point {
            "agreed" => {}
            "checked" => until(point, || ran.exists()).await,
            "moved" => until(point, moved).await,
            "along" => until(point, || along(&project) == ADDED).await,
            _ => done(&card, point).await,
        }
        let look = || half += usize::from(moved() && along(&project) < ADDED);
        let card = card.killed(look).await;

        done(&card, point).await;
        let since = format!("{base}..main");
        let merges = git(
            &project,
            &["log", "--first-parent", "--format=%s", "-m", &since],
        );
        assert_eq!(merges, "Export CSV", "{point}: once");
        assert_eq!(along(&project), ADDED, "{point}");
        assert_eq!(git(&project, &["status", "--porcelain"]), "", "{point}");
        assert!(ran.exists(), "{point}: it was checked");
        assert_eq!(card.shown().await.coming, None, "{point}");
    }
    assert!(half > 0, "one was cut off before your files were along");
}
