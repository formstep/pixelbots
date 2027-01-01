//! A factory from before projects had the chat (ADR 46): its
//! `channels.toml` is refused with the commands that make each channel a
//! project, and what was said in one is the project's under its name.

use crate::harness::{
    Daemon, call, chat_seen, history, load_refused, post, projects, qa_bot, refusal, reload,
    resolve,
};
use crate::installing::{params, repository};
use crate::roll_calls::all_end;
use crate::templates::RETRO;
use forge::Client;
use forge_llm::FakeTurn;
use forge_proto::{Ask, GrantScope, MessageInfo, ProjectInfo, code, method};
use serde_json::{Map, Value, json};
use std::path::Path;

const OLD: &str = r#"[[channel]]
name = "all"
default_bot = "lead"

[[channel]]
name = "incidents"
members = ["developer"]
default_bot = "developer"
instructions = "What's `down`, and why: $HOME & \"co\"."

[[channel]]
name = "open"
"#;

/// The commands in `why`, each between backquotes from `pixelbots project`.
fn printed(why: &str) -> Vec<String> {
    let each = why.split("`pixelbots project ").skip(1);
    let ends = ["` and ", "`, then "];
    each.map(|rest| {
        let end = ends.iter().filter_map(|end| rest.find(end)).min();
        format!("pixelbots project {}", &rest[..end.expect("it ends")])
    })
    .collect()
}

/// The words `line` gives `forge`, read by a shell as you'd paste it.
fn as_a_shell_reads(line: &str) -> Vec<String> {
    let script = format!("pixelbots() {{ printf '%s\\0' \"$@\"; }}\n{line}");
    let ran = std::process::Command::new("/bin/sh")
        .args(["-c", &script])
        .output()
        .expect("a shell");
    assert!(ran.status.success(), "{line}: {ran:?}");
    let said = String::from_utf8(ran.stdout).expect("words");
    said.split_terminator('\0').map(String::from).collect()
}

/// Run `line` as `forge` does: `project new|change <name>` and its options,
/// read as the CLI reads them (its own tests parse such a line).
async fn run(client: &Client, line: &str) {
    let words = as_a_shell_reads(line);
    let [project, what, name, options @ ..] = &*words else {
        panic!("{line}: {words:?}");
    };
    assert_eq!(project, "project");
    let mut params = Map::from_iter([("name".to_string(), json!(name))]);
    for option in options.chunks(2) {
        let [option, value] = option else {
            panic!("{line}: an option without its value");
        };
        let (key, value) = match option.as_str() {
            "--bots" => ("bots", json!(value.split(',').collect::<Vec<_>>())),
            "--about" => ("about", json!(value)),
            "--folder" => ("folder", json!(value)),
            other => panic!("{line}: {other}"),
        };
        params.insert(key.into(), value);
    }
    let method = match what.as_str() {
        "new" => method::PROJECT_NEW,
        "change" => method::PROJECT_CHANGE,
        other => panic!("{line}: {other}"),
    };
    let _: ProjectInfo = call(client, method, Value::Object(params)).await;
}

/// What was said in `#incidents` while it was a channel.
async fn said_before(d: &Daemon) {
    let said = |tx: &mut forge_store::Tx<'_>| {
        forge_store::channels::ensure(tx, "incidents", "factory")?;
        let sql = "INSERT INTO messages (id, channel, author, author_kind, trust, text, created_at)
                   VALUES ('m', 'incidents', 'you', 'you', 'you', '@you: Sam is on call', 5)";
        Ok(tx.conn().execute(sql, [])?)
    };
    d.store().write(0, said).await.expect("said");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_old_channels_toml_is_refused_and_its_commands_make_the_same() {
    let mut d = Daemon::start_with([FakeTurn::text("Sam is.")], qa_bot).await;
    let _dir = d.new_project(&[]).await;
    d.stop().await;
    said_before(&d).await;
    let file = d.factory_path().join("channels.toml");
    std::fs::write(&file, OLD).expect("an older factory's");
    d.boot().await;
    let (client, mut notes) = d.watcher().await;

    // Nothing works until it's gone, and it says what makes it go.
    let hi = json!({ "channel": "all", "text": "hi" });
    let (code, why) = refusal(&client, method::CHANNEL_POST, hi).await;
    assert_eq!(code, code::CONFLICT, "{why}");
    let lines = printed(&why);
    assert_eq!(lines.len(), 2, "one for each but `all`: {why}");
    assert!(why.contains("then delete the file"), "{why}");
    run(&client, &lines[0]).await;
    // Said again, it's changed and not made twice.
    let again = printed(&load_refused(&client).await);
    assert!(
        again[0].starts_with("pixelbots project change incidents "),
        "{again:?}"
    );
    assert_eq!(again[1], lines[1]);
    for line in &again {
        run(&client, line).await;
    }
    std::fs::remove_file(&file).expect("deleted");
    reload(&client).await;

    let made = projects(&client).await;
    let is: Vec<_> = made[1..]
        .iter()
        .map(|p| (p.name.as_str(), p.bots.join(","), p.about.as_str()))
        .collect();
    let about = "What's `down`, and why: $HOME & \"co\".";
    assert_eq!(
        is,
        [
            ("incidents", "developer".to_string(), about),
            ("open", "developer,lead,qa".to_string(), "")
        ]
    );
    for made in &made[1..] {
        assert_eq!(made.folder.as_deref(), Some("app"), "it works as before");
    }

    // What was said is still there, for you and for those in it now.
    let kept: Vec<MessageInfo> = history(&client, "incidents").await;
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert_eq!(kept[0].text, "@you: Sam is on call");
    let asked = post(&client, "incidents", "@developer who is on call?").await;
    all_end(&mut notes, &asked).await;
    assert!(
        chat_seen(&d).contains("Sam is on call"),
        "{}",
        chat_seen(&d)
    );
}

/// The messages of a channel nobody makes a project of stay, to read. It's
/// no place to write in.
#[tokio::test(flavor = "multi_thread")]
async fn a_channel_that_is_no_project_keeps_its_messages_and_takes_none() {
    let mut d = Daemon::start([]).await;
    d.stop().await;
    said_before(&d).await;
    d.boot().await;
    let client = d.client().await;
    assert_eq!(history(&client, "incidents").await.len(), 1);
    for (place, said) in [
        ("incidents", "there's no project `incidents`"),
        ("nowhere", "there's no project `nowhere`"),
        ("../all", "there's no chat"),
        ("@ghost", "there's no chat `@ghost`"),
    ] {
        let hi = json!({ "channel": place, "text": "hi" });
        for method in [method::CHANNEL_POST, method::CHANNEL_PREVIEW] {
            let (code, why) = refusal(&client, method, hi.clone()).await;
            assert_eq!(code, code::NOT_FOUND, "{place}: {why}");
            assert!(why.contains(said), "{place}: {why}");
        }
    }
    assert_eq!(history(&client, "incidents").await.len(), 1);
}

/// A file that lists only `all` says nothing the factory doesn't know.
/// Trusted or not, it decides nothing.
#[tokio::test(flavor = "multi_thread")]
async fn an_old_file_that_lists_only_all_is_left_alone() {
    let all = |f: &Path| {
        let text = "[[channel]]\nname = \"all\"\ndefault_bot = \"developer\"\n";
        forge_testkit::write(f, "channels.toml", text);
    };
    let d = Daemon::start_with([FakeTurn::text("Me.")], all).await;
    let (client, mut notes) = d.watcher().await;
    let asked = post(&client, "all", "who answers?").await;
    assert_eq!(asked.runs[0].bot, "lead", "a channel has no bot of its own");
    all_end(&mut notes, &asked).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_template_with_channels_isnt_installed() {
    let channels = (
        "channels.toml",
        "[[channel]]\nname = \"retro\"\nmembers = [\"retro-bot\"]\n",
    );
    let files: Vec<_> = RETRO.iter().copied().chain([channels]).collect();
    let repo = tempfile::tempdir().expect("a repository");
    repository(repo.path(), &files);
    let d = Daemon::start([]).await;
    let client = d.client().await;
    let its = serde_json::to_value(params(repo.path())).expect("JSON");
    let (code, why) = refusal(&client, method::TEMPLATE_PREVIEW, its).await;
    assert_eq!(code, code::CONFLICT, "{why}");
    assert!(
        why.contains("`channels.toml` isn't part of a template"),
        "{why}"
    );
    assert!(!d.factory_path().join("templates").exists());
}

/// Written while forged runs, it waits for your trust like any file that
/// decided what bots may do, and is refused whatever you answer.
#[tokio::test(flavor = "multi_thread")]
async fn one_that_is_pulled_later_is_refused_trusted_or_not() {
    let d = Daemon::start([]).await;
    let client = d.client().await;
    forge_testkit::write(d.factory_path(), "channels.toml", OLD);
    for _ in 0..2 {
        let why = load_refused(&client).await;
        assert_eq!(printed(&why).len(), 2, "{why}");
        for ask in crate::harness::approvals(&client).await {
            assert!(matches!(ask.ask, Ask::Trust(_)), "{ask:?}");
            let _ = resolve(&client, ask.id, GrantScope::Once, None).await;
        }
    }
    assert_eq!(projects(&client).await.len(), 1);
}
