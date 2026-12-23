//! Where forged works: not in the folder it was started from, which may be
//! removed while it runs, as a Git worktree is.

use super::{Client, Command, Forged, Path, Stdio, method};
use forge_proto::Check;
use std::os::unix::fs::PermissionsExt as _;

/// A stand-in for `claude` at `path`: it says it's logged in by the folder
/// it's started in.
fn claude(path: &Path) {
    let script = "#!/bin/sh\nprintf '{\"loggedIn\":true,\"authMethod\":\"%s\"}' \"$(/bin/pwd)\"\n";
    std::fs::write(path, script).expect("written");
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).expect("made to run");
}

/// forged started in `from` for `home`, as `given` names it and `claude`.
async fn started(from: &Path, home: &Path, given: (&Path, &Path)) -> Forged {
    let child = Command::new(env!("CARGO_BIN_EXE_forged"))
        .env("FORGE_HOME", given.0)
        .env("FORGE_CLAUDE", given.1)
        .env("FORGE_LOG", "warn")
        .current_dir(from)
        .stdout(Stdio::null())
        .spawn()
        .expect("start forged");
    Forged::up(child, home).await
}

/// What doctor says of Claude Code.
async fn login(client: &Client) -> String {
    let checks: Vec<Check> = client.call(method::DAEMON_DOCTOR, ()).await.expect("said");
    let claude = checks.into_iter().find(|c| c.name == "Claude Code");
    claude.expect("it looks at Claude Code").detail
}

#[tokio::test(flavor = "multi_thread")]
async fn the_folder_forged_was_started_from_may_be_removed() {
    let dir = tempfile::tempdir().expect("a folder");
    let (from, home) = (dir.path().join("worktree"), dir.path().join("home"));
    std::fs::create_dir(&from).expect("made");
    claude(&dir.path().join("claude"));
    let given = (home.as_path(), &*dir.path().join("claude"));
    let forged = started(&from, &home, given).await;
    std::fs::remove_dir(&from).expect("removed");
    assert_eq!(login(&forged.client().await).await, "logged in (/)");
}

#[tokio::test(flavor = "multi_thread")]
async fn paths_are_meant_from_the_folder_forged_was_started_from() {
    let dir = tempfile::tempdir().expect("a folder");
    claude(&dir.path().join("claude"));
    let given = (Path::new("home"), Path::new("./claude"));
    let forged = started(dir.path(), &dir.path().join("home"), given).await;
    assert_eq!(login(&forged.client().await).await, "logged in (/)");
}
