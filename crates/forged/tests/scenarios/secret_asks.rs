//! What an answer about one command says of another, where secrets are
//! given (ADR 8): nothing. And what a bot is told of your answer while the
//! factory can't be loaded.

use crate::harness::{
    Daemon, command, event, last_results, next_ask_of, permission, post, resolve, run_detail,
};
use crate::secrets::{given, set, trusted};
use forge::Client;
use forge_llm::FakeTurn;
use forge_proto::{
    ApprovalInfo, ApprovalKind, ApprovalListParams, Ask, AskTarget, GivenTo, GrantScope, Keep,
    Notification, code, method,
};
use std::path::PathBuf;
use tokio::sync::mpsc::UnboundedReceiver;

const KEY: &str = "sk_test_51ForgeScenarioKeyValue";
const PRINT: &str = "printenv STRIPE_TEST_KEY";

/// developer's `bot.toml`, with the key granted to `commands` and `always`
/// allowed.
fn bot(commands: &[&str], always: &[&str]) -> String {
    let always: Vec<String> = always
        .iter()
        .map(|rule| format!("{{ rule = \"{rule}\", mode = \"always\" }}"))
        .collect();
    format!(
        "[bot]\nid = \"developer\"\nname = \"Developer\"\n\n[permissions]\ncommands = [{}]\n\
         secrets = [{{ name = \"STRIPE_TEST_KEY\", commands = {commands:?} }}]\n",
        always.join(", "),
    )
}

/// A run of developer, with the key set here.
struct Started {
    d: Daemon,
    _project: tempfile::TempDir,
    client: Client,
    notes: UnboundedReceiver<Notification>,
}

impl Started {
    async fn with(toml: &str, turns: impl IntoIterator<Item = FakeTurn>) -> Self {
        let d = Daemon::start_with(turns, |f| {
            forge_testkit::write(f, "bots/developer/bot.toml", toml);
        })
        .await;
        let project = tempfile::tempdir().expect("a project");
        d.link(project.path()).await;
        let (client, notes) = d.watcher().await;
        set(&client, "STRIPE_TEST_KEY", KEY).await.expect("set");
        post(&client, "all", "@developer go").await;
        Self {
            d,
            _project: project,
            client,
            notes,
        }
    }

    async fn ask(&mut self) -> ApprovalInfo {
        next_ask_of(&self.client, &mut self.notes, ApprovalKind::Permission).await
    }

    /// The next ask that isn't `before`.
    async fn ask_after(&mut self, before: &ApprovalInfo) -> ApprovalInfo {
        loop {
            let asked = self.ask().await;
            if asked.id != before.id {
                return asked;
            }
        }
    }

    /// You make developer's file `toml`, and trust it.
    async fn change(&mut self, toml: &str) {
        let path: PathBuf = self.d.factory_path().join("bots/developer/bot.toml");
        trusted(&self.client, &mut self.notes, &path, toml).await;
    }

    async fn restart(&mut self) {
        self.d.restart().await;
        (self.client, self.notes) = self.d.watcher().await;
    }

    async fn once(&self, id: u64, edit: Option<&str>) {
        resolve(&self.client, id, GrantScope::Once, edit)
            .await
            .expect("once");
    }

    async fn completed(&mut self) {
        event(&mut self.notes, "run.completed", "run:1").await;
    }

    /// The secrets run 1 gave its commands, by name.
    async fn gave(&self) -> Vec<String> {
        let steps = run_detail(&self.client, 1).await.steps;
        steps.into_iter().flat_map(|s| s.secrets).collect()
    }
}

/// A bot can put a command that's given the key before one that isn't. The
/// rule kept for the second covers others the key is granted to, and the
/// card told you of it only for the first.
#[tokio::test(flavor = "multi_thread")]
async fn no_rule_is_kept_for_a_command_by_the_secret_of_the_one_before_it() {
    let line = format!("{PRINT} ; {PRINT} HOME=1");
    let other = format!("{PRINT} PATH=1");
    let mut run = Started::with(
        &bot(&[PRINT, &other], &[PRINT]),
        [command(&line), FakeTurn::text("Done.")],
    )
    .await;
    let asked = run.ask().await;
    let AskTarget::Command { given, .. } = &permission(&asked).target else {
        panic!("a command ask: {asked:?}");
    };
    let for_the_first = GivenTo {
        command: PRINT.into(),
        secrets: vec!["STRIPE_TEST_KEY".into()],
    };
    assert_eq!(given, &[for_the_first]);
    assert!(
        matches!(&permission(&asked).keep, Keep::OnlyOnce(why) if why.contains("this one isn't given")),
        "{asked:?}"
    );
    let refused = resolve(&run.client, asked.id, GrantScope::Mac, None)
        .await
        .expect_err("it would give the key unasked");
    assert_eq!(refused.code, code::CONFLICT, "{}", refused.message);
    run.once(asked.id, None).await;
    run.completed().await;
}

/// The key is granted to a line's second command while its ask waits, which
/// named it for the first: no answer keeps a rule for the second, a proposal
/// you made before isn't written, and once doesn't run it.
#[tokio::test(flavor = "multi_thread")]
async fn a_secret_named_for_one_command_isnt_named_for_the_next() {
    let line = format!("env ; {PRINT}");
    let mut run = Started::with(
        &bot(&["env"], &[]),
        [command(&line), command(PRINT), FakeTurn::text("Done.")],
    )
    .await;
    let asked = run.ask().await;
    assert_eq!(given(&asked), ["STRIPE_TEST_KEY"]);
    run.change(&bot(&["env", PRINT], &[])).await;
    run.restart().await;
    for kept in [GrantScope::Run, GrantScope::Mac, GrantScope::Team] {
        let refused = resolve(&run.client, asked.id, kept, None)
            .await
            .expect_err("the card named the key for `env` only");
        assert_eq!(refused.code, code::CONFLICT, "{}", refused.message);
        assert!(
            refused.message.contains("which the card didn't name"),
            "{}",
            refused.message
        );
    }
    run.once(asked.id, None).await;
    let next = run.ask_after(&asked).await;
    assert_eq!(run.gave().await, Vec::<String>::new(), "nothing was run");
    assert_eq!(given(&next), ["STRIPE_TEST_KEY"], "this ask names it");
    run.once(next.id, None).await;
    run.completed().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_proposal_isnt_written_once_its_second_command_is_given_the_key() {
    let line = format!("env ; {PRINT}");
    let mut run = Started::with(
        &bot(&["env"], &[]),
        [command(&line), FakeTurn::text("Done.")],
    )
    .await;
    let asked = run.ask().await;
    resolve(&run.client, asked.id, GrantScope::Team, None)
        .await
        .expect("nothing gives the second the key yet");
    run.completed().await;
    run.change(&bot(&["env", PRINT], &[])).await;
    let params = ApprovalListParams {
        factory: None,
        all: false,
        limit: 100,
    };
    let open: Vec<ApprovalInfo> = run
        .client
        .call(method::APPROVAL_LIST, params)
        .await
        .expect("approval.list");
    let proposal = open.iter().find(|a| matches!(a.ask, Ask::Proposal(_)));
    let id = proposal.expect("the proposal").id;
    let refused = resolve(&run.client, id, GrantScope::Once, None)
        .await
        .expect_err("the ask named the key for `env` only");
    assert!(
        refused.message.contains("which you weren't told"),
        "{}",
        refused.message
    );
}

/// The card named the key for `true`. The command you put in its place
/// isn't that one: it's asked about by itself.
#[tokio::test(flavor = "multi_thread")]
async fn an_edit_isnt_given_the_secret_named_for_the_command_it_replaces() {
    let mut run = Started::with(
        &bot(&["true", PRINT], &[]),
        [command("true"), command(PRINT), FakeTurn::text("Done.")],
    )
    .await;
    let asked = run.ask().await;
    assert_eq!(given(&asked), ["STRIPE_TEST_KEY"]);
    run.once(asked.id, Some(PRINT)).await;
    let next = run.ask_after(&asked).await;
    assert_eq!(run.gave().await, Vec::<String>::new(), "nothing was run");
    assert_eq!(given(&next), ["STRIPE_TEST_KEY"]);
    run.once(next.id, None).await;
    run.completed().await;
    assert_eq!(run.gave().await, ["STRIPE_TEST_KEY"]);
}

/// A run that goes on after a restart takes the grants in force then, like
/// one that starts: you made them.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_is_given_a_secret_granted_meanwhile_only_once_its_resumed() {
    for resumed in [false, true] {
        let mut run = Started::with(
            &bot(&["true"], &[PRINT]),
            [command("echo one"), command(PRINT), FakeTurn::text("Done.")],
        )
        .await;
        let asked = run.ask().await;
        run.change(&bot(&["true", PRINT], &[PRINT])).await;
        if resumed {
            run.restart().await;
        }
        run.once(asked.id, None).await;
        run.completed().await;
        let expected: &[&str] = if resumed { &["STRIPE_TEST_KEY"] } else { &[] };
        assert_eq!(run.gave().await, expected, "resumed: {resumed}");
    }
}

/// The factory can't be loaded, so Forge can't tell whether the bot still
/// has the key. The bot is still told that you said no, or that a rule
/// does: it would try again once the files are right.
#[tokio::test(flavor = "multi_thread")]
async fn a_no_is_told_as_one_while_the_factory_cant_be_loaded() {
    let mut run = Started::with(
        &bot(&[PRINT], &[]),
        [command(PRINT), FakeTurn::text("Done.")],
    )
    .await;
    let asked = run.ask().await;
    run.change("nonsense").await;
    resolve(&run.client, asked.id, GrantScope::Deny, None)
        .await
        .expect("denied");
    run.completed().await;
    let told = last_results(&run.d).pop().expect("a result");
    assert!(told.contains("You denied this"), "{told}");

    let never = bot(&[PRINT], &[PRINT]).replace("always", "never");
    let mut run = Started::with(
        &never,
        [command("echo one"), command(PRINT), FakeTurn::text("Done.")],
    )
    .await;
    let asked = run.ask().await;
    run.change("nonsense").await;
    resolve(&run.client, asked.id, GrantScope::Deny, None)
        .await
        .expect("denied");
    run.completed().await;
    let told = last_results(&run.d).pop().expect("a result");
    assert!(told.contains("never allowed"), "{told}");
}

/// Your no is told first, too, when the file changed while you were asked:
/// told only to read it again, the bot would ask you again.
#[tokio::test(flavor = "multi_thread")]
async fn a_no_to_a_write_is_told_as_one_though_the_file_changed() {
    let args = |content: &str| serde_json::json!({ "path": "a.txt", "content": content });
    let d = Daemon::start_with(
        [
            FakeTurn::call("", "write_file", &args("mine\n")),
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
    forge_testkit::write(project.path(), "a.txt", "yours\n");
    resolve(&client, asked.id, GrantScope::Deny, None)
        .await
        .expect("denied");
    event(&mut notes, "run.completed", "run:1").await;
    let told = last_results(&d).pop().expect("a result");
    assert!(told.contains("You denied this"), "{told}");
}
