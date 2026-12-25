//! forged as its unit tests start it: in a home of its own, away from your
//! shell and your Forge, with the testkit's factory.

use crate::daemon::{Daemon, DaemonConfig};
use crate::host::FactoryHost;
use forge_core::authz::Authorization;
use forge_core::run::{RunMode, WorkspaceKind};
use forge_store::runs::NewRun;
use std::path::Path;
use std::sync::Arc;

/// The id the testkit's factory has, which it's registered under (under
/// another, forged can't use it), and its folder in the home.
pub const FACTORY: &str = "test-factory";

/// The config of a forged that keeps its files in `data`, with a login
/// environment that's given, not read from your shell.
pub fn config(data: &Path) -> DaemonConfig {
    DaemonConfig {
        login_env: Some([("PATH".to_string(), "/usr/bin:/bin".to_string())].into()),
        ..DaemonConfig::in_dir(data.to_path_buf())
    }
}

/// A forged in a home of its own, which is there as long as the first
/// value is.
pub async fn forged() -> (tempfile::TempDir, Arc<Daemon>) {
    let home = tempfile::tempdir().expect("a home");
    let daemon = Daemon::start(config(home.path()))
        .await
        .expect("forged starts");
    (home, daemon)
}

/// [`forged`], serving the testkit's factory from a folder in its home.
pub async fn forged_with_factory() -> (tempfile::TempDir, Arc<Daemon>, Arc<FactoryHost>) {
    let (home, daemon) = forged().await;
    let factory = home.path().join(FACTORY);
    forge_testkit::write_factory(&factory);
    let host = daemon
        .register(FACTORY, &factory)
        .await
        .expect("registered");
    (home, daemon, host)
}

/// A run of `bot` in `channel` with its config kept as `snap`, a small
/// budget and nothing else: a test names what it's about with `..`. Only
/// for tests: Forge's own code writes every field, so none is forgotten.
pub fn new_run<'a>(id: &'a str, bot: &'a str, channel: &'a str) -> NewRun<'a> {
    NewRun {
        id,
        bot,
        channel,
        authorization: Authorization::System,
        mode: RunMode::Interactive,
        workspace: WorkspaceKind::None,
        parent: None,
        trigger_message: None,
        config_snapshot: "snap",
        budget_tokens: 1000,
        budget: None,
        project: FACTORY,
        workspace_path: None,
        card: None,
        routine: None,
        at_commit: None,
        workflow: None,
    }
}
