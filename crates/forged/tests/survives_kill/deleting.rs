//! forged killed while a project is deleted (ADR 71): it's there whole or
//! it's gone, and what it left on the disk goes once forged is back.

use super::copies::until;
use super::workflow_chaos::{git, the_project};
use super::{Forged, WAIT, event, register_and_link, scripted_model, subscribe};
use forge_llm::FakeTurn;
use forge_proto::{ProjectInfo, method};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use tokio::time::timeout;

/// Whether `word` is in a file in `folder` or below.
fn on_disk(folder: &Path, word: &str) -> bool {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return false;
    };
    entries.flatten().any(|entry| {
        let path = entry.path();
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            return on_disk(&path, word);
        }
        let bytes = std::fs::read(&path).unwrap_or_default();
        bytes.windows(word.len()).any(|at| at == word.as_bytes())
    })
}

fn copy_in(home: &Path) -> PathBuf {
    let mut each = std::fs::read_dir(home.join("factories")).expect("the factories");
    let factory = each.next().expect("one").expect("its folder");
    factory.path().join("worktrees/card-1")
}

#[tokio::test(flavor = "multi_thread")]
async fn a_delete_a_kill_cut_off_is_whole_or_not_at_all() {
    let mut gone = 0;
    for point in ["asked", "deleted", "its copy half gone", "its copy gone"] {
        let home = tempfile::tempdir().expect("a home");
        let factory = forge_testkit::temp_factory();
        let turns = vec![FakeTurn::text("One zebra."), FakeTurn::text("No more.")];
        let (_fake, socket) = scripted_model(home.path(), turns);
        let vars = [("FORGE_FAKE_MODEL", socket.as_str())];
        let forged = Forged::start_with(home.path(), &vars).await;
        let mut you = forged.client().await;
        let folder = register_and_link(&you, factory.path()).await;
        for n in 0..500 {
            forge_testkit::write(folder.path(), &format!("src/{n}.txt"), "a line\n");
        }
        the_project(folder.path());
        let mut notes = subscribe(&mut you).await;
        let zoo = json!({ "name": "zoo", "folder": "app", "bots": ["developer"] });
        let _: ProjectInfo = you.call(method::PROJECT_NEW, zoo).await.expect("made");
        let card = json!({ "title": "Count zebras", "project": "zoo", "column": "ready",
            "assignee": { "bot": "developer" } });
        let _: Value = you.call(method::CARD_CREATE, card).await.expect("a card");
        event(&mut notes, "approval.requested").await;
        let card: Value = you
            .call(method::CARD_SHOW, json!({ "number": 1 }))
            .await
            .expect("it's there");
        let back = json!({ "number": 1, "version": card["card"]["version"], "column": "backlog" });
        let _: Value = you.call(method::CARD_MOVE, back).await.expect("moved");
        let copy = copy_in(home.path());
        assert!(copy.join("src/0.txt").exists());

        let client = forged.client().await;
        let delete = tokio::spawn(async move {
            let _ = client
                .call::<_, Value>(method::PROJECT_DELETE, json!({ "name": "zoo" }))
                .await;
        });
        match point {
            "asked" => tokio::task::yield_now().await,
            "deleted" => {
                event(&mut notes, "project.deleted").await;
            }
            "its copy half gone" => {
                let left = || std::fs::read_dir(copy.join("src")).map_or(0, Iterator::count);
                until(point, || left() < 500).await;
            }
            _ => until(point, || !copy.exists()).await,
        }
        forged.kill();
        let _ = delete.await;

        let forged = Forged::start_with(home.path(), &vars).await;
        let you = forged.client().await;
        let list = you.call::<_, Vec<ProjectInfo>>(method::PROJECT_LIST, json!({}));
        let is_there = list.await.expect("listed").iter().any(|p| p.name == "zoo");
        let shown = you.call::<_, Value>(method::CARD_SHOW, json!({ "number": 1 }));
        assert_eq!(shown.await.is_ok(), is_there, "{point}: its card as itself");
        if is_there {
            assert_eq!(point, "asked", "it was gone already");
            let _: Value = you
                .call(method::PROJECT_DELETE, json!({ "name": "zoo" }))
                .await
                .expect("deleted now");
        }
        gone += usize::from(!is_there);
        let left = || {
            on_disk(&home.path().join("factories"), "zebra")
                || on_disk(&home.path().join("sessions"), "zebra")
                || copy.exists()
        };
        let all_gone = async {
            while left() {
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        };
        let ended = timeout(WAIT, all_gone).await;
        assert!(ended.is_ok(), "{point}: something of it stays");
        let branches = git(folder.path(), &["branch", "--list", "forge/*"]);
        assert!(branches.contains("forge/card-1"), "{point}: {branches}");
        let listed = git(folder.path(), &["worktree", "list"]);
        assert_eq!(listed.lines().count(), 1, "{point}: {listed}");
    }
    assert!(gone >= 3, "it was cut off after it was gone");
}
