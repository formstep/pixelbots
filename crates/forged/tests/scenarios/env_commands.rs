//! `env NAME=value command` (spec §8.2): Forge sets the variables and starts
//! the command itself, and holds it to all the command alone is held to: a
//! `never`, git's forms and safety net, its secrets. Any other way of
//! starting a program through `env` is refused.

use crate::harness::{
    Daemon, approval_notices, bot_toml, command, event, history, next_ask_of, permission, post,
    resolve,
};
use crate::secrets::set;
use forge_llm::FakeTurn;
use forge_proto::{ApprovalKind, AskTarget, GrantScope, Keep};
use std::path::Path;

/// A script in `dir` that writes what it's given into `said.txt`.
fn script(dir: &Path) {
    let says = "#!/bin/sh\nprintf '%s|%s' \"$GREETING\" \"$KEPT\" > said.txt\n";
    forge_testkit::write(dir, "show.sh", says);
    let runs = std::os::unix::fs::PermissionsExt::from_mode(0o755);
    std::fs::set_permissions(dir.join("show.sh"), runs).expect("it may run");
}

/// What `env` starts runs with the variable set, and with its secret, after
/// an ask that shows both. A rule that allows the command alone doesn't
/// allow it, and none is kept for it: a variable can change what any
/// program does.
#[tokio::test(flavor = "multi_thread")]
async fn a_variable_reaches_the_command_after_you_ok_it() {
    let line = "env GREETING='hi there' ./show.sh";
    let d = Daemon::start_with([command(line), FakeTurn::text("Done.")], |f| {
        let rules = "[permissions]\ncommands = [{ rule = \"./show.sh\", mode = \"always\" }]\n\
                     secrets = [{ name = \"KEPT\", commands = [\"./show.sh\"] }]";
        bot_toml(f, "developer", rules);
    })
    .await;
    let project = tempfile::tempdir().expect("a project");
    script(project.path());
    d.link(project.path()).await;
    let (client, mut notes) = d.watcher().await;
    set(&client, "KEPT", "kept-in-the-keychain-1")
        .await
        .expect("set");
    post(&client, "all", "@developer go").await;
    let asked = next_ask_of(&client, &mut notes, ApprovalKind::Permission).await;
    let p = permission(&asked);
    let AskTarget::Command {
        line: shown, given, ..
    } = &p.target
    else {
        panic!("{asked:?}");
    };
    assert_eq!(shown, "env 'GREETING=hi there' ./show.sh");
    assert_eq!(given.len(), 1, "{given:?}");
    assert_eq!(given[0].secrets, ["KEPT"]);
    assert!(
        matches!(&p.keep, Keep::OnlyOnce(why) if why.contains("sets a variable")),
        "{:?}",
        p.keep
    );
    for kept in [GrantScope::Run, GrantScope::Mac, GrantScope::Team] {
        resolve(&client, asked.id, kept, None)
            .await
            .expect_err("no rule says a variable");
    }
    resolve(&client, asked.id, GrantScope::Once, None)
        .await
        .expect("OK'd");
    event(&mut notes, "run.completed", "run:1").await;
    let said = std::fs::read_to_string(project.path().join("said.txt")).expect("it ran");
    assert_eq!(said, "hi there|kept-in-the-keychain-1");
}

/// A `never`, git's forms and safety net, and the secret a command is
/// given hold for what `env` starts, by any path or case; `env`'s own
/// options and a second `env` aren't read. Nothing is asked or run, and
/// nothing of a secret is shown.
#[tokio::test(flavor = "multi_thread")]
async fn what_env_starts_is_refused_as_itself() {
    let lines = [
        "env A=1 rm -rf keep",
        "env A=1 /bin/RM -rf keep",
        "env A=1 git reset --hard",
        "env HOME=. git status",
        "env A=1 git config core.fsmonitor x",
        "/usr/bin/env A=1 rm -rf keep",
        "ENV A=1 env rm -rf keep",
        "env -i rm -rf keep",
        "env -u A rm -rf keep",
        "env ./check.sh=1 rm -rf keep",
        "env GIT_CONFIG_COUNT=0 rm -rf keep",
        "env PATH=. rm -rf keep",
        "env KEPT=mine ./show.sh",
        "env PASS=correct horse battery ./show.sh",
        "env A=1 forge browser snapshot",
        "env A=1 /usr/local/bin/FORGED",
    ];
    let turns = lines.map(command).into_iter();
    let d = Daemon::start_with(turns.chain([FakeTurn::text("Done.")]), |f| {
        let rules = "[permissions]\ncommands = [{ rule = \"rm …\", mode = \"never\" }]\n\
                     secrets = [{ name = \"KEPT\", commands = [\"./show.sh\"] }]\n\
                     git = { read = \"always\", write = \"always\" }";
        bot_toml(f, "developer", rules);
    })
    .await;
    let project = tempfile::tempdir().expect("a project");
    crate::git::repo(project.path());
    forge_testkit::write(project.path(), "a.txt", "two, not committed\n");
    forge_testkit::write(project.path(), "keep/b.txt", "b\n");
    forge_testkit::write(project.path(), ".env", "PASS=\"correct horse battery\"\n");
    script(project.path());
    d.link(project.path()).await;
    let (client, mut notes) = d.watcher().await;
    // Set, so that only setting it refuses the line that does.
    set(&client, "KEPT", "kept-in-the-keychain-1")
        .await
        .expect("set");
    post(&client, "all", "@developer go").await;
    event(&mut notes, "run.completed", "run:1").await;
    let told = crate::harness::last_results(&d);
    assert_eq!(told.len(), lines.len(), "{told:#?}");
    for (line, told) in lines.iter().zip(&told) {
        let told = told.to_lowercase();
        let refused = told.contains("can't be run") || told.contains("nothing was run");
        assert!(refused, "{line}: {told}");
        if line.contains("KEPT=") {
            assert!(told.contains("a secret forge gives it"), "{line}: {told}");
        }
    }
    assert!(project.path().join("keep/b.txt").exists(), "rm ran");
    let a = std::fs::read_to_string(project.path().join("a.txt")).expect("a.txt");
    assert_eq!(a, "two, not committed\n", "the reset ran");
    let config = std::fs::read_to_string(project.path().join(".git/config")).expect("config");
    assert!(!config.contains("fsmonitor"), "{config}");
    assert!(!project.path().join("said.txt").exists(), "show.sh ran");
    assert_eq!(
        format!("{:?}", approval_notices(&client, "all").await),
        "[]"
    );
    let seen = format!("{:?}", history(&client, "all").await);
    assert!(!seen.contains("horse"), "{seen}");
}
