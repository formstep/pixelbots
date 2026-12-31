//! What `forge` does alone: it says how to open the window and what else it
//! can do, and starts nothing.

use std::process::Command;

#[test]
fn it_says_how_to_open_the_app_and_lists_the_commands() {
    let home = tempfile::tempdir().expect("a folder");
    let out = Command::new(env!("CARGO_BIN_EXE_forge"))
        .env("FORGE_HOME", home.path())
        .env("FORGE_NO_LAUNCHD", "1")
        .output()
        .expect("it runs");
    assert!(out.status.success(), "{out:?}");
    let said = String::from_utf8(out.stdout).expect("text");
    let opens = format!(
        "open -n --env FORGE_HOME={} --env FORGE_NO_LAUNCHD=1 -a Forge",
        home.path().display()
    );
    assert!(said.contains(&opens), "{said}");
    for command in ["say", "card", "approval", "runs", "template", "doctor"] {
        let listed = format!("\n  {command} ");
        assert!(said.contains(&listed), "{command}: {said}");
    }
    // Without forged, and without a trace of one.
    let made = std::fs::read_dir(home.path()).expect("the folder").count();
    assert_eq!(made, 0, "nothing was started");
}
