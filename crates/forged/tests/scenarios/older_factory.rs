//! A factory from before the database kept projects (ADR 46): forged brings
//! its database and this Mac's `local.toml` along the first time it starts.

use crate::harness::{
    Daemon, MAIN, call, event, link_folder, make_project, post, run_detail, works_in,
};
use forge_llm::FakeTurn;
use forge_proto::{BoardSummary, CardInfo, FolderInfo, ProjectInfo, method};
use serde_json::{Value, json};

/// Takes the database back to how the Forge before left it: `app` was the
/// default project, and its first card and run named none.
const AS_BEFORE: &str = "
    UPDATE cards SET project = CASE number WHEN 1 THEN NULL ELSE 'app' END
        WHERE project = 'test-factory';
    UPDATE runs SET project = NULL;
    ALTER TABLE proposals DROP COLUMN project;
    ALTER TABLE artifacts DROP COLUMN project;
    DROP TABLE bot_rename_pending;
    DROP TABLE renamed_bots;
    DROP TABLE factory_pause;
    DROP TABLE bots_leaving;
    DROP TABLE memory_judged;
    ALTER TABLE memories DROP COLUMN score;
    ALTER TABLE memories DROP COLUMN weighed_at;
    ALTER TABLE memories DROP COLUMN merged_into;
    DROP TABLE deletes_unfinished;
    DROP TABLE result_pictures;
    DROP TABLE results;
    DROP TABLE phone_requests;
    ALTER TABLE approvals DROP COLUMN via_signature;
    ALTER TABLE approvals DROP COLUMN via_shown;
    ALTER TABLE approvals DROP COLUMN via;
    DROP TABLE finished_cards;
    DROP TABLE report_items;
    DROP TABLE report_cards;
    DROP TABLE report_batches;
    DROP TABLE project_file_versions;
    DROP TABLE project_files;
    DROP TABLE projects;
    DROP TABLE card_copies;
    DROP TABLE card_checkouts;
    DROP TABLE card_arrivals;
    DROP TABLE cards_held;
    DROP TABLE bot_faces;
    ALTER TABLE messages DROP COLUMN news;
    ALTER TABLE messages DROP COLUMN limit_resets_at;
    ALTER TABLE messages DROP COLUMN limit_reset_said;
    ALTER TABLE memories DROP COLUMN project;
    ALTER TABLE memories DROP COLUMN general;
    DROP INDEX memories_replaces;
    ALTER TABLE memories DROP COLUMN why;
    ALTER TABLE memories DROP COLUMN replaces;
    ALTER TABLE memories DROP COLUMN same_as;
    ALTER TABLE memories DROP COLUMN gone;
    ALTER TABLE memories DROP COLUMN gone_run_id;
    ALTER TABLE memories DROP COLUMN gone_why;
    ALTER TABLE notes DROP COLUMN finding;
    ALTER TABLE runs DROP COLUMN limit_over_at;
    ALTER TABLE watched_refs RENAME COLUMN folder TO project;
    ALTER TABLE file_changes DROP COLUMN shown;
    ALTER TABLE file_changes DROP COLUMN added;
    ALTER TABLE file_changes DROP COLUMN removed;
    ALTER TABLE run_steps DROP COLUMN result;
    CREATE TABLE setups (
        bot TEXT PRIMARY KEY,
        state TEXT NOT NULL CHECK (state IN ('waiting', 'started', 'done')),
        run_id TEXT REFERENCES runs(id),
        added_at INTEGER NOT NULL,
        updated_at INTEGER NOT NULL
    );
    PRAGMA user_version = 40;
";

#[tokio::test(flavor = "multi_thread")]
async fn an_older_factorys_projects_folders_and_cards_are_brought_along() {
    let mut d = Daemon::start([FakeTurn::text("Then."), FakeTurn::text("Now.")]).await;
    let (app, site) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let real = |dir: &tempfile::TempDir| dir.path().canonicalize().unwrap().display().to_string();
    let (client, mut notes) = d.watcher().await;
    link_folder(&client, "app", app.path()).await;
    works_in(&client, MAIN, "app").await;
    make_project(&client, "site", None).await;
    for (title, project) in [("a", MAIN), ("b", MAIN), ("c", MAIN), ("d", "site")] {
        let new = json!({ "title": title, "project": project });
        let _: CardInfo = call(&client, method::CARD_CREATE, new).await;
    }
    let then = post(&client, "all", "@developer hello").await.runs[0].number;
    event(&mut notes, "run.completed", &format!("run:{then}")).await;
    drop((client, notes));

    d.stop().await;
    let back = |tx: &mut forge_store::Tx<'_>| Ok(tx.conn().execute_batch(AS_BEFORE)?);
    d.store().write(0, back).await.expect("as it was");
    let local = d.factory_data().join("local.toml");
    let old = format!(
        "default_project = \"app\"\n\n[projects.app]\npath = {:?}\ngithub = \"acme/app\"\n\n\
         [projects.site]\npath = {:?}\n",
        real(&app),
        real(&site)
    );
    std::fs::write(&local, old).expect("written");
    d.boot().await;

    // The second time it starts, there's nothing left to bring.
    for _ in 0..2 {
        let client = d.client().await;
        let mut projects: Vec<ProjectInfo> = call(&client, method::PROJECT_LIST, Value::Null).await;
        projects.sort_by(|a, b| a.name.cmp(&b.name));
        let shown = projects.iter().map(|p| (&*p.name, p.main, p.path.clone()));
        assert_eq!(
            shown.collect::<Vec<_>>(),
            [
                ("app", true, Some(real(&app))),
                ("site", false, Some(real(&site)))
            ]
        );
        let boards: Vec<BoardSummary> = call(&client, method::BOARD_LIST, Value::Null).await;
        let boards: Vec<_> = boards.iter().map(|b| (&*b.project, &b.numbers)).collect();
        assert_eq!(boards, [("app", &vec![1, 2, 3]), ("site", &vec![4])]);
        let folders: Vec<FolderInfo> = call(&client, method::FOLDER_LIST, Value::Null).await;
        assert_eq!(folders[0].github.as_deref(), Some("acme/app"));
        assert_eq!(run_detail(&client, then).await.run.project, "app");
        let kept = std::fs::read_to_string(&local).expect("local.toml");
        assert!(kept.contains("[folders.app]"), "{kept}");
        assert!(!kept.contains("project"), "{kept}");
        drop(client);
        d.restart().await;
    }

    // And the work goes on, where the default project's was done.
    let client = d.client().await;
    let now = post(&client, "all", "@developer again").await.runs[0].number;
    let worked = run_detail(&client, now).await;
    assert_eq!(
        (worked.run.project.as_str(), worked.workspace),
        ("app", Some(real(&app)))
    );
}
