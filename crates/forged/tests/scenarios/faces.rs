//! A bot keeps the face it got when forged first saw it, whoever joins or
//! leaves (spec §17.4).

use crate::harness::{Daemon, call, git, reload};
use forge::Client;
use forge_proto::{BotInfo, method};
use serde_json::json;
use std::path::Path;

/// Each bot with the shape and the hue it's sent with.
pub async fn faces(client: &Client) -> Vec<(String, u8, u8)> {
    let bots: Vec<BotInfo> = call(client, method::BOT_LIST, json!({})).await;
    let face = |b: BotInfo| (b.id, b.face.shape, b.face.hue);
    bots.into_iter().map(face).collect()
}

pub fn joins(factory: &Path, id: &str) {
    let toml = format!("[bot]\nid = \"{id}\"\nname = \"{id}\"\n");
    forge_testkit::write(factory, &format!("bots/{id}/bot.toml"), &toml);
    forge_testkit::write(factory, &format!("bots/{id}/system.md"), "Work.");
}

/// The factory as it is now, committed, so that it applies by itself.
pub async fn committed(factory: &Path, client: &Client) {
    git(factory, &["add", "."]);
    git(factory, &["commit", "-qm", "the team"]);
    reload(client).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bot_keeps_its_face_as_the_team_grows_and_shrinks() {
    let mut d = Daemon::start_with([], |f| {
        git(f, &["init", "-q"]);
        git(f, &["add", "."]);
        git(f, &["commit", "-qm", "factory"]);
    })
    .await;
    let f = d.factory_path().to_path_buf();
    let client = d.client().await;
    let of = |id: &str, shape, hue| (id.to_string(), shape, hue);
    assert_eq!(
        faces(&client).await,
        [of("developer", 3, 4), of("lead", 9, 0)]
    );

    // qa's id gives it developer's shape, so it has the next.
    joins(&f, "qa");
    committed(&f, &client).await;
    let three = [of("developer", 3, 4), of("lead", 9, 0), of("qa", 4, 2)];
    assert_eq!(faces(&client).await, three);

    // designer's id gives it the shape qa has by now. It's listed before
    // qa, and still it's the one that moves on.
    joins(&f, "designer");
    joins(&f, "api");
    committed(&f, &client).await;
    assert_eq!(
        faces(&client).await,
        [
            of("api", 0, 3),
            of("designer", 5, 1),
            of("developer", 3, 4),
            of("lead", 9, 0),
            of("qa", 4, 2),
        ]
    );

    // developer's shape and hue are free again, and retro-bot gets both.
    std::fs::remove_dir_all(f.join("bots/developer")).expect("developer leaves");
    joins(&f, "retro-bot");
    committed(&f, &client).await;
    let left = [
        of("api", 0, 3),
        of("designer", 5, 1),
        of("lead", 9, 0),
        of("qa", 4, 2),
        of("retro-bot", 3, 4),
    ];
    assert_eq!(faces(&client).await, left);

    drop(client);
    d.restart().await;
    assert_eq!(faces(&d.client().await).await, left, "and over a restart");
}
