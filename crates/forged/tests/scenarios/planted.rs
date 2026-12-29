//! What a sandboxed command plants in its folder past the sandbox's names
//! is taken out (spec §8.6), even by a process that outlived its command.

use crate::harness::{
    Daemon, bot_toml, command, event, eventually, last_results, next_ask, post, resolve,
};
use forge_llm::FakeTurn;
use forge_proto::GrantScope;

/// A process in a session of its own outlives its command: once its output
/// is closed it moves a repository in, made in the temporary folder. The
/// run's next command takes it out, though it was there before that one:
/// that command waits for your answer, given once the repository is there.
#[tokio::test(flavor = "multi_thread")]
async fn whats_planted_after_a_command_is_taken_out_by_the_next() {
    let planter = "perl -e 'exit 0 if fork; use POSIX; setsid(); $SIG{PIPE} = q(IGNORE); \
                   while (1) { syswrite(STDOUT, \"x\") or last; select(undef,undef,undef,0.05) } \
                   my $r = \"$ENV{TMPDIR}/r\"; mkdir $r; mkdir \"$r/.git\"; rename $r, \"later\"'";
    let turns = [
        command(planter),
        command("echo hi"),
        FakeTurn::text("Done."),
    ];
    let d = Daemon::start_with(turns, |factory| {
        bot_toml(
            factory,
            "developer",
            "[permissions]\nsandbox = \"always\"\ncommands = [\
             { rule = \"perl …\", mode = \"always\" }, { rule = \"echo …\", mode = \"ask\" }]\n",
        );
    })
    .await;
    let dir = tempfile::tempdir().expect("a folder");
    let root = d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    post(&client, "all", "@developer plant").await;
    let next = next_ask(&mut notes).await;
    eventually("the repository is moved in", async || {
        root.join("later/.git").exists().then_some(())
    })
    .await;
    resolve(&client, next, GrantScope::Once, None)
        .await
        .expect("the answer is taken");
    event(&mut notes, "run.completed", "run:1").await;
    let results = last_results(&d);
    let said = results.last().expect("a result");
    assert!(said.contains("moved `later/.git`"), "{results:?}");
    assert!(!root.join("later/.git").exists());
}
