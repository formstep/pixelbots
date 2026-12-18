//! What a sandboxed command plants in its folder past the sandbox's names
//! is taken out (spec §8.6), even by a process that outlived its command.

use crate::harness::{Daemon, bot_toml, command, last_results, run_to_end};
use forge_llm::FakeTurn as Turn;
use forge_llm::FakeTurn;

/// A process in a session of its own outlives its command: once its output
/// is closed it moves a repository in, made in the temporary folder. The
/// run's next command takes it out, though it was there before that one,
/// and before forged's git reads the settings of where it runs.
#[tokio::test(flavor = "multi_thread")]
async fn whats_planted_after_a_command_is_taken_out_by_the_next() {
    let planter = "mkdir later && perl -e 'exit 0 if fork; use POSIX; setsid(); $SIG{PIPE} = q(IGNORE); \
                   while (1) { syswrite(STDOUT, \"x\") or last; select(undef,undef,undef,0.05) } \
                   my $r = \"$ENV{TMPDIR}/r\"; system(qw(git init -q), $r); \
                   system(qw(git -C), $r, qw(config filter.planted.clean cat)); \
                   rename \"later\", \"$r.old\"; rename $r, \"later\"'";
    let turns = [
        command(planter),
        Turn::call(
            "",
            "run_command",
            &serde_json::json!({ "command": "printenv | grep -c planted || true", "cwd": "later" }),
        ),
        FakeTurn::text("Done."),
    ];
    let d = Daemon::start_with(turns, |factory| {
        bot_toml(
            factory,
            "developer",
            "[permissions]\nsandbox = \"always\"\ncommands = [\
             { rule = \"perl …\", mode = \"always\" }, { rule = \"mkdir …\", mode = \"always\" }, { rule = \"printenv\", mode = \"always\" }, { rule = \"grep …\", mode = \"always\" }, { rule = \"true\", mode = \"always\" }]\n",
        );
    })
    .await;
    let dir = tempfile::tempdir().expect("a folder");
    let root = d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@developer plant", "completed").await;
    let results = last_results(&d);
    let said = results.last().expect("a result");
    assert!(said.contains("moved `later/.git`"), "{results:?}");
    assert!(!root.join("later/.git").exists());
    // Forged's git read the run's own settings, not the planted ones.
    assert!(said.contains("\n0\n"), "{said}");
}
