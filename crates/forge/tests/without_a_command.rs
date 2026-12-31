//! What `forge` does alone: it says how to open the window and what else it
//! can do, and starts nothing.

use std::process::Command;

#[test]
fn opening_instructions_preserve_home_and_no_launchd_independently() {
    let home = tempfile::tempdir().expect("a folder");
    let home = home.path().to_str().expect("a UTF-8 path");
    for set_home in [None, Some(""), Some(home)] {
        // Like the daemon, any present value opts out of launchd, even empty.
        for no_launchd in [None, Some(""), Some("1")] {
            let mut command = Command::new(env!("CARGO_BIN_EXE_forge"));
            command
                .env_remove("FORGE_HOME")
                .env_remove("FORGE_NO_LAUNCHD");
            if let Some(home) = set_home {
                command.env("FORGE_HOME", home);
            }
            if let Some(flag) = no_launchd {
                command.env("FORGE_NO_LAUNCHD", flag);
            }
            let out = command.output().expect("it runs");
            assert!(out.status.success(), "{out:?}");
            let said = String::from_utf8(out.stdout).expect("text");
            let home_set = set_home.is_some_and(|home| !home.is_empty());
            let expected = match (home_set, no_launchd.is_some()) {
                (false, false) => None,
                (false, true) => Some("open -n --env FORGE_NO_LAUNCHD=1 -a Forge".to_string()),
                (true, false) => Some(format!("open -n --env FORGE_HOME={home} -a Forge")),
                (true, true) => Some(format!(
                    "open -n --env FORGE_HOME={home} --env FORGE_NO_LAUNCHD=1 -a Forge"
                )),
            };
            let opening = said.lines().find_map(|line| line.strip_prefix("  open "));
            let opening = opening.map(|line| format!("open {line}"));
            assert_eq!(
                opening, expected,
                "home={set_home:?}, flag={no_launchd:?}: {said}"
            );
        }
    }
}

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
