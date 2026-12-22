//! What forged looks after on its own (spec §14.4).

use crate::harness::{Daemon, WAIT, history, post};
use std::path::Path;
use std::time::Duration;
use tokio::time::timeout;

/// The daily copies in `backups`, waiting until there are `count`.
async fn copies(backups: &Path, count: usize) -> Vec<String> {
    let there = || {
        let mut names: Vec<String> = std::fs::read_dir(backups)
            .into_iter()
            .flatten()
            .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
            .filter(|name| name.starts_with("daily-") && !name.contains(".new"))
            .collect();
        names.sort();
        names
    };
    timeout(WAIT, async {
        while there().len() < count {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("{count} copies, not {:?}", there()));
    there()
}

/// Put in place of `forge.db`, one is the factory as it was that day.
#[tokio::test(flavor = "multi_thread")]
async fn a_factorys_database_is_copied_each_day_and_can_be_put_back() {
    let mut d = Daemon::start([]).await;
    let dir = d.factory_data();
    let backups = dir.join("backups");
    post(&d.client().await, "all", "before the copy").await;
    // It's looked at each hour, and at once when forged starts.
    d.restart().await;
    let first = copies(&backups, 1).await;
    post(&d.client().await, "all", "after the copy").await;
    d.clock.sleep(Duration::from_secs(24 * 60 * 60));
    let both = copies(&backups, 2).await;
    assert_eq!(both[0], first[0]);

    d.stop().await;
    for file in ["forge.db", "forge.db-wal", "forge.db-shm"] {
        let _ = std::fs::remove_file(dir.join(file));
    }
    std::fs::rename(backups.join(&both[0]), dir.join("forge.db")).unwrap();
    d.boot().await;
    let said: Vec<String> = history(&d.client().await, "all")
        .await
        .into_iter()
        .map(|message| message.text)
        .collect();
    assert_eq!(said, ["before the copy"]);
}
