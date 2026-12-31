//! Updating an installed template (ADR 26): each file sorted by who changed
//! it since it was installed, the template's changes taken, yours kept,
//! a file you both changed kept unless you take it; shown first, applied
//! only as shown.

use crate::bot_refusals::keeps_a_rule_for;
use crate::harness::{Daemon, approvals, git, rpc};
use crate::installing::{install, preview, repository};
use crate::memories::{kept_by, list};
use crate::templates::{RETRO, switched};
use forge::Client;
use forge_core::template::ForgeLock;
use forge_proto::{
    Ask, ChangedBy, RoutineInfo, RoutineSwitch, TemplateInstalled, TemplateUpdate,
    TemplateUpdateParams, code, method,
};
use serde_json::json;
use std::path::Path;

const SYSTEM: &str = "bots/retro-bot/system.md";
const SKILL: &str = "skills/retro/SKILL.md";
const OLD: &str = "skills/retro/old.md";
const LOOK_BACK: &str = "routines/look-back.toml";
const BOT: &str = "bots/retro-bot/bot.toml";

/// A factory with the `retro` template installed from `repo`, which holds
/// it and `extra`.
async fn installed(repo: &Path, extra: &[(&str, &str)]) -> (Daemon, Client) {
    let mut files: Vec<(&str, &str)> = RETRO.to_vec();
    files.extend_from_slice(extra);
    repository(repo, &files);
    let d = Daemon::start([]).await;
    let client = d.client().await;
    let shown = preview(&client, repo).await;
    let _: TemplateInstalled = client
        .call(method::TEMPLATE_INSTALL, install(repo, &shown))
        .await
        .expect("installed");
    (d, client)
}

fn params(take: &[&str]) -> TemplateUpdateParams {
    TemplateUpdateParams {
        factory: None,
        name: "retro".into(),
        at: None,
        take: take.iter().map(ToString::to_string).collect(),
        commit: None,
        digest: None,
    }
}

async fn shown(client: &Client, take: &[&str]) -> TemplateUpdate {
    client
        .call(method::TEMPLATE_UPDATE, params(take))
        .await
        .expect("an update shown")
}

/// Apply what `u` showed, with the files `take` taken.
async fn apply(
    client: &Client,
    u: &TemplateUpdate,
    take: &[&str],
) -> Result<TemplateUpdate, forge_proto::RpcError> {
    let p = TemplateUpdateParams {
        commit: Some(u.to.clone()),
        digest: Some(u.digest.clone()),
        ..params(take)
    };
    client.call(method::TEMPLATE_UPDATE, p).await.map_err(rpc)
}

fn in_factory(d: &Daemon, rel: &str) -> Option<String> {
    std::fs::read_to_string(d.factory_path().join("templates/retro").join(rel)).ok()
}

fn locked(d: &Daemon) -> String {
    let text = std::fs::read_to_string(d.factory_path().join("forge.lock")).expect("forge.lock");
    let lock = ForgeLock::parse(&text).expect("a lock");
    lock.get("retro").expect("pinned").commit.clone()
}

/// Each file one of you changed, by path: who did and whether it's taken.
fn sorted(u: &TemplateUpdate) -> Vec<(&str, ChangedBy, bool)> {
    u.files
        .iter()
        .map(|f| (f.path.as_str(), f.by, f.taken))
        .collect()
}

/// A commit in `repo`'s folder `retro` writing `files` and removing
/// `gone`; its hash.
fn commit(repo: &Path, files: &[(&str, &str)], gone: &[&str]) -> String {
    for rel in gone {
        std::fs::remove_file(repo.join("retro").join(rel)).expect("there");
    }
    repository(repo, files)
}

#[tokio::test(flavor = "multi_thread")]
async fn an_update_takes_the_templates_changes_and_keeps_yours() {
    let repo = tempfile::tempdir().unwrap();
    let notes = "---\nname: notes\ndescription: Notes.\n---\n";
    let (d, client) = installed(
        repo.path(),
        &[(OLD, "Old notes."), ("skills/notes/SKILL.md", notes)],
    )
    .await;
    let first = locked(&d);
    let _: RoutineInfo = client
        .call(method::ROUTINE_ENABLE, json!({ "name": "look-back" }))
        .await
        .expect("switched on");
    forge_testkit::write(
        d.factory_path(),
        &format!("templates/retro/{SYSTEM}"),
        "Mine.",
    );
    let look_back = "[routine]\nname = \"look-back\"\n[trigger]\non = \"commit\"\n\
                     [action]\nbot = \"retro-bot\"\ninstruction = \"Look back further.\"\n";
    let skill =
        "---\nname: retro\ndescription: How a retro goes.\n---\n# Retro\n\nWhat slowed us.\n";
    let next = commit(
        repo.path(),
        &[
            (SKILL, skill),
            (LOOK_BACK, look_back),
            ("skills/retro/steps.md", "1. Look."),
        ],
        &[OLD, "skills/notes/SKILL.md"],
    );

    let u = shown(&client, &[]).await;
    assert_eq!(u.refused, Vec::<String>::new());
    assert_eq!(
        (u.from.as_str(), u.to.as_str()),
        (first.as_str(), next.as_str())
    );
    assert_eq!(
        sorted(&u),
        [
            (SYSTEM, ChangedBy::Yours, false),
            (LOOK_BACK, ChangedBy::Theirs, true),
            ("skills/notes/SKILL.md", ChangedBy::Theirs, true),
            (SKILL, ChangedBy::Theirs, true),
            (OLD, ChangedBy::Theirs, true),
            ("skills/retro/steps.md", ChangedBy::Theirs, true),
        ]
    );
    assert_eq!(u.switched_off, ["look-back"]);
    assert!(!u.applied);
    // Shown only: nothing written.
    assert_eq!(in_factory(&d, OLD).as_deref(), Some("Old notes."));
    assert_eq!(locked(&d), first);
    assert_eq!(switched(&client, "look-back").await, RoutineSwitch::On);

    let done = apply(&client, &u, &[]).await.expect("applied");
    assert!(done.applied);
    assert_eq!(
        done.removed,
        [
            "templates/retro/skills/notes/SKILL.md".to_string(),
            format!("templates/retro/{OLD}")
        ]
    );
    // A folder it leaves empty goes too.
    assert!(
        !d.factory_path()
            .join("templates/retro/skills/notes")
            .exists()
    );
    assert!(
        done.written.contains(&"forge.lock".to_string()),
        "{:?}",
        done.written
    );
    assert_eq!(in_factory(&d, SKILL).as_deref(), Some(skill));
    assert_eq!(in_factory(&d, LOOK_BACK).as_deref(), Some(look_back));
    assert_eq!(
        in_factory(&d, "skills/retro/steps.md").as_deref(),
        Some("1. Look.")
    );
    assert_eq!(in_factory(&d, SYSTEM).as_deref(), Some("Mine."));
    assert_eq!(in_factory(&d, OLD), None);
    assert_eq!(locked(&d), next);
    // A changed routine runs again only when you switch it on, and
    // nothing Forge wrote waits for your trust.
    assert_eq!(switched(&client, "look-back").await, RoutineSwitch::Off);
    let asks = approvals(&client).await;
    assert!(
        !asks.iter().any(|a| matches!(a.ask, Ask::Trust(_))),
        "{asks:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_you_both_changed_stays_yours_unless_you_take_it() {
    let repo = tempfile::tempdir().unwrap();
    let (d, client) = installed(repo.path(), &[]).await;
    forge_testkit::write(
        d.factory_path(),
        &format!("templates/retro/{SYSTEM}"),
        "Mine.",
    );
    commit(repo.path(), &[(SYSTEM, "Theirs.")], &[]);

    let kept = shown(&client, &[]).await;
    let [file] = kept.files.as_slice() else {
        panic!("one file: {kept:?}");
    };
    assert_eq!((file.by, file.taken), (ChangedBy::Both, false));
    assert_eq!(
        (
            file.base.as_deref(),
            file.yours.as_deref(),
            file.theirs.as_deref()
        ),
        (
            Some("Run retros, one a week."),
            Some("Mine."),
            Some("Theirs.")
        )
    );
    assert_eq!(kept.base_unread, None);

    // Only a file you both changed is taken by name.
    let e = client
        .call::<_, TemplateUpdate>(method::TEMPLATE_UPDATE, params(&[SKILL]))
        .await
        .map_err(rpc)
        .expect_err("only you changed it, or neither did");
    assert_eq!(e.code, code::INVALID_PARAMS);
    assert!(
        e.message
            .contains("isn't a file you and the template both changed"),
        "{e:?}"
    );

    // What's applied is what was shown: taking a file it wasn't shown with
    // changes nothing.
    let taken = shown(&client, &[SYSTEM]).await;
    assert!(taken.files[0].taken);
    assert_ne!(taken.digest, kept.digest);
    let e = apply(&client, &kept, &[SYSTEM])
        .await
        .expect_err("not what was shown");
    assert_eq!(e.code, code::CONFLICT);
    assert!(e.message.contains("preview it again"), "{e:?}");
    assert_eq!(in_factory(&d, SYSTEM).as_deref(), Some("Mine."));

    apply(&client, &taken, &[SYSTEM]).await.expect("applied");
    assert_eq!(in_factory(&d, SYSTEM).as_deref(), Some("Theirs."));
}

#[tokio::test(flavor = "multi_thread")]
async fn yours_stays_when_you_dont_take_the_templates() {
    let repo = tempfile::tempdir().unwrap();
    let (d, client) = installed(repo.path(), &[]).await;
    forge_testkit::write(
        d.factory_path(),
        &format!("templates/retro/{SYSTEM}"),
        "Mine.",
    );
    let next = commit(repo.path(), &[(SYSTEM, "Theirs.")], &[]);
    let u = shown(&client, &[]).await;
    apply(&client, &u, &[]).await.expect("applied");
    assert_eq!(in_factory(&d, SYSTEM).as_deref(), Some("Mine."));
    assert_eq!(locked(&d), next);
    // Changed since it was shown: shown again first.
    commit(
        repo.path(),
        &[(SKILL, "---\nname: retro\ndescription: Retros.\n---\n")],
        &[],
    );
    let u = shown(&client, &[]).await;
    forge_testkit::write(
        d.factory_path(),
        &format!("templates/retro/{SKILL}"),
        "---\nname: retro\ndescription: Mine too.\n---\n",
    );
    let e = apply(&client, &u, &[])
        .await
        .expect_err("your copy changed");
    assert_eq!(e.code, code::CONFLICT);
    assert!(e.message.contains("preview it again"), "{e:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_commit_that_cant_be_read_any_more_is_said_not_shown() {
    let repo = tempfile::tempdir().unwrap();
    let (d, client) = installed(repo.path(), &[]).await;
    forge_testkit::write(
        d.factory_path(),
        &format!("templates/retro/{SYSTEM}"),
        "Mine.",
    );
    // History rewritten: the commit installed is gone from the repository.
    let branch = git(repo.path(), &["branch", "--show-current"]);
    git(repo.path(), &["checkout", "-q", "--orphan", "fresh"]);
    forge_testkit::write(repo.path(), &format!("retro/{SYSTEM}"), "Theirs.");
    git(repo.path(), &["add", "-A"]);
    git(repo.path(), &["commit", "-q", "-m", "fresh"]);
    git(repo.path(), &["branch", "-q", "-D", &branch]);
    git(repo.path(), &["reflog", "expire", "--expire=now", "--all"]);
    git(repo.path(), &["gc", "-q", "--prune=now"]);

    let u = shown(&client, &[]).await;
    assert!(u.base_unread.is_some(), "{u:?}");
    let [file] = u.files.as_slice() else {
        panic!("one file: {u:?}");
    };
    assert_eq!((file.by, file.base.as_deref()), (ChangedBy::Both, None));
}

/// The base shown is the text `forge.lock` holds the hash of, or none.
#[tokio::test(flavor = "multi_thread")]
async fn a_base_that_isnt_what_the_lock_holds_is_said_not_shown() {
    let repo = tempfile::tempdir().unwrap();
    let (d, client) = installed(repo.path(), &[]).await;
    let lock = d.factory_path().join("forge.lock");
    let text = std::fs::read_to_string(&lock).expect("forge.lock");
    let held = ForgeLock::parse(&text).expect("a lock");
    let hash = &held.get("retro").expect("pinned").files[SYSTEM];
    std::fs::write(&lock, text.replace(hash.as_str(), &"0".repeat(64))).expect("written");
    commit(repo.path(), &[(SYSTEM, "Theirs.")], &[]);
    let u = shown(&client, &[]).await;
    let [file] = u.files.as_slice() else {
        panic!("one file: {u:?}");
    };
    assert_eq!((file.by, file.base.as_deref()), (ChangedBy::Both, None));
    let why = u.base_unread.expect("said");
    assert!(why.contains("isn't what forge.lock holds for"), "{why}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bot_the_update_widens_shows_its_permissions_before_and_after() {
    let repo = tempfile::tempdir().unwrap();
    let (_d, client) = installed(repo.path(), &[]).await;
    let wider = "[bot]\nid = \"retro-bot\"\nname = \"Retro bot\"\n[context]\nskills = [\"retro\"]\n\
                 [permissions]\ncommands = [{ rule = \"cargo test\", mode = \"always\" }]\n";
    commit(repo.path(), &[(BOT, wider)], &[]);
    let u = shown(&client, &[]).await;
    let [bot] = u.bots.as_slice() else {
        panic!("one bot: {u:?}");
    };
    assert_eq!(bot.id, "retro-bot");
    assert!(
        bot.after.contains("cargo test") && !bot.before.contains("cargo test"),
        "{bot:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_guarded_file_changed_outside_forge_refuses_the_update() {
    let repo = tempfile::tempdir().unwrap();
    let (d, client) = installed(repo.path(), &[]).await;
    let narrowed = "[bot]\nid = \"retro-bot\"\nname = \"Retro bot\"\n[context]\nskills = [\"retro\"]\n\
                    [permissions]\nsandbox = \"always\"\n";
    forge_testkit::write(
        d.factory_path(),
        &format!("templates/retro/{BOT}"),
        narrowed,
    );
    commit(repo.path(), &[(SYSTEM, "Theirs.")], &[]);
    let u = shown(&client, &[]).await;
    assert!(
        u.refused.iter().any(
            |r| r.contains("templates/retro/bots/retro-bot/bot.toml was changed outside Forge")
        ),
        "{:?}",
        u.refused
    );
    let e = apply(&client, &u, &[]).await.expect_err("refused");
    assert_eq!(e.code, code::CONFLICT);
    assert_eq!(
        in_factory(&d, SYSTEM).as_deref(),
        Some("Run retros, one a week.")
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_update_the_factory_wouldnt_load_with_is_refused() {
    let repo = tempfile::tempdir().unwrap();
    let (d, client) = installed(repo.path(), &[]).await;
    // Its bot gone while a routine still starts it: a guarded file removed
    // isn't in force any more.
    commit(repo.path(), &[], &[BOT, SYSTEM]);
    let u = shown(&client, &[]).await;
    assert_eq!(
        sorted(&u),
        [
            (BOT, ChangedBy::Theirs, true),
            (SYSTEM, ChangedBy::Theirs, true)
        ]
    );
    assert!(
        u.refused.join("\n").contains("retro-bot"),
        "{:?}",
        u.refused
    );
    let e = apply(&client, &u, &[]).await.expect_err("refused");
    assert_eq!(e.code, code::CONFLICT);
    assert!(in_factory(&d, BOT).is_some());
}

#[tokio::test(flavor = "multi_thread")]
async fn what_isnt_an_update_of_the_template_is_refused() {
    let repo = tempfile::tempdir().unwrap();
    let (d, client) = installed(repo.path(), &[]).await;
    let other = TemplateUpdateParams {
        name: "nothing".into(),
        ..params(&[])
    };
    let e = client
        .call::<_, TemplateUpdate>(method::TEMPLATE_UPDATE, other)
        .await
        .map_err(rpc)
        .expect_err("not installed");
    assert_eq!(e.code, code::NOT_FOUND);

    // A secret, which a template never holds.
    commit(
        repo.path(),
        &[(
            SYSTEM,
            "Use ghp_0123456789abcdefghijABCDEFGHIJ012345 to push.",
        )],
        &[],
    );
    let u = shown(&client, &[]).await;
    assert!(
        u.refused.iter().any(|r| r.contains("looks like a secret")),
        "{u:?}"
    );

    // Another template's name.
    let renamed = "[template]\nname = \"retro2\"\nauthor = \"Forge\"\nversion = \"2.0.0\"\n\
                   description = \"Retros.\"\n";
    commit(
        repo.path(),
        &[("template.toml", renamed), (SYSTEM, "Theirs.")],
        &[],
    );
    let e = client
        .call::<_, TemplateUpdate>(method::TEMPLATE_UPDATE, params(&[]))
        .await
        .map_err(rpc)
        .expect_err("another template");
    assert_eq!(e.code, code::CONFLICT);
    assert!(
        e.message.contains("an update keeps a template's name"),
        "{e:?}"
    );
    assert_eq!(
        in_factory(&d, SYSTEM).as_deref(),
        Some("Run retros, one a week.")
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_guarded_file_the_template_removes_asks_nothing_after() {
    let repo = tempfile::tempdir().unwrap();
    let (d, client) = installed(repo.path(), &[]).await;
    commit(repo.path(), &[], &[LOOK_BACK]);
    let u = shown(&client, &[]).await;
    assert_eq!(sorted(&u), [(LOOK_BACK, ChangedBy::Theirs, true)]);
    let done = apply(&client, &u, &[]).await.expect("applied");
    assert_eq!(done.removed, [format!("templates/retro/{LOOK_BACK}")]);
    assert_eq!(in_factory(&d, LOOK_BACK), None);
    let asks = approvals(&client).await;
    assert!(
        !asks.iter().any(|a| matches!(a.ask, Ask::Trust(_))),
        "{asks:?}"
    );
}

/// What you kept is still yours at the next update, and a routine an
/// update doesn't change keeps its switch.
#[tokio::test(flavor = "multi_thread")]
async fn what_you_kept_stays_yours_at_the_next_update() {
    let repo = tempfile::tempdir().unwrap();
    let (d, client) = installed(repo.path(), &[]).await;
    forge_testkit::write(
        d.factory_path(),
        &format!("templates/retro/{SYSTEM}"),
        "Mine.",
    );
    commit(repo.path(), &[("skills/retro/steps.md", "1. Look.")], &[]);
    let u = shown(&client, &[]).await;
    apply(&client, &u, &[]).await.expect("applied");
    let _: RoutineInfo = client
        .call(method::ROUTINE_ENABLE, json!({ "name": "look-back" }))
        .await
        .expect("switched on");
    commit(
        repo.path(),
        &[("skills/retro/steps.md", "1. Look.\n2. Say.")],
        &[],
    );
    let again = shown(&client, &[]).await;
    assert_eq!(
        sorted(&again),
        [
            (SYSTEM, ChangedBy::Yours, false),
            ("skills/retro/steps.md", ChangedBy::Theirs, true),
        ]
    );
    assert_eq!(again.switched_off, Vec::<String>::new());
    apply(&client, &again, &[]).await.expect("applied");
    assert_eq!(switched(&client, "look-back").await, RoutineSwitch::On);
    assert_eq!(in_factory(&d, SYSTEM).as_deref(), Some("Mine."));
}

/// A copy that has the template's changes already (written by hand, or
/// by an update a crash cut short) is pinned to the new commit, so the
/// template's next change is its own, not one you both made.
#[tokio::test(flavor = "multi_thread")]
async fn a_copy_that_has_the_templates_changes_already_is_pinned() {
    let repo = tempfile::tempdir().unwrap();
    let (d, client) = installed(repo.path(), &[]).await;
    forge_testkit::write(
        d.factory_path(),
        &format!("templates/retro/{SYSTEM}"),
        "Theirs.",
    );
    let next = commit(repo.path(), &[(SYSTEM, "Theirs.")], &[]);
    let u = shown(&client, &[]).await;
    assert!(u.files.is_empty(), "{u:?}");
    assert_ne!(u.from, u.to);
    let done = apply(&client, &u, &[]).await.expect("pinned");
    assert_eq!(done.written, ["forge.lock"]);
    assert_eq!(locked(&d), next);
    commit(repo.path(), &[(SYSTEM, "Theirs, again.")], &[]);
    let again = shown(&client, &[]).await;
    assert_eq!(sorted(&again), [(SYSTEM, ChangedBy::Theirs, true)]);
}

/// A routine keeps running only as you switched it on: one whose
/// bot the update changes is switched off too, the factory's own as well.
#[tokio::test(flavor = "multi_thread")]
async fn a_routine_whose_bot_the_update_changes_is_switched_off() {
    let repo = tempfile::tempdir().unwrap();
    let (d, client) = installed(repo.path(), &[]).await;
    let (client, mut notes) = {
        drop(client);
        d.watcher().await
    };
    std::fs::create_dir_all(d.factory_path().join("routines")).expect("made");
    let mine = "[routine]\nname = \"mine\"\n[trigger]\non = \"commit\"\n\
                [action]\nbot = \"retro-bot\"\ninstruction = \"Look.\"\n";
    let path = d.factory_path().join("routines/mine.toml");
    crate::secrets::trusted(&client, &mut notes, &path, mine).await;
    let _: RoutineInfo = client
        .call(method::ROUTINE_ENABLE, json!({ "name": "look-back" }))
        .await
        .expect("switched on");
    assert_eq!(switched(&client, "mine").await, RoutineSwitch::On);
    commit(repo.path(), &[(SYSTEM, "Run retros, every day.")], &[]);
    let u = shown(&client, &[]).await;
    assert_eq!(u.switched_off, ["look-back", "mine"]);
    apply(&client, &u, &[]).await.expect("applied");
    assert_eq!(switched(&client, "look-back").await, RoutineSwitch::Off);
    assert_eq!(switched(&client, "mine").await, RoutineSwitch::Off);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_apply_must_name_the_whole_commit_and_its_digest() {
    let repo = tempfile::tempdir().unwrap();
    let (_d, client) = installed(repo.path(), &[]).await;
    commit(repo.path(), &[(SYSTEM, "Theirs.")], &[]);
    let u = shown(&client, &[]).await;
    let e = client
        .call::<_, TemplateUpdate>(
            method::TEMPLATE_UPDATE,
            TemplateUpdateParams {
                at: Some("--upload-pack=touch".into()),
                ..params(&[])
            },
        )
        .await
        .map_err(rpc)
        .expect_err("an option");
    assert_eq!(e.code, code::INVALID_PARAMS, "{e:?}");
    let wrong = [
        (
            Some(u.to[..12].to_string()),
            Some(u.digest.clone()),
            None,
            "in full",
        ),
        (
            Some(u.to.clone()),
            Some(u.digest.clone()),
            Some("main"),
            "not `at`",
        ),
        (Some(u.to.clone()), None, None, "both"),
        (None, Some(u.digest.clone()), None, "both"),
    ];
    for (commit, digest, at, said) in wrong {
        let p = TemplateUpdateParams {
            commit,
            digest,
            at: at.map(ToString::to_string),
            ..params(&[])
        };
        let e = client
            .call::<_, TemplateUpdate>(method::TEMPLATE_UPDATE, p)
            .await
            .map_err(rpc)
            .expect_err(said);
        assert_eq!(e.code, code::INVALID_PARAMS, "{said}");
        assert!(e.message.contains(said), "{said}: {e:?}");
    }
}

/// Your copy is read as the loader reads it: a name starting with `.`
/// isn't the template's, and a link or too many files stop the update.
#[tokio::test(flavor = "multi_thread")]
async fn your_copy_is_read_only_as_plain_files() {
    let repo = tempfile::tempdir().unwrap();
    let hidden = "skills/retro/.hidden";
    let (d, client) = installed(repo.path(), &[(hidden, "The template's.")]).await;
    let copy = d.factory_path().join("templates/retro");
    std::fs::write(copy.join(".DS_Store"), [0xff_u8, 0xfe, 0]).expect("written");
    commit(repo.path(), &[(SYSTEM, "Theirs.")], &[]);
    let u = shown(&client, &[]).await;
    assert_eq!(sorted(&u), [(SYSTEM, ChangedBy::Theirs, true)]);
    // A name starting with `.` that the template has, or now adds, is
    // read as any other.
    std::fs::write(copy.join(hidden), "Mine.").expect("written");
    let added = "skills/retro/.added";
    std::fs::write(copy.join(added), "Mine too.").expect("written");
    commit(repo.path(), &[(added, "The template's too.")], &[]);
    let u = shown(&client, &[]).await;
    assert_eq!(
        sorted(&u),
        [
            (SYSTEM, ChangedBy::Theirs, true),
            (added, ChangedBy::Both, false),
            (hidden, ChangedBy::Yours, false),
        ]
    );

    let elsewhere = tempfile::tempdir().unwrap();
    std::fs::write(elsewhere.path().join("notes.md"), "Elsewhere.").expect("written");
    std::os::unix::fs::symlink(
        elsewhere.path().join("notes.md"),
        copy.join("skills/retro/notes.md"),
    )
    .expect("linked");
    let e = client
        .call::<_, TemplateUpdate>(method::TEMPLATE_UPDATE, params(&[]))
        .await
        .map_err(rpc)
        .expect_err("a link");
    assert!(
        e.message
            .contains("isn't a plain file in the factory folder; Forge won't update"),
        "{e:?}"
    );
    std::fs::remove_file(copy.join("skills/retro/notes.md")).expect("unlinked");

    for n in 0..=forge_core::template::MAX_FILES {
        std::fs::write(copy.join(format!("skills/retro/{n}.md")), "x").expect("written");
    }
    let e = client
        .call::<_, TemplateUpdate>(method::TEMPLATE_UPDATE, params(&[]))
        .await
        .map_err(rpc)
        .expect_err("too many");
    assert!(e.message.contains("holds more than"), "{e:?}");
}

const NOTES: &[(&str, &str)] = &[
    (
        "bots/notes/bot.toml",
        "[bot]\nid = \"notes\"\nname = \"Notes\"\n",
    ),
    ("bots/notes/system.md", "Keep notes."),
];

/// A newer commit brings a bot whose id an earlier one had: the preview says
/// which rule it would have and that the memories go. They go as it's
/// applied, and those of a bot the template had already stay.
#[tokio::test(flavor = "multi_thread")]
async fn a_bot_an_update_brings_starts_without_an_earlier_ones_memories() {
    let repo = tempfile::tempdir().unwrap();
    let (mut d, client) = installed(repo.path(), &[]).await;
    drop(client);
    keeps_a_rule_for(&mut d, "notes", "always").await;
    kept_by(&d, "notes", "Notes are in Dutch.").await;
    kept_by(&d, "retro-bot", "Retros are on Friday.").await;
    let client = d.client().await;
    commit(repo.path(), NOTES, &[]);

    let u = shown(&client, &[]).await;
    assert_eq!(u.refused, Vec::<String>::new());
    let [new] = &*u.new_bots else {
        panic!("one is new: {:?}", u.new_bots)
    };
    assert_eq!(
        (new.id.as_str(), new.grants.len(), new.memories),
        ("notes", 1, 1)
    );
    assert_eq!(list(&client, "notes").await.count, 1);

    let done = apply(&client, &u, &[]).await.expect("applied");
    assert!(done.applied);
    assert_eq!(list(&client, "notes").await.count, 0);
    assert_eq!(list(&client, "retro-bot").await.count, 1);

    // It's the template's now: what it learns stays at the next one.
    kept_by(&d, "notes", "Mine.").await;
    commit(
        repo.path(),
        &[("bots/notes/system.md", "Keep them short.")],
        &[],
    );
    let u = shown(&client, &[]).await;
    assert_eq!(u.new_bots, []);
    apply(&client, &u, &[]).await.expect("applied");
    assert_eq!(list(&client, "notes").await.count, 1);
}

/// The folder of a bot with a new one's id is back and waits for your trust.
#[tokio::test(flavor = "multi_thread")]
async fn a_bot_that_came_back_loses_nothing_to_one_an_update_brings() {
    let repo = tempfile::tempdir().unwrap();
    let (d, client) = installed(repo.path(), &[]).await;
    kept_by(&d, "notes", "Notes are in Dutch.").await;
    for (rel, text) in NOTES {
        forge_testkit::write(d.factory_path(), rel, text);
    }
    commit(repo.path(), NOTES, &[]);
    let u = shown(&client, &[]).await;
    let said = "bots/notes is in the factory folder already";
    assert!(
        u.refused.iter().any(|why| why.contains(said)),
        "{:?}",
        u.refused
    );
    let refused = apply(&client, &u, &[]).await.expect_err("it came back");
    assert!(refused.message.contains(said), "{}", refused.message);
    assert_eq!(list(&client, "notes").await.count, 1);
}

/// A bot of the template that waits for your trust isn't loaded, and isn't
/// new either: there's no update before you answered, and its memories stay.
#[tokio::test(flavor = "multi_thread")]
async fn a_template_whose_bot_waits_for_your_trust_isnt_updated() {
    let repo = tempfile::tempdir().unwrap();
    let (mut d, client) = installed(repo.path(), &[]).await;
    kept_by(&d, "retro-bot", "Retros are on Friday.").await;
    drop(client);
    let mine = "[bot]\nid = \"retro-bot\"\nname = \"Mine\"\n[context]\nskills = [\"retro\"]\n";
    forge_testkit::write(
        d.factory_path(),
        "templates/retro/bots/retro-bot/bot.toml",
        mine,
    );
    d.restart().await;
    let client = d.client().await;
    commit(repo.path(), &[("skills/retro/more.md", "More.")], &[]);
    let u = shown(&client, &[]).await;
    let refused = apply(&client, &u, &[]).await.expect_err("it waits");
    assert!(
        refused.message.contains("waits for your answer"),
        "{}",
        refused.message
    );
    assert_eq!(list(&client, "retro-bot").await.count, 1);
}
