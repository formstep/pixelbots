//! A bot's skills (spec §5.2): its instructions name each skill it lists
//! with its description, and `read_skill` reads one when it's relevant,
//! without asking, as the file is now. Only its own skills, and only plain
//! files inside their folders.

use crate::harness::{Daemon, bot_toml, run_to_end, tool_results};
use forge_llm::FakeTurn;
use serde_json::json;

const SKILL: &str = "---\nname: test-design\ndescription: >\n  How to design tests.\n  Use when writing tests.\n---\n# Test design\n\nOne behaviour per test.\n";

fn read(skill: &str, file: Option<&str>) -> FakeTurn {
    let args = match file {
        Some(file) => json!({ "skill": skill, "file": file }),
        None => json!({ "skill": skill }),
    };
    FakeTurn::call("", "read_skill", &args)
}

/// A daemon whose developer uses the skill `test-design`, and whose
/// product owner uses none.
async fn daemon(turns: Vec<FakeTurn>) -> Daemon {
    Daemon::start_with(turns, |f| {
        forge_testkit::write(f, "skills/test-design/SKILL.md", SKILL);
        forge_testkit::write(f, "skills/test-design/references/fixtures.md", "Seed once.");
        forge_testkit::write(
            f,
            "skills/secret-plans/SKILL.md",
            "---\nname: secret-plans\ndescription: Not the developer's.\n---\nNo.\n",
        );
        bot_toml(f, "developer", "[context]\nskills = [\"test-design\"]");
    })
    .await
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bot_is_told_its_skills_and_reads_one_without_asking() {
    let d = daemon(vec![
        read("test-design", None),
        read("test-design", Some("references/fixtures.md")),
        FakeTurn::text("Done."),
        FakeTurn::text("Hi."),
    ])
    .await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@developer write tests", "completed").await;

    let requests = d.fake.requests();
    let system = &requests[0].messages[0].content;
    assert!(
        system.contains("Your skills, shared with your team")
            && system.contains("- `test-design`: How to design tests. Use when writing tests."),
        "{system}"
    );
    assert!(!system.contains("secret-plans"), "{system}");
    let offered: Vec<&str> = requests[0].tools.iter().map(|t| t.name.as_str()).collect();
    assert!(offered.contains(&"read_skill"), "{offered:?}");
    assert_eq!(
        tool_results(&requests[2].messages),
        [
            format!("skills/test-design/SKILL.md:\n{SKILL}"),
            "skills/test-design/references/fixtures.md:\nSeed once.".to_string(),
        ]
    );

    // A bot that lists no skill is told of none and offered no tool.
    run_to_end(&client, &mut notes, "@product-owner hi", "completed").await;
    let last = d.fake.requests().pop().unwrap();
    assert!(!last.messages[0].content.contains("Your skills"));
    assert!(!last.tools.iter().any(|t| t.name == "read_skill"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bot_reads_only_its_own_skills_and_only_inside_their_folders() {
    let d = daemon(vec![
        read("secret-plans", None),
        read("test-design", Some("../secret-plans/SKILL.md")),
        read("test-design", Some("/etc/hosts")),
        read("test-design", Some("away.md")),
        FakeTurn::text("Done."),
    ])
    .await;
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("notes.md"), "outside").unwrap();
    std::os::unix::fs::symlink(
        outside.path().join("notes.md"),
        d.factory_path().join("skills/test-design/away.md"),
    )
    .unwrap();
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@developer look", "completed").await;

    let results = tool_results(&d.fake.requests().pop().unwrap().messages);
    assert_eq!(results.len(), 4, "{results:?}");
    assert!(
        results[0].starts_with("`secret-plans` isn't one of your skills; they are: test-design."),
        "{}",
        results[0]
    );
    for refused in &results[1..3] {
        assert!(
            refused.contains("must be a path inside the skill's folder"),
            "{refused}"
        );
    }
    assert!(
        results[3].contains("it isn't a plain file in the folder"),
        "{}",
        results[3]
    );
    assert!(
        !results
            .iter()
            .any(|r| r.contains("outside") || r.contains("No."))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_skill_is_read_as_it_is_now() {
    let d = daemon(vec![
        read("test-design", None),
        FakeTurn::text("Done."),
        read("test-design", None),
        FakeTurn::text("Done."),
    ])
    .await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@developer one", "completed").await;
    let changed = SKILL.replace("One behaviour per test.", "Name tests after behaviour.");
    std::fs::write(
        d.factory_path().join("skills/test-design/SKILL.md"),
        &changed,
    )
    .unwrap();
    run_to_end(&client, &mut notes, "@developer two", "completed").await;
    let results = tool_results(&d.fake.requests().pop().unwrap().messages);
    assert_eq!(
        results,
        [format!("skills/test-design/SKILL.md:\n{changed}")]
    );
}
