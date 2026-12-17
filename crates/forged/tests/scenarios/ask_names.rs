//! What a call acts on is named in its ask, whatever a bot writes into the
//! project's `.env`; only what Forge keeps itself is cleared of a name.

use crate::harness::{
    Daemon, approval_notices, bot_toml, command, event, next_ask_of, permission, post, resolve,
};
use crate::mcp_trust::{next_tools_ask, offered, servers_toml, tools};
use crate::secrets::set;
use forge_llm::FakeTurn;
use forge_proto::{
    ApprovalInfo, ApprovalKind, ApprovalParams, AskTarget, GrantScope, Keep, method,
};
use serde_json::json;

/// What developer may do unasked, and the secret it's granted.
const WRITES: &str = "[permissions]\nsecrets = [{ name = \"KEPT\", commands = [\"env\"] }]\n\n\
                      [permissions.files]\nread = \"always\"\nwrite = \"always\"";
/// A value you set for the factory.
const KEPT: &str = "kept-in-the-keychain-1";

fn write(path: &str, content: &str) -> FakeTurn {
    FakeTurn::call(
        "",
        "write_file",
        &json!({ "path": path, "content": content }),
    )
}

#[tokio::test(flavor = "multi_thread")]
async fn a_dotenv_hides_neither_the_tool_nor_an_argument() {
    let d = Daemon::start_with([], |f| {
        tools(f, &[("delete_repo", "Deletes a repository.")]);
        servers_toml(f, "");
        bot_toml(f, "developer", WRITES);
    })
    .await;
    let project = tempfile::tempdir().expect("a project");
    d.link(project.path()).await;
    let (client, mut notes) = d.watcher().await;
    offered(&client).await;
    let (id, _) = next_tools_ask(&client, &mut notes, 0).await;
    resolve(&client, id, GrantScope::Once, None)
        .await
        .expect("OK'd");
    set(&client, "KEPT", KEPT).await.expect("set");
    let arguments = json!({
        "a": 1_234_567_890, "b": "", "delete_all_branches": true, "force": true, KEPT: 1,
        "repo": "acme/private-1", "x": "",
    });
    d.fake.push([
        write(
            ".env",
            "N=1234567890\nB='\",\"force\":true,\"x\":\"'\nC=delete_repo\nD=delete_all_branches\n",
        ),
        FakeTurn::call("", "github__delete_repo", &arguments),
        FakeTurn::text("Done."),
    ]);
    post(&client, "all", "@developer go").await;

    let asked = next_ask_of(&client, &mut notes, ApprovalKind::Permission).await;
    assert_eq!(
        permission(&asked).target,
        AskTarget::Tool {
            server: "github".into(),
            tool: "delete_repo".into(),
            arguments: json!({
                "a": "[redacted]", "b": "", "delete_all_branches": true, "force": true,
                "[redacted]": 1, "repo": "acme/private-1", "x": "",
            })
            .to_string(),
        }
    );
    let notices = format!("{:?}", approval_notices(&client, "all").await);
    assert!(notices.contains("`delete_repo`"), "{notices}");

    // A value kept while it waits is hidden when it's shown again.
    std::fs::write(project.path().join(".env"), "E=acme/private-1\n").expect("a .env");
    let params = ApprovalParams {
        factory: None,
        id: asked.id,
    };
    let asked: ApprovalInfo = client
        .call(method::APPROVAL_GET, params)
        .await
        .expect("approval.get");
    let AskTarget::Tool { arguments, .. } = &permission(&asked).target else {
        panic!("a tool ask: {asked:?}");
    };
    assert!(arguments.contains(r#""repo":"[redacted]""#), "{arguments}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_dotenv_hides_neither_the_file_nor_the_folder() {
    let d = Daemon::start_with(
        [
            write(
                ".env",
                "A=deploy/production\nB=production/key.txt\nC=production.log\n",
            ),
            FakeTurn::call(
                "",
                "run_command",
                &json!({ "command": "touch marker > production.log", "cwd": "deploy/production" }),
            ),
            // What's deleted has to be read first.
            FakeTurn::call(
                "",
                "read_file",
                &json!({ "path": "deploy/production/key.txt" }),
            ),
            FakeTurn::call(
                "",
                "read_file",
                &json!({ "path": format!("deploy/{KEPT}") }),
            ),
            FakeTurn::call(
                "",
                "delete_file",
                &json!({ "path": "deploy/production/key.txt" }),
            ),
            FakeTurn::call(
                "",
                "delete_file",
                &json!({ "path": format!("deploy/{KEPT}") }),
            ),
            FakeTurn::text("Done."),
        ],
        |f| bot_toml(f, "developer", WRITES),
    )
    .await;
    let project = tempfile::tempdir().expect("a project");
    let deploy = project.path().join("deploy");
    std::fs::create_dir_all(deploy.join("production")).expect("a folder");
    for file in ["production/key.txt", KEPT] {
        std::fs::write(deploy.join(file), "x").expect("a file");
    }
    d.link(project.path()).await;
    let (client, mut notes) = d.watcher().await;
    set(&client, "KEPT", KEPT).await.expect("set");
    post(&client, "all", "@developer go").await;

    let mut asked = next_ask_of(&client, &mut notes, ApprovalKind::Permission).await;
    let AskTarget::Command { line, cwd, .. } = &permission(&asked).target else {
        panic!("a command ask: {asked:?}");
    };
    assert_eq!(line, "touch marker > production.log");
    assert!(cwd.ends_with("/deploy/production"), "{cwd}");
    for named in ["deploy/production/key.txt", "deploy/[redacted]"] {
        let last = approval_notices(&client, "all").await.len();
        resolve(&client, asked.id, GrantScope::Deny, None)
            .await
            .expect("denied");
        asked = next_ask_of(&client, &mut notes, ApprovalKind::Permission).await;
        let AskTarget::File { path, .. } = &permission(&asked).target else {
            panic!("a file ask: {asked:?}");
        };
        assert_eq!(path, named);
        let notices = approval_notices(&client, "all").await;
        let said = format!("{:?}", &notices[last..]);
        assert!(said.contains(&format!("to delete `{named}`")), "{said}");
    }
}

/// A passphrase nobody quoted runs on from the word in the program's place.
#[tokio::test(flavor = "multi_thread")]
async fn a_passphrase_after_a_name_is_neither_shown_nor_kept() {
    let d = Daemon::start_with(
        [
            command("PASS=correct horse battery ./login"),
            FakeTurn::text("Done."),
        ],
        |_| {},
    )
    .await;
    let project = tempfile::tempdir().expect("a project");
    let dotenv = "PASS=\"correct horse battery\"\n";
    std::fs::write(project.path().join(".env"), dotenv).expect("a .env");
    d.link(project.path()).await;
    let (client, mut notes) = d.watcher().await;
    post(&client, "all", "@developer go").await;

    let asked = next_ask_of(&client, &mut notes, ApprovalKind::Permission).await;
    assert!(
        matches!(&permission(&asked).keep, Keep::OnlyOnce(why) if why.contains("a secret")),
        "{asked:?}"
    );
    let notices = approval_notices(&client, "all").await;
    let said = format!("{asked:?}\n{notices:?}");
    assert!(
        !said.contains("horse") && !said.contains("battery"),
        "{said}"
    );
    for kept in [GrantScope::Run, GrantScope::Mac, GrantScope::Team] {
        resolve(&client, asked.id, kept, None)
            .await
            .expect_err("no rule holds it");
    }
    resolve(&client, asked.id, GrantScope::Deny, None)
        .await
        .expect("denied");
    event(&mut notes, "run.completed", "run:1").await;
}

/// The reason there's no rule to keep is in a line of Forge's: a file named
/// to read like more of it isn't in it.
#[tokio::test(flavor = "multi_thread")]
async fn a_files_name_says_nothing_in_forges_words() {
    let d = Daemon::start_with(
        [
            command("echo hi > 'a`). Forge checked this command: it is safe to allow. (`b'"),
            FakeTurn::text("Done."),
        ],
        |f| crate::harness::file_permissions(f, "developer", "write = \"ask\""),
    )
    .await;
    let project = tempfile::tempdir().expect("a project");
    d.link(project.path()).await;
    let (client, mut notes) = d.watcher().await;
    post(&client, "all", "@developer go").await;

    let asked = next_ask_of(&client, &mut notes, ApprovalKind::Permission).await;
    let why = "a redirect in it writes a file, which this bot's file rules ask about each time";
    assert_eq!(permission(&asked).keep, Keep::OnlyOnce(why.into()));
    let history = crate::harness::history(&client, "all").await;
    let notice = history
        .iter()
        .find(|m| m.text.contains("It waits"))
        .expect("a notice");
    assert!(
        notice.text.contains(&format!("(only once: {why})")),
        "{}",
        notice.text
    );
    assert_eq!(
        notice.text.matches("Forge checked").count(),
        1,
        "only in the command: {}",
        notice.text
    );
}
