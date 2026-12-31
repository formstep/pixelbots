//! What a bot is told and may do, for you to read (spec §5.1): as its files
//! say it, without your secrets, and with a skill that can't be read named.

use crate::harness::{Daemon, bot_toml, call, refusal};
use forge_proto::{BotAbout, RuleMode, code, method};
use serde_json::json;

#[tokio::test(flavor = "multi_thread")]
async fn you_read_what_a_bot_is_told_and_may_do() {
    let d = Daemon::start_with([], |f| {
        let skill = "---\nname: test-design\ndescription: How to design tests.\n---\n\nOne each.\n";
        forge_testkit::write(f, "skills/test-design/SKILL.md", skill);
        let has = "[model]\nmodel = \"opus\"\n\n[context]\nskills = [\"test-design\"]\n\n\
                   [permissions.files]\nread = \"always\"\nwrite = \"never\"";
        bot_toml(f, "developer", has);
        forge_testkit::write(f, "bots/developer/system.md", "You write **code**.\n");
        for (name, holds) in [
            ("pushes", "description = \"Nobody pushes.\""),
            ("unnamed", "bots = [\"developer\"]"),
            ("others", "bots = [\"lead\"]"),
        ] {
            forge_testkit::write(f, &format!("policies/{name}.toml"), holds);
        }
    })
    .await;
    let client = d.client().await;
    let about = async || -> BotAbout {
        call(&client, method::BOT_ABOUT, json!({ "bot": "developer" })).await
    };
    let read = about().await;
    assert_eq!(read.told, "You write **code**.\n");
    assert_eq!(read.model.as_deref(), Some("opus"));
    let mode = |what: &str| {
        let rule = read.rules.iter().find(|r| r.what == what);
        rule.map(|r| (r.mode, r.by_you))
    };
    assert_eq!(mode("read files"), Some((RuleMode::Always, false)));
    assert_eq!(mode("change files"), Some((RuleMode::Never, false)));
    assert_eq!(mode("push"), Some((RuleMode::Ask, false)));
    assert_eq!(read.policies, ["Nobody pushes.", "unnamed"]);
    let [skill] = read.skills.as_slice() else {
        panic!("{read:?}");
    };
    assert_eq!(
        (
            skill.id.as_str(),
            skill.description.as_str(),
            skill.text.as_deref()
        ),
        ("test-design", "How to design tests.", Some("One each.\n"))
    );

    // Gone meanwhile, it's still one the bot was given.
    std::fs::remove_file(d.factory_path().join("skills/test-design/SKILL.md")).expect("remove it");
    let read = about().await;
    assert_eq!((read.skills.len(), &read.skills[0].text), (1, &None));

    let nobody = json!({ "bot": "nobody" });
    let refused = refusal(&client, method::BOT_ABOUT, nobody).await;
    assert_eq!(refused.0, code::NOT_FOUND);
}
