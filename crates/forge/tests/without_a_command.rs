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
                (false, true) => Some("open -n --env FORGE_NO_LAUNCHD=1 -a Pixelbots".to_string()),
                (true, false) => Some(format!("open -n --env FORGE_HOME={home} -a Pixelbots")),
                (true, true) => Some(format!(
                    "open -n --env FORGE_HOME={home} --env FORGE_NO_LAUNCHD=1 -a Pixelbots"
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
        "open -n --env FORGE_HOME={} --env FORGE_NO_LAUNCHD=1 -a Pixelbots",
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

#[test]
fn the_installer_leaves_an_unrelated_pixelbots_command_alone() {
    use std::os::unix::fs::symlink;

    let folder = tempfile::tempdir().expect("isolated tools");
    let command = folder.path().join("pixelbots");
    let installer = concat!(env!("CARGO_MANIFEST_DIR"), "/../../scripts/install.sh");
    let refuses = |reason: &str| {
        let output = Command::new("bash")
            .arg(installer)
            .env("FORGE_BIN", folder.path())
            .env("FORGE_HOME", folder.path())
            .env("FORGE_NO_LAUNCHD", "1")
            .env("PATH", "/usr/bin:/bin")
            .output()
            .expect("installer");
        assert!(!output.status.success());
        assert!(
            String::from_utf8_lossy(&output.stderr).contains(reason),
            "{output:?}"
        );
    };
    symlink("other", &command).unwrap();
    refuses("points elsewhere");
    assert_eq!(
        std::fs::read_link(&command).unwrap().to_str(),
        Some("other")
    );
    std::fs::remove_file(&command).unwrap();
    std::fs::write(&command, "mine").unwrap();
    refuses("already exists");
    assert_eq!(std::fs::read_to_string(command).unwrap(), "mine");
}

fn installer(folder: &std::path::Path) -> Command {
    let mut command = Command::new("/bin/bash");
    command
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../scripts/install.sh"
        ))
        .env_clear()
        .env("HOME", folder)
        .env("FORGE_BIN", folder)
        .env("FORGE_HOME", folder)
        .env("FORGE_NO_LAUNCHD", "1")
        .env("PATH", "/usr/bin:/bin");
    command
}

#[test]
fn installer_lists_paths_and_rejects_unrelated_tools_and_staging_links() {
    use std::os::unix::fs::symlink;
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path();
    let list = installer(bin).arg("--files").output().unwrap();
    assert!(list.status.success());
    let paths = String::from_utf8(list.stdout).unwrap();
    for name in [
        "pixelbots",
        "forge",
        "forged",
        "forge.previous",
        "forged.previous",
    ] {
        assert!(
            paths
                .lines()
                .any(|line| line == bin.join(name).to_str().unwrap())
        );
    }
    assert_eq!(bin.read_dir().unwrap().count(), 0);
    for name in ["forge", "forged", "forge.previous", "forged.previous"] {
        std::fs::write(bin.join(name), "mine").unwrap();
        let out = installer(bin).output().unwrap();
        assert!(
            String::from_utf8_lossy(&out.stderr).contains("unrecognized"),
            "{out:?}"
        );
        assert!(!out.status.success());
        assert_eq!(std::fs::read_to_string(bin.join(name)).unwrap(), "mine");
        std::fs::remove_file(bin.join(name)).unwrap();
    }
    symlink("elsewhere", bin.join("forge.built")).unwrap();
    let out = installer(bin).output().unwrap();
    assert!(!out.status.success());
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("already exists"),
        "{out:?}"
    );
}

#[test]
fn installer_exposes_the_alias_only_after_starting_a_compatible_pair() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path();
    for (suffix, name) in [("", "pixelbots"), (".previous", "forge")] {
        for tool in ["forge", "forged"] {
            let path = bin.join(format!("{tool}{suffix}"));
            let script = format!(
                r#"#!/bin/sh
# FORGE_NO_LAUNCHD forged.sock
case "$*" in
  --version) echo "{name} 0.1.0";;
  "daemon start") test ! -L "$FORGE_BIN/pixelbots";;
esac
"#
            );
            std::fs::write(&path, script).unwrap();
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
    }
    let alias = bin.join("pixelbots");
    symlink("forge", &alias).unwrap();
    for public in [false, true] {
        let out = installer(bin).arg("--back").output().unwrap();
        assert!(out.status.success(), "{out:?}");
        assert_eq!(alias.is_symlink(), public);
    }
}

#[test]
fn installer_resolves_a_relative_destination_before_changing_directory() {
    let dir = tempfile::tempdir().unwrap();
    let out = installer(dir.path())
        .current_dir(dir.path())
        .env("FORGE_BIN", "tools")
        .arg("--files")
        .output()
        .unwrap();
    assert!(out.status.success());
    let paths = String::from_utf8(out.stdout).unwrap();
    let alias = dir.path().canonicalize().unwrap().join("tools/pixelbots");
    assert_eq!(paths.lines().next(), alias.to_str());
}
