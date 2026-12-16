//! Files (spec §10.2): the factory's knowledge, listed by what it is, each
//! with who made it, in which run and when; asked for by id, pinned, and
//! shown without secrets. A file is shown only if it's a small text file
//! inside the factory.

use crate::harness::{Daemon, git, reload, run_to_end};
use forge::Client;
use forge_core::files::{ArtifactKind as Kind, Origin};
use forge_llm::FakeTurn;
use forge_proto::{
    ArtifactDetail, ArtifactInfo, ArtifactKind, ArtifactListParams, ArtifactParams,
    ArtifactPinParams, RpcError, code, method,
};
use forge_store::artifacts::{self, NewArtifact};
use std::os::unix::fs::symlink;

async fn list(client: &Client) -> Vec<ArtifactInfo> {
    client
        .call(method::ARTIFACT_LIST, ArtifactListParams { factory: None })
        .await
        .expect("artifact.list")
}

async fn get(client: &Client, id: u64) -> Result<ArtifactDetail, RpcError> {
    client
        .call(method::ARTIFACT_GET, ArtifactParams { factory: None, id })
        .await
        .map_err(rpc)
}

async fn pin(client: &Client, id: u64, pinned: bool) -> Result<ArtifactInfo, RpcError> {
    client
        .call(
            method::ARTIFACT_PIN,
            ArtifactPinParams {
                factory: None,
                id,
                pinned,
            },
        )
        .await
        .map_err(rpc)
}

fn rpc(e: forge::ClientError) -> RpcError {
    match e {
        forge::ClientError::Rpc(rpc) => rpc,
        other => panic!("the call failed: {other}"),
    }
}

fn by_path<'a>(listed: &'a [ArtifactInfo], path: &str) -> &'a ArtifactInfo {
    listed
        .iter()
        .find(|a| a.path.as_deref() == Some(path))
        .unwrap_or_else(|| panic!("{path} isn't listed"))
}

#[tokio::test(flavor = "multi_thread")]
async fn knowledge_is_listed_with_its_last_commit_and_a_pin_outlives_a_reload() {
    let d = Daemon::start_with([], |f| {
        forge_testkit::write(f, "knowledge/GLOSSARY.md", "# Glossary\n\nRun: one go.\n");
        forge_testkit::write(f, "knowledge/adr/0001-sqlite.md", "# Use SQLite\n");
        git(f, &["init", "-q"]);
        git(f, &["add", "."]);
        git(f, &["commit", "-qm", "factory"]);
        forge_testkit::write(f, "knowledge/adr/0002-socket.md", "# A Unix socket\n");
        git(f, &["add", "."]);
        git(
            f,
            &[
                "commit",
                "-qm",
                "socket\n\nForge-Run: 12\nForge-Bot: developer",
            ],
        );
        forge_testkit::write(f, "knowledge/briefs/export.md", "Export it.\n");
    })
    .await;
    let client = d.client().await;
    let listed = list(&client).await;
    let kinds: Vec<(&str, ArtifactKind)> =
        listed.iter().map(|a| (a.title.as_str(), a.kind)).collect();
    assert_eq!(kinds.len(), 4, "{kinds:?}");
    let socket = by_path(&listed, "knowledge/adr/0002-socket.md");
    assert_eq!(
        (
            socket.kind,
            socket.title.as_str(),
            socket.by.as_deref(),
            socket.run
        ),
        (
            ArtifactKind::Decision,
            "A Unix socket",
            Some("Test"),
            Some(12)
        )
    );
    assert!(socket.at_ms.is_some());
    let glossary = by_path(&listed, "knowledge/GLOSSARY.md");
    assert_eq!(
        (glossary.kind, glossary.run),
        (ArtifactKind::Glossary, None)
    );
    let brief = by_path(&listed, "knowledge/briefs/export.md");
    assert_eq!(
        (brief.kind, brief.by.as_deref(), brief.at_ms),
        (ArtifactKind::Brief, None, None),
        "not committed yet: no one knows"
    );

    let shown = get(&client, glossary.id).await.expect("artifact.get");
    assert_eq!(shown.text, "# Glossary\n\nRun: one go.\n");

    let sqlite = by_path(&listed, "knowledge/adr/0001-sqlite.md").id;
    assert!(pin(&client, sqlite, true).await.expect("pinned").pinned);
    reload(&client).await;
    let listed = list(&client).await;
    assert_eq!(listed[0].id, sqlite, "the pinned first");
    assert!(listed[0].pinned, "a reload keeps its pin");

    // Renamed, it's a new file, not pinned; the old id is gone.
    let f = d.factory_path();
    std::fs::rename(
        f.join("knowledge/adr/0001-sqlite.md"),
        f.join("knowledge/adr/0001-store.md"),
    )
    .expect("rename");
    reload(&client).await;
    let listed = list(&client).await;
    let renamed = by_path(&listed, "knowledge/adr/0001-store.md");
    assert!(renamed.id != sqlite && !renamed.pinned);
    assert!(listed.iter().all(|a| a.id != sqlite));
    let gone = get(&client, sqlite).await.expect_err("gone");
    assert_eq!(gone.code, code::NOT_FOUND);
    let gone = pin(&client, sqlite, true).await.expect_err("gone");
    assert_eq!(gone.code, code::NOT_FOUND);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_is_shown_only_if_its_small_text_inside_the_factory() {
    let outside = tempfile::tempdir().expect("a folder outside");
    std::fs::write(outside.path().join("notes.md"), "# Private\n").expect("outside");
    let d = Daemon::start_with([], |f| {
        forge_testkit::write(f, "knowledge/adr/0001-a.md", "# A\n");
        forge_testkit::write(f, "knowledge/adr/0002-b.md", &"x".repeat(300 * 1024));
        std::fs::write(f.join("knowledge/adr/0003-c.md"), [0xff, 0xfe, 0]).expect("binary");
    })
    .await;
    let client = d.client().await;
    let listed = list(&client).await;
    assert_eq!(listed.len(), 3);

    let unknown = get(&client, 999).await.expect_err("unknown");
    assert_eq!(unknown.code, code::NOT_FOUND);
    let big = by_path(&listed, "knowledge/adr/0002-b.md").id;
    let big = get(&client, big).await.expect_err("too large");
    assert_eq!(big.code, code::CONFLICT);
    assert!(
        big.message.contains("larger than 256 KB"),
        "{}",
        big.message
    );
    let binary = by_path(&listed, "knowledge/adr/0003-c.md").id;
    let binary = get(&client, binary).await.expect_err("not text");
    assert!(binary.message.contains("isn't text"), "{}", binary.message);

    // Listed as a file, then made a link that leads out.
    let a = by_path(&listed, "knowledge/adr/0001-a.md").id;
    let f = d.factory_path();
    std::fs::remove_file(f.join("knowledge/adr/0001-a.md")).expect("rm");
    symlink(
        outside.path().join("notes.md"),
        f.join("knowledge/adr/0001-a.md"),
    )
    .expect("link");
    let link = get(&client, a).await.expect_err("a link");
    assert_eq!(link.code, code::CONFLICT);
    assert!(link.message.contains("link"), "{}", link.message);
    let listed = list(&client).await;
    assert!(
        listed
            .iter()
            .all(|a| a.path.as_deref() != Some("knowledge/adr/0001-a.md")),
        "a link isn't listed"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_files_text_goes_out_without_secrets() {
    const VALUE: &str = "tok-77c1d0e5aa";
    let d = Daemon::start_with([], |f| {
        forge_testkit::write(
            f,
            "knowledge/adr/0001-a.md",
            &format!("# A {VALUE}\n\nkey {VALUE}\n"),
        );
    })
    .await;
    let client = d.client().await;
    // Listed before Forge knows the secret, the title is kept as it is.
    let a = list(&client).await[0].id;
    let dir = tempfile::tempdir().expect("a project folder");
    std::fs::write(dir.path().join(".env"), format!("API_TOKEN={VALUE}\n")).expect("a .env");
    d.link(dir.path()).await;
    let shown = get(&client, a).await.expect("shown");
    assert!(!shown.text.contains(VALUE), "{}", shown.text);
    assert!(
        !shown.artifact.title.contains(VALUE),
        "{}",
        shown.artifact.title
    );
    let pinned = pin(&client, a, true).await.expect("pinned");
    assert!(!pinned.title.contains(VALUE), "{}", pinned.title);
    // Listed again, it's kept without it.
    let listed = list(&client).await;
    assert!(!listed[0].title.contains(VALUE), "{}", listed[0].title);
    let kept = d.store().read(artifacts::list).await.expect("the rows");
    assert!(kept.iter().all(|a| !a.title.contains(VALUE)), "{kept:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_factory_in_a_projects_repository_shows_its_commits() {
    let d = Daemon::start_nested([], |project| {
        forge_testkit::write(project, "forge-dev/knowledge/adr/0001-a.md", "# Use A\n");
        forge_testkit::write(project, "forge-dev/knowledge/adr/0002-café.md", "# Café\n");
        git(project, &["init", "-q"]);
        git(project, &["add", "."]);
        git(project, &["commit", "-qm", "a\n\nForge-Run: #7"]);
    })
    .await;
    let client = d.client().await;
    let listed = list(&client).await;
    let a = by_path(&listed, "knowledge/adr/0001-a.md");
    assert_eq!((a.by.as_deref(), a.run), (Some("Test"), Some(7)));
    let shown = get(&client, a.id).await.expect("shown");
    assert_eq!(shown.artifact.by.as_deref(), Some("Test"));
    // A name git would quote is found by its name.
    let cafe = by_path(&listed, "knowledge/adr/0002-café.md");
    assert_eq!((cafe.by.as_deref(), cafe.run), (Some("Test"), Some(7)));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_runs_file_shows_its_bot_and_run_but_no_text_yet() {
    let d = Daemon::start([FakeTurn::text("Here's the report.")]).await;
    let (client, mut notes) = d.watcher().await;
    let run = run_to_end(
        &client,
        &mut notes,
        "@developer report the flaky tests",
        "completed",
    )
    .await
    .run;
    let run_id = run.id.clone();
    d.store()
        .write(1, move |tx| {
            artifacts::insert(
                tx,
                NewArtifact {
                    kind: Kind::Report,
                    title: "Flaky tests",
                    blob_ref: Some("blobs/1"),
                    repo_path: None,
                    origin: Origin::Run,
                    origin_id: Some(&run_id),
                },
            )
        })
        .await
        .expect("a run's report");
    let listed = list(&client).await;
    let report = listed
        .iter()
        .find(|a| a.kind == ArtifactKind::Report)
        .expect("listed");
    assert_eq!(
        (report.by.as_deref(), report.run, report.path.as_deref()),
        (Some("developer"), Some(run.number), None)
    );
    let unkept = get(&client, report.id).await.expect_err("no text kept");
    assert_eq!(unkept.code, code::NOT_FOUND);
    assert!(unkept.message.contains("isn't kept"), "{}", unkept.message);
}
