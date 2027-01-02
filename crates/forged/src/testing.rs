//! forged as its unit tests start it: in a home of its own, away from your
//! shell and your Forge, with the testkit's factory.

use crate::daemon::{Daemon, DaemonConfig};
use crate::host::FactoryHost;
use forge_core::Slug;
use forge_core::approval::{AfterDone, DoneAsk, EditedFile, LastSaid, StartAsk};
use forge_core::authz::Authorization;
use forge_core::board::{Column, Priority, Who};
use forge_core::chat::{Asked, Visibility};
use forge_core::ids::UuidV7;
use forge_core::run::{RunMode, WorkspaceKind};
use forge_store::cards::{self, Card, NewCard};
use forge_store::messages::{self, NewMessage};
use forge_store::projects::{self, NewProject};
use forge_store::runs::{self, NewRun, StartedBy};
use forge_store::{StoreError, Tx};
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
    forge_store::seed_empty_store(&daemon.factory_dir(FACTORY)).expect("empty store");
    let host = daemon
        .register(FACTORY, &factory)
        .await
        .expect("registered");
    (home, daemon, host)
}

/// Make the project `name`, about nothing and with no bots or folder.
pub fn project(tx: &mut Tx<'_>, name: &str) -> Result<(), StoreError> {
    let new = NewProject {
        name: Slug::new(name).expect("a name"),
        about: String::new(),
        folder: None,
        columns: None,
        bots: Vec::new(),
    };
    projects::make(tx, &new).map(drop)
}

/// A card of yours in Backlog, for nobody, and the config `snap` that
/// [`new_run`]'s runs name.
pub fn card(tx: &mut Tx<'_>) -> Result<Card, StoreError> {
    forge_store::snapshots::put(tx, "snap", "{}")?;
    let new = NewCard {
        project: FACTORY,
        column: Column::Backlog,
        column_id: None,
        title: "Work",
        description: "",
        priority: Priority::Normal,
        labels: &[],
        assignee: None,
        due: None,
        blocked_by: &[],
        run: None,
    };
    cards::create(tx, &new, &Who::You)
}

/// What the run `run` writes in its chat, `text`, put in Waiting as Forge
/// puts it there: first as a request for work to `bot`, then as a mention
/// of you.
pub fn asks_a_bot_and_you(
    tx: &mut Tx<'_>,
    run: &str,
    bot: &str,
    text: &str,
) -> Result<(), StoreError> {
    let run = runs::get(tx.conn(), run)?.expect("the run");
    let said = NewMessage {
        id: &format!("said-{}", run.id),
        channel: &run.channel,
        author: &run.bot,
        author_kind: "bot",
        trust: "bot",
        text,
        run_id: Some(&run.id),
        reply: Some(0),
        visibility: Visibility::All,
        approval: None,
    };
    let said = messages::insert(tx, said)?;
    let asked = Asked {
        bots: vec![bot.into()],
        you: true,
        ..Asked::default()
    };
    crate::requests::ask(tx, &UuidV7, &run, &asked, &said)
}

/// Whether card `card` is done, after a tainted run on it: `words` is all
/// that a bot may have written of what the ask holds.
pub fn done_in_a_bots_words(card: i64, words: &str) -> DoneAsk {
    let developer = || Slug::new("developer").expect("an id");
    DoneAsk {
        card,
        version: 1,
        title: words.into(),
        workflow: None,
        said: Some(LastSaid {
            bot: "developer".into(),
            message: "m".into(),
            at_ms: 0,
            text: words.into(),
        }),
        tainted: true,
        edited: vec![EditedFile {
            path: words.into(),
            lines: None,
            deleted: false,
        }],
        branch: None,
        after: AfterDone {
            starts: vec![StartAsk {
                card: card + 1,
                title: words.into(),
                bot: developer(),
                starts: "a run of developer".into(),
                after: Vec::new(),
            }],
            works_on: Some(developer()),
            ..AfterDone::default()
        },
        changed: None,
        agreed: None,
        missed: None,
    }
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
        started_by: StartedBy::Message("asked"),
        config_snapshot: "snap",
        budget_tokens: 1000,
        budget: None,
        project: FACTORY,
        workspace_path: None,
    }
}
