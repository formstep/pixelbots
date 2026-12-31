//! What a run knows of the factory's knowledge (spec §5.2, §5.4, ADR 67): it's
//! told the names of what fits its request, of the kinds its bot lists, and
//! looks up everything the bots share with `read_knowledge`, without asking.
//! Another bot's memories, a link and a path out of the factory are refused.

use crate::harness::{Daemon, asked, bot_toml, last_results, run_to_end, tainted};
use crate::memories::{find, save};
use forge_llm::FakeTurn;
use serde_json::json;
use std::os::unix::fs::symlink;
use std::path::Path;

const DRAW: &str = "---\nname: draw\ndescription: How to draw a screen.\n---\nStart with 80x24.\n";

fn look_up(name: &str) -> FakeTurn {
    FakeTurn::call("", "read_knowledge", &json!({ "name": name }))
}

/// A factory with a designer, whose skill developer doesn't list.
fn with_designer(factory: &Path) {
    let write = |path: &str, text: &str| forge_testkit::write(factory, path, text);
    write(
        "bots/designer/bot.toml",
        "[bot]\nid = \"designer\"\nname = \"Designer\"\n[context]\nskills = [\"draw\"]\n",
    );
    write("bots/designer/system.md", "Sketch before you build.");
    write("skills/draw/SKILL.md", DRAW);
    write("knowledge/adr/0001-boards.md", "# Boards have columns\n");
    write("knowledge/briefs/board.md", "# A board on the phone\n");
    bot_toml(factory, "developer", "[context]\nknowledge = [\"adr\"]");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bot_reads_anothers_instructions_and_a_skill_it_doesnt_list() {
    let turns = vec![
        look_up("bots/designer/system.md"),
        look_up("skills/draw/SKILL.md"),
        FakeTurn::text("I see."),
    ];
    let d = Daemon::start_with(turns, with_designer).await;
    let (client, mut notes) = d.watcher().await;
    let run = run_to_end(&client, &mut notes, "@developer look", "completed").await;
    let results = last_results(&d);
    assert!(
        results[0].starts_with("bots/designer/system.md, what `designer` is told in every run.")
            && results[0].ends_with(":\nSketch before you build."),
        "{results:?}"
    );
    assert_eq!(results[1], format!("skills/draw/SKILL.md:\n{DRAW}"));
    assert!(!tainted(&d, run.run.number).await, "you trusted those");
}

#[tokio::test(flavor = "multi_thread")]
async fn another_bots_memories_a_link_and_a_path_out_are_refused() {
    let secret = "Rounded corners look cheap.";
    let turns = vec![save(secret, &[]), FakeTurn::text("Saved.")];
    let d = Daemon::start_with(turns, with_designer).await;
    let outside = tempfile::tempdir().expect("a folder");
    let away = outside.path().join("away.md");
    std::fs::write(&away, "outside").expect("written");
    symlink(&away, d.factory_path().join("knowledge/adr/0002-away.md")).expect("a link");
    symlink(&away, d.factory_path().join("skills/draw/away.md")).expect("a link");
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@designer note it", "completed").await;

    let names = [
        "memory 1",
        "bots/designer/memory",
        "knowledge/adr/0002-away.md",
        "skills/draw/away.md",
        "skills/draw/../../forge.toml",
        "../away.md",
        away.to_str().expect("a path"),
    ];
    d.fake.push(names.map(look_up));
    d.fake.push([
        find(&json!({ "number": 1 })),
        find(&json!({ "words": "rounded corners" })),
        FakeTurn::text("No."),
    ]);
    run_to_end(&client, &mut notes, "@developer look", "completed").await;
    let results = last_results(&d);
    assert_eq!(results.len(), names.len() + 2);
    for (name, told) in names.iter().zip(&results) {
        let refused = [
            "Nothing the factory's bots share",
            "can't be read",
            "must be a path",
        ];
        assert!(
            refused.iter().any(|why| told.contains(why)),
            "{name}: {told}"
        );
    }
    for told in &results {
        for hidden in [secret, "outside", "schema_version"] {
            assert!(!told.contains(hidden), "{told}");
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_is_told_the_names_that_fit_of_the_kinds_its_bot_lists() {
    let turns = ["One.", "Two.", "Three."].map(FakeTurn::text);
    let d = Daemon::start_with(turns, with_designer).await;
    let (client, mut notes) = d.watcher().await;
    for text in [
        "@developer fix the board",
        "@developer hello",
        "@designer the board",
    ] {
        run_to_end(&client, &mut notes, text, "completed").await;
    }
    let told = asked(&d, 0);
    let names = "<knowledge>\nknowledge/adr/0001-boards.md: Boards have columns\n</knowledge>";
    assert!(told.contains(names), "{told}");
    for (request, why) in [(1, "nothing fits"), (2, "it lists none")] {
        let told = asked(&d, request);
        assert!(!told.contains("factory's knowledge"), "{why}: {told}");
    }
}
