//! A factory from before schema 3, whose routines were `automations/`:
//! moved in a commit, each is as it was on this Mac and nothing is asked;
//! moved without one, none applies until you trust it.

use crate::automations::{REVIEW, with};
use crate::harness::{Daemon, MAC, all_approvals, git, reload, trust};
use forge_core::automation::Switch;
use forge_core::trust::{TrustSource, Version};
use forge_proto::{ApprovalStatus, AutomationList, AutomationSwitch, FactoryParams, method};
use forge_store::{automations, factory_files};
use std::path::Path;

const NAMES: [&str; 2] = ["nightly", "review"];

/// A committed factory without routines yet, on a Mac that trusted those
/// of the old folder and had `review` off.
async fn from_before() -> Daemon {
    let d = Daemon::start_with([], |f| {
        with(MAC, &[])(f);
        git(f, &["init", "-q"]);
        git(f, &["add", "."]);
        git(f, &["commit", "-qm", "factory"]);
    })
    .await;
    d.store()
        .write(0, |tx| {
            for name in NAMES {
                let old = format!("automations/{name}.toml");
                let text = Version::new(b"[automation]".to_vec());
                factory_files::trust(tx, &old, &text, TrustSource::FirstLoad)?;
            }
            automations::switch(tx, "nightly", Switch::On)?;
            automations::switch(tx, "review", Switch::Off)
        })
        .await
        .expect("as before");
    d
}

fn moved(factory: &Path) {
    with(MAC, &NAMES.map(|name| (name, REVIEW)))(factory);
}

async fn switches(client: &forge::Client) -> Vec<(String, AutomationSwitch)> {
    let list: AutomationList = client
        .call(method::AUTOMATION_LIST, FactoryParams { factory: None })
        .await
        .expect("the list");
    let of = |a: forge_proto::AutomationInfo| (a.name, a.switch);
    list.automations.into_iter().map(of).collect()
}

/// The trusted files of the old folder.
async fn old_files(d: &Daemon) -> usize {
    let known = d.store().read(factory_files::all).await.expect("read");
    known
        .iter()
        .filter(|(path, file)| path.starts_with("automations/") && file.trusted.is_some())
        .count()
}

#[tokio::test(flavor = "multi_thread")]
async fn moved_in_a_commit_each_keeps_its_switch_and_nothing_is_asked() {
    let d = from_before().await;
    let client = d.client().await;
    moved(d.factory_path());
    git(d.factory_path(), &["add", "."]);
    git(d.factory_path(), &["commit", "-qm", "routines"]);
    reload(&client).await;
    let as_before = [
        ("nightly".to_string(), AutomationSwitch::On),
        ("review".to_string(), AutomationSwitch::Off),
    ];
    assert_eq!(switches(&client).await, as_before);
    let asked = all_approvals(&client).await;
    assert!(asked.is_empty(), "{asked:?}");
    assert_eq!(old_files(&d).await, 0, "the old ones are in force no more");
}

#[tokio::test(flavor = "multi_thread")]
async fn moved_without_a_commit_none_applies_until_you_trust_it() {
    let d = from_before().await;
    let client = d.client().await;
    moved(d.factory_path());
    reload(&client).await;
    assert_eq!(switches(&client).await, [], "none is in force");
    let asked = all_approvals(&client).await;
    let mut paths: Vec<&str> = asked
        .iter()
        .filter(|a| a.status == ApprovalStatus::Pending)
        .map(|a| trust(a).path.as_str())
        .collect();
    paths.sort_unstable();
    let each = [
        "automations/nightly.toml",
        "automations/review.toml",
        "routines/nightly.toml",
        "routines/review.toml",
    ];
    assert_eq!(paths, each);
}
